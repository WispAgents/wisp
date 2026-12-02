use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::*;
use crate::accounts::Accounts;
use crate::clock::ManualClock;

fn store() -> (McpAuth, Accounts, Arc<ManualClock>) {
    let clock = ManualClock::new(1_000_000);
    let db = Arc::new(Db::memory().unwrap());
    (McpAuth::new(db.clone(), clock.clone()), Accounts { db, clock: clock.clone(), telemetry: None }, clock)
}

fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
/// RFC 7636 appendix B: S256 of the verifier above
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

/// A client, a person and a code for `label`: (client id, code).
fn coded(m: &McpAuth, user: &str, label: &str) -> (String, String) {
    let c = m.register(&obj(&json!({ "client_name": "Claude Code", "redirect_uris": ["http://localhost:3118/callback"] }))).unwrap();
    let id = c["client_id"].as_str().unwrap().to_owned();
    let code = m.code(CodeFor {
        client_id: id.clone(),
        redirect_uri: "http://localhost:3118/callback".into(),
        user_id: user.into(),
        label: label.into(),
        challenge: CHALLENGE.into(),
    });
    (id, code)
}

#[test]
fn redirect_uris_are_https_loopback_or_an_apps_own_scheme() {
    for ok in [
        "https://claude.ai/api/mcp/auth_callback",
        "http://localhost:3118/callback",
        "http://127.0.0.1:9/cb",
        "cursor://anysphere.cursor-mcp/oauth/callback",
    ] {
        assert!(redirect_ok(ok), "{ok}");
    }
    for no in [
        "http://evil.example/cb",
        "javascript:alert(1)",
        "data:text/html,x",
        "file:///etc/passwd",
        "https://x.example/cb#frag",
        "not a url",
    ] {
        assert!(!redirect_ok(no), "{no}");
    }
}

#[test]
fn pkce_is_s256_of_a_well_formed_verifier() {
    assert!(pkce_ok(VERIFIER, CHALLENGE));
    assert!(!pkce_ok("short", &crate::secrets::sha256("short")), "under 43 characters");
    assert!(!pkce_ok(&format!("{VERIFIER}x"), CHALLENGE));
}

#[test]
fn a_resource_is_one_of_this_grids_addresses() {
    let url = |l: &str| format!("https://{l}.grid.example");
    assert_eq!(label_of("https://acme.grid.example/api/mcp", url).as_deref(), Some("acme"));
    assert_eq!(label_of("https://acme.grid.example/", url).as_deref(), Some("acme"));
    assert_eq!(label_of("https://acme.evil.example/api/mcp", url), None);
    assert_eq!(label_of("https://acme.grid.example/api/cmd", url), None);
    assert_eq!(label_of("https://ACME.grid.example/api/mcp", url), None);
}

#[test]
fn registration_takes_public_clients_with_good_redirects_only() {
    let (m, _, _) = store();
    let c = m.register(&obj(&json!({ "client_name": "Codex", "redirect_uris": ["http://127.0.0.1:5000/cb"] }))).unwrap();
    assert_eq!(c["token_endpoint_auth_method"], "none");
    assert_eq!(m.client(c["client_id"].as_str().unwrap()).unwrap().unwrap().name, "Codex");
    assert_eq!(m.register(&obj(&json!({ "redirect_uris": [] }))).unwrap_err().code, "invalid_redirect_uri");
    assert_eq!(m.register(&obj(&json!({ "redirect_uris": ["http://evil.example/cb"] }))).unwrap_err().code, "invalid_redirect_uri");
    let secret = json!({ "redirect_uris": ["http://localhost/cb"], "token_endpoint_auth_method": "client_secret_basic" });
    assert_eq!(m.register(&obj(&secret)).unwrap_err().code, "invalid_client_metadata");
}

