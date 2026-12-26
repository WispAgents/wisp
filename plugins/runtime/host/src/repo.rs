//! The store side of wisp.runtime: reads run on the blocking pool (`read_async`), writes are closures on
//! the writer thread, one transaction each, every row recorded in the change feed. Nothing here blocks an
//! async worker.

use serde_json::Value;
use wisp_runtime_api::model::{QueueItem, Session, Step, Summary, Turn};
use wisp_store::{Cond, Query, Store, Writer};

use crate::error::{Result, RuntimeError};
use crate::rows;

/// Reads a whole task: its row and its queue.
pub fn load_session(r: &wisp_store::Reader<'_>, id: &str) -> wisp_store::Result<Option<Session>> {
    let Some(row) = r.get("session", id)? else {
        return Ok(None);
    };
    let queue = r.query("queue_item", &Query::new().eq("session_id", id).asc("pos"))?.iter().filter_map(rows::queue_of).collect();
    Ok(rows::session_of(row, queue).ok())
}

/// Writes a task's row (with its list row) and its queue, in the writer's transaction.
pub fn save_session(w: &mut Writer<'_>, s: &Session, summary: &Summary, hide: Option<&serde_json::Value>) -> Result<()> {
    w.upsert("session", rows::session_row(s, summary, hide)?)?;
    save_queue(w, s)
}

/// The queue table as the task's queue: items gone are deleted, the rest upserted in order. Untouched
/// rows still write (their `pos` may be the same): the queue is short, a handful of rows at most.
pub fn save_queue(w: &mut Writer<'_>, s: &Session) -> Result<()> {
    let id = s.id.as_str();
    let had = w.query("queue_item", &Query::new().select(&["id", "pos", "body"]).eq("session_id", id))?;
    for row in &had {
        let rid = row.get("id").and_then(Value::as_str).unwrap_or_default();
        if !s.queue.iter().any(|q| q.id == rid) {
            w.del("queue_item", rid)?;
        }
    }
    for (pos, q) in s.queue.iter().enumerate() {
        let row = rows::queue_row(id, pos, q)?;
        let same = had.iter().any(|h| h.get("id") == row.get("id") && h.get("pos") == row.get("pos") && h.get("body") == row.get("body"));
        if !same {
            w.upsert("queue_item", row)?;
        }
    }
    Ok(())
}

