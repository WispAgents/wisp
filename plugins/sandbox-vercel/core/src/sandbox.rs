//! A sandbox on Vercel Sandbox (REST, as `@vercel/sandbox` calls it): created with only wisp's port, a timeout that
//! ends it at its deadline (Vercel stops it; it isn't persistent, so stopped is gone), its tags saying whose it is and
//! only [`CreateSpec::env`]; then one detached command that installs this wisp's exact version (unless the image
//! already has `wisp`) and serves on the port Vercel's edge routes to.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, RemoteState};

use crate::{API, PORT, PREFIX, Req, Scope};

/// `wisp-sb-<sandbox id>`: one sandbox per wisp sandbox.
pub fn name(sandbox_id: &str) -> String {
    let id: String = sandbox_id.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).take(40).collect();
    format!("{PREFIX}{id}")
}

/// Whether `name` is a wisp sandbox's (nothing else is ever read or deleted by name).
pub fn ours(name: &str) -> bool {
    name.strip_prefix(PREFIX).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

/// vCPUs for `spec` (Vercel gives 2 GB each): enough for both what it asks, 1, 2, 4 or 8; 2 unless it says.
pub fn vcpus(cpu_millis: Option<u32>, memory_mb: Option<u32>) -> u32 {
    let need = cpu_millis.unwrap_or(2000).div_ceil(1000).max(memory_mb.unwrap_or(0).div_ceil(2048));
    [1, 2, 4, 8].into_iter().find(|&c| c >= need).unwrap_or(8)
}

/// How long it runs: until its deadline, at least 5 minutes, at most `max_ms` (the plan's cap); `max_ms` with no
/// deadline.
pub fn timeout_ms(deadline_ms: Option<i64>, now_ms: i64, max_ms: i64) -> i64 {
    deadline_ms.map_or(max_ms, |d| d.saturating_sub(now_ms)).clamp(300_000, max_ms.max(300_000))
}

fn tag(v: &str) -> String {
    v.chars().filter(|c| !c.is_control()).take(60).collect()
}

/// `POST /v3/sandboxes`.
pub fn create(scope: &Scope, project_id: &str, spec: &CreateSpec, image: &str, host: &str, timeout_ms: i64) -> Req {
    let body = json!({
        "projectId": project_id,
        "name": name(&spec.sandbox_id),
        "ports": [PORT],
        "timeout": timeout_ms,
        "resources": { "vcpus": vcpus(spec.cpu_millis, spec.memory_mb) },
        "image": image,
        "persistent": false,
        "env": spec.env(),
        "tags": { "wisp-managed": "true", "wisp-host": tag(host), "wisp-sandbox": tag(&spec.sandbox_id), "wisp-name": tag(&spec.name) },
    });
    Req::json("POST", scope.on(&format!("{API}/v3/sandboxes")), &body)
}

pub fn get(scope: &Scope, project_id: &str, name: &str) -> Req {
    Req::get(scope.on(&format!("{API}/v2/sandboxes/{name}?projectId={project_id}")))
}

pub fn delete(scope: &Scope, project_id: &str, name: &str) -> Req {
    Req::delete(scope.on(&format!("{API}/v2/sandboxes/{name}?projectId={project_id}")))
}

pub fn list(scope: &Scope, project_id: &str, cursor: Option<&str>) -> Req {
    let mut u = format!("{API}/v2/sandboxes?project={project_id}&limit=100&namePrefix={PREFIX}");
    if let Some(c) = cursor.filter(|c| c.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'='))) {
        u.push_str("&cursor=");
        u.push_str(c);
    }
    Req::get(scope.on(&u))
}

/// What installs and starts wisp: `wisp` from the image when it has one, else this exact version from npm into the
/// user's home (no sudo), its log kept for when it fails.
pub fn script(version: &str) -> String {
    let v: String = version.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')).collect();
    format!(
        "set -e\nif ! command -v wisp >/dev/null 2>&1; then\n  npm install --prefix \"$HOME/.wisp-agents\" --no-fund --no-audit wisp-agents@{v} >/tmp/wisp-install.log 2>&1\n  PATH=\"$HOME/.wisp-agents/node_modules/.bin:$PATH\"\nfi\nexec wisp serve --port {PORT}\n"
    )
}

