//! What side discussions proposed to their main task (ADR-0123) and the user hasn't answered yet. A side discussion
//! writes its files itself now (ADR-0239), so none is added: these are the ones waiting from before, on the MAIN task
//! (`ext["wisp.runtime"].proposals`). The user applies one (written only while the file still reads as it did, never in
//! part) or discards it; an applied one is told to the main task's agent before its next turn.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::model::{Session, ToolKind};

use super::{slot, tool_row, with_slot};
use crate::error::{Result, RuntimeError};
use crate::runtime::Runtime;

/// The main task's pending proposals.
const PROPOSALS: &str = "proposals";
/// The proposals the user applied since the main task's last turn: its agent hears them first (`take_applied`).
const APPLIED: &str = "sideApplied";

/// One proposed write, as the main task keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Proposal {
    pub id: String,
    /// the side discussion it came from
    pub side: String,
    pub side_title: String,
    /// as the page names it: under the main task's folder, else as it is
    pub path: String,
    /// where it is written
    pub file: String,
    /// the file as it read when it was proposed (None: there was none)
    pub before: Option<String>,
    pub after: String,
    pub at: i64,
}

fn proposals(s: &Session) -> Vec<Proposal> {
    slot(s)
        .and_then(|m| m.get(PROPOSALS))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|p| serde_json::from_value(p.clone()).ok()).collect())
        .unwrap_or_default()
}

fn set_proposals(s: &mut Session, list: &[Proposal]) {
    with_slot(&mut s.ext, |m| if list.is_empty() { m.remove(PROPOSALS) } else { m.insert(PROPOSALS.into(), json!(list)) });
}

/// What the main task's agent hears first on its next turn about the proposals the user applied (taken off the task).
pub(crate) fn take_applied(s: &mut Session) -> Option<String> {
    let list = with_slot(&mut s.ext, |m| m.remove(APPLIED))?;
    let lines: Vec<String> = list
        .as_array()?
        .iter()
        .map(|a| {
            format!(
                "- `{}`, from the side discussion “{}”",
                a.get("path").and_then(Value::as_str).unwrap_or_default(),
                a.get("sideTitle").and_then(Value::as_str).unwrap_or_default()
            )
        })
        .collect();
    (!lines.is_empty()).then(|| {
        format!(
            "(wisp: since your last turn the user applied a change a side discussion proposed to these files; they read as changed now, so read them again before you edit them:\n{})\n\n",
            lines.join("\n")
        )
    })
}

impl Runtime {
    /// `runtime.proposal.apply`: the proposal written in the main task's folder, only while the file reads as it did
    /// when it was proposed (else a Conflict, nothing written); then it goes, and the main task's agent hears of it.
    pub async fn apply_proposal(self: &Arc<Self>, id: &SessionId, proposal: &str) -> Result<Value> {
        let p = {
            let _g = self.task_lock(id.as_str()).await;
            let mut s = self.repo.session(id.as_str()).await?;
            let mut list = proposals(&s);
            let Some(at) = list.iter().position(|p| p.id == proposal) else {
                return Err(RuntimeError::NoTurn("That proposal isn't on this task any more.".into()));
            };
            let p = list[at].clone();
            let now = tokio::fs::read_to_string(&p.file).await.ok();
            if now != p.before {
                return Err(RuntimeError::Conflict(format!(
                    "{} changed since the side discussion proposed this, so nothing was written. Discard it, or ask the side discussion again.",
                    p.path
                )));
            }
            if let Some(dir) = Path::new(&p.file).parent() {
                tokio::fs::create_dir_all(dir).await.map_err(|e| RuntimeError::Conflict(format!("Couldn't write {}: {e}", p.path)))?;
            }
            tokio::fs::write(&p.file, &p.after).await.map_err(|e| RuntimeError::Conflict(format!("Couldn't write {}: {e}", p.path)))?;
            list.remove(at);
            set_proposals(&mut s, &list);
            with_slot(&mut s.ext, |m| super::push(m, APPLIED, json!({ "path": p.path, "side": p.side, "sideTitle": p.side_title })));
            self.persist(&mut s, Vec::new()).await?;
            p
        };
        self.side_note(&p.side, &format!("Applied on the main task: {}", p.path)).await;
        Ok(json!({ "applied": p.path }))
    }

    /// `runtime.proposal.discard`: the proposal goes, nothing written; its side discussion says so.
    pub async fn discard_proposal(self: &Arc<Self>, id: &SessionId, proposal: &str) -> Result<Value> {
        let p = {
            let _g = self.task_lock(id.as_str()).await;
            let mut s = self.repo.session(id.as_str()).await?;
            let mut list = proposals(&s);
            let Some(at) = list.iter().position(|p| p.id == proposal) else {
                return Err(RuntimeError::NoTurn("That proposal isn't on this task any more.".into()));
            };
            let p = list.remove(at);
            set_proposals(&mut s, &list);
            self.persist(&mut s, Vec::new()).await?;
            p
        };
        self.side_note(&p.side, &format!("Discarded on the main task: {}", p.path)).await;
        Ok(json!({ "discarded": p.path }))
    }

    /// A row on the side discussion's last turn (it may be gone: nothing then).
    async fn side_note(self: &Arc<Self>, side: &str, text: &str) {
        if let Ok(Some(t)) = self.last_turn(side).await
            && let Err(err) = self.add_row(side, t.id.as_str(), tool_row(ToolKind::Answer, text.to_owned())).await
        {
            tracing::warn!(task = side, %err, "runtime: a side discussion's proposal note");
        }
    }
}
