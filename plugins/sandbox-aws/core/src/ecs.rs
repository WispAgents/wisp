//! ECS (JSON 1.1): the cluster, the task definition, and each sandbox's task (`RunTask`, `DescribeTasks`, `ListTasks`,
//! `StopTask`). A task definition never names a `taskRoleArn` and a `RunTask` never overrides one: the box holds no AWS
//! identity (`sandbox_has_no_cloud_identity_inside`). A `RunTask` carries only [`CreateSpec::env`] (never a secret).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, RemoteState};

use crate::{CONTAINER, Call, FAMILY, LOG_GROUP, PORT, STARTED_BY, STREAM_PREFIX};

const PREFIX: &str = "AmazonEC2ContainerServiceV20141113";

fn call(region: &str, op: &str, body: &Value) -> Call {
    Call::json("ecs", region, &format!("{PREFIX}.{op}"), body)
}

/// `CreateCluster`: returns the existing one when it's there already.
pub fn create_cluster(region: &str, cluster: &str) -> Call {
    call(region, "CreateCluster", &json!({ "clusterName": cluster, "tags": [{ "key": "wisp-managed", "value": "true" }] }))
}

/// A task's size: Fargate's CPU units (1024 a vCPU) and MiB, as one of its allowed pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cpu: u32,
    pub memory: u32,
}

/// 2 vCPU, 4 GB (ADR-0192 §6.4).
pub const DEFAULT_SIZE: Size = Size { cpu: 2048, memory: 4096 };

/// The smallest Fargate size with at least `cpu_millis` and `memory_mb` (each clamped to what Fargate offers).
pub fn size(cpu_millis: Option<u32>, memory_mb: Option<u32>) -> Size {
    // (cpu, least memory, most memory, step)
    const TIERS: [(u32, u32, u32, u32); 7] = [
        (256, 512, 2048, 512),
        (512, 1024, 4096, 1024),
        (1024, 2048, 8192, 1024),
        (2048, 4096, 16384, 1024),
        (4096, 8192, 30720, 1024),
        (8192, 16384, 61440, 4096),
        (16384, 32768, 122_880, 8192),
    ];
    if cpu_millis.is_none() && memory_mb.is_none() {
        return DEFAULT_SIZE;
    }
    let want_cpu = cpu_millis.map_or(DEFAULT_SIZE.cpu, |m| m.saturating_mul(1024).div_ceil(1000));
    let want_mem = memory_mb.unwrap_or(0);
    let tier = TIERS.iter().find(|t| t.0 >= want_cpu && t.2 >= want_mem).or(TIERS.last()).copied().unwrap_or((2048, 4096, 16384, 1024));
    let (cpu, lo, hi, step) = tier;
    let memory = want_mem.clamp(lo, hi).div_ceil(step) * step;
    Size { cpu, memory: memory.min(hi) }
}

/// What a destination's task definition is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDef {
    pub region: String,
    pub image: String,
    pub exec_role_arn: String,
    pub size: Size,
    /// `ARM64` or `X86_64`
    pub arch: String,
    /// over Fargate's free 20 GiB (21–200), else None
    pub disk_gib: Option<u32>,
}

/// `RegisterTaskDefinition` for [`FAMILY`]: no task role, logs to [`LOG_GROUP`], the one port.
pub fn register_task_definition(d: &TaskDef) -> Call {
    let mut body = json!({
        "family": FAMILY,
        "networkMode": "awsvpc",
        "requiresCompatibilities": ["FARGATE"],
        "cpu": d.size.cpu.to_string(),
        "memory": d.size.memory.to_string(),
        "executionRoleArn": d.exec_role_arn,
        "runtimePlatform": { "cpuArchitecture": d.arch, "operatingSystemFamily": "LINUX" },
        "containerDefinitions": [{
            "name": CONTAINER,
            "image": d.image,
            "essential": true,
            "portMappings": [{ "containerPort": PORT, "protocol": "tcp" }],
            "stopTimeout": 30,
            "logConfiguration": {
                "logDriver": "awslogs",
                "options": { "awslogs-group": LOG_GROUP, "awslogs-region": d.region, "awslogs-stream-prefix": STREAM_PREFIX },
            },
        }],
        "tags": [{ "key": "wisp-managed", "value": "true" }],
    });
    if let Some(g) = d.disk_gib.filter(|g| (21..=200).contains(g)) {
        body["ephemeralStorage"] = json!({ "sizeInGiB": g });
    }
    call(&d.region, "RegisterTaskDefinition", &body)
}

