//! Where the access token comes from: a pasted service account key (an RS256 assertion traded at Google's token
//! endpoint, RFC 7523), or the user's own `gcloud auth application-default login` (its refresh token traded the same
//! way). gcloud's config gives the project and region a destination starts with. The host reads the files.

use serde_json::Value;
use wisp_cloudsign::google::{ServiceAccountKey, token_form};

use crate::{Req, SCOPE, TOKEN_URI, project_ok, region_ok};

/// A credential that can be traded for an access token.
#[derive(Clone)]
pub enum Credential {
    ServiceAccount(Box<ServiceAccountKey>),
    /// gcloud's application-default sign-in: a person's account
    User {
        client_id: String,
        client_secret: String,
        refresh_token: String,
        quota_project: Option<String>,
    },
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ServiceAccount(k) => f.debug_tuple("ServiceAccount").field(&k.client_email).finish(),
            Self::User { client_id, .. } => f.debug_struct("User").field("client_id", client_id).finish_non_exhaustive(),
        }
    }
}

/// A key file or gcloud's application-default credentials, by its `type`.
pub fn parse(text: &str) -> Result<Credential, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("The Google credentials aren't JSON: {e}"))?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    match s("type").as_str() {
        "service_account" => ServiceAccountKey::from_json(text)
            .map(|k| Credential::ServiceAccount(Box::new(k)))
            .map_err(|e| format!("The service account key: {e}")),
        "authorized_user" => {
            let (client_id, client_secret, refresh_token) = (s("client_id"), s("client_secret"), s("refresh_token"));
            if client_id.is_empty() || refresh_token.is_empty() {
                return Err("gcloud's sign-in has no refresh token: run `gcloud auth application-default login`.".into());
            }
            Ok(Credential::User {
                client_id,
                client_secret,
                refresh_token,
                quota_project: Some(s("quota_project_id")).filter(|q| !q.is_empty()),
            })
        }
        other => Err(format!(
            "Google credentials of type {other:?} aren't supported: paste a service account key, or run `gcloud auth application-default login`."
        )),
    }
}

impl Credential {
    /// The token request: an assertion signed at `now_s` (unix seconds), or the refresh token.
    pub fn token_request(&self, now_s: i64) -> Req {
        match self {
            Self::ServiceAccount(k) => Req::form(k.token_uri.clone(), token_form(&k.assertion(SCOPE, now_s))),
            Self::User { client_id, client_secret, refresh_token, .. } => Req::form(
                TOKEN_URI.into(),
                url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("grant_type", "refresh_token")
                    .append_pair("client_id", client_id)
                    .append_pair("client_secret", client_secret)
                    .append_pair("refresh_token", refresh_token)
                    .finish(),
            ),
        }
    }

    /// The project it belongs to (a key's), or bills to (a sign-in's quota project).
    pub fn project(&self) -> Option<&str> {
        match self {
            Self::ServiceAccount(k) => Some(k.project_id.as_str()),
            Self::User { quota_project, .. } => quota_project.as_deref(),
        }
    }

    /// A person's sign-in names the project its calls are billed to (`x-goog-user-project`); a key's project is its own.
    pub fn user_project(&self) -> bool {
        matches!(self, Self::User { .. })
    }

    /// The account the calls are made as, when the credential says (a key's email).
    pub fn email(&self) -> Option<&str> {
        match self {
            Self::ServiceAccount(k) => Some(k.client_email.as_str()),
            Self::User { .. } => None,
        }
    }
}

/// The token endpoint's answer: the access token and how many seconds it lasts.
pub fn parse_token(v: &Value) -> Option<(String, i64)> {
    let t = v.get("access_token")?.as_str().filter(|t| !t.is_empty())?.to_owned();
    Some((t, v.get("expires_in").and_then(Value::as_i64).unwrap_or(3600)))
}

/// gcloud's files, relative to the config folder (`~/.config/gcloud`, `%APPDATA%\gcloud` on Windows).
pub const ADC_FILE: &str = "application_default_credentials.json";
pub const ACTIVE_CONFIG: &str = "active_config";

