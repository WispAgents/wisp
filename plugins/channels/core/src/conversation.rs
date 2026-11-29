//! What a message does once it's through a channel's door, written once (v1 `conversation.js`). A
//! channel implements [`Conversation`] (what differs for it: how it says things, where a task started
//! there answers) and keeps only its wire and who may speak. No IO of its own: everything goes
//! through the channel's `say` and the phone.
use serde_json::Value;
pub use wisp_channels_api::conversation::{BTW_HELP, Conversation, NO_PROJECTS, NO_PROMPT, failed_line, first_part};
use wisp_channels_api::{ActArgs, ActKind, ChannelCtx, Mode, Parsed, Problem, RunOpts, SessionView, StartOpts, Started, Thread};
use wisp_kernel::Result;

use crate::grammar::parse_message;
use crate::lists;
use crate::policy::cap_mode;
use crate::scrub::hide_names;

/// say, refuse and list for a place others can read, or not (`open`). There a list is one fixed
/// line, help has nothing of yours, a refusal has no choices, and anything said loses names you didn't
/// write there. `typed`: what this message said, and what's already known there.
#[derive(Debug, Clone, Copy)]
pub struct Surface<'a> {
    pub ctx: &'a ChannelCtx,
    /// a place only you read: lists and names as they are
    pub open: bool,
    pub typed: &'a str,
    /// the one fixed line for a list where others can read
    pub no_list: &'a str,
}

impl Surface<'_> {
    pub fn say(&self, t: &str) -> String {
        if self.open { t.to_owned() } else { hide_names(t, self.ctx, self.typed) }
    }
    pub fn refuse(&self, problems: &[Problem]) -> String {
        if self.open {
            return self.say(&lists::refusal(problems));
        }
        let bare: Vec<Problem> = problems.iter().map(|p| Problem { choices: Vec::new(), ..p.clone() }).collect();
        self.say(&lists::refusal(&bare))
    }
    /// The text for a list command (`p.command`), as posted (not through `say` unless open).
    pub fn list(&self, p: &Parsed, c: &ChannelCtx) -> String {
        let name = p.command.as_deref().unwrap_or_default();
        if self.open {
            return self.say(&if lists::is_list(Some(name)) { lists::render(name, c, &p.arg) } else { String::new() });
        }
        match name {
            "help" => lists::help(),
            "status" => {
                let n = |st: &str| c.tasks.iter().filter(|s| s.state == st).count();
                format!("{} running, {} waiting: see them in wisp.", n("running"), n("waiting"))
            }
            _ => self.no_list.to_owned(),
        }
    }
}

/// `text`: the message, through `strip_formatting`. `session_id`: the task its thread belongs to.
/// `thread_text`: the same message as it reads in that thread (None: `text`).
pub async fn converse(c: &dyn Conversation, text: &str, session_id: Option<&str>, thread_text: Option<&str>) -> Result<Value> {
    // a message in a task's thread is that task's, and a command (`projects`, `help`) the channel's: only a new ask
    // is a `chat.message` (a reply in a thread started a trigger's run again on every follow-up)
    if session_id.is_none() {
        let p = parse_message(text, c.ctx());
        if p.command.as_deref().is_none_or(|n| n == "new") {
            let taken = c.phone().heard(c.channel(), c.sender(), text).await;
            if !taken.is_empty() {
                return by_trigger(c, &p, &taken).await;
            }
        }
    }
    if let Some(id) = session_id {
        let tc = c.phone().thread_ctx(id).await?;
        let ctx = ChannelCtx { thread: Some(tc), ..c.ctx().clone() };
        let p = parse_message(thread_text.unwrap_or(text), &ctx);
        if p.command.as_deref() != Some("new") {
            return in_thread(c, id, &p).await;
        }
    }
    start(c, &parse_message(text, c.ctx())).await
}

/// A trigger on `chat.message` took the message and started its task: the thread is that task's (its report and the
/// next message there reach it), and the channel starts none of its own. A team's `slack-ask` trigger and Slack's own
/// task both answered one mention (found running a hub's Slack scenario).
async fn by_trigger(c: &dyn Conversation, p: &Parsed, taken: &[String]) -> Result<Value> {
    c.phone().count("start", Some("trigger"));
    let thread = c.thread(p).await;
    let sent = c.say(TAKEN.to_owned()).await?;
    if let Some(first) = taken.first() {
        let t = thread.map(|mut t| {
            t.session = Some(first.clone());
            t
        });
        c.acked(t.as_ref(), &sent);
    }
    Ok(sent)
}

pub use wisp_channels_api::conversation::TAKEN;

fn start_opts(c: &dyn Conversation, thread: Option<Thread>) -> StartOpts {
    StartOpts {
        channel: c.channel().to_owned(),
        name: c.name().to_owned(),
        sender: Some(c.sender().to_owned()),
        cap: Some(c.cap()),
        fallback: c.fallback(),
        about: c.about().map(str::to_owned),
        thread,
        attachments: c.attachments(),
    }
}

