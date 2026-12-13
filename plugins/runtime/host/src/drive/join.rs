//! ADR-0217: a follow-up joins the turn under way. The runtime hands it to the drive (`Ctl::Join`), which writes it to
//! the CLI (its driver's answer to `ParserInput::Join`) and shows it in the turn. The CLI echoes what it takes (`HarnessEvent::UserMessage`):
//! before its result, it read the follow-up into that turn; after it, it runs it as its next turn on the same process,
//! which this turn carries on with (the first result is held, `Drive::held`). A follow-up the CLI never took goes back
//! to the front of the queue when the run lets go (`unjoin`, then `release_run`), so none is lost.

use std::time::Duration;

use wisp_proc::ChildHandle;
use wisp_runtime_api::harness::{ParserInput, RunDriver};
use wisp_runtime_api::model::{QueueItem, ToolKind};

use super::Drive;
use crate::runtime::Runtime;
use crate::sys::ProcSys;

/// How long a CLI that answered has to take a follow-up written to it before the turn ends with that answer.
pub(crate) const JOIN_WAIT: Duration = Duration::from_secs(10);

/// The step that shows the follow-up in the turn, where it joined.
const SHOWN: usize = 4000;

impl Runtime {
    /// Writes `item` to the turn's CLI. Taken: out of `joining`, into the turn's steps and `Drive::joined`. Not (the
    /// harness can't, or the write failed): it stays in `joining`, and the run's release queues it first.
    pub(super) async fn join_turn(&self, d: &mut Drive, handle: &ChildHandle, driver: &mut dyn RunDriver, sys: &ProcSys, item: QueueItem) {
        let out = self.feed(driver, ParserInput::Join(&item.text), sys).await;
        if out.writes.is_empty() {
            // it can't take it now (its turn is closing): it waits in `joining`, and the run's release queues it first
            return;
        }
        for w in out.writes {
            if let Err(err) = handle.write(w) {
                tracing::warn!(task = %d.sid, %err, "runtime: the follow-up didn't reach the CLI: it waits in the queue");
                return;
            }
        }
        if let Some(list) = self.joining.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(&d.sid) {
            list.retain(|q| q.id != item.id);
        }
        tracing::debug!(task = %d.sid, "runtime: a follow-up joined the running turn");
        // your words in the turn, as an answer to the agent's question is (every frontend draws it as yours); the list
        // row's live line stays what the agent does
        let label = format!("You added: {}", item.text.chars().take(SHOWN).collect::<String>());
        let live = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&d.sid).and_then(|l| l.label.clone());
        let step = self.append(d, crate::more::tool_row(ToolKind::Answer, label));
        if let Some(l) = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(&d.sid) {
            l.label = live;
        }
        d.pending.push(step);
        self.publish(d, true);
        d.joined.push(item);
    }

    /// The run lets go: follow-ups written to its CLI that it never took go back to `joining`, ahead of any sent
    /// after them, for `release_run` to queue first.
    pub(super) fn unjoin(&self, d: &mut Drive) {
        if d.joined.is_empty() {
            return;
        }
        let mut all = self.joining.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let list = all.entry(d.sid.clone()).or_default();
        list.splice(0..0, d.joined.drain(..));
    }
}

/// The CLI echoed a user line it took: the first follow-up written with that text is in (with no text, as agy's echo
/// is, the oldest one written). Once none is left, a result held for them is let go: the CLI is on its next turn with
/// them, and that turn's result ends this one.
pub(super) fn took(d: &mut Drive, text: &str) {
    let at = if text.trim().is_empty() {
        (!d.joined.is_empty()).then_some(0)
    } else {
        d.joined.iter().position(|q| q.text.trim() == text.trim())
    };
    let Some(at) = at else { return };
    d.joined.remove(at);
    if d.joined.is_empty() {
        d.held = None;
    }
}
