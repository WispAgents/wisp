//! One destination's Cloudflare client: its API token (a secret field) and account, every API request sent with the
//! token as bearer, and the router's control calls sent with the router secret made from it.

use std::sync::Arc;

use serde_json::Value;
use wisp_kernel::services::{Net, NetRequest};
use wisp_kernel::{Clock, Result, WireError};
use wisp_sandbox_api::provider::DestConfig;
use wisp_sandbox_cloudflare_core::{CfError, Req, account_ok, error_of, router_secret};

#[derive(Clone)]
pub(crate) struct Env {
    pub net: Arc<dyn Net>,
    pub clock: Arc<dyn Clock>,
    /// how long to wait between looks at a starting container
    pub tick_ms: u64,
}

#[derive(Debug)]
pub(crate) enum Fail {
    Net(WireError),
    Cf { what: String, err: CfError },
}

impl Fail {
    pub fn http(&self) -> u16 {
        match self {
            Self::Cf { err, .. } => err.http,
            Self::Net(_) => 0,
        }
    }
    pub fn code(&self) -> i64 {
        match self {
            Self::Cf { err, .. } => err.code,
            Self::Net(_) => 0,
        }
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
            Fail::Cf { what, err } if err.denied() => WireError::forbidden(format!("Cloudflare refused to {what}: {}", err.said())),
            Fail::Cf { what, err } => WireError::unavailable(format!("Cloudflare couldn't {what}: {}", err.said())),
        }
    }
}

pub(crate) type Out<T> = std::result::Result<T, Fail>;

pub(crate) struct Cf {
    env: Env,
    token: String,
    /// the account the destination names, if it does (setup finds it otherwise)
    pub named_account: Option<String>,
}

impl Env {
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    pub async fn sleep(&self) {
        self.clock.sleep(self.tick_ms).await;
    }

    pub fn client(&self, dest: &DestConfig) -> Result<Cf> {
        let token = dest
            .secret("api_token")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| WireError::invalid("Paste a Cloudflare API token."))?;
        if !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(WireError::invalid("That Cloudflare token has spaces or odd characters in it."));
        }
        let named_account = match dest.str("account_id").map(str::trim).filter(|s| !s.is_empty()) {
            Some(a) => Some(account_ok(a).map_err(WireError::invalid)?.to_owned()),
            None => None,
        };
        Ok(Cf { env: self.clone(), token: token.to_owned(), named_account })
    }
}

impl Cf {
    pub fn env(&self) -> &Env {
        &self.env
    }

    async fn fetch(&self, what: &str, r: Req, bearer: &str) -> Out<Value> {
        let mut headers = r.headers;
        headers.push(("authorization".into(), format!("Bearer {bearer}")));
        let resp =
            self.env.net.fetch(NetRequest { method: r.method.into(), url: r.url, headers, body: r.body, timeout_ms: 30_000 }).await?;
        if let Some(err) = error_of(resp.status, &resp.body) {
            return Err(Fail::Cf { what: what.to_owned(), err });
        }
        if resp.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&resp.body)
            .map_err(|e| Fail::Net(WireError::unavailable(format!("Cloudflare answered something that isn't JSON: {e}"))))
    }

    /// A Cloudflare API call, with the token.
    pub async fn send(&self, what: &str, r: Req) -> Out<Value> {
        self.fetch(what, r, &self.token).await
    }

    /// A call to the router in `account`, with its control secret.
    pub async fn router(&self, account: &str, what: &str, r: Req) -> Out<Value> {
        self.fetch(what, r, &self.secret(account)).await
    }

    pub fn secret(&self, account: &str) -> String {
        router_secret(&self.token, account)
    }
}
