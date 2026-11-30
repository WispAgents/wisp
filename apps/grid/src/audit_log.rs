//! The grid's audit log, read (ADR-0153): every `audit` row the grid writes (sign-ins, sign-ups refused, keys, devices,
//! invites, roles, a team's SSO and SCIM, offboarding…), for the grid's admins (all of it) and a team's owners and
//! admins (their team's), from the API, `wisp-grid audit`, `wisp cloud audit` and `wisp team audit`.
//!
//! - **Newest first**, a page at a time (`before=<id>`), or **oldest first after a cursor** (`after=<id>`): how a log
//!   shipper (Splunk, Datadog, Vector, an Okta-style poller) follows it without missing or repeating a line. A row is
//!   only ever read once its transaction committed, so a change that rolled back is never reported.
//! - Filters: `since` / `until` (ms or `7d`, `12h`, `30m`), `action` (a prefix: `team.`), `user` (a handle).
//! - Each entry: `id`, `at` (RFC 3339), `action`, `actor` (a handle, or null for the grid or an identity provider),
//!   `meta` (ids and names only: never a secret, a token or an address's password).
//! - Kept `audit.keepDays` days (365 unless grid.json says), pruned hourly with the offboarding sweep.
use rusqlite::params_from_iter;
use serde_json::{Value, json};

use crate::db::Db;
use crate::error::{Result, bad};

/// The most one page holds.
pub const MAX_LIMIT: i64 = 1000;
/// How long rows are kept unless grid.json's `audit.keepDays` says.
pub const KEEP_DAYS: i64 = 365;

/// What to read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub since: Option<i64>,
    pub until: Option<i64>,
    /// an action, or a prefix of one ending in `.` (`team.`)
    pub action: Option<String>,
    /// the actor's handle
    pub user: Option<String>,
    /// a team: rows whose `meta.team` is its slug or id
    pub team: Option<(String, String)>,
    /// newest first, older than this id
    pub before: Option<i64>,
    /// oldest first, newer than this id (a follower's cursor)
    pub after: Option<i64>,
    pub limit: i64,
}

/// `7d`, `12h`, `30m`, or ms since the epoch: the instant it names, from `now`.
pub fn when(s: &str, now: i64) -> Result<i64> {
    let s = s.trim();
    if let Ok(ms) = s.parse::<i64>() {
        return Ok(ms);
    }
    let (n, unit) = s.split_at(s.len().saturating_sub(1));
    let n: i64 = n.parse().map_err(|_| bad(format!("{s}: a number of days, hours or minutes (7d, 12h, 30m), or ms since 1970"), 400))?;
    let ms = match unit {
        "d" => 86_400_000,
        "h" => 3_600_000,
        "m" => 60_000,
        _ => return Err(bad(format!("{s}: 7d, 12h or 30m"), 400)),
    };
    Ok(now - n.saturating_mul(ms))
}

impl Query {
    /// From a request's query string (`since`, `until`, `action`, `user`, `before`, `after`, `limit`).
    pub fn of(get: impl Fn(&str) -> Option<String>, now: i64) -> Result<Self> {
        let num = |k: &str| get(k).map(|v| v.parse::<i64>().map_err(|_| bad(format!("{k}: a number"), 400))).transpose();
        Ok(Self {
            since: get("since").map(|v| when(&v, now)).transpose()?,
            until: get("until").map(|v| when(&v, now)).transpose()?,
            action: get("action").filter(|a| !a.is_empty()),
            user: get("user").filter(|u| !u.is_empty()),
            team: None,
            before: num("before")?,
            after: num("after")?,
            limit: num("limit")?.unwrap_or(100).clamp(1, MAX_LIMIT),
        })
    }
}

/// The rows `q` asks for.
pub fn read(db: &Db, q: &Query) -> Result<Vec<Value>> {
    let mut wher: Vec<String> = Vec::new();
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    // a value bound as the next numbered parameter: its placeholder
    let mut p = |v: rusqlite::types::Value| {
        args.push(v);
        format!("?{}", args.len())
    };
    if let Some(s) = q.since {
        wher.push(format!("a.at >= {}", p(s.into())));
    }
    if let Some(u) = q.until {
        wher.push(format!("a.at < {}", p(u.into())));
    }
    match &q.action {
        Some(act) if act.ends_with('.') => {
            let x = p(act.clone().into());
            wher.push(format!("substr(a.action, 1, length({x})) = {x}"));
        }
        Some(act) => wher.push(format!("a.action = {}", p(act.clone().into()))),
        None => {}
    }
    if let Some(h) = &q.user {
        wher.push(format!("u.handle = {}", p(h.clone().into())));
    }
    if let Some((slug, id)) = &q.team {
        let (a, b) = (p(slug.clone().into()), p(id.clone().into()));
        wher.push(format!("json_extract(a.meta, '$.team') IN ({a}, {b})"));
    }
    if let Some(b) = q.before {
        wher.push(format!("a.id < {}", p(b.into())));
    }
    if let Some(a) = q.after {
        wher.push(format!("a.id > {}", p(a.into())));
    }
    let order = if q.after.is_some() { "ASC" } else { "DESC" };
    let sql = format!(
        "SELECT a.id, a.at, a.action, u.handle, a.meta FROM audit a LEFT JOIN users u ON u.id = a.user_id {} ORDER BY a.id {order} LIMIT {}",
        if wher.is_empty() { String::new() } else { format!("WHERE {}", wher.join(" AND ")) },
        q.limit.clamp(1, MAX_LIMIT)
    );
    db.with(|c| {
        c.prepare(&sql)?
            .query_map(params_from_iter(args.iter()), |r| {
                let meta: Option<String> = r.get(4)?;
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "at": crate::mail::iso_of(r.get(1)?),
                    "action": r.get::<_, String>(2)?,
                    "actor": r.get::<_, Option<String>>(3)?,
                    "meta": meta.and_then(|m| serde_json::from_str::<Value>(&m).ok()).unwrap_or(Value::Null),
                }))
            })?
            .collect()
    })
}

/// Rows as JSON Lines, for a file or a log shipper.
pub fn jsonl(rows: &[Value]) -> String {
    use std::fmt::Write as _;
    rows.iter().fold(String::new(), |mut out, r| {
        let _ = writeln!(out, "{r}");
        out
    })
}

/// Rows older than `keep_days` deleted: how many.
pub fn prune(db: &Db, keep_days: i64, now: i64) -> Result<usize> {
    let cut = now - keep_days.max(1).saturating_mul(86_400_000);
    db.with(|c| c.execute("DELETE FROM audit WHERE at < ?1", [cut]))
}

#[cfg(test)]
#[path = "audit_log_tests.rs"]
mod tests;
