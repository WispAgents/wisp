//! A team's SCIM groups (ADR-0152, `scim.rs`): their members, and the roles they give, recomputed as they change.
use rusqlite::{OptionalExtension, Transaction, params};

use super::{Effects, GroupRec, Page, Scim, group_row, not_found, sync};
use crate::error::{Result, bad};
use crate::scim_ops::{Filter, GroupChange};
use crate::team_sso::TeamSso;

impl Scim {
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