/// The registered definition's ARN (`family:revision`).
pub fn parse_task_definition_arn(v: &Value) -> Option<String> {
    v.pointer("/taskDefinition/taskDefinitionArn").and_then(Value::as_str).map(str::to_owned)
}

/// Where a task runs: the subnets (with an internet gateway) and the security group.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Placement {
    pub cluster: String,
    pub task_definition: String,
    pub subnets: Vec<String>,
    pub security_group: String,
}

/// `RunTask` for `spec`: its env only (never a secret), tagged whose it is, one task per sandbox (`clientToken`).
pub fn run_task(region: &str, spec: &CreateSpec, p: &Placement, host: &str) -> Call {
    let env: Vec<Value> = spec.env().into_iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
    let mut overrides = json!({ "containerOverrides": [{ "name": CONTAINER, "environment": env }] });
    if spec.cpu_millis.is_some() || spec.memory_mb.is_some() {
        let s = size(spec.cpu_millis, spec.memory_mb);
        overrides["cpu"] = json!(s.cpu.to_string());
        overrides["memory"] = json!(s.memory.to_string());
    }
    let name: String = spec.name.chars().filter(|c| !c.is_control()).take(60).collect();
    let tags = [("wisp-managed", "true"), ("wisp-host", host), ("wisp-sandbox", spec.sandbox_id.as_str()), ("wisp-name", name.as_str())];
    call(
        region,
        "RunTask",
        &json!({
            "cluster": p.cluster,
            "taskDefinition": p.task_definition,
            "launchType": "FARGATE",
            "count": 1,
            "startedBy": STARTED_BY,
            "clientToken": format!("wisp-{}-{}", spec.sandbox_id, &spec.claim_hash.chars().rev().take(16).collect::<String>()),
            "networkConfiguration": { "awsvpcConfiguration": {
                "subnets": p.subnets, "securityGroups": [p.security_group], "assignPublicIp": "ENABLED",
            }},
            "overrides": overrides,
            "tags": tags.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| json!({ "key": k, "value": v })).collect::<Vec<_>>(),
        }),
    )
}

/// One task as `DescribeTasks` says it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Task {
    pub arn: String,
    pub last_status: String,
    pub desired_status: String,
    pub stopped_reason: String,
    /// its network interface (`ElasticNetworkInterface` attachment), once it has one
    pub eni: Option<String>,
    pub tags: BTreeMap<String, String>,
}

impl Task {
    /// The last segment of its ARN: what its log stream is named by.
    pub fn id(&self) -> &str {
        self.arn.rsplit('/').next().unwrap_or(&self.arn)
    }
    pub fn state(&self) -> RemoteState {
        if self.desired_status == "STOPPED" {
            return RemoteState::Gone;
        }
        match self.last_status.as_str() {
            "PROVISIONING" | "PENDING" | "ACTIVATING" => RemoteState::Starting,
            "RUNNING" => RemoteState::Running,
            _ => RemoteState::Gone,
        }
    }
    /// The sandbox it is, when wisp made it (`wisp-managed`).
    pub fn remote(&self) -> Option<RemoteSandbox> {
        (self.tags.get("wisp-managed").map(String::as_str) == Some("true")).then(|| RemoteSandbox {
            id: self.arn.clone(),
            sandbox: self.tags.get("wisp-sandbox").cloned().unwrap_or_default(),
            name: self.tags.get("wisp-name").cloned().unwrap_or_default(),
            host: self.tags.get("wisp-host").cloned().unwrap_or_default(),
            state: self.state(),
        })
    }
}

