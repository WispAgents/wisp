//! 1Password as a provider (ADR-0190 §2), through its own CLI, `op`, run by the kernel's proc service: argv only, the
//! service-account token in `op`'s environment (never its argv, ADR-0116), a timeout on every call. `op read`'s stdout
//! is the value: it goes back to the caller and nowhere else (no log, no error message carries it).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use wisp_kernel::{BoxFuture, Ctx, Result, WireError};
use wisp_proc::{Env, ExecOpts, Proc, ProcError};
use wisp_secrets_api::{Field, Item, Provider, ProviderStatus, Vault};
use wisp_secrets_core as core;

pub const ID: &str = "1password";
const LABEL: &str = "1Password";
const INSTALL: &str = "https://developer.1password.com/docs/cli/get-started/";
/// A status read (`--version`, `whoami`): quick, or it says what it can.
const STATUS_WAIT: Duration = Duration::from_secs(10);
/// A read or a picker list: long enough for the user to approve in the 1Password app (Touch ID).
const READ_WAIT: Duration = Duration::from_secs(60);
/// A call running this long is waiting on the app's approval: Settings says so.
const WAITING_AFTER: Duration = Duration::from_secs(2);
/// How long a read value is kept in memory, so a burst of launches asks the app once (as `op`'s own session does).
const CACHE_FOR: Duration = Duration::from_secs(5 * 60);

pub struct OnePassword {
    ctx: Ctx,
    cache: Mutex<HashMap<String, (String, Instant)>>,
    inflight: Mutex<HashMap<u64, Instant>>,
    next: AtomicU64,
}

impl std::fmt::Debug for OnePassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnePassword").field("cached", &self.cache.lock().map_or(0, |c| c.len())).finish_non_exhaustive()
    }
}

/// Why a call failed: `op` isn't there, or what it said (as a state and words).
enum Fail {
    Missing,
    Said(&'static str, String),
}

impl Fail {
    fn wire(self, what: &str) -> WireError {
        match self {
            Self::Missing => WireError::unavailable("1Password's CLI (op) isn't installed on this computer"),
            Self::Said(_, m) => WireError::unavailable(format!("{what}: {m}")),
        }
    }
}

/// The program to run: `WISP_OP_BIN` (tests, a non-standard install), else `op` on the PATH.
fn bin() -> String {
    std::env::var("WISP_OP_BIN").ok().filter(|b| !b.is_empty()).unwrap_or_else(|| "op".into())
}

impl OnePassword {
    pub fn new(ctx: Ctx) -> Self {
        Self { ctx, cache: Mutex::new(HashMap::new()), inflight: Mutex::new(HashMap::new()), next: AtomicU64::new(0) }
    }

