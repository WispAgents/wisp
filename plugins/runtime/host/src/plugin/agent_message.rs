//! `wisp_message` (ADR-0184): an agent leaves a message for another task of this wisp. It lands there as a follow-up
//! through `runtime.followUp` (its hooks: budget, limits, a terminal task's CLI), sent `by: "task:<sender>"`, queued
//! behind the other task's run unless the agent asks to interrupt. What is refused and the words are
//! `wisp_runtime_core::task_message`'s.

use wisp_kernel::{Setup, WireError};
use wisp_runtime_api::commands as c;
use wisp_runtime_api::model::Session;
use wisp_runtime_core::agent_task as words;
use wisp_runtime_core::task_message::{self as tm, Sent};

use super::{Slot, rt};
use crate::calls::run;
use crate::runtime::Runtime;

/// The user's switch (on by default, ADR-0304).
pub(crate) const SETTING: &str = "runtime.taskMessages";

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
        let on = self.host.setting(SETTING).and_then(|v| v.as_bool()).unwrap_or(true);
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
        if let Some(why) = tm::refusal(on, me.id.as_str(), x.id.as_str(), &a.text) {
            return Err(why);
        }
        let running = self.run_state(x.id.as_str()) != wisp_runtime_core::queue::Run::Idle;
        let f = c::FollowUpArgs {
            id: x.id.clone(),
            text: a.text.trim().to_owned(),
            queue: Some(!a.now),
            by: Some(tm::by(me.id.as_str())),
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
