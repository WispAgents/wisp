//! wisp.sandbox-gcp's pure half (ADR-0192 §6.6): every Google Cloud request the provider sends, built here, and every
//! answer read back. Sans-IO: the host adds the access token ([`creds`] says how to get one), sends through the
//! kernel's `Net`, and reads gcloud's files itself.
//!
//! A sandbox is one Cloud Run service ([`run::create_service`]): Google's edge serves its HTTPS (no pin: the web's CAs
//! vouch for `*.run.app`), it runs as [`RUNTIME_SA`], an account with no role at all, so nothing in the box can act
//! as the user's project, and it's made with nothing secret (`services.get` shows every env var to a project viewer).

pub mod creds;
pub mod run;
pub mod setup;

use serde_json::Value;

/// The image a sandbox runs unless the destination names another: Cloud Run pulls Docker Hub, not ghcr.io.
pub const IMAGE: &str = "docker.io/wispagents/sandbox:slim";
/// The account every sandbox runs as: made by setup, granted nothing.
pub const RUNTIME_SA: &str = "wisp-sandbox-runtime";
/// What the token is asked for: Cloud Run, IAM and Service Usage are all `cloud-platform`.
pub const SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
pub const TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
/// The port wisp listens on in the container (Cloud Run sets `PORT` to it).
pub const PORT: u16 = 4477;
/// The region a destination uses unless it says.
pub const REGION: &str = "us-central1";

/// One request to Google, without its `authorization` (the host adds the bearer).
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
    pub fn form(url: String, body: String) -> Self {
        Self {
            method: "POST",
            url,
            headers: vec![("content-type".into(), "application/x-www-form-urlencoded".into())],
            body: body.into_bytes(),
        }
    }
}

/// A region as Google names them (`us-central1`, `europe-west4`): it goes into hostnames and paths.
pub fn region_ok(r: &str) -> Result<&str, String> {
    let ok = !r.is_empty() && r.len() <= 32 && r.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok { Ok(r) } else { Err(format!("{r:?} isn't a Google Cloud region (like us-central1).")) }
}

/// A project id (`my-proj-123`, or a domain-scoped `example.com:proj`): it goes into paths.
pub fn project_ok(p: &str) -> Result<&str, String> {
    let ok = (4..=63).contains(&p.len())
        && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.' | b':'))
        && p.bytes().next().is_some_and(|b| b.is_ascii_lowercase());
    if ok { Ok(p) } else { Err(format!("{p:?} isn't a Google Cloud project id.")) }
}

/// An error Google answered: its status (`ALREADY_EXISTS`, `PERMISSION_DENIED`) and message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcpError {
    pub http: u16,
    pub status: String,
    pub message: String,
}

impl GcpError {
    pub fn said(&self) -> String {
        let m: String = self.message.chars().take(400).collect();
        if m.is_empty() { format!("{} (HTTP {})", self.status, self.http) } else { format!("{m} ({})", self.status) }
    }
    /// The key may not do this, or isn't a key.
    pub fn denied(&self) -> bool {
        matches!(self.http, 401 | 403) || matches!(self.status.as_str(), "PERMISSION_DENIED" | "UNAUTHENTICATED")
    }
}

/// An answer's error, if it is one: Google's `{"error": {code, status, message}}`, or OAuth's `{error, error_description}`.
pub fn error_of(http: u16, body: &[u8]) -> Option<GcpError> {
    if (200..300).contains(&http) {
        return None;
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let e = v.get("error");
    let status = match e {
        Some(Value::String(s)) => s.clone(),
        Some(o) => o.get("status").and_then(Value::as_str).unwrap_or_default().to_owned(),
        None => String::new(),
    };
    let message = e
        .and_then(|o| o.get("message"))
        .or_else(|| v.get("error_description"))
        .and_then(Value::as_str)
        .map_or_else(|| String::from_utf8_lossy(body).chars().take(200).collect(), str::to_owned);
    Some(GcpError { http, status: if status.is_empty() { format!("HTTP{http}") } else { status }, message })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_into_urls_only_when_they_look_like_one() {
        assert!(region_ok("europe-west4").is_ok() && region_ok("x/../y").is_err() && region_ok("").is_err());
        assert!(project_ok("my-proj-123").is_ok() && project_ok("example.com:proj").is_ok());
        for bad in ["My-Proj", "a/b", "abc", "1proj", "p?x=1"] {
            assert!(project_ok(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn errors_read_from_google_and_oauth_answers() {
        let e = error_of(409, br#"{"error":{"code":409,"status":"ALREADY_EXISTS","message":"exists"}}"#).unwrap();
        assert_eq!((e.status.as_str(), e.said().as_str(), e.denied()), ("ALREADY_EXISTS", "exists (ALREADY_EXISTS)", false));
        let o = error_of(400, br#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#).unwrap();
        assert_eq!((o.status.as_str(), o.message.as_str()), ("invalid_grant", "Token has been expired or revoked."));
        assert!(error_of(403, br#"{"error":{"code":403,"status":"PERMISSION_DENIED","message":"no"}}"#).unwrap().denied());
        assert_eq!(error_of(502, b"bad gateway").unwrap().status, "HTTP502");
        assert!(error_of(200, b"{}").is_none());
    }
}
