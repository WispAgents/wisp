//! SCIM for a team (ADR-0152): tokens, who may sign in, and what deactivations and groups do to the team.
#![allow(clippy::unwrap_used)]

use std::sync::atomic::Ordering;

use super::*;
use crate::scim_ops::{GroupChange, filter, ops};
use crate::team_sso::SsoSettings;
use crate::team_sso::tests::{okta, world};

struct S {
    w: crate::team_sso::tests::World,
    scim: Scim,
    t: TeamSso,
    ada: UserRow,
}

fn setup() -> S {
    let w = world();
    let ada = w.a.dev_user("ada").unwrap();
    w.sso.teams.create(&ada, "acme", "").unwrap();
    let t = w.sso.set(&ada, "acme", SsoSettings { scim: true, ..okta() }, false).unwrap();
    S { scim: Scim { teams: w.sso.teams.clone() }, w, t, ada }
}

fn fields(name: &str) -> UserFields {
    UserFields { user_name: Some(name.into()), active: Some(true), ..UserFields::default() }
}

/// A grid account made by the team's sign-in for `email`, linked to SCIM user `sid`.
fn managed(s: &S, handle: &str, sid: &str) -> UserRow {
    let u = s.w.a.dev_user(handle).unwrap();
    s.w.sso.teams.db.with(|c| c.execute("UPDATE users SET managed_by = ?1 WHERE id = ?2", [&s.t.team_id, &u.id])).unwrap();
    s.scim.link(sid, &u.id).unwrap();
    u
}

#[test]
fn a_token_is_one_teams_and_only_while_scim_is_on() {
    let s = setup();
    let bo = s.w.a.dev_user("bo").unwrap();
    s.w.sso.teams.add(&s.ada, "acme", "bo", "admin").unwrap();
    assert_eq!(s.scim.token_create(&bo, "acme").unwrap_err().status(), 403, "owners only");
    let (v, tok) = s.scim.token_create(&s.ada, "acme").unwrap();
    assert!(tok.starts_with("wgs_") && tok.ends_with(v["hint"].as_str().unwrap()));
    assert_eq!(s.scim.check(&tok, "acme", Some(s.t.clone())).unwrap().slug, "acme");
    assert_eq!(s.scim.check(&tok, "other", Some(s.t.clone())).unwrap_err().status(), 401, "another team's path");
    assert_eq!(s.scim.check("wgs_nope", "acme", Some(s.t.clone())).unwrap_err().status(), 401);
    let off = TeamSso { settings: SsoSettings { scim: false, ..s.t.settings.clone() }, ..s.t.clone() };
    assert_eq!(s.scim.check(&tok, "acme", Some(off)).unwrap_err().status(), 403);
    s.w.sso.teams.sso_on.store(false, Ordering::Relaxed);
    assert_eq!(s.scim.check(&tok, "acme", Some(s.t.clone())).unwrap_err().status(), 401, "off on the grid");
    s.w.sso.teams.sso_on.store(true, Ordering::Relaxed);
    assert!(s.scim.token_revoke(&s.ada, "acme", v["id"].as_str().unwrap()).unwrap());
    assert_eq!(s.scim.check(&tok, "acme", Some(s.t.clone())).unwrap_err().status(), 401, "revoked");
    for _ in 0..5 {
        s.scim.token_create(&s.ada, "acme").unwrap();
    }
    assert_eq!(s.scim.token_create(&s.ada, "acme").unwrap_err().status(), 409);
}

#[test]
fn users_are_unique_listed_by_filter_and_found_for_sign_in() {
    let s = setup();
    let u = s.scim.create_user(&s.t, &fields("Cy@Acme.com")).unwrap();
    assert_eq!(u.email.as_deref(), Some("cy@acme.com"), "a userName that's an address is the address");
    assert_eq!(s.scim.create_user(&s.t, &fields("cy@acme.com")).unwrap_err().status(), 409);
    s.scim.create_user(&s.t, &fields("di@acme.com")).unwrap();
    let page = Page { start: 1, count: 100 };
    assert_eq!(s.scim.users(&s.t.team_id, None, page).unwrap().0, 2);
    let f = filter("userName eq \"CY@acme.com\"").unwrap();
    let (n, found) = s.scim.users(&s.t.team_id, f.as_ref(), page).unwrap();
    assert_eq!((n, found[0].id.as_str()), (1, u.id.as_str()));
    assert_eq!(s.scim.users(&s.t.team_id, None, Page { start: 2, count: 1 }).unwrap().1.len(), 1, "paged, 1-based");
    let idn = Identity { email: "cy@acme.com".into(), ..Identity::default() };
    assert_eq!(s.scim.active_for(&s.t, &idn).unwrap().unwrap().0, u.id);
    s.scim
        .update_user(
            &s.t,
            &u.id,
            &UserFields::patch(
                &ops(&serde_json::json!({ "Operations": [{ "op": "Replace", "path": "active", "value": "False" }] })).unwrap(),
            ),
        )
        .unwrap();
    assert!(s.scim.active_for(&s.t, &idn).unwrap().is_none(), "inactive: not let in");
}

