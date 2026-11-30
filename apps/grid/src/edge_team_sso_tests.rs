//! A team's own sign-in end to end through the edge's routes (ADR-0152): the owner sets it, someone signs in at
//! `/sso/acme` with an identity provider that signs real ID tokens, comes in with the role their groups give; SCIM
//! turns them off over HTTP; the grid's admin turns someone off; a reload narrows `allow` and the sweep signs out.
#![allow(clippy::unwrap_used, clippy::too_many_lines, clippy::many_single_char_names, clippy::needless_pass_by_value)]

use std::sync::{Arc, Mutex};

use http::Method;
use serde_json::{Value, json};

use super::super::*;
use crate::auth::AuthHttp;
use crate::auth::tests::{rs256_token, rsa_jwks};
use crate::clock::ManualClock;
use crate::teams::Role;

pub(crate) const ISSUER: &str = "https://acme.okta.example";

/// A team's identity provider: discovery, JWKS, and a token endpoint whose ID token says `claims`.
#[derive(Default)]
pub(crate) struct Idp {
    pub(crate) claims: Mutex<Value>,
    pub(crate) asked: Mutex<Vec<String>>,
}

impl AuthHttp for Idp {
    fn call(
        &self,
        _m: &str,
        url: &str,
        _h: Vec<(String, String)>,
        _b: Option<(String, Vec<u8>)>,
    ) -> futures::future::BoxFuture<'static, std::result::Result<(u16, Vec<u8>), String>> {
        self.asked.lock().unwrap().push(url.to_owned());
        let v = if url.ends_with("/.well-known/openid-configuration") {
            json!({ "issuer": ISSUER, "authorization_endpoint": format!("{ISSUER}/authorize"), "token_endpoint": format!("{ISSUER}/token"), "jwks_uri": format!("{ISSUER}/keys") })
        } else if url.ends_with("/keys") {
            rsa_jwks("k1")
        } else if url.ends_with("/token") {
            json!({ "access_token": "at", "id_token": rs256_token("k1", &self.claims.lock().unwrap()) })
        } else {
            json!({ "error": "nope" })
        };
        Box::pin(async move { Ok((200, v.to_string().into_bytes())) })
    }
}

