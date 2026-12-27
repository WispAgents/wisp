//! Who sent a message to a task: you, or wisp and what works beside you (a check-in the agent set itself, a goal, the
//! crew, the task it helps). Only yours stand on the right as yours.

use serde_json::Value;
use wisp_view::model::s;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Who {
    #[default]
    You,
    /// your words by another way: "sent on a schedule", "from GitHub"
    By(String),
    /// a check-in the agent set itself: what it waits on, when it says
    Check(String),
    Shorter,
    /// something wisp says: its first sentence is its name
    Wisp,
    Crew,
    /// the task it helps
    Lead,
    Agent,
    /// another task, by its id
    Task(String),
}

/// Who sent it, and its words without wisp's note to the agent.
#[must_use]
pub fn of(t: &Value) -> (Who, String) {
    let prompt = s(t, "prompt");
    let same = |w: Who| (w, prompt.to_owned());
    match s(t, "by") {
        "" | "user" | "you" | "step" => same(Who::You),
        "later" => {
            let (noted, words) = note(prompt).unwrap_or(("", prompt));
            let c = t.pointer("/ext/wisp.later/checkIn").unwrap_or(&Value::Null);
            let by = if s(c, "by").is_empty() { noted } else { s(c, "by") };
            let words = if s(c, "text").is_empty() { words } else { s(c, "text") };
            let who = if matches!(by, "agent" | "you") {
                Who::Check(s(c, "waitingOn").trim().to_owned())
            } else {
                Who::By("sent on a schedule".to_owned())
            };
            (who, words.to_owned())
        }
        "compact" => (Who::Shorter, String::new()),
        "crew" => same(Who::Crew),
        "lead" => same(Who::Lead),
        "agent" => same(Who::Agent),
        by => match by.split_once(':') {
            Some(("task", id)) => same(Who::Task(id.to_owned())),
            Some(("channel", c)) => same(Who::By(format!("from {}", crate::settings::capital(c)))),
            _ => same(Who::Wisp),
        },
    }
}

/// Whether a turn of `session` was said on a call. One that was a call is written to once it's over, as any task.
#[must_use]
pub fn on_call(session: &Value, t: &Value) -> bool {
    let told = || ["[the call starts]", "[helper ", "[spoken"].iter().any(|m| s(t, "prompt").starts_with(m));
    session.pointer("/ext/wisp.runtime/talk").and_then(Value::as_bool) == Some(true)
        || (session.pointer("/ext/wisp.call/seconds").is_some() && told())
}

/// What reached the agent on a call (`wisp_call_core::prompt`): your words as you said them, without what wisp told it
/// around them; a helper's report under its name.
#[must_use]
pub fn heard(prompt: &str) -> (Who, String) {
    if prompt.starts_with("[the call starts]") {
        return (Who::Wisp, "You called".to_owned());
    }
    // the files are shown beside the words, by themselves
    let prompt = prompt.rsplit_once("\n[files] ").map_or(prompt, |x| x.0);
    if let Some((name, said)) = prompt.strip_prefix("[helper ").and_then(|r| r.split_once("] ")) {
        return (Who::Wisp, format!("{name}: {said}"));
    }
    let words = prompt.strip_prefix("[spoken").and_then(|r| r.split_once("] ")).map_or(prompt, |x| x.1);
    let words = words.rsplit_once("\n[helpers] ").map_or(words, |x| x.0);
    if words.starts_with("[no words]") {
        return (Who::You, String::new());
    }
    (Who::You, words.trim().to_owned())
}

/// "(wisp: this is the follow-up you scheduled at … Carry on from where this conversation left off.)": who set it, and
/// what comes after.
fn note(prompt: &str) -> Option<(&str, &str)> {
    let rest = prompt.strip_prefix("(wisp: this is the follow-up ")?;
    let (who, rest) = rest.split_once(" scheduled at ")?;
    let (_, rest) = rest.split_once("Carry on from where this conversation left off.")?;
    let (_, words) = rest.split_once(')')?;
    Some((who, words.trim_start()))
}

