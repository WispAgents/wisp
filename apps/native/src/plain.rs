//! What a program or the wisp said for a machine, said for a person. Only words known by heart are changed: the rest is
//! shown as it came.

use serde_json::Value;
use wisp_view::model::s;

/// What a program ended by a signal says.
pub const STOPPED: &str = "It was stopped.";

/// A workflow step's title without its ids: "sweep · Try it · try[way=small]" is "sweep · Try it · small".
#[must_use]
pub fn step(title: &str) -> Option<String> {
    let (of, id) = title.rsplit_once(" · ")?;
    if !of.contains(" · ") || id.contains(char::is_whitespace) && !id.contains('[') {
        return None;
    }
    let Some((_, with)) = id.split_once('[') else { return Some(of.to_owned()) };
    let each: Vec<&str> = with.trim_end_matches(']').split(", ").map(|x| x.split_once('=').map_or(x, |x| x.1)).collect();
    Some(format!("{of} · {}", each.join(", ")))
}

/// "claude: claude gave no verdict" names its reviewer twice: once is enough.
fn once(x: &str) -> String {
    const WHO: [&str; 7] = ["the reviewer", "claude", "codex", "gemini", "opencode", "cursor", "grok"];
    let mut out = String::with_capacity(x.len());
    let mut from = 0;
    for (i, _) in x.match_indices(": ") {
        if i >= from
            && let Some(who) = WHO.iter().find(|w| x[from..i].ends_with(**w))
            && x[i + 2..].strip_prefix(who).is_some_and(|r| r.starts_with(' '))
        {
            out.push_str(&x[from..i - who.len()]);
            from = i + 2;
        }
    }
    out.push_str(&x[from..]);
    out
}

/// The words as you'd read them.
#[must_use]
pub fn plain(x: &str) -> String {
    const SWAPS: [(&str, &str); 8] = [
        (" answered without a verdict (MET or NOT MET)", " gave no clear yes or no"),
        (" gave no verdict (its last line wasn't APPROVE or CHANGES: …)", " didn't say whether it approves"),
        (
            "no commands: give checks.run, the project a test command, or package.json a test script",
            "There's no test command. Give the project one to run its tests here",
        ),
        ("skipped by the user", "You skipped it"),
        ("The goal can't be judged: ", "The goal couldn't be checked: "),
        ("The work isn't sent back for that. Fix the judge (or set the goal's judges), then check it again.", "The work stays as it is."),
        ("What the reviewers said:\n", ""),
        ("What the reviewers said: ", ""),
    ];
    let mut out = SWAPS.iter().fold(once(x), |o, (from, to)| if o.contains(from) { o.replace(from, to) } else { o });
    if let Some((a, b)) = out.split_once("retry a step (wisp workflows edit ") {
        out = format!("{a}try a step again{}", b.split_once(')').map_or("", |x| x.1));
    }
    if let Some((a, _)) = out.split_once("; workflows edit {") {
        out = format!("{a}. Retry a step and it goes on from there");
    }
    if matches!(out.as_str(), "stopped" | "the run was stopped") {
        return "You stopped it".to_owned();
    }
    out = out.replace("yes or no\nThe", "yes or no.\nThe");
    if let Some(i) = out.find("API Error: ") {
        out = format!("{}{}", &out[..i], api(&out[i + 11..]));
    }
    if out == "a task it needs failed" {
        return "Skipped: a step before it failed".to_owned();
    }
    // the answer it gave instead is in the step's own task
    if let Some((what, _)) = out.strip_prefix("its output needs ").and_then(|x| x.split_once(" (it gave ")) {
        return format!("Its answer left out {what}");
    }
    if out.starts_with("No device \"") {
        return "That phone isn't on this computer any more.".to_owned();
    }
    if let Some(name) = out.trim().strip_suffix(": not found").filter(|p| p.starts_with('/') && !p.contains(char::is_whitespace)) {
        return named(format!("{} isn't on this computer.", name.rsplit('/').next().unwrap_or(name)));
    }
    named(ended(&out).unwrap_or(out))
}

/// `claude isn't in the sandbox`: an agent by its name, where a sentence starts with it.
fn named(x: String) -> String {
    const AGENTS: [(&str, &str); 7] = [
        ("claude ", "Claude Code "),
        ("codex ", "Codex "),
        ("cursor ", "Cursor "),
        ("opencode ", "OpenCode "),
        ("grok ", "Grok "),
        ("copilot ", "Copilot "),
        ("antigravity ", "Antigravity "),
    ];
    AGENTS.iter().fold(x, |x, (id, name)| {
        let x = x.strip_prefix(id).map(|rest| format!("{name}{rest}")).unwrap_or(x);
        if x.contains(id) { [": ", "\n", ". "].iter().fold(x, |x, at| x.replace(&format!("{at}{id}"), &format!("{at}{name}"))) } else { x }
    })
}