pub(crate) fn grid(name: &str) -> (Arc<Grid>, Arc<ManualClock>) {
    let dir = std::env::temp_dir().join(format!("wisp-grid-sso-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::secrets::ensure_master(&dir).unwrap();
    let cfg =
        crate::config::for_test(&dir, json!({ "domain": "wisp.localhost", "auth": { "dev": true, "teamSso": true, "admins": ["ops"] } }))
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

fn obj(v: Value) -> serde_json::Map<String, Value> {
    v.as_object().cloned().unwrap()
}

async fn body(r: Resp) -> (u16, Value) {
    let s = r.status().as_u16();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

pub(crate) fn location(r: &Resp) -> String {
    r.headers()["location"].to_str().unwrap().to_owned()
}

/// The cookie `name` a response sets, as `name=value`.
pub(crate) fn set_cookie(r: &Resp, name: &str) -> Option<String> {
    r.headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .find(|c| c.starts_with(&format!("{name}=")))
}

/// Out to the team's provider and back, as `claims` say: the callback's answer.
async fn sign_in(g: &Grid, idp: &Idp, claims: Value) -> Resp {
    let out = g.sso_pages(&Method::GET, &["sso", "acme"], "return=%2Fgallery").unwrap();
    let start = location(&out);
    assert!(start.starts_with("/auth/sso%3Aacme/start"), "{start}");
    let r = g.auth_start(&HeaderMap::new(), "sso:acme", "return=/gallery").await.unwrap();
    let to = url::Url::parse(&location(&r)).unwrap();
    assert!(to.as_str().starts_with(&format!("{ISSUER}/authorize")), "{to}");
    let q: std::collections::HashMap<String, String> = to.query_pairs().into_owned().collect();
    assert_eq!(q["redirect_uri"], "http://wisp.localhost:8080/auth/sso%3Aacme/callback");
    let mut c = claims;
    c["nonce"] = json!(q["nonce"]);
    c["iss"] = json!(ISSUER);
    c["aud"] = json!("0oa-acme");
    let now = g.clock.now_ms() / 1000;
    c["exp"] = json!(now + 600);
    c["iat"] = json!(now);
    *idp.claims.lock().unwrap() = c;
    let mut h = HeaderMap::new();
    h.insert("cookie", set_cookie(&r, crate::auth::FLOW_COOKIE).unwrap().parse().unwrap());
    g.auth_callback(&h, "sso:acme", &format!("code=c1&state={}", q["state"])).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_team_signs_in_with_its_own_provider_and_scim_and_admins_take_access_away() {
    let (g, clock) = grid("e2e");
    let idp = Arc::new(Idp::default());
    g.signin.set_team_http(idp.clone());
    let ada = g.accounts.dev_user("ada").unwrap();
    g.teams.create(&ada, "acme", "Acme").unwrap();

    // the owner sets it up: a secret is needed, and never shown back
    let put =
        obj(json!({ "issuer": ISSUER, "clientId": "0oa-acme", "clientSecret": "s3cret", "label": "Acme Okta", "domains": ["acme.com"],
        "groupRoles": { "wisp-admins": "admin" }, "defaultRole": "member", "required": true, "sessionHours": 8 }));
    let (s, v) = body(g.team_sso_api(&Method::PUT, &ada, "acme", &["sso"], &put).await.unwrap()).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["settings"].get("clientSecret").is_none());
    assert_eq!(v["callback"], "http://wisp.localhost:8080/auth/sso%3Aacme/callback");
    assert_eq!(v["scimUrl"], "http://wisp.localhost:8080/scim/v2/acme");

    // cy signs in through it: a new account the team manages, in as admin by group, and a session
    let r = sign_in(&g, &idp, json!({ "sub": "00u-cy", "email": "cy@acme.com", "email_verified": true, "preferred_username": "cy@acme.com", "groups": ["wisp-admins"] })).await;
    assert_eq!(r.status(), 302, "{:?}", r.headers());
    assert_eq!(location(&r), "/gallery");
    assert!(set_cookie(&r, COOKIE).is_some(), "signed in");
    let uid: String =
        g.db.with(|c| c.query_row("SELECT user_id FROM identities WHERE provider = 'sso:acme' AND subject = '00u-cy'", [], |r| r.get(0)))
            .unwrap();
    let cy = g.accounts.user_by_id(&uid).unwrap().unwrap();
    assert!(cy.handle.starts_with("cy"), "named from the address, not the whole of it: {}", cy.handle);
    assert_eq!(g.teams.role(&cy.id, "acme").unwrap(), Some(Role::Admin));
    let managed: Option<String> = g.db.with(|c| c.query_row("SELECT managed_by FROM users WHERE id = ?1", [&cy.id], |r| r.get(0))).unwrap();
    assert!(managed.is_some());
    assert!(idp.asked.lock().unwrap().iter().all(|u| u.starts_with(ISSUER)), "only the team's issuer was asked");

    // another domain is refused, and nothing is made
    let r = sign_in(&g, &idp, json!({ "sub": "00u-x", "email": "x@gmail.com", "email_verified": true })).await;
    assert_eq!(r.status(), 403);
    let made: i64 = g.db.with(|c| c.query_row("SELECT count(*) FROM identities WHERE subject = '00u-x'", [], |r| r.get(0))).unwrap();
    assert_eq!(made, 0);

    // required: stale after 8 hours, fresh again after signing in
    clock.advance(9 * 3_600_000);
    assert_eq!(g.teams.role(&cy.id, "acme").unwrap_err().status(), 403);
    sign_in(&g, &idp, json!({ "sub": "00u-cy", "email": "cy@acme.com", "email_verified": true, "groups": [] })).await;
    assert_eq!(g.teams.role(&cy.id, "acme").unwrap(), Some(Role::Member), "the groups changed: the role follows");

    // SCIM on: only people the provider pushed are let in
    let put = obj(json!({ "issuer": ISSUER, "clientId": "0oa-acme", "domains": ["acme.com"], "defaultRole": "member", "scim": true }));
    g.team_sso_api(&Method::PUT, &ada, "acme", &["sso"], &put).await.unwrap();
    let (s, tok) = body(g.team_sso_api(&Method::POST, &ada, "acme", &["scim", "tokens"], &serde_json::Map::new()).await.unwrap()).await;
    assert_eq!(s, 201);
    let token = tok["token"].as_str().unwrap().to_owned();
    let mut auth = HeaderMap::new();
    auth.insert("authorization", format!("Bearer {token}").parse().unwrap());
    let (s, cfg) = body(g.scim_route(&Method::GET, "acme", &["ServiceProviderConfig"], "", &auth, b"").await).await;
    assert_eq!((s, cfg["patch"]["supported"].as_bool()), (200, Some(true)));
    let (s, _) = body(g.scim_route(&Method::GET, "acme", &["Users"], "", &HeaderMap::new(), b"").await).await;
    assert_eq!(s, 401, "no token, nothing");
    let r = sign_in(&g, &idp, json!({ "sub": "00u-cy", "email": "cy@acme.com", "email_verified": true })).await;
    assert_eq!(r.status(), 403, "not pushed by SCIM yet");
    let new = json!({ "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"], "userName": "cy@acme.com", "active": true, "emails": [{ "value": "cy@acme.com", "primary": true }] });
    let (s, u) = body(g.scim_route(&Method::POST, "acme", &["Users"], "", &auth, new.to_string().as_bytes()).await).await;
    assert_eq!(s, 201, "{u}");
    let sid = u["id"].as_str().unwrap().to_owned();
    let (s, dup) = body(g.scim_route(&Method::POST, "acme", &["Users"], "", &auth, new.to_string().as_bytes()).await).await;
    assert_eq!((s, dup["scimType"].as_str()), (409, Some("uniqueness")));
    let (_, found) =
        body(g.scim_route(&Method::GET, "acme", &["Users"], "filter=userName%20eq%20%22cy%40acme.com%22", &auth, b"").await).await;
    assert_eq!(found["totalResults"], 1);
    let r = sign_in(&g, &idp, json!({ "sub": "00u-cy", "email": "cy@acme.com", "email_verified": true })).await;
    assert_eq!(r.status(), 302);
    let cookie = set_cookie(&r, COOKIE).unwrap();
    let cookie = cookie.split_once('=').unwrap().1.to_owned();
    assert!(g.accounts.session(&cookie).unwrap().is_some());

    // Entra deactivates cy: out of the team, the managed account off, signed out
    let off = json!({ "schemas": ["urn:ietf:params:scim:api:messages:2.0:PatchOp"], "Operations": [{ "op": "Replace", "path": "active", "value": "False" }] });
    let (s, u) = body(g.scim_route(&Method::PATCH, "acme", &["Users", &sid], "", &auth, off.to_string().as_bytes()).await).await;
    assert_eq!((s, u["active"].as_bool()), (200, Some(false)));
    assert!(g.teams.held_role(&cy.id, "acme").unwrap().is_none());
    assert!(g.accounts.session(&cookie).unwrap().is_none(), "signed out at once");
    assert_eq!(g.accounts.user_by_id(&cy.id).unwrap().unwrap().disabled, 1);

    // the grid's admin turns bo off; a non-admin can't
    let ops = g.accounts.dev_user("ops").unwrap();
    let bo = g.accounts.dev_user("bo").unwrap();
    let bo_cookie = g.accounts.new_session(&bo.id).unwrap();
    let (s, _) = body(
        g.admin_route(&Method::GET, &["api", "admin", "users"], &HeaderMap::new(), &Who::Session(bo.clone()))
            .await
            .unwrap_or_else(|e| err(&e)),
    )
    .await;
    assert_eq!(s, 403);
    let (s, list) =
        body(g.admin_route(&Method::GET, &["api", "admin", "users"], &HeaderMap::new(), &Who::Session(ops.clone())).await.unwrap()).await;
    assert_eq!(s, 200);
    assert!(list["users"].as_array().unwrap().iter().all(|u| u["handle"] != "acme"), "a hub isn't a person");
    let (s, done) = body(
        g.admin_route(&Method::POST, &["api", "admin", "users", "bo", "disable"], &HeaderMap::new(), &Who::Session(ops.clone()))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!((s, done["sessions"].as_u64()), (200, Some(1)));
    assert!(g.accounts.session(&bo_cookie).unwrap().is_none());
    let (s, _) = body(
        g.admin_route(&Method::POST, &["api", "admin", "users", "acme", "disable"], &HeaderMap::new(), &Who::Session(ops))
            .await
            .unwrap_or_else(|e| err(&e)),
    )
    .await;
    assert_eq!(s, 400, "a hub is turned off by deleting its team");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reload_puts_new_settings_in_force_and_the_sweep_signs_out_who_they_leave_out() {
    let (g, _) = grid("reload");
    let person = |sub: &str, email: &str| crate::auth::Identity {
        provider: "github".into(),
        subject: sub.into(),
        email: email.into(),
        email_verified: true,
        login: sub.into(),
        ..Default::default()
    };
    let ada = g.accounts.sign_in(&g.signin.live().cfg, &person("ada", "ada@corp.com"), None).unwrap();
    let bo = g.accounts.sign_in(&g.signin.live().cfg, &person("bo", "bo@gmail.com"), None).unwrap();
    let (ca, cb) = (g.accounts.new_session(&ada.id).unwrap(), g.accounts.new_session(&bo.id).unwrap());
    assert!(g.teams.sso());
    // a grid.json that doesn't load is refused, and what's in force stays
    std::fs::write(&g.cfg.file, r#"{ "auth": { "signup": "maybe" } }"#).unwrap();
    assert!(g.reload_auth().is_err());
    assert!(g.teams.sso());
    std::fs::write(&g.cfg.file, json!({ "auth": { "dev": true, "allow": { "domains": ["corp.com"] }, "admins": ["ada"] } }).to_string())
        .unwrap();
    let gone = g.reload_auth().unwrap();
    assert_eq!(gone, std::slice::from_ref(&bo.handle));
    assert!(g.accounts.session(&cb).unwrap().is_none(), "bo: signed out");
    assert!(g.accounts.session(&ca).unwrap().is_some(), "ada: still in");
    assert!(!g.teams.sso(), "teamSso off now");
    assert_eq!(g.signin.live().cfg.admins, ["ada"]);
    let refused = g.accounts.sign_in(&g.signin.live().cfg, &person("bo", "bo@gmail.com"), None).unwrap_err();
    assert_eq!(refused.status(), 403);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_audit_log_is_the_admins_and_a_teams_own_lines_are_its_owners() {
    let (g, _) = grid("audit");
    let (ada, bo, ops) = (g.accounts.dev_user("ada").unwrap(), g.accounts.dev_user("bo").unwrap(), g.accounts.dev_user("ops").unwrap());
    g.teams.create(&ada, "acme", "").unwrap();
    g.teams.add(&ada, "acme", "bo", "member").unwrap();
    g.teams.create(&bo, "beta", "").unwrap();
    // the grid's admin reads everything; anyone else nothing
    let (s, v) = body(g.audit_route(None, "action=team.", &Who::Session(ops.clone())).unwrap()).await;
    assert_eq!(s, 200);
    assert_eq!(v["entries"].as_array().unwrap().len(), 3);
    assert_eq!(g.audit_route(None, "", &Who::Session(ada.clone())).unwrap_err().status(), 403);
    assert_eq!(g.audit_route(None, "", &Who::Nobody).unwrap_err().status(), 401);
    // a team's owner reads its lines only; a member doesn't
    let (_, v) = body(g.audit_route(Some("acme"), "", &Who::Session(ada.clone())).unwrap()).await;
    assert!(v["entries"].as_array().unwrap().iter().all(|e| e["meta"]["team"] == "acme"), "{v}");
    assert_eq!(g.audit_route(Some("acme"), "", &Who::Session(bo.clone())).unwrap_err().status(), 403);
    // JSON Lines for a log shipper, followed by its cursor
    let r = g.audit_route(None, "format=jsonl&after=0&limit=2", &Who::Session(ops)).unwrap();
    assert_eq!(r.headers()["content-type"], "application/x-ndjson");
    let b = r.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(String::from_utf8_lossy(&b).lines().count(), 2);
    // health: no sign-in, nothing about anyone
    let (s, v) = body(g.health()).await;
    assert_eq!((s, v["ok"].as_bool()), (200, Some(true)));
    assert_eq!(v.as_object().unwrap().len(), 3);
}
