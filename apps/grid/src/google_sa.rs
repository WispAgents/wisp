//! A Google service account's OAuth access token (RFC 7523: a JWT signed with its key, traded at its `token_uri`),
//! cached until a few minutes before it expires. FCM's push (`push/providers.rs`) and early access's testers group
//! (`early_access.rs`) each hold one, for their own scope.

use std::sync::Mutex;

use serde_json::Value;
use wisp_cloudsign::google::{ServiceAccountKey, token_form};

use crate::error::{GridError, Result};
pub use wisp_cloudsign::google::jwt;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub struct ServiceAccount {
    pub project: String,
    pub email: String,
    key: ServiceAccountKey,
    scope: String,
    /// (access token, expires at ms)
    cached: Mutex<Option<(String, i64)>>,
}

impl std::fmt::Debug for ServiceAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceAccount").field("email", &self.email).finish_non_exhaustive()
    }
}

impl ServiceAccount {
    /// The account in a service account's JSON key (`text`), for `scope`. `what` names the setting in errors
    /// (`push.fcm`, `earlyAccess.android`).
    pub fn from_json(text: &str, scope: &str, what: &str) -> Result<Self> {
        let key = ServiceAccountKey::from_json(text).map_err(|e| GridError::Config(format!("{what}: {e}")))?;
        Ok(Self {
            project: key.project_id.clone(),
            email: key.client_email.clone(),
            key,
            scope: scope.to_owned(),
            cached: Mutex::new(None),
        })
    }

    /// An access token for its scope: the cached one while it has five minutes left, else a new one.
    pub async fn access(&self, http: &reqwest::Client, now_ms: i64) -> std::result::Result<String, String> {
        if let Some((t, until)) = lock(&self.cached).clone()
            && until > now_ms + 300_000
        {
            return Ok(t);
        }
        let form = token_form(&self.key.assertion(&self.scope, now_ms / 1000));
        let r = http
            .post(&self.key.token_uri)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(form)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        let status = r.status().as_u16();
        let v: Value = r.json().await.map_err(|e| e.without_url().to_string())?;
        let Some(t) = v.get("access_token").and_then(Value::as_str).filter(|_| status == 200) else {
            return Err(format!("Google's token endpoint answered {status}"));
        };
        let ttl = v.get("expires_in").and_then(Value::as_i64).unwrap_or(3600);
        *lock(&self.cached) = Some((t.to_owned(), now_ms + ttl * 1000));
        Ok(t.to_owned())
    }
}
