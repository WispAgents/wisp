//! wisp.sandbox-cloudflare's pure half (ADR-0192 §6.2): every Cloudflare API request the provider sends, built here,
//! and every answer read back, plus the router Worker it uploads ([`script`]) and the calls to it ([`router`]).
//! Sans-IO: the host adds the bearer and sends through the kernel's `Net`.
//!
//! A sandbox is one Durable Object of the router Worker, holding one container of the account's container
//! application ([`api::make_app`]). Its traffic goes through the router at `<router>.<subdomain>.workers.dev/sb/<id>`
//! (Cloudflare's edge serves the TLS: no pin), its wisp checks the bearer it's claimed with, and it holds nothing
//! secret. The router's control calls take a secret derived from the API token ([`router_secret`]), so nothing secret
//! is kept anywhere but the user's own token.

pub mod api;
pub mod router;
pub mod script;

use std::fmt::Write as _;

use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;

pub const API: &str = "https://api.cloudflare.com/client/v4";
/// The router Worker's name, its Durable Object classes and the container application's.
pub const SCRIPT: &str = "wisp-sandbox-router";
pub const BOX_CLASS: &str = "WispBox";
pub const LIST_CLASS: &str = "WispList";
pub const APP: &str = "wisp-sandbox";
/// The image each sandbox runs unless the destination names another (Cloudflare pulls Docker Hub, not ghcr or ECR
/// Public).
pub const IMAGE: &str = "docker.io/wispagents/sandbox:slim";
/// Each container's size unless the destination says (`standard-3`: 2 vCPU, 8 GiB, 16 GB disk).
pub const INSTANCE: &str = "standard-3";

/// One request to Cloudflare, without its `authorization` (the host adds the bearer).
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

/// An account id: 32 lowercase hex.
pub fn account_ok(s: &str) -> Result<&str, String> {
    let ok = s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok { Ok(s) } else { Err(format!("{s:?} isn't a Cloudflare account id (32 hex).")) }
}

/// An instance type (`lite`, `basic`, `standard-1` … `standard-4`).
pub fn instance_ok(s: &str) -> Result<&str, String> {
    if matches!(s, "lite" | "basic" | "standard-1" | "standard-2" | "standard-3" | "standard-4") {
        Ok(s)
    } else {
        Err(format!("{s:?} isn't a Cloudflare container instance type (lite, basic, standard-1 to standard-4)."))
    }
}

/// The router's control secret: HMAC-SHA256 of the account under the API token. Never stored: made again from the
/// token whenever it's needed, and uploaded as the Worker's secret at setup (a new token means setting up again).
pub fn router_secret(token: &str, account: &str) -> String {
    let Ok(mut m) = Hmac::<Sha256>::new_from_slice(token.as_bytes()) else { return String::new() };
    m.update(b"wisp-sandbox-router/");
    m.update(account.as_bytes());
    m.finalize().into_bytes().iter().fold(String::with_capacity(64), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// An error Cloudflare answered: its first code and message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfError {
    pub http: u16,
    pub code: i64,
    pub message: String,
}

impl CfError {
    pub fn said(&self) -> String {
        let m: String = self.message.chars().take(400).collect();
        if self.code == 0 { format!("{m} (HTTP {})", self.http) } else { format!("{m} ({})", self.code) }
    }
    /// The token may not do this, or isn't one (`10000`: authentication error; `9109`: invalid token).
    pub fn denied(&self) -> bool {
        matches!(self.http, 401 | 403) || matches!(self.code, 10000 | 9109)
    }
}

/// An answer's error, if it is one: the v4 envelope's `success: false` with `errors`, or a non-2xx status.
pub fn error_of(http: u16, body: &[u8]) -> Option<CfError> {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let failed = v.get("success").and_then(Value::as_bool) == Some(false);
    if (200..300).contains(&http) && !failed {
        return None;
    }
    let first = v.get("errors").and_then(Value::as_array).and_then(|e| e.first());
    let code = first.and_then(|e| e.get("code")).and_then(Value::as_i64).unwrap_or(0);
    let message = first
        .and_then(|e| e.get("message"))
        .or_else(|| v.get("error"))
        .and_then(Value::as_str)
        .map_or_else(|| String::from_utf8_lossy(body).chars().take(200).collect(), str::to_owned);
    Some(CfError { http, code, message })
}

/// The envelope's `result` (or the whole answer when it has none: the router's own answers).
pub fn result(v: &Value) -> &Value {
    v.get("result").unwrap_or(v)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn names_and_the_router_secret() {
        assert!(account_ok(&"a".repeat(32)).is_ok() && account_ok("x").is_err() && account_ok(&"A".repeat(32)).is_err());
        assert!(instance_ok("standard-3").is_ok() && instance_ok("huge").is_err());
        let s = router_secret("tok", &"a".repeat(32));
        assert_eq!(s.len(), 64);
        assert_eq!(s, router_secret("tok", &"a".repeat(32)), "the same token makes the same secret");
        assert_ne!(s, router_secret("tok2", &"a".repeat(32)));
        assert_ne!(s, router_secret("tok", &"b".repeat(32)));
    }

    #[test]
    fn errors_read_from_the_v4_envelope() {
        let e = error_of(403, br#"{"success":false,"errors":[{"code":10000,"message":"Authentication error"}]}"#).unwrap();
        assert_eq!((e.code, e.said().as_str(), e.denied()), (10000, "Authentication error (10000)", true));
        let soft = error_of(200, br#"{"success":false,"errors":[{"code":10007,"message":"no subdomain"}]}"#).unwrap();
        assert_eq!(soft.code, 10007, "a 200 that says it failed is an error");
        assert_eq!(error_of(401, br#"{"error":"unauthorized"}"#).unwrap().message, "unauthorized");
        assert!(error_of(200, br#"{"success":true,"result":{}}"#).is_none());
        assert_eq!(result(&serde_json::json!({"result":{"a":1}}))["a"], 1);
    }
}
