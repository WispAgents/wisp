//! A side discussion's runs (v1 side.js, runner.js #startTurn): a task of its own about another (`sideOf`), working
//! in that main task's folder as it is now. Each run hears the side rules in its system prompt (v1 `sideNote`) and,
//! before each of the user's messages, where the main task stands now (v1 `sidePrompt`). Nothing of it goes into the
//! main task's conversation: it resumes its own (orch #5, tasks #6).
//!
//! It has the main task's access on every harness (audit user-side-full-access): the main task's mode, never below
//! Edits, and nothing it does waits on a card (`more/ask.rs`), until the user picks a mode for it: then that one is its
//! own, as any task's (ADR-0303). One about a task on another computer works in a checkout here. It is the user's own task: whatever one may do, it may
//! (ADR-0239), its writes to the files the main task changed included.

use wisp_runtime_api::harness::{HarnessInfo, HarnessRun};
use wisp_runtime_api::model::{Mode, Session};
use wisp_runtime_core::prompt::handoff::{PastTurn, Render};
use wisp_runtime_core::prompt::side::{MainTask, SideOf, away_prompt, side_note, side_prompt};

use crate::runtime::Runtime;

/// A side discussion's mode: the main task's, never below Edits (it used to fall back to Plan on a harness that can't
/// ask before a write, and to Edits on one that can, whatever the main task ran in).
pub(crate) fn side_mode(main: Mode) -> Mode {
    if main.rank() > Mode::Edits.rank() { main } else { Mode::Edits }
}

/// In `sideOf`: the user picked this discussion's mode, so it isn't the main task's.
pub(crate) const OWN_MODE: &str = "ownMode";
/// In runtime's slot: how a main task on another computer stood when the discussion began.
const STANDS: &str = "sideStands";

fn side_of(s: &Session) -> Option<&serde_json::Value> {
    s.ext.get("wisp.runtime").and_then(|o| o.get("sideOf"))
}

pub(crate) fn own_mode(s: &Session) -> bool {
    side_of(s).is_some_and(|o| o.get(OWN_MODE) == Some(&serde_json::Value::Bool(true)))
}

fn named(of: &serde_json::Value) -> SideOf<'_> {
    let at = |k: &str| of.get(k).and_then(serde_json::Value::as_str).unwrap_or_default();
    SideOf { id: at("id"), title: at("title"), on: at("on") }
}

impl Runtime {
    /// The side rules for the system prompt ('' for a task that isn't a side discussion).
    pub(crate) fn side_system(&self, s: &Session, info: &HarnessInfo) -> String {
        let Some(of) = side_of(s).map(named).filter(|o| !o.id.is_empty()) else { return String::new() };
        let tool = match (&info.ask_tool, self.host.agent_access()) {
            (Some(a), Some(_)) => {
                a.rsplit_once("ask_user").map_or_else(|| "wisp_session".to_owned(), |(pre, _)| format!("{pre}wisp_session"))
            }
            _ => String::new(),
        };
        side_note(of, &tool)
    }

    /// The run of a side discussion as it goes: in the main task's folder now (it may have moved to a worktree since),
    /// and the user's words after the main task's state. Its mode
    /// was set before the run was made (`start_turn`), so its MCP servers are the ones that mode gets.
    pub(crate) async fn side_discussion_run(&self, s: &Session, run: &mut HarnessRun, said: &str) {
        let Some(main_id) = crate::run::side_main(s) else { return };
        let main = self.repo.session(main_id).await.ok();
        if let Some(m) = &main
            && !m.cwd.is_empty()
        {
            run.cwd.clone_from(&m.cwd);
            run.dirs.clone_from(&m.dirs);
        }
        run.side = true;
        let render = |blocks: &[serde_json::Value], _t: &wisp_runtime_api::model::Turn| {
            wisp_runtime_core::blocks::blocks_to_markdown(
                blocks,
                &wisp_runtime_core::blocks::render::Context { changes: &[], approval: None, summary: None },
            )
        };
        let wrapped = match &main {
            Some(m) => {
                let mut turns = self.repo.turns(main_id, None, None).await.unwrap_or_default();
                turns.sort_by_key(|t| t.idx);
                let known = self.env_known(main_id).await.ok();
                let env: &[String] = known.as_ref().map_or(&[], |k| k.0.as_slice());
                let name = |id: &str| self.harness(id).map_or_else(|_| id.to_owned(), |h| h.info().name.clone());
                let past: Vec<PastTurn<'_>> = turns
                    .iter()
                    .map(|t| PastTurn { env, ..PastTurn::new(t, name(if t.agent.is_empty() { &m.agent } else { &t.agent })) })
                    .collect();
                side_prompt(Some(MainTask { title: &m.title, turns: &past }), said, self.now(), Render(&render))
            }
            None if side_of(s).is_some_and(|o| !named(o).on.is_empty()) => {
                let stands = s.ext.get("wisp.runtime").and_then(|o| o.get(STANDS)).and_then(serde_json::Value::as_str);
                away_prompt(side_of(s).map(named).unwrap_or_default(), stands.unwrap_or_default(), said)
            }
            None => side_prompt(None, said, self.now(), Render(&render)),
        };
        // the user's words were the run's prompt: the main task's state goes ahead of them
        if let Some(at) = run.prompt.rfind(said).filter(|_| !said.is_empty()) {
            run.prompt.replace_range(at..at + said.len(), &wrapped);
        } else {
            run.prompt = wrapped;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit user-side-full-access: a side runs at the main task's mode, never below Edits, Full auto when it is.
    #[test]
    fn a_side_runs_at_the_main_tasks_mode_never_below_edits() {
        assert_eq!(side_mode(Mode::Plan), Mode::Edits);
        assert_eq!(side_mode(Mode::Edits), Mode::Edits);
        assert_eq!(side_mode(Mode::Auto), Mode::Auto);
    }
}
