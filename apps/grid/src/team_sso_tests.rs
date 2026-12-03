//! A team's own sign-in (ADR-0152): its settings' checks, who sets it, the secret sealed, the roles its groups give, and
//! a required sign-in's freshness in `Teams::role`.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::json;

use super::*;
use crate::accounts::Accounts;
use crate::clock::ManualClock;
use crate::db::Db;

const NOW: i64 = 1_800_000_000_000;
const HOUR: i64 = 3_600_000;

pub(crate) struct World {
    pub a: Accounts,
    pub sso: Sso,
    pub clock: Arc<ManualClock>,
}

pub(crate) fn world() -> World {
    let db = Arc::new(Db::memory().unwrap());
    let clock = ManualClock::new(NOW);
    let teams = Teams::new(db.clone(), clock.clone());
    teams.sso_on.store(true, Ordering::Relaxed);
    let secrets = Arc::new(Secrets::for_test(db.clone(), [7; 32]).unwrap());
    World { a: Accounts { db, clock: clock.clone(), telemetry: None }, sso: Sso { teams, secrets: Some(secrets) }, clock }
}

/// The client secret the tests type. Its space and `!` are outside base64url, so the sealed (base64url) text can
/// never contain it by chance; a short plain word like "shh" turned up in random ciphertext about once in 5,000 runs.
pub(crate) const SECRET: &str = "shh, secret!";

pub(crate) fn okta() -> SsoSettings {
    SsoSettings {
        issuer: "https://acme.okta.com/".into(),
        client_id: "0oa1".into(),
        client_secret: Some(SECRET.into()),
        domains: vec!["Acme.com".into()],
        group_roles: [("wisp-admins".to_owned(), "admin".to_owned()), ("eng".to_owned(), "member".to_owned())].into(),
        default_role: "viewer".into(),
        ..SsoSettings::default()
    }
}

#[test]
fn settings_are_checked_and_tidied() {
    let s = okta().checked(false).unwrap();
    assert_eq!(s.issuer, "https://acme.okta.com");
    assert_eq!(s.domains, ["acme.com"]);
    assert_eq!((s.groups_claim.as_str(), s.session_hours), ("groups", SESSION_HOURS));
    let refused = |s: SsoSettings| s.checked(false).unwrap_err().to_string();
    assert!(refused(SsoSettings { issuer: "http://acme.okta.com".into(), ..okta() }).contains("https"));
    assert!(refused(SsoSettings { issuer: "https://169.254.169.254".into(), ..okta() }).contains("public"));
    assert!(refused(SsoSettings { issuer: "https://localhost:8080".into(), ..okta() }).contains("public"));
    assert!(refused(SsoSettings { issuer: "https://10.0.0.2".into(), ..okta() }).contains("public"));
    assert!(refused(SsoSettings { default_role: "owner".into(), ..okta() }).contains("owner is made by hand"));
    assert!(refused(SsoSettings { group_roles: [("x".to_owned(), "owner".to_owned())].into(), ..okta() }).contains("groupRoles.x"));
    assert!(refused(SsoSettings { group_roles: [("x".to_owned(), "none".to_owned())].into(), ..okta() }).contains("groupRoles.x"));
    assert!(refused(SsoSettings { session_hours: 721, ..okta() }).contains("sessionHours"));
    assert!(refused(SsoSettings { domains: vec!["nope".into()], ..okta() }).contains("domains"));
    // a development grid reaches a fake issuer on this machine
    assert!(SsoSettings { issuer: "http://127.0.0.1:9".into(), ..okta() }.checked(true).is_ok());
    // a typo'd key is refused, not ignored
    assert!(serde_json::from_value::<SsoSettings>(json!({ "issuer": "https://a.b", "requierd": true })).is_err());
}

#[test]
fn only_an_owner_sets_it_the_secret_is_sealed_and_kept() {
    let w = world();
    let (ada, bo) = (w.a.dev_user("ada").unwrap(), w.a.dev_user("bo").unwrap());
    w.sso.teams.create(&ada, "acme", "Acme").unwrap();
    w.sso.teams.add(&ada, "acme", "bo", "admin").unwrap();
    assert_eq!(w.sso.set(&bo, "acme", okta(), false).unwrap_err().status(), 403, "an admin doesn't");
    let no_secret = SsoSettings { client_secret: None, ..okta() };
    assert!(w.sso.set(&ada, "acme", no_secret.clone(), false).unwrap_err().to_string().contains("clientSecret"));
    let t = w.sso.set(&ada, "acme", okta(), false).unwrap();
    assert_eq!((t.settings.client_secret, t.updated_by.as_str()), (None, "ada"), "the secret is never shown back");
    let raw: String = w.sso.teams.db.with(|c| c.query_row("SELECT group_concat(sealed) FROM user_secrets", [], |r| r.get(0))).unwrap();
    assert!(!raw.contains(SECRET), "sealed, not kept as typed");
    // a later change without the secret keeps it
    w.sso.set(&ada, "acme", SsoSettings { label: "Acme SSO".into(), ..no_secret }, false).unwrap();
    let (p, t) = w.sso.provider("acme").unwrap().unwrap();
    assert_eq!((p.id.as_str(), p.label.as_str(), p.client_secret.as_str()), ("sso:acme", "Acme SSO", SECRET));
    assert_eq!(t.settings.default_role, "viewer");
    // off on the grid: no provider, and nobody sets one
    w.sso.teams.sso_on.store(false, Ordering::Relaxed);
    assert!(w.sso.provider("acme").unwrap().is_none());
    assert_eq!(w.sso.set(&ada, "acme", okta(), false).unwrap_err().status(), 403);
    w.sso.teams.sso_on.store(true, Ordering::Relaxed);
    assert!(w.sso.delete(&ada, "acme").unwrap());
    assert!(w.sso.provider("acme").unwrap().is_none());
}

