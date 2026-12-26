//! wisp.sandbox-aws's pure half (ADR-0192 §6.4): every AWS request the provider sends, built and SigV4-signed here
//! ([`Call::signed`]), and every answer read back. Sans-IO: the host sends the request through the kernel's `Net`,
//! passes the time in, and reads `~/.aws` itself ([`creds`] parses it).
//!
//! What a sandbox is made with never holds a secret ([`ecs::run_task`]): ECS keeps a task's overrides in
//! `DescribeTasks` and `CloudTrail`, so the box gets its sign-ins and env in its claim (§3.2), over its pinned TLS.

pub mod creds;
pub mod ec2;
pub mod ecs;
pub mod iam;
pub mod logs;
pub mod microvm;
mod xml;

use serde_json::Value;
use wisp_cloudsign::sigv4;

pub use xml::{El, parse as parse_xml};

/// The image a sandbox runs unless the destination names another: the registry every release is pushed to.
pub const IMAGE: &str = "ghcr.io/wispagents/sandbox:slim";
/// What setup makes, by name, so a second setup (or another computer's) finds them.
pub const CLUSTER: &str = "wisp-sandboxes";
pub const EXEC_ROLE: &str = "wisp-sandbox-exec-role";
pub const LOG_GROUP: &str = "/wisp/sandboxes";
pub const SECURITY_GROUP: &str = "wisp-sandbox-sg";
pub const FAMILY: &str = "wisp-sandbox";
/// The container's name in the task definition (and its log streams': `sb/wisp/<task id>`).
pub const CONTAINER: &str = "wisp";
pub const STREAM_PREFIX: &str = "sb";
/// The port wisp serves TLS on in the task; the security group opens it to this computer's address only.
pub const PORT: u16 = 4477;
/// `RunTask`'s `startedBy`: every task wisp made (`ListTasks` filters on it).
pub const STARTED_BY: &str = "wisp";
/// Where a host learns its own public address (the one its security group rule names).
pub const CHECKIP: &str = "https://checkip.amazonaws.com/";

/// One request to AWS, unsigned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// the signing name: `ecs`, `ec2`, `iam`, `lambda`, `logs`, `s3`, `sts`
    pub service: &'static str,
    /// the region it's signed for (IAM's is `us-east-1`)
    pub region: String,
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// a REST call's operation (its URL doesn't say it); empty for the others
    pub name: &'static str,
}

/// Who signs: an access key, its secret and (temporary credentials) a session token.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Keys {
    pub key_id: String,
    pub secret: String,
    pub session_token: Option<String>,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys").field("key_id", &self.key_id).finish_non_exhaustive()
    }
}

/// A region as AWS names them (`us-east-1`, `eu-central-2`): it goes into hostnames, so nothing else passes.
pub fn region_ok(r: &str) -> Result<&str, String> {
    let ok = !r.is_empty() && r.len() <= 32 && r.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok { Ok(r) } else { Err(format!("{r:?} isn't an AWS region (like us-east-1).")) }
}

/// A region of AWS's commercial partition: China's and `GovCloud`'s have their own endpoints, ARNs and accounts.
pub fn commercial(r: &str) -> Result<&str, String> {
    let r = region_ok(r)?;
    if r.starts_with("cn-") || r.starts_with("us-gov-") || r.starts_with("us-iso") || r.starts_with("eu-isoe") {
        return Err(format!("{r} is outside AWS's commercial regions, which are all wisp sandboxes run in for now."));
    }
    Ok(r)
}

/// `https://<service>.<region>.amazonaws.com/`
pub fn endpoint(service: &str, region: &str) -> String {
    format!("https://{service}.{region}.amazonaws.com/")
}

impl Call {
    /// A JSON 1.1 call (ECS, `CloudWatch` Logs): `POST /` with `X-Amz-Target: <prefix>.<op>`.
    pub fn json(service: &'static str, region: &str, target: &str, body: &Value) -> Self {
        Self {
            service,
            region: region.to_owned(),
            method: "POST",
            url: endpoint(service, region),
            headers: vec![("content-type".into(), "application/x-amz-json-1.1".into()), ("x-amz-target".into(), target.to_owned())],
            body: body.to_string().into_bytes(),
            name: "",
        }
    }