/// `configurations/config_<name>` for the active configuration (`default` when none is named).
pub fn config_file(active: &str) -> String {
    let name = active.trim();
    let name = if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') { "default" } else { name };
    format!("configurations/config_{name}")
}

/// A gcloud configuration's project and region (`[core] project`, `[run] region`, else `[compute] region`).
pub fn project_and_region(config: &str) -> (Option<String>, Option<String>) {
    let mut section = String::new();
    let (mut project, mut run, mut compute) = (None, None, None);
    for line in config.lines().map(str::trim) {
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            s.trim().clone_into(&mut section);
        } else if let Some((k, v)) = line.split_once('=') {
            let (k, v) = (k.trim(), v.trim().to_owned());
            match (section.as_str(), k) {
                ("core", "project") if project_ok(&v).is_ok() => project = Some(v),
                ("run", "region") if region_ok(&v).is_ok() => run = Some(v),
                ("compute", "region") if region_ok(&v).is_ok() => compute = Some(v),
                _ => {}
            }
        }
    }
    (project, run.or(compute))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    /// A throwaway service account key file.
    pub(crate) fn sa_json() -> String {
        use rsa::pkcs8::EncodePrivateKey as _;
        let k = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 1024).unwrap();
        let pem = k.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string();
        serde_json::json!({ "type": "service_account", "project_id": "my-proj", "client_email": "ci@my-proj.iam.gserviceaccount.com", "private_key": pem }).to_string()
    }

    #[test]
    fn a_service_account_key_signs_its_own_assertion() {
        let c = parse(&sa_json()).unwrap();
        assert_eq!((c.project(), c.user_project(), c.email()), (Some("my-proj"), false, Some("ci@my-proj.iam.gserviceaccount.com")));
        let r = c.token_request(1_796_644_800);
        let body = String::from_utf8(r.body).unwrap();
        assert_eq!(r.url, TOKEN_URI);
        assert!(body.starts_with("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion=ey"), "{body}");
        assert!(!format!("{c:?}").contains("PRIVATE"));
    }

    #[test]
    fn credentials_read_by_their_type() {
        let user =
            r#"{"type":"authorized_user","client_id":"cid","client_secret":"csec","refresh_token":"rt","quota_project_id":"my-proj"}"#;
        let c = parse(user).unwrap();
        assert_eq!((c.project(), c.user_project(), c.email()), (Some("my-proj"), true, None));
        let r = c.token_request(0);
        let body = String::from_utf8(r.body).unwrap();
        assert_eq!(r.url, TOKEN_URI);
        assert!(body.starts_with("grant_type=refresh_token&client_id=cid") && body.contains("refresh_token=rt"), "{body}");
        assert!(!format!("{c:?}").contains("csec"), "Debug shows no secret");
        assert!(parse(r#"{"type":"external_account"}"#).unwrap_err().contains("aren't supported"));
        assert!(parse(r#"{"type":"authorized_user","client_id":"x"}"#).unwrap_err().contains("application-default login"));
        assert!(parse(r#"{"type":"service_account","project_id":"p"}"#).unwrap_err().contains("service account key"));
        assert!(parse("nope").is_err());
        assert_eq!(parse_token(&serde_json::json!({"access_token":"ya29.x","expires_in":3599})), Some(("ya29.x".into(), 3599)));
        assert_eq!(parse_token(&serde_json::json!({"access_token":""})), None);
    }

    #[test]
    fn gclouds_config_gives_the_project_and_region() {
        let c = "[core]\naccount = me@example.com\nproject = my-proj\n\n[compute]\nregion = europe-west1\n";
        assert_eq!(project_and_region(c), (Some("my-proj".into()), Some("europe-west1".into())));
        let r = "[core]\nproject = Bad/Proj\n[run]\nregion = us-east4\n[compute]\nregion = europe-west1\n";
        assert_eq!(project_and_region(r), (None, Some("us-east4".into())), "run's region first; a bad project ignored");
        assert_eq!(config_file("work\n"), "configurations/config_work");
        assert_eq!(config_file("../x"), "configurations/config_default");
    }
}