fn task(v: &Value) -> Option<Task> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let eni = v.get("attachments").and_then(Value::as_array).into_iter().flatten().find_map(|a| {
        a.get("details")?
            .as_array()?
            .iter()
            .find_map(|d| (d.get("name")?.as_str()? == "networkInterfaceId").then(|| d.get("value")?.as_str().map(str::to_owned))?)
    });
    let tags = v
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| Some((t.get("key")?.as_str()?.to_owned(), t.get("value")?.as_str()?.to_owned())))
        .collect();
    let arn = s("taskArn");
    (!arn.is_empty()).then(|| Task {
        arn,
        last_status: s("lastStatus"),
        desired_status: s("desiredStatus"),
        stopped_reason: s("stoppedReason"),
        eni,
        tags,
    })
}

/// `RunTask`'s or `DescribeTasks`' tasks, and the failures it gave (`MISSING`, `RESOURCE:CPU`…) as words.
pub fn parse_tasks(v: &Value) -> (Vec<Task>, Vec<String>) {
    let tasks = v.get("tasks").and_then(Value::as_array).into_iter().flatten().filter_map(task).collect();
    let failures = v
        .get("failures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|f| {
            let r = f.get("reason").and_then(Value::as_str).unwrap_or("unknown");
            match f.get("detail").and_then(Value::as_str) {
                Some(d) => format!("{r}: {d}"),
                None => r.to_owned(),
            }
        })
        .collect();
    (tasks, failures)
}

/// `DescribeTasks` for up to 100 tasks, with their tags.
pub fn describe_tasks(region: &str, cluster: &str, arns: &[String]) -> Call {
    call(region, "DescribeTasks", &json!({ "cluster": cluster, "tasks": arns, "include": ["TAGS"] }))
}

/// `ListTasks` of wisp's running tasks; `next`: the page token.
pub fn list_tasks(region: &str, cluster: &str, next: Option<&str>) -> Call {
    let mut b = json!({ "cluster": cluster, "startedBy": STARTED_BY, "desiredStatus": "RUNNING", "maxResults": 100 });
    if let Some(n) = next {
        b["nextToken"] = json!(n);
    }
    call(region, "ListTasks", &b)
}

/// Its task ARNs and the next page's token.
pub fn parse_list(v: &Value) -> (Vec<String>, Option<String>) {
    let arns = v.get("taskArns").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    (arns, v.get("nextToken").and_then(Value::as_str).map(str::to_owned))
}

pub fn stop_task(region: &str, cluster: &str, arn: &str) -> Call {
    call(region, "StopTask", &json!({ "cluster": cluster, "task": arn, "reason": "wisp: the sandbox was deleted" }))
}

/// `StopTask`'s error for a task that's gone already (no error to the user).
pub fn already_gone(code: &str, message: &str) -> bool {
    code == "InvalidParameterException" && (message.contains("not found") || message.contains("does not exist"))
        || code == "ClusterNotFoundException"
}

pub fn delete_cluster(region: &str, cluster: &str) -> Call {
    call(region, "DeleteCluster", &json!({ "cluster": cluster }))
}

/// Every revision of [`FAMILY`] (`ListTaskDefinitions`), to deregister on teardown.
pub fn list_task_definitions(region: &str) -> Call {
    call(region, "ListTaskDefinitions", &json!({ "familyPrefix": FAMILY, "status": "ACTIVE" }))
}

pub fn parse_task_definitions(v: &Value) -> Vec<String> {
    v.get("taskDefinitionArns").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

pub fn deregister_task_definition(region: &str, arn: &str) -> Call {
    call(region, "DeregisterTaskDefinition", &json!({ "taskDefinition": arn }))
}

#[cfg(test)]
mod tests;
