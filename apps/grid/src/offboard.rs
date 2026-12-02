//! Taking someone's way in away (ADR-0152): at once, everywhere, in one transaction.
//!
//! - [`sign_out`]: every session (the grid's, an address's, a preview's), every device (their computers go with them:
//!   the edge closes their tunnels), every API key and every MCP grant (ADR-0156). The account stays: they can sign in again if they're let in.
//! - [`disable`]: the same, and the account turned off (`users.disabled`): every lookup refuses it from now on
//!   (sessions, devices, keys, sign-in). [`enable`] turns it back on; they sign in again.
//! - [`sweep`]: everyone `auth.allow` no longer lets in (from what each identity said when it last signed in: its
//!   verified address, its login, its GitHub orgs) is signed out. It runs when the grid starts, after every reload of
//!   its settings, and every hour, so a narrowed allow list takes effect without anyone's session running out first.
//!
//! An operator does it with `wisp-grid user …` on the server or as one of grid.json's `auth.admins` from
//! `/api/admin/users` (`edge_admin.rs`); a team's identity provider does it through SCIM (`scim.rs`).
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::auth::Identity;
use crate::config::AuthConfig;
use crate::db::Db;
use crate::error::{Result, bad};

/// What signing someone out took: the computers whose tunnels must close.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Out {
    pub sessions: usize,
    pub devices: usize,
    pub keys: usize,
    /// MCP grants (a harness's OAuth tokens, ADR-0156)
    pub mcp: usize,
    pub computers: Vec<String>,
}

