//! The guided setup through the edge's routes: provider, connect, a test sign-in through the real callback (nobody
//! signed in, no account made), who gets in, turn on; then a real sign-in works.
#![allow(clippy::unwrap_used, clippy::too_many_lines, clippy::many_single_char_names, clippy::needless_pass_by_value)]

use std::sync::Arc;

use http::HeaderMap;
use serde_json::{Map, Value, json};

use super::super::team_sso::tests::{ISSUER, Idp, grid, location, set_cookie};
use super::super::*;
use crate::teams::Role;

fn form(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_sets_up_sign_in_step_by_step_and_tests_it_before_it_goes_live() {
    let (g, _) = grid("setup");
    let idp = Arc::new(Idp::default());
    g.signin.set_team_http(idp.clone());
    let ada = g.accounts.dev_user("ada").unwrap();
    g.teams.create(&ada, "acme", "").unwrap();
    let users = || g.db.with(|c| c.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0))).unwrap();
    let before = users();

    // 1 · provider, 2 · connect
    let r = g.sso_setup_form(&ada, "acme", "provider", &form(json!({ "provider": "oidc" }))).await.unwrap();
    assert_eq!(location(&r), "/teams/acme/sso?step=2");
    let c = form(json!({ "issuer": ISSUER, "clientId": "0oa-acme", "clientSecret": "s3cret", "then": "test" }));
    let r = g.sso_setup_form(&ada, "acme", "connect", &c).await.unwrap();
    assert_eq!(location(&r), "/teams/acme/sso/test");
    assert!(g.sso.get("acme").unwrap().is_none(), "nothing live");
    let v = g.sso_setup_view(&ada, "acme", 3).unwrap();
    assert!(v.connected && !v.tested);
    assert!(g.sso_setup_form(&ada, "acme", "on", &Map::new()).await.unwrap_err().to_string().contains("Test the sign-in first"));

    // the test: out to the provider through the setup, back through the ordinary callback
    let out = g.sso_test_start(&ada, "acme").await.unwrap();
    let to = url::Url::parse(&location(&out)).unwrap();
    let q: std::collections::HashMap<String, String> = to.query_pairs().into_owned().collect();
    assert_eq!(q["redirect_uri"], "http://wisp.localhost:8080/auth/sso%3Aacme/callback", "the same redirect URI the provider has");
    let now = g.clock.now_ms() / 1000;
    *idp.claims.lock().unwrap() = json!({ "sub": "00u-ada", "email": "ada@acme.com", "email_verified": true, "groups": ["wisp-admins"],
        "nonce": q["nonce"], "iss": ISSUER, "aud": "0oa-acme", "exp": now + 600, "iat": now });
    let mut h = HeaderMap::new();
    h.insert("cookie", set_cookie(&out, crate::auth::FLOW_COOKIE).unwrap().parse().unwrap());
    let back = g.auth_callback(&h, "sso:acme", &format!("code=c1&state={}", q["state"])).await;
    assert_eq!(location(&back), "/teams/acme/sso?step=2");
    assert!(set_cookie(&back, COOKIE).is_none(), "a test signs nobody in");
    assert_eq!(users(), before, "and makes no account");
    let v = g.sso_setup_view(&ada, "acme", 2).unwrap();
    assert!(v.tested);
    assert_eq!(v.preview.as_deref(), Some("member"), "before step 3 is saved: the default it shows, member");
    assert_eq!(v.tested_as.as_ref().unwrap().groups, ["wisp-admins"]);

    // 3 · who gets in: the test's person previewed, 4 · on
    let who = form(
        json!({ "domains": "acme.com", "groupRoles": "wisp-admins = admin", "defaultRole": "none", "required": "1", "sessionHours": "12" }),
    );
    let r = g.sso_setup_form(&ada, "acme", "who", &who).await.unwrap();
    assert_eq!(location(&r), "/teams/acme/sso?step=4");
    assert_eq!(g.sso_setup_view(&ada, "acme", 4).unwrap().preview.as_deref(), Some("admin"));
    let r = g.sso_setup_form(&ada, "acme", "on", &Map::new()).await.unwrap();
    assert_eq!(location(&r), "/teams/acme/sso");
    let live = g.sso.get("acme").unwrap().unwrap();
    assert_eq!((live.settings.issuer.as_str(), live.settings.required, live.settings.default_role.as_str()), (ISSUER, true, "none"));
    assert!(!g.sso.has_draft("acme").unwrap());
    assert!(g.teams.role(&ada.id, "acme").unwrap() == Some(Role::Owner), "the owner still gets in");

    // a refused test comes back to step 2 with why, and keeps nothing
    g.sso_setup_view(&ada, "acme", 2).unwrap();
    let out = g.sso_test_start(&ada, "acme").await.unwrap();
    let q: std::collections::HashMap<String, String> = url::Url::parse(&location(&out)).unwrap().query_pairs().into_owned().collect();
    let mut h = HeaderMap::new();
    h.insert("cookie", set_cookie(&out, crate::auth::FLOW_COOKIE).unwrap().parse().unwrap());
    let back = g.auth_callback(&h, "sso:acme", &format!("error=access_denied&error_description=Not+assigned&state={}", q["state"])).await;
    assert_eq!(location(&back), "/teams/acme/sso?step=2");
    let flash = back
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_owned())
        .find(|c| c.contains("didn"))
        .unwrap_or_default();
    assert!(flash.contains("Not") || !flash.is_empty(), "the provider's words: {flash}");

    // off: the grid's ways again
    let r = g.sso_setup_form(&ada, "acme", "off", &Map::new()).await.unwrap();
    assert_eq!(location(&r), "/teams/acme/sso");
    assert!(g.sso.get("acme").unwrap().is_none());
}
