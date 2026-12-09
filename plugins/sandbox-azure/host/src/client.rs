//! One destination's Azure client: its service principal (tenant, client id, pasted client secret) traded for an ARM
//! token kept until a minute before it expires, its subscription, resource group and region, and every request sent
//! with the bearer through the kernel's `Net`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use wisp_kernel::services::{Net, NetRequest};
use wisp_kernel::{Clock, Result, WireError};
use wisp_sandbox_api::provider::DestConfig;
use wisp_sandbox_azure_core::{
    AzError, LOCATION, RESOURCE_GROUP, Req, client_ok, error_of, group_ok, location_ok, parse_token, subscription_ok, tenant_ok,
    token_request,
};

#[derive(Clone)]
pub(crate) struct Env {
    pub net: Arc<dyn Net>,
    pub clock: Arc<dyn Clock>,
    /// the Azure CLI's folder (`~/.azure`, or `AZURE_CONFIG_DIR`)
    pub azure: Option<PathBuf>,
    /// how long to wait between looks at a starting group or a registration
    pub tick_ms: u64,
}

/// ARM tokens by principal, kept until a minute before they expire.
#[derive(Default)]
pub(crate) struct Tokens(Mutex<HashMap<String, (String, i64)>>);

#[derive(Debug)]
pub(crate) enum Fail {
    Net(WireError),
    Azure { what: String, err: AzError },
}

impl Fail {
    pub fn code(&self) -> &str {
        match self {
            Self::Azure { err, .. } => &err.code,
            Self::Net(_) => "",
        }
    }
    pub fn http(&self) -> u16 {
        match self {
            Self::Azure { err, .. } => err.http,
            Self::Net(_) => 0,
        }
    }
    /// It isn't there (any more).
    pub fn gone(&self) -> bool {
        self.http() == 404 || matches!(self.code(), "ResourceNotFound" | "ResourceGroupNotFound" | "NotFound")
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
            Fail::Azure { what, err } if err.denied() => WireError::forbidden(format!("Azure refused to {what}: {}", err.said())),
            Fail::Azure { what, err } => WireError::unavailable(format!("Azure couldn't {what}: {}", err.said())),
        }
    }
}

pub(crate) type Out<T> = std::result::Result<T, Fail>;

pub(crate) struct Azure {
    env: Env,
    pub subscription: String,
    pub group: String,
    pub location: String,
    token: String,
}

fn trimmed<'a>(dest: &'a DestConfig, key: &str) -> Option<&'a str> {
    dest.str(key).map(str::trim).filter(|s| !s.is_empty())
}

impl Env {
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    pub async fn sleep(&self) {
        self.clock.sleep(self.tick_ms).await;
    }

    /// The Azure CLI's profile (`azureProfile.json`), if it has one.
    pub async fn profile(&self) -> Option<String> {
        tokio::fs::read_to_string(self.azure.as_ref()?.join("azureProfile.json")).await.ok()
    }

    async fn token(&self, tenant: &str, client_id: &str, secret: &str, tokens: &Tokens) -> Result<String> {
        // the secret tells principals apart (hashed, in memory): a pasted new one isn't served the old one's token
        let at = {
            use std::hash::{Hash as _, Hasher as _};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            secret.hash(&mut h);
            format!("{tenant}/{client_id}/{:x}", h.finish())
        };
        let now = self.now_ms();
        if let Some((t, until)) = tokens.0.lock().unwrap_or_else(PoisonError::into_inner).get(&at)
            && *until > now + 60_000
        {
            return Ok(t.clone());
        }
        let r = token_request(tenant, client_id, secret);
        let resp = self
            .net
            .fetch(NetRequest { method: r.method.into(), url: r.url, headers: r.headers, body: r.body, timeout_ms: 15_000 })
            .await?;
        if let Some(err) = error_of(resp.status, &resp.body) {
            return Err(Fail::Azure { what: "sign in".into(), err }.into());
        }
        let (token, secs) = parse_token(&resp.json::<Value>()?).ok_or_else(|| WireError::unavailable("Entra ID gave no access token."))?;
        tokens.0.lock().unwrap_or_else(PoisonError::into_inner).insert(at, (token.clone(), now + secs * 1000));
        Ok(token)
    }

    pub async fn client(&self, dest: &DestConfig, tokens: &Tokens) -> Result<Azure> {
        let need = |k: &str, what: &str| trimmed(dest, k).ok_or_else(|| WireError::invalid(format!("Name the {what}.")));
        let subscription = subscription_ok(need("subscription", "Azure subscription (its id)")?).map_err(WireError::invalid)?;
        let tenant = tenant_ok(need("tenant", "Entra tenant (its id or domain)")?).map_err(WireError::invalid)?;
        let client_id = client_ok(need("client_id", "service principal's application (client) id")?).map_err(WireError::invalid)?;
        let secret = dest
            .secret("client_secret")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| WireError::invalid("Paste the service principal's client secret."))?;
        let group = group_ok(trimmed(dest, "resource_group").unwrap_or(RESOURCE_GROUP)).map_err(WireError::invalid)?;
        let location = location_ok(trimmed(dest, "location").unwrap_or(LOCATION)).map_err(WireError::invalid)?;
        let token = self.token(tenant, client_id, secret, tokens).await?;
        Ok(Azure {
            env: self.clone(),
            subscription: subscription.to_owned(),
            group: group.to_owned(),
            location: location.to_owned(),
            token,
        })
    }
}

impl Azure {
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// Sends `r` with the bearer: its JSON answer (Null when empty) when Azure said yes. `what`: said in an error.
    pub async fn send(&self, what: &str, r: Req) -> Out<Value> {
        let mut headers = r.headers;
        headers.push(("authorization".into(), format!("Bearer {}", self.token)));
        let resp =
            self.env.net.fetch(NetRequest { method: r.method.into(), url: r.url, headers, body: r.body, timeout_ms: 30_000 }).await?;
        if let Some(err) = error_of(resp.status, &resp.body) {
            return Err(Fail::Azure { what: what.to_owned(), err });
        }
        if resp.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&resp.body)
            .map_err(|e| Fail::Net(WireError::unavailable(format!("Azure answered something that isn't JSON: {e}"))))
    }
}
