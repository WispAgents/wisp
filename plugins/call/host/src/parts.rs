//! What wisp.call adds to its agents' runs: the rules of a call, their one tool, a quiet landing, and their words as they
//! are written.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::oneshot;
use wisp_call_core::{prompt, say, screen};
use wisp_kernel::BoxFuture;
use wisp_mcp_api::{Audience, SessionFlags, SessionInfo, ToolContribution, ToolText};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::model::{Session, Turn};
use wisp_runtime_api::points::{LiveText, Outcome, PromptPart, SummaryField, TurnNote, TurnOutcome};

use crate::calls::{Calls, HandOff, In, Theirs};

pub const TOOL: &str = "hand_off";
pub const PUT: &str = "put_in_screen";
/// How it finds the task the user names, to put it there.
const FIND: &str = "wisp_sessions";
/// How it reads one of them, when a line isn't enough.
const READ: &str = "wisp_session";

pub struct Part(pub Arc<Calls>);

impl PromptPart for Part {
    #[allow(clippy::unnecessary_literal_bound)] // the trait's signature
    fn id(&self) -> &str {
        "wisp.call"
    }
    fn part(&self, s: &Session) -> String {
        if s.talks() { prompt::rules(TOOL, PUT, FIND, s.works()) } else { String::new() }
    }
    /// The task's own agent wasn't on the call: with the next message it reads what was said there.
    fn before(&self, q: TurnNote) -> BoxFuture<'static, String> {
        let said = q.session.ext.get("wisp.call").and_then(|v| v["said"].as_str()).filter(|_| !q.session.talks()).map(prompt::carried);
        if said.is_some() {
            self.0.tells(&q.session.id.0);
        }
        Box::pin(async move { said.unwrap_or_default() })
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
    /// What it said aloud is read as it was heard: without the marks that say which words those are, and without what it
    /// wrote beside them, which nobody heard.
    fn prepare(&self, s: &Session, turn: &mut Turn) {
        if !s.talks() {
            return;
        }
        let gave = self.0.gave(&s.id.0, &turn.id.0);
        let (said, shown) = (say::spoken(&gave.words), gave.shown);
        if turn.presentation.is_none() && said.is_empty() && shown.is_empty() {
            return;
        }
        let p = turn.presentation.get_or_insert_default();
        for b in &mut p.blocks {
            if let Some(Value::String(t)) = b.get_mut("text") {
                *t = say::unmarked(t);
            }
        }
        if !said.is_empty() {
            p.blocks.retain(|b| b["type"] != "markdown");
            p.blocks.insert(0, json!({ "type": "markdown", "text": said }));
        }
        // what it put on the screen is read again where it was said
        p.blocks.extend(shown);
    }
}

/// The list row of a call says it is one, and how long it was once it's over.
impl SummaryField for Part {
    #[allow(clippy::unnecessary_literal_bound)]
    fn plugin(&self) -> &str {
        "wisp.call"
    }
    fn fields(&self, s: &Session, _last: Option<&Turn>, out: &mut BTreeMap<String, Value>) {
        let kept = s.ext.get("wisp.call");
        // a crew member's job is their own task: the call it was given on shows it too
        if let Some(call) = kept.and_then(|k| k.get("from")).filter(|c| c.is_string()) {
            out.insert("calledFrom".into(), call.clone());
        }
        if s.talks() || kept.is_some_and(|k| k["seconds"].is_u64()) {
            let mut kept = kept.cloned().unwrap_or_else(|| json!({}));
            // words of a call about it are its agent's to read, not the list's
            if let Some(m) = kept.as_object_mut() {
                m.remove("said");
            }
            out.insert("call".into(), kept);
        }
    }
}

impl LiveText for Part {
    fn prose(&self, session_id: &str, turn_id: &str, more: &str, end: bool) {
        self.0.writes(session_id, turn_id, more, end);
    }
}

impl SessionFlags for Part {
    #[allow(clippy::unnecessary_literal_bound)]
    fn id(&self) -> &str {
        "wisp.call"
    }
    fn flags(&self, _session: &str, ext: &Value) -> SessionInfo {
        let talks = ext.pointer("/wisp.runtime/talk").and_then(Value::as_bool) == Some(true);
        // `approve` is there only for a run that asks: one that does short jobs itself (ADR-0277)
        let names = [TOOL, PUT, FIND, READ, "approve"];
        SessionInfo { only: if talks { names.map(str::to_owned).to_vec() } else { Vec::new() }, ..SessionInfo::default() }
    }
}

