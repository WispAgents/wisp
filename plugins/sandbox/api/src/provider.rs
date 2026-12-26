//! `sandbox.provider@1` (ADR-0192 §2): where a sandbox runs. wisp.grid-client's grid is one; a user's own Docker or
//! cloud account (with their own keys) is another. A provider makes, lists, probes and removes sandboxes; everything
//! after a sandbox exists (the claim, the seed, the task, its sync) is wisp.sandbox's and the same for every one.
//!
//! A provider holds its own activation `Ctx` (its own manifest's permissions: `net:connect` to its API's host,
//! `proc:exec` for its CLI), so it is handed no other plugin's rights. It never sees a secret but its destination's own
//! fields ([`DestConfig::secrets`], read for the call), and a [`CreateSpec`] carries none at all: a sandbox's bearer,
//! sign-ins and env go only in its claim (`POST /api/sandbox/claim`), never through a provider's control plane.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisp_kernel::{BoxFuture, Point, Result};

pub const PROVIDER: Point<dyn SandboxProvider> = Point::new("sandbox.provider", 1);

/// The grid's own provider id (wisp.grid-client's sandboxes, ADR-0047).
pub const GRID: &str = "grid";
/// The transport a BYOC sandbox's machine uses (`machines.transport@1`, registered by wisp.sandbox).
pub const SANDBOX_HTTP: &str = "sandbox-http";

/// The line a self-TLS box prints once at start (`wisp_api::selftls`): its certificate's pin follows.
pub const TLS_PIN_LINE: &str = "WISP_SANDBOX_TLS_PIN=";

/// The pin on a [`TLS_PIN_LINE`] line, when it is one and the pin is well formed (`sha256:` and 64 lowercase hex).
pub fn pin_from_line(line: &str) -> Option<String> {
    let pin = line.trim().strip_prefix(TLS_PIN_LINE)?.trim();
    let hex = pin.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then(|| pin.to_owned())
}

/// One field a destination is set up with: a region, a project, an API token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FieldSpec {
    pub key: String,
    pub label: String,
    /// kept in `~/.wisp/secrets.json` (`sandbox/dest:<name>:<key>`), never in the destination's row, never shown again
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub secret: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub help: Option<String>,
}

/// What a provider's sandboxes can do (flags as the wire carries them, each independent).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCaps {
    /// it sleeps and wakes keeping its memory or disk
    pub sleep_wake: bool,
    /// its disk survives a restart
    pub persistent_disk: bool,
    /// Browser & Computer use run there
    pub browser: bool,
    /// a destination may name its own image
    pub custom_image: bool,
    /// it may live on a private network (its endpoint isn't a public address)
    pub private_network: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderMeta {
    /// `grid`, `docker`, `cloudflare`, `vercel`, `aws`, `azure`, `gcp`, a user plugin's own
    pub id: String,
    /// "AWS (ECS Fargate)"
    pub label: String,
    /// its sandboxes are on this computer (`http://127.0.0.1:<port>`): only a built-in may say so (wisp.sandbox-docker);
    /// wisp.sandbox refuses a loopback endpoint from any other
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub local: bool,
    /// how long a new sandbox has to answer
    #[ts(type = "number")]
    pub boot_timeout_ms: u64,
    /// its sandboxes serve TLS themselves (no TLS-terminating edge in front: a Fargate task's IP), trusted by the
    /// certificate pin [`CreatedSandbox::tls_pin`] carries (§3.3.3)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub self_tls: bool,
    /// where the user makes the key it needs
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub token_url: Option<String>,
    /// the least the key needs (shown in Setup)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<FieldSpec>>", optional)]
    pub fields: Vec<FieldSpec>,
    pub caps: ProviderCaps,
}

/// One destination, as a provider is handed it for a call: its non-secret config, its secret fields read now (never
/// kept by the provider), and what its setup made.
#[derive(Clone, Default)]
pub struct DestConfig {
    pub name: String,
    pub provider: String,
    /// non-secret fields (region, project, image, cpu, memory…)
    pub config: BTreeMap<String, Value>,
    /// its secret fields, by key, read for this call
    pub secrets: BTreeMap<String, String>,
    /// what [`SandboxProvider::bootstrap`] made (an app id, an image's digest): no secret
    pub bootstrap_state: Value,
    /// this computer's peer id (`wisp-host` label): whose sandboxes are whose in a shared account
    pub host: String,
}

