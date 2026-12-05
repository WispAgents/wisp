//! The phone app on an SSH computer (ADR-0171). The app's page is its own (`https://localhost` on Android,
//! `capacitor://localhost` on the iPhone) and reaches this wisp through an SSH tunnel at `http://127.0.0.1:<port>`,
//! on a port the phone picked: so its requests come cross-origin, with a Host that may not be ours. It proves who it is
//! with the loopback token instead: wisp writes it to `server.json` (0600), the app reads it over SSH and sends
//! `Authorization: Bearer <token>`. A valid token stands in for the Host and Origin checks, and only then does the
//! answer carry CORS headers for the app's own origins: another page on `localhost` still can't read wisp.
//!
//! Pure: headers in, a verdict or headers out.
use http::{HeaderMap, HeaderValue, Method, StatusCode};

use crate::auth;
use crate::respond::{self, Answer};
use crate::trust::header;

/// The phone apps' page origins (Capacitor's defaults): Android, the iPhone, Android's older http scheme.
pub const APP_ORIGINS: [&str; 3] = ["https://localhost", "capacitor://localhost", "http://localhost"];

/// What the app's client sends (`@wisp/client`, the sync link, the shell). Never `x-wisp-token` or the proxy's
/// headers: the bearer is the app's only proof.
const ALLOW_HEADERS: &str = "authorization, content-type, idempotency-key, last-event-id, x-wisp-build, x-wisp-client, x-wisp-offline, x-wisp-plugin, x-wisp-session, x-wisp-surface";

/// The request's Origin when it is one of the apps'.
pub fn app_origin(h: &HeaderMap) -> Option<&'static str> {
    let o = header(h, "origin")?;
    APP_ORIGINS.into_iter().find(|a| *a == o)
}

/// `Authorization: Bearer <token>`'s token.
pub fn bearer(h: &HeaderMap) -> Option<&str> {
    let v = header(h, "authorization")?;
    let (scheme, token) = v.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim()).filter(|t| !t.is_empty())
}

/// The request carries this boot's loopback token. Never through the grid's proxy: there a bearer is the grid's own
/// or a webhook sender's, and the proxy already said who is asking.
pub fn token_ok(h: &HeaderMap, master: &str, via_proxy: bool) -> bool {
    !via_proxy && bearer(h).is_some_and(|t| auth::same(t, &auth::loopback_token(master)))
}

/// A browser's preflight from an app's page: answered before anything else (it carries no token; the request after
/// it must). `None` for any other OPTIONS, which goes on to the 404 it always got.
pub fn preflight(method: &Method, h: &HeaderMap) -> Option<Answer> {
    if method != Method::OPTIONS || header(h, "access-control-request-method").is_none() {
        return None;
    }
    let origin = app_origin(h)?;
    let mut a = Answer::new(respond::full(bytes::Bytes::new()));
    *a.status_mut() = StatusCode::NO_CONTENT;
    let hs = a.headers_mut();
    allow_origin(hs, origin);
    hs.insert("access-control-allow-methods", HeaderValue::from_static("GET, HEAD, POST, PUT, PATCH, DELETE"));
    hs.insert("access-control-allow-headers", HeaderValue::from_static(ALLOW_HEADERS));
    hs.insert("access-control-max-age", HeaderValue::from_static("600"));
    Some(a)
}

/// The app's page may read this answer: only for a request that carried a valid token.
pub fn allow(a: &mut Answer, origin: &'static str) {
    let hs = a.headers_mut();
    allow_origin(hs, origin);
    hs.insert("access-control-expose-headers", HeaderValue::from_static("*"));
}

fn allow_origin(hs: &mut HeaderMap, origin: &'static str) {
    hs.insert("access-control-allow-origin", HeaderValue::from_static(origin));
    hs.append("vary", HeaderValue::from_static("Origin"));
}

#[cfg(test)]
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
    fn only_this_boots_loopback_token_counts_and_never_through_the_proxy() {
        let t = auth::loopback_token("m");
        let ok = hm(&[("authorization", &format!("Bearer {t}"))]);
        assert!(token_ok(&ok, "m", false));
        assert!(token_ok(&hm(&[("authorization", &format!("bearer  {t}"))]), "m", false), "scheme is case-blind");
        assert!(!token_ok(&ok, "m", true), "through the grid a bearer is someone else's");
        assert!(!token_ok(&ok, "other boot", false));
        assert!(!token_ok(&hm(&[("authorization", "Bearer m")]), "m", false), "the master itself isn't the loopback token");
        assert!(!token_ok(&hm(&[("authorization", "Basic abc")]), "m", false));
        assert!(!token_ok(&HeaderMap::new(), "m", false));
    }

    #[test]
    fn a_preflight_is_answered_for_the_apps_origins_only() {
        let pre = |o: &str| preflight(&Method::OPTIONS, &hm(&[("origin", o), ("access-control-request-method", "POST")]));
        let a = pre("https://localhost").unwrap();
        assert_eq!(a.status(), 204);
        assert_eq!(a.headers()["access-control-allow-origin"], "https://localhost");
        assert!(a.headers()["access-control-allow-headers"].to_str().unwrap().contains("authorization"));
        assert!(a.headers()["access-control-allow-headers"].to_str().unwrap().contains("x-wisp-client"), "the sync link sends it");
        assert!(!a.headers()["access-control-allow-headers"].to_str().unwrap().contains("x-wisp-token"));
        assert!(pre("capacitor://localhost").is_some());
        assert!(pre("https://localhost:8443").is_none(), "a dev server on another port isn't the app");
        assert!(pre("https://evil.example").is_none());
        assert!(preflight(&Method::OPTIONS, &hm(&[("origin", "https://localhost")])).is_none(), "not a preflight");
        assert!(preflight(&Method::GET, &hm(&[("origin", "https://localhost"), ("access-control-request-method", "GET")])).is_none());
    }
}
