//! wisp.sandbox-azure's pure half (ADR-0192 §6.5, its Container Instances fallback): every Azure request the provider
//! sends, built here, and every answer read back. Sans-IO: the host adds the bearer ([`token_request`] says how to get
//! one), sends through the kernel's `Net`, and reads the Azure CLI's profile itself.
//!
//! A sandbox is one container group ([`aci::create_group`]) with a public IP: its wisp serves TLS with a certificate
//! it makes and prints that certificate's pin to its log, which only the subscription reads ([`aci::logs`]), so the host
//! trusts exactly that box. It runs with no managed identity, so nothing in it can act as the subscription, and it's
//! made with nothing secret (an ARM Reader sees every env var).

pub mod aci;
pub mod arm;

use serde_json::Value;

/// The image a sandbox runs unless the destination names another (ACI's anonymous Docker Hub pulls are throttled).
pub const IMAGE: &str = "public.ecr.aws/wispagents/sandbox:slim";
/// The resource group sandboxes live in unless the destination names one.
pub const RESOURCE_GROUP: &str = "wisp-sandboxes";
/// The region a destination uses unless it says.
pub const LOCATION: &str = "eastus";
/// The container's name in its group (its logs are read by it).
pub const CONTAINER: &str = "wisp";
/// The port wisp listens on.
pub const PORT: u16 = 4477;
/// Azure Resource Manager (the public cloud's; sovereign clouds aren't supported yet).
pub const ARM: &str = "https://management.azure.com";
/// What the token is asked for.
pub const SCOPE: &str = "https://management.azure.com/.default";

/// One request to Azure, without its `authorization` (the host adds the bearer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Req {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    pub fn get(url: String) -> Self {
        Self { method: "GET", url, headers: Vec::new(), body: Vec::new() }
    }
    pub fn delete(url: String) -> Self {
        Self { method: "DELETE", url, headers: Vec::new(), body: Vec::new() }
    }
    pub fn json(method: &'static str, url: String, body: &Value) -> Self {
        Self { method, url, headers: vec![("content-type".into(), "application/json".into())], body: body.to_string().into_bytes() }
    }
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// The service principal's client-credentials request to Entra ID for an ARM token.
pub fn token_request(tenant: &str, client_id: &str, client_secret: &str) -> Req {
    Req {
        method: "POST",
        url: format!("https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token"),
        headers: vec![("content-type".into(), "application/x-www-form-urlencoded".into())],
        body: format!(
            "grant_type=client_credentials&client_id={}&client_secret={}&scope={}",
            enc(client_id),
            enc(client_secret),
            enc(SCOPE)
        )
        .into_bytes(),
    }
}

/// The access token and how many seconds it lasts.
pub fn parse_token(v: &Value) -> Option<(String, i64)> {
    let t = v.get("access_token")?.as_str()?.to_owned();
    let secs = v.get("expires_in").and_then(|e| e.as_i64().or_else(|| e.as_str()?.parse().ok())).unwrap_or(3599);
    Some((t, secs))
}

fn is_guid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12]) && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A subscription id (a GUID): it goes into paths.
pub fn subscription_ok(s: &str) -> Result<&str, String> {
    if is_guid(s) { Ok(s) } else { Err(format!("{s:?} isn't an Azure subscription id (a GUID).")) }
}

/// A client (application) id: a GUID.
pub fn client_ok(s: &str) -> Result<&str, String> {
    if is_guid(s) { Ok(s) } else { Err(format!("{s:?} isn't an application (client) id (a GUID).")) }
}

/// A tenant: its GUID or a domain (`contoso.onmicrosoft.com`): it goes into the sign-in URL's path.
pub fn tenant_ok(s: &str) -> Result<&str, String> {
    let ok = (3..=256).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        && !s.starts_with('.')
        && !s.contains("..");
    if ok { Ok(s) } else { Err(format!("{s:?} isn't an Entra tenant (its id or domain).")) }
}

/// A region as ARM names them (`eastus`, `westeurope`).
pub fn location_ok(s: &str) -> Result<&str, String> {
    let ok = !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    if ok { Ok(s) } else { Err(format!("{s:?} isn't an Azure region (like eastus or westeurope).")) }
}

/// A resource group's name: letters, digits, `-`, `_`, `.`, `(`, `)`, ≤ 90, not ending in `.` (no parentheses here:
/// it goes into paths).
pub fn group_ok(s: &str) -> Result<&str, String> {
    let ok =
        (1..=90).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')) && !s.ends_with('.');
    if ok { Ok(s) } else { Err(format!("{s:?} isn't a resource group name wisp can use (letters, digits, - _ .).")) }
}

/// An error Azure answered: its code (`AuthorizationFailed`, `invalid_client`) and message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AzError {
    pub http: u16,
    pub code: String,
    pub message: String,
}

