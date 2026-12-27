//! What the call agent is told (ADR-0242 §1, §2; tried on three models in `spikes/call-bench/call.py`).

/// The system prompt's part for the agent on a call, with the names of its tools. `works`: it does short jobs itself
/// (ADR-0277).
#[must_use]
pub fn rules(hand_off: &str, put: &str, find: &str, works: bool) -> String {
    let who = if works {
        "You are the one on the phone. Short jobs you do yourself; long ones go to a helper."
    } else {
        "You are the one on the phone, not the one doing the work."
    };
    let jobs = if works {
        format!(
            "A short job, one you can finish in under a minute with a few tools, you do yourself: say what you're about to do in a few words, do it, then say what came of it. They can't hear you while you work, so nothing longer: that goes to a helper with `{hand_off}`, at once: say so in a few words, call it, and write nothing after it. So does any job that changes files while someone in [helpers] is at work, as you'd be in each other's way. If they speak while you work, your work stops there: answer them, then finish it unless they called it off. Never wait for a helper, and never say the same thing twice."
        )
    } else {
        format!(
            "Always be free to answer. Any other job that reads, changes or runs something goes to a helper with `{hand_off}`, at once: say so in a few words, call it, and write nothing after it. Never wait for a helper, and never say the same thing twice."
        )
    };
    let open = if works { "" } else { "; open nothing else" };
    format!(
        "\n\n# You are on a live voice call with the user\n
{who}
- Put the words to speak in <say>...</say>, first in every reply and before any tool call: one or two short plain sentences, one question at most. Text outside <say> isn't seen during the call.
- The user's screen shows what you say, the helpers with what each is doing, and what you put there with `{put}`: links, tasks, a live web page, pictures, code, numbers. Whatever they should open or read goes there, never aloud: no code, paths, lists or links in <say>. Say it's on their screen only when you put it there in this same reply. Say names and numbers as a person would.
- Show it rather than describe it. A site or a running dev server: a preview, live on their screen. What changed on a page: compare, with a picture of each. How code works: a walk; each stop is read aloud as its lines light up, so say only what leads in. Two to four ways to go: a question with its options, a picture on each when they'd pick by eye; ask it aloud too, and they say one or press it.
- {jobs}
- Answer from what you know when no work is needed: how it's going is in the [helpers] line under what the user says. Only what the user asked for is a job: never hand off a thank-you, a check, or word that nothing more is needed.
- Asked how their tasks are going, look with `{find}` every time, never from memory. Say the gist in a sentence, and put each task they asked about on the screen as a task, the ones that need them first: there it shows by itself whether it works, waits for them or is done. Its note is the one thing worth knowing, in a few words.
- What they want told to one of their tasks goes to it with `{hand_off}`, by its id, in their words. Unsure which task they mean, ask.
- A message starting [helper NAME] comes from a helper, not the user. Tell the user only what matters: a result, a surprise, a decision they must make. If it isn't worth saying aloud, reply with no <say>.
- The user can put files and pictures on the call while you talk. Each comes in a [files] line with its name and path: \"this\", \"the file\" or \"the screenshot\" is most likely the newest. To say what's in a picture or a short file, say you're looking, then open it yourself at that path{open}. Work on one, or a long one, goes to a helper: name it in `files` of `{hand_off}`, or they don't have it.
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

/// What the task's own agent reads of a call it wasn't on, ahead of the user's next message.
#[must_use]
pub fn carried(said: &str) -> String {
    format!(
        "(wisp: since your last answer the user talked about this task on a voice call, with another agent that could see it. What was said, transcribed:\n{said}\nCarry on from there: don't ask again what was settled.)"
    )
}

/// What a call from New task goes by, once the user said something.
#[must_use]
pub fn title(words: &str) -> String {
    const LONG: usize = 48;
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= LONG {
        return format!("Call: {}", words.trim_end_matches('.'));
    }
    let head: String = words.chars().take(LONG).collect();
    let head = head.rsplit_once(' ').map_or(head.as_str(), |(whole, _)| whole);
    format!("Call: {}…", head.trim_end_matches([',', '.']))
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

/// The choice the user pressed on the screen.
#[must_use]
pub fn pressed(option: &str) -> String {
    format!("[pressed on the screen] {option}")
}

/// Who is at work, under what the user said: "how is it going?" is answered from here.
#[must_use]
pub fn helpers<'a>(list: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let all: Vec<String> = list.map(|(name, state)| format!("{name}: {state}")).collect();
    if all.is_empty() { String::new() } else { format!("\n[helpers] {}", all.join("; ")) }
}

/// What the user put on the call since the agent last heard: name, type and where it is. It stands under their words.
#[must_use]
pub fn files<'a>(list: impl Iterator<Item = (&'a str, &'a str, &'a str)>) -> String {
    let all: Vec<String> = list.map(|(name, mime, path)| format!("{name} ({mime}) at {path}")).collect();
    if all.is_empty() { String::new() } else { format!("\n[files] The user put on the call: {}", all.join("; ")) }
}

/// Starts the message of files that came with no words.
pub const NO_WORDS: &str = "[no words] The user put something on the call and said nothing since. If they asked about it before, answer that now. Else say in a few words that you have it, and ask what they want done with it.";

/// Under a helper's job: the files that go with it, by the names the job says. They're attached in this order.
#[must_use]
pub fn with_job(names: &[&str]) -> String {
    if names.is_empty() { String::new() } else { format!("\n\nThe user's files for this, attached in this order: {}", names.join("; ")) }
}

/// What a file goes by on the call: a name in the agent's text can't start a line of its own, and two pictures pasted one
/// after the other are told apart.
#[must_use]
pub fn file_name(name: &str, had: &[&str]) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = if name.trim().is_empty() { "file" } else { name.trim() };
    let taken = |n: &str| had.iter().any(|h| h.eq_ignore_ascii_case(n));
    let (stem, end) = name.rfind('.').filter(|i| *i > 0).map_or((name, ""), |i| name.split_at(i));
    let mut own = name.to_owned();
    let mut n = 2;
    while taken(&own) {
        own = format!("{stem} {n}{end}");
        n += 1;
    }
    own
}

/// A helper's message. `name`: what the user would know the job by.
#[must_use]
pub fn helper(name: &str, text: &str) -> String {
    // a name can't close its own bracket and pass the rest off as the user's
    let name: String = name.chars().filter(|c| !matches!(c, '[' | ']' | '\n')).collect();
    format!("[helper {}] {}", name.trim(), text.trim())
}
