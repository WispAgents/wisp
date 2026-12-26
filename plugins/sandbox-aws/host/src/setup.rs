//! The one-time setup in the user's account (ADR-0192 §6.4, the pure-API path), every step idempotent so it can run
//! again (a new image, another computer): the account checked, the cluster, the execution role (no task role, ever),
//! the log group, subnets that reach the internet through a gateway, the security group, and the task definition.
//! Teardown stops this computer's sandboxes and, when no other computer's run there, takes the rest away.

use serde_json::{Value, json};
use wisp_kernel::{Result, WireError};
use wisp_sandbox_api::provider::{BootstrapOut, DestConfig, SetupIo, StepState};
use wisp_sandbox_aws_core::ecs::{self, DEFAULT_SIZE, TaskDef};
use wisp_sandbox_aws_core::{CLUSTER, IMAGE, caller_identity, ec2, iam, logs, parse_account};

use crate::client::{Aws, Fail, Out};

/// What setup made, kept as the destination's `bootstrap_state` (names and ids, no secret).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Made {
    pub region: String,
    pub cluster: String,
    pub task_definition: String,
    pub subnets: Vec<String>,
    pub security_group: String,
}

impl Made {
    pub fn read(dest: &DestConfig, region: &str) -> Result<Self> {
        let s = &dest.bootstrap_state;
        let str_of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let m = Self {
            region: str_of("region"),
            cluster: str_of("cluster"),
            task_definition: str_of("taskDefinition"),
            subnets: s
                .get("subnets")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            security_group: str_of("securityGroup"),
        };
        if m.task_definition.is_empty() || m.subnets.is_empty() || m.security_group.is_empty() {
            return Err(WireError::invalid(format!(
                "Set up {} first: it makes the cluster, network and task definition its sandboxes use.",
                dest.name
            )));
        }
        if m.region != region {
            return Err(WireError::invalid(format!("{} was set up in {}, not {region}: set it up again.", dest.name, m.region)));
        }
        Ok(m)
    }
}

/// One step: said as it starts, then done (with what it found) or failed (with why).
pub(crate) async fn step<T>(io: &dyn SetupIo, id: &str, label: &str, f: impl Future<Output = Result<(T, String)>>) -> Result<T> {
    io.step(id, label, StepState::Run, None);
    match f.await {
        Ok((v, detail)) => {
            io.step(id, label, StepState::Done, Some(&detail));
            Ok(v)
        }
        Err(e) => {
            io.step(id, label, StepState::Failed, Some(&e.message));
            Err(e)
        }
    }
}

/// `r`, or Ok when AWS said one of `fine` (it's there already).
pub(crate) fn unless<T: Default>(r: Out<T>, fine: &[&str]) -> Out<T> {
    match r {
        Err(f) if fine.contains(&f.code()) => Ok(T::default()),
        r => r,
    }
}

async fn role(aws: &Aws) -> Result<(String, String)> {
    let arn = match aws.text(iam::get_role()).await {
        Ok(b) => iam::parse_role_arn(&b),
        Err(f) if f.code() == "NoSuchEntity" => iam::parse_role_arn(&aws.text(iam::create_role()).await?),
        Err(f) => return Err(f.into()),
    }
    .ok_or_else(|| WireError::unavailable("IAM gave no role ARN."))?;
    aws.send(iam::attach_policy()).await?;
    Ok((arn, wisp_sandbox_aws_core::EXEC_ROLE.to_owned()))
}

/// The destination's subnets (`subnets`, comma-separated) or the default VPC's, kept only if they reach the internet.
async fn network(aws: &Aws, dest: &DestConfig) -> Result<((String, Vec<String>), String)> {
    let r = &aws.region;
    let named: Vec<String> =
        dest.str("subnets").unwrap_or_default().split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
    let (vpc, subnets) = if named.is_empty() {
        let vpc = ec2::parse_vpc(&aws.text(ec2::default_vpc(r)).await?).ok_or_else(|| {
            WireError::invalid(format!(
                "{r} has no default VPC: name the subnets to use (public ones, with a route to an internet gateway) in subnets."
            ))
        })?;
        let s = ec2::parse_subnets(&aws.text(ec2::default_subnets(r, &vpc)).await?);
        (vpc, s.into_iter().map(|(id, _)| id).collect::<Vec<_>>())
    } else {
        let s = ec2::parse_subnets(&aws.text(ec2::subnets_by_id(r, &named)).await?);
        let vpcs: std::collections::BTreeSet<&str> = s.iter().map(|(_, v)| v.as_str()).collect();
        if vpcs.len() != 1 {
            return Err(WireError::invalid("The subnets must all be in one VPC."));
        }
        (vpcs.into_iter().next().unwrap_or_default().to_owned(), s.iter().map(|(id, _)| id.clone()).collect())
    };
    let tables = ec2::parse_route_tables(&aws.text(ec2::route_tables(r, &vpc)).await?);
    let (kept, refused) = ec2::internet_subnets(&subnets, &tables);
    if kept.is_empty() {
        return Err(WireError::invalid(format!(
            "No subnet in {vpc} has a route to an internet gateway ({}): a sandbox there could neither pull its image nor be reached. Name a public subnet in subnets.",
            if refused.is_empty() { "it has none".to_owned() } else { refused.join(", ") }
        )));
    }
    let detail = format!("{} subnet{} in {vpc}", kept.len(), if kept.len() == 1 { "" } else { "s" });
    Ok(((vpc, kept), detail))
}

