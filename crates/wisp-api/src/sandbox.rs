//! A BYOC sandbox's own wisp (ADR-0192 §3.1–§3.2): started with `WISP_SANDBOX=1` and a claim hash
//! (`WISP_SANDBOX_CLAIM=sha256:<hex>`), it answers nothing but an unauthenticated health check and one claim until
//! the computer that made it claims it over `POST /api/sandbox/claim` with the nonce behind that hash. The claim hands
//! over the bearer every later request carries (`Authorization: Bearer`) and the variables its harness runs start
//! with; none of them was ever in the sandbox's process environment or the provider's control plane. Claimed once,
//! the claim route is gone; unclaimed past the window, `wisp serve` exits.
//!
//! With a gate, the edge ignores every trusted-proxy header (there is no proxy in front of a BYOC sandbox), a bearer
//! stands in for Host and Origin (a cloud URL, or Docker's `127.0.0.1:<host port>`), and a wisp token
//! (`x-wisp-token`: the sandbox's own CLI, its agents) counts only from this sandbox's own loopback.
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use http::{HeaderMap, Method};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::error::ApiError;
use crate::trust::header;

/// How long a sandbox waits for its claim after it starts (ADR-0192 §3.2).
pub const CLAIM_WINDOW_MS: i64 = 5 * 60 * 1000;
/// The claim's path, under `/api`.
pub const CLAIM_PATH: &str = "/api/sandbox/claim";
/// The most a claim's body may be (its env vars and sign-ins).
pub const CLAIM_MAX: usize = 256 * 1024;
/// The shortest bearer a claim may install.
const BEARER_MIN: usize = 32;

/// What a claim hands over: the bearer, and the variables every harness run there starts with (sign-ins as their
/// own variables: `CLAUDE_CODE_OAUTH_TOKEN`).
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// 32 random bytes, hex: `sha256(nonce)` is the sandbox's `WISP_SANDBOX_CLAIM`
    pub nonce: String,
    pub bearer: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

impl std::fmt::Debug for Claim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never its values
        f.debug_struct("Claim").field("env", &self.env.keys().collect::<Vec<_>>()).finish_non_exhaustive()
    }
}

/// Told the variables once a claim is accepted (`wisp serve` hands them to every child: `wisp_proc::set_env`).
pub type OnClaim = Arc<dyn Fn(&BTreeMap<String, String>) + Send + Sync>;

/// The peer a request came from, as the listener saw it (a request extension).
#[derive(Debug, Clone, Copy)]
pub struct PeerAddr(pub SocketAddr);

pub struct SandboxGate {
    /// `sha256(nonce)`, 32 bytes
    hash: [u8; 32],
    started_ms: i64,
    bearer: OnceLock<String>,
    /// claimed: a second claim never gets in
    closed: AtomicBool,
    on_claim: OnClaim,
}

impl std::fmt::Debug for SandboxGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SandboxGate").field("claimed", &self.claimed()).finish_non_exhaustive()
    }
}

/// How a request without a claim gets on in a sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// the bearer: the box set, Host and Origin not checked
    Bearer,
    /// a wisp token from this sandbox's own loopback: as on any wisp
    Local,
    /// `GET /api/health` without either: `{"ok":true}` and nothing about this wisp
    Health,
}

impl SandboxGate {
    /// A gate for `claim` (`sha256:<64 hex>`); None when it isn't one.
    pub fn new(claim: &str, started_ms: i64, on_claim: OnClaim) -> Option<Self> {
        let hash = unhex(claim.trim().strip_prefix("sha256:")?)?.try_into().ok()?;
        Some(Self { hash, started_ms, bearer: OnceLock::new(), closed: AtomicBool::new(false), on_claim })
    }

    pub fn claimed(&self) -> bool {
        self.bearer.get().is_some()
    }

    /// Unclaimed past [`CLAIM_WINDOW_MS`]: `wisp serve` exits (nothing will ever claim it).
    pub fn expired(&self, now_ms: i64) -> bool {
        !self.claimed() && now_ms.saturating_sub(self.started_ms) > CLAIM_WINDOW_MS
    }

