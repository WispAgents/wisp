//! What plugins do with a prompt of yours before it goes (ADR-0288), decided: their rules in turn, each on what the
//! one before left.

use regex::{Regex, RegexBuilder};
use serde_json::Value;
use wisp_kernel::Manifest;

/// The longest a prompt gets by rules.
const LONGEST: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    Same,
    Words(String),
    Refused(String),
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

/// Held to a size: a pattern can't take the computer down.
pub fn pattern(p: &str) -> Result<Regex, String> {
    RegexBuilder::new(p)
        .case_insensitive(true)
        .size_limit(1 << 20)
        .build()
        .map_err(|e| e.to_string().lines().last().unwrap_or("").to_owned())
}

fn rules(m: &Manifest) -> impl Iterator<Item = &Value> {
    m.contributes.get("prompts").and_then(|p| p.get("rules")).and_then(Value::as_array).into_iter().flatten()
}

/// What it tells every agent.
pub fn tells(m: &Manifest) -> Option<&str> {
    m.contributes.get("prompts").and_then(|p| text(p, "tell"))
}

/// The prompt after every rule of these plugins, in their order.
pub fn apply<'a>(all: impl IntoIterator<Item = &'a Manifest>, prompt: &str) -> Now {
    let mut now = prompt.to_owned();
    for m in all {
        for r in rules(m) {
            let Some(re) = text(r, "match").and_then(|p| pattern(p).ok()).filter(|re| re.is_match(&now)) else { continue };
            if let Some(why) = text(r, "refuse") {
                return Now::Refused(format!("{}: {why}", m.name.as_deref().unwrap_or(&m.id)));
            }
            let next = match (text(r, "replace"), text(r, "add")) {
                (Some(to), _) => re.replace_all(&now, to).into_owned(),
                (_, Some(more)) => format!("{now}\n\n{more}"),
                _ => continue,
            };
            // one that would leave nothing to send, or far too much, does nothing
            if !next.trim().is_empty() && next.len() <= LONGEST {
                now = next;
            }
        }
    }
    if now == prompt { Now::Same } else { Now::Words(now) }
}

/// What it does, in words, for the check and for the card: all it says, as it says it.
pub(crate) fn words(m: &Manifest) -> Vec<String> {
    let mut out: Vec<String> = tells(m).map(|t| format!("Tells every agent: \u{201c}{t}\u{201d}")).into_iter().collect();
    for r in rules(m) {
        let on = text(r, "match").unwrap_or_default();
        out.extend(text(r, "refuse").map(|t| format!("Won't send a prompt of yours that has /{on}/: \u{201c}{t}\u{201d}")));
        out.extend(text(r, "add").map(|t| format!("Adds to a prompt of yours that has /{on}/: \u{201c}{t}\u{201d}")));
        out.extend(text(r, "replace").map(|t| format!("In your prompts, writes \u{201c}{t}\u{201d} for /{on}/")));
    }
    out
}

/// Patterns that aren't ones.
pub(crate) fn problems(m: &Manifest) -> Vec<String> {
    let bad = |(i, r): (usize, &Value)| pattern(text(r, "match")?).err().map(|e| format!("contributes.prompts.rules[{i}].match: {e}"));
    rules(m).enumerate().filter_map(bad).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    fn plugin(prompts: &Value) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "user.a", "name": "Mine", "version": "1.0.0", "api": "^1", "contributes": { "prompts": prompts } })).unwrap()
    }

    #[test]
    fn rules_go_in_turn_each_on_what_the_last_left() {
        let m = plugin(&json!({ "rules": [
            { "match": "^ship it$", "replace": "Run the tests, then open a pull request." },
            { "match": "\\bJIRA-(\\d+)", "replace": "https://jira.acme.dev/JIRA-$1" },
            { "match": "pull request", "add": "Write its description in French." },
            { "match": "force.?push", "refuse": "ask on #release first" },
            { "match": "^gone$", "replace": "" },
            { "match": "(", "refuse": "never" },
        ] }));
        let go = |p: &str| apply([&m], p);
        assert_eq!(go("fix the login"), Now::Same);
        assert_eq!(go("Ship it"), Now::Words("Run the tests, then open a pull request.\n\nWrite its description in French.".into()));
        assert_eq!(go("do JIRA-12"), Now::Words("do https://jira.acme.dev/JIRA-12".into()));
        assert_eq!(go("Force push it"), Now::Refused("Mine: ask on #release first".into()));
        assert_eq!(go("gone"), Now::Same, "never an empty one");
        assert_eq!(problems(&m).len(), 1);
        assert_eq!(words(&m).len(), 6);
    }
}
