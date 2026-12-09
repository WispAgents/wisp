//! A sandbox's container group (ARM `Microsoft.ContainerInstance/containerGroups`, api 2023-05-01): one Linux
//! container, never restarted (`restartPolicy: Never`: past its deadline wisp exits, the group stops and its billing
//! with it), a public IP with only the wisp port, no managed identity, and only [`CreateSpec::env`] (never a secret: an
//! ARM Reader sees every env var). Its tags say whose it is. The box's wisp prints its certificate's pin to its log,
//! read back through ARM ([`logs`]): only the subscription can read it.

use serde_json::{Value, json};
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, RemoteState, pin_from_line};

use crate::{ARM, CONTAINER, PORT, Req};

const API: &str = "api-version=2023-05-01";
/// Every sandbox's group name starts with it.
pub const PREFIX: &str = "wisp-sb-";

fn groups(sub: &str, group: &str) -> String {
    format!("/subscriptions/{sub}/resourceGroups/{group}/providers/Microsoft.ContainerInstance/containerGroups")
}

/// `wisp-sb-<sandbox id>`: one group per sandbox (lowercase letters, digits and `-`, ≤ 63).
pub fn group_name(sandbox_id: &str) -> String {
    let id: String = sandbox_id.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).take(40).collect();
    format!("{PREFIX}{id}")
}

/// The group's ARM id: what the provider calls it by.
pub fn group_id(sub: &str, group: &str, sandbox_id: &str) -> String {
    format!("{}/{}", groups(sub, group), group_name(sandbox_id))
}

/// Whether `id` is a sandbox's group in this destination (ARM ids are case-insensitive; nothing else is ever read or
/// deleted by id).
pub fn ours(sub: &str, group: &str, id: &str) -> bool {
    let prefix = format!("{}/{PREFIX}", groups(sub, group));
    id.len() > prefix.len()
        && id.is_char_boundary(prefix.len())
        && id[..prefix.len()].eq_ignore_ascii_case(&prefix)
        && id[prefix.len()..].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// ACI's CPU (cores, one decimal, 1 to 4) and memory (GB, one decimal, 1 to 16) for `spec`; 2 and 4 unless it says.
pub fn size(cpu_millis: Option<u32>, memory_mb: Option<u32>) -> (f64, f64) {
    // in tenths, rounded up: never less than asked
    let tenths = |n: u32, per: u64| f64::from(u32::try_from((u64::from(n) * 10).div_ceil(per)).unwrap_or(u32::MAX)) / 10.0;
    let cpu = tenths(cpu_millis.unwrap_or(2000), 1000).clamp(1.0, 4.0);
    let mem = tenths(memory_mb.unwrap_or(4096), 1024).clamp(1.0, 16.0);
    (cpu, mem)
}

/// `PUT …/containerGroups/wisp-sb-<id>`.
pub fn create_group(sub: &str, group: &str, location: &str, spec: &CreateSpec, image: &str, host: &str) -> Req {
    let env: Vec<Value> = spec.env().into_iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
    let (cpu, mem) = size(spec.cpu_millis, spec.memory_mb);
    let name: String = spec.name.chars().filter(|c| !c.is_control()).take(60).collect();
    let body = json!({
        "location": location,
        "tags": { "wisp-managed": "true", "wisp-host": host, "wisp-sandbox": spec.sandbox_id, "wisp-name": name },
        "properties": {
            "osType": "Linux",
            "sku": "Standard",
            "restartPolicy": "Never",
            "ipAddress": { "type": "Public", "ports": [{ "protocol": "TCP", "port": PORT }] },
            "containers": [{
                "name": CONTAINER,
                "properties": {
                    "image": image,
                    "ports": [{ "protocol": "TCP", "port": PORT }],
                    "environmentVariables": env,
                    "resources": { "requests": { "cpu": cpu, "memoryInGB": mem } },
                },
            }],
        },
    });
    Req::json("PUT", format!("{ARM}{}?{API}", group_id(sub, group, &spec.sandbox_id)), &body)
}

pub fn get(id: &str) -> Req {
    Req::get(format!("{ARM}{id}?{API}"))
}

pub fn delete(id: &str) -> Req {
    Req::delete(format!("{ARM}{id}?{API}"))
}

pub fn list(sub: &str, group: &str) -> Req {
    Req::get(format!("{ARM}{}?{API}", groups(sub, group)))
}

/// A list's next page, only when it's ARM's own (never a URL an answer could point the bearer elsewhere with).
pub fn next(link: &str) -> Option<Req> {
    link.starts_with(&format!("{ARM}/subscriptions/")).then(|| Req::get(link.to_owned()))
}

/// The container's whole log: its first lines hold the pin.
pub fn logs(id: &str) -> Req {
    Req::get(format!("{ARM}{id}/containers/{CONTAINER}/logs?{API}"))
}

/// The first pin line in a log answer (`{"content": "…"}`): the box prints it once, before anything else runs there.
pub fn parse_pin(v: &Value) -> Option<String> {
    v.get("content")?.as_str()?.lines().find_map(pin_from_line)
}

/// A log answer's last `n` lines, to say why a box stopped.
pub fn tail(v: &Value, n: usize) -> String {
    let lines: Vec<&str> = v.get("content").and_then(Value::as_str).unwrap_or_default().lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// One container group as ARM says it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Group {
    pub id: String,
    pub ip: Option<String>,
    pub state: RemoteState,
    /// why it failed or stopped, when it did
    pub failure: Option<String>,
    pub tags: serde_json::Map<String, Value>,
}

fn s<'a>(v: Option<&'a Value>, path: &[&str]) -> &'a str {
    path.iter().try_fold(v, |v, k| Some(v?.get(k))).flatten().and_then(Value::as_str).unwrap_or_default()
}

