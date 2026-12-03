//! The guided setup's draft: nothing live until it's turned on, and turning on needs a test since the last connect.
#![allow(clippy::unwrap_used)]

use super::super::tests::world;
use super::*;
use crate::auth::Identity;

fn connect(issuer: &str, secret: &str) -> Connect {
    Connect { issuer: issuer.into(), client_id: "0oa1".into(), client_secret: secret.into(), ..Connect::default() }
}

fn came_back(email: &str, groups: &[&str]) -> Identity {
    Identity { email: email.into(), email_verified: true, claims: serde_json::json!({ "groups": groups }), ..Identity::default() }
}

#[test]
fn a_setup_goes_live_only_when_turned_on_after_a_test() {
    let w = world();
    let (ada, bo) = (w.a.dev_user("ada").unwrap(), w.a.dev_user("bo").unwrap());
    w.sso.teams.create(&ada, "acme", "").unwrap();
    w.sso.teams.add(&ada, "acme", "bo", "admin").unwrap();
    assert_eq!(w.sso.draft(&bo, "acme").unwrap_err().status(), 403, "owners only");
    assert_eq!(w.sso.draft_provider(&ada, "acme", "nope").unwrap_err().status(), 400);
    let d = w.sso.draft_provider(&ada, "acme", "okta").unwrap();
    assert_eq!((d.provider.as_str(), d.settings.protocol.as_str(), d.settings.label.as_str()), ("okta", "oidc", "Okta"));
    assert!(w.sso.draft_connect(&ada, "acme", &connect("https://acme.okta.com", ""), false).unwrap_err().to_string().contains("secret"));
    assert!(w.sso.draft_connect(&ada, "acme", &connect("https://10.0.0.1", "s"), false).is_err(), "a private issuer, as set refuses");
    let d = w.sso.draft_connect(&ada, "acme", &connect("https://acme.okta.com", "s3cret"), false).unwrap();
    assert!(d.connected() && !d.tested());
    // nothing live yet
    assert!(w.sso.get("acme").unwrap().is_none());
    assert!(w.sso.provider("acme").unwrap().is_none());
    // turning on needs a test
    assert_eq!(w.sso.draft_turn_on(&ada, "acme", false).unwrap_err().status(), 409);
    let (p, _, _) = w.sso.draft_for_test("acme").unwrap();
    assert_eq!((p.id.as_str(), p.client_secret.as_str()), ("sso:acme", "s3cret"));
    let t = w.sso.draft_tested("acme", &came_back("cy@acme.com", &["wisp-admins"])).unwrap();
    assert_eq!(t.groups, ["wisp-admins"]);
    // who gets in
    let who = Who {
        domains: "acme.com, acme.io".into(),
        group_roles: "wisp-admins = admin\nsupport: viewer".into(),
        default_role: "member".into(),
        required: true,
        session_hours: 12,
        ..Who::default()
    };
    let d = w.sso.draft_who(&ada, "acme", &who).unwrap();
    assert_eq!(d.settings.domains, ["acme.com", "acme.io"]);
    assert_eq!(d.settings.group_roles["support"], "viewer");
    assert!(w.sso.draft_who(&ada, "acme", &Who { group_roles: "just-a-group".into(), ..who.clone() }).is_err());
    assert!(w.sso.draft_who(&ada, "acme", &Who { group_roles: "g = owner".into(), ..who.clone() }).is_err(), "owner is never given");
    // on: live, with the secret, and the draft gone
    let live = w.sso.draft_turn_on(&ada, "acme", false).unwrap();
    assert_eq!((live.settings.issuer.as_str(), live.settings.required, live.settings.session_hours), ("https://acme.okta.com", true, 12));
    let (p, _) = w.sso.provider("acme").unwrap().unwrap();
    assert_eq!(p.client_secret, "s3cret");
    assert_eq!(w.sso.draft_turn_on(&ada, "acme", false).unwrap_err().status(), 409, "the draft is gone");
}

#[test]
fn editing_a_live_sign_in_starts_from_it_and_a_new_connection_needs_a_new_test() {
    let w = world();
    let ada = w.a.dev_user("ada").unwrap();
    w.sso.teams.create(&ada, "acme", "").unwrap();
    w.sso.set(&ada, "acme", super::super::tests::okta(), false).unwrap();
    // a copy of what's live: connected and tested already, its secret along
    let d = w.sso.draft(&ada, "acme").unwrap();
    assert!(d.connected() && d.tested());
    assert_eq!(d.settings.issuer, "https://acme.okta.com");
    let (p, _, _) = w.sso.draft_for_test("acme").unwrap();
    assert_eq!(p.client_secret, super::super::tests::SECRET);
    // a new connection: test again before it can go live; the live one is untouched meanwhile
    let d = w.sso.draft_connect(&ada, "acme", &connect("https://acme2.okta.com", ""), false).unwrap();
    assert!(!d.tested(), "kept secret, new issuer: tested again");
    assert_eq!(w.sso.get("acme").unwrap().unwrap().settings.issuer, "https://acme.okta.com");
    assert_eq!(w.sso.draft_turn_on(&ada, "acme", false).unwrap_err().status(), 409);
    // another protocol: connect again
    let d = w.sso.draft_provider(&ada, "acme", "saml").unwrap();
    assert!(!d.connected());
    assert!(w.sso.draft_connect(&ada, "acme", &Connect::default(), false).unwrap_err().to_string().contains("metadata"));
    // discarded: the live sign-in as it was
    w.sso.draft_discard(&ada, "acme").unwrap();
    assert_eq!(w.sso.get("acme").unwrap().unwrap().settings.protocol, "oidc");
    // Google's issuer is fixed
    let d = w.sso.draft_provider(&ada, "acme", "google").unwrap();
    assert_eq!(d.settings.issuer, "https://accounts.google.com");
    assert!(preset("google").unwrap().fixed_issuer.is_some());
}
