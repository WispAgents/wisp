//! A profile from `~/.aws` (the files the AWS CLI writes), so a user who has the CLI set up pastes nothing: static keys
//! from `credentials` or `config`, an IAM Identity Center (SSO) sign-in, whose short-lived role keys are fetched with
//! the CLI's cached token (`aws sso login` refreshes it), or an `aws login` sign-in, whose keys the CLI gives (it renews
//! them every 15 minutes with a token it changes each time). The host reads the files; this parses them.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{Keys, region_ok};

/// An INI file's sections (`default`, `profile work`, `sso-session corp`) and their keys, lowercased.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Ini(pub BTreeMap<String, BTreeMap<String, String>>);

pub fn parse_ini(text: &str) -> Ini {
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut at: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name = s.split_whitespace().collect::<Vec<_>>().join(" ");
            out.entry(name.clone()).or_default();
            at = Some(name);
        } else if let (Some(sec), Some((k, v))) = (&at, line.split_once('='))
            && !raw.starts_with([' ', '\t'])
        {
            // an indented line continues a nested key (`s3 =`), which nothing here reads
            out.entry(sec.clone()).or_default().insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    Ini(out)
}

impl Ini {
    fn section(&self, name: &str) -> Option<&BTreeMap<String, String>> {
        self.0.get(name)
    }
}

/// `config`'s section for a profile: `[default]` or `[profile <name>]`.
fn config_section<'a>(config: &'a Ini, name: &str) -> Option<&'a BTreeMap<String, String>> {
    if name == "default" {
        config.section("default").or_else(|| config.section("profile default"))
    } else {
        config.section(&format!("profile {name}"))
    }
}

/// An IAM Identity Center profile: which account and role, signed in through which portal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sso {
    pub start_url: String,
    pub region: String,
    pub account_id: String,
    pub role_name: String,
}

/// Where a profile's keys come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Keys(Keys),
    Sso(Sso),
    /// signed in with `aws login`: the CLI's session
    Login(String),
}

/// The profile `name`'s source: its keys in `credentials` (or `config`), else its SSO settings; Err says what's missing.
pub fn profile(credentials: &Ini, config: &Ini, name: &str) -> Result<Source, String> {
    let keys = |s: &BTreeMap<String, String>| {
        let id = s.get("aws_access_key_id").filter(|v| !v.is_empty())?;
        let secret = s.get("aws_secret_access_key").filter(|v| !v.is_empty())?;
        Some(Keys {
            key_id: id.clone(),
            secret: secret.clone(),
            session_token: s.get("aws_session_token").filter(|v| !v.is_empty()).cloned(),
        })
    };
    if let Some(k) = credentials.section(name).and_then(keys) {
        return Ok(Source::Keys(k));
    }
    let Some(c) = config_section(config, name) else {
        return Err(format!("There's no AWS profile {name:?} in ~/.aws."));
    };
    if let Some(k) = keys(c) {
        return Ok(Source::Keys(k));
    }
    if let (Some(account), Some(role)) = (c.get("sso_account_id"), c.get("sso_role_name")) {
        // the new form names an [sso-session]; the legacy one keeps the portal in the profile
        let session = c.get("sso_session").and_then(|s| config.section(&format!("sso-session {s}")));
        let get = |k: &str| session.and_then(|s| s.get(k)).or_else(|| c.get(k)).cloned();
        let (Some(start_url), Some(region)) = (get("sso_start_url"), get("sso_region")) else {
            return Err(format!("The AWS profile {name:?} uses SSO but names no sso_start_url or sso_region."));
        };
        region_ok(&region)?;
        return Ok(Source::Sso(Sso { start_url, region, account_id: account.clone(), role_name: role.clone() }));
    }
    if let Some(session) = c.get("login_session").filter(|v| !v.is_empty()) {
        return Ok(Source::Login(session.clone()));
    }
    if c.contains_key("role_arn") || c.contains_key("credential_process") {
        return Err(format!(
            "The AWS profile {name:?} assumes a role or runs a credential process, which wisp doesn't do yet: paste an access key, or use a profile with keys, SSO or `aws login`."
        ));
    }
    Err(format!("The AWS profile {name:?} has no keys and no sign-in: run `aws login`, or `aws configure`."))
}

/// The profile's region (`config`), if it names one.
pub fn profile_region(config: &Ini, name: &str) -> Option<String> {
    config_section(config, name)?.get("region").filter(|r| region_ok(r).is_ok()).cloned()
}

