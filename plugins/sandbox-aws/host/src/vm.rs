//! Sandboxes on AWS Lambda `MicroVMs` (ADR-0254). Setup has Lambda boot the sandbox image once and snapshot it, which
//! takes minutes; each sandbox then resumes from the snapshot in seconds. A sandbox is reached at AWS's own HTTPS
//! address, through its proxy, with a short-lived token beside wisp's bearer ([`SandboxProvider::access`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::{Value, json};
use wisp_kernel::{BoxFuture, Result, WireError};
use wisp_sandbox_api::provider::{
    Access, BootstrapOut, CreateSpec, CreatedSandbox, DestConfig, DetectedConfig, FieldSpec, LastWords, ProviderCaps, ProviderMeta,
    ProviderStatus, RemoteSandbox, RemoteState, SandboxProvider, SetupIo,
};
use wisp_sandbox_aws_core::microvm::{self, Build, Image};
use wisp_sandbox_aws_core::{IMAGE, caller_identity, iam, logs, parse_account};

use crate::client::{self, Aws, Env, KeyCache};
use crate::setup::{step, tried, unless};

/// How long a new `MicroVM`'s wisp has to answer.
const BOOT_MS: u64 = 60_000;
/// How long Lambda has to build the image (its base is pulled, booted and snapshotted).
const BUILD_MS: i64 = 20 * 60_000;
/// How long a role made just now may still be unknown to Lambda.
const ROLE_MS: i64 = 40_000;
const BILLING: &str = "Each running sandbox bills by the second in your AWS account until it's deleted or reaches its deadline.";

#[derive(Default)]
pub(crate) struct MicroVms {
    env: Arc<OnceLock<Env>>,
    keys: KeyCache,
    /// each sandbox's proxy token, and when to ask for another
    tokens: Mutex<HashMap<String, (String, i64)>>,
}

/// Where setup left the image: `(ARN, account)`.
fn made(dest: &DestConfig, region: &str) -> Result<String> {
    let s = |k: &str| dest.bootstrap_state.get(k).and_then(Value::as_str).unwrap_or_default();
    if s("imageArn").is_empty() {
        return Err(WireError::invalid(format!("Set up {} first: AWS builds the image its sandboxes start from.", dest.name)));
    }
    if s("region") != region {
        return Err(WireError::invalid(format!("{} was set up in {}, not {region}: set it up again.", dest.name, s("region"))));
    }
    Ok(s("imageArn").to_owned())
}

fn memory(dest: &DestConfig) -> Result<u32> {
    let Some(v) = dest.config.get("memory") else { return Ok(2048) };
    let mb = v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()).and_then(|m| u32::try_from(m).ok());
    mb.filter(|m| microvm::SIZES.contains(m)).ok_or_else(|| WireError::invalid("memory is 512, 1024, 2048, 4096 or 8192 (MiB)."))
}

async fn build_role(aws: &Aws, account: &str) -> Result<(String, String)> {
    let body = match aws.text(iam::get_build_role()).await {
        Ok(b) => b,
        Err(f) if f.code() == "NoSuchEntity" => aws.text(iam::create_build_role(account)).await?,
        Err(f) => return Err(f.into()),
    };
    aws.send(iam::put_build_policy(account)).await?;
    let arn = iam::parse_role_arn(&body).ok_or_else(|| WireError::unavailable("IAM gave no role."))?;
    Ok((arn.clone(), arn))
}

/// Why the last build failed, from its log.
async fn build_log(aws: &Aws, image: &str) -> String {
    let (r, group) = (&aws.region, microvm::log_group(image));
    let Ok(v) = aws.json(logs::last_stream(r, &group)).await else { return String::new() };
    let Some(stream) = logs::parse_stream(&v) else { return String::new() };
    aws.json(logs::last_events(r, &group, &stream)).await.map(|v| logs::tail(&v, 8)).unwrap_or_default()
}

/// The image made or brought up to date, and waited for.
async fn build(aws: &Aws, image: &Image) -> Result<(String, String)> {
    let arn = microvm::image_arn(&image.region, &image.account, &image.name);
    let role_until = aws.env().now_ms() + ROLE_MS;
    let until = aws.env().now_ms() + BUILD_MS;
    loop {
        let there = match aws.json(microvm::get_image(&aws.region, &arn)).await {
            Ok(v) => Some(microvm::parse_build(&v)),
            Err(f) if f.code() == "ResourceNotFoundException" => None,
            Err(f) => return Err(f.into()),
        };
        let asked = match there {
            // another setup's build: this one's goes after it
            Some(Build::Building) => None,
            Some(_) => Some(aws.send(image.update()).await),
            None => Some(aws.send(image.create()).await),
        };
        match asked {
            Some(Ok(_)) => break,
            Some(Err(f)) if f.code() == "ValidationException" && f.message().contains("role") && aws.env().now_ms() < role_until => {}
            Some(Err(f)) => return Err(f.into()),
            None if aws.env().now_ms() >= until => {
                return Err(WireError::unavailable("AWS is still building this image: try again later."));
            }
            None => {}
        }
        aws.env().sleep().await;
    }
    loop {
        aws.env().sleep().await;
        match microvm::parse_build(&aws.json(microvm::get_image(&aws.region, &arn)).await?) {
            Build::Ready => return Ok((arn.clone(), "ready: sandboxes start from its snapshot".into())),
            Build::Building if aws.env().now_ms() < until => {}
            Build::Building => return Err(WireError::unavailable("AWS didn't finish building the image in 20 minutes.")),
            Build::Failed => {
                let log = build_log(aws, &image.name).await;
                return Err(WireError::unavailable(format!("AWS couldn't build the image.\n{log}").trim_end()));
            }
        }
    }
}

