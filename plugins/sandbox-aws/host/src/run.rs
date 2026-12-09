//! One sandbox's task (ADR-0192 §6.4): the wisp port opened to this computer's address (and closed to the one it had
//! before), `RunTask` with nothing secret, then watched until it runs with a public IP and its wisp has printed its
//! certificate's pin to `CloudWatch` Logs, read back through the account's own signed API. A task that stops, or isn't
//! up in time, is stopped and said why, with its last log lines.

use std::net::Ipv4Addr;

use wisp_kernel::{Result, WireError};
use wisp_sandbox_api::provider::{CreateSpec, CreatedSandbox, RemoteState};
use wisp_sandbox_aws_core::ecs::{self, Placement, Task};
use wisp_sandbox_aws_core::{CHECKIP, PORT, ec2, logs, parse_checkip};

use crate::client::{Aws, Fail};
use crate::setup::Made;

/// Opens the port to this computer's public address; closes it to the addresses it had before.
async fn open_port(aws: &Aws, m: &Made, host: &str) -> Result<()> {
    let ip = parse_checkip(&aws.env().get(CHECKIP).await?)
        .ok_or_else(|| WireError::unavailable("Couldn't learn this computer's public address."))?;
    let cidr = format!("{ip}/32");
    let r = &aws.region;
    match aws.send(ec2::authorize(r, &m.security_group, &cidr, host)).await {
        Ok(_) => {}
        Err(f) if f.code() == "InvalidPermission.Duplicate" => {}
        Err(f) => return Err(f.into()),
    }
    if let Ok(rules) = aws.text(ec2::group_rules(r, &m.security_group)).await {
        let stale = ec2::stale_rules(&rules, host, &cidr);
        if !stale.is_empty()
            && let Err(f) = aws.send(ec2::revoke(r, &m.security_group, &stale)).await
        {
            tracing::warn!("sandbox-aws: couldn't close the port to this computer's old address: {}", WireError::from(f).message);
        }
    }
    Ok(())
}

async fn describe(aws: &Aws, m: &Made, arn: &str) -> Result<Option<Task>> {
    let v = aws.json(ecs::describe_tasks(&aws.region, &m.cluster, &[arn.to_owned()])).await?;
    Ok(ecs::parse_tasks(&v).0.into_iter().next())
}

async fn log_tail(aws: &Aws, task: &Task) -> String {
    match aws.json(logs::first_events(&aws.region, task.id())).await {
        Ok(v) => logs::tail(&v, 8),
        Err(_) => String::new(),
    }
}

/// What it needs, as far as it got: its address, then its pin.
#[derive(Default)]
struct Seen {
    ip: Option<Ipv4Addr>,
    pin: Option<String>,
}

/// One look at the task: Ok(true) when it has both, Err when it stopped.
async fn look(aws: &Aws, m: &Made, arn: &str, seen: &mut Seen) -> Result<bool> {
    let Some(task) = describe(aws, m, arn).await? else {
        return Err(WireError::unavailable("ECS lost the sandbox's task."));
    };
    match task.state() {
        RemoteState::Gone => {
            let tail = log_tail(aws, &task).await;
            let why = if task.stopped_reason.is_empty() { "it stopped".to_owned() } else { task.stopped_reason.clone() };
            return Err(WireError::unavailable(if tail.is_empty() {
                format!("The sandbox's task stopped: {why}")
            } else {
                format!("The sandbox's task stopped: {why}\n{tail}")
            }));
        }
        RemoteState::Running => {}
        _ => return Ok(false),
    }
    if seen.ip.is_none()
        && let Some(eni) = &task.eni
    {
        seen.ip = ec2::parse_public_ip(&aws.text(ec2::network_interface(&aws.region, eni)).await?);
    }
    if seen.pin.is_none() {
        match aws.json(logs::first_events(&aws.region, task.id())).await {
            Ok(v) => seen.pin = logs::parse_pin(&v),
            // its stream isn't there until the container writes
            Err(f) if f.code() == "ResourceNotFoundException" => {}
            Err(f) => return Err(f.into()),
        }
    }
    Ok(seen.ip.is_some() && seen.pin.is_some())
}

/// Until it's up or `until_ms` passes.
async fn wait(aws: &Aws, m: &Made, arn: &str, until_ms: i64) -> Result<CreatedSandbox> {
    let mut seen = Seen::default();
    loop {
        if look(aws, m, arn, &mut seen).await?
            && let (Some(ip), Some(pin)) = (seen.ip, seen.pin.take())
        {
            return Ok(CreatedSandbox { id: arn.to_owned(), endpoint: format!("https://{ip}:{PORT}"), tls_pin: Some(pin) });
        }
        if aws.env().now_ms() >= until_ms {
            let what = match (seen.ip, &seen.pin) {
                (None, _) => "a public address",
                (Some(_), None) => "its certificate's pin in CloudWatch Logs",
                (Some(_), Some(_)) => "",
            };
            return Err(WireError::unavailable(format!("The sandbox's task didn't come up in time (it never showed {what}).")));
        }
        aws.env().sleep().await;
    }
}

pub(crate) async fn create(aws: &Aws, m: &Made, spec: &CreateSpec, host: &str, boot_ms: u64) -> Result<CreatedSandbox> {
    let started = aws.env().now_ms();
    open_port(aws, m, host).await?;
    let p = Placement {
        cluster: m.cluster.clone(),
        task_definition: m.task_definition.clone(),
        subnets: m.subnets.clone(),
        security_group: m.security_group.clone(),
    };
    let v = aws.json(ecs::run_task(&aws.region, spec, &p, host)).await?;
    let (tasks, failures) = ecs::parse_tasks(&v);
    let Some(task) = tasks.into_iter().next() else {
        return Err(WireError::unavailable(format!(
            "ECS started no task: {}",
            if failures.is_empty() { "it said nothing".into() } else { failures.join("; ") }
        )));
    };
    let until = started.saturating_add(i64::try_from(boot_ms).unwrap_or(i64::MAX));
    match wait(aws, m, &task.arn, until).await {
        Ok(c) => Ok(c),
        Err(e) => {
            if let Err(f) = stop(aws, &m.cluster, &task.arn).await {
                tracing::warn!("sandbox-aws: couldn't stop a task that didn't come up: {}", f.message);
            }
            Err(e)
        }
    }
}

/// `StopTask`; one already gone is no error.
pub(crate) async fn stop(aws: &Aws, cluster: &str, arn: &str) -> Result<()> {
    match aws.send(ecs::stop_task(&aws.region, cluster, arn)).await {
        Ok(_) => Ok(()),
        Err(f @ Fail::Aws { .. }) if ecs::already_gone(f.code(), f.message()) => Ok(()),
        Err(f) => Err(f.into()),
    }
}