async fn security_group(aws: &Aws, vpc: &str) -> Result<(String, String)> {
    let r = &aws.region;
    let g = match ec2::parse_security_group(&aws.text(ec2::find_security_group(r, vpc)).await?) {
        Some(g) => g,
        None => ec2::parse_group_id(&aws.text(ec2::create_security_group(r, vpc)).await?)
            .ok_or_else(|| WireError::unavailable("EC2 made no security group."))?,
    };
    Ok((g.clone(), g))
}

pub(crate) async fn bootstrap(aws: &Aws, dest: &DestConfig, io: &dyn SetupIo) -> Result<BootstrapOut> {
    let r = aws.region.clone();
    let account = step(io, "account", "AWS account", async {
        let a = parse_account(&aws.text(caller_identity(&r)).await?).unwrap_or_default();
        Ok((a.clone(), format!("{a} in {r}")))
    })
    .await?;
    step(io, "cluster", "ECS cluster", async {
        aws.send(ecs::create_cluster(&r, CLUSTER)).await?;
        Ok(((), CLUSTER.to_owned()))
    })
    .await?;
    let exec_role = step(io, "role", "Execution role", role(aws)).await?;
    step(io, "logs", "Log group", async {
        unless(aws.send(logs::create_group(&r)).await, &["ResourceAlreadyExistsException"])?;
        aws.send(logs::retention(&r)).await?;
        Ok(((), wisp_sandbox_aws_core::LOG_GROUP.to_owned()))
    })
    .await?;
    let (vpc, subnets) = step(io, "network", "Network", network(aws, dest)).await?;
    let sg = step(io, "firewall", "Security group", security_group(aws, &vpc)).await?;
    let image = dest.str("image").map_or(IMAGE, str::trim).to_owned();
    let arch = match dest.str("arch").map(str::trim) {
        Some(a) if a.eq_ignore_ascii_case("arm64") => "ARM64",
        _ => "X86_64",
    };
    let disk =
        dest.config.get("disk").and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())).and_then(|g| u32::try_from(g).ok());
    let def = TaskDef {
        region: r.clone(),
        image: image.clone(),
        exec_role_arn: exec_role,
        size: DEFAULT_SIZE,
        arch: arch.into(),
        disk_gib: disk,
    };
    let task_definition = step(io, "task", "Task definition", async {
        let v = aws.json(ecs::register_task_definition(&def)).await?;
        let arn = ecs::parse_task_definition_arn(&v).ok_or_else(|| WireError::unavailable("ECS registered no task definition."))?;
        Ok((arn.clone(), arn))
    })
    .await?;
    Ok(BootstrapOut {
        state: json!({
            "account": account, "region": r, "cluster": CLUSTER, "vpc": vpc, "subnets": subnets, "securityGroup": sg,
            "taskDefinition": task_definition, "image": image, "arch": arch,
        }),
    })
}

/// Best effort: said in the log, never the user's error (the next teardown tries again).
pub(crate) fn tried<T>(what: &str, r: Out<T>) {
    if let Err(f) = r {
        tracing::warn!("sandbox-aws teardown: {what}: {}", WireError::from(f).message);
    }
}

/// How long a stopped task may still hold the security group.
const RELEASE_MS: i64 = 120_000;

/// Deletes the security group: a stopped task's network interface holds it for up to a minute or two.
async fn drop_group(aws: &Aws, group: &str) -> Result<()> {
    let until = aws.env().now_ms() + RELEASE_MS;
    loop {
        match aws.send(ec2::delete_security_group(&aws.region, group)).await {
            Ok(_) => return Ok(()),
            Err(f) if f.code() == "InvalidGroup.NotFound" => return Ok(()),
            Err(f) if f.code() == "DependencyViolation" && aws.env().now_ms() < until => aws.env().sleep().await,
            Err(f) => return Err(f.into()),
        }
    }
}

pub(crate) async fn teardown(aws: &Aws, dest: &DestConfig, others_left: bool) -> Result<()> {
    let r = aws.region.clone();
    if others_left {
        // another computer's sandboxes still run there: what they share stays
        return Ok(());
    }
    if let Ok(v) = aws.json(ecs::list_task_definitions(&r)).await {
        for arn in ecs::parse_task_definitions(&v) {
            tried("deregister the task definition", aws.send(ecs::deregister_task_definition(&r, &arn)).await);
        }
    }
    tried("delete the cluster", unless(aws.send(ecs::delete_cluster(&r, CLUSTER)).await.map(|_| ()), &["ClusterNotFoundException"]));
    tried(
        "delete the log group",
        unless(aws.send(logs::delete_group(&r, wisp_sandbox_aws_core::LOG_GROUP)).await.map(|_| ()), &["ResourceNotFoundException"]),
    );
    tried("detach the role's policy", unless(aws.send(iam::detach_policy()).await.map(|_| ()), &["NoSuchEntity"]));
    tried("delete the role", unless(aws.send(iam::delete_role()).await.map(|_| ()), &["NoSuchEntity"]));
    // last: it may wait, and the user hears of one that stays
    match dest.bootstrap_state.get("securityGroup").and_then(Value::as_str) {
        Some(g) => drop_group(aws, g).await,
        None => Ok(()),
    }
}

impl From<WireError> for Fail {
    fn from(e: WireError) -> Self {
        Self::Net(e)
    }
}
