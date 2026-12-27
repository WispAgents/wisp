//! A plugin's own code that runs while the app is open (ADR-0283): the `shell.run` entry of `contributes.ui`, with the
//! actions people find in Search, on a key and in a task's menu, and what it hears of.

use serde_json::{Map, Value};

use crate::look::line_ok;
use crate::manifest_check::{Problems, unknown_keys};

/// Where such code is attached.
pub const RUN: &str = "shell.run";
/// What it may hear of: a task's change, told as it happens. Each needs [`HEARS_NEED`].
pub const HEARS: [&str; 4] = ["task.started", "task.asks", "task.done", "task.failed"];
/// The permission hearing of tasks takes.
pub const HEARS_NEED: &str = "runtime:list";
/// Where it may put a few words of its own: on a task's row, under a task's last answer, under the prompt box (ADR-0286).
pub const SHOWS: [&str; 3] = ["mark", "under", "foot"];
/// The steps of an agent it may draw, by what they do.
pub const STEPS: [&str; 6] = ["read", "edit", "run", "search", "web", "tool"];
/// The permission drawing what an agent wrote or did takes: its code is given the words.
pub const DRAWS_NEED: &str = "runtime:turns";
/// The most kinds of code one plugin draws.
pub const DRAWS: usize = 20;
/// The keys only such an entry has.
const OWN: [&str; 6] = ["actions", "hears", "shows", "draws", "steps", "adds"];
/// The most actions one plugin has.
pub const ACTIONS: usize = 20;

/// Whether `key` is one an action may have: a sign or a letter you press by itself. A digit picks an answer.
#[must_use]
pub fn key_ok(key: &str) -> bool {
    let mut c = key.chars();
    c.next().is_some_and(|c| c.is_ascii_graphic() && !c.is_ascii_digit()) && c.next().is_none()
}

/// A language as a code block names it. `wisp` is the app's own.
pub fn lang_ok(l: &str) -> bool {
    l != "wisp" && (1..=30).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-+#.".contains(&b))
}

fn id_ok(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(crate) fn check(x: &Map<String, Value>, at: &str, p: &mut Problems) {
    let place = x.get("attachTo").and_then(|a| a.get("id").or(Some(a)).and_then(Value::as_str)).unwrap_or_default();
    if place.split(':').next() != Some(RUN) {
        for k in OWN.into_iter().filter(|k| x.contains_key(*k)) {
            p.add(format!("{at}.{k}"), format!("only code that runs by itself ({RUN}) has them"));
        }
        return;
    }
    if x.contains_key("html") {
        p.add(format!("{at}.html"), format!("{RUN} shows nothing: give it a component"));
    }
    let some = |k: &str| x.get(k).is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()));
    if x.get("adds").is_some_and(|a| a != &Value::Bool(true)) {
        p.add(format!("{at}.adds"), "is true, or left out: whether its code adds actions as it runs");
    }
    if !OWN.into_iter().any(some) {
        p.add(at, "never runs: give it actions, something it hears, or something it shows or draws");
    }
    for (k, all) in [("hears", &HEARS[..]), ("shows", &SHOWS[..]), ("steps", &STEPS[..])] {
        match x.get(k).map(Value::as_array) {
            None => {}
            Some(Some(l)) if l.iter().all(|h| h.as_str().is_some_and(|h| all.contains(&h))) => {}
            Some(_) => p.add(format!("{at}.{k}"), format!("must be a list of {}", all.join(", "))),
        }
    }
    match x.get("draws").map(Value::as_array) {
        None => {}
        Some(Some(l)) if l.len() <= DRAWS && l.iter().all(|h| h.as_str().is_some_and(lang_ok)) => {}
        Some(_) => {
            p.add(format!("{at}.draws"), format!("must be a list of up to {DRAWS} languages of a code block (\"explain\", \"csv\")"));
        }
    }
    match x.get("actions").map(Value::as_array) {
        None => {}
        Some(None) => p.add(format!("{at}.actions"), "must be a list of {id, title, key, slash, task, words}"),
        Some(Some(l)) => actions(l, &format!("{at}.actions"), p),
    }
}

