//! One destination's AWS client: its keys (pasted, a `~/.aws` profile's, an SSO role's fetched with the CLI's
//! cached token, or an `aws login`'s from the CLI), its region, and every request signed and sent through the kernel's `Net` (one HTTP client, plan §3.1).
//! AWS's errors come back as [`Fail::Aws`], so a caller can accept the ones that mean "already so".

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wisp_kernel::services::{Net, NetRequest};
use wisp_kernel::{Clock, Result, WireError};
use wisp_proc::{ExecOpts, Proc, ProcError};
use wisp_sandbox_api::provider::{DestConfig, DetectedConfig};
use wisp_sandbox_aws_core::creds::{self, Source};
use wisp_sandbox_aws_core::{AwsError, Call, Keys, commercial, error_of};

/// The CLI renews a sign-in over the network.
const CLI: Duration = Duration::from_secs(30);

/// What a call goes out through: the kernel's services, or a test's fakes.
#[derive(Clone)]
pub(crate) struct Env {
    pub net: Arc<dyn Net>,
    pub clock: Arc<dyn Clock>,
    /// for the AWS CLI, which alone renews an `aws login`
    pub proc: Proc,
    /// where `.aws` is (the user's home)
    pub home: Option<PathBuf>,
    /// how long to wait between looks at a starting task
    pub tick_ms: u64,
}

/// Short-lived keys (an SSO role's, an `aws login`'s), kept until a minute before they expire: asked for once, not once
/// per request.
#[derive(Default)]
pub(crate) struct KeyCache(Mutex<HashMap<String, (Keys, i64)>>);

impl KeyCache {
    fn get(&self, at: &str, now: i64) -> Option<Keys> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(at).filter(|(_, until)| *until > now + 60_000).map(|(k, _)| k.clone())
    }

    fn put(&self, at: String, keys: &Keys, until: i64) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(at, (keys.clone(), until));
    }
}

#[derive(Debug)]
pub(crate) enum Fail {
    /// it didn't reach AWS, or this computer couldn't sign
    Net(WireError),
    /// AWS answered no
    Aws { op: String, err: AwsError },
}

impl Fail {
    pub fn code(&self) -> &str {
        match self {
            Self::Aws { err, .. } => &err.code,
            Self::Net(_) => "",
        }
    }
    pub fn message(&self) -> &str {
        match self {
            Self::Aws { err, .. } => &err.message,
            Self::Net(e) => &e.message,
        }
    }
}

impl From<Fail> for WireError {
    fn from(f: Fail) -> Self {
        match f {
            Fail::Net(e) => e,
            Fail::Aws { op, err } if Call::denied(&err.code) => {
                WireError::forbidden(format!("AWS refused {op} for these keys: {}", err.said()))
            }
            Fail::Aws { op, err } => WireError::unavailable(format!("AWS {op} failed: {}", err.said())),
        }
    }
}

pub(crate) type Out<T> = std::result::Result<T, Fail>;

/// The destination's region (`us-east-1` unless it says), only a commercial one.
pub(crate) fn region(dest: &DestConfig) -> Result<String> {
    commercial(dest.str("region").unwrap_or("us-east-1").trim()).map(str::to_owned).map_err(WireError::invalid)
}

/// The first profile in `~/.aws` (or `AWS_PROFILE`'s) and the region it works in.
pub(crate) async fn detect(env: &Env) -> Result<Option<DetectedConfig>> {
    let (c, f) = env.profiles().await?;
    let names = creds::profiles(&c, &f);
    let wanted = wisp_proc::var("AWS_PROFILE").filter(|p| names.contains(p));
    let Some(profile) = wanted.or_else(|| names.first().cloned()) else { return Ok(None) };
    let Ok(source) = creds::profile(&c, &f, &profile) else { return Ok(None) };
    let region = env.profile_region(&f, &profile, &source).await.unwrap_or_else(|| "us-east-1".into());
    let found = format!("AWS profile {profile} ({region})");
    Ok(Some(DetectedConfig {
        config: [("profile".into(), json!(profile)), ("region".into(), json!(region))].into_iter().collect(),
        found: Some(found),
    }))
}

