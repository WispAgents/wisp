//! wisp-sandbox-aws: sandboxes on ECS Fargate in the user's own AWS account, a `sandbox.provider` for wisp.sandbox
//! (ADR-0192 §6.4). wisp talks to AWS's APIs itself, signed with the user's keys (pasted, or a `~/.aws` profile, SSO
//! included): no SDK, no wisp server in between, and the AWS CLI only for the keys of an `aws login`. Each sandbox is one task with a public IP whose wisp serves
//! TLS with a certificate it made; the host trusts exactly that certificate, its pin read from `CloudWatch` Logs. The
//! task has no AWS identity (no task role) and is started with nothing secret: its sign-ins come in its claim.
//!
//! [`vm`] is the other way there, on Lambda `MicroVMs` (ADR-0254): seconds to start instead of a minute and a half.
//!
//! Nothing runs until the user adds an AWS destination (behind `sandbox.byoc`, off by default).

mod client;
mod run;
mod setup;
#[cfg(test)]
mod tests;
mod vm;

use std::sync::{Arc, OnceLock};

use wisp_kernel::{BoxFuture, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_proc::Proc;
use wisp_sandbox_api::provider::{
    BootstrapOut, CreateSpec, CreatedSandbox, DestConfig, DetectedConfig, FieldSpec, LastWords, PROVIDER, ProviderCaps, ProviderMeta,
    ProviderStatus, RemoteSandbox, RemoteState, SandboxProvider, SetupIo,
};
use wisp_sandbox_aws_core::{CLUSTER, IMAGE, LOG_GROUP, caller_identity, ecs, logs, parse_account};

use client::{Env, KeyCache};
use setup::Made;

/// How long a new task has to run, get its address and print its pin (Fargate pulls the image first).
const BOOT_MS: u64 = 240_000;

/// Said beside an AWS destination: what it costs while a sandbox runs.
const BILLING: &str = "Each running sandbox bills by the second in your AWS account until it's deleted or reaches its deadline.";

#[derive(Debug, Default)]
pub struct AwsPlugin;

#[derive(Default)]
pub(crate) struct Fargate {
    env: Arc<OnceLock<Env>>,
    keys: KeyCache,
}

pub(crate) fn field(key: &str, label: &str, default: Option<&str>, help: &str) -> FieldSpec {
    FieldSpec {
        key: key.into(),
        label: label.into(),
        optional: true,
        default: default.map(str::to_owned),
        help: Some(help.into()),
        ..FieldSpec::default()
    }
}

fn secret(key: &str, label: &str, help: &str) -> FieldSpec {
    FieldSpec { secret: true, ..field(key, label, None, help) }
}

/// Which account and region, however they're signed in.
pub(crate) fn account_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec { optional: false, ..field("region", "Region", Some("us-east-1"), "Where the sandboxes run, like eu-west-1.") },
        secret("access_key_id", "Access key ID", "An IAM user's access key. Or leave the keys empty and name a profile."),
        secret("secret_access_key", "Secret access key", "Kept on this computer only, in ~/.wisp/secrets.json."),
        secret("session_token", "Session token", "Only for temporary keys."),
        field("profile", "Profile", None, "A profile from ~/.aws (keys, SSO or aws login) used when no key is pasted."),
    ]
}

impl Fargate {
    fn env(&self) -> Result<&Env> {
        self.env.get().ok_or_else(|| WireError::unavailable("AWS sandboxes aren't ready yet."))
    }

    async fn aws(&self, dest: &DestConfig) -> Result<client::Aws> {
        self.env()?.client(dest, &self.keys).await
    }

    /// wisp's tasks in the cluster (none when there's no cluster yet).
    async fn tasks(&self, aws: &client::Aws) -> Result<Vec<ecs::Task>> {
        let r = aws.region.clone();
        let mut arns = Vec::new();
        let mut next: Option<String> = None;
        loop {
            let v = match aws.json(ecs::list_tasks(&r, CLUSTER, next.as_deref())).await {
                Ok(v) => v,
                Err(f) if f.code() == "ClusterNotFoundException" => return Ok(Vec::new()),
                Err(f) => return Err(f.into()),
            };
            let (page, n) = ecs::parse_list(&v);
            arns.extend(page);
            match n {
                Some(n) if arns.len() < 2000 => next = Some(n),
                _ => break,
            }
        }
        let mut out = Vec::new();
        for chunk in arns.chunks(100) {
            out.extend(ecs::parse_tasks(&aws.json(ecs::describe_tasks(&r, CLUSTER, chunk)).await?).0);
        }
        Ok(out)
    }
}

