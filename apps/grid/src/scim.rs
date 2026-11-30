//! SCIM 2.0 for a team (ADR-0150): the team's identity provider (Okta, Microsoft Entra, `OneLogin`, `JumpCloud`…) keeps
//! its people and groups here, and the grid acts on them at once. The HTTP side is `edge_scim.rs`; the request shapes
//! `scim_ops.rs`.
//!
//! - A **token** (`wgs_…`, made by an owner, said once, kept as its SHA-256) lets the provider in for that team only,
//!   and only while the team's sign-in has `scim` on.
//! - A **user** pushed here is who may sign in through the team's sign-in (`team_sso.rs`): someone it doesn't know, or
//!   knows as inactive, is refused. The first sign-in links the user to the grid account it signs in to.
//! - Turned **inactive** or deleted: out of the team at once (its hub, API and shares); an account the team's sign-in
//!   made (`users.managed_by`) is turned off and signed out everywhere (`offboard.rs`). Active again: back on, in again
//!   at the next sign-in.
//! - **Groups** give roles through the sign-in's `groupRoles`, recomputed for each member whenever a group changes.
//! - **Owners** are the team's by hand: nothing SCIM says changes an owner's role or membership.
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Value, json};

use crate::auth::Identity;
use crate::error::{Result, bad};
use crate::rows::UserRow;
use crate::scim_ops::{Filter, GroupChange, UserFields};
use crate::team_sso::TeamSso;
use crate::teams::{Role, Teams};

/// Live tokens a team may hold.
const MAX_TOKENS: i64 = 5;
const USED_EVERY_MS: i64 = 60_000;

#[derive(Debug, Clone)]
pub struct Scim {
    pub teams: Teams,
}

/// What a change did that the edge must finish: computers whose tunnels close, and accounts whose boxes stop.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Effects {
    pub computers: Vec<String>,
    pub stop: Vec<String>,
}

