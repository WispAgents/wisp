//! A browser extension with an API key (ADR-0186, wisp for Chrome). The extension's pages and service worker have
//! their own origin (`chrome-extension://<id>`), so its writes would fail the Origin check every web page must keep
//! failing. A valid `x-wisp-key` stands in for Host and Origin there, as the phone's loopback token does (ADR-0171):
//! what those checks defend against (DNS rebinding, cross-site writes) can't send a key it can't read. Only for an
//! extension's Origin, and never through the grid's proxy. Chrome sends no CORS preflight for an extension with host
//! permissions, so nothing is added to the answer. Pure: headers and a key check in, a verdict out.
use http::HeaderMap;

use crate::trust::header;

/// `chrome-extension://<id>` or `moz-extension://<uuid>`, nothing after it: what a web page can never send.
pub fn extension_origin(origin: &str) -> bool {
    ["chrome-extension://", "moz-extension://"].iter().any(|s| {
        origin
            .strip_prefix(s)
            .is_some_and(|id| !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    })
}

/// The request comes from an extension and carries an API key that speaks with a set (`valid`).
pub fn key_ok(h: &HeaderMap, via_proxy: bool, valid: impl Fn(&str) -> bool) -> bool {
    !via_proxy && header(h, "origin").is_some_and(extension_origin) && header(h, "x-wisp-key").is_some_and(|k| !k.is_empty() && valid(k))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn hm(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, v.parse().unwrap());
        }
        h
    }

    #[test]
    fn only_an_extension_with_a_valid_key_stands_in_for_origin() {
        let good = |k: &str| k == "key1";
        let ext = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
        assert!(key_ok(&hm(&[("origin", ext), ("x-wisp-key", "key1")]), false, good));
        assert!(key_ok(&hm(&[("origin", "moz-extension://1b2c-3d4e"), ("x-wisp-key", "key1")]), false, good));
        assert!(!key_ok(&hm(&[("origin", ext), ("x-wisp-key", "nope")]), false, good), "a wrong key");
        assert!(!key_ok(&hm(&[("origin", ext)]), false, good), "no key");
        assert!(!key_ok(&hm(&[("origin", ext), ("x-wisp-key", "key1")]), true, good), "never through the proxy");
        assert!(!key_ok(&hm(&[("origin", "https://evil.example"), ("x-wisp-key", "key1")]), false, good), "a web page with a key");
        assert!(!key_ok(&hm(&[("x-wisp-key", "key1")]), false, good), "no Origin: the usual checks");
        assert!(!key_ok(&hm(&[("origin", "chrome-extension://abc/x"), ("x-wisp-key", "key1")]), false, good));
        assert!(!key_ok(&hm(&[("origin", "null"), ("x-wisp-key", "key1")]), false, good));
    }
}
