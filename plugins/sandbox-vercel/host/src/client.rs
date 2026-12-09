//! One destination's Vercel client: its access token (a secret field), its team (or the token's own account), and every
//! request sent with the bearer through the kernel's `Net`.

use std::sync::Arc;

use serde_json::Value;
use wisp_kernel::services::{Net, NetRequest};
use wisp_kernel::{Clock, Result, WireError};
use wisp_sandbox_api::provider::DestConfig;
use wisp_sandbox_vercel_core::{PROJECT, Req, Scope, VercelError, error_of, project_ok, team_ok};

#[derive(Clone)]
pub(crate) struct Env {
    pub net: Arc<dyn Net>,
    pub clock: Arc<dyn Clock>,
    /// how long to wait between looks at a starting sandbox
    pub tick_ms: u64,
}

#[derive(Debug)]
pub(crate) enum Fail {
    Net(WireError),
    Vercel { what: String, err: VercelError },
}

impl Fail {
    /// It isn't there (any more).
    pub fn gone(&self) -> bool {
        matches!(self, Self::Vercel { err, .. } if err.http == 404 || err.code == "not_found")
    }
}

impl From<WireError> for Fail {
    fn from(e: WireError) -> Self {
        Self::Net(e)
    }
}

impl From<Fail> for WireError {
    fn from(f: Fail) -> Self {
        match f {
            Fail::Net(e) => e,
            Fail::Vercel { what, err } if err.denied() => WireError::forbidden(format!("Vercel refused to {what}: {}", err.said())),
            Fail::Vercel { what, err } => WireError::unavailable(format!("Vercel couldn't {what}: {}", err.said())),
        }
    }
}

pub(crate) type Out<T> = std::result::Result<T, Fail>;

pub(crate) struct Vercel {
    env: Env,
    pub scope: Scope,
    /// the project's name (setup finds or makes it; its id is in `bootstrap_state`)
    pub project: String,
    token: String,
}

impl Env {
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    pub async fn sleep(&self) {
        self.clock.sleep(self.tick_ms).await;
    }

    pub fn client(&self, dest: &DestConfig) -> Result<Vercel> {
        let token = dest
            .secret("token")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| WireError::invalid("Paste a Vercel access token."))?;
        if !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(WireError::invalid("That Vercel token has spaces or odd characters in it."));
        }
        let team = dest.str("team").map(str::trim).filter(|s| !s.is_empty());
        let team = team.map(|t| team_ok(t).map(str::to_owned)).transpose().map_err(WireError::invalid)?;
        let project = project_ok(dest.str("project").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(PROJECT))
            .map_err(WireError::invalid)?
            .to_owned();
        Ok(Vercel { env: self.clone(), scope: Scope(team), project, token: token.to_owned() })
    }
}

impl Vercel {
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// Sends `r` with the bearer: its JSON answer (Null when empty) when Vercel said yes. `what`: said in an error.
    pub async fn send(&self, what: &str, r: Req) -> Out<Value> {
        let mut headers = r.headers;
        headers.push(("authorization".into(), format!("Bearer {}", self.token)));
        let resp =
            self.env.net.fetch(NetRequest { method: r.method.into(), url: r.url, headers, body: r.body, timeout_ms: 30_000 }).await?;
        if let Some(err) = error_of(resp.status, &resp.body) {
            return Err(Fail::Vercel { what: what.to_owned(), err });
        }
        if resp.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&resp.body)
            .map_err(|e| Fail::Net(WireError::unavailable(format!("Vercel answered something that isn't JSON: {e}"))))
    }
}
