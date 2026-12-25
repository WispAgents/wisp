//! `wisp_command` (ADR-0246): a task's agent isn't listed one tool per catalogue command (~185 names, ~3,000 tokens in
//! front of every task's first word), it finds and runs them through this one. A call that names a command becomes that
//! command's own tool call before anything is checked, so what refuses or asks for the tool does it here too.

use std::fmt::Write as _;

use serde_json::{Map, Value};

use crate::dispatch::Extra;
use crate::generated::tool_name;

pub const NAME: &str = "wisp_command";

/// The commands an agent's instructions name: listed as tools of their own.
const LISTED: [&str; 3] = ["workflows_run", "workflows_status", "workflows_stop"];

/// How many commands a search answers with their arguments; the rest by name.
const SHOWN: usize = 5;

pub const RAW: &str = r#"{"name":"wisp_command","description":"Find and run any wisp command that isn't a tool of its own here: crew, later, stuff, machines, workflows, automations, connectors, plugins, goals, events and the tasks themselves (names like crew_get or runtime_rename). Pass find to search them with their arguments, name (and args) to run one, nothing to list them all.","inputSchema":{"type":"object","properties":{"find":{"type":"string","description":"words to look for in the commands' names and descriptions"},"name":{"type":"string","description":"the command to run, e.g. crew_get"},"args":{"type":"object","description":"its arguments, as find shows them"}}}}"#;

/// Whether the generated tool `name` is reached through `wisp_command` rather than listed.
pub fn folds(name: &str) -> bool {
    !LISTED.contains(&name)
}

/// What a `wisp_command` call is.
#[derive(Debug, PartialEq)]
pub enum Asked {
    /// a command's own tool, called with these arguments
    Run(String, Map<String, Value>),
    /// what it answers itself, and whether that is an error
    Say(String, bool),
}

/// `offered`: the folded commands this agent may call.
pub fn asked(mut args: Map<String, Value>, offered: &[&Extra]) -> Asked {
    let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    if let Some(name) = text(args.get("name")) {
        // `crew.get` is the same command's id
        let tool = tool_name(name.strip_prefix("mcp__wisp__").unwrap_or(&name));
        if !offered.iter().any(|e| e.name == tool) {
            let near = find(&tool.replace('_', " "), offered);
            return Asked::Say(format!("There's no command {name} for you here. {near}"), true);
        }
        return match args.remove("args") {
            None | Some(Value::Null) => Asked::Run(tool, Map::new()),
            Some(Value::Object(a)) => Asked::Run(tool, a),
            Some(_) => Asked::Say(format!("args is an object of {tool}'s fields."), true),
        };
    }
    match text(args.get("find")) {
        Some(words) => Asked::Say(find(&words, offered), false),
        None => Asked::Say(offered.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join("\n"), false),
    }
}

/// The commands with every word of `words`, else those with the most of them; a word in the name counts double.
fn find(words: &str, offered: &[&Extra]) -> String {
    let words: Vec<String> = words.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let mut hits: Vec<(usize, &Extra)> = offered
        .iter()
        .map(|e| {
            let (name, raw) = (e.name.to_lowercase(), e.raw.to_lowercase());
            let score = words.iter().map(|w| if name.contains(w.as_str()) { 2 } else { usize::from(raw.contains(w.as_str())) }).sum();
            (score, *e)
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    if hits.is_empty() {
        return "No command matches. Call wisp_command with nothing to list them all.".into();
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    let mut out = String::from("Commands that match, with their arguments (run one with name and args):");
    for (_, e) in hits.iter().take(SHOWN) {
        let _ = write!(out, "\n{}", e.raw);
    }
    if hits.len() > SHOWN {
        let more: Vec<&str> = hits.iter().skip(SHOWN).take(25).map(|(_, e)| e.name.as_str()).collect();
        let _ = write!(out, "\nAlso: {}", more.join(", "));
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use serde_json::json;
    use wisp_mcp_api::Audience;

    use super::*;
    use crate::table::OwnFlags;

    fn extra(name: &str, about: &str) -> Extra {
        let raw = json!({ "name": name, "description": about, "inputSchema": { "type": "object" } }).to_string();
        Extra { name: name.into(), raw, audience: Audience::Both, flags: OwnFlags::default(), folded: true }
    }

    fn ask(args: Value, all: &[Extra]) -> Asked {
        let Value::Object(m) = args else { panic!("an object") };
        asked(m, &all.iter().collect::<Vec<_>>())
    }

    #[test]
    fn a_named_command_is_its_own_tool_call_by_tool_name_or_id() {
        let all = [extra("crew_get", "One member"), extra("later_list", "What waits")];
        for name in ["crew_get", "crew.get", "mcp__wisp__crew_get"] {
            let Asked::Run(tool, args) = ask(json!({ "name": name, "args": { "id": "a" } }), &all) else { panic!("{name} runs") };
            assert_eq!((tool.as_str(), Value::Object(args)), ("crew_get", json!({ "id": "a" })));
        }
        assert_eq!(ask(json!({ "name": "later_list" }), &all), Asked::Run("later_list".into(), Map::new()));
        assert!(matches!(ask(json!({ "name": "crew_get", "args": "a" }), &all), Asked::Say(_, true)));
    }

    #[test]
    fn a_command_it_isnt_offered_is_refused_with_the_nearest() {
        let all = [extra("crew_get", "One member")];
        let Asked::Say(said, true) = ask(json!({ "name": "crew_delete" }), &all) else { panic!("refused") };
        assert!(said.contains("no command crew_delete") && said.contains("crew_get"), "{said}");
    }

    #[test]
    fn find_shows_the_best_with_their_arguments_and_nothing_lists_them_all() {
        let mut all: Vec<Extra> = (0..9).map(|i| extra(&format!("stuff_{i}"), "something about a member")).collect();
        all.push(extra("crew_member", "One of the crew"));
        let Asked::Say(said, false) = ask(json!({ "find": "crew member" }), &all) else { panic!("answers") };
        assert!(said.lines().nth(1).unwrap().contains("\"crew_member\"") && said.contains("inputSchema"), "{said}");
        assert!(said.contains("Also: stuff_4"), "{said}");
        let Asked::Say(list, false) = ask(json!({}), &all) else { panic!("lists") };
        assert_eq!(list.lines().count(), 10);
        assert!(matches!(ask(json!({ "find": "zebra" }), &all), Asked::Say(s, false) if s.contains("No command matches")));
    }
}