impl std::fmt::Debug for DestConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never a secret's value
        f.debug_struct("DestConfig")
            .field("name", &self.name)
            .field("provider", &self.provider)
            .field("config", &self.config)
            .field("secrets", &self.secrets.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl DestConfig {
    pub fn str(&self, key: &str) -> Option<&str> {
        self.config.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
    }
    pub fn secret(&self, key: &str) -> Option<&str> {
        self.secrets.get(key).map(String::as_str).filter(|s| !s.is_empty())
    }
}

/// What a provider found here without being told (a running engine, local CLI credentials): a starting config.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DetectedConfig {
    #[ts(type = "Record<string, unknown>")]
    pub config: BTreeMap<String, Value>,
    /// what it found, in words ("Docker Desktop 4.37")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub found: Option<String>,
}

/// Whether a destination can make sandboxes now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub ready: bool,
    /// what's missing, or what it is ("Docker 27.3 on Linux")
    pub message: String,
    /// something the user should know when picking it ("A clean environment, not isolation from this computer.")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
}

/// What a setup made, kept as the destination's `bootstrap_state` (no secret).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BootstrapOut {
    pub state: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Run,
    Done,
    Failed,
    Skipped,
}

/// How a setup says where it is, step by step (ADR-0017: the user sees it move at once).
pub trait SetupIo: Send + Sync {
    fn step(&self, id: &str, label: &str, state: StepState, detail: Option<&str>);
}

/// A setup nobody watches (a test, a CLI that only wants the end).
#[derive(Debug, Default)]
pub struct QuietSetup;
impl SetupIo for QuietSetup {
    fn step(&self, _id: &str, _label: &str, _state: StepState, _detail: Option<&str>) {}
}

/// What a new sandbox is made with. **No secret**: everything here may end up in a provider's control plane (a task
/// definition's overrides, `docker inspect`, an audit log). The box gets its secrets in its claim.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSpec {
    /// 8 hex: the sandbox's id, unique with its destination
    pub sandbox_id: String,
    /// a label for it (≤ 60 chars)
    pub name: String,
    /// `sha256:<64 hex>` of the host's nonce: what the box answers its claim with (not a secret)
    pub claim_hash: String,
    /// UTC unix ms it stops at by itself (`WISP_SANDBOX_DEADLINE`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_millis: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_mb: Option<u32>,
    /// `wisp-managed=true`, `wisp-host=<peer>`, `wisp-sandbox=<id>`
    pub labels: BTreeMap<String, String>,
    /// the box serves TLS with a certificate it makes (`WISP_SANDBOX_SELF_TLS=1`): its provider says [`ProviderMeta::self_tls`]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub self_tls: bool,
}

impl CreateSpec {
    /// The environment the box starts with: only these, all of them non-secret (ADR-0192 §3.2).
    pub fn env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::from([
            ("WISP_SANDBOX".to_owned(), "1".to_owned()),
            ("WISP_SANDBOX_CLAIM".to_owned(), self.claim_hash.clone()),
            ("WISP_HOST".to_owned(), "0.0.0.0".to_owned()),
        ]);
        if let Some(d) = self.deadline_ms {
            env.insert("WISP_SANDBOX_DEADLINE".into(), d.to_string());
        }
        if self.self_tls {
            env.insert("WISP_SANDBOX_SELF_TLS".into(), "1".into());
        }
        env
    }
}

/// A sandbox a provider made: how to reach its wisp.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedSandbox {
    /// the provider's own handle (a container id, a task ARN, a service name)
    pub id: String,
    /// `http://127.0.0.1:<port>` (a local provider only) or `https://<host>`
    pub endpoint: String,
    /// `sha256:<64 hex>` of its self-signed certificate, read from the provider's authenticated control plane
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_pin: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum RemoteState {
    Starting,
    Running,
    Asleep,
    #[default]
    Gone,
}