impl MicroVms {
    /// `env`: Fargate's too, filled when the plugin starts.
    pub fn new(env: Arc<OnceLock<Env>>) -> Self {
        Self { env, ..Self::default() }
    }

    fn env(&self) -> Result<&Env> {
        self.env.get().ok_or_else(|| WireError::unavailable("AWS sandboxes aren't ready yet."))
    }

    async fn aws(&self, dest: &DestConfig) -> Result<Aws> {
        self.env()?.client(dest, &self.keys).await
    }

    async fn vms(&self, aws: &Aws, image_arn: &str) -> Result<Vec<(String, RemoteState)>> {
        let mut out = Vec::new();
        let mut next: Option<String> = None;
        loop {
            let (vms, more) = match aws.json(microvm::list(&aws.region, image_arn, next.as_deref())).await {
                Ok(v) => microvm::parse_list(&v),
                Err(f) if f.code() == "ResourceNotFoundException" => return Ok(out),
                Err(f) => return Err(f.into()),
            };
            out.extend(vms);
            match more {
                Some(t) => next = Some(t),
                None => return Ok(out),
            }
        }
    }

    async fn end(&self, aws: &Aws, id: &str) -> Result<()> {
        self.tokens.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        unless(aws.send(microvm::terminate(&aws.region, id)).await.map(|_| ()), &["ResourceNotFoundException"]).map_err(Into::into)
    }
}

