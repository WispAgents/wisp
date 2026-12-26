//! Sign in with Apple end to end through the edge (ADR-0172): out with `form_post`, Apple's POST turned into the GET
//! callback (the name kept on the flow, never in the URL), the client secret an ES256 JWT, the account keyed by `sub`,
//! and the sign-in page putting Apple first on an Apple device.
#![allow(clippy::unwrap_used, clippy::too_many_lines, clippy::many_single_char_names, clippy::needless_pass_by_value)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use http::HeaderMap;
use http_body_util::BodyExt as _;
use p256::pkcs8::EncodePrivateKey as _;
use serde_json::{Value, json};

use super::super::Grid;
use crate::auth::{APPLE_ISSUER, AuthHttp, FLOW_COOKIE};
use crate::clock::ManualClock;
use crate::db::Db;
use crate::hostd::ProcessHost;
use crate::http::Resp;

/// The team's Sign in with Apple key (test-only).
fn team_key() -> p256::ecdsa::SigningKey {
    p256::ecdsa::SigningKey::from_bytes(&[9u8; 32].into()).unwrap()
}

/// Apple's own ID-token key (test-only).
fn apple_key() -> p256::ecdsa::SigningKey {
    p256::ecdsa::SigningKey::from_bytes(&[5u8; 32].into()).unwrap()
}

/// A fake appleid.apple.com: discovery, its JWKS, and a token endpoint whose ID token says `claims`.
#[derive(Default)]
struct Apple {
    claims: Mutex<Value>,
    token_forms: Mutex<Vec<String>>,
}

impl AuthHttp for Apple {
    fn call(
        &self,
        _m: &str,
        url: &str,
        _h: Vec<(String, String)>,
        body: Option<(String, Vec<u8>)>,
    ) -> futures::future::BoxFuture<'static, std::result::Result<(u16, Vec<u8>), String>> {
        use p256::ecdsa::signature::Signer as _;
        let v = if url.ends_with("/.well-known/openid-configuration") {
            json!({ "issuer": APPLE_ISSUER, "authorization_endpoint": format!("{APPLE_ISSUER}/auth/authorize"), "token_endpoint": format!("{APPLE_ISSUER}/auth/token"), "jwks_uri": format!("{APPLE_ISSUER}/auth/keys") })
        } else if url.ends_with("/auth/keys") {
            let pt = apple_key().verifying_key().to_encoded_point(false);
            json!({ "keys": [{ "kty": "EC", "kid": "AK1", "crv": "P-256", "x": B64URL.encode(pt.x().unwrap()), "y": B64URL.encode(pt.y().unwrap()) }] })
        } else if url.ends_with("/auth/token") {
            self.token_forms.lock().unwrap().push(body.map(|(_, b)| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default());
            let h = B64URL.encode(json!({ "alg": "ES256", "kid": "AK1" }).to_string());
            let p = B64URL.encode(self.claims.lock().unwrap().to_string());
            let sig: p256::ecdsa::Signature = apple_key().sign(format!("{h}.{p}").as_bytes());
            json!({ "access_token": "at", "id_token": format!("{h}.{p}.{}", B64URL.encode(sig.to_bytes())) })
        } else {
            json!({ "error": "nope" })
        };
        Box::pin(async move { Ok((200, v.to_string().into_bytes())) })
    }
}

