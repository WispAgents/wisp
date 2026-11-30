//! Offboarding (ADR-0150): signing out everywhere, turning an account off and on, and the allow-list sweep.
#![allow(clippy::unwrap_used, clippy::needless_pass_by_value)]

use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::accounts::Accounts;
use crate::clock::ManualClock;

const NOW: i64 = 1_800_000_000_000;

fn accounts() -> Accounts {
    Accounts { db: Arc::new(Db::memory().unwrap()), clock: ManualClock::new(NOW), telemetry: None }
}

fn auth(allow: serde_json::Value) -> AuthConfig {
    serde_json::from_value(json!({ "dev": false, "providers": {}, "signup": "open", "allow": allow, "admins": [] })).unwrap()
}

fn idn(provider: &str, subject: &str, email: &str, login: &str, orgs: Option<Vec<&str>>) -> Identity {
    Identity {
        provider: provider.into(),
        subject: subject.into(),
        email: email.into(),
        email_verified: true,
        login: login.into(),
        orgs: orgs.map(|o| o.into_iter().map(str::to_owned).collect()),
        ..Identity::default()
    }
}

/// `who` signed in through `i`, with a session, a device (and its computer) and an API key.
fn signed_in(a: &Accounts, i: &Identity) -> crate::rows::UserRow {
    let u = a.sign_in(&auth(json!({})), i, None).unwrap();
    a.new_session(&u.id).unwrap();
    a.db.with(|c| {
        c.execute(
            "INSERT INTO devices (id, user_id, name, token_hash, created_at) VALUES (?1, ?2, 'mac', ?3, 1)",
            params![format!("d-{}", u.id), u.id, format!("h-{}", u.id)],
        )?;
        c.execute(
            "INSERT INTO computers (id, user_id, device_id, name, label, created_at) VALUES (?1, ?2, ?3, 'mac', ?4, 1)",
            params![format!("c-{}", u.id), u.id, format!("d-{}", u.id), format!("mac--{}", u.handle)],
        )?;
        c.execute(
            "INSERT INTO api_keys (id, user_id, name, token_hash, hint, created_at) VALUES (?1, ?2, 'ci', ?3, 'abcd', 1)",
            params![format!("k-{}", u.id), u.id, format!("kh-{}", u.id)],
        )
    })
    .unwrap();
    u
}

fn live(a: &Accounts, user_id: &str) -> (i64, i64, i64) {
    a.db.with(|c| {
        c.query_row(
            "SELECT (SELECT count(*) FROM sessions WHERE user_id = ?1), (SELECT count(*) FROM devices WHERE user_id = ?1 AND revoked_at IS NULL),
               (SELECT count(*) FROM api_keys WHERE user_id = ?1 AND revoked_at IS NULL)",
            [user_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    })
    .unwrap()
}

#[test]
fn disabling_signs_out_everywhere_and_refuses_every_way_in() {
    let a = accounts();
    let ada = signed_in(&a, &idn("github", "1", "ada@x.io", "ada", None));
    let cookie = a.new_session(&ada.id).unwrap();
    let (id, out) = disable(&a.db, "ada", "operator", NOW).unwrap();
    assert_eq!(id, ada.id);
    assert_eq!((out.sessions, out.devices, out.keys, out.computers.len()), (2, 1, 1, 1));
    assert_eq!(live(&a, &ada.id), (0, 0, 0));
    assert!(a.session(&cookie).unwrap().is_none());
    let again = a.sign_in(&auth(json!({})), &idn("github", "1", "ada@x.io", "ada", None), None).unwrap_err();
    assert!(again.to_string().contains("turned off"), "{again}");
    enable(&a.db, "ada", "operator", NOW).unwrap();
    assert!(a.sign_in(&auth(json!({})), &idn("github", "1", "ada@x.io", "ada", None), None).is_ok());
    let listed = list(&a.db).unwrap();
    assert_eq!(listed[0]["handle"], "ada");
    assert_eq!(listed[0]["ways"], json!(["github"]));
    let audit: i64 =
        a.db.with(|c| {
            c.query_row("SELECT count(*) FROM audit WHERE action IN ('user.disable', 'user.enable', 'user.signout')", [], |r| r.get(0))
        })
        .unwrap();
    assert_eq!(audit, 3);
    assert_eq!(disable(&a.db, "nobody", "operator", NOW).unwrap_err().status(), 404);
}

#[test]
fn the_sweep_signs_out_whoever_a_narrowed_allow_list_leaves_out() {
    let a = accounts();
    let ada = signed_in(&a, &idn("github", "1", "ada@corp.com", "ada", Some(vec!["wispagents"])));
    let bo = signed_in(&a, &idn("github", "2", "bo@gmail.com", "bo", Some(vec!["wispagents"])));
    let cy = signed_in(&a, &idn("google", "3", "cy@gmail.com", "", None));
    let di = signed_in(&a, &idn("sso:acme", "4", "di@corp.com", "di", None));
    // an open grid: nothing to do
    assert_eq!(sweep(&a.db, &auth(json!({})), NOW).unwrap().0, Vec::<String>::new());
    // by domain or org: cy (neither) goes; di's address is its team's word, not the grid's, so it goes too
    let (gone, computers) = sweep(&a.db, &auth(json!({ "domains": ["corp.com"], "githubOrgs": ["WispAgents"] })), NOW).unwrap();
    assert_eq!(gone, [cy.handle.clone(), di.handle.clone()], "short handles get a suffix");
    assert_eq!(computers.len(), 2);
    assert_eq!(live(&a, &cy.id), (0, 0, 0));
    assert_eq!(live(&a, &ada.id), (1, 1, 1), "still let in: untouched");
    assert_eq!(live(&a, &bo.id), (1, 1, 1), "in by org");
    // the team named: its people stay
    signed_in_again(&a, &di);
    assert!(sweep(&a.db, &auth(json!({ "domains": ["corp.com"], "teams": ["acme"] })), NOW).unwrap().0.contains(&bo.handle));
    assert_eq!(live(&a, &di.id).0, 1);
}

fn signed_in_again(a: &Accounts, u: &crate::rows::UserRow) {
    a.new_session(&u.id).unwrap();
}

#[test]
fn an_unverified_address_never_keeps_anyone_in() {
    let a = accounts();
    let mut i = idn("oidc:corp", "9", "eve@corp.com", "eve", None);
    i.email_verified = false;
    let eve = signed_in(&a, &i);
    let (gone, _) = sweep(&a.db, &auth(json!({ "domains": ["corp.com"] })), NOW).unwrap();
    assert_eq!(gone, std::slice::from_ref(&eve.handle));
    assert_eq!(live(&a, &eve.id), (0, 0, 0));
}
