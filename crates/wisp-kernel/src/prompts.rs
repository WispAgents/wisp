//! `contributes.prompts` (ADR-0288): what a plugin tells every agent, and what it does to a prompt of yours before it
//! goes: other words for it, words after it, or no. Declared, so its card can say all of it.

use serde_json::Value;

use crate::manifest_check::{Problems, unknown_keys};

/// The most rules one plugin has, and the longest text in one.
pub const RULES: usize = 20;
pub const TEXT: usize = 4_000;
/// What a rule does with a prompt that matches: one of them.
pub const DOES: [&str; 3] = ["replace", "add", "refuse"];

fn text_ok(v: &Value, most: usize) -> bool {
    v.as_str().is_some_and(|t| !t.trim().is_empty() && t.len() <= most && !t.chars().any(|c| c.is_control() && c != '\n' && c != '\t'))
}

pub(crate) fn check(prompts: &Value, p: &mut Problems) {
    let at = "contributes.prompts";
    let Some(all) = prompts.as_object() else { return p.add(at, "must be { tell, rules }") };
    unknown_keys(all, &["tell", "rules"], at, p);
    if all.get("tell").is_some_and(|t| !text_ok(t, TEXT)) {
        p.add(format!("{at}.tell"), format!("must be 1 to {TEXT} characters: what every agent is told"));
    }
    let Some(rules) = all.get("rules") else { return };
    let Some(list) = rules.as_array().filter(|l| l.len() <= RULES) else {
        return p.add(format!("{at}.rules"), format!("must be a list of up to {RULES} of {{ match, replace | add | refuse }}"));
    };
    for (i, rule) in list.iter().enumerate() {
        let at = format!("{at}.rules[{i}]");
        let Some(rule) = rule.as_object() else {
            p.add(at, "must be { match, replace | add | refuse }");
            continue;
        };
        unknown_keys(rule, &["match", "replace", "add", "refuse"], &at, p);
        if !rule.get("match").is_some_and(|m| text_ok(m, 500)) {
            p.add(format!("{at}.match"), "must be a regular expression of up to 500 characters: the prompts it's for");
        }
        let does: Vec<&str> = DOES.into_iter().filter(|k| rule.contains_key(*k)).collect();
        match does[..] {
            // with nothing in its place, what matched is left out
            ["replace"] if rule["replace"] == "" => {}
            [k] if text_ok(&rule[k], TEXT) => {}
            [k] => p.add(format!("{at}.{k}"), format!("must be 1 to {TEXT} characters")),
            _ => p.add(at, "needs one of replace, add and refuse"),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::{Value, json};

    fn wrong(prompts: &Value) -> Vec<String> {
        let m = json!({ "wispPlugin": 1, "id": "user.a", "version": "1.0.0", "api": "^1", "contributes": { "prompts": prompts } });
        crate::Manifest::from_value(m).err().map(|e| vec![e.message]).unwrap_or_default()
    }

    #[test]
    fn a_rule_has_one_thing_to_do() {
        let none: [&str; 0] = [];
        let rule = |r: Value| json!({ "rules": [r] });
        assert_eq!(wrong(&json!({ "tell": "Write tests first.", "rules": [{ "match": "^ship it$", "replace": "Open a PR" }] })), none);
        for bad in [
            json!("Be nice"),
            json!({ "tell": "" }),
            rule(json!({ "match": "x" })),
            rule(json!({ "match": "x", "add": "a", "refuse": "b" })),
            rule(json!({ "refuse": "no" })),
            rule(json!({ "match": "x", "run": "rm" })),
        ] {
            assert_eq!(wrong(&bad).len(), 1, "{bad}");
        }
    }
}
