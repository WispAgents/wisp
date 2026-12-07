//! AWS Signature Version 4 for any service (generalised from the grid's SES sender). The canonical request is
//! built from the method, the URL (its path encoded twice, S3's once; its query sorted), the headers given plus
//! `host` and `x-amz-date` (and `x-amz-security-token` for temporary credentials), and the body's SHA-256.

use hmac::{Hmac, Mac as _};
use sha2::{Digest as _, Sha256};

use crate::{Error, Result, hex};

/// Who signs. `session_token`: temporary credentials (SSO, an assumed role).
#[derive(Clone, Copy)]
pub struct Creds<'a> {
    pub key_id: &'a str,
    pub secret: &'a str,
    pub session_token: Option<&'a str>,
}

impl std::fmt::Debug for Creds<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never the secret or the token
        f.debug_struct("Creds").field("key_id", &self.key_id).finish_non_exhaustive()
    }
}

/// What is signed.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    /// headers sent and signed (`content-type`, `x-amz-target`, …): `host` and `x-amz-date` are added
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
}

/// Where: `us-east-1`, `ecs`.
#[derive(Debug, Clone, Copy)]
pub struct Scope<'a> {
    pub region: &'a str,
    pub service: &'a str,
}

fn hmac(key: &[u8], s: &str) -> Vec<u8> {
    let Ok(mut m) = Hmac::<Sha256>::new_from_slice(key) else { return Vec::new() };
    m.update(s.as_bytes());
    m.finalize().into_bytes().to_vec()
}

/// RFC 3986 unreserved characters stay; everything else is `%XX` (uppercase). `/` stays in a path.
fn encode(s: &str, path: bool) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') || (path && b == b'/') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// `host[:port]` as the request sends it (a default port left out).
fn host_of(u: &url::Url) -> Result<String> {
    let h = u.host_str().ok_or_else(|| Error::Invalid(format!("{u} names no host")))?;
    Ok(u.port().map_or_else(|| h.to_owned(), |p| format!("{h}:{p}")))
}

fn canonical_query(u: &url::Url) -> String {
    let mut q: Vec<(String, String)> = u.query_pairs().map(|(k, v)| (encode(&k, false), encode(&v, false))).collect();
    q.sort();
    q.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")
}

/// A header's value as signed: trimmed, inner runs of spaces made one.
fn trimmed(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The headers to add to `r` to send it signed: `x-amz-date`, `x-amz-security-token` (temporary credentials) and
/// `authorization`. `stamp`: `YYYYMMDDTHHMMSSZ` ([`crate::amz_date`]).
pub fn sign(c: Creds<'_>, s: Scope<'_>, r: Request<'_>, stamp: &str) -> Result<Vec<(String, String)>> {
    if stamp.len() != 16 {
        return Err(Error::Invalid(format!("{stamp} isn't a YYYYMMDDTHHMMSSZ time")));
    }
    let u = url::Url::parse(r.url).map_err(|e| Error::Invalid(format!("{}: {e}", r.url)))?;
    let mut headers: Vec<(String, String)> = r.headers.iter().map(|(k, v)| (k.to_ascii_lowercase(), trimmed(v))).collect();
    headers.retain(|(k, _)| k != "host" && k != "x-amz-date" && k != "authorization" && k != "x-amz-security-token");
    headers.push(("host".into(), host_of(&u)?));
    headers.push(("x-amz-date".into(), stamp.to_owned()));
    if let Some(t) = c.session_token {
        headers.push(("x-amz-security-token".into(), t.to_owned()));
    }
    headers.sort();
    let signed = headers.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(";");
    let canon_headers = headers.iter().fold(String::new(), |mut acc, (k, v)| {
        acc.push_str(k);
        acc.push(':');
        acc.push_str(v);
        acc.push('\n');
        acc
    });
    let path = if u.path().is_empty() { "/" } else { u.path() };
    // the URL's path is encoded once already; every service but S3 signs it encoded again
    let path = if s.service == "s3" { path.to_owned() } else { encode(path, true) };
    let canon = [r.method, &path, &canonical_query(&u), &canon_headers, &signed, &hex(&Sha256::digest(r.body))].join("\n");
    let day = &stamp[..8];
    let scope = format!("{day}/{}/{}/aws4_request", s.region, s.service);
    let to_sign = ["AWS4-HMAC-SHA256", stamp, &scope, &hex(&Sha256::digest(canon.as_bytes()))].join("\n");
    let key = [day, s.region, s.service, "aws4_request"].iter().fold(format!("AWS4{}", c.secret).into_bytes(), |k, p| hmac(&k, p));
    let signature = hex(&hmac(&key, &to_sign));
    let mut out = vec![("x-amz-date".to_owned(), stamp.to_owned())];
    if let Some(t) = c.session_token {
        out.push(("x-amz-security-token".into(), t.to_owned()));
    }
    out.push((
        "authorization".into(),
        format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={signature}", c.key_id),
    ));
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const C: Creds<'static> = Creds { key_id: "AKIDEXAMPLE", secret: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY", session_token: None };
    const S: Scope<'static> = Scope { region: "us-east-1", service: "service" };
    const STAMP: &str = "20150830T123600Z";

    fn auth(h: &[(String, String)]) -> &str {
        &h.iter().find(|(k, _)| k == "authorization").unwrap().1
    }

    /// AWS's `SigV4` test suite: `get-vanilla` and `get-vanilla-query-order-key-case`.
    #[test]
    fn signs_as_awss_test_suite_says() {
        let r = Request { method: "GET", url: "https://example.amazonaws.com/", headers: &[], body: b"" };
        assert_eq!(
            auth(&sign(C, S, r, STAMP).unwrap()),
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
        );
        let r = Request { url: "https://example.amazonaws.com/?Param2=value2&Param1=value1", ..r };
        assert!(
            auth(&sign(C, S, r, STAMP).unwrap()).ends_with("Signature=b97d918cfa904a5beff61c982a1b6f458b799221646efd99d3219ec94cdf2500")
        );
    }

    #[test]
    fn temporary_credentials_sign_their_token_and_bad_input_is_refused() {
        let c = Creds { session_token: Some("tok"), ..C };
        let r = Request {
            method: "POST",
            url: "https://ecs.us-east-1.amazonaws.com/",
            headers: &[("Content-Type", " application/x-amz-json-1.1 ")],
            body: b"{}",
        };
        let h = sign(c, Scope { service: "ecs", ..S }, r, STAMP).unwrap();
        assert_eq!(h[1], ("x-amz-security-token".into(), "tok".into()));
        assert!(auth(&h).contains("SignedHeaders=content-type;host;x-amz-date;x-amz-security-token,"), "{h:?}");
        assert!(sign(C, S, Request { url: "not a url", ..r }, STAMP).is_err());
        assert!(sign(C, S, r, "2015").is_err());
        assert!(!format!("{c:?}").contains("wJalr") && !format!("{c:?}").contains("tok"));
    }

    #[test]
    fn paths_are_encoded_twice_but_for_s3() {
        assert_eq!(encode("/a b/%20", true), "/a%20b/%2520");
        assert_eq!(encode("a/b", false), "a%2Fb");
    }
}
