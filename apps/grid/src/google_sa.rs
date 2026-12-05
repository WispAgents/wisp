//! A Google service account's OAuth access token (RFC 7523: a JWT signed with its key, traded at its `token_uri`),
//! cached until a few minutes before it expires. FCM's push (`push/providers.rs`) and early access's testers group
//! (`early_access.rs`) each hold one, for their own scope.

use std::sync::Mutex;

use serde_json::{Value, json};

use crate::error::{GridError, Result};
use crate::secrets::b64u;

const JWT_BEARER: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `header.claims.signature`, each base64url.
pub fn jwt(header: &Value, claims: &Value, sign: impl FnOnce(&[u8]) -> Vec<u8>) -> String {
    let input = format!("{}.{}", b64u(header.to_string()), b64u(claims.to_string()));
    let sig = sign(input.as_bytes());
    format!("{input}.{}", b64u(sig))
}

pub struct ServiceAccount {
    pub project: String,
    pub email: String,
    token_uri: String,
    key: rsa::RsaPrivateKey,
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
        use rsa::pkcs8::DecodePrivateKey as _;
        if text.is_empty() {
            return Err(GridError::Config(format!("{what}: no service account")));
        }
        let sa: Value =
            serde_json::from_str(text).map_err(|e| GridError::Config(format!("{what}: the service account isn't JSON: {e}")))?;
        let s = |k: &str| sa.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        if s("project_id").is_empty() || s("client_email").is_empty() {
            return Err(GridError::Config(format!("{what}: the service account names no project_id or client_email")));
        }
        let key =
            rsa::RsaPrivateKey::from_pkcs8_pem(&s("private_key")).map_err(|e| GridError::Config(format!("{what}: private_key: {e}")))?;
        let token_uri = Some(s("token_uri")).filter(|u| !u.is_empty()).unwrap_or_else(|| "https://oauth2.googleapis.com/token".into());
        Ok(Self { project: s("project_id"), email: s("client_email"), token_uri, key, scope: scope.to_owned(), cached: Mutex::new(None) })
    }

    /// An access token for its scope: the cached one while it has five minutes left, else a new one.
    pub async fn access(&self, http: &reqwest::Client, now_ms: i64) -> std::result::Result<String, String> {
        use rsa::signature::{SignatureEncoding as _, Signer as _};
        if let Some((t, until)) = lock(&self.cached).clone()
            && until > now_ms + 300_000
        {
            return Ok(t);
        }
        let iat = now_ms / 1000;
        let claims = json!({ "iss": self.email, "scope": self.scope, "aud": self.token_uri, "iat": iat, "exp": iat + 3600 });
        let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(self.key.clone());
        let assertion = jwt(&json!({ "alg": "RS256", "typ": "JWT" }), &claims, |m| signer.sign(m).to_vec());
        let form = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("grant_type", JWT_BEARER)
            .append_pair("assertion", &assertion)
            .finish();
        let r = http
            .post(&self.token_uri)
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