/// A task's id, not a name for a job.
fn uuid(to: &str) -> bool {
    to.len() == 32 && to.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `hand_off`: how the agent on a call has anything done. It answers at once.
pub fn tool(calls: Arc<Calls>) -> ToolContribution {
    ToolContribution {
        tool: json!({
            "name": TOOL,
            "description": "Give a job to a helper: another agent, with all the tools you don't have. Returns at once; the helper's result comes to you later as a [helper NAME] message. Speak first, then call this, then end your turn.",
            "inputSchema": { "type": "object", "required": ["to", "job"], "properties": {
                "to": { "type": "string", "description": "Who does it. \"task\": the agent of the task you're called about, for work that carries on what it is doing. A helper's name: that helper, to change or add to its job. The id of one of the user's own tasks (wisp_sessions finds it): that task, to tell it what the user says, ask it something or have it carry on. Any other short name (2 to 4 words for the job, as a person would say it: \"list query\"): a new helper, for a job apart from the rest." },
                "job": { "type": "string", "description": "The whole job, in words an agent who can't hear this call can act on: what the user wants, what they said about how, and what to report back." },
                "files": { "type": "array", "items": { "type": "string" }, "description": "What the user put on the call that this job needs, each by its name in the [files] line. The helper has only those you name here." }
            } }
        }),
        audience: Audience::Named,
        read_only: true,
        capped_off: false,
        shown: None,
        run: Arc::new(move |ctx, _call, tc| {
            let calls = calls.clone();
            Box::pin(async move {
                let text = |k: &str| tc.args.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
                let (to, job) = (text("to"), text("job"));
                if to.is_empty() || job.is_empty() {
                    return Ok(ToolText { text: None, error: Some("Say who (`to`) and the job (`job`).".into()) });
                }
                let files = tc.args.get("files").and_then(Value::as_array).into_iter().flatten();
                let files = files.filter_map(Value::as_str).map(str::to_owned).collect();
                let mut task = None;
                if uuid(&to) {
                    task = match ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: SessionId(to.clone()) }).await {
                        // a call's agent only talks: nobody works there
                        Ok(s) if !s.talks() => Some(Theirs { id: s.id.0, title: s.title, state: s.state }),
                        Ok(_) => return Ok(ToolText { text: None, error: Some("That's a call, with nobody at work in it.".into()) }),
                        Err(_) => {
                            return Ok(ToolText {
                                text: None,
                                error: Some(format!("No task has the id \"{to}\": wisp_sessions finds it.")),
                            });
                        }
                    };
                }
                let (reply, answer) = oneshot::channel();
                let sent = tc.session.as_deref().is_some_and(|s| calls.tell(s, || In::HandOff(HandOff { to, task, job, files, reply })));
                Ok(match answer.await {
                    Ok(Ok(t)) if sent => ToolText { text: Some(t), error: None },
                    Ok(Err(e)) => ToolText { text: None, error: Some(e) },
                    _ => ToolText { text: None, error: Some("The call is over: nobody is there to hand this to.".into()) },
                })
            })
        }),
    }
}

/// `put_in_screen`: what the user looks at while they talk (ADR-0251).
pub fn put(calls: Arc<Calls>) -> ToolContribution {
    ToolContribution {
        tool: json!({
            "name": PUT,
            "description": "Put things on the user's screen, on the call itself, under your words: a live web page, how code works, choices, links to open, their tasks, pictures, code, numbers. What you put in one reply stands together, in place of what was there before; an empty list clears it. It's kept in the call's task too. Speak first, then call this. Your helpers are already listed there: don't put them.",
            "inputSchema": { "type": "object", "required": ["blocks"], "properties": {
                "blocks": { "type": "array", "maxItems": screen::MOST, "description": "What to show, the one that matters most first; a page, a walk or a question is best alone. Each is one of: { type: \"preview\", url, title?, device?: \"mobile\"|\"tablet\"|\"desktop\" }, a site or a running dev server, live, on the very page that shows it; { type: \"compare\", title?, before: { path }, after: { path } }, two pictures of one size (screenshots before and after) they slide between; { type: \"walk\", title, stops: [{ title, say, file, lines: [from, to] }] }, how code works: wisp reads the lines from the file, and speaks each `say` (one or two short sentences) as its lines light up; { type: \"question\", question, options: [{ label, note?, path? }] }, 2 to 4 ways to go, a picture (`path`) on each to pick by eye: ask it aloud too, and they say one or press it; { type: \"link\", url, title, note? }; { type: \"task\", id, note? } (wisp_sessions finds ids); { type: \"map\", places: [{ name, address }] }; { type: \"image\", path, caption? }; { type: \"markdown\", text }; { type: \"code\", code, lang?, title? }; { type: \"stats\", items: [{ label, value }] }; { type: \"chart\", title?, items: [{ label, value }] }; { type: \"checklist\", title?, items: [{ text, done }] }; or another of wisp's blocks to look at (video, terminal, diff, flow, steps, files, tree, commits, graph, tests, callout, doc).", "items": { "type": "object", "required": ["type"], "properties": { "type": { "type": "string", "enum": screen::KINDS } } } }
            } }
        }),
        audience: Audience::Named,
        read_only: true,
        capped_off: false,
        shown: None,
        run: Arc::new(move |ctx, _call, tc| {
            let calls = calls.clone();
            Box::pin(async move {
                let no = |e: String| Ok(ToolText { text: None, error: Some(e) });
                let blocks = match screen::read(tc.args.get("blocks").unwrap_or(&Value::Null)) {
                    Ok(b) => b,
                    Err(e) => return no(e),
                };
                for id in blocks.iter().filter(|b| b["type"] == "task").filter_map(|b| b["id"].as_str()) {
                    if ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: SessionId(id.to_owned()) }).await.is_err() {
                        return no(format!("No task has the id \"{id}\": wisp_sessions finds it."));
                    }
                }
                let Some(session) = tc.session.clone() else { return no("The call is over: nobody is there to see it.".into()) };
                // its pictures and files are read here, now: the app may be on another computer
                let args = rt::ReadyBlocksArgs { id: SessionId(session.clone()), blocks };
                let blocks = match ctx.run::<rt::ReadyBlocks>(&ctx.root_call(), args).await {
                    Ok(b) => b,
                    Err(e) => return no(e.message),
                };
                let text = if blocks.is_empty() {
                    "The screen is clear."
                } else if !screen::tour(&blocks).is_empty() {
                    "It's on their screen, and each stop is read aloud for you now. Your reply is over: write nothing more."
                } else {
                    "It's on their screen. If you said so before this, your reply is over: write nothing more."
                };
                if !calls.put(&session, blocks) {
                    return no("The call is over: nobody is there to see it.".into());
                }
                Ok(ToolText { text: Some(text.into()), error: None })
            })
        }),
    }
}
