//! `wisp_message` (ADR-0184): an agent leaves a message for another task of this wisp. It lands there as a follow-up
//! through `runtime.followUp` (its hooks: budget, limits, a terminal task's CLI), sent `by: "task:<sender>"`, queued
//! behind the other task's run unless the agent asks to interrupt. The guards and the words are
//! `wisp_runtime_core::task_message`'s; this reads the two tasks and their recent turns for them.

use wisp_kernel::{Setup, WireError};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as c;
use wisp_runtime_api::model::Session;
use wisp_runtime_core::agent_task as words;
use wisp_runtime_core::task_message::{self as tm, Sender, Sent, Target};

use super::{Slot, rt};
use crate::calls::run;
use crate::runtime::Runtime;

/// The user's switch (off by default, D-0023).
pub(crate) const SETTING: &str = "runtime.taskMessages";
/// How many of the other task's newest turns are read for the pair's count (the cap is [`tm::PER_PAIR`] an hour).
const LOOK_BACK: u32 = 60;

pub(super) fn setup(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.command::<c::AgentMessage, _, _>(move |_ctx, call, a| {
        let slot = sl.clone();
        async move {
            let r = rt(&slot)?;
            // a capped task's set doesn't reach this command at all (capabilities.json `capped`); this is its words twice
            if words::cap_of(&call.caller().set).is_some() {
                return Ok(answer(Err(wisp_kernel::caps::capped_refusal("message another task"))));
            }
            let me = r.get(&a.session).await.map_err(WireError::from)?;
            // counted as every tool call is (`mcp_tool`, ADR-0159): no event of its own
            Ok(answer(r.agent_message(&me, &a).await))
        }
    });
}

fn answer(r: std::result::Result<String, String>) -> c::AgentText {
    match r {
        Ok(text) => c::AgentText { text: Some(text), error: None },
        Err(e) => c::AgentText { text: None, error: Some(e) },
    }
}

impl Runtime {
    /// `wisp_message`: the answer the sending agent reads, or its refusal.
    async fn agent_message(&self, me: &Session, a: &c::AgentMessageArgs) -> std::result::Result<String, String> {
        let on = self.host.setting(SETTING).and_then(|v| v.as_bool()).unwrap_or(false);
        if !on {
            return Err(tm::OFF.into());
        }
        let id = words::task_id(&a.task);
        if id.is_empty() {
            return Err("Name the task: wisp_message needs `task` (wisp_sessions lists them).".into());
        }
        // only this wisp's own tasks: one wisp is one owner's, so another person's task is never found here
        let x = self.get(id).await.map_err(|_| words::no_task(id))?;
        let name = words::name(&x.title, x.id.as_str());
        let mine: Vec<Option<String>> =
            self.repo.turns(me.id.as_str(), None, Some(8)).await.unwrap_or_default().into_iter().rev().map(|t| t.by).collect();
        let from = tm::by(me.id.as_str());
        let theirs = self.repo.turns(x.id.as_str(), None, Some(LOOK_BACK)).await.unwrap_or_default();
        let at: Vec<i64> = theirs
            .iter()
            .filter(|t| t.by.as_deref() == Some(from.as_str()))
            .map(|t| t.started_at)
            .chain(x.queue.iter().filter(|q| q.by.as_deref() == Some(from.as_str())).map(|q| q.at))
            .collect();
        let sender = Sender { id: me.id.as_str(), parent: me.parent_id.as_ref().map(SessionId::as_str), recent_by: &mine };
        let target =
            Target { id: x.id.as_str(), parent: x.parent_id.as_ref().map(SessionId::as_str), archived: x.archived, from_sender_at: &at };
        if let Some(why) = tm::refusal(on, &sender, &target, &a.text, &name, self.now()) {
            return Err(why);
        }
        let running = self.run_state(x.id.as_str()) != wisp_runtime_core::queue::Run::Idle;
        let f = c::FollowUpArgs {
            id: x.id.clone(),
            text: a.text.trim().to_owned(),
            queue: Some(!a.now),
            by: Some(from),
            ..c::FollowUpArgs::default()
        };
        let out = run::<c::FollowUp>(&*self.host, f).await.map_err(|e| e.message)?;
        let how = if out.turn_id.is_some() {
            Sent::Running
        } else if running && a.now {
            Sent::Interrupted
        } else {
            Sent::Queued
        };
        Ok(tm::sent(how, &name, me.id.as_str()))
    }

    /// What the receiving agent reads ahead of a message's words: who sent it and how to answer (the turn keeps the words).
    pub(crate) async fn message_header(&self, by: Option<&str>) -> Option<String> {
        let sender = tm::sender_of(by)?;
        let title = self.get(sender).await.map(|s| s.title).unwrap_or_default();
        Some(tm::header(&title, sender))
    }
}