/// Signs `user_id` out everywhere, in `c` (the caller's transaction), audited with `by`.
pub fn sign_out_in(c: &Connection, user_id: &str, by: &str, now: i64) -> rusqlite::Result<Out> {
    let sessions = c.execute("DELETE FROM sessions WHERE user_id = ?1", [user_id])?;
    let devices = c.execute("UPDATE devices SET revoked_at = ?1 WHERE user_id = ?2 AND revoked_at IS NULL", params![now, user_id])?;
    let keys = c.execute("UPDATE api_keys SET revoked_at = ?1 WHERE user_id = ?2 AND revoked_at IS NULL", params![now, user_id])?;
    let mcp = c.execute("DELETE FROM mcp_grants WHERE user_id = ?1", [user_id])?;
    let computers = c
        .prepare("DELETE FROM computers WHERE user_id = ?1 RETURNING id")?
        .query_map([user_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let out = Out { sessions, devices, keys, mcp, computers };
    crate::rows::find::audit(
        c,
        Some(user_id),
        "user.signout",
        Some(&json!({ "by": by, "sessions": out.sessions, "devices": out.devices, "keys": out.keys, "mcp": out.mcp })),
        now,
    )?;
    Ok(out)
}

/// The user id of `handle`, never a team's hub.
pub fn person(c: &Connection, handle: &str) -> Result<String> {
    let id: Option<String> = c.query_row("SELECT id FROM users WHERE handle = ?1", [handle], |r| r.get(0)).optional()?;
    let id = id.ok_or_else(|| bad(format!("There's nobody called {handle} here."), 404))?;
    if c.query_row("SELECT 1 FROM teams WHERE hub_user_id = ?1", [&id], |_| Ok(())).optional()?.is_some() {
        return Err(bad(format!("{handle} is a team's hub: delete the team instead."), 400));
    }
    Ok(id)
}

/// Signs `handle` out everywhere.
pub fn sign_out(db: &Db, handle: &str, by: &str, now: i64) -> Result<(String, Out)> {
    db.tx(|tx| {
        let id = person(tx, handle)?;
        Ok((id.clone(), sign_out_in(tx, &id, by, now)?))
    })
}

/// Turns `handle`'s account off and signs it out everywhere: its id, and what that took.
pub fn disable(db: &Db, handle: &str, by: &str, now: i64) -> Result<(String, Out)> {
    db.tx(|tx| {
        let id = person(tx, handle)?;
        tx.execute("UPDATE users SET disabled = 1 WHERE id = ?1", [&id])?;
        crate::rows::find::audit(tx, Some(&id), "user.disable", Some(&json!({ "by": by })), now)?;
        Ok((id.clone(), sign_out_in(tx, &id, by, now)?))
    })
}

/// Turns `handle`'s account back on.
pub fn enable(db: &Db, handle: &str, by: &str, now: i64) -> Result<String> {
    db.tx(|tx| {
        let id = person(tx, handle)?;
        tx.execute("UPDATE users SET disabled = 0 WHERE id = ?1", [&id])?;
        crate::rows::find::audit(tx, Some(&id), "user.enable", Some(&json!({ "by": by })), now)?;
        Ok(id)
    })
}

/// The grid's people for `wisp-grid user list` and the admin API: handle, email, when made, off or not, managed by a
/// team, their ways in and their live credentials. Never a team's hub.
pub fn list(db: &Db) -> Result<Vec<Value>> {
    db.with(|c| {
        let mut s = c.prepare(
            "SELECT u.handle, coalesce(u.email, ''), u.created_at, u.disabled, coalesce(t.slug, ''),
               (SELECT group_concat(provider, ' ') FROM identities i WHERE i.user_id = u.id),
               (SELECT count(*) FROM sessions s WHERE s.user_id = u.id),
               (SELECT count(*) FROM devices d WHERE d.user_id = u.id AND d.revoked_at IS NULL)
             FROM users u LEFT JOIN teams t ON t.id = u.managed_by
             WHERE u.id NOT IN (SELECT hub_user_id FROM teams WHERE hub_user_id IS NOT NULL) ORDER BY u.handle",
        )?;
        s.query_map([], |r| {
            Ok(json!({
                "handle": r.get::<_, String>(0)?,
                "email": r.get::<_, String>(1)?,
                "createdAt": r.get::<_, i64>(2)?,
                "disabled": r.get::<_, i64>(3)? == 1,
                "managedBy": r.get::<_, String>(4)?,
                "ways": r.get::<_, Option<String>>(5)?.unwrap_or_default().split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>(),
                "sessions": r.get::<_, i64>(6)?,
                "devices": r.get::<_, i64>(7)?,
            }))
        })?
        .collect()
    })
}

/// Whether any of `user_id`'s ways in still passes `auth.allow`, judged from what each said when it last signed in.
/// An address kept before that was recorded (`email_verified` NULL) counts as it did then.
fn still_allowed(c: &Connection, auth: &AuthConfig, user_id: &str) -> rusqlite::Result<bool> {
    let mut s = c.prepare(
        "SELECT provider, subject, coalesce(email, ''), coalesce(login, ''), email_verified, orgs FROM identities WHERE user_id = ?1",
    )?;
    let ids = s
        .query_map([user_id], |r| {
            let orgs: Option<String> = r.get(5)?;
            Ok(Identity {
                provider: r.get(0)?,
                subject: r.get(1)?,
                email: r.get(2)?,
                login: r.get(3)?,
                email_verified: r.get::<_, Option<i64>>(4)?.is_none_or(|v| v == 1),
                orgs: orgs.and_then(|o| serde_json::from_str(&o).ok()),
                ..Identity::default()
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids.is_empty() || ids.iter().any(|i| crate::accounts::allowed(auth, i)))
}

/// Signs out everyone with a live way in whom `auth.allow` no longer lets in: their handles, and the computers whose
/// tunnels must close. Nothing to do when the list is empty (everyone's let in). People with no identity (made by the
/// dev sign-in) are left alone.
pub fn sweep(db: &Db, auth: &AuthConfig, now: i64) -> Result<(Vec<String>, Vec<String>)> {
    let a = &auth.allow;
    if a.emails.is_empty() && a.domains.is_empty() && a.github_orgs.is_empty() && a.accounts.is_empty() && a.teams.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    db.tx(|tx| {
        let live: Vec<(String, String)> = tx
            .prepare(
                "SELECT u.id, u.handle FROM users u WHERE u.disabled = 0 AND (
                   EXISTS (SELECT 1 FROM sessions s WHERE s.user_id = u.id)
                   OR EXISTS (SELECT 1 FROM devices d WHERE d.user_id = u.id AND d.revoked_at IS NULL)
                   OR EXISTS (SELECT 1 FROM api_keys k WHERE k.user_id = u.id AND k.revoked_at IS NULL))",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let (mut gone, mut computers) = (Vec::new(), Vec::new());
        for (id, handle) in live {
            if !still_allowed(tx, auth, &id)? {
                computers.extend(sign_out_in(tx, &id, "allow-list", now)?.computers);
                gone.push(handle);
            }
        }
        Ok((gone, computers))
    })
}

#[cfg(test)]
#[path = "offboard_tests.rs"]
mod tests;