impl SandboxProvider for Fargate {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "aws".into(),
            label: "AWS (ECS Fargate)".into(),
            boot_timeout_ms: BOOT_MS,
            self_tls: true,
            token_url: Some("https://console.aws.amazon.com/iam/home#/security_credentials".into()),
            scopes: [
                "ecs:CreateCluster, RegisterTaskDefinition, RunTask, DescribeTasks, ListTasks, StopTask",
                "ec2:DescribeVpcs, DescribeSubnets, DescribeRouteTables, DescribeSecurityGroups, CreateSecurityGroup, DescribeSecurityGroupRules, AuthorizeSecurityGroupIngress, RevokeSecurityGroupIngress, DescribeNetworkInterfaces",
                "iam:GetRole, CreateRole, AttachRolePolicy, PassRole (wisp-sandbox-exec-role)",
                "logs:CreateLogGroup, PutRetentionPolicy, GetLogEvents (/wisp/sandboxes)",
            ]
            .map(str::to_owned)
            .to_vec(),
            fields: account_fields().into_iter().chain([
                field("subnets", "Subnets", None, "Comma-separated public subnets; the default VPC's otherwise."),
                field("image", "Image", Some(IMAGE), "The image each sandbox runs (it must run `wisp serve`)."),
                field("arch", "Architecture", Some("x86_64"), "x86_64 or arm64 (Graviton: cheaper)."),
                field("disk", "Disk (GiB)", Some("20"), "Each sandbox's disk, 20 to 200 GiB."),
            ]).collect(),
            caps: ProviderCaps { custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        Box::pin(async move { client::detect(self.env()?).await })
    }

    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let note = Some(BILLING.to_owned());
            let aws = match self.aws(dest).await {
                Ok(a) => a,
                Err(e) => return Ok(ProviderStatus { ready: false, message: e.message, note }),
            };
            Ok(match aws.text(caller_identity(&aws.region)).await {
                Ok(b) => {
                    let account = parse_account(&b).unwrap_or_default();
                    match Made::read(dest, &aws.region) {
                        Ok(_) => ProviderStatus { ready: true, message: format!("AWS account {account} in {}.", aws.region), note },
                        Err(e) => ProviderStatus { ready: false, message: e.message, note },
                    }
                }
                Err(f) => ProviderStatus { ready: false, message: WireError::from(f).message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move { setup::bootstrap(&self.aws(dest).await?, dest, io).await })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            let mut others = false;
            for t in self.tasks(&aws).await? {
                match t.remote() {
                    Some(s) if s.host == dest.host => run::stop(&aws, CLUSTER, &t.arn).await?,
                    Some(s) if s.state != RemoteState::Gone => others = true,
                    _ => {}
                }
            }
            setup::teardown(&aws, dest, others).await
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            let made = Made::read(dest, &aws.region)?;
            run::create(&aws, &made, &spec, &dest.host, BOOT_MS).await
        })
    }

    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            Ok(self.tasks(&aws).await?.iter().filter_map(ecs::Task::remote).collect())
        })
    }

    fn remove<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { run::stop(&self.aws(dest).await?, CLUSTER, id).await })
    }

    fn probe<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            match aws.json(ecs::describe_tasks(&aws.region, CLUSTER, &[id.to_owned()])).await {
                Ok(v) => Ok(ecs::parse_tasks(&v).0.first().map_or(RemoteState::Gone, ecs::Task::state)),
                Err(f) if f.code() == "ClusterNotFoundException" => Ok(RemoteState::Gone),
                Err(f) => Err(f.into()),
            }
        })
    }

    fn last_words<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, LastWords> {
        Box::pin(async move {
            let Ok(aws) = self.aws(dest).await else { return LastWords::default() };
            let task = aws.json(ecs::describe_tasks(&aws.region, CLUSTER, &[id.to_owned()])).await;
            let why = task.ok().and_then(|v| ecs::parse_tasks(&v).0.into_iter().next()).map(|t| t.stopped_reason).unwrap_or_default();
            let stream = logs::stream(id.rsplit('/').next().unwrap_or(id));
            let log = aws.json(logs::last_events(&aws.region, LOG_GROUP, &stream)).await;
            LastWords { why, log: log.map(|v| logs::tail(&v, 1000)).unwrap_or_default() }
        })
    }
}

fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from)
}

impl Plugin for AwsPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let p = Fargate::default();
        let vms = vm::MicroVms::new(p.env.clone());
        let slot = p.env.clone();
        s.contribute(&PROVIDER, Arc::new(vms) as Arc<dyn SandboxProvider>);
        s.contribute(&PROVIDER, Arc::new(p) as Arc<dyn SandboxProvider>);
        s.on_start(move |ctx: Ctx| async move {
            let env = Env {
                net: wisp_kernel::services::net(&ctx)?,
                clock: ctx.clock()?,
                proc: ctx.service::<Proc>()?.as_ref().clone(),
                home: home(),
                tick_ms: 2_000,
            };
            let _ = slot.set(env);
            Ok(())
        });
        Ok(())
    }
}
