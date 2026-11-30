//! The grid's admins (grid.json `auth.admins`) offboarding people from wisp or a script (ADR-0152, `offboard.rs`):
//!
//! | route | what |
//! |---|---|
//! | `GET /api/admin/users` | everyone: handle, address, ways in, live sessions and devices, off or not, managed by a team |
//! | `POST /api/admin/users/<handle>/disable` | turned off, signed out everywhere, its box stopped |
//! | `POST /api/admin/users/<handle>/enable` | back on (they sign in again) |
//! | `POST /api/admin/users/<handle>/signout` | signed out everywhere, still on |
//! | `GET /api/admin/audit` | the grid's audit log (`audit_log.rs`, ADR-0153) |
//! | `GET /api/teams/<t>/audit` | a team's own lines, for its owners and admins |
//!
//! An admin is named in `auth.admins` by handle (`ada`) or by a way in (`github:ada`, `oidc:corp:<subject>`), and asks
//! with a person's credential (a session or a device: `trust` `GridTeams`), never a box's or a key's.
use http::{HeaderMap, Method};
use rusqlite::params;
use serde_json::json;

use super::{Grid, Who, no, query};
use crate::boxhost::BoxHost as _;
use crate::error::{Result, bad};
use crate::http::{Resp, json};
use crate::rows::UserRow;
use crate::trust::{Reach, may};

impl Grid {
    /// Whether `u` is one of grid.json's `auth.admins`.
    pub(super) fn is_admin(&self, u: &UserRow) -> Result<bool> {
        let admins: Vec<String> = self.signin.live().cfg.admins.iter().map(|a| a.trim().to_lowercase()).collect();
        if admins.is_empty() {
            return Ok(false);
        }
        if admins.contains(&u.handle.to_lowercase()) {
            return Ok(true);
        }
        let ways: Vec<(String, String, Option<String>)> = self.db.with(|c| {
            c.prepare("SELECT provider, subject, login FROM identities WHERE user_id = ?1")?
                .query_map(params![u.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect()
        })?;
        Ok(ways.iter().any(|(p, s, l)| {
            admins.contains(&format!("{p}:{s}").to_lowercase())
                || l.as_ref().is_some_and(|l| admins.contains(&format!("{p}:{l}").to_lowercase()))
        }))
    }

    /// `/api/admin/users…`
    pub(super) async fn admin_route(&self, method: &Method, parts: &[&str], _h: &HeaderMap, who: &Who) -> Result<Resp> {
        let c = who.credential().ok_or_else(|| bad("Sign in first.", 401))?;
        if let Some(r) = no(&may(c, Reach::GridTeams)) {
            return Ok(r);
        }
        let me = who.user().ok_or_else(|| bad("Sign in first.", 401))?;
        if !self.is_admin(me)? {
            return Err(bad("Only the grid's admins (grid.json auth.admins) do that.", 403));
        }
        let now = self.clock.now_ms();
        let by = format!("admin:{}", me.handle);
        match (method.as_str(), parts) {
            ("GET", ["api", "admin", "users"]) => Ok(json(200, &json!({ "users": crate::offboard::list(&self.db)? }))),
            ("POST", ["api", "admin", "users", handle, op @ ("disable" | "enable" | "signout")]) => {
                if *handle == me.handle && *op == "disable" {
                    return Err(bad("Turn yourself off from the server (wisp-grid user disable), not from here.", 409));
                }
                let out = match *op {
                    "enable" => {
                        crate::offboard::enable(&self.db, handle, &by, now)?;
                        None
                    }
                    "disable" => Some(crate::offboard::disable(&self.db, handle, &by, now)?),
                    _ => Some(crate::offboard::sign_out(&self.db, handle, &by, now)?),
                };
                if let Some((id, o)) = &out {
                    for c in &o.computers {
                        self.tunnels.close(c);
                    }
                    if *op == "disable"
                        && let Err(e) = self.boxes.stop(id, "turned off by the grid's admin").await
                    {
                        tracing::warn!("grid: stopping a box an admin turned off: {e}");
                    }
                }
                let o = out.map(|(_, o)| o).unwrap_or_default();
                Ok(json(200, &json!({ "handle": handle, "done": op, "sessions": o.sessions, "devices": o.devices, "keys": o.keys })))
            }
            _ => Ok(json(404, &json!({ "error": "not found" }))),
        }
    }

    /// The audit log: the grid's (an admin), or team `team`'s (its owners and admins). `format=jsonl` for a file or a log
    /// shipper; `after=<id>` follows it oldest first.
    pub(super) fn audit_route(&self, team: Option<&str>, q: &str, who: &Who) -> Result<Resp> {
        let c = who.credential().ok_or_else(|| bad("Sign in first.", 401))?;
        if let Some(r) = no(&may(c, Reach::GridTeams)) {
            return Ok(r);
        }
        let me = who.user().ok_or_else(|| bad("Sign in first.", 401))?;
        let mut ask = crate::audit_log::Query::of(|k| query(q, k), self.clock.now_ms())?;
        match team {
            None if !self.is_admin(me)? => return Err(bad("Only the grid's admins (grid.json auth.admins) read its audit log.", 403)),
            None => {}
            Some(slug) => {
                if !self.teams.role(&me.id, slug)?.is_some_and(crate::teams::Role::manages) {
                    return Err(bad(format!("Only an owner or admin of {slug} reads its audit log."), 403));
                }
                ask.team = Some((slug.to_owned(), self.teams.team_id(slug)?));
            }
        }
        let rows = crate::audit_log::read(&self.db, &ask)?;
        if query(q, "format").as_deref() == Some("jsonl") {
            return Ok(crate::http::respond(200, "application/x-ndjson", crate::http::full(crate::audit_log::jsonl(&rows)), &[]));
        }
        let next = rows.last().and_then(|r| r["id"].as_i64());
        Ok(json(200, &json!({ "entries": rows, "next": next })))
    }

    /// `GET /_grid/health`: 200 `{ok, version}` while grid.db answers, 503 when it doesn't.
    pub(super) fn health(&self) -> Resp {
        let db = self.db.with(|c| c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0))).is_ok();
        let v = json!({ "ok": db, "version": env!("CARGO_PKG_VERSION"), "db": db });
        json(if db { 200 } else { 503 }, &v)
    }
}
