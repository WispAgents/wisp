//! `runtime.retitle`: a new title for a task, written by its own harness from what it asked and answered (the head's
//! More → Regenerate title). The run is a quick one: plan mode, lean, in the temp folder (a title needs no repo, and
//! the task's folder may be gone), on the task's harness and model, which are known to work here.

use std::sync::Arc;

use wisp_runtime_api::commands::{QuickArgs, RunPick};
use wisp_runtime_core::land;

use crate::error::{Result, RuntimeError};
use crate::runtime::Runtime;

/// The newest asks read besides the first: enough to say what the task became, never a whole long task.
const LAST_ASKS: u32 = 7;
const RETITLE_TIMEOUT_MS: u64 = 60_000;
/// How a check-in the agent scheduled for itself (`resume_later`) starts.
const OWN_CHECK_IN: &str = crate::reads::OWN_CHECK_IN;

impl Runtime {
    /// Writes and applies the task's new title; it's the user's from then on (`titleAuto` off, as a rename).
    pub async fn retitle(self: &Arc<Self>, id: &str) -> Result<String> {
        let s = self.get(id).await?;
        let sid = s.id.0.clone();
        let mut turns = self.turns(&sid, Some(1), Some(1)).await?;
        turns.extend(self.turns(&sid, None, Some(LAST_ASKS)).await?.into_iter().filter(|t| t.idx > 0));
        // a check-in the agent scheduled for itself is wisp's words, not an ask: a CI wait named tasks "Merge PR #1393"
        let asks: Vec<_> = turns
            .into_iter()
            .filter(|t| t.by.as_deref() != Some("compact") && !t.prompt.trim().is_empty() && !t.prompt.starts_with(OWN_CHECK_IN))
            .map(|t| (t.prompt, t.presentation))
            .collect();
        if asks.is_empty() {
            return Err(RuntimeError::Conflict("this task has no ask to name it after yet".into()));
        }
        // its own harness when it's still here, else the cheapest one (`quick`'s default)
        let pick = self.harness(&s.agent).is_ok().then(|| RunPick {
            agent: Some(s.agent.clone()),
            model: Some(s.model.clone()).filter(|m| !m.is_empty()),
            effort: None,
        });
        let ask = |pick: Option<RunPick>| QuickArgs {
            prompt: land::retitle_prompt(&asks),
            cwd: std::env::temp_dir().to_string_lossy().into_owned(),
            pick,
            timeout_ms: Some(RETITLE_TIMEOUT_MS),
            json: false,
            run_id: None,
        };
        let title = |text: &str| land::retitle_answer(text);
        // the task's own harness first; when it can't (a model it no longer knows, signed out, an error said as its
        // answer), the cheapest one
        let first = match self.quick(ask(pick.clone())).await {
            Ok(a) => title(&a.text),
            Err(err) if pick.is_none() => return Err(err),
            Err(err) => {
                tracing::info!(%err, "the task's harness couldn't name it; asking the cheapest one");
                None
            }
        };
        let title = match first {
            Some(t) => Some(t),
            None if pick.is_some() => title(&self.quick(ask(None)).await?.text),
            None => None,
        }
        .ok_or_else(|| RuntimeError::Conflict("the harness answered with no title; try again".into()))?;
        self.rename(&sid, &title).await?;
        Ok(title)
    }
}