/// `POST /v2/sandboxes/sessions/<session>/cmd`, detached (not `wait`): wisp starts and keeps running.
pub fn start(scope: &Scope, session: &str, spec: &CreateSpec, version: &str) -> Req {
    let body = json!({ "command": "sh", "args": ["-c", script(version)], "env": spec.env(), "sudo": false });
    Req::json("POST", scope.on(&format!("{API}/v2/sandboxes/sessions/{session}/cmd")), &body)
}

/// One sandbox as Vercel says it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sandbox {
    pub name: String,
    pub session: String,
    pub state: RemoteState,
    /// what Vercel said about it ending (`stopReason`), or its status
    pub status: String,
    /// `https://<subdomain>.vercel.run` for wisp's port, when Vercel said
    pub url: Option<String>,
    pub tags: BTreeMap<String, String>,
}

fn state_of(status: &str) -> RemoteState {
    match status {
        "running" => RemoteState::Running,
        "stopping" | "stopped" | "failed" | "aborted" => RemoteState::Gone,
        _ => RemoteState::Starting,
    }
}

/// Wisp's port's address: the route's, only on Vercel's own `*.vercel.run`.
fn route(v: &Value) -> Option<String> {
    let r = v.get("routes")?.as_array()?.iter().find(|r| r.get("port").and_then(Value::as_u64) == Some(u64::from(PORT)))?;
    let url = match r.get("url").and_then(Value::as_str) {
        Some(u) if u.starts_with("https://") => u.trim_end_matches('/').to_owned(),
        _ => format!("https://{}.vercel.run", r.get("subdomain")?.as_str()?),
    };
    let host = url.strip_prefix("https://")?;
    (host.ends_with(".vercel.run") && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))).then_some(url)
}

/// A sandbox from `create` or `get` (`{sandbox, session, routes}`), or one from a list (the sandbox alone).
pub fn parse(v: &Value) -> Option<Sandbox> {
    let sb = v.get("sandbox").unwrap_or(v);
    let session = v.get("session");
    let name = sb.get("name")?.as_str()?.to_owned();
    let status = session.and_then(|s| s.get("status")).or_else(|| sb.get("status")).and_then(Value::as_str).unwrap_or_default();
    let reason = session.and_then(|s| s.get("stopReason")).and_then(Value::as_str).unwrap_or_default();
    let tags = sb
        .get("tags")
        .and_then(Value::as_object)
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect())
        .unwrap_or_default();
    Some(Sandbox {
        name,
        session: session
            .and_then(|s| s.get("id"))
            .or_else(|| sb.get("currentSessionId"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        state: state_of(status),
        status: if reason.is_empty() { status.to_owned() } else { format!("{status}: {reason}") },
        url: route(v),
        tags,
    })
}

/// A list's sandboxes and its next page's cursor.
pub fn parse_list(v: &Value) -> (Vec<Sandbox>, Option<String>) {
    let s = v.get("sandboxes").and_then(Value::as_array).into_iter().flatten().filter_map(parse).collect();
    let next = v.get("pagination").and_then(|p| p.get("next")).and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_owned);
    (s, next)
}

impl Sandbox {
    /// The sandbox it is, when wisp made it.
    pub fn remote(&self) -> Option<RemoteSandbox> {
        let t = |k: &str| self.tags.get(k).cloned().unwrap_or_default();
        (t("wisp-managed") == "true" && ours(&self.name)).then(|| RemoteSandbox {
            id: self.name.clone(),
            sandbox: t("wisp-sandbox"),
            name: t("wisp-name"),
            host: t("wisp-host"),
            state: self.state,
        })
    }
}

#[cfg(test)]
mod tests;