/// `529 {"type":"error","error":{"type":"overloaded_error"}}`: what it means, its code, and what follows it.
fn api(x: &str) -> String {
    let Some((code, rest)) = x.split_once(' ').filter(|(c, _)| c.chars().all(|d| d.is_ascii_digit())) else { return x.to_owned() };
    let mut read = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    let Some(Ok(v)) = read.next().filter(|v| v.as_ref().is_ok_and(Value::is_object)) else { return format!("{rest} ({code})") };
    let after = &rest[read.byte_offset()..];
    let e = v.get("error").unwrap_or(&v);
    let said = match s(e, "type") {
        "overloaded_error" => "Its servers are full right now",
        "rate_limit_error" => "It was asked too much at once",
        "authentication_error" => "It turned the account away",
        "api_error" if s(e, "message").is_empty() => "Its servers had an error",
        _ if s(e, "message").is_empty() => "Its servers answered with an error",
        _ => s(e, "message").trim_end_matches('.'),
    };
    // the number helps only where the words don't say it all
    if matches!(s(e, "type"), "overloaded_error" | "rate_limit_error") {
        format!("{said}.{after}")
    } else {
        format!("{said} ({code}).{after}")
    }
}

/// "claude exited with code 1", and nothing else.
fn ended(x: &str) -> Option<String> {
    let (who, how) = x.trim().split_once(" exited with ")?;
    if who.contains(char::is_whitespace) || how.contains('\n') || how.contains(". ") {
        return None;
    }
    Some(how.strip_prefix("code ").map_or_else(|| STOPPED.to_owned(), |n| format!("It ended without saying why (code {n}).")))
}

/// "on Cloud", and "in the sandbox" for one.
#[must_use]
pub fn on(place: &str) -> String {
    if place == "Sandbox" { "in the sandbox".to_owned() } else { format!("on {place}") }
}

impl crate::App {
    /// Another computer's wisp says "this computer" of itself: here it goes by its name.
    #[must_use]
    pub fn as_there(&self, id: &str, said: String) -> String {
        if self.machine_of(id).is_some() { said.replace("on this computer", &on(&self.where_is(id))) } else { said }
    }
}

#[cfg(test)]
mod tests {
    use super::{plain, step};

    #[test]
    fn a_steps_title_has_no_ids() {
        assert_eq!(step("sweep · Try it · try[way=small]").as_deref(), Some("sweep · Try it · small"));
        assert_eq!(step("check-links · Fix the links · fix").as_deref(), Some("check-links · Fix the links"));
        assert_eq!(step("Scout · Check-in"), None);
    }

    #[test]
    fn a_machines_words_are_said_for_a_person() {
        let full = r#"API Error: 529 {"type":"error","error":{"type":"overloaded_error"}}"#;
        assert_eq!(plain(full), "Its servers are full right now.");
        let said =
            r#"API Error: 400 {"type":"error","error":{"type":"invalid_request_error","message":"The prompt is too long."}} Try less."#;
        assert_eq!(plain(said), "The prompt is too long (400). Try less.");
        assert_eq!(plain("API Error: Connection refused"), "Connection refused");
        assert_eq!(plain("claude exited with SIGTERM"), "It was stopped.");
        let run = "wisp stopped while this ran: retry a step (wisp workflows edit 01a2 --retry <step>) to pick it back up, or run it again";
        assert_eq!(plain(run), "wisp stopped while this ran: try a step again to pick it back up, or run it again");
        assert_eq!(plain("codex exited with code 1"), "It ended without saying why (code 1).");
        assert_eq!(plain("claude answered without a verdict (MET or NOT MET)"), "Claude Code gave no clear yes or no");
        assert_eq!(plain("The goal can't be judged: codex isn't here"), "The goal couldn't be checked: Codex isn't here");
        assert_eq!(plain(r#"No device "ios:FAKE": `list` gives the ids."#), "That phone isn't on this computer any more.");
        assert_eq!(plain("/opt/bin/claude: not found"), "Claude Code isn't on this computer.");
        assert_eq!(plain("its output needs areas, title (it gave {})"), "Its answer left out areas, title");
        let asked = "The review gave no verdict after 3 rounds: What the reviewers said:\nclaude: claude gave no verdict (its last line wasn't APPROVE or CHANGES: …). Keep going?";
        assert_eq!(plain(asked), "The review gave no verdict after 3 rounds: Claude Code didn't say whether it approves. Keep going?");
        for x in ["", "The server exited with code 1, so I fixed it.", "Fixed the API Error handling", "It works."] {
            assert_eq!(plain(x), x);
        }
    }
}
