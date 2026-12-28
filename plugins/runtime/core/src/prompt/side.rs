//! /side (v1 server/side.js, its prompts): a side discussion about a task, a task of its own that
//! works in the main task's folder as it is now and gets the main task's latest state with every
//! message. It is the user's own task and may do whatever one may (ADR-0239). These are its texts.

use super::btw::btw_digest;
use super::handoff::{PastTurn, Render};
use super::text::{Re, js_s, trim};

static SIDE_CMD: Re = Re::new(concat!("(?i)^/side(?:", js_s!(), "+|$)"));

/// The opening message in "/side why …" ('' for a bare /side), or None when the text isn't a /side.
pub fn side_ask(text: &str) -> Option<String> {
    let t = trim(text);
    SIDE_CMD.is_match(t).then(|| trim(&SIDE_CMD.replace(t, "")).to_owned())
}

/// The task a side discussion is about (`sideOf`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SideOf<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// the computer the main task is on, when it isn't this one ('' when it is)
    pub on: &'a str,
}

/// The system prompt's part for a side discussion. `session_tool`: how the harness names `wisp_session` ('' without
/// wisp's tools).
pub fn side_note(of: SideOf<'_>, session_tool: &str) -> String {
    if !of.on.is_empty() {
        return away_note(of);
    }
    let tool = if session_tool.is_empty() { String::new() } else { format!("`{session_tool}` with id {} reads its whole record.", of.id) };
    let read = format!("`git status`, `git diff`, `git log` show what it changed. {tool}");
    let open = format!(
        "\n\n# wisp side discussion\n\nThis task is a side discussion about another wisp task, the main task “{}” (wisp task {}). Another agent run does the main task's work; here you talk it over with the user: explain what it did and why, review it, weigh options, plan what to ask it next.\n",
        of.title, of.id
    );
    let latest = "- Every message from the user starts with the main task's latest state (under \"The main task now\"). It may have moved on since your last answer: go by the latest one.";
    format!(
        "{open}
- You share the main task's folder: the files here are its work as it is right now ({read}) What you change lands in that work, and the main task may be editing at the same time.
- You can do anything a task of the user's own can: run commands, tests, builds and the app, edit any file here, commit, push and open pull requests, start tasks, message or steer other tasks (the main task included), set a goal, use wisp's tools and the connectors. Never hand the user a command to run, or tell them to ask the main task for something, that you could do here yourself: do it and report what it showed.
- Your writes land at once, and nothing checks them first. The main task may be editing the same files: read a file again right before you change it, and before you commit, stage only what the user asked for. If you change what the main task is working on, tell it (wisp_message with its id, where you have that tool).
- Reset, stash, rebase and force-push take the main task's uncommitted work with them: do one only when the user asked for it.
{latest}
- Answer as for any wisp task, wisp presentation block included."
    )
}

/// The same, for a main task on another computer: its folder isn't here, and nothing here can read it.
fn away_note(of: SideOf<'_>) -> String {
    format!(
        "\n\n# wisp side discussion\n\nThis task is a side discussion about another wisp task, the main task “{}”, which runs on another computer ({}). Another agent run does the main task's work there; here you talk it over with the user: explain what it did and why, review it, weigh options, plan what to ask it next.

- You work in a checkout of the same project on this computer. Only what the main task pushed can be here: if a change it made is missing, say so, never guess at it.
- You can do anything a task of the user's own can: run commands, tests, builds and the app, edit files, commit, push and open pull requests. What you change stays on this computer until it's pushed.
- You can't read the main task or message it from here. Every message from the user starts with how it stood when this discussion began; it may have moved on since.
- Answer as for any wisp task, wisp presentation block included.",
        of.title, of.on
    )
}

/// The main task as a side discussion sees it before each message.
#[derive(Debug, Clone, Copy)]
pub struct MainTask<'a> {
    pub title: &'a str,
    pub turns: &'a [PastTurn<'a>],
}

/// What goes before each of the user's messages: the main task as it stands now (None once it's gone).
pub fn side_prompt(main: Option<MainTask<'_>>, text: &str, now_ms: i64, render: Render<'_>) -> String {
    let head = match main {
        Some(m) => {
            let digest = btw_digest(m.turns, now_ms, render);
            let digest = if digest.is_empty() { "_Nothing has run on it yet._".to_owned() } else { digest };
            format!("## The main task now: “{}”\n\n{digest}", m.title)
        }
        None => {
            "## The main task now\n\n_The main task was deleted: only what was said here, and its folder as it is, are left._".to_owned()
        }
    };
    under(&head, text)
}

/// The same for a main task on another computer: `stands` is how it stood when the discussion began.
pub fn away_prompt(of: SideOf<'_>, stands: &str, text: &str) -> String {
    let stands = if stands.trim().is_empty() { "_Nothing had run on it yet._" } else { stands.trim() };
    under(&format!("## The main task when this discussion began: “{}”, on {}\n\n{stands}", of.title, of.on), text)
}

fn under(head: &str, text: &str) -> String {
    format!("{head}\n\n---\n\n## The user, in this side discussion\n\n{text}")
}