fn grid(name: &str, apple: Value) -> (Arc<Grid>, Arc<ManualClock>) {
    let dir = std::env::temp_dir().join(format!("wisp-grid-apple-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::secrets::ensure_master(&dir).unwrap();
    let cfg = crate::config::for_test(
        &dir,
        json!({ "domain": "wisp.localhost", "auth": { "providers": { "github": { "clientId": "gh", "clientSecret": "s" }, "apple": apple } } }),
    )
    .unwrap();
    let clock = ManualClock::new(1_800_000_000_000);
    let shared: crate::clock::SharedClock = clock.clone();
    let url_cfg = cfg.clone();
    let boxes = ProcessHost::new(
        crate::hostd::ProcessOptions {
            bin: "/nonexistent/wisp".into(),
            data: dir,
            idle_ms: 60_000,
            check_ms: 1000,
            start_ms: 2_000,
            max_running: 1,
            env: Vec::new(),
            url_of: Arc::new(move |h| url_cfg.instance_url(h)),
            boxd: None,
            previews: false,
            max_running_per_user: 4,
            wake_retry_ms: 30_000,
            queue_ms: 120_000,
        },
        shared.clone(),
    );
    (Grid::new(cfg, Arc::new(Db::memory().unwrap()), shared, boxes), clock)
}

fn apple_cfg() -> Value {
    let pem = team_key().to_pkcs8_pem(p256::pkcs8::LineEnding::LF).unwrap().to_string();
    json!({ "clientId": "dev.trywisp.grid", "clientSecret": pem, "teamId": "TEAM123456", "keyId": "KEY1234567" })
}

fn location(r: &Resp) -> String {
    r.headers()["location"].to_str().unwrap().to_owned()
}

fn set_cookie(r: &Resp, name: &str) -> Option<String> {
    r.headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .find(|c| c.starts_with(&format!("{name}=")))
}

async fn text(r: Resp) -> String {
    String::from_utf8(r.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

fn form_headers() -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert("content-type", "application/x-www-form-urlencoded".parse().unwrap());
    h
}

fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish().into_bytes()
}

/// Out to Apple: its query and this browser's flow cookie.
async fn start(g: &Grid) -> (HashMap<String, String>, HeaderMap) {
    let r = g.auth_start(&HeaderMap::new(), "apple", "return=/gallery").await.unwrap();
    let to = url::Url::parse(&location(&r)).unwrap();
    assert!(to.as_str().starts_with(&format!("{APPLE_ISSUER}/auth/authorize")), "{to}");
    let q: HashMap<String, String> = to.query_pairs().into_owned().collect();
    let mut h = HeaderMap::new();
    h.insert("cookie", set_cookie(&r, FLOW_COOKIE).unwrap().parse().unwrap());
    (q, h)
}

/// The provider's own page posts to the callback, by the grid's routes as a browser's request takes them.
async fn post(g: &Grid, id: &str, form: &[u8]) -> Resp {
    let to = ["auth", id, "callback"];
    let r = g.account_routes(&http::Method::POST, &to, "", &form_headers(), None, form, &super::super::Who::Nobody).await;
    r.expect("the callback takes a POST").unwrap()
}

fn token_claims(g: &Grid, q: &HashMap<String, String>, sub: &str) -> Value {
    let now = g.clock.now_ms() / 1000;
    json!({ "iss": APPLE_ISSUER, "aud": "dev.trywisp.grid", "sub": sub, "nonce": q["nonce"], "exp": now + 600, "iat": now,
            "email": "x7k2@privaterelay.appleid.com", "email_verified": "true", "is_private_email": "true" })
}

#[tokio::test(flavor = "multi_thread")]
async fn apple_posts_back_the_grid_redirects_to_the_callback_and_signs_in_by_sub_with_the_first_name() {
    let (g, _) = grid("e2e", apple_cfg());
    let apple = Arc::new(Apple::default());
    g.signin.set_http(apple.clone());

    // out: form_post, Apple's scopes, state and nonce, no PKCE
    let (q, cookie) = start(&g).await;
    assert_eq!((q["response_mode"].as_str(), q["scope"].as_str()), ("form_post", "name email"));
    assert_eq!(q["client_id"], "dev.trywisp.grid");
    assert_eq!(q["redirect_uri"], "http://wisp.localhost:8080/auth/apple/callback");
    assert!(!q.contains_key("code_challenge"), "Apple gets no PKCE");

    // back: Apple's cross-site POST carries no cookie; the grid sends the browser to the GET callback
    let user = r#"{"name":{"firstName":"Ada","lastName":"Lovelace"},"email":"x7k2@privaterelay.appleid.com"}"#;
    let posted = post(&g, "apple", &form(&[("code", "c1"), ("state", &q["state"]), ("user", user)])).await;
    assert_eq!(posted.status().as_u16(), 302);
    let to = location(&posted);
    assert_eq!(to, format!("/auth/apple/callback?code=c1&state={}", q["state"]));
    assert!(!to.contains("Ada"), "the name never goes in the URL");

    *apple.claims.lock().unwrap() = token_claims(&g, &q, "001234.abcd.0042");
    let done = g.auth_callback(&cookie, "apple", to.split_once('?').unwrap().1).await;
    assert_eq!(done.status().as_u16(), 302, "{}", text(done).await);
    assert_eq!(location(&done), "/gallery");
    let session = set_cookie(&done, super::super::COOKIE).unwrap();
    let u = g.accounts.session(session.split_once('=').unwrap().1).unwrap().unwrap();
    assert_eq!(u.name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(u.email.as_deref(), Some("x7k2@privaterelay.appleid.com"));

    // the client secret: an ES256 JWT from the team for the Services ID, signed with the team's key; no verifier
    let sent = apple.token_forms.lock().unwrap().last().cloned().unwrap();
    let f: HashMap<String, String> = url::form_urlencoded::parse(sent.as_bytes()).into_owned().collect();
    assert!(!f.contains_key("code_verifier"));
    let secret = &f["client_secret"];
    let parts: Vec<&str> = secret.split('.').collect();
    let header: Value = serde_json::from_slice(&B64URL.decode(parts[0]).unwrap()).unwrap();
    let claims: Value = serde_json::from_slice(&B64URL.decode(parts[1]).unwrap()).unwrap();
    assert_eq!((header["alg"].as_str(), header["kid"].as_str()), (Some("ES256"), Some("KEY1234567")));
    assert_eq!(
        (claims["iss"].as_str(), claims["sub"].as_str(), claims["aud"].as_str()),
        (Some("TEAM123456"), Some("dev.trywisp.grid"), Some(APPLE_ISSUER))
    );
    assert!(claims["exp"].as_i64().unwrap() - claims["iat"].as_i64().unwrap() <= 300);
    // it verifies with the team's public key
    {
        use p256::ecdsa::signature::Verifier as _;
        let sig = p256::ecdsa::Signature::from_slice(&B64URL.decode(parts[2]).unwrap()).unwrap();
        assert!(team_key().verifying_key().verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).is_ok());
    }

    // again: the same sub is the same account, and a name in a (replayed) answer never renames it
    let (q2, cookie2) = start(&g).await;
    let other = r#"{"name":{"firstName":"Mallory","lastName":""}}"#;
    let to2 = location(&post(&g, "apple", &form(&[("code", "c2"), ("state", &q2["state"]), ("user", other)])).await);
    *apple.claims.lock().unwrap() = token_claims(&g, &q2, "001234.abcd.0042");
    let again = g.auth_callback(&cookie2, "apple", to2.split_once('?').unwrap().1).await;
    let s2 = set_cookie(&again, super::super::COOKIE).unwrap();
    let u2 = g.accounts.session(s2.split_once('=').unwrap().1).unwrap().unwrap();
    assert_eq!((u2.id.as_str(), u2.name.as_deref()), (u.id.as_str(), Some("Ada Lovelace")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_post_callback_without_the_flow_cookie_or_for_another_provider_signs_nobody_in() {
    let (g, _) = grid("refuse", apple_cfg());
    let apple = Arc::new(Apple::default());
    g.signin.set_http(apple.clone());
    let (q, _cookie) = start(&g).await;
    *apple.claims.lock().unwrap() = token_claims(&g, &q, "001234.abcd.0042");

    // another browser (no flow cookie) follows the redirect: refused, no session
    let to = location(&post(&g, "apple", &form(&[("code", "c1"), ("state", &q["state"])])).await);
    let r = g.auth_callback(&HeaderMap::new(), "apple", to.split_once('?').unwrap().1).await;
    assert_eq!(r.status().as_u16(), 400);
    assert!(set_cookie(&r, super::super::COOKIE).is_none());

    // GitHub answers with a GET: a POST to its callback is refused outright
    let gh = post(&g, "github", &form(&[("code", "c1"), ("state", &q["state"])])).await;
    assert_eq!(gh.status().as_u16(), 405);

    // the person cancelled at Apple: told so in words, nobody signed in
    let (q3, cookie3) = start(&g).await;
    let to3 = location(&post(&g, "apple", &form(&[("error", "user_cancelled_authorize"), ("state", &q3["state"])])).await);
    let r3 = g.auth_callback(&cookie3, "apple", to3.split_once('?').unwrap().1).await;
    assert!(set_cookie(&r3, super::super::COOKIE).is_none());
    let page = text(r3).await;
    assert!(page.contains("You cancelled signing in with Apple."));
    assert!(page.contains("/auth/github/start?return=%2Fgallery"), "another way in still goes where this one did: {page}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_id_token_for_another_app_or_flow_is_refused() {
    let (g, _) = grid("token", apple_cfg());
    let apple = Arc::new(Apple::default());
    g.signin.set_http(apple.clone());
    for bad in [json!({ "aud": "com.someone.else" }), json!({ "nonce": "another-flow" }), json!({ "iss": "https://accounts.google.com" })] {
        let (q, cookie) = start(&g).await;
        let mut c = token_claims(&g, &q, "001234.abcd.0042");
        for (k, v) in bad.as_object().unwrap() {
            c[k] = v.clone();
        }
        *apple.claims.lock().unwrap() = c;
        let to = location(&post(&g, "apple", &form(&[("code", "c1"), ("state", &q["state"])])).await);
        let r = g.auth_callback(&cookie, "apple", to.split_once('?').unwrap().1).await;
        assert!(set_cookie(&r, super::super::COOKIE).is_none(), "{bad}");
    }
}

#[test]
fn an_apple_provider_without_its_team_key_id_or_a_readable_key_is_refused_at_load() {
    let dir = std::env::temp_dir().join(format!("wisp-grid-apple-cfg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let load = |apple: Value| {
        let cfg = crate::config::for_test(&dir, json!({ "auth": { "providers": { "apple": apple } } })).unwrap();
        crate::auth::providers(&cfg).map(|_| ()).map_err(|e| e.to_string())
    };
    let mut no_team = apple_cfg();
    no_team.as_object_mut().unwrap().remove("teamId");
    assert!(load(no_team).unwrap_err().contains("teamId is missing"));
    let mut no_key_id = apple_cfg();
    no_key_id["keyId"] = json!(" ");
    assert!(load(no_key_id).unwrap_err().contains("keyId is missing"));
    let mut bad_key = apple_cfg();
    bad_key["clientSecret"] = json!("-----BEGIN PRIVATE KEY-----\nnope\n-----END PRIVATE KEY-----");
    assert!(load(bad_key).unwrap_err().contains("the key"));
    assert!(load(apple_cfg()).is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sign_in_page_puts_apple_first_on_an_apple_device_and_the_last_way_first_always() {
    let (g, _) = grid("page", apple_cfg());
    let page = |ua: &str, last: &str| {
        let mut h = HeaderMap::new();
        h.insert("user-agent", ua.parse().unwrap());
        if !last.is_empty() {
            h.insert("cookie", format!("wisp_last_way={last}").parse().unwrap());
        }
        g.sign_in_page(&h, "", "", false, 200)
    };
    let first = |html: &str| {
        let a = html.find("/auth/apple/start").unwrap();
        let gh = html.find("/auth/github/start").unwrap();
        if a < gh { "apple" } else { "github" }
    };
    let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
    let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
    let windows = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";
    assert_eq!(first(&text(page(iphone, "")).await), "apple");
    assert_eq!(first(&text(page(mac, "")).await), "apple");
    assert_eq!(first(&text(page(windows, "")).await), "github");
    assert_eq!(first(&text(page(iphone, "github")).await), "github", "the way used last still comes first");
    let html = text(page(windows, "")).await;
    assert!(html.contains(r#"<span class="cw">Continue with </span>Apple</span>"#), "each way names itself");
}
