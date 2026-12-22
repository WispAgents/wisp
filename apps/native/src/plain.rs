//! What a program or the wisp said for a machine, said for a person. Only words known by heart are changed: the rest is
//! shown as it came.

use serde_json::Value;
use wisp_view::model::s;

/// What a program ended by a signal says.
pub const STOPPED: &str = "It was stopped.";

/// The words as you'd read them.
#[must_use]
pub fn plain(x: &str) -> String {
    const SWAPS: [(&str, &str); 7] = [
        (" answered without a verdict (MET or NOT MET)", " gave no clear yes or no"),
        (" gave no verdict (its last line wasn't APPROVE or CHANGES: …)", " didn't say whether it approves"),
        (
            "no commands: give checks.run, the project a test command, or package.json a test script",
            "There's no test command. Give the project one to run its tests here",
        ),
        ("skipped by the user", "You skipped it"),
        ("The goal can't be judged: ", "The goal couldn't be checked: "),
        ("The work isn't sent back for that. Fix the judge (or set the goal's judges), then check it again.", "The work stays as it is."),
        ("What the reviewers said:\nthe reviewer: the reviewer", "the reviewer"),
    ];
    let mut out = SWAPS.iter().fold(x.to_owned(), |o, (from, to)| if o.contains(from) { o.replace(from, to) } else { o });
    if let Some(i) = out.find("API Error: ") {
        out = format!("{}{}", &out[..i], api(&out[i + 11..]));
    }
    if out.starts_with("No device \"") {
        return "That phone isn't on this computer any more.".to_owned();
    }
    if let Some(name) = out.trim().strip_suffix(": not found").filter(|p| p.starts_with('/') && !p.contains(char::is_whitespace)) {
        return format!("{} isn't on this computer.", name.rsplit('/').next().unwrap_or(name));
    }
    ended(&out).unwrap_or(out)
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
    format!("{said} ({code}).{after}")
}

/// "claude exited with code 1", and nothing else.
fn ended(x: &str) -> Option<String> {
    let (who, how) = x.trim().split_once(" exited with ")?;
    if who.contains(char::is_whitespace) || how.contains('\n') || how.contains(". ") {
        return None;
    }
    Some(how.strip_prefix("code ").map_or_else(|| STOPPED.to_owned(), |n| format!("It ended without saying why (code {n}).")))
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn a_machines_words_are_said_for_a_person() {
        let full = r#"API Error: 529 {"type":"error","error":{"type":"overloaded_error"}}"#;
        assert_eq!(plain(full), "Its servers are full right now (529).");
        let said =
            r#"API Error: 400 {"type":"error","error":{"type":"invalid_request_error","message":"The prompt is too long."}} Try less."#;
        assert_eq!(plain(said), "The prompt is too long (400). Try less.");
        assert_eq!(plain("API Error: Connection refused"), "Connection refused");
        assert_eq!(plain("claude exited with SIGTERM"), "It was stopped.");
        assert_eq!(plain("codex exited with code 1"), "It ended without saying why (code 1).");
        assert_eq!(plain("claude answered without a verdict (MET or NOT MET)"), "claude gave no clear yes or no");
        assert_eq!(plain(r#"No device "ios:FAKE": `list` gives the ids."#), "That phone isn't on this computer any more.");
        assert_eq!(plain("/opt/bin/claude: not found"), "claude isn't on this computer.");
        for x in ["", "The server exited with code 1, so I fixed it.", "Fixed the API Error handling", "It works."] {
            assert_eq!(plain(x), x);
        }
    }
}
