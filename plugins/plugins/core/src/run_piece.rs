//! A plugin's code that runs by itself (ADR-0283), read by the check: what its `wisp` has beyond a pane's, that each
//! action is answered, and the permission hearing of tasks takes. The app is what holds it to a press: nothing here
//! is a guard.

use serde_json::Value;
use wisp_kernel::run_entry::{HEARS, HEARS_NEED, RUN};
use wisp_kernel::{Manifest, perm};

use crate::check::{Entry, Report};

/// What only this code has.
pub const API: [&str; 5] = ["say", "ask", "write", "copy", "go"];
/// What `wisp.go` shows or steps to.
pub const GOES: [&str; 10] = ["new", "next", "previous", "sidebar", "write", "keys", "activity", "panel", "review", "pad"];

/// What an entry hears of.
pub(crate) fn hears(x: &Value) -> Vec<String> {
    let all = x.get("hears").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    all.filter(|h| HEARS.contains(h)).map(str::to_owned).collect()
}

/// Whether it may be told of your tasks.
pub fn may_hear(m: &Manifest) -> bool {
    m.permissions.iter().any(|g| perm::covers(g, HEARS_NEED))
}

/// Its title, and its key when it asks for one.
fn named(a: &Value) -> Option<String> {
    let title = a.get("title").and_then(Value::as_str)?;
    Some(a.get("key").and_then(Value::as_str).map_or_else(|| title.to_owned(), |k| format!("{title} ({k})")))
}

/// What it does, in words, for the check and for the card.
pub(crate) fn words(e: &Entry) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let names: Vec<String> = e.actions.iter().filter_map(named).collect();
    if !names.is_empty() {
        out.push(("button", format!("In Search, and on a key where one is given: {}", names.join(", "))));
    }
    if !e.hears.is_empty() {
        out.push(("reads", "Runs while the app is open, and is told when your tasks start, ask, finish or fail".to_owned()));
    }
    out
}

/// What its code misses.
pub(crate) fn code(path: &str, text: &str, e: &Entry, m: &Manifest, r: &mut Report) {
    if e.place != RUN {
        return;
    }
    r.does.extend(words(e).into_iter().map(|w| w.1));
    if !e.hears.is_empty() && !may_hear(m) {
        r.problems.push(format!("{} hears of the user's tasks, which needs \"{HEARS_NEED}\": add it to permissions", e.id));
    }
    let on = |name: &str| ['\'', '"', '`'].iter().any(|q| text.contains(&format!("{q}{name}{q}")));
    let acts = e.actions.iter().filter_map(|a| a.get("id").and_then(Value::as_str)).map(|id| format!("action.{id}"));
    for name in acts.chain(e.hears.iter().cloned()).filter(|n| !on(n)) {
        r.notes.push(format!("{path} never names '{name}': nothing happens then unless it has wisp.on('{name}', …)"));
    }
    if text.contains("wisp.render") {
        r.notes.push(format!("{path}: wisp.render draws nothing for code that runs by itself"));
    }
}