/// Every profile named in either file, `default` first.
pub fn profiles(credentials: &Ini, config: &Ini) -> Vec<String> {
    let mut names: Vec<String> = credentials.0.keys().cloned().collect();
    names.extend(
        config.0.keys().filter_map(|k| if k == "default" { Some(k.clone()) } else { k.strip_prefix("profile ").map(str::to_owned) }),
    );
    names.sort_by_key(|n| (n != "default", n.clone()));
    names.dedup();
    names
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).take(14).collect()
}

/// The CLI's cached SSO token for `start_url` (`~/.aws/sso/cache/*.json`, read by the host), if it hasn't expired at
/// `now` (`YYYYMMDDTHHMMSSZ`).
pub fn sso_token(cache: &[String], start_url: &str, now: &str) -> Result<String, String> {
    let now = digits(now);
    let mut expired = false;
    for text in cache {
        let Ok(v) = serde_json::from_str::<Value>(text) else { continue };
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
        if s("startUrl").trim_end_matches('/') != start_url.trim_end_matches('/') || s("accessToken").is_empty() {
            continue;
        }
        let exp = digits(s("expiresAt"));
        if exp.len() == 14 && exp > now {
            return Ok(s("accessToken").to_owned());
        }
        expired = true;
    }
    Err(if expired {
        "Your AWS SSO sign-in has expired: run `aws sso login` and try again.".into()
    } else {
        "You aren't signed in to AWS SSO on this computer: run `aws sso login` and try again.".into()
    })
}

/// The portal's `GetRoleCredentials`: a GET with the cached token, not signed.
pub fn role_credentials_url(sso: &Sso) -> String {
    let mut u = format!("https://portal.sso.{}.amazonaws.com/federation/credentials?", sso.region);
    u.push_str(
        &url::form_urlencoded::Serializer::new(String::new())
            .append_pair("account_id", &sso.account_id)
            .append_pair("role_name", &sso.role_name)
            .finish(),
    );
    u
}

pub const SSO_TOKEN_HEADER: &str = "x-amz-sso_bearer_token";

/// The role's keys from the portal's answer.
pub fn parse_role_credentials(v: &Value) -> Option<Keys> {
    let c = v.get("roleCredentials")?;
    let s = |k: &str| c.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    Some(Keys { key_id: s("accessKeyId")?, secret: s("secretAccessKey")?, session_token: s("sessionToken") })
}

/// `aws login`'s region, from the CLI's cache of that sign-in (`~/.aws/login/cache/<sha256 of the session>.json`): where
/// its account works, when the profile names no region.
pub fn login_region(cache: &str) -> Option<String> {
    let v: Value = serde_json::from_str(cache).ok()?;
    v.get("signInRegion").and_then(Value::as_str).filter(|r| region_ok(r).is_ok()).map(str::to_owned)
}

/// What gives a profile's keys, renewed when they need it.
pub fn export_args(profile: &str) -> Vec<String> {
    ["configure", "export-credentials", "--profile", profile, "--format", "process"].map(str::to_owned).to_vec()
}