    /// Whether `h` carries the claimed bearer (constant time).
    pub fn bearer_ok(&self, h: &HeaderMap) -> bool {
        let Some(want) = self.bearer.get() else { return false };
        header(h, "authorization")
            .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
            .is_some_and(|got| crate::auth::same(got.trim(), want))
    }

    /// How a request gets on, or why it doesn't (401). The claim itself is answered before this.
    pub fn pass(&self, method: &Method, path: &str, h: &HeaderMap, peer: Option<SocketAddr>) -> Result<Pass, ApiError> {
        if self.bearer_ok(h) {
            return Ok(Pass::Bearer);
        }
        if h.contains_key("x-wisp-token") && peer.is_some_and(|p| p.ip().is_loopback()) {
            return Ok(Pass::Local);
        }
        if method == Method::GET && path == "/api/health" {
            return Ok(Pass::Health);
        }
        Err(ApiError::Unauthorized)
    }

    /// `POST /api/sandbox/claim`: once, with the nonce behind the hash, inside the window. A refusal leaves it open
    /// (a stranger who found the URL can't spoil it: 256 random bits aren't guessed); the first good claim closes it.
    pub fn claim(&self, body: &[u8], now_ms: i64) -> Result<(), ApiError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(ApiError::NotFound);
        }
        if now_ms.saturating_sub(self.started_ms) > CLAIM_WINDOW_MS {
            return Err(ApiError::Wire(wisp_kernel::WireError::forbidden("This sandbox's claim window has closed.")));
        }
        let c: Claim = serde_json::from_slice(body).map_err(|_| ApiError::InvalidJson)?;
        let nonce = unhex(&c.nonce).filter(|n| n.len() == 32).ok_or(ApiError::BadToken)?;
        let got: [u8; 32] = Sha256::digest(&nonce).into();
        if !bool::from(got.ct_eq(&self.hash)) {
            return Err(ApiError::BadToken);
        }
        if c.bearer.len() < BEARER_MIN || !c.bearer.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(ApiError::Wire(wisp_kernel::WireError::invalid("A sandbox's bearer is 32 or more printable characters.")));
        }
        if let Some(k) = c.env.keys().find(|k| !env_key_shaped(k)) {
            return Err(ApiError::Wire(wisp_kernel::WireError::invalid(format!("{k} isn't a variable's name."))));
        }
        // two good claims at once: one wins
        if self.closed.swap(true, Ordering::SeqCst) {
            return Err(ApiError::NotFound);
        }
        (self.on_claim)(&c.env);
        let _ = self.bearer.set(c.bearer);
        Ok(())
    }
}

/// Letters, digits and `_`, not starting with a digit, at most 128.
fn env_key_shaped(k: &str) -> bool {
    let mut b = k.bytes();
    k.len() <= 128 && b.next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_') && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let digit = |c: u8| (c as char).to_digit(16).and_then(|d| u8::try_from(d).ok());
    s.as_bytes().chunks(2).map(|p| Some(digit(p[0])? << 4 | digit(p[1])?)).collect()
}