    /// Forgets every value read (the switch went off, the token changed).
    pub fn forget(&self) {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    async fn token(&self) -> Option<String> {
        let saved = match wisp_kernel::services::secrets(&self.ctx) {
            Ok(s) => s.get(&format!("{}/{}", wisp_secrets_api::NS, core::token_key(ID))).await.ok().flatten(),
            Err(_) => None,
        };
        saved.filter(|t| !t.is_empty()).or_else(|| std::env::var("OP_SERVICE_ACCOUNT_TOKEN").ok().filter(|t| !t.is_empty()))
    }

    async fn run(&self, args: &[&str], wait: Duration) -> std::result::Result<String, Fail> {
        let proc = self.ctx.service::<Proc>().map_err(|e| Fail::Said("failing", e.message))?;
        let mut env = Env::default();
        if let Some(t) = self.token().await {
            env = env.with("OP_SERVICE_ACCOUNT_TOKEN", t);
        }
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        self.inflight.lock().unwrap_or_else(PoisonError::into_inner).insert(n, Instant::now());
        let out = proc.exec(&bin(), &args, ExecOpts { env, timeout: Some(wait), ..ExecOpts::default() }).await;
        self.inflight.lock().unwrap_or_else(PoisonError::into_inner).remove(&n);
        let out = match out {
            Ok(o) => o,
            Err(ProcError::NotFound(_)) => return Err(Fail::Missing),
            Err(e) => return Err(Fail::Said("failing", e.to_string())),
        };
        if out.timed_out {
            return Err(Fail::Said(
                "waiting",
                format!("1Password didn't answer within {} s (approve it in the 1Password app)", wait.as_secs()),
            ));
        }
        if out.exit.success() {
            return Ok(out.stdout_text());
        }
        // `op`'s stderr is its error, never a value; masked anyway before it's shown or logged
        let (state, msg) = core::op_error(&wisp_envmask::secret_scan::mask_secrets(&out.stderr_text()));
        tracing::debug!(command = args.first().map_or("", String::as_str), state, message = %msg, "op failed");
        Err(Fail::Said(state, msg))
    }

    fn waiting(&self) -> bool {
        self.inflight.lock().unwrap_or_else(PoisonError::into_inner).values().any(|t| t.elapsed() >= WAITING_AFTER)
    }

    pub async fn status_now(&self) -> ProviderStatus {
        let has_token = self.token().await.is_some();
        let mut s = ProviderStatus {
            id: ID.into(),
            label: LABEL.into(),
            how: if has_token { "service" } else { "desktop" }.into(),
            has_token,
            install_url: INSTALL.into(),
            ..ProviderStatus::default()
        };
        match self.run(&["--version"], STATUS_WAIT).await {
            Ok(v) => v.trim().trim_matches('"').clone_into(&mut s.version),
            Err(Fail::Missing) => {
                s.state = "missing".into();
                s.message = "1Password's CLI (op) isn't installed on this computer".into();
                return s;
            }
            Err(Fail::Said(st, m)) => {
                (s.state, s.message) = (st.into(), m);
                return s;
            }
        }
        if self.waiting() {
            s.state = "waiting".into();
            s.message = "Waiting for approval in the 1Password app".into();
            return s;
        }
        match self.run(&["whoami", "--format", "json"], STATUS_WAIT).await {
            Ok(text) => {
                let (account, service) = core::whoami(&text);
                s.account = account;
                if service {
                    s.how = "service".into();
                }
                s.state = "ok".into();
            }
            // the desktop app signs `op` in on its first real call: not signed in yet is "locked", Test asks the app
            Err(Fail::Said(st, m)) => (s.state, s.message) = (st.into(), m),
            Err(Fail::Missing) => s.state = "missing".into(),
        }
        s
    }

    pub async fn read(&self, reference: String) -> Result<String> {
        if let Some((v, at)) = self.cache.lock().unwrap_or_else(PoisonError::into_inner).get(&reference)
            && at.elapsed() < CACHE_FOR
        {
            return Ok(v.clone());
        }
        let value = self.run(&["read", "--no-newline", &reference], READ_WAIT).await.map_err(|f| f.wire(&reference))?;
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).insert(reference, (value.clone(), Instant::now()));
        Ok(value)
    }
}

/// The provider as `secrets.provider@1` sees it.
#[derive(Debug, Clone)]
pub struct OpProvider(pub Arc<OnePassword>);

impl Provider for OpProvider {
    fn id(&self) -> &str {
        ID
    }
    fn label(&self) -> &str {
        LABEL
    }
    fn scheme(&self) -> &'static str {
        "op"
    }
    fn status(&self) -> BoxFuture<'static, ProviderStatus> {
        let me = self.0.clone();
        Box::pin(async move { me.status_now().await })
    }
    fn resolve(&self, reference: &str) -> BoxFuture<'static, Result<String>> {
        let (me, r) = (self.0.clone(), reference.to_owned());
        Box::pin(async move { me.read(r).await })
    }
    fn vaults(&self) -> BoxFuture<'static, Result<Vec<Vault>>> {
        let me = self.0.clone();
        Box::pin(async move {
            me.run(&["vault", "list", "--format", "json"], READ_WAIT).await.map(|t| core::vaults(&t)).map_err(|f| f.wire("vaults"))
        })
    }
    fn items(&self, vault: &str) -> BoxFuture<'static, Result<Vec<Item>>> {
        let (me, v) = (self.0.clone(), vault.to_owned());
        Box::pin(async move {
            me.run(&["item", "list", "--vault", &v, "--format", "json"], READ_WAIT)
                .await
                .map(|t| core::items(&t))
                .map_err(|f| f.wire("items"))
        })
    }
    fn fields(&self, vault: &str, item: &str) -> BoxFuture<'static, Result<Vec<Field>>> {
        let (me, v, i) = (self.0.clone(), vault.to_owned(), item.to_owned());
        Box::pin(async move {
            // `op item get` answers with each field's value: read into labels and references at once, the text dropped
            me.run(&["item", "get", &i, "--vault", &v, "--format", "json"], READ_WAIT)
                .await
                .map(|t| core::fields(&t))
                .map_err(|f| f.wire("fields"))
        })
    }
}