#[test]
fn deactivating_a_managed_account_takes_it_out_turns_it_off_and_signs_it_out() {
    let s = setup();
    let u = s.scim.create_user(&s.t, &fields("cy@acme.com")).unwrap();
    let cy = managed(&s, "cy", &u.id);
    s.w.sso
        .teams
        .db
        .with(|c| {
            c.execute("INSERT INTO team_members (team_id, user_id, role, created_at) VALUES (?1, ?2, 'member', 1)", [&s.t.team_id, &cy.id])
        })
        .unwrap();
    let cookie = s.w.a.new_session(&cy.id).unwrap();
    let (rec, fx) = s.scim.update_user(&s.t, &u.id, &UserFields { active: Some(false), ..UserFields::default() }).unwrap();
    assert!(!rec.active);
    assert_eq!(fx.stop, std::slice::from_ref(&cy.id), "its box stops");
    assert!(s.w.sso.teams.held_role(&cy.id, "acme").unwrap().is_none(), "out of the team");
    assert!(s.w.a.session(&cookie).unwrap().is_none(), "signed out");
    assert_eq!(s.w.a.user_by_id(&cy.id).unwrap().unwrap().disabled, 1);
    // active again: the account is back on (they sign in again), and in with the default role
    s.scim.update_user(&s.t, &u.id, &UserFields { active: Some(true), ..UserFields::default() }).unwrap();
    assert_eq!(s.w.a.user_by_id(&cy.id).unwrap().unwrap().disabled, 0);
    assert_eq!(s.w.sso.teams.held_role(&cy.id, "acme").unwrap(), Some(Role::Viewer));
    // deleted: out again
    let fx = s.scim.delete_user(&s.t, &u.id).unwrap();
    assert_eq!(fx.stop.len(), 1);
    assert!(s.scim.user(&s.t.team_id, &u.id).is_err());
}

#[test]
fn someone_elses_account_only_leaves_the_team_and_owners_are_never_touched() {
    let s = setup();
    let u = s.scim.create_user(&s.t, &fields("bo@acme.com")).unwrap();
    let bo = s.w.a.dev_user("bo").unwrap();
    s.scim.link(&u.id, &bo.id).unwrap();
    s.w.sso.teams.add(&s.ada, "acme", "bo", "member").unwrap();
    let cookie = s.w.a.new_session(&bo.id).unwrap();
    let (_, fx) = s.scim.update_user(&s.t, &u.id, &UserFields { active: Some(false), ..UserFields::default() }).unwrap();
    assert!(fx.stop.is_empty(), "not the team's account: not turned off");
    assert!(s.w.a.session(&cookie).unwrap().is_some());
    assert!(s.w.sso.teams.held_role(&bo.id, "acme").unwrap().is_none());
    // the owner, linked and deactivated: still the owner
    let o = s.scim.create_user(&s.t, &fields("ada@acme.com")).unwrap();
    s.scim.link(&o.id, &s.ada.id).unwrap();
    s.scim.update_user(&s.t, &o.id, &UserFields { active: Some(false), ..UserFields::default() }).unwrap();
    assert_eq!(s.w.sso.teams.held_role(&s.ada.id, "acme").unwrap(), Some(Role::Owner));
}

#[test]
fn groups_give_roles_and_changing_them_moves_people() {
    let s = setup();
    let u = s.scim.create_user(&s.t, &fields("cy@acme.com")).unwrap();
    let cy = managed(&s, "cy", &u.id);
    let (g, _) = s.scim.create_group(&s.t, "wisp-admins", None, std::slice::from_ref(&u.id)).unwrap();
    assert_eq!(g.members.len(), 1);
    assert_eq!(s.w.sso.teams.held_role(&cy.id, "acme").unwrap(), Some(Role::Admin));
    let rm = GroupChange { remove: vec![u.id.clone()], ..GroupChange::default() };
    s.scim.update_group(&s.t, &g.id, &rm).unwrap();
    assert_eq!(s.w.sso.teams.held_role(&cy.id, "acme").unwrap(), Some(Role::Viewer), "back to the default");
    let strict =
        s.w.sso.set(&s.ada, "acme", SsoSettings { scim: true, default_role: "none".into(), client_secret: None, ..okta() }, false).unwrap();
    s.scim.update_group(&strict, &g.id, &GroupChange { add: vec![u.id.clone()], ..GroupChange::default() }).unwrap();
    assert_eq!(s.w.sso.teams.held_role(&cy.id, "acme").unwrap(), Some(Role::Admin));
    s.scim.delete_group(&strict, &g.id).unwrap();
    assert!(s.w.sso.teams.held_role(&cy.id, "acme").unwrap().is_none(), "no group lets them in: out");
    assert_eq!(s.w.a.user_by_id(&cy.id).unwrap().unwrap().disabled, 0, "still active: not turned off");
    // a member id of another team is ignored
    let (g2, _) = s.scim.create_group(&s.t, "eng", None, &["nobody".into()]).unwrap();
    assert_eq!(g2.members, Vec::new());
    assert_eq!(s.scim.create_group(&s.t, "eng", None, &[]).unwrap_err().status(), 409);
}