/// `sha256:<hex>` of `nonce`: the hash a sandbox starts with (`WISP_SANDBOX_CLAIM`).
pub fn claim_hash(nonce: &[u8]) -> String {
    format!("sha256:{}", crate::auth::hex(&Sha256::digest(nonce)))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn hm(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, v.parse().unwrap());
        }
        h
    }

    const NONCE: [u8; 32] = [7; 32];
    const BEARER: &str = "wsb_0123abcd_0123456789abcdef0123456789abcdef";

    type Got = Arc<Mutex<Vec<BTreeMap<String, String>>>>;

    fn gate() -> (SandboxGate, Got) {
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        let on: OnClaim = Arc::new(move |env| g.lock().unwrap().push(env.clone()));
        (SandboxGate::new(&claim_hash(&NONCE), 1_000, on).unwrap(), got)
    }

    fn body(nonce: &[u8], bearer: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "nonce": crate::auth::hex(nonce), "bearer": bearer, "env": { "CLAUDE_CODE_OAUTH_TOKEN": "sk-ant-oat01-x" }
        }))
        .unwrap()
    }

    /// ADR-0192 edge case: the claim needs the nonce behind the hash, works once, and closes after its window.
    #[test]
    fn claim_is_single_use_requires_nonce_and_closes_after_window() {
        // a wrong nonce is refused and changes nothing: a stranger can't spoil the claim
        let (g, got) = gate();
        assert!(matches!(g.claim(&body(&[8; 32], BEARER), 2_000), Err(ApiError::BadToken)));
        assert!(!g.claimed() && got.lock().unwrap().is_empty());

        // the right one, once: the bearer opens, the env is handed over, a second claim finds nothing
        assert!(!g.bearer_ok(&hm(&[("authorization", &format!("Bearer {BEARER}"))])), "nothing before the claim");
        g.claim(&body(&NONCE, BEARER), 2_000).unwrap();
        assert!(g.claimed());
        assert_eq!(got.lock().unwrap()[0].get("CLAUDE_CODE_OAUTH_TOKEN").map(String::as_str), Some("sk-ant-oat01-x"));
        assert!(g.bearer_ok(&hm(&[("authorization", &format!("Bearer {BEARER}"))])));
        assert!(!g.bearer_ok(&hm(&[("authorization", "Bearer wsb_0123abcd_0123456789abcdef0123456789abcdeX")])));
        let other = SandboxGate::new(&claim_hash(&[9; 32]), 0, Arc::new(|_| {})).unwrap();
        assert!(!other.bearer_ok(&hm(&[("authorization", &format!("Bearer {BEARER}"))])), "another box's bearer");
        assert!(matches!(g.claim(&body(&NONCE, "wsb_another_0123456789abcdef0123456789abcdef"), 2_100), Err(ApiError::NotFound)));
        assert!(g.bearer_ok(&hm(&[("authorization", &format!("Bearer {BEARER}"))])), "the first bearer stays");

        // past the window: refused, and the box says it should exit
        let (g, _) = gate();
        assert!(!g.expired(1_000 + CLAIM_WINDOW_MS));
        assert!(g.expired(1_001 + CLAIM_WINDOW_MS));
        assert!(g.claim(&body(&NONCE, BEARER), 1_001 + CLAIM_WINDOW_MS).is_err());

        // a short bearer: refused, still open
        let (g, _) = gate();
        assert!(g.claim(&body(&NONCE, "short"), 2_000).is_err());
        assert!(!g.claimed());
        assert!(SandboxGate::new("sha256:zz", 0, Arc::new(|_| {})).is_none());
        assert!(SandboxGate::new("md5:00", 0, Arc::new(|_| {})).is_none());
    }

    #[test]
    fn without_the_bearer_only_health_and_local_tokens_pass() {
        let (g, _) = gate();
        g.claim(&body(&NONCE, BEARER), 2_000).unwrap();
        let remote: SocketAddr = "203.0.113.9:5000".parse().unwrap();
        let local: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let none = hm(&[("host", "127.0.0.1:4477")]);
        assert_eq!(g.pass(&Method::GET, "/api/health", &none, Some(remote)).unwrap(), Pass::Health);
        assert!(matches!(g.pass(&Method::GET, "/api/events", &none, Some(remote)), Err(ApiError::Unauthorized)));
        assert!(matches!(g.pass(&Method::POST, "/api/cmd", &none, Some(local)), Err(ApiError::Unauthorized)), "no token, even local");
        let tok = hm(&[("x-wisp-token", "t")]);
        assert_eq!(g.pass(&Method::POST, "/api/cmd", &tok, Some(local)).unwrap(), Pass::Local);
        assert!(matches!(g.pass(&Method::POST, "/api/cmd", &tok, Some(remote)), Err(ApiError::Unauthorized)), "a token from outside");
        let b = hm(&[("authorization", &format!("Bearer {BEARER}"))]);
        assert_eq!(g.pass(&Method::POST, "/api/cmd", &b, Some(remote)).unwrap(), Pass::Bearer);
    }
}