pub(crate) struct Aws {
    env: Env,
    pub region: String,
    keys: Keys,
}

async fn read(path: PathBuf) -> String {
    tokio::fs::read_to_string(path).await.unwrap_or_default()
}

impl Env {
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    fn aws_dir(&self) -> Result<PathBuf> {
        self.home.as_ref().map(|h| h.join(".aws")).ok_or_else(|| WireError::invalid("This computer has no home folder to find ~/.aws in."))
    }

    /// `~/.aws/credentials` and `~/.aws/config`, parsed (missing files are empty).
    pub async fn profiles(&self) -> Result<(creds::Ini, creds::Ini)> {
        let d = self.aws_dir()?;
        Ok((creds::parse_ini(&read(d.join("credentials")).await), creds::parse_ini(&read(d.join("config")).await)))
    }

    /// The keys a destination signs with: pasted ones first, else its profile's.
    pub async fn keys(&self, dest: &DestConfig, cache: &KeyCache) -> Result<Keys> {
        if let (Some(id), Some(secret)) = (dest.secret("access_key_id"), dest.secret("secret_access_key")) {
            return Ok(Keys {
                key_id: id.trim().to_owned(),
                secret: secret.trim().to_owned(),
                session_token: dest.secret("session_token").map(str::to_owned),
            });
        }
        let Some(profile) = dest.str("profile").map(str::trim) else {
            return Err(WireError::invalid("Paste an AWS access key (its ID and secret), or name a profile from ~/.aws."));
        };
        let (credentials, config) = self.profiles().await?;
        match creds::profile(&credentials, &config, profile).map_err(WireError::invalid)? {
            Source::Keys(k) => Ok(k),
            Source::Sso(sso) => {
                let at = format!("{}/{}/{}", sso.start_url, sso.account_id, sso.role_name);
                let now = self.now_ms();
                if let Some(k) = cache.get(&at, now) {
                    return Ok(k);
                }
                let mut texts = Vec::new();
                if let Ok(mut dir) = tokio::fs::read_dir(self.aws_dir()?.join("sso/cache")).await {
                    while let Ok(Some(e)) = dir.next_entry().await {
                        if e.path().extension().is_some_and(|x| x == "json") {
                            texts.push(read(e.path()).await);
                        }
                    }
                }
                let token = creds::sso_token(&texts, &sso.start_url, &wisp_cloudsign::amz_date(now)).map_err(WireError::invalid)?;
                let req = NetRequest {
                    method: "GET".into(),
                    url: creds::role_credentials_url(&sso),
                    headers: vec![(creds::SSO_TOKEN_HEADER.into(), token)],
                    ..NetRequest::default()
                };
                let resp = self.net.fetch(req).await?;
                if let Some(err) = error_of(resp.status, &resp.body) {
                    return Err(Fail::Aws { op: "GetRoleCredentials".into(), err }.into());
                }
                let body: Value = resp.json()?;
                let keys =
                    creds::parse_role_credentials(&body).ok_or_else(|| WireError::unavailable("AWS SSO gave no role credentials."))?;
                let until = body.pointer("/roleCredentials/expiration").and_then(Value::as_i64).unwrap_or(now + 15 * 60_000);
                cache.put(at, &keys, until);
                Ok(keys)
            }
            Source::Login(session) => {
                let now = self.now_ms();
                if let Some(k) = cache.get(&session, now) {
                    return Ok(k);
                }
                let (keys, until) = self.exported(profile).await?;
                if let Some(until) = until {
                    cache.put(session, &keys, until);
                }
                Ok(keys)
            }
        }
    }