/// The first sentence, short enough for a line, and what comes after it.
#[must_use]
pub fn first(words: &str) -> (String, &str) {
    let words = words.trim();
    let words = words.strip_prefix("wisp: ").unwrap_or(words);
    let line = words.lines().next().unwrap_or_default();
    let mut inside = 0_i32;
    let ends = |(i, c): (usize, char)| {
        inside += i32::from(c == '(') - i32::from(c == ')');
        let after = line[i + c.len_utf8()..].chars().next();
        (matches!(c, ':' | '.' | '!' | '?') && inside <= 0 && after.is_none_or(char::is_whitespace)).then_some(i)
    };
    let cut = line.char_indices().find_map(ends).unwrap_or(line.len());
    let rest = words[cut..].trim_start_matches([':', '.', '!', '?']).trim();
    let mut name: String = line[..cut].trim().to_owned();
    if name.chars().count() > 90 {
        return (format!("{}\u{2026}", name.chars().take(89).collect::<String>().trim_end()), words);
    }
    if let Some(f) = name.chars().next() {
        name = f.to_uppercase().chain(name.chars().skip(1)).collect();
    }
    (name, rest)
}

#[cfg(test)]
mod tests {
    use super::{Who, first, of};
    use serde_json::json;

    #[test]
    fn only_your_own_messages_are_yours() {
        let who = |by: &str| of(&json!({ "by": by, "prompt": "Fix it" }));
        for by in ["", "user", "step"] {
            assert_eq!(who(by), (Who::You, "Fix it".to_owned()));
        }
        assert_eq!(who("channel:github").0, Who::By("from Github".to_owned()));
        assert_eq!(who("task:9f").0, Who::Task("9f".to_owned()));
        assert_eq!(who("workflow").0, Who::Wisp);
        assert_eq!(who("compact"), (Who::Shorter, String::new()));
    }

    #[test]
    fn a_call_that_is_over_still_reads_as_it_was_said() {
        let was = json!({ "ext": { "wisp.call": { "seconds": 9 } } });
        let on = |of: &serde_json::Value, p: &str| super::on_call(of, &json!({ "prompt": p }));
        assert!(on(&was, "[spoken] Hi") && on(&was, "[the call starts] The user just called") && on(&was, "[helper tests] Done"));
        assert!(!on(&was, "Fix it"), "typed once it was over");
        assert!(!on(&json!({}), "[spoken] Hi"), "you wrote that in a task that was no call");
    }

    #[test]
    fn a_call_reads_as_it_was_said() {
        let you = |p: &str| assert_eq!(super::heard(p), (Who::You, "How is it going?".to_owned()), "{p}");
        you("[spoken] How is it going?\n[helpers] the task: working; tests: done");
        you("[spoken, over you: they heard you only up to \u{201c}I am\u{201d}] How is it going?");
        you("How is it going?");
        you("[spoken] How is it going?\n[helpers] tests: done\n[files] The user put on the call: a.png (image/png) at /f/a.png");
        let alone = "[no words] The user put something on the call.\n[files] The user put on the call: a.png (image/png) at /f/a.png";
        assert_eq!(super::heard(alone), (Who::You, String::new()), "only the file is shown");
        assert_eq!(super::heard("[helper tests] It's done. All pass"), (Who::Wisp, "tests: It's done. All pass".to_owned()));
        assert_eq!(super::heard("[the call starts] The user just called").1, "You called");
    }

    #[test]
    fn a_check_in_loses_wisps_note_with_or_without_its_row() {
        let p =
            "(wisp: this is the follow-up you scheduled at 03:25 for 03:37. Carry on from where this conversation left off.)\n\nLook at CI";
        assert_eq!(of(&json!({ "by": "later", "prompt": p })), (Who::Check(String::new()), "Look at CI".to_owned()));
        let row = json!({ "by": "later", "prompt": p, "ext": { "wisp.later": { "checkIn": { "by": "agent", "waitingOn": "CI on #7", "text": "Look" } } } });
        assert_eq!(of(&row), (Who::Check("CI on #7".to_owned()), "Look".to_owned()));
        let mine = p.replace("follow-up you", "follow-up the user");
        assert_eq!(of(&json!({ "by": "later", "prompt": mine })).0, Who::By("sent on a schedule".to_owned()));
    }

    #[test]
    fn a_notice_is_named_by_its_first_sentence() {
        assert_eq!(first("Subagents finished. Review them\n\nx"), ("Subagents finished".to_owned(), "Review them\n\nx"));
        assert_eq!(first("wisp: the workflow qa ended done (run 1)").0, "The workflow qa ended done (run 1)");
        assert_eq!(first("Checks passed on https://a.b/c: 11 passed").0, "Checks passed on https://a.b/c");
        assert_eq!(first("Checks passed on PR #1 (release: 1.0): 11 passed").0, "Checks passed on PR #1 (release: 1.0)");
        let long = "a ".repeat(80);
        assert_eq!(first(&long).1, long.trim(), "a cut name keeps all its words below");
        assert_eq!(first(""), (String::new(), ""));
    }
}