/// One sandbox a provider holds (its labels say whose).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSandbox {
    /// the provider's handle
    pub id: String,
    /// `wisp-sandbox`
    pub sandbox: String,
    pub name: String,
    /// `wisp-host`: the computer that made it
    pub host: String,
    pub state: RemoteState,
}

/// What each request to a sandbox carries besides its bearer: a cloud proxy's own token.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Access {
    pub headers: Vec<(String, String)>,
    /// UTC unix ms to ask again at; None: they don't change
    pub until_ms: Option<i64>,
}

impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never a header's value
        f.debug_struct("Access").field("headers", &self.headers.iter().map(|(k, _)| k).collect::<Vec<_>>()).finish_non_exhaustive()
    }
}

/// [`SandboxProvider::last_words`]: each empty when the provider doesn't say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastWords {
    /// after "its sandbox ended: ", as in "it ran out of memory"
    pub why: String,
    pub log: String,
}

pub trait SandboxProvider: Send + Sync + 'static {
    fn meta(&self) -> ProviderMeta;
    /// What's here already (a running engine, local credentials); None: nothing found.
    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>>;
    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>>;
    /// Makes what the destination needs once (an image pulled, a network, an app): idempotent.
    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>>;
    /// Brings a provider-held image up to date (a registered app, a copied image).
    fn refresh_image<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        self.bootstrap(dest, io)
    }
    /// Takes away what `bootstrap` made.
    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>>;
    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>>;
    /// The sandboxes wisp made there (`wisp-managed=true`), any computer's.
    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>>;
    /// Deletes one and what's only its (its disk); one already gone is no error.
    fn remove<'a>(&'a self, dest: &'a DestConfig, remote_id: &'a str) -> BoxFuture<'a, Result<()>>;
    /// Its state from the control plane only: never a request that wakes it.
    fn probe<'a>(&'a self, dest: &'a DestConfig, remote_id: &'a str) -> BoxFuture<'a, Result<RemoteState>>;
    /// What's known of a sandbox that ended: why, and its last log lines (ADR-0257). Asked before it's removed.
    fn last_words<'a>(&'a self, _dest: &'a DestConfig, _remote_id: &'a str) -> BoxFuture<'a, LastWords> {
        Box::pin(async { LastWords::default() })
    }
    /// What a request to it needs besides its bearer; most need nothing.
    fn access<'a>(&'a self, dest: &'a DestConfig, remote_id: &'a str) -> BoxFuture<'a, Result<Access>> {
        let _ = (dest, remote_id);
        Box::pin(async { Ok(Access::default()) })
    }
    /// Wakes one asleep; its endpoint when that changed.
    fn wake<'a>(&'a self, dest: &'a DestConfig, remote_id: &'a str) -> BoxFuture<'a, Result<Option<String>>> {
        let _ = (dest, remote_id);
        Box::pin(async { Ok(None) })
    }
    fn sleep<'a>(&'a self, dest: &'a DestConfig, remote_id: &'a str) -> BoxFuture<'a, Result<()>> {
        let _ = (dest, remote_id);
        Box::pin(async { Ok(()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADR-0192 §3.2: what a box starts with is non-secret: the claim's hash, never a bearer, sign-in or user env.
    #[test]
    fn a_create_spec_env_holds_no_secret() {
        let spec = CreateSpec {
            sandbox_id: "0123abcd".into(),
            name: "fix the login".into(),
            claim_hash: format!("sha256:{}", "a".repeat(64)),
            deadline_ms: Some(1_800_000_000_000),
            ..CreateSpec::default()
        };
        let env = spec.env();
        assert_eq!(
            env.keys().map(String::as_str).collect::<Vec<_>>(),
            ["WISP_HOST", "WISP_SANDBOX", "WISP_SANDBOX_CLAIM", "WISP_SANDBOX_DEADLINE"]
        );
        let d = DestConfig { secrets: BTreeMap::from([("token".into(), "sk-secret".into())]), ..DestConfig::default() };
        assert!(!format!("{d:?}").contains("sk-secret"), "a destination's Debug never shows a secret");
    }
}