    /// An `aws login` profile's keys, from the CLI that signed in: it renews them.
    async fn exported(&self, profile: &str) -> Result<(Keys, Option<i64>)> {
        let opts = ExecOpts { timeout: Some(CLI), ..ExecOpts::default() };
        let r = self.proc.exec("aws", &creds::export_args(profile), opts).await.map_err(|e| match e {
            ProcError::NotFound(_) => WireError::invalid(format!(
                "The AWS profile {profile:?} is signed in with `aws login`, which needs the AWS CLI on this computer: install it, or paste an access key."
            )),
            e => WireError::unavailable(format!("The AWS CLI can't be run here: {e}")),
        })?;
        if r.timed_out {
            return Err(WireError::unavailable(format!("The AWS CLI didn't answer in {}s.", CLI.as_secs())));
        }
        if !r.exit.success() {
            let said = r.stderr_text();
            let said = said.trim().trim_start_matches("aws: [ERROR]:").trim();
            return Err(WireError::invalid(format!(
                "Your AWS sign-in gave no keys: run `aws login --profile {profile}` and try again. ({said})"
            )));
        }
        creds::parse_exported(&r.stdout_text()).ok_or_else(|| WireError::unavailable("The AWS CLI gave no keys."))
    }

    /// The region a profile works in: its own, or its `aws login`'s.
    pub async fn profile_region(&self, config: &creds::Ini, profile: &str, source: &Source) -> Option<String> {
        if let Some(r) = creds::profile_region(config, profile) {
            return Some(r);
        }
        let Source::Login(session) = source else { return None };
        let name = format!("{}.json", wisp_cloudsign::hex(&Sha256::digest(session)));
        creds::login_region(&read(self.aws_dir().ok()?.join("login/cache").join(name)).await)
    }

    pub async fn client(&self, dest: &DestConfig, cache: &KeyCache) -> Result<Aws> {
        let region = region(dest)?;
        let keys = self.keys(dest, cache).await?;
        Ok(Aws { env: self.clone(), region, keys })
    }

    /// A plain GET (no signature): `checkip`.
    pub async fn get(&self, url: &str) -> Result<String> {
        let r = self.net.fetch(NetRequest { method: "GET".into(), url: url.into(), timeout_ms: 10_000, ..NetRequest::default() }).await?;
        if !(200..300).contains(&r.status) {
            return Err(WireError::unavailable(format!("{url} answered {}", r.status)));
        }
        Ok(String::from_utf8_lossy(&r.body).into_owned())
    }

    pub async fn sleep(&self) {
        self.clock.sleep(self.tick_ms).await;
    }
}

impl Aws {
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// Sends `c` signed: its body when AWS said yes.
    pub async fn send(&self, c: Call) -> Out<Vec<u8>> {
        let stamp = wisp_cloudsign::amz_date(self.env.now_ms());
        let headers = c.signed(&self.keys, &stamp).map_err(|e| Fail::Net(WireError::invalid(e)))?;
        let op = c.op();
        let req = NetRequest { method: c.method.into(), url: c.url.clone(), headers, body: c.body, timeout_ms: 30_000 };
        let r = self.env.net.fetch(req).await.map_err(Fail::Net)?;
        match error_of(r.status, &r.body) {
            Some(mut err) => {
                // the REST APIs name the error in a header
                if let Some((_, ty)) = r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("x-amzn-errortype")) {
                    ty.split(':').next().unwrap_or(ty).clone_into(&mut err.code);
                }
                Err(Fail::Aws { op, err })
            }
            None => Ok(r.body),
        }
    }

    pub async fn json(&self, c: Call) -> Out<Value> {
        let b = self.send(c).await?;
        if b.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&b).map_err(|e| Fail::Net(WireError::unavailable(format!("AWS answered something that isn't JSON: {e}"))))
    }

    pub async fn text(&self, c: Call) -> Out<String> {
        self.send(c).await.map(|b| String::from_utf8_lossy(&b).into_owned())
    }
}