pub fn parse_group(v: &Value) -> Option<Group> {
    let id = v.get("id")?.as_str()?.to_owned();
    let props = v.get("properties");
    let provisioning = s(props, &["provisioningState"]);
    let group_state = s(props, &["instanceView", "state"]);
    let container = props.and_then(|p| p.get("containers")).and_then(Value::as_array).and_then(|c| c.first());
    let view = container.and_then(|c| c.get("properties")).and_then(|p| p.get("instanceView"));
    let current = s(view, &["currentState", "state"]);
    let warning = view
        .and_then(|v| v.get("events"))
        .and_then(Value::as_array)
        .and_then(|e| e.iter().rev().find(|e| s(Some(e), &["type"]) == "Warning"))
        .map(|e| s(Some(e), &["message"]).to_owned())
        .filter(|m| !m.is_empty());
    let ip = Some(s(props, &["ipAddress", "ip"]).to_owned()).filter(|ip| !ip.is_empty());
    let stopped = matches!(group_state, "Stopped" | "Terminated") || current == "Terminated";
    let (state, failure) = if provisioning == "Failed" {
        (RemoteState::Gone, Some(warning.unwrap_or_else(|| "Azure couldn't make it".to_owned())))
    } else if stopped {
        let detail = s(view, &["currentState", "detailStatus"]);
        (RemoteState::Gone, Some(if detail.is_empty() { "it stopped".to_owned() } else { format!("it stopped: {detail}") }))
    } else if provisioning == "Succeeded" && ip.is_some() && matches!(group_state, "Running" | "") && matches!(current, "Running" | "") {
        (RemoteState::Running, None)
    } else {
        (RemoteState::Starting, None)
    };
    let tags = v.get("tags").and_then(Value::as_object).cloned().unwrap_or_default();
    Some(Group { id, ip, state, failure, tags })
}

/// `list`'s groups and its next page's link.
pub fn parse_list(v: &Value) -> (Vec<Group>, Option<String>) {
    let g = v.get("value").and_then(Value::as_array).into_iter().flatten().filter_map(parse_group).collect();
    (g, v.get("nextLink").and_then(Value::as_str).filter(|l| !l.is_empty()).map(str::to_owned))
}

impl Group {
    fn tag(&self, k: &str) -> String {
        self.tags.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// The sandbox it is, when wisp made it.
    pub fn remote(&self) -> Option<RemoteSandbox> {
        (self.tag("wisp-managed") == "true").then(|| RemoteSandbox {
            id: self.id.clone(),
            sandbox: self.tag("wisp-sandbox"),
            name: self.tag("wisp-name"),
            host: self.tag("wisp-host"),
            state: self.state,
        })
    }
}

#[cfg(test)]
mod tests;
