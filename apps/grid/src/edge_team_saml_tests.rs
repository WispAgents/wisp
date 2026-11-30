//! A team's SAML sign-in through the edge's routes (ADR-0154): set from metadata, out with an `AuthnRequest`, a signed
//! answer posted to the ACS, in at the callback with the browser's state cookie, a role from the groups; a replay and
//! a callback from another browser refused.
#![allow(clippy::unwrap_used, clippy::too_many_lines, clippy::many_single_char_names)]

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http::{HeaderMap, Method};
use serde_json::{Value, json};

use super::super::*;
use crate::clock::ManualClock;
use crate::saml::sp::tests::{R, idp_meta, ok, signed};
use crate::teams::Role;

fn grid() -> Arc<Grid> {
    let dir = std::env::temp_dir().join(format!("wisp-grid-saml-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::secrets::ensure_master(&dir).unwrap();
    let cfg = crate::config::for_test(&dir, json!({ "domain": "wisp.localhost", "auth": { "dev": true, "teamSso": true } })).unwrap();
    let clock = ManualClock::new(1_800_000_000_000);
    let shared: crate::clock::SharedClock = clock;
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
    Grid::new(cfg, Arc::new(Db::memory().unwrap()), shared, boxes)
}

fn location(r: &Resp) -> String {
    r.headers().get("location").unwrap_or_else(|| panic!("no redirect: {} {:?}", r.status(), r.headers())).to_str().unwrap().to_owned()
}

fn cookie_of(r: &Resp, name: &str) -> Option<String> {
    r.headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .find(|c| c.starts_with(&format!("{name}=")))
}

fn form(fields: &[(&str, &str)]) -> (HeaderMap, Vec<u8>) {
    let mut h = HeaderMap::new();
    h.insert("content-type", "application/x-www-form-urlencoded".parse().unwrap());
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
    (h, body.into_bytes())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_team_signs_in_with_saml_and_an_answer_is_taken_once_by_the_browser_that_asked() {
    let g = grid();
    let ada = g.accounts.dev_user("ada").unwrap();
    g.teams.create(&ada, "acme", "").unwrap();
    let put: serde_json::Map<String, Value> = json!({ "protocol": "saml", "idpMetadata": idp_meta(), "domains": ["acme.com"],
        "groupRoles": { "wisp-admins": "admin" }, "defaultRole": "member" })
    .as_object()
    .cloned()
    .unwrap();
    let r = g.team_sso_api(&Method::PUT, &ada, "acme", &["sso"], &put).await.unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["settings"]["issuer"], "https://idp.test/entity", "the issuer is the metadata's entity ID: {v}");
    assert!(v["settings"].get("idpMetadata").is_none(), "the metadata isn't echoed back");
    let acs = v["saml"]["acsUrl"].as_str().unwrap().to_owned();
    let sp = v["saml"]["entityId"].as_str().unwrap().to_owned();
    assert_eq!(acs, "http://wisp.localhost:8080/saml/acme/acs", "nothing to encode in it");
    // our metadata for the IdP
    let m = g.saml_metadata("acme").unwrap();
    assert_eq!(m.headers()["content-type"], "application/samlmetadata+xml");
    let m = String::from_utf8(m.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(m.contains(&acs) && m.contains(&sp));
    // a change without the metadata keeps it
    let keep: serde_json::Map<String, Value> = json!({ "protocol": "saml", "label": "Acme SAML", "domains": ["acme.com"],
        "groupRoles": { "wisp-admins": "admin" } })
    .as_object()
    .cloned()
    .unwrap();
    assert!(g.team_sso_api(&Method::PUT, &ada, "acme", &["sso"], &keep).await.is_ok());

    // out to the IdP: our request's ID, and the flow's state as RelayState
    let start = g.auth_start(&HeaderMap::new(), "sso:acme", "return=/teams/acme").await.unwrap();
    let to = url::Url::parse(&location(&start)).unwrap();
    assert!(to.as_str().starts_with("https://idp.test/sso?"), "{to}");
    let q: std::collections::HashMap<String, String> = to.query_pairs().into_owned().collect();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut flate2::read::DeflateDecoder::new(&STANDARD.decode(&q["SAMLRequest"]).unwrap()[..]), &mut xml)
        .unwrap();
    let req = xml.split("ID=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let state = q["RelayState"].clone();
    let flow_cookie = cookie_of(&start, crate::auth::FLOW_COOKIE).unwrap();

    // the IdP's signed answer, posted to the ACS
    let answer = R {
        audience: sp.clone(),
        recipient: acs.clone(),
        in_response_to: req.clone(),
        destination: acs.clone(),
        response_irt: req.clone(),
        name_id: "cy@acme.com".into(),
        ..ok()
    };
    let b64 = STANDARD.encode(signed(&answer));
    let (h, body) = form(&[("SAMLResponse", &b64), ("RelayState", &state)]);
    let back = g.saml_acs(&h, "sso:acme", &body);
    assert_eq!(back.status(), 302);
    let cb = location(&back);
    assert!(cb.starts_with("/auth/sso%3Aacme/callback?code="), "{cb}");
    // the same answer again: used once only
    let (h2, body2) = form(&[("SAMLResponse", &b64), ("RelayState", &state)]);
    assert_eq!(g.saml_acs(&h2, "sso:acme", &body2).status(), 400);

    // a callback without the browser's cookie (another browser): refused, and the answer isn't spent on it
    let cq = cb.split_once('?').unwrap().1.to_owned();
    let other = g.auth_callback(&HeaderMap::new(), "sso:acme", &cq).await;
    assert_eq!(other.status(), 400);
    assert!(cookie_of(&other, COOKIE).is_none());

    // a fresh sign-in, the browser that asked: in, a new account the team manages, admin by group
    let start = g.auth_start(&HeaderMap::new(), "sso:acme", "return=/teams/acme").await.unwrap();
    let q: std::collections::HashMap<String, String> = url::Url::parse(&location(&start)).unwrap().query_pairs().into_owned().collect();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut flate2::read::DeflateDecoder::new(&STANDARD.decode(&q["SAMLRequest"]).unwrap()[..]), &mut xml)
        .unwrap();
    let req = xml.split("ID=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let answer = R { in_response_to: req.clone(), response_irt: req, id: "a2".into(), ..answer };
    let (h, body) = form(&[("SAMLResponse", &STANDARD.encode(signed(&answer))), ("RelayState", &q["RelayState"])]);
    let cb = location(&g.saml_acs(&h, "sso:acme", &body));
    let mut hc = HeaderMap::new();
    hc.insert("cookie", cookie_of(&start, crate::auth::FLOW_COOKIE).unwrap().parse().unwrap());
    let done = g.auth_callback(&hc, "sso:acme", cb.split_once('?').unwrap().1).await;
    assert_eq!(done.status(), 302, "{:?}", done.headers());
    assert_eq!(location(&done), "/teams/acme");
    assert!(cookie_of(&done, COOKIE).is_some());
    let uid: String = g
        .db
        .with(|c| c.query_row("SELECT user_id FROM identities WHERE provider = 'sso:acme' AND subject = 'cy@acme.com'", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(g.teams.role(&uid, "acme").unwrap(), Some(Role::Admin));
    drop(flow_cookie);
}