async fn start(c: &dyn Conversation, p: &Parsed) -> Result<Value> {
    let phone = c.phone();
    if let Some(cmd) = p.command.as_deref().filter(|n| *n != "new") {
        phone.count("list", Some(cmd));
        if lists::is_list(Some(cmd)) {
            return c.list(p, lists::render(p.command.as_deref().unwrap_or_default(), c.ctx(), &p.arg)).await;
        }
        return c.say(c.no_thread().to_owned()).await;
    }
    if let Some(line) = c.stale(p) {
        return c.say(line).await;
    }
    if let Some(first) = p.problems.first() {
        phone.count("refused", Some(&first.kind));
        return c.refuse(&p.problems).await;
    }
    if p.prompt.is_empty() {
        let line = p.crew.as_ref().map_or_else(|| NO_PROMPT.to_owned(), |m| format!("Tell {} what to do after the name.", m.name));
        return c.say(line).await;
    }
    let asked = cap_mode(p.mode, c.cap(), c.fallback().unwrap_or(Mode::Plan));
    if asked.mode.is_none() {
        phone.count("refused", Some("mode"));
        return c.say(format!("{}\n\nNothing started.", asked.refused)).await;
    }
    if p.crew.is_none() && p.project.is_none() && c.ctx().default_project.is_none() {
        return c.say(NO_PROJECTS.to_owned()).await;
    }
    // a message that names no project runs in the one its place has (a GitHub comment: its repo's), else the
    // default the context already holds
    let homed;
    let p = if p.project.is_none() && p.crew.is_none() && c.ctx().default_project.is_some() {
        homed = Parsed { project: c.ctx().default_project.clone(), ..p.clone() };
        &homed
    } else {
        p
    };
    let thread = c.thread(p).await;
    let out: Started = match phone.start_parsed(p, &start_opts(c, thread.clone())).await {
        Ok(o) => o,
        Err(e) => return c.say(c.failed("start it", &e)).await,
    };
    // the task is running, so a first reply that couldn't go is still true: kept for the next thing
    // said there
    let sent = c.say(out.ack.clone()).await.inspect_err(|_| {
        c.owe(&out.ack);
    })?;
    c.acked(with_session(thread, out.session.as_ref()).as_ref(), &sent);
    Ok(sent)
}

/// A task's first prompt with where it was asked (`StartOpts::about`: a GitHub PR's repo, number and link), after
/// the message so the task's automatic title stays the message's.
pub fn with_about(prompt: &str, about: Option<&str>) -> String {
    match about.map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => format!("{prompt}\n\n---\n{a}"),
        None => prompt.to_owned(),
    }
}

/// The thread a task was started from, with that task in it: `acked` links the two, so its report and the next
/// message there reach it (the thread is made before the task exists).
fn with_session(thread: Option<Thread>, session: Option<&SessionView>) -> Option<Thread> {
    thread.map(|mut t| {
        if t.session.is_none() {
            t.session = session.map(|s| s.id.clone());
        }
        t
    })
}

async fn mention_in(c: &dyn Conversation, session_id: &str, p: &Parsed, name: &str) -> Result<Value> {
    if p.prompt.is_empty() {
        return c.say(format!("Tell {name} what to do after the name.")).await;
    }
    let thread = c.thread(p).await;
    let out = match c.phone().mention(session_id, p, &start_opts(c, thread.clone())).await {
        Ok(o) => o,
        Err(e) => return c.say(c.failed("ask them", &e)).await,
    };
    let sent = c.say(out.ack).await?;
    c.acked(with_session(thread, out.session.as_ref()).as_ref(), &sent);
    Ok(sent)
}

async fn in_thread(c: &dyn Conversation, session_id: &str, p: &Parsed) -> Result<Value> {
    let phone = c.phone();
    let cmd = p.command.as_deref();
    if lists::is_list(cmd) && cmd != Some("status") {
        return c.list(p, lists::render(p.command.as_deref().unwrap_or_default(), c.ctx(), &p.arg)).await;
    }
    match cmd {
        Some("stop") => return c.say(phone.stop(session_id).await?).await,
        Some("status") => return c.say(c.quiet(phone.status(session_id).await?)).await,
        Some("done") => {
            let a = ActArgs {
                session_id: session_id.into(),
                kind: ActKind::Done,
                reference: Some(String::new()),
                index: Some(0),
                text: None,
                approvals: c.approvals(),
                person: false,
            };
            return c.say(phone.act(&a).await?.words).await;
        }
        _ => {}
    }
    if !p.problems.is_empty() {
        return c.refuse(&p.problems).await;
    }
    if let Some(m) = &p.crew {
        return mention_in(c, session_id, p, &m.name).await;
    }
    let btw = cmd == Some("btw");
    if p.prompt.is_empty() {
        return c.say(if btw { c.btw_help().to_owned() } else { NO_PROMPT.to_owned() }).await;
    }
    // in a thread the task's own mode stands unless one is asked for, and that one is held to the cap
    if let Some(m) = p.mode {
        let asked = cap_mode(Some(m), c.cap(), m);
        if asked.mode.is_none() {
            return c.say(asked.refused).await;
        }
    }
    let undo = if btw { None } else { c.before_run(session_id) };
    let o = RunOpts {
        name: c.name().into(),
        sender: Some(c.sender().into()),
        cap: Some(c.cap()),
        btw,
        about: c.about().map(str::to_owned),
        approvals: c.approvals(),
        attachments: c.attachments(),
    };
    // Only the follow-up itself: a reply that fails to arrive mustn't say it wasn't sent, or it gets
    // sent twice.
    let line = match phone.run(session_id, p, &o, c.later()).await {
        Ok(line) => {
            if !line.starts_with('✓')
                && let Some(u) = undo
            {
                u(); // refused: no turn is coming
            }
            c.run_line(line)
        }
        Err(e) => {
            if let Some(u) = undo {
                u();
            }
            c.failed("send that", &e)
        }
    };
    c.say(line).await
}