/// The keys `aws configure export-credentials` printed, and when they expire (ms).
pub fn parse_exported(text: &str) -> Option<(Keys, Option<i64>)> {
    let v: Value = serde_json::from_str(text).ok()?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    let until = s("Expiration").and_then(|t| t.parse::<jiff::Timestamp>().ok()).map(jiff::Timestamp::as_millisecond);
    Some((Keys { key_id: s("AccessKeyId")?, secret: s("SecretAccessKey")?, session_token: s("SessionToken") }, until))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREDS: &str = "[default]\naws_access_key_id = AKIADEFAULT\naws_secret_access_key = sec1\n\n[ci]\naws_access_key_id=AKIACI\naws_secret_access_key=sec2\naws_session_token=tok\n";
    const CONFIG: &str = "[default]\nregion = eu-west-1\n\n[profile work]\nsso_session = corp\nsso_account_id = 111122223333\nsso_role_name = Dev\nregion = us-east-2\ns3 =\n  max_concurrent_requests = 5\n\n[sso-session corp]\nsso_start_url = https://corp.awsapps.com/start\nsso_region = us-east-1\n\n[profile old]\nsso_start_url = https://old.awsapps.com/start/\nsso_region = eu-central-1\nsso_account_id = 1\nsso_role_name = R\n\n[profile assume]\nrole_arn = arn:aws:iam::1:role/x\nsource_profile = default\n";

    #[test]
    fn profiles_read_keys_and_sso_from_the_clis_files() {
        let (creds, config) = (parse_ini(CREDS), parse_ini(CONFIG));
        let (c, f) = (&creds, &config);
        assert_eq!(profiles(c, f), ["default", "assume", "ci", "old", "work"]);
        let Ok(Source::Keys(keys)) = profile(c, f, "ci") else { panic!() };
        assert_eq!((keys.key_id.as_str(), keys.session_token.as_deref()), ("AKIACI", Some("tok")));
        let Ok(Source::Sso(sso)) = profile(c, f, "work") else { panic!() };
        assert_eq!(
            (sso.start_url.as_str(), sso.region.as_str(), sso.account_id.as_str(), sso.role_name.as_str()),
            ("https://corp.awsapps.com/start", "us-east-1", "111122223333", "Dev")
        );
        let Ok(Source::Sso(old)) = profile(c, f, "old") else { panic!() };
        assert_eq!(old.region, "eu-central-1");
        assert!(profile(c, f, "assume").unwrap_err().contains("assumes a role"));
        assert!(profile(c, f, "nope").unwrap_err().contains("no AWS profile"));
        assert_eq!(profile_region(f, "default").as_deref(), Some("eu-west-1"));
        assert_eq!(profile_region(f, "work").as_deref(), Some("us-east-2"));
        assert_eq!(f.0["profile work"].get("max_concurrent_requests"), None, "a nested key isn't the profile's");
    }

    #[test]
    fn an_sso_token_is_used_only_until_it_expires() {
        let cache = vec![
            "not json".to_owned(),
            r#"{"startUrl":"https://corp.awsapps.com/start/","accessToken":"tok-old","expiresAt":"2026-12-07T09:00:00Z"}"#.to_owned(),
            r#"{"startUrl":"https://corp.awsapps.com/start","accessToken":"tok-new","expiresAt":"2026-12-07T21:00:00Z"}"#.to_owned(),
        ];
        assert_eq!(sso_token(&cache, "https://corp.awsapps.com/start", "20261207T120000Z").as_deref(), Ok("tok-new"));
        assert!(sso_token(&cache, "https://corp.awsapps.com/start", "20261207T220000Z").unwrap_err().contains("expired"));
        assert!(sso_token(&cache, "https://other.awsapps.com/start", "20261207T120000Z").unwrap_err().contains("aren't signed in"));
        let s = Sso { start_url: String::new(), region: "us-east-1".into(), account_id: "1 2".into(), role_name: "Dev&x".into() };
        assert_eq!(
            role_credentials_url(&s),
            "https://portal.sso.us-east-1.amazonaws.com/federation/credentials?account_id=1+2&role_name=Dev%26x"
        );
        let v = serde_json::json!({ "roleCredentials": { "accessKeyId": "ASIA", "secretAccessKey": "s", "sessionToken": "t", "expiration": 1 } });
        assert_eq!(parse_role_credentials(&v).map(|k| k.key_id), Some("ASIA".into()));
    }

    #[test]
    fn an_aws_login_profile_is_a_source_with_its_own_region() {
        let f = parse_ini("[default]\nlogin_session = arn:aws:sts::111122223333:assumed-role/Dev/me\n");
        let c = Ini::default();
        assert_eq!(profile(&c, &f, "default"), Ok(Source::Login("arn:aws:sts::111122223333:assumed-role/Dev/me".into())));
        assert_eq!(profile_region(&f, "default"), None);
        assert_eq!(login_region(r#"{"signInRegion":"eu-north-1"}"#).as_deref(), Some("eu-north-1"));
        assert_eq!(login_region("{}"), None);
        let (k, until) = parse_exported(
            r#"{"Version":1,"AccessKeyId":"ASIAL","SecretAccessKey":"s","SessionToken":"t","Expiration":"2026-12-26T19:21:45+00:00"}"#,
        )
        .unwrap_or_else(|| panic!("the CLI's keys"));
        assert_eq!((k.key_id.as_str(), k.session_token.as_deref(), until), ("ASIAL", Some("t"), Some(1_798_312_905_000)));
        assert_eq!(parse_exported("nope"), None);
    }
}
