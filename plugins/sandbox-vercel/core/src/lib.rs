//! wisp.sandbox-vercel's pure half (ADR-0192 §6.3): every Vercel request the provider sends, built here, and every
//! answer read back. Sans-IO: the host adds the bearer (the user's access token) and sends through the kernel's `Net`.
//!
//! A sandbox is one Vercel Sandbox ([`sandbox::create`]), a Firecracker microVM in the user's own team and project,
//! exposing only wisp's port behind Vercel's HTTPS edge (`*.vercel.run`: the web's CAs vouch for it, no pin). It starts
//! from Vercel's own image and runs one detached command ([`sandbox::start`]) that installs this wisp's exact version
//! and serves; it holds nothing secret (the env and the command are what any team member can read).

pub mod sandbox;
pub mod setup;

use serde_json::Value;

pub const API: &str = "https://api.vercel.com";
/// The image a sandbox runs unless the destination names another (Vercel's own registry only).
pub const IMAGE: &str = "vercel/sandbox/universal";
/// The project sandboxes belong to unless the destination names one.
pub const PROJECT: &str = "wisp-sandboxes";
/// Every sandbox's name starts with it.
pub const PREFIX: &str = "wisp-sb-";
/// The port wisp listens on.
pub const PORT: u16 = 4477;

/// One request to Vercel, without its `authorization` (the host adds the bearer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Req {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    pub fn get(url: String) -> Self {
        Self { method: "GET", url, headers: Vec::new(), body: Vec::new() }
    }
    pub fn delete(url: String) -> Self {
        Self { method: "DELETE", url, headers: Vec::new(), body: Vec::new() }
    }
    pub fn json(method: &'static str, url: String, body: &Value) -> Self {
        Self { method, url, headers: vec![("content-type".into(), "application/json".into())], body: body.to_string().into_bytes() }
    }
}

/// Where the calls are made: a team (its `team_…` id or its slug), or the token's own account.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scope(pub Option<String>);

impl Scope {
    /// The query that says it (`teamId=…` or `slug=…`), empty for the token's own account.
    pub fn query(&self) -> String {
        match &self.0 {
            Some(t) if t.starts_with("team_") => format!("teamId={t}"),
            Some(s) => format!("slug={s}"),
            None => String::new(),
        }
    }

    /// `url` with the scope added to its query.
    pub fn on(&self, url: &str) -> String {
        let q = self.query();
        if q.is_empty() {
            url.to_owned()
        } else if url.contains('?') {
            format!("{url}&{q}")
        } else {
            format!("{url}?{q}")
        }
    }
}

fn name_like(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// A team id or slug: it goes into queries.
pub fn team_ok(s: &str) -> Result<&str, String> {
    if name_like(s, 64) { Ok(s) } else { Err(format!("{s:?} isn't a Vercel team (its id or slug).")) }
}

/// A project name or id: it goes into paths and queries.
pub fn project_ok(s: &str) -> Result<&str, String> {
    if name_like(s, 100) { Ok(s) } else { Err(format!("{s:?} isn't a Vercel project name (letters, digits, - _ .).")) }
}

/// An error Vercel answered: its code (`forbidden`, `not_found`) and message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VercelError {
    pub http: u16,
    pub code: String,
    pub message: String,
}

impl VercelError {
    pub fn said(&self) -> String {
        let m: String = self.message.chars().take(400).collect();
        if m.is_empty() { format!("{} (HTTP {})", self.code, self.http) } else { format!("{m} ({})", self.code) }
    }
    /// The token may not do this, or isn't one.
    pub fn denied(&self) -> bool {
        matches!(self.http, 401 | 403) || matches!(self.code.as_str(), "forbidden" | "invalid_token" | "not_authorized")
    }
}

/// An answer's error, if it is one: Vercel's `{"error": {code, message}}`.
pub fn error_of(http: u16, body: &[u8]) -> Option<VercelError> {
    if (200..300).contains(&http) {
        return None;
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let e = v.get("error");
    let code = e.and_then(|e| e.get("code")).and_then(Value::as_str).unwrap_or_default().to_owned();
    let message = e
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .map_or_else(|| String::from_utf8_lossy(body).chars().take(200).collect(), str::to_owned);
    Some(VercelError { http, code: if code.is_empty() { format!("HTTP{http}") } else { code }, message })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_scope_is_a_team_id_or_a_slug() {
        assert_eq!(Scope(Some("team_abc".into())).on("https://x/v2/sandboxes"), "https://x/v2/sandboxes?teamId=team_abc");
        assert_eq!(Scope(Some("acme".into())).on("https://x/a?b=1"), "https://x/a?b=1&slug=acme");
        assert_eq!(Scope(None).on("https://x/a"), "https://x/a");
        assert!(team_ok("acme-inc").is_ok() && team_ok("a&b").is_err() && team_ok("").is_err());
        assert!(project_ok("wisp-sandboxes").is_ok() && project_ok("a/b").is_err());
    }

    #[test]
    fn errors_read_from_vercel_answers() {
        let e = error_of(403, br#"{"error":{"code":"forbidden","message":"Not authorized"}}"#).unwrap();
        assert_eq!((e.code.as_str(), e.said().as_str(), e.denied()), ("forbidden", "Not authorized (forbidden)", true));
        assert_eq!(error_of(502, b"bad gateway").unwrap().code, "HTTP502");
        assert!(error_of(200, b"{}").is_none());
    }
}
