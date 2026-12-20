//! `runtime.retitle`: a new title for a task, written by its own harness from what it asked and answered (the head's
//! More → Regenerate title). The run is a quick one: plan mode, lean, in the temp folder (a title needs no repo, and
//! the task's folder may be gone), on the task's harness and model, which are known to work here.
//! A new task is named the same way, from its prompt, while its first turn runs (ADR-0223, `runtime.nameTasks`).

use std::sync::Arc;

use wisp_runtime_api::commands::{QuickArgs, RunPick, StartArgs};
use wisp_runtime_api::model::{Presentation, Session};
use wisp_runtime_core::{land, prompt::mentions};

use crate::error::{Result, RuntimeError};
use crate::runtime::Runtime;

/// The newest asks read besides the first: enough to say what the task became, never a whole long task.
const LAST_ASKS: u32 = 7;
const RETITLE_TIMEOUT_MS: u64 = 60_000;
/// How a check-in the agent scheduled for itself (`resume_later`) starts.
const OWN_CHECK_IN: &str = crate::reads::OWN_CHECK_IN;

/// New tasks are named by a short run as they start (on by default).
pub(crate) const NAME_TASKS: &str = "runtime.nameTasks";

impl Runtime {
    /// A new task still bearing its prompt's first line gets a written title while its first turn runs. Nothing waits
    /// on it, and when it can't be written the first answer's topic names the task, as with the setting off. Not for a
    /// subagent (its lead reads it, not the list) nor Compare's runs (one ask, one name).
    pub(crate) fn name_new(self: &Arc<Self>, s: &Session, a: &StartArgs) {
        let on = || self.host.setting(NAME_TASKS).and_then(|v| v.as_bool()).unwrap_or(true);
        if a.title.as_deref().is_some_and(|t| !t.trim().is_empty()) || s.parent_id.is_some() || !crate::finish::title_auto(s) || !on() {
            return;
        }
        let (rt, s) = (self.clone(), s.clone());
        let asks = vec![(mentions::plain_mentions(&a.prompt), None)];
        tokio::spawn(async move {
            let named = match rt.write_title(&s, &asks).await {
                Ok(title) => rt.apply_name(&s, title).await,
                Err(err) => Err(err),
            };
            if let Err(err) = named {
                tracing::info!(%err, task = %s.id.as_str(), "a new task wasn't named from its prompt");
            }
        });
    }

    /// The written name, unless something named the task meanwhile (a Rename, its first answer's topic). It stays from
    /// then on: the answer's topic doesn't change it a second time.
    async fn apply_name(self: &Arc<Self>, made: &Session, title: String) -> Result<()> {
        self.edit(made.id.as_str(), |s| {
            if s.title != made.title || !crate::finish::title_auto(s) {
                return Err(RuntimeError::Conflict("it was named meanwhile".into()));
            }
            crate::ops::set_title(s, title);
            Ok(())
        })
        .await
        .map(drop)
    }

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
        let title = self.write_title(&s, &asks).await?;
        self.rename(&sid, &title).await?;
        Ok(title)
    }

    /// A title for `s` from `asks`, written by a quick run.
    async fn write_title(self: &Arc<Self>, s: &Session, asks: &[(String, Option<Presentation>)]) -> Result<String> {
        // its own harness when it's still here, else the cheapest one (`quick`'s default)
        let pick = self.harness(&s.agent).is_ok().then(|| RunPick {
            agent: Some(s.agent.clone()),
            model: Some(s.model.clone()).filter(|m| !m.is_empty()),
            effort: None,
        });
        let ask = |pick: Option<RunPick>| QuickArgs {
            prompt: land::retitle_prompt(asks),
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
        match first {
            Some(t) => Some(t),
            None if pick.is_some() => title(&self.quick(ask(None)).await?.text),
            None => None,
        }
        .ok_or_else(|| RuntimeError::Conflict("the harness answered with no title; try again".into()))
    }
}
