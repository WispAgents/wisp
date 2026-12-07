//! A Google service account (RFC 7523): its JSON key read, and the RS256 JWT assertion traded at its `token_uri` for
//! an access token. The trade itself is the caller's (it holds the HTTP client and the cache).

use serde_json::{Value, json};

use crate::{Error, Result, b64u};

/// The `grant_type` the assertion is traded with.
pub const JWT_BEARER: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";
const TOKEN_URI: &str = "https://oauth2.googleapis.com/token";

/// `header.claims.signature`, each base64url.
pub fn jwt(header: &Value, claims: &Value, sign: impl FnOnce(&[u8]) -> Vec<u8>) -> String {
    let input = format!("{}.{}", b64u(header.to_string()), b64u(claims.to_string()));
    let sig = sign(input.as_bytes());
    format!("{input}.{}", b64u(sig))
}

/// A service account's key, as its JSON file gives it.
#[derive(Clone)]
pub struct ServiceAccountKey {
    pub project_id: String,
    pub client_email: String,
    pub token_uri: String,
    key: rsa::RsaPrivateKey,
}

impl std::fmt::Debug for ServiceAccountKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never the key
        f.debug_struct("ServiceAccountKey").field("client_email", &self.client_email).finish_non_exhaustive()
    }
}

impl ServiceAccountKey {
    /// The account in a service account's JSON key.
    pub fn from_json(text: &str) -> Result<Self> {
        use rsa::pkcs8::DecodePrivateKey as _;
        if text.trim().is_empty() {
            return Err(Error::Invalid("no service account".into()));
        }
        let sa: Value = serde_json::from_str(text).map_err(|e| Error::Invalid(format!("the service account isn't JSON: {e}")))?;
        let s = |k: &str| sa.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        if s("project_id").is_empty() || s("client_email").is_empty() {
            return Err(Error::Invalid("the service account names no project_id or client_email".into()));
        }
        let key = rsa::RsaPrivateKey::from_pkcs8_pem(&s("private_key")).map_err(|e| Error::Invalid(format!("private_key: {e}")))?;
        let token_uri = Some(s("token_uri")).filter(|u| !u.is_empty()).unwrap_or_else(|| TOKEN_URI.into());
        Ok(Self { project_id: s("project_id"), client_email: s("client_email"), token_uri, key })
    }

    /// The signed assertion for `scope` (space-separated), valid an hour from `now_s` (unix seconds).
    pub fn assertion(&self, scope: &str, now_s: i64) -> String {
        use rsa::signature::{SignatureEncoding as _, Signer as _};
        let claims = json!({ "iss": self.client_email, "scope": scope, "aud": self.token_uri, "iat": now_s, "exp": now_s + 3600 });
        let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(self.key.clone());
        jwt(&json!({ "alg": "RS256", "typ": "JWT" }), &claims, |m| signer.sign(m).to_vec())
    }
}

/// The form body that trades an assertion for an access token at `token_uri`.
pub fn token_form(assertion: &str) -> String {
    url::form_urlencoded::Serializer::new(String::new()).append_pair("grant_type", JWT_BEARER).append_pair("assertion", assertion).finish()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn key_json() -> (String, rsa::RsaPublicKey) {
        use rsa::pkcs8::EncodePrivateKey as _;
        let k = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 1024).unwrap();
        let pem = k.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string();
        (json!({ "project_id": "p1", "client_email": "sa@p1.iam.gserviceaccount.com", "private_key": pem }).to_string(), k.to_public_key())
    }

    #[test]
    fn an_assertion_is_signed_by_the_accounts_key_for_its_scope() {
        use base64::Engine as _;
        use rsa::signature::Verifier as _;
        let (text, public) = key_json();
        let sa = ServiceAccountKey::from_json(&text).unwrap();
        assert_eq!((sa.project_id.as_str(), sa.token_uri.as_str()), ("p1", TOKEN_URI));
        let a = sa.assertion("https://www.googleapis.com/auth/cloud-platform", 1_000);
        let parts: Vec<&str> = a.split('.').collect();
        let claims: Value = serde_json::from_slice(&base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!((claims["iat"].as_i64(), claims["exp"].as_i64()), (Some(1_000), Some(4_600)));
        assert_eq!(claims["aud"], TOKEN_URI);
        let sig = rsa::pkcs1v15::Signature::try_from(base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(parts[2]).unwrap().as_slice())
            .unwrap();
        let v = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(public);
        assert!(v.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).is_ok());
        assert!(token_form(&a).starts_with("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion="));
        assert!(!format!("{sa:?}").contains("PRIVATE"));
    }

    #[test]
    fn a_bad_key_says_what_is_wrong() {
        let e = |t: &str| ServiceAccountKey::from_json(t).unwrap_err().to_string();
        assert_eq!(e(""), "no service account");
        assert!(e("{").starts_with("the service account isn't JSON"));
        assert_eq!(e("{}"), "the service account names no project_id or client_email");
        assert!(e(r#"{"project_id":"p","client_email":"e","private_key":"x"}"#).starts_with("private_key: "));
    }
}
