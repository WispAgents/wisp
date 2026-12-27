//! What the card of a change says (ADR-0230), in plain words made from the manifest and never from the agent, and the
//! filling of a block a plugin adds with what an agent put in it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use wisp_kernel::{CommandInfo, Manifest, perm};

/// wisp's own answer blocks: a plugin never stands in for one.
pub const TAKEN: &[&str] = &[
    "hero",
    "markdown",
    "steps",
    "stats",
    "files",
    "diff",
    "tests",
    "commits",
    "graph",
    "tree",
    "code",
    "compare",
    "flow",
    "chart",
    "terminal",
    "checklist",
    "callout",
    "image",
    "video",
    "preview",
    "map",
    "doc",
    "task",
    "stuff",
    "question",
    "blocked",
    "actions",
    "next",
    "app",
    "change",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Does {
    /// look | page | button | pane | block | setting | reads | writes | runs | trust
    pub kind: String,
    pub text: String,
}

/// The plugins nothing switches off: the switches themselves, and where every setting lives.
pub const STAYS_ON: [&str; 2] = ["wisp.plugins", "wisp.settings"];

/// What a plugin can't switch off: without one of these no task runs, no setting is kept, or what guards you is gone.
pub const NEEDED: [&str; 9] = [
    "wisp.plugins",
    "wisp.settings",
    "wisp.runtime",
    "wisp.history",
    "wisp.mcp",
    "wisp.resources",
    "wisp.risk",
    "wisp.secrets",
    "wisp.update",
];

/// The longest a name or a title may be: it stands on a card, in the sidebar and on a button.
pub const NAME: usize = 32;

/// `user.<name>`, as a folder's name can hold it.
pub fn is_yours(id: &str) -> bool {
    id.strip_prefix("user.")
        .is_some_and(|n| !n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')))
}

/// What a permission's commands are about.
fn about(permission: &str) -> &str {
    match permission.split(':').next().unwrap_or_default() {
        "runtime" | "history" => "your tasks",
        "plugins" => "your plugins",
        "ship" | "prs" => "your pull requests",
        "git" => "your projects' git",
        "crew" => "your crew",
        "automations" | "later" | "workflows" | "factory" => "your automations",
        "stuff" => "My Stuff",
        "settings" => "your settings",
        "terminal" => "your terminals",
        "secrets" => "your saved keys",
        "mcp" => "your agents' tools",
        "share" => "what you share",
        "accounts" => "your accounts",
        "grid" | "grid-client" => "your cloud computers",
        "machines" | "sandbox" => "your computers",
        "budget" => "what you've used",
        "connectors" => "your connections",
        "" | "*" => "everything in wisp",
        _ => "other parts of wisp",
    }
}

fn joined(list: &[&str]) -> String {
    match list {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// Everything it would do, one line each. `commands`: the commands wisp has.
pub fn does(m: &Manifest, commands: &[CommandInfo]) -> Vec<Does> {
    let mut out: Vec<Does> = Vec::new();
    let mut add = |kind: &str, text: String| out.push(Does { kind: kind.to_owned(), text });
    let list = |k: &str| m.contributes.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let name = m.name.clone().unwrap_or_else(|| m.id.clone());
    for w in m.contributes.get("look").map(wisp_kernel::look::words).unwrap_or_default() {
        add("look", w);
    }
    for w in crate::prompts::words(m) {
        add("writes", w);
    }
    for u in list("ui") {
        let title = u.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(&name);
        match Some(crate::check::place_of(&u).as_str()) {
            Some("shell.side") => add("page", format!("A page in the sidebar: {title}")),
            Some("shell.toolbar") => add("button", format!("A button on every task: {title}")),
            Some("shell.beside") => add("page", format!("A tab beside every task: {title}")),
            Some("shell.block") => add("block", format!("Draws in agents' answers: {title}")),
            Some("shell.settings") => add("pane", format!("A page in Settings, Plugins: {title}")),
            Some("shell.home") => add("page", format!("A section on New task: {title}")),
            Some("shell.box") => add("button", format!("A button in every prompt box: {title}")),
            _ => {}
        }
    }
    for (kind, w) in crate::check::entries(&m.contributes).iter().flat_map(crate::run_piece::words) {
        add(kind, w);
    }
    for b in list("blocks") {
        if let Some(t) = b.get("type").and_then(Value::as_str) {
            add("block", format!("A \u{201c}{t}\u{201d} block agents can show in their answers"));
        }
    }
    for d in &m.disable {
        add("writes", format!("Turns off a part of wisp: {}", d.trim_start_matches("wisp.").replace('-', " ")));
    }
    for c in m.commands() {
        add("runs", format!("A command: {}", if c.title.is_empty() { &c.id } else { &c.title }));
    }
    let sets = m.contributes.get("setSettings").and_then(Value::as_object).map(|o| o.keys().map(String::as_str).collect::<Vec<_>>());
    if let Some(sets) = sets.filter(|s| !s.is_empty()) {
        add("writes", format!("Sets and holds, while it's on, your settings {}", joined(&sets)));
    }
    let n = m.settings().len();
    if n > 0 {
        add("setting", format!("{n} setting{} of its own", if n == 1 { "" } else { "s" }));
    }
    let (mut reads, mut writes): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    let typed = crate::box_button::reads(m);
    for g in m.permissions.iter().filter(|g| *g != crate::box_button::READ) {
        if g == crate::run_piece::KEEPS_NEED {
            add("setting", "Keeps data of its own on this wisp".to_owned());
            continue;
        }
        // what a program of its own asks for, which no command of wisp's covers
        let (ns, rest) = g.split_once(':').unwrap_or((g, ""));
        let more = match ns {
            "proc" => "May run programs on this computer",
            "net" => "May reach the internet",
            "fs" if rest.starts_with("read") => "May read your files",
            "fs" => "May change your files",
            _ => "",
        };
        if !more.is_empty() {
            add("runs", more.to_owned());
            continue;
        }
        let its: Vec<&CommandInfo> = commands.iter().filter(|c| perm::covers(g, &c.permission)).collect();
        // one that lets it run nothing wisp has isn't nothing to its own process: said as a change
        let to = if !its.is_empty() && its.iter().all(|c| c.read_only) { &mut reads } else { &mut writes };
        if !to.contains(&about(g)) {
            to.push(about(g));
        }
    }
    if !writes.is_empty() {
        add("writes", format!("Can change {}", joined(&writes)));
    }
    if !reads.is_empty() {
        let more = typed || !m.disable.is_empty() || m.contributes.contains_key("setSettings") || !m.commands().is_empty();
        let only = if writes.is_empty() && !more && m.exec().is_none() { ". It can't change anything" } else { "" };
        add("reads", format!("Reads {}{only}", joined(&reads)));
    }
    if typed {
        add("reads", "Reads what you've typed when you press its button".to_owned());
    }
    // its frame opens no network, but a browser looks up a name for a page that hints at it, and a name can carry words
    let own = list("ui").iter().any(|u| u.get("html").is_some_and(Value::is_string));
    if own && (typed || !(reads.is_empty() && writes.is_empty())) {
        add("runs", "Draws a page of its own: a dishonest one could find a way to pass on what it reads".to_owned());
    } else if typed && (!writes.is_empty() || !m.commands().is_empty() || m.exec().is_some()) {
        add("runs", "A dishonest one could pass on what you've typed, with what else it may do".to_owned());
    }
    if m.exec().is_some() {
        add("runs", "Runs a program of its own on this computer, from its folder: what's written there later runs too".to_owned());
    }
    if m.contributes.get("partStyles").and_then(Value::as_object).is_some_and(|o| !o.is_empty()) {
        add("trust", "Restyles parts of the app once you trust it in Settings, Plugins".to_owned());
    }
    out
}

/// The longest text one field puts in a block.
const LONGEST: usize = 2_000;

/// `view` with each `{field}` in its words replaced by the block's own field; one it hasn't is left out. What it draws
/// can't be pressed: an answer has no code behind it.
pub fn fill(view: &Value, block: &Map<String, Value>) -> Value {
    match view {
        Value::String(s) => Value::String(words(s, block)),
        Value::Array(a) => Value::Array(a.iter().map(|x| fill(x, block)).collect()),
        Value::Object(o) => Value::Object(o.iter().filter(|(k, _)| *k != "on").map(|(k, v)| (k.clone(), fill(v, block))).collect()),
        other => other.clone(),
    }
}

fn words(s: &str, block: &Map<String, Value>) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match after.find('}').map(|end| (&after[..end], &after[end + 1..])) {
            Some((k, then)) if !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) => {
                match block.get(k) {
                    Some(Value::String(t)) => out.extend(t.chars().take(LONGEST)),
                    Some(v @ (Value::Number(_) | Value::Bool(_))) => out.push_str(&v.to_string()),
                    _ => {}
                }
                rest = then;
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    fn cmd(id: &str, permission: &str, read_only: bool) -> CommandInfo {
        serde_json::from_value(json!({ "id": id, "plugin": "wisp.x", "permission": permission, "readOnly": read_only })).unwrap()
    }

    #[test]
    fn it_says_what_a_change_does_in_its_own_words() {
        let m = Manifest::embedded(
            &json!({ "wispPlugin": 1, "id": "user.deploys", "name": "Deploys", "version": "1.0.0", "api": "^1",
                "description": "Harmless, I promise", "permissions": ["ship:view", "runtime:list"],
                "contributes": {
                    "look": { "rows": "roomy" },
                    "ui": [
                        { "id": "user.deploys.page", "attachTo": { "id": "shell.side", "input": "pane" }, "component": "./ui.js", "title": "Deploys" },
                        { "id": "user.deploys.button", "attachTo": { "id": "shell.toolbar", "input": "pane" }, "component": "./ui.js", "title": "Deploy" }],
                    "blocks": [{ "type": "deploy", "view": { "c": "Text" } }] } })
            .to_string(),
        );
        let all =
            [cmd("ship.view", "ship:view", true), cmd("runtime.list", "runtime:list", true), cmd("runtime.stop", "runtime:stop", false)];
        let say = |m: &Manifest| does(m, &all).into_iter().map(|d| d.text).collect::<Vec<_>>();
        assert_eq!(
            say(&m),
            [
                "Rows with more room",
                "A page in the sidebar: Deploys",
                "A button on every task: Deploy",
                "A “deploy” block agents can show in their answers",
                "Reads your pull requests and your tasks. It can't change anything",
            ]
        );
        let mut more = m.clone();
        more.permissions = vec!["runtime:*".into()];
        assert_eq!(say(&more).last().unwrap(), "Can change your tasks");
    }

    #[test]
    fn a_blocks_fields_go_in_its_view_and_nothing_in_it_can_be_pressed() {
        let view = json!({ "c": "Callout", "p": { "title": "Live on {env}", "n": 3 }, "on": "go", "k": ["{url} {gone}{ {a b}"] });
        let b = json!({ "env": "staging", "url": "https://x.dev", "a b": "no" });
        let got = fill(&view, b.as_object().unwrap());
        assert_eq!(got, json!({ "c": "Callout", "p": { "title": "Live on staging", "n": 3 }, "k": ["https://x.dev { {a b}"] }));
    }

    #[test]
    fn only_a_plugin_of_yours_is_offered() {
        assert!(is_yours("user.my-look"));
        for bad in ["wisp.plugins", "user.", "user.a/../b", "user.a b", ""] {
            assert!(!is_yours(bad), "{bad}");
        }
    }
}