fn actions(list: &[Value], at: &str, p: &mut Problems) {
    if list.len() > ACTIONS {
        p.add(at, format!("{} actions: {ACTIONS} at most", list.len()));
    }
    let (mut ids, mut keys, mut slashes): (Vec<&str>, Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new(), Vec::new());
    for (i, a) in list.iter().enumerate() {
        let at = format!("{at}[{i}]");
        let Some(a) = a.as_object() else {
            p.add(at, "must be {id, title, key, slash, task, words}");
            continue;
        };
        unknown_keys(a, &["id", "title", "key", "slash", "task", "words"], &at, p);
        match a.get("id").and_then(Value::as_str) {
            Some(id) if id_ok(id) && !ids.contains(&id) => ids.push(id),
            Some(id) if ids.contains(&id) => p.add(format!("{at}.id"), format!("another action is called {id}")),
            _ => p.add(format!("{at}.id"), "must be a short name in lowercase (write-standup)"),
        }
        if !a.get("title").is_some_and(|t| line_ok(t, 40)) {
            p.add(format!("{at}.title"), "must be one line of 1 to 40 letters: what it does, as Search shows it");
        }
        if let Some(k) = a.get("key") {
            match k.as_str() {
                Some(k) if keys.contains(&k) => p.add(format!("{at}.key"), format!("another action has {k}")),
                Some(k) if key_ok(k) => keys.push(k),
                _ => p.add(format!("{at}.key"), "must be one letter or sign (\"w\", \"W\" with Shift, \";\"), not a digit"),
            }
        }
        if let Some(k) = a.get("slash") {
            match k.as_str() {
                Some(k) if slashes.contains(&k) => p.add(format!("{at}.slash"), format!("another action is /{k}")),
                Some(k) if k.len() <= 20 && id_ok(k) => slashes.push(k),
                _ => p.add(format!("{at}.slash"), "must be a word in lowercase of up to 20 letters, without its / (standup)"),
            }
        }
        if a.get("task").is_some_and(|t| !t.is_boolean()) {
            p.add(format!("{at}.task"), "must be true or false: whether it's about the open task");
        }
        if a.get("words").is_some_and(|w| !line_ok(w, 100)) {
            p.add(format!("{at}.words"), "must be one line of up to 100 letters: other words it's found by");
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::{Value, json};

    use crate::Manifest;

    const NONE: [&str; 0] = [];

    fn wrong(entry: &Value) -> Vec<String> {
        let mut e = json!({ "id": "user.a.run", "attachTo": { "id": "shell.run", "input": "pane" }, "component": "./ui.js" });
        for (k, v) in entry.as_object().unwrap() {
            e[k] = v.clone();
        }
        let m = json!({ "wispPlugin": 1, "id": "user.a", "version": "1.0.0", "api": "^1", "contributes": { "ui": [e] } });
        Manifest::check(&m).into_iter().map(|x| x.path).collect()
    }

    #[test]
    fn an_action_has_a_name_a_title_and_a_key_of_its_own() {
        assert_eq!(
            wrong(
                &json!({ "actions": [{ "id": "a", "title": "A", "key": "w", "task": true, "words": "b" }, { "id": "c", "title": "C" }] })
            ),
            NONE
        );
        for (bad, at) in [
            (json!([{ "id": "A b", "title": "A" }]), "[0].id"),
            (json!([{ "id": "a", "title": "A" }, { "id": "a", "title": "B" }]), "[1].id"),
            (json!([{ "id": "a" }]), "[0].title"),
            (json!([{ "id": "a", "title": "A", "key": "1" }]), "[0].key"),
            (json!([{ "id": "a", "title": "A", "key": "gg" }]), "[0].key"),
            (json!([{ "id": "a", "title": "A", "key": "w" }, { "id": "b", "title": "B", "key": "w" }]), "[1].key"),
            (json!([{ "id": "a", "title": "A", "task": 1 }]), "[0].task"),
            (json!([{ "id": "a", "title": "A", "cmd": "x" }]), "[0].cmd"),
        ] {
            assert_eq!(wrong(&json!({ "actions": bad })), [format!("contributes.ui[0].actions{at}")], "{bad}");
        }
    }

    #[test]
    fn code_that_never_runs_or_hears_what_isnt_told_is_refused() {
        assert_eq!(wrong(&json!({ "hears": ["task.done"] })), NONE);
        assert_eq!(wrong(&json!({})), ["contributes.ui[0]"]);
        assert_eq!(wrong(&json!({ "actions": [], "hears": [] })), ["contributes.ui[0]"]);
        assert_eq!(wrong(&json!({ "hears": ["key.pressed"] })), ["contributes.ui[0].hears"]);
        assert_eq!(wrong(&json!({ "adds": true })), NONE);
        assert_eq!(wrong(&json!({ "adds": "all" })), ["contributes.ui[0].adds"]);
        let slash = |k: &str| json!({ "actions": [{ "id": "a", "title": "A", "slash": k }] });
        assert_eq!(wrong(&slash("standup")), NONE);
        assert_eq!(wrong(&slash("/Stand up")), ["contributes.ui[0].actions[0].slash"]);
        assert_eq!(wrong(&json!({ "shows": ["mark", "under", "foot"], "draws": ["explain", "c++"], "steps": ["run"] })), NONE);
        assert_eq!(wrong(&json!({ "shows": ["header"] })), ["contributes.ui[0].shows"]);
        assert_eq!(wrong(&json!({ "steps": ["Bash"] })), ["contributes.ui[0].steps"]);
        for bad in [json!(["wisp"]), json!(["A B"]), json!("csv")] {
            assert_eq!(wrong(&json!({ "draws": bad })), ["contributes.ui[0].draws"], "{bad}");
        }
        assert_eq!(
            wrong(&json!({ "attachTo": { "id": "shell.home", "input": "pane" }, "hears": ["task.done"] })),
            ["contributes.ui[0].hears"]
        );
    }
}