impl SandboxProvider for MicroVms {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "aws-microvm".into(),
            label: "AWS (Lambda MicroVMs)".into(),
            boot_timeout_ms: BOOT_MS,
            token_url: Some("https://console.aws.amazon.com/iam/home#/security_credentials".into()),
            scopes: [
                "lambda:CreateMicrovmImage, UpdateMicrovmImage, GetMicrovmImage, DeleteMicrovmImage, TagResource, RunMicrovm, GetMicrovm, ListMicrovms, TerminateMicrovm, CreateMicrovmAuthToken, PassNetworkConnector",
                "s3:CreateBucket, PutObject, DeleteObject, DeleteBucket (wisp-sandbox-<account>-<region>)",
                "iam:GetRole, CreateRole, PutRolePolicy, PassRole (wisp-sandbox-build-role)",
                "logs:DescribeLogStreams, GetLogEvents (/aws/lambda-microvms/wisp-sandbox-*)",
            ]
            .map(str::to_owned)
            .to_vec(),
            fields: crate::account_fields()
                .into_iter()
                .chain([
                    crate::field("image", "Image", Some(IMAGE), "The image each sandbox runs: public, with wisp's sandbox entrypoint and Node."),
                    crate::field("arch", "Architecture", Some("arm64"), "arm64 (Graviton) or x86_64."),
                    crate::field("memory", "Memory (MiB)", Some("2048"), "512 to 8192. A sandbox may use up to four times as much for a while."),
                ])
                .collect::<Vec<FieldSpec>>(),
            caps: ProviderCaps { custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        Box::pin(async move { client::detect(self.env()?).await })
    }

    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let said = async {
                let aws = self.aws(dest).await?;
                let account = parse_account(&aws.text(caller_identity(&aws.region)).await?).unwrap_or_default();
                made(dest, &aws.region)?;
                Ok::<_, WireError>(format!("AWS account {account} in {}.", aws.region))
            };
            let note = Some(BILLING.to_owned());
            Ok(match said.await {
                Ok(message) => ProviderStatus { ready: true, message, note },
                Err(e) => ProviderStatus { ready: false, message: e.message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move {
            let memory_mb = memory(dest)?;
            let from = microvm::image_ref_ok(dest.str("image").map_or(IMAGE, str::trim)).map_err(WireError::invalid)?.to_owned();
            let aws = self.aws(dest).await?;
            let r = aws.region.clone();
            let account = step(io, "account", "AWS account", async {
                let a =
                    parse_account(&aws.text(caller_identity(&r)).await?).ok_or_else(|| WireError::unavailable("AWS named no account."))?;
                Ok((a.clone(), format!("{a} in {r}")))
            })
            .await?;
            let role_arn = step(io, "role", "Build role", build_role(&aws, &account)).await?;
            let image = Image {
                region: r.clone(),
                account: account.clone(),
                name: microvm::image_name(&dest.host, &dest.name),
                role_arn,
                arm64: !dest.str("arch").is_some_and(|a| a.trim().eq_ignore_ascii_case("x86_64")),
                memory_mb,
            };
            step(io, "code", "Image source", async {
                unless(aws.send(microvm::create_bucket(&r, &account)).await.map(|_| ()), &["BucketAlreadyOwnedByYou"])?;
                aws.send(microvm::put_code(&r, &account, &image.name, microvm::code(&from))).await?;
                Ok(((), from.clone()))
            })
            .await?;
            let arn = step(io, "image", "MicroVM image (a few minutes, once)", build(&aws, &image)).await?;
            Ok(BootstrapOut { state: json!({ "account": account, "region": r, "imageArn": arn, "image": from, "memory": memory_mb }) })
        })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            let r = aws.region.clone();
            let arn = made(dest, &r)?;
            for (id, _) in self.vms(&aws, &arn).await? {
                self.end(&aws, &id).await?;
            }
            let account = dest.bootstrap_state.get("account").and_then(Value::as_str).unwrap_or_default();
            let name = microvm::image_name(&dest.host, &dest.name);
            unless(aws.send(microvm::delete_image(&r, &arn)).await.map(|_| ()), &["ResourceNotFoundException"])?;
            tried(
                "delete the build log",
                unless(aws.send(logs::delete_group(&r, &microvm::log_group(&name))).await.map(|_| ()), &["ResourceNotFoundException"]),
            );
            unless(aws.send(microvm::delete_code(&r, account, &name)).await.map(|_| ()), &["NoSuchBucket"])?;
            // what other destinations share goes with the last of them: AWS keeps a bucket that holds anything
            match aws.send(microvm::delete_bucket(&r, account)).await {
                Ok(_) => {}
                Err(f) if f.code() == "NoSuchBucket" => {}
                Err(f) if f.code() == "BucketNotEmpty" => return Ok(()),
                Err(f) => return Err(f.into()),
            }
            tried("delete the role's policy", unless(aws.send(iam::delete_build_policy()).await.map(|_| ()), &["NoSuchEntity"]));
            tried("delete the role", unless(aws.send(iam::delete_build_role()).await.map(|_| ()), &["NoSuchEntity"]));
            Ok(())
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            let arn = made(dest, &aws.region)?;
            let v = aws.json(microvm::run(&aws.region, &arn, &spec, aws.env().now_ms())).await?;
            let (id, endpoint) =
                microvm::parse_run(&v).ok_or_else(|| WireError::unavailable("AWS started a MicroVM without saying where."))?;
            Ok(CreatedSandbox { id, endpoint, tls_pin: None })
        })
    }

    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            let Ok(arn) = made(dest, &aws.region) else { return Ok(Vec::new()) };
            let vms = self.vms(&aws, &arn).await?;
            // the image is this destination's on this computer, and AWS keeps no name for a MicroVM but its id
            Ok(vms
                .into_iter()
                .map(|(id, state)| RemoteSandbox { sandbox: id.clone(), id, name: String::new(), host: dest.host.clone(), state })
                .collect())
        })
    }

    fn remove<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { self.end(&self.aws(dest).await?, id).await })
    }

    fn probe<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            let aws = self.aws(dest).await?;
            match aws.json(microvm::get(&aws.region, id)).await {
                Ok(v) => Ok(microvm::state(&v)),
                Err(f) if f.code() == "ResourceNotFoundException" => Ok(RemoteState::Gone),
                Err(f) => Err(f.into()),
            }
        })
    }

    fn last_words<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, LastWords> {
        Box::pin(async move {
            let Ok(aws) = self.aws(dest).await else { return LastWords::default() };
            let v = aws.json(microvm::get(&aws.region, id)).await.unwrap_or_default();
            // "Success." is what a MicroVM ended by an API call says
            let why = v.get("stateReason").and_then(Value::as_str).filter(|w| !w.starts_with("Success")).unwrap_or_default();
            LastWords { why: why.to_owned(), log: String::new() }
        })
    }

    fn access<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<Access>> {
        Box::pin(async move {
            let now = self.env()?.now_ms();
            let kept = self.tokens.lock().unwrap_or_else(PoisonError::into_inner).get(id).filter(|(_, until)| *until > now).cloned();
            let (token, until) = if let Some(t) = kept {
                t
            } else {
                let aws = self.aws(dest).await?;
                let v = aws.json(microvm::auth_token(&aws.region, id)).await?;
                let t = microvm::parse_token(&v, now).ok_or_else(|| WireError::unavailable("AWS gave no token for the sandbox."))?;
                self.tokens.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_owned(), t.clone());
                t
            };
            Ok(Access { headers: vec![(microvm::AUTH_HEADER.to_owned(), token)], until_ms: Some(until) })
        })
    }
}

#[cfg(test)]
#[path = "vm_tests.rs"]
mod tests;