impl AzError {
    pub fn said(&self) -> String {
        let m: String = self.message.chars().take(400).collect();
        if m.is_empty() { format!("{} (HTTP {})", self.code, self.http) } else { format!("{m} ({})", self.code) }
    }
    /// The principal may not do this, or isn't one.
    pub fn denied(&self) -> bool {
        matches!(self.http, 401 | 403)
            || matches!(self.code.as_str(), "AuthorizationFailed" | "InvalidAuthenticationToken" | "invalid_client" | "unauthorized_client")
    }
}

/// An answer's error, if it is one: ARM's `{"error": {code, message}}`, or Entra's `{error, error_description}`.
pub fn error_of(http: u16, body: &[u8]) -> Option<AzError> {
    if (200..300).contains(&http) {
        return None;
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let e = v.get("error");
    let code = match e {
        Some(Value::String(s)) => s.clone(),
        Some(o) => o.get("code").and_then(Value::as_str).unwrap_or_default().to_owned(),
        None => String::new(),
    };
    let message = e
        .and_then(|o| o.get("message"))
        .or_else(|| v.get("error_description"))
        .and_then(Value::as_str)
        // Entra's descriptions run on with a trace and correlation id
        .map_or_else(|| String::from_utf8_lossy(body).chars().take(200).collect(), |m| m.lines().next().unwrap_or_default().to_owned());
    Some(AzError { http, code: if code.is_empty() { format!("HTTP{http}") } else { code }, message })
}

/// The Azure CLI's default subscription (`azureProfile.json`, which starts with a BOM): its id, name and tenant.
pub fn default_subscription(profile: &str) -> Option<(String, String, String)> {
    let v: Value = serde_json::from_str(profile.trim_start_matches('\u{feff}')).ok()?;
    let subs = v.get("subscriptions")?.as_array()?;
    let s = subs.iter().find(|s| s.get("isDefault").and_then(Value::as_bool) == Some(true)).or_else(|| subs.first())?;
    let str_of = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_owned);
    if s.get("environmentName").and_then(Value::as_str).is_some_and(|e| e != "AzureCloud") {
        return None;
    }
    Some((str_of("id")?, str_of("name").unwrap_or_default(), str_of("tenantId")?))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn names_that_go_into_urls_are_checked() {
        assert!(subscription_ok("00000000-1111-2222-3333-444444444444").is_ok());
        for bad in ["", "x", "00000000-1111-2222-3333-44444444444g", "../00000000-1111-2222-3333-444444444444"] {
            assert!(subscription_ok(bad).is_err(), "{bad}");
        }
        assert!(tenant_ok("contoso.onmicrosoft.com").is_ok() && tenant_ok("a/b").is_err() && tenant_ok("..x").is_err());
        assert!(location_ok("westeurope").is_ok() && location_ok("West Europe").is_err());
        assert!(group_ok("wisp-sandboxes").is_ok() && group_ok("a/b").is_err() && group_ok("x.").is_err() && group_ok("").is_err());
    }

    #[test]
    fn the_token_request_is_a_form_with_the_arm_scope() {
        let r = token_request("t1", "cid", "s&cret=");
        assert_eq!(r.url, "https://login.microsoftonline.com/t1/oauth2/v2.0/token");
        assert_eq!(
            String::from_utf8(r.body).unwrap(),
            "grant_type=client_credentials&client_id=cid&client_secret=s%26cret%3D&scope=https%3A%2F%2Fmanagement.azure.com%2F.default"
        );
        assert_eq!(parse_token(&serde_json::json!({"access_token":"a","expires_in":"3599"})), Some(("a".into(), 3599)));
    }

    #[test]
    fn errors_read_from_arm_and_entra_answers() {
        let e = error_of(403, br#"{"error":{"code":"AuthorizationFailed","message":"no"}}"#).unwrap();
        assert_eq!((e.code.as_str(), e.said().as_str(), e.denied()), ("AuthorizationFailed", "no (AuthorizationFailed)", true));
        let o = error_of(
            401,
            b"{\"error\":\"invalid_client\",\"error_description\":\"AADSTS7000215: Invalid client secret.\\r\\nTrace ID: x\"}",
        )
        .unwrap();
        assert_eq!((o.code.as_str(), o.message.as_str()), ("invalid_client", "AADSTS7000215: Invalid client secret."));
        assert_eq!(error_of(502, b"bad gateway").unwrap().code, "HTTP502");
        assert!(error_of(201, b"{}").is_none());
    }

    #[test]
    fn the_cli_profiles_default_subscription_is_read_through_its_bom() {
        let p = "\u{feff}{\"subscriptions\":[{\"id\":\"a\",\"name\":\"A\",\"tenantId\":\"t\",\"isDefault\":false,\"environmentName\":\"AzureCloud\"},{\"id\":\"b\",\"name\":\"B\",\"tenantId\":\"t2\",\"isDefault\":true,\"environmentName\":\"AzureCloud\"}]}";
        assert_eq!(default_subscription(p), Some(("b".into(), "B".into(), "t2".into())));
        assert_eq!(
            default_subscription("{\"subscriptions\":[{\"id\":\"c\",\"tenantId\":\"t\",\"environmentName\":\"AzureChinaCloud\"}]}"),
            None
        );
        assert_eq!(default_subscription("not json"), None);
    }
}
