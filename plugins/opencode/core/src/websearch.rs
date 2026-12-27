//! opencode 2's web search asks who may search the first time (a form: allow, another provider, off). `opencode run`
//! can't show it, cancels it and fails the turn, so a run whose user hasn't chosen carries what "Allow" picks.
//! The inline config wins over every place a choice is kept: the host adds this only when it found none.

use serde_json::{Map, Value, json};

/// JSON with `//` and `/* */` comments and trailing commas, as opencode reads its config.
fn jsonc(text: &str) -> Option<Value> {
    let mut out = String::with_capacity(text.len());
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    // where a comma waits to see whether a value follows it
    let mut comma: Option<usize> = None;
    while let Some(c) = it.next() {
        match c {
            '"' => {
                comma = None;
                out.push(c);
                while let Some(s) = it.next() {
                    out.push(s);
                    match s {
                        '\\' => out.extend(it.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if it.peek() == Some(&'/') => while it.next_if(|x| *x != '\n').is_some() {},
            '/' if it.peek() == Some(&'*') => {
                it.next();
                let mut last = ' ';
                for x in it.by_ref() {
                    if last == '*' && x == '/' {
                        break;
                    }
                    last = x;
                }
            }
            ',' => {
                comma = Some(out.len());
                out.push(c);
            }
            c if c.is_whitespace() => out.push(c),
            c => {
                if let Some(at) = comma.take().filter(|_| matches!(c, '}' | ']')) {
                    out.remove(at);
                }
                out.push(c);
            }
        }
    }
    serde_json::from_str(&out).ok()
}

/// Whether one of opencode's config files says who searches the web, `false` (nobody) included.
pub fn sets_web_search(config: &str) -> bool {
    jsonc(config).is_some_and(|c| c.get("websearch").is_some_and(|w| !w.is_null()))
}

/// Whether the choice opencode itself keeps (its database's `websearch:provider`, as JSON) is one: a provider's id,
/// `"random"` or `false`.
pub fn is_web_search_choice(stored: &str) -> bool {
    matches!(serde_json::from_str(stored), Ok(Value::String(_) | Value::Bool(false)))
}

/// `config` (a run's inline config, None: it has none) with web search on, through whichever provider opencode picks.
/// None: leave it as it is (it already says, or isn't an object). `ask`: a capped run's searches wait for the user,
/// as its fetches do.
pub fn with_web_search(config: Option<&str>, ask: bool) -> Option<String> {
    let mut c = match config.filter(|c| !c.trim().is_empty()) {
        Some(c) => jsonc(c)?.as_object()?.clone(),
        None => Map::new(),
    };
    if c.get("websearch").is_some_and(|w| !w.is_null()) {
        return None;
    }
    c.insert("websearch".into(), json!({ "provider": "random" }));
    if ask {
        let mut p = match c.remove("permission") {
            Some(Value::Object(o)) => o,
            Some(Value::String(s)) => Map::from_iter([("*".to_owned(), Value::String(s))]),
            _ => Map::new(),
        };
        if p.get("websearch") != Some(&json!("deny")) {
            p.insert("websearch".into(), json!("ask"));
        }
        c.insert("permission".into(), Value::Object(p));
    }
    Some(Value::Object(c).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(c: Option<String>) -> Value {
        c.and_then(|c| serde_json::from_str(&c).ok()).unwrap_or_default()
    }

    #[test]
    fn a_config_file_says_with_comments_and_trailing_commas_too() {
        assert!(sets_web_search(r#"{"websearch":{"provider":"exa"}}"#));
        assert!(sets_web_search("{\n // mine\n \"theme\": \"a//b\", /* , */\n \"websearch\": false,\n}\n"));
        assert!(sets_web_search("{\"instructions\":[\"a\",],\"websearch\":false}"));
        assert!(!sets_web_search("{\n // \"websearch\": false\n}"), "commented out");
        assert!(!sets_web_search(r#"{"permission":{"websearch":"ask"}}"#), "a permission isn't a provider");
        assert!(!sets_web_search(r#"{"theme":"\"websearch\": false"}"#) && !sets_web_search("not json"));
    }

    #[test]
    fn what_opencode_stored_is_a_choice_unless_its_not_one() {
        assert!(is_web_search_choice(r#""exa""#) && is_web_search_choice(r#""random""#) && is_web_search_choice("false"));
        assert!(!is_web_search_choice("null") && !is_web_search_choice("true") && !is_web_search_choice(""));
    }

    #[test]
    fn a_run_gets_a_provider_and_keeps_the_rest() {
        assert_eq!(parse(with_web_search(None, false)), json!({ "websearch": { "provider": "random" } }));
        let c = parse(with_web_search(Some(r#"{"theme":"x","permission":{"bash":"ask"}}"#), false));
        assert_eq!(c, json!({ "theme": "x", "permission": { "bash": "ask" }, "websearch": { "provider": "random" } }));
        assert_eq!(with_web_search(Some(r#"{"websearch":false}"#), false), None, "the user's own stays");
        assert_eq!(with_web_search(Some(r#"{"websearch":{"provider":"exa"}}"#), true), None);
        assert_eq!(with_web_search(Some("not json"), false), None);
    }

    #[test]
    fn a_capped_runs_searches_wait_for_the_user() {
        let c = parse(with_web_search(Some(r#"{"permission":{"webfetch":"ask"}}"#), true));
        assert_eq!(c["permission"], json!({ "webfetch": "ask", "websearch": "ask" }));
        assert_eq!(
            parse(with_web_search(Some(r#"{"permission":"allow"}"#), true))["permission"],
            json!({ "*": "allow", "websearch": "ask" })
        );
        assert_eq!(parse(with_web_search(Some(r#"{"permission":{"websearch":"deny"}}"#), true))["permission"]["websearch"], "deny");
    }
}