#[test]
fn groups_give_the_highest_role_and_domains_are_checked() {
    let w = world();
    let ada = w.a.dev_user("ada").unwrap();
    w.sso.teams.create(&ada, "acme", "").unwrap();
    let t = w.sso.set(&ada, "acme", okta(), false).unwrap();
    let idn = |email: &str, verified: bool, groups: serde_json::Value| Identity {
        provider: "sso:acme".into(),
        subject: "u1".into(),
        email: email.into(),
        email_verified: verified,
        claims: json!({ "groups": groups }),
        ..Identity::default()
    };
    assert_eq!(t.admit(&idn("cy@acme.com", true, json!(["eng", "wisp-admins"])), &[]).unwrap(), Role::Admin);
    assert_eq!(t.admit(&idn("cy@acme.com", true, json!("eng")), &[]).unwrap(), Role::Member, "one group as a string");
    assert_eq!(t.admit(&idn("cy@acme.com", true, json!([])), &[]).unwrap(), Role::Viewer, "no group: the default");
    assert_eq!(t.admit(&idn("cy@acme.com", true, json!([])), &["wisp-admins".into()]).unwrap(), Role::Admin, "SCIM groups count");
    assert_eq!(t.admit(&idn("cy@other.com", true, json!(["eng"])), &[]).unwrap_err().status(), 403, "another domain");
    assert_eq!(t.admit(&idn("cy@acme.com", false, json!(["eng"])), &[]).unwrap_err().status(), 403, "an unverified address");
    let strict = w.sso.set(&ada, "acme", SsoSettings { default_role: "none".into(), client_secret: None, ..okta() }, false).unwrap();
    assert!(strict.admit(&idn("cy@acme.com", true, json!(["sales"])), &[]).unwrap_err().to_string().contains("None of your groups"));
}

/// Someone signed in through the team's sign-in at `at`.
pub(crate) fn signed_in_sso(w: &World, user: &UserRow, slug: &str, at: i64) {
    w.sso
        .teams
        .db
        .with(|c| {
            c.execute(
                "INSERT INTO identities (provider, subject, user_id, created_at, last_auth_at) VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT (provider, subject) DO UPDATE SET last_auth_at = excluded.last_auth_at",
                rusqlite::params![format!("sso:{slug}"), user.id, user.id, at],
            )
        })
        .unwrap();
}

#[test]
fn a_required_sign_in_counts_members_only_while_it_is_fresh_and_owners_always() {
    let w = world();
    let (ada, bo) = (w.a.dev_user("ada").unwrap(), w.a.dev_user("bo").unwrap());
    let t = &w.sso.teams;
    t.create(&ada, "acme", "").unwrap();
    t.add(&ada, "acme", "bo", "member").unwrap();
    w.sso.set(&ada, "acme", SsoSettings { required: true, session_hours: 8, ..okta() }, false).unwrap();
    let e = t.role(&bo.id, "acme").unwrap_err();
    assert_eq!(e.status(), 403);
    assert!(e.to_string().contains("/sso/acme"), "{e}");
    assert_eq!(t.role(&ada.id, "acme").unwrap(), Some(Role::Owner), "an owner always counts");
    signed_in_sso(&w, &bo, "acme", NOW);
    assert_eq!(t.role(&bo.id, "acme").unwrap(), Some(Role::Member));
    w.clock.advance(8 * HOUR + 1);
    assert_eq!(t.role(&bo.id, "acme").unwrap_err().status(), 403, "stale after sessionHours");
    // an admin still manages someone whose sign-in is stale
    assert_eq!(t.held_role(&bo.id, "acme").unwrap(), Some(Role::Member));
    t.remove(&ada, "acme", "bo").unwrap();
    // not required, or off on the grid: in as before
    t.add(&ada, "acme", "bo", "member").unwrap();
    w.sso.set(&ada, "acme", SsoSettings { client_secret: None, ..okta() }, false).unwrap();
    assert_eq!(t.role(&bo.id, "acme").unwrap(), Some(Role::Member));
    w.sso.set(&ada, "acme", SsoSettings { required: true, client_secret: None, ..okta() }, false).unwrap();
    t.sso_on.store(false, Ordering::Relaxed);
    assert_eq!(t.role(&bo.id, "acme").unwrap(), Some(Role::Member), "the grid turned it off: nobody is locked out");
}