/// A turn's row, written with where its prose quotes a value its task read (`known`; `None`: unread, ADR-0050).
pub fn save_turn(w: &mut Writer<'_>, t: &Turn, known: Option<&[String]>) -> Result<()> {
    w.upsert("turn", rows::turn_row(t, known)?)?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Repo {
    pub store: Store,
}

impl Repo {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    pub async fn session(&self, id: &str) -> Result<Session> {
        let key = id.to_owned();
        self.store.read_async(move |r| load_session(r, &key)).await?.ok_or_else(|| RuntimeError::NoTask(id.to_owned()))
    }

    /// The task's turns, newest last: `limit` of them before index `before` (all when not given).
    pub async fn turns(&self, id: &str, before: Option<u32>, limit: Option<u32>) -> Result<Vec<Turn>> {
        let mut q = Query::new().eq("session_id", id).desc("idx");
        if let Some(b) = before {
            q = q.cond("idx", Cond::Lt(b.into()));
        }
        if let Some(n) = limit {
            q = q.limit(n.into());
        }
        let rows = self.store.read_async(move |r| r.query("turn", &q)).await?;
        let mut turns = rows.iter().map(rows::turn_of).collect::<Result<Vec<_>>>()?;
        turns.reverse();
        Ok(turns)
    }

    /// The turns rewinds took out of the task (ADR-0256), oldest first; `batch`: only that rewind's.
    pub async fn removed_turns(&self, id: &str, batch: Option<i64>) -> Result<Vec<Turn>> {
        let mut q = Query::new().eq("session_id", id).asc("started_at");
        if let Some(b) = batch {
            q = q.eq("batch", b);
        }
        let rows = self.store.read_async(move |r| r.query("removed_turn", &q)).await?;
        rows.iter().map(rows::turn_of).collect()
    }

    /// Every turn that started at or after `from` (Settings → Usage), those a rewind took out too: they were paid for.
    pub async fn turns_since(&self, from: i64) -> Result<Vec<Turn>> {
        let q = Query::new().cond("started_at", Cond::Gte(from.into()));
        let rows = self
            .store
            .read_async(move |r| {
                let mut rows = r.query("turn", &q)?;
                rows.extend(r.query("removed_turn", &q)?);
                Ok(rows)
            })
            .await?;
        rows.iter().map(rows::turn_of).collect()
    }

    /// One turn by id.
    pub async fn turn(&self, id: &str) -> Result<Turn> {
        let key = id.to_owned();
        let row = self.store.read_async(move |r| r.get("turn", key.as_str())).await?;
        row.as_ref().map(rows::turn_of).transpose()?.ok_or_else(|| RuntimeError::NoTurn(id.to_owned()))
    }

    /// A turn's steps after `since` (its per-session seq), oldest first.
    pub async fn steps(&self, turn: &str, since: Option<u64>) -> Result<Vec<Step>> {
        let mut q = Query::new().eq("turn_id", turn).asc("seq");
        if let Some(s) = since {
            q = q.cond("seq", Cond::Gt(s.into()));
        }
        let rows = self.store.read_async(move |r| r.query("event", &q)).await?;
        Ok(rows.iter().filter_map(rows::step_of).collect())
    }

    /// The next free seq of a task's event log.
    pub async fn next_seq(&self, session: &str) -> Result<u64> {
        let q = Query::new().select(&["seq"]).eq("session_id", session).desc("seq").limit(1);
        let rows = self.store.read_async(move |r| r.query("event", &q)).await?;
        Ok(rows.first().and_then(|r| r.get("seq")).and_then(Value::as_u64).map_or(1, |s| s + 1))
    }

    /// Every list row, from the cached `summary` column only (a projection: one small JSON per task), read as the
    /// store's text and each summary parsed once from it (ADR-0084: the startup fills the list from this).
    pub async fn summaries(&self) -> Result<Vec<Summary>> {
        let q = Query::new().select(&["id", "summary"]).desc("updated_at");
        let text = self.store.read_async(move |r| r.query_json("session", &q)).await?;
        Ok(rows::summaries_of(&text)?)
    }

    /// Plugins' `ext` slots of every task, newest first, from one query (`runtime.slots`, `slots.rs`).
    pub async fn slots(&self, a: wisp_runtime_api::commands::SlotsArgs) -> Result<Vec<wisp_runtime_api::commands::TaskSlots>> {
        let q = Query::new().select(&["id", "body"]).desc("updated_at");
        if a.having.is_empty() {
            let text = self.store.read_async(move |r| r.query_json("session", &q)).await?;
            return Ok(crate::slots::of(&text, &a)?);
        }
        // only the bodies that name one of `having` leave SQLite: one LIKE read each (one read view), each task once
        let words = a.having.clone();
        let texts = self
            .store
            .read_async(move |r| {
                words
                    .iter()
                    .map(|w| r.query_json("session", &q.clone().cond("body", Cond::Like(format!("%\"{}\"%", like_escape(w))))))
                    .collect::<wisp_store::Result<Vec<String>>>()
            })
            .await?;
        let mut out: Vec<wisp_runtime_api::commands::TaskSlots> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for text in &texts {
            out.extend(crate::slots::of(text, &a)?.into_iter().filter(|t| seen.insert(t.id.clone())));
        }
        Ok(out)
    }

    /// Every task (no queue), newest first: for history queries, which read each task's spec.
    pub async fn sessions(&self) -> Result<Vec<Session>> {
        let q = Query::new().select(rows::SESSION_READ).desc("created_at");
        let text = self.store.read_async(move |r| r.query_json("session", &q)).await?;
        rows::sessions_of(&text)
    }

    /// The tasks whose stored body names `needle` (an outside session's id): only those bodies are parsed (perf audit
    /// 2026-11-19 #4, `readopt`: every task was decoded to find one).
    pub async fn sessions_naming(&self, needle: &str) -> Result<Vec<Session>> {
        let q = Query::new().select(rows::SESSION_READ).cond("body", Cond::Like(format!("%{}%", like_escape(needle))));
        let text = self.store.read_async(move |r| r.query_json("session", &q)).await?;
        rows::sessions_of(&text)
    }

    /// Ids of tasks whose last turn was running when wisp stopped (crash or restart).
    pub async fn running_turns(&self) -> Result<Vec<Turn>> {
        let q = Query::new().eq("status", "running");
        let rows = self.store.read_async(move |r| r.query("turn", &q)).await?;
        rows.iter().map(rows::turn_of).collect()
    }

    pub async fn queue_of(&self, id: &str) -> Result<Vec<QueueItem>> {
        Ok(self.session(id).await?.queue)
    }
}

/// `s` as a LIKE pattern's literal text (`%`, `_` and the escape matched as themselves are rare in ids; they are
/// dropped to `_`, one character, so the pattern only ever widens and the caller's exact check decides).
fn like_escape(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '%' | '_' | '\\') { '_' } else { c }).collect()
}
