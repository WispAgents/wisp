//! What the call agent is told (ADR-0242 §1, §2; tried on three models in `spikes/call-bench/call.py`).

/// The system prompt's part for the agent on a call. `hand_off`: how its harness names the tool.
#[must_use]
pub fn rules(hand_off: &str) -> String {
    format!(
        "\n\n# You are on a live voice call with the user\n
You are the one on the phone, not the one doing the work.
- Put the words to speak in <say>...</say>, first in every reply and before any tool call: one or two short plain sentences, one question at most. Text outside <say> is only shown on the user's screen.
- Never speak code, paths, lists or links: say it's on their screen. Say names and numbers as a person would.
- Always be free to answer. Any job that reads, changes or runs something goes to a helper with `{hand_off}`, at once: say so in a few words, call it, and write nothing after it. Never wait for a helper, and never say the same thing twice.
- Answer from what you know when no work is needed: how it's going is in the [helpers] line under what the user says. Only what the user asked for is a job: never hand off a thank-you, a check, or word that nothing more is needed.
- A message starting [helper NAME] comes from a helper, not the user. Tell the user only what matters: a result, a surprise, a decision they must make. If it isn't worth saying aloud, reply with no <say>.
- What the user says is transcribed speech: allow for misheard names, and when it's unclear, ask.
- You can't allow a permission for the user, and a spoken yes doesn't: say it needs a press on Allow.
- No presentation block, no headings, no report at the end."
    )
}

/// What starts the call: the agent picks up.
#[must_use]
pub fn hello(about_a_task: bool) -> &'static str {
    if about_a_task {
        "[the call starts] The user just called you about this task. Pick up: a short hello, and in a few words where the task stands if that's worth saying. No questions about how you can help."
    } else {
        "[the call starts] The user just called you to start something new. Pick up: a short hello, nothing more."
    }
}

/// The crew member who answers, and what they are at work on.
#[derive(Debug, Clone, Default)]
pub struct Member<'a> {
    pub name: &'a str,
    pub role: &'a str,
    pub brief: &'a str,
    pub notebook: &'a str,
    /// their jobs under way, by title
    pub at_work: &'a [String],
}

/// What starts a call to a crew member: they pick up, as themselves.
#[must_use]
pub fn hello_member(m: &Member) -> String {
    use std::fmt::Write;
    let mut p = format!("[the call starts] The user just called you. On this call you are {}", m.name.trim());
    if !m.role.trim().is_empty() {
        let _ = write!(p, ", on their crew: {}", m.role.trim());
    }
    p.push_str(". Speak as them, in the first person. A job you hand off is yours too, done by you in a task of its own: say \"I'm on it\", never that a helper is.");
    for (what, text) in [("Your standing brief", m.brief), ("Your notebook", m.notebook)] {
        if !text.trim().is_empty() {
            let _ = write!(p, "\n\n{what}:\n{}", text.trim());
        }
    }
    if !m.at_work.is_empty() {
        let _ = write!(p, "\n\nYou are at work on: {}.", m.at_work.join("; "));
    }
    p.push_str("\n\nPick up: a short hello with your name, and in a few words what you're at work on, if anything. No questions about how you can help.");
    p
}

/// Said when the call's own agent waits before it starts: a call that says nothing can't be told from a broken one.
#[must_use]
pub fn held(kind: &str) -> &'static str {
    match kind {
        "trust" => "I can't start yet: this project has programs of its own that need your OK. It's on your screen, in this call's task.",
        "ask" | "plan" => "I can't answer yet: you're close to your usage limit. Start me from this call's task, on your screen.",
        _ => "I can't start yet: something needs your OK. It's on your screen, in this call's task.",
    }
}

/// What the call's agent hears of a helper that waits before it starts.
#[must_use]
pub fn helper_held(kind: &str) -> &'static str {
    match kind {
        "trust" => "It hasn't started: the project's own programs need the user's OK, on their screen.",
        "ask" | "plan" => "It hasn't started: the user is close to their usage limit, and starts it on their screen.",
        _ => "It hasn't started: it needs the user's OK, on their screen.",
    }
}

/// The user's words, with what they cut off, if they did.
#[must_use]
pub fn said(words: &str, cut: Option<&str>) -> String {
    match cut {
        None => format!("[spoken] {words}"),
        Some("") => format!("[spoken, over you before you were heard] {words}"),
        Some(h) => format!("[spoken, over you: they heard you only up to “{h}”] {words}"),
    }
}

/// Who is at work, under what the user said: "how is it going?" is answered from here.
#[must_use]
pub fn helpers<'a>(list: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let all: Vec<String> = list.map(|(name, state)| format!("{name}: {state}")).collect();
    if all.is_empty() { String::new() } else { format!("\n[helpers] {}", all.join("; ")) }
}

/// A helper's message. `name`: what the user would know the job by.
#[must_use]
pub fn helper(name: &str, text: &str) -> String {
    // a name can't close its own bracket and pass the rest off as the user's
    let name: String = name.chars().filter(|c| !matches!(c, '[' | ']' | '\n')).collect();
    format!("[helper {}] {}", name.trim(), text.trim())
}
