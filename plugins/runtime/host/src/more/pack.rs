//! A whole task packed to go to another wisp, and unpacked there under its own id (ADR-0203): a sandbox task kept here
//! when its sandbox goes, then sent into a new sandbox when a follow-up reopens it. The harness's own conversation log
//! goes along (the plugin layer reads and restores it through `harness.sessions@1`); this is the store side.

use std::sync::Arc;

use serde_json::{Value, json};
use wisp_runtime_api::commands::{TaskPack, UnpackArgs};
use wisp_runtime_api::model::{SessionState, Turn, TurnStatus};
use wisp_store::Query;

use crate::error::{Result, RuntimeError};
use crate::runtime::Runtime;

/// The slots a task never takes to another wisp: its worktree there (the folder was the other computer's), the open
/// question's live parts and its runs' marks.
const LEFT_BEHIND: [&str; 1] = ["wisp.worktrees"];
/// Runtime's own marks that belong to a run on the computer it left (`SLOT` keys).
const RUN_MARKS: [&str; 6] = ["blocked", "grants", "approval", "terminal", "away", "machine"];

/// `t` ran where its conversation stayed: the next run is told it.
fn ran_elsewhere(t: &mut Turn, moved: &str) {
    t.resume_id = None;
    let slot = t.ext.entry(super::SLOT.to_owned()).or_insert_with(|| json!({}));
    if let Some(m) = slot.as_object_mut() {
        m.insert("moved".into(), Value::String(moved.to_owned()));
    }
}

impl Runtime {
    /// `runtime.pack`: the task, its turns and its event log, oldest first (no conversation log: the plugin adds it).
    pub async fn pack_task(&self, id: &str) -> Result<TaskPack> {
        let session = self.repo.session(id).await?;
        let mut turns = self.repo.turns(id, None, None).await?;
        turns.sort_by_key(|t| t.idx);
        let key = id.to_owned();
        let rows = self.repo.store.read_async(move |r| r.query("event", &Query::new().eq("session_id", key.as_str()).asc("seq"))).await?;
        let events = rows
            .into_iter()
            .map(|mut r| {
                // the store numbers its own rows: the far side gives each a new one
                r.remove("id");
                Value::Object(r)
            })
            .collect();
        let key = id.to_owned();
        let removed = self
            .repo
            .store
            .read_async(move |r| r.query("removed_turn", &Query::new().eq("session_id", key.as_str()).asc("started_at")))
            .await?;
        Ok(TaskPack { session, turns, events, conversation: None, removed: removed.into_iter().map(Value::Object).collect() })
    }

    /// `runtime.unpack`: `a.pack` written here as the task it is (same id, turns, events and queue), replacing one
    /// already here whole. `resumes`: the harness took its conversation back; else the resume id goes and every turn
    /// is marked as having run elsewhere (`moved`), so the next run opens with the hand-off note.
    pub async fn unpack_task(self: &Arc<Self>, a: UnpackArgs, resumes: bool) -> Result<String> {
        let UnpackArgs { pack, cwd, ext, restore, moved_from } = a;
        let TaskPack { session: mut s, turns, events, removed, .. } = pack;
        if s.id.as_str().is_empty() {
            return Err(RuntimeError::Invalid("a packed task has its id".into()));
        }
        let id = s.id.clone();
        if let Some(c) = cwd.filter(|c| !c.trim().is_empty()) {
            s.cwd = c;
        }
        for k in LEFT_BEHIND {
            s.ext.remove(k);
        }
        if let Some(Value::Object(m)) = s.ext.get_mut(super::SLOT) {
            for k in RUN_MARKS {
                m.remove(k);
            }
        }
        for (k, v) in ext {
            if v.is_null() {
                s.ext.remove(&k);
            } else {
                s.ext.insert(k, v);
            }
        }
        // nothing runs here yet: a task packed mid-run comes in for review, its open turn ended as stopped
        if s.state == SessionState::Running {
            s.state = SessionState::Review;
        }
        let moved = if moved_from.trim().is_empty() { "another computer".to_owned() } else { moved_from };
        let mark = restore && !resumes;
        if mark {
            s.resume_id = None;
            super::rewind::left_conversation(&mut s);
        }
        let turns: Vec<_> = turns
            .into_iter()
            .map(|mut t| {
                t.session_id = id.clone();
                if t.status == TurnStatus::Running {
                    t.status = TurnStatus::Stopped;
                }
                if mark {
                    ran_elsewhere(&mut t, &moved);
                }
                t
            })
            .collect();
        let removed = removed
            .into_iter()
            .filter_map(|r| {
                let Value::Object(mut row) = r else { return None };
                let mut t = crate::rows::turn_of(&row).ok()?;
                t.session_id = id.clone();
                if mark {
                    ran_elsewhere(&mut t, &moved);
                }
                row.insert("session_id".into(), Value::String(id.0.clone()));
                row.insert("body".into(), json!(t));
                Some(row)
            })
            .collect::<Vec<wisp_store::Row>>();
        let rows: Vec<wisp_store::Row> = events
            .into_iter()
            .filter_map(|e| match e {
                Value::Object(mut m) => {
                    m.remove("id");
                    m.insert("session_id".into(), Value::String(id.0.clone()));
                    Some(m)
                }
                _ => None,
            })
            .collect();
        // one already here (kept before, or the same pack again) goes whole first: its turns, events and queue with it
        let gone = id.0.clone();
        self.repo.store.write(move |w| w.del("session", gone.as_str()).map(drop)).await?;
        self.lock_list().remove(id.as_str());
        let summary = self
            .persist_with(&mut s, turns, move |w| {
                if !rows.is_empty() {
                    w.append("event", rows)?;
                }
                for row in removed {
                    w.upsert("removed_turn", row)?;
                }
                Ok(())
            })
            .await?;
        self.host.emit(crate::host::Emitted::Created(wisp_runtime_api::events::SessionCreated { session: (*summary).clone() }));
        Ok(id.0)
    }
}