    /// A Query API call (EC2, IAM, STS): a form `POST /` with `Action` and `Version` first.
    pub fn query(service: &'static str, region: &str, url: String, action: &str, version: &str, params: &[(String, String)]) -> Self {
        let mut f = url::form_urlencoded::Serializer::new(String::new());
        f.append_pair("Action", action).append_pair("Version", version);
        for (k, v) in params {
            f.append_pair(k, v);
        }
        Self {
            service,
            region: region.to_owned(),
            method: "POST",
            url,
            headers: vec![("content-type".into(), "application/x-www-form-urlencoded; charset=utf-8".into())],
            body: f.finish().into_bytes(),
            name: "",
        }
    }

    /// What it does, for an error's words: its name, the JSON target's operation, else the Query API's `Action`.
    pub fn op(&self) -> String {
        if !self.name.is_empty() {
            return self.name.to_owned();
        }
        if let Some((_, t)) = self.headers.iter().find(|(k, _)| k == "x-amz-target") {
            return t.rsplit('.').next().unwrap_or(t).to_owned();
        }
        url::form_urlencoded::parse(&self.body).find(|(k, _)| k == "Action").map(|(_, v)| v.into_owned()).unwrap_or_default()
    }

    /// Whether AWS's `code` means these keys may not do this (or aren't keys at all), not that something's down.
    pub fn denied(code: &str) -> bool {
        matches!(
            code,
            "AccessDenied"
                | "AccessDeniedException"
                | "UnauthorizedOperation"
                | "UnrecognizedClientException"
                | "InvalidClientTokenId"
                | "SignatureDoesNotMatch"
                | "ExpiredToken"
                | "ExpiredTokenException"
                | "AuthFailure"
                | "InvalidSignatureException"
        )
    }

    /// Its headers with `SigV4`'s added; `stamp` is `YYYYMMDDTHHMMSSZ` ([`wisp_cloudsign::amz_date`]).
    pub fn signed(&self, k: &Keys, stamp: &str) -> Result<Vec<(String, String)>, String> {
        let hs: Vec<(&str, &str)> = self.headers.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let creds = sigv4::Creds { key_id: &k.key_id, secret: &k.secret, session_token: k.session_token.as_deref() };
        let scope = sigv4::Scope { region: &self.region, service: self.service };
        let req = sigv4::Request { method: self.method, url: &self.url, headers: &hs, body: &self.body };
        let added = sigv4::sign(creds, scope, req, stamp).map_err(|e| e.to_string())?;
        let mut out = self.headers.clone();
        out.extend(added);
        Ok(out)
    }
}

/// An error AWS answered: its code (`ClusterNotFoundException`, `InvalidGroup.Duplicate`) and its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwsError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl AwsError {
    pub fn is(&self, code: &str) -> bool {
        self.code == code
    }
    /// The words a user sees: AWS's own message, with its code when the message doesn't say it.
    pub fn said(&self) -> String {
        let m: String = self.message.chars().take(400).collect();
        if m.is_empty() { format!("{} (HTTP {})", self.code, self.status) } else { format!("{m} ({})", self.code) }
    }
}

/// An answer's error, if it is one: JSON's `__type`/`message`, or the Query APIs' `<Error><Code>`.
pub fn error_of(status: u16, body: &[u8]) -> Option<AwsError> {
    if (200..300).contains(&status) {
        return None;
    }
    let text = String::from_utf8_lossy(body);
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        let ty = v.get("__type").or_else(|| v.get("code")).and_then(Value::as_str).unwrap_or_default();
        let code = ty.rsplit('#').next().unwrap_or(ty).to_owned();
        let message = ["message", "Message"].iter().find_map(|k| v.get(*k).and_then(Value::as_str)).unwrap_or_default().to_owned();
        return Some(AwsError { status, code: if code.is_empty() { format!("HTTP{status}") } else { code }, message });
    }
    if let Some(x) = xml::parse(&text) {
        return Some(AwsError {
            status,
            code: x.find("Code").unwrap_or("Unknown").to_owned(),
            message: x.find("Message").unwrap_or_default().to_owned(),
        });
    }
    Some(AwsError { status, code: format!("HTTP{status}"), message: text.chars().take(200).collect() })
}