/// A code once, for its own client, redirect URI, verifier and address; the access token then opens that grant.
#[test]
fn a_code_is_exchanged_once_with_its_verifier_for_tokens_to_one_address() {
    let (m, a, _) = store();
    let ada = a.dev_user("ada").unwrap();
    let (cid, code) = coded(&m, &ada.id, "acme");
    let cb = "http://localhost:3118/callback";
    assert_eq!(m.exchange(&code, &cid, cb, "x".repeat(43).as_str(), None).unwrap_err().code, "invalid_grant", "wrong verifier");
    let (cid, code) = coded(&m, &ada.id, "acme");
    assert_eq!(m.exchange(&code, &cid, cb, VERIFIER, Some("beta")).unwrap_err().code, "invalid_target");
    let (cid, code) = coded(&m, &ada.id, "acme");
    assert_eq!(m.exchange(&code, "mcpc_other", cb, VERIFIER, None).unwrap_err().code, "invalid_grant");
    let (cid2, code) = coded(&m, &ada.id, "acme");
    let t = m.exchange(&code, &cid2, cb, VERIFIER, Some("acme")).unwrap();
    assert!(t.access.starts_with("wgm_") && t.refresh.starts_with("wgr_"));
    assert_eq!(m.exchange(&code, &cid2, cb, VERIFIER, None).unwrap_err().code, "invalid_grant", "a code is good once");
    let got = m.access(&format!("Bearer {}", t.access)).unwrap().unwrap();
    assert_eq!((got.user_id.as_str(), got.label.as_str()), (ada.id.as_str(), "acme"));
    assert!(m.access(&format!("Bearer {}", t.refresh)).unwrap().is_none(), "a refresh token isn't an access token");
    assert!(m.access("Bearer wgd_device").unwrap().is_none());
    let _ = cid;
}

#[test]
fn an_access_token_lasts_an_hour_and_a_code_ten_minutes() {
    let (m, a, clock) = store();
    let ada = a.dev_user("ada").unwrap();
    let (cid, code) = coded(&m, &ada.id, "ada");
    clock.advance(CODE_MS + 1);
    assert_eq!(m.exchange(&code, &cid, "http://localhost:3118/callback", VERIFIER, None).unwrap_err().code, "invalid_grant");
    let (cid, code) = coded(&m, &ada.id, "ada");
    let t = m.exchange(&code, &cid, "http://localhost:3118/callback", VERIFIER, None).unwrap();
    clock.advance(ACCESS_MS + 1);
    assert!(m.access(&format!("Bearer {}", t.access)).unwrap().is_none());
    let r = m.refresh(&t.refresh, &cid).unwrap();
    assert!(m.access(&format!("bearer {}", r.access)).unwrap().is_some());
}

/// Refreshing rotates the refresh token; the one before, presented again, revokes the grant (a copy is out there).
#[test]
fn a_refresh_token_rotates_and_its_reuse_revokes_the_grant() {
    let (m, a, _) = store();
    let ada = a.dev_user("ada").unwrap();
    let (cid, code) = coded(&m, &ada.id, "acme");
    let t1 = m.exchange(&code, &cid, "http://localhost:3118/callback", VERIFIER, None).unwrap();
    assert_eq!(m.refresh(&t1.refresh, "mcpc_other").unwrap_err().code, "invalid_grant");
    let t2 = m.refresh(&t1.refresh, &cid).unwrap();
    assert!(m.access(&format!("Bearer {}", t1.access)).unwrap().is_none(), "the old access token is replaced");
    let e = m.refresh(&t1.refresh, &cid).unwrap_err();
    assert!(e.why.contains("used already"), "{e:?}");
    assert!(m.access(&format!("Bearer {}", t2.access)).unwrap().is_none(), "the whole grant is gone");
    assert_eq!(m.list(&ada.id).unwrap().len(), 0);
}

/// Signing in again from the same client for the same address replaces its grant; Account lists and revokes them.
#[test]
fn one_grant_per_client_and_address_listed_and_revoked() {
    let (m, a, _) = store();
    let ada = a.dev_user("ada").unwrap();
    let cb = "http://localhost:3118/callback";
    let (cid, code) = coded(&m, &ada.id, "acme");
    m.exchange(&code, &cid, cb, VERIFIER, None).unwrap();
    let again = m.code(CodeFor {
        client_id: cid.clone(),
        redirect_uri: cb.into(),
        user_id: ada.id.clone(),
        label: "acme".into(),
        challenge: CHALLENGE.into(),
    });
    let t = m.exchange(&again, &cid, cb, VERIFIER, None).unwrap();
    let l = m.list(&ada.id).unwrap();
    assert_eq!((l.len(), l[0].client.as_str(), l[0].label.as_str()), (1, "Claude Code", "acme"));
    assert!(!m.revoke("someone-else", &l[0].id).unwrap());
    assert!(m.revoke(&ada.id, &l[0].id).unwrap());
    assert!(m.access(&format!("Bearer {}", t.access)).unwrap().is_none());
}