impl Effects {
    fn add(&mut self, o: Self) {
        self.computers.extend(o.computers);
        self.stop.extend(o.stop);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRec {
    pub id: String,
    pub user_name: String,
    pub external_id: Option<String>,
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub active: bool,
    pub user_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    /// its groups: (id, name)
    pub groups: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRec {
    pub id: String,
    pub display_name: String,
    pub external_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    /// its members: (id, userName)
    pub members: Vec<(String, String)>,
}

fn not_found(what: &str) -> crate::GridError {
    bad(format!("No such {what}."), 404)
}

const USER_COLS: &str = "id, user_name, external_id, email, display_name, active, user_id, created_at, updated_at";

fn user_row(c: &Connection, r: &rusqlite::Row<'_>) -> rusqlite::Result<UserRec> {
    let id: String = r.get(0)?;
    let groups = c
        .prepare_cached("SELECT g.id, g.display_name FROM team_scim_members m JOIN team_scim_groups g ON g.id = m.group_id WHERE m.scim_user_id = ?1 ORDER BY g.display_name")?
        .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(UserRec {
        id,
        user_name: r.get(1)?,
        external_id: r.get(2)?,
        email: r.get(3)?,
        display_name: r.get(4)?,
        active: r.get::<_, i64>(5)? == 1,
        user_id: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        groups,
    })
}

fn group_row(c: &Connection, r: &rusqlite::Row<'_>) -> rusqlite::Result<GroupRec> {
    let id: String = r.get(0)?;
    let members = c
        .prepare_cached("SELECT u.id, u.user_name FROM team_scim_members m JOIN team_scim_users u ON u.id = m.scim_user_id WHERE m.group_id = ?1 ORDER BY u.user_name")?
        .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(GroupRec { id, display_name: r.get(1)?, external_id: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)?, members })
}

/// A page of a list: `startIndex` is 1-based (RFC 7644 §3.4.2.4).
#[derive(Debug, Clone, Copy)]
pub struct Page {
    pub start: i64,
    pub count: i64,
}

impl Scim {
    fn now(&self) -> i64 {
        self.teams.clock.now_ms()
    }

    // --- tokens -------------------------------------------------------------------------------------

    fn owner(&self, actor: &UserRow, slug: &str) -> Result<String> {
        if !self.teams.sso() {
            return Err(bad("Teams' own sign-in is off on this grid (grid.json auth.teamSso).", 403));
        }
        if self.teams.role(&actor.id, slug)? != Some(Role::Owner) {
            return Err(bad(format!("Only an owner of {slug} handles its SCIM tokens."), 403));
        }
        self.teams.team_id(slug)
    }

    /// A new token for team `slug`'s identity provider: its view, and the token (said once).
    pub fn token_create(&self, actor: &UserRow, slug: &str) -> Result<(Value, String)> {
        let tid = self.owner(actor, slug)?;
        let token = crate::accounts::token("wgs_");
        let id = crate::secrets::hex(&crate::secrets::random_bytes(8));
        let hint: String = token.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
        let now = self.now();
        self.teams.db.tx(|tx| {
            let live: i64 =
                tx.query_row("SELECT count(*) FROM team_scim_tokens WHERE team_id = ?1 AND revoked_at IS NULL", [&tid], |r| r.get(0))?;
            if live >= MAX_TOKENS {
                return Err(bad(format!("{slug} has {MAX_TOKENS} SCIM tokens: revoke one first."), 409));
            }
            tx.execute(
                "INSERT INTO team_scim_tokens (id, team_id, token_hash, hint, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, tid, crate::secrets::sha256(&token), hint, actor.handle, now],
            )?;
            crate::rows::find::audit(tx, Some(&actor.id), "team.scim.token", Some(&json!({ "team": slug, "id": id })), now)?;
            Ok(())
        })?;
        Ok((json!({ "id": id, "hint": hint, "createdBy": actor.handle, "createdAt": now }), token))
    }

    pub fn tokens(&self, actor: &UserRow, slug: &str) -> Result<Vec<Value>> {
        let tid = self.owner(actor, slug)?;
        self.teams.db.with(|c| {
            c.prepare("SELECT id, hint, created_by, created_at, last_used_at FROM team_scim_tokens WHERE team_id = ?1 AND revoked_at IS NULL ORDER BY created_at DESC")?
                .query_map([&tid], |r| {
                    Ok(json!({ "id": r.get::<_, String>(0)?, "hint": r.get::<_, String>(1)?, "createdBy": r.get::<_, String>(2)?,
                        "createdAt": r.get::<_, i64>(3)?, "lastUsedAt": r.get::<_, Option<i64>>(4)? }))
                })?
                .collect()
        })
    }

    pub fn token_revoke(&self, actor: &UserRow, slug: &str, id: &str) -> Result<bool> {
        let tid = self.owner(actor, slug)?;
        let now = self.now();
        let n = self.teams.db.with(|c| {
            c.execute(
                "UPDATE team_scim_tokens SET revoked_at = ?1 WHERE id = ?2 AND team_id = ?3 AND revoked_at IS NULL",
                params![now, id, tid],
            )
        })?;
        Ok(n > 0)
    }

    /// Whether `token` is a live SCIM token of team `slug`, whose sign-in has SCIM on: the team's sign-in.
    pub fn check(&self, token: &str, slug: &str, sso: Option<TeamSso>) -> Result<TeamSso> {
        let refused = || bad("That SCIM token isn't this team's, or it was revoked.", 401);
        if !token.starts_with("wgs_") || !self.teams.sso() {
            return Err(refused());
        }
        let now = self.now();
        let row: Option<(String, String, Option<i64>)> = self.teams.db.with(|c| {
            c.query_row(
                "SELECT k.id, t.slug, k.last_used_at FROM team_scim_tokens k JOIN teams t ON t.id = k.team_id WHERE k.token_hash = ?1 AND k.revoked_at IS NULL",
                [crate::secrets::sha256(token)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
        })?;
        let Some((id, team, used)) = row.filter(|(_, t, _)| t == slug) else { return Err(refused()) };
        let sso = sso.filter(|s| s.slug == team && s.settings.scim).ok_or_else(|| bad(format!("{slug}'s sign-in has SCIM off."), 403))?;
        if used.is_none_or(|u| now - u > USED_EVERY_MS) {
            self.teams.db.with(|c| c.execute("UPDATE team_scim_tokens SET last_used_at = ?1 WHERE id = ?2", params![now, id]))?;
        }
        Ok(sso)
    }

    // --- users --------------------------------------------------------------------------------------

    pub fn user(&self, team_id: &str, id: &str) -> Result<UserRec> {
        self.teams
            .db
            .with(|c| {
                c.query_row(&format!("SELECT {USER_COLS} FROM team_scim_users WHERE team_id = ?1 AND id = ?2"), [team_id, id], |r| {
                    user_row(c, r)
                })
                .optional()
            })?
            .ok_or_else(|| not_found("user"))
    }

    pub fn users(&self, team_id: &str, f: Option<&Filter>, page: Page) -> Result<(i64, Vec<UserRec>)> {
        let (col, value) = match f.map(|f| (f.attr.as_str(), f.value.as_str())) {
            None => ("1", ""),
            Some(("userName", v)) => ("lower(user_name) = lower(?2)", v),
            Some(("externalId", v)) => ("external_id = ?2", v),
            Some(("id", v)) => ("id = ?2", v),
            Some(("email", v)) => ("lower(email) = lower(?2)", v),
            Some(_) => ("0", ""),
        };
        let wher = format!("team_id = ?1 AND ({col}) AND (?2 = ?2)");
        self.teams.db.with(|c| {
            let total: i64 = c.query_row(&format!("SELECT count(*) FROM team_scim_users WHERE {wher}"), [team_id, value], |r| r.get(0))?;
            let rows = c
                .prepare(&format!("SELECT {USER_COLS} FROM team_scim_users WHERE {wher} ORDER BY created_at, id LIMIT ?3 OFFSET ?4"))?
                .query_map(params![team_id, value, page.count, (page.start - 1).max(0)], |r| user_row(c, r))?
                .collect::<rusqlite::Result<_>>()?;
            Ok((total, rows))
        })
    }

    pub fn create_user(&self, t: &TeamSso, f: &UserFields) -> Result<UserRec> {
        let name = f
            .user_name
            .clone()
            .filter(|n| !n.is_empty() && n.len() <= 256)
            .ok_or_else(|| bad("userName: who this is (their sign-in name).", 400))?;
        let id = crate::secrets::hex(&crate::secrets::random_bytes(12));
        let now = self.now();
        self.teams.db.tx(|tx| {
            if tx.query_row("SELECT 1 FROM team_scim_users WHERE team_id = ?1 AND lower(user_name) = lower(?2)", [&t.team_id, &name], |_| Ok(())).optional()?.is_some() {
                return Err(bad(format!("{name} is here already."), 409));
            }
            tx.execute(
                "INSERT INTO team_scim_users (id, team_id, user_name, external_id, email, display_name, active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![id, t.team_id, name, f.external_id, f.email.clone().or_else(|| name.contains('@').then(|| name.to_lowercase())), f.display_name, i64::from(f.active.unwrap_or(true)), now],
            )?;
            crate::rows::find::audit(tx, None, "team.scim.user.create", Some(&json!({ "team": t.slug, "id": id })), now)?;
            Ok(())
        })?;
        self.user(&t.team_id, &id)
    }

    /// `f`'s fields changed on user `id` (a `PUT` gives them all, a `PATCH` some), and what that did to the team.
    pub fn update_user(&self, t: &TeamSso, id: &str, f: &UserFields) -> Result<(UserRec, Effects)> {
        let now = self.now();
        let fx = self.teams.db.tx(|tx| {
            let have = tx.query_row("SELECT active FROM team_scim_users WHERE team_id = ?1 AND id = ?2", [&t.team_id, id], |r| r.get::<_, i64>(0)).optional()?;
            let was = have.ok_or_else(|| not_found("user"))? == 1;
            if let Some(n) = &f.user_name {
                let taken = tx.query_row("SELECT 1 FROM team_scim_users WHERE team_id = ?1 AND lower(user_name) = lower(?2) AND id != ?3", [&t.team_id, n, &id.to_owned()], |_| Ok(())).optional()?;
                if taken.is_some() {
                    return Err(bad(format!("{n} is here already."), 409));
                }
            }
            tx.execute(
                "UPDATE team_scim_users SET user_name = coalesce(?1, user_name), external_id = CASE WHEN ?2 = '' THEN NULL ELSE coalesce(?2, external_id) END,
                   email = coalesce(?3, email), display_name = coalesce(?4, display_name), active = coalesce(?5, active), updated_at = ?6 WHERE id = ?7",
                params![f.user_name, f.external_id, f.email, f.display_name, f.active.map(i64::from), now, id],
            )?;
            if f.active.is_some_and(|a| a != was) {
                crate::rows::find::audit(tx, None, if was { "team.scim.user.deactivate" } else { "team.scim.user.activate" }, Some(&json!({ "team": t.slug, "id": id })), now)?;
            }
            sync(tx, t, id, now)
        })?;
        Ok((self.user(&t.team_id, id)?, fx))
    }

    /// User `id` gone from the team's provider: out of the team, as if turned inactive, then forgotten.
    pub fn delete_user(&self, t: &TeamSso, id: &str) -> Result<Effects> {
        let now = self.now();
        self.teams.db.tx(|tx| {
            let n = tx.execute("UPDATE team_scim_users SET active = 0 WHERE team_id = ?1 AND id = ?2", [&t.team_id, id])?;
            if n == 0 {
                return Err(not_found("user"));
            }
            let fx = sync(tx, t, id, now)?;
            tx.execute("DELETE FROM team_scim_users WHERE id = ?1", [id])?;
            crate::rows::find::audit(tx, None, "team.scim.user.delete", Some(&json!({ "team": t.slug, "id": id })), now)?;
            Ok(fx)
        })
    }

    /// The SCIM user an identity signing in through team `t`'s sign-in is, when active: its id and its groups' names.
    pub fn active_for(&self, t: &TeamSso, idn: &Identity) -> Result<Option<(String, Vec<String>)>> {
        let keys: Vec<String> =
            [idn.email.as_str(), idn.login.as_str()].iter().filter(|k| !k.is_empty()).map(|k| k.to_lowercase()).collect();
        let Some(rec) = self.teams.db.with(|c| {
            for k in &keys {
                let r = c
                    .query_row(
                        &format!("SELECT {USER_COLS} FROM team_scim_users WHERE team_id = ?1 AND active = 1 AND (lower(user_name) = ?2 OR lower(email) = ?2)"),
                        [&t.team_id, k],
                        |r| user_row(c, r),
                    )
                    .optional()?;
                if r.is_some() {
                    return Ok(r);
                }
            }
            Ok(None)
        })?
        else {
            return Ok(None);
        };
        Ok(Some((rec.id, rec.groups.into_iter().map(|(_, n)| n).collect())))
    }

    /// The SCIM user `scim_id` is the grid account `user_id` from now on.
    pub fn link(&self, scim_id: &str, user_id: &str) -> Result<()> {
        self.teams.db.with(|c| c.execute("UPDATE team_scim_users SET user_id = ?1 WHERE id = ?2", [user_id, scim_id]))?;
        Ok(())
    }

    // --- groups -------------------------------------------------------------------------------------

    pub fn group(&self, team_id: &str, id: &str) -> Result<GroupRec> {
        self.teams
            .db
            .with(|c| {
                c.query_row(
                    "SELECT id, display_name, external_id, created_at, updated_at FROM team_scim_groups WHERE team_id = ?1 AND id = ?2",
                    [team_id, id],
                    |r| group_row(c, r),
                )
                .optional()
            })?
            .ok_or_else(|| not_found("group"))
    }

    pub fn groups(&self, team_id: &str, f: Option<&Filter>, page: Page) -> Result<(i64, Vec<GroupRec>)> {
        let (col, value) = match f.map(|f| (f.attr.as_str(), f.value.as_str())) {
            None => ("1", ""),
            Some(("displayName", v)) => ("display_name = ?2", v),
            Some(("externalId", v)) => ("external_id = ?2", v),
            Some(("id", v)) => ("id = ?2", v),
            Some(_) => ("0", ""),
        };
        let wher = format!("team_id = ?1 AND ({col}) AND (?2 = ?2)");
        self.teams.db.with(|c| {
            let total: i64 = c.query_row(&format!("SELECT count(*) FROM team_scim_groups WHERE {wher}"), [team_id, value], |r| r.get(0))?;
            let rows = c
                .prepare(&format!("SELECT id, display_name, external_id, created_at, updated_at FROM team_scim_groups WHERE {wher} ORDER BY created_at, id LIMIT ?3 OFFSET ?4"))?
                .query_map(params![team_id, value, page.count, (page.start - 1).max(0)], |r| group_row(c, r))?
                .collect::<rusqlite::Result<_>>()?;
            Ok((total, rows))
        })
    }

    pub fn create_group(&self, t: &TeamSso, name: &str, external_id: Option<&str>, members: &[String]) -> Result<(GroupRec, Effects)> {
        let name = name.trim();
        if name.is_empty() || name.len() > 200 {
            return Err(bad("displayName: the group's name.", 400));
        }
        let id = crate::secrets::hex(&crate::secrets::random_bytes(12));
        let now = self.now();
        let fx = self.teams.db.tx(|tx| {
            if tx.query_row("SELECT 1 FROM team_scim_groups WHERE team_id = ?1 AND display_name = ?2", [&t.team_id, &name.to_owned()], |_| Ok(())).optional()?.is_some() {
                return Err(bad(format!("The group {name} is here already."), 409));
            }
            tx.execute(
                "INSERT INTO team_scim_groups (id, team_id, display_name, external_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![id, t.team_id, name, external_id, now],
            )?;
            change_members(tx, t, &id, &GroupChange { set: Some(members.to_vec()), ..GroupChange::default() }, now)
        })?;
        Ok((self.group(&t.team_id, &id)?, fx))
    }

    pub fn update_group(&self, t: &TeamSso, id: &str, g: &GroupChange) -> Result<(GroupRec, Effects)> {
        let now = self.now();
        let fx = self.teams.db.tx(|tx| {
            if let Some(n) = g.display_name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                tx.execute("UPDATE team_scim_groups SET display_name = ?1 WHERE team_id = ?2 AND id = ?3", [n, &t.team_id, id])?;
            }
            let n =
                tx.execute("UPDATE team_scim_groups SET updated_at = ?1 WHERE team_id = ?2 AND id = ?3", params![now, t.team_id, id])?;
            if n == 0 {
                return Err(not_found("group"));
            }
            change_members(tx, t, id, g, now)
        })?;
        Ok((self.group(&t.team_id, id)?, fx))
    }

    pub fn delete_group(&self, t: &TeamSso, id: &str) -> Result<Effects> {
        let now = self.now();
        self.teams.db.tx(|tx| {
            let fx = change_members(tx, t, id, &GroupChange { set: Some(Vec::new()), ..GroupChange::default() }, now)?;
            if tx.execute("DELETE FROM team_scim_groups WHERE team_id = ?1 AND id = ?2", [&t.team_id, id])? == 0 {
                return Err(not_found("group"));
            }
            Ok(fx)
        })
    }
}

/// Group `gid`'s members changed as `g` says (members of another team are ignored), and each one touched re-synced.
fn change_members(tx: &Transaction<'_>, t: &TeamSso, gid: &str, g: &GroupChange, now: i64) -> Result<Effects> {
    let mut touched: Vec<String> = Vec::new();
    if let Some(all) = &g.set {
        touched.extend(
            tx.prepare("SELECT scim_user_id FROM team_scim_members WHERE group_id = ?1")?
                .query_map([gid], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?,
        );
        tx.execute("DELETE FROM team_scim_members WHERE group_id = ?1", [gid])?;
        touched.extend(all.iter().cloned());
    }
    let ours = |u: &str| -> rusqlite::Result<bool> {
        Ok(tx.query_row("SELECT 1 FROM team_scim_users WHERE id = ?1 AND team_id = ?2", [u, &t.team_id], |_| Ok(())).optional()?.is_some())
    };
    for u in g.set.iter().flatten().chain(&g.add) {
        if ours(u)? {
            tx.execute("INSERT OR IGNORE INTO team_scim_members (group_id, scim_user_id) VALUES (?1, ?2)", [gid, u])?;
        }
    }
    for u in &g.remove {
        tx.execute("DELETE FROM team_scim_members WHERE group_id = ?1 AND scim_user_id = ?2", [gid, u])?;
    }
    touched.extend(g.add.iter().cloned());
    touched.extend(g.remove.iter().cloned());
    touched.sort();
    touched.dedup();
    let mut fx = Effects::default();
    for u in touched {
        if ours(&u)? {
            fx.add(sync(tx, t, &u, now)?);
        }
    }
    Ok(fx)
}

/// What SCIM user `sid` now is, made true of the grid account it's linked to: inactive, out of the team (and a managed
/// account off and signed out); active, in with the role its groups give (none: out), a managed account back on. An
/// owner is never touched; nor is anyone not linked yet (their first sign-in decides).
fn sync(tx: &Transaction<'_>, t: &TeamSso, sid: &str, now: i64) -> Result<Effects> {
    let (active, uid): (bool, Option<String>) =
        tx.query_row("SELECT active, user_id FROM team_scim_users WHERE id = ?1", [sid], |r| Ok((r.get::<_, i64>(0)? == 1, r.get(1)?)))?;
    let Some(uid) = uid else { return Ok(Effects::default()) };
    let held: Option<String> =
        tx.query_row("SELECT role FROM team_members WHERE team_id = ?1 AND user_id = ?2", [&t.team_id, &uid], |r| r.get(0)).optional()?;
    if held.as_deref() == Some("owner") {
        return Ok(Effects::default());
    }
    let managed = tx.query_row("SELECT managed_by FROM users WHERE id = ?1", [&uid], |r| r.get::<_, Option<String>>(0))?.as_deref()
        == Some(t.team_id.as_str());
    let groups: Vec<String> = tx
        .prepare("SELECT g.display_name FROM team_scim_members m JOIN team_scim_groups g ON g.id = m.group_id WHERE m.scim_user_id = ?1")?
        .query_map([sid], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let role = if active { t.role_for(&groups) } else { None };
    let mut fx = Effects::default();
    if let Some(r) = role {
        tx.execute(
            "INSERT INTO team_members (team_id, user_id, role, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (team_id, user_id) DO UPDATE SET role = excluded.role",
            params![t.team_id, uid, r.as_str(), now],
        )?;
        if managed {
            tx.execute("UPDATE users SET disabled = 0 WHERE id = ?1", [&uid])?;
        }
    } else {
        tx.execute("DELETE FROM team_members WHERE team_id = ?1 AND user_id = ?2", [&t.team_id, &uid])?;
        if managed && !active {
            tx.execute("UPDATE users SET disabled = 1 WHERE id = ?1", [&uid])?;
            let out = crate::offboard::sign_out_in(tx, &uid, &format!("scim:{}", t.slug), now)?;
            fx.computers = out.computers;
            fx.stop.push(uid);
        }
    }
    Ok(fx)
}

#[cfg(test)]
#[path = "scim_tests.rs"]
mod tests;
