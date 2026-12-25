//! What wisp.call adds to its agents' runs: the rules of a call, their one tool, a quiet landing, and their words as they
//! are written.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::oneshot;
use wisp_mcp_api::{Audience, SessionFlags, SessionInfo, ToolContribution, ToolText};
use wisp_runtime_api::model::{Session, Turn};
use wisp_runtime_api::points::{LiveText, Outcome, PromptPart, SummaryField, TurnOutcome};

use crate::calls::{Calls, HandOff, In};

pub const TOOL: &str = "hand_off";

pub struct Part(pub Arc<Calls>);

impl PromptPart for Part {
    #[allow(clippy::unnecessary_literal_bound)] // the trait's signature
    fn id(&self) -> &str {
        "wisp.call"
    }
    fn part(&self, s: &Session) -> String {
        if s.talks() { wisp_call_core::prompt::rules(TOOL) } else { String::new() }
    }
}

impl TurnOutcome for Part {
    #[allow(clippy::unnecessary_literal_bound)]
    fn id(&self) -> &str {
        "wisp.call"
    }
    /// Each answer on a call is a turn: none is news, a notification or something unread.
    fn outcome(&self, s: &Session, _turn: &Turn) -> Option<Outcome> {
        s.talks().then_some(Outcome { quiet: false, filed: true, later: false })
    }
    /// What it said aloud is read as it was heard: without the marks that say which words those are.
    fn prepare(&self, s: &Session, turn: &mut Turn) {
        let Some(p) = turn.presentation.as_mut().filter(|_| s.talks()) else { return };
        for b in &mut p.blocks {
            if let Some(Value::String(t)) = b.get_mut("text") {
                *t = wisp_call_core::say::unmarked(t);
            }
        }
    }
}

/// The list row of a call says it is one, and how long it was once it's over.
impl SummaryField for Part {
    #[allow(clippy::unnecessary_literal_bound)]
    fn plugin(&self) -> &str {
        "wisp.call"
    }
    fn fields(&self, s: &Session, _last: Option<&Turn>, out: &mut BTreeMap<String, Value>) {
        if s.talks() {
            let kept = s.ext.get("wisp.call").cloned().unwrap_or_else(|| json!({}));
            out.insert("call".into(), kept);
        }
    }
}

impl LiveText for Part {
    fn prose(&self, session_id: &str, turn_id: &str, more: &str, end: bool) {
        self.0.tell(session_id, || In::Prose { turn: turn_id.to_owned(), more: more.to_owned(), end });
    }
}

impl SessionFlags for Part {
    #[allow(clippy::unnecessary_literal_bound)]
    fn id(&self) -> &str {
        "wisp.call"
    }
    fn flags(&self, _session: &str, ext: &Value) -> SessionInfo {
        let talks = ext.pointer("/wisp.runtime/talk").and_then(Value::as_bool) == Some(true);
        SessionInfo { only: if talks { vec![TOOL.to_owned()] } else { Vec::new() }, ..SessionInfo::default() }
    }
}

/// `hand_off`: the only thing the agent on a call can do besides talking. It answers at once.
pub fn tool(calls: Arc<Calls>) -> ToolContribution {
    ToolContribution {
        tool: json!({
            "name": TOOL,
            "description": "Give a job to a helper: another agent, with all the tools you don't have. Returns at once; the helper's result comes to you later as a [helper NAME] message. Speak first, then call this, then end your turn.",
            "inputSchema": { "type": "object", "required": ["to", "job"], "properties": {
                "to": { "type": "string", "description": "Who does it. \"task\": the agent of the task you're called about, for work that carries on what it is doing. A helper's name: that helper, to change or add to its job. Any other short name (2 to 4 words for the job, as a person would say it: \"list query\"): a new helper, for a job apart from the rest." },
                "job": { "type": "string", "description": "The whole job, in words an agent who can't hear this call can act on: what the user wants, what they said about how, and what to report back." }
            } }
        }),
        audience: Audience::Named,
        read_only: true,
        capped_off: false,
        shown: None,
        run: Arc::new(move |_ctx, _call, tc| {
            let calls = calls.clone();
            Box::pin(async move {
                let text = |k: &str| tc.args.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
                let (to, job) = (text("to"), text("job"));
                if to.is_empty() || job.is_empty() {
                    return Ok(ToolText { text: None, error: Some("Say who (`to`) and the job (`job`).".into()) });
                }
                let (reply, answer) = oneshot::channel();
                let sent = tc.session.as_deref().is_some_and(|s| calls.tell(s, || In::HandOff(HandOff { to, job, reply })));
                Ok(match answer.await {
                    Ok(Ok(t)) if sent => ToolText { text: Some(t), error: None },
                    Ok(Err(e)) => ToolText { text: None, error: Some(e) },
                    _ => ToolText { text: None, error: Some("The call is over: nobody is there to hand this to.".into()) },
                })
            })
        }),
    }
}
