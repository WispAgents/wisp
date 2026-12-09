//! One destination's Google Cloud client: its credential (a pasted service account key, or gcloud's
//! application-default sign-in when the destination says `adc`), traded for an access token kept until a minute before
//! it expires, its project and region, and every request sent with the bearer through the kernel's `Net`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use wisp_kernel::services::{Net, NetRequest};
use wisp_kernel::{Clock, Result, WireError};
use wisp_sandbox_api::provider::DestConfig;
use wisp_sandbox_gcp_core::creds::{self, Credential};
use wisp_sandbox_gcp_core::{GcpError, REGION, Req, error_of, project_ok, region_ok};

#[derive(Clone)]
pub(crate) struct Env {
    pub net: Arc<dyn Net>,
    pub clock: Arc<dyn Clock>,
    /// gcloud's config folder (`~/.config/gcloud`, `CLOUDSDK_CONFIG`, `%APPDATA%\gcloud`)
    pub gcloud: Option<PathBuf>,
    /// how long to wait between looks at a deploying service or an operation
    pub tick_ms: u64,
}

/// Access tokens by credential, kept until a minute before they expire.
#[derive(Default)]
pub(crate) struct Tokens(Mutex<HashMap<String, (String, i64)>>);

#[derive(Debug)]
pub(crate) enum Fail {
    Net(WireError),
    Gcp { what: String, err: GcpError },
}

impl Fail {
    pub fn status(&self) -> &str {
        match self {
            Self::Gcp { err, .. } => &err.status,
            Self::Net(_) => "",
        }
    }
    pub fn http(&self) -> u16 {
        match self {
            Self::Gcp { err, .. } => err.http,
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
            Fail::Gcp { what, err } if err.denied() => WireError::forbidden(format!("Google Cloud refused to {what}: {}", err.said())),
            Fail::Gcp { what, err } => WireError::unavailable(format!("Google Cloud couldn't {what}: {}", err.said())),
        }
    }
}

pub(crate) type Out<T> = std::result::Result<T, Fail>;

pub(crate) struct Gcp {
    env: Env,
    pub project: String,
    pub region: String,
    token: String,
    /// a person's sign-in bills its calls to the project (`x-goog-user-project`)
    user_project: bool,
    /// who the calls are made as, when known (a key's email)
    pub email: Option<String>,
}

impl Env {
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    pub async fn sleep(&self) {
        self.clock.sleep(self.tick_ms).await;
    }

    /// gcloud's application-default credentials file (`GOOGLE_APPLICATION_CREDENTIALS` first), if there is one.
    pub fn adc_path(&self) -> Option<PathBuf> {
        wisp_proc::var("GOOGLE_APPLICATION_CREDENTIALS")
            .map(PathBuf::from)
            .or_else(|| self.gcloud.as_ref().map(|g| g.join(creds::ADC_FILE)))
    }

    /// The active gcloud configuration's project and region.
    pub async fn gcloud_defaults(&self) -> (Option<String>, Option<String>) {
        let Some(g) = &self.gcloud else { return (None, None) };
        let active = tokio::fs::read_to_string(g.join(creds::ACTIVE_CONFIG)).await.unwrap_or_default();
        creds::project_and_region(&tokio::fs::read_to_string(g.join(creds::config_file(&active))).await.unwrap_or_default())
    }

    async fn credential(&self, dest: &DestConfig) -> Result<Credential> {
        if let Some(key) = dest.secret("service_account_json") {
            return creds::parse(key).map_err(WireError::invalid);
        }
        let adc = dest.config.get("adc").is_some_and(|v| v.as_bool() == Some(true) || v.as_str().is_some_and(|s| s.trim() == "true"));
        if adc {
            let path = self.adc_path().ok_or_else(|| WireError::invalid("This computer has no gcloud folder."))?;
            let text = tokio::fs::read_to_string(&path).await.map_err(|_| {
                WireError::invalid("gcloud isn't signed in for applications here: run `gcloud auth application-default login`.")
            })?;
            return creds::parse(&text).map_err(WireError::invalid);
        }
        Err(WireError::invalid("Paste a service account key (JSON), or use this computer's gcloud sign-in."))
    }

    async fn token(&self, c: &Credential, tokens: &Tokens) -> Result<String> {
        let at = match c {
            Credential::ServiceAccount(k) => k.client_email.clone(),
            Credential::User { client_id, refresh_token, .. } => {
                // gcloud's client id is shared by everyone: the refresh token tells sign-ins apart (hashed, in memory)
                use std::hash::{Hash as _, Hasher as _};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                refresh_token.hash(&mut h);
                format!("{client_id}/{:x}", h.finish())
            }
        };
        let now = self.now_ms();
        if let Some((t, until)) = tokens.0.lock().unwrap_or_else(PoisonError::into_inner).get(&at)
            && *until > now + 60_000
        {
            return Ok(t.clone());
        }
        let r = c.token_request(now / 1000);
        let resp = self
            .net
            .fetch(NetRequest { method: r.method.into(), url: r.url, headers: r.headers, body: r.body, timeout_ms: 15_000 })
            .await?;
        if let Some(err) = error_of(resp.status, &resp.body) {
            if err.status == "invalid_grant" && c.user_project() {
                return Err(WireError::invalid("gcloud's sign-in has expired: run `gcloud auth application-default login`."));
            }
            return Err(Fail::Gcp { what: "sign in".into(), err }.into());
        }
        let (token, secs) =
            creds::parse_token(&resp.json::<Value>()?).ok_or_else(|| WireError::unavailable("Google gave no access token."))?;
        tokens.0.lock().unwrap_or_else(PoisonError::into_inner).insert(at, (token.clone(), now + secs * 1000));
        Ok(token)
    }

    pub async fn client(&self, dest: &DestConfig, tokens: &Tokens) -> Result<Gcp> {
        let c = self.credential(dest).await?;
        let project = dest
            .str("project")
            .map(str::to_owned)
            .or_else(|| c.project().map(str::to_owned))
            .ok_or_else(|| WireError::invalid("Name the Google Cloud project the sandboxes run in."))?;
        project_ok(project.trim()).map_err(WireError::invalid)?;
        let region = dest.str("region").unwrap_or(REGION).trim().to_owned();
        region_ok(&region).map_err(WireError::invalid)?;
        let token = self.token(&c, tokens).await?;
        Ok(Gcp {
            env: self.clone(),
            project: project.trim().to_owned(),
            region,
            token,
            user_project: c.user_project(),
            email: c.email().map(str::to_owned),
        })
    }
}

impl Gcp {
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// Sends `r` with the bearer: its JSON answer (Null when empty) when Google said yes. `what`: said in an error.
    pub async fn send(&self, what: &str, r: Req) -> Out<Value> {
        let mut headers = r.headers;
        headers.push(("authorization".into(), format!("Bearer {}", self.token)));
        if self.user_project {
            headers.push(("x-goog-user-project".into(), self.project.clone()));
        }
        let resp =
            self.env.net.fetch(NetRequest { method: r.method.into(), url: r.url, headers, body: r.body, timeout_ms: 30_000 }).await?;
        if let Some(err) = error_of(resp.status, &resp.body) {
            return Err(Fail::Gcp { what: what.to_owned(), err });
        }
        if resp.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&resp.body)
            .map_err(|e| Fail::Net(WireError::unavailable(format!("Google answered something that isn't JSON: {e}"))))
    }
}
