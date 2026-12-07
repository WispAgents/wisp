//! A sandbox's Cloud Run service (v2 REST). One instance, always on (`minInstanceCount` = `maxInstanceCount` = 1, CPU
//! not throttled), an hour per request (the event stream; the machine link resumes from its cursor when it's cut), as
//! [`RUNTIME_SA`], open to the internet (`invokerIamDisabled`: the box's own bearer is the lock, given in its claim),
//! with only [`CreateSpec::env`] (never a secret: a project viewer reads every env var). Its labels say whose it is;
//! its annotations keep the host and name exactly.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, RemoteState};

use crate::{PORT, Req, setup::runtime_email};

const API: &str = "https://run.googleapis.com/v2";

pub fn parent(project: &str, region: &str) -> String {
    format!("projects/{project}/locations/{region}")
}

/// `wisp-sb-<sandbox id>`: one service per sandbox (a name starts with a letter, ≤ 49 characters).
pub fn service_id(sandbox_id: &str) -> String {
    let id: String = sandbox_id.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).take(40).collect();
    format!("wisp-sb-{id}")
}

/// Whether `name` is a sandbox's service in this destination (never anything else is read or deleted by id).
pub fn ours(project: &str, region: &str, name: &str) -> bool {
    name.strip_prefix(&format!("{}/services/wisp-sb-", parent(project, region)))
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

/// A label value: lowercase letters, digits, `-` and `_`, ≤ 63.
pub fn label(v: &str) -> String {
    v.chars()
        .map(|c| c.to_ascii_lowercase())
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
        .take(63)
        .collect()
}

/// Cloud Run's CPU (1, 2, 4, 6 or 8) and memory (MiB, at least what that CPU needs) for `spec`; 2 and 4 GiB unless
/// it says.
pub fn size(cpu_millis: Option<u32>, memory_mb: Option<u32>) -> (u32, u32) {
    let cpu = [1, 2, 4, 6, 8].into_iter().find(|c| c * 1000 >= cpu_millis.unwrap_or(2000)).unwrap_or(8);
    let least = match cpu {
        1 => 512,
        2 => 1024,
        4 => 2048,
        _ => 4096,
    };
    (cpu, memory_mb.unwrap_or(4096).clamp(least, 32_768))
}

/// `POST …/services?serviceId=wisp-sb-<id>`.
pub fn create_service(project: &str, region: &str, spec: &CreateSpec, image: &str, host: &str) -> Req {
    let env: Vec<Value> = spec.env().into_iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
    let (cpu, mem) = size(spec.cpu_millis, spec.memory_mb);
    let name: String = spec.name.chars().filter(|c| !c.is_control()).take(60).collect();
    let labels = json!({ "wisp-managed": "true", "wisp-host": label(host), "wisp-sandbox": label(&spec.sandbox_id) });
    let body = json!({
        "labels": labels,
        "annotations": { "wisp-host": host, "wisp-name": name },
        "ingress": "INGRESS_TRAFFIC_ALL",
        "invokerIamDisabled": true,
        "template": {
            "labels": labels,
            "serviceAccount": runtime_email(project),
            "executionEnvironment": "EXECUTION_ENVIRONMENT_GEN2",
            "timeout": "3600s",
            "maxInstanceRequestConcurrency": 80,
            "scaling": { "minInstanceCount": 1, "maxInstanceCount": 1 },
            "containers": [{
                "name": "wisp",
                "image": image,
                "ports": [{ "name": "http1", "containerPort": PORT }],
                "env": env,
                "resources": { "limits": { "cpu": cpu.to_string(), "memory": format!("{mem}Mi") }, "cpuIdle": false, "startupCpuBoost": true },
            }],
        },
    });
    Req::json("POST", format!("{API}/{}/services?serviceId={}", parent(project, region), service_id(&spec.sandbox_id)), &body)
}

pub fn get(name: &str) -> Req {
    Req::get(format!("{API}/{name}"))
}

pub fn delete(name: &str) -> Req {
    Req::delete(format!("{API}/{name}"))
}

pub fn list(project: &str, region: &str, page: Option<&str>) -> Req {
    let mut u = format!("{API}/{}/services?pageSize=100", parent(project, region));
    if let Some(p) = page {
        u.push_str("&pageToken=");
        u.push_str(&url::form_urlencoded::byte_serialize(p.as_bytes()).collect::<String>());
    }
    Req::get(u)
}

/// One service as Cloud Run says it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Service {
    pub name: String,
    pub uri: String,
    pub state: RemoteState,
    /// why it failed to deploy, when it did
    pub failure: Option<String>,
    pub labels: BTreeMap<String, String>,
    pub annotations: BTreeMap<String, String>,
}

fn map(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_object)
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect())
        .unwrap_or_default()
}

pub fn parse_service(v: &Value) -> Option<Service> {
    let name = v.get("name")?.as_str()?.to_owned();
    let cond = v.get("terminalCondition");
    let cstate = cond.and_then(|c| c.get("state")).and_then(Value::as_str).unwrap_or_default();
    let reconciling = v.get("reconciling").and_then(Value::as_bool).unwrap_or(false);
    let uri = v.get("uri").and_then(Value::as_str).unwrap_or_default().to_owned();
    let failed = cstate == "CONDITION_FAILED" && !reconciling;
    let state = if failed {
        RemoteState::Gone
    } else if cstate == "CONDITION_SUCCEEDED" && !reconciling && !uri.is_empty() {
        RemoteState::Running
    } else {
        RemoteState::Starting
    };
    Some(Service {
        name,
        uri,
        state,
        failure: failed.then(|| cond.and_then(|c| c.get("message")).and_then(Value::as_str).unwrap_or("it failed to deploy").to_owned()),
        labels: map(v.get("labels")),
        annotations: map(v.get("annotations")),
    })
}

/// `list`'s services and the next page's token.
pub fn parse_list(v: &Value) -> (Vec<Service>, Option<String>) {
    let s = v.get("services").and_then(Value::as_array).into_iter().flatten().filter_map(parse_service).collect();
    (s, v.get("nextPageToken").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned))
}

impl Service {
    /// The sandbox it is, when wisp made it.
    pub fn remote(&self) -> Option<RemoteSandbox> {
        (self.labels.get("wisp-managed").map(String::as_str) == Some("true")).then(|| RemoteSandbox {
            id: self.name.clone(),
            sandbox: self.labels.get("wisp-sandbox").cloned().unwrap_or_default(),
            name: self.annotations.get("wisp-name").cloned().unwrap_or_default(),
            host: self.annotations.get("wisp-host").or_else(|| self.labels.get("wisp-host")).cloned().unwrap_or_default(),
            state: self.state,
        })
    }
}

#[cfg(test)]
mod tests;
