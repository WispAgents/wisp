//! The HTTP a team's own sign-in uses (ADR-0150): its issuer is a URL a team owner typed, so the grid must never be
//! turned into a way to read its own network. Every call is `https` (a development grid also takes `http`), to a
//! name that resolves to public addresses only (never loopback, private, link-local such as the cloud's metadata
//! address, or carrier-grade NAT), follows no redirect, and takes at most 10 s and 1 MB.
use std::net::{IpAddr, SocketAddr};

use crate::auth::AuthHttp;

/// Whether `ip` is on the internet: not this machine, a private or shared network, link-local, multicast or reserved.
pub fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_broadcast()
                || v.is_documentation()
                || v.is_unspecified()
                || v.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || o[0] >= 240)
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return public_ip(IpAddr::V4(v4));
            }
            let s = v.segments();
            !(v.is_loopback() || v.is_unspecified() || v.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80)
        }
    }
}

/// Names resolved by the system, public addresses kept: a name with none left fails.
#[derive(Debug, Clone, Copy)]
struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let all: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let ok: Vec<SocketAddr> = all.into_iter().filter(|a| public_ip(a.ip())).collect();
            if ok.is_empty() {
                return Err(format!("{host} isn't a public address").into());
            }
            Ok(Box::new(ok.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// [`AuthHttp`] for teams' issuers.
#[derive(Debug, Clone)]
pub struct PublicHttp {
    client: reqwest::Client,
    dev: bool,
}

/// The most a team's issuer may answer.
const MAX_BYTES: usize = 1 << 20;

impl PublicHttp {
    pub fn new(dev: bool) -> Self {
        let b = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(10));
        let client = if dev { b } else { b.dns_resolver(std::sync::Arc::new(PublicOnly)) }.build().unwrap_or_default();
        Self { client, dev }
    }

    /// Whether `url` may be called: https (http on a development grid), and an address literal only when public.
    pub fn url_ok(url: &str, dev: bool) -> bool {
        let Ok(u) = url::Url::parse(url) else { return false };
        if !(u.scheme() == "https" || (dev && u.scheme() == "http")) {
            return false;
        }
        match u.host() {
            Some(url::Host::Domain(_)) => true,
            Some(url::Host::Ipv4(ip)) => dev || public_ip(ip.into()),
            Some(url::Host::Ipv6(ip)) => dev || public_ip(ip.into()),
            None => false,
        }
    }
}

impl AuthHttp for PublicHttp {
    fn call(
        &self,
        method: &str,
        url: &str,
        headers: Vec<(String, String)>,
        body: Option<(String, Vec<u8>)>,
    ) -> futures::future::BoxFuture<'static, std::result::Result<(u16, Vec<u8>), String>> {
        if !Self::url_ok(url, self.dev) {
            let why = format!("{url}: a team's sign-in reaches public https addresses only");
            return Box::pin(async move { Err(why) });
        }
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
        let mut rq = self.client.request(m, url);
        for (k, v) in headers {
            rq = rq.header(k, v);
        }
        if let Some((ct, b)) = body {
            rq = rq.header("content-type", ct).body(b);
        }
        Box::pin(async move {
            let mut r = rq.send().await.map_err(|e| e.to_string())?;
            let status = r.status().as_u16();
            let mut out = Vec::new();
            while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
                out.extend_from_slice(&chunk);
                if out.len() > MAX_BYTES {
                    return Err("the answer is too big".into());
                }
            }
            Ok((status, out))
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_are_reached() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!public_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "140.82.112.3", "2606:4700::1111"] {
            assert!(public_ip(ip.parse().unwrap()), "{ip}");
        }
        assert!(PublicHttp::url_ok("https://acme.okta.com/.well-known/openid-configuration", false));
        assert!(!PublicHttp::url_ok("http://acme.okta.com/x", false), "https only");
        assert!(!PublicHttp::url_ok("https://169.254.169.254/latest", false), "never the metadata address");
        assert!(!PublicHttp::url_ok("https://[::1]:8080/", false));
        assert!(PublicHttp::url_ok("http://127.0.0.1:9999/x", true), "a development grid reaches its fake issuer");
    }
}