/// `https://checkip.amazonaws.com/`'s answer: this computer's public IPv4.
pub fn parse_checkip(body: &str) -> Option<core::net::Ipv4Addr> {
    body.trim().parse().ok()
}

/// STS `GetCallerIdentity`: the account the keys belong to.
pub fn caller_identity(region: &str) -> Call {
    Call::query("sts", region, endpoint("sts", region), "GetCallerIdentity", "2011-06-15", &[])
}

pub fn parse_account(body: &str) -> Option<String> {
    xml::parse(body)?.find("Account").map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_are_signed_for_their_service_and_region() {
        let c = Call::json("ecs", "eu-west-1", "AmazonEC2ContainerServiceV20141113.ListTasks", &serde_json::json!({}));
        assert_eq!((c.url.as_str(), c.op().as_str()), ("https://ecs.eu-west-1.amazonaws.com/", "ListTasks"));
        let k = Keys { key_id: "AKID".into(), secret: "s3cr3t".into(), session_token: Some("tok".into()) };
        let h = c.signed(&k, "20261207T120000Z").unwrap();
        let auth = &h.iter().find(|(n, _)| n == "authorization").unwrap().1;
        assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=AKID/20261207/eu-west-1/ecs/aws4_request"), "{auth}");
        assert!(h.iter().any(|(n, v)| n == "x-amz-security-token" && v == "tok"));
        assert!(!format!("{k:?}").contains("s3cr3t") && !format!("{k:?}").contains("tok"));
        let q = Call::query(
            "ec2",
            "eu-west-1",
            endpoint("ec2", "eu-west-1"),
            "DescribeVpcs",
            "2016-11-15",
            &[("Filter.1.Name".into(), "is default".into())],
        );
        assert_eq!(q.op(), "DescribeVpcs");
        assert!(Call::denied("UnauthorizedOperation") && !Call::denied("ClusterNotFoundException"));
        assert_eq!(String::from_utf8(q.body).unwrap(), "Action=DescribeVpcs&Version=2016-11-15&Filter.1.Name=is+default");
    }

    #[test]
    fn regions_go_into_hostnames_only_when_they_look_like_one() {
        assert!(region_ok("us-east-1").is_ok() && region_ok("ap-southeast-4").is_ok());
        for bad in ["", "evil.com/", "US-EAST-1", "a b", "x.y"] {
            assert!(region_ok(bad).is_err(), "{bad}");
        }
        assert!(commercial("eu-west-3").is_ok() && commercial("cn-north-1").is_err() && commercial("us-gov-west-1").is_err());
    }

    #[test]
    fn errors_read_from_json_and_xml_answers() {
        let j = br#"{"__type":"com.amazonaws.ecs#ClusterNotFoundException","message":"Cluster not found."}"#;
        let e = error_of(400, j).unwrap();
        assert!(e.is("ClusterNotFoundException") && e.said() == "Cluster not found. (ClusterNotFoundException)");
        let x = br"<Response><Errors><Error><Code>InvalidGroup.NotFound</Code><Message>no such group</Message></Error></Errors></Response>";
        assert!(error_of(400, x).unwrap().is("InvalidGroup.NotFound"));
        let iam = br"<ErrorResponse><Error><Type>Sender</Type><Code>NoSuchEntity</Code><Message>The role cannot be found.</Message></Error></ErrorResponse>";
        assert!(error_of(404, iam).unwrap().is("NoSuchEntity"));
        assert!(error_of(200, b"{}").is_none());
        assert_eq!(error_of(502, b"bad gateway").unwrap().code, "HTTP502");
        assert_eq!(parse_checkip("203.0.113.9\n"), Some("203.0.113.9".parse().unwrap()));
        assert_eq!(parse_account("<GetCallerIdentityResponse><GetCallerIdentityResult><Account>123456789012</Account></GetCallerIdentityResult></GetCallerIdentityResponse>").as_deref(), Some("123456789012"));
    }
}
