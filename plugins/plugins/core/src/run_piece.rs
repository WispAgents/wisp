//! A plugin's code that runs by itself (ADR-0283), read by the check: what its `wisp` has beyond a pane's, that each
//! action is answered, and the permission hearing of tasks takes. The app is what holds it to a press: nothing here
//! is a guard.

use serde_json::Value;
use wisp_kernel::run_entry::{DRAWS_NEED, HEARS_NEED, RUN};
use wisp_kernel::{Manifest, perm};

use crate::check::{Entry, Report};

/// What only this code has.
pub const API: [&str; 11] = ["action", "say", "ask", "write", "copy", "go", "mark", "under", "foot", "draw", "redraw"];
/// What `wisp.go` shows or steps to.
pub const GOES: [&str; 10] = ["new", "next", "previous", "sidebar", "write", "keys", "activity", "panel", "review", "pad"];

/// One of its lists: `hears`, `shows`, `draws` or `steps`. The kernel's check held each to what there is.
pub(crate) fn words_of(x: &Value, list: &str) -> Vec<String> {
    let all = x.get(list).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    all.map(str::to_owned).collect()
}

/// Whether it may be told of your tasks.
pub fn may_hear(m: &Manifest) -> bool {
    m.permissions.iter().any(|g| perm::covers(g, HEARS_NEED))
}

/// What keeping data of its own needs (`wisp.keep`, `wisp.kept`).
pub const KEEPS_NEED: &str = "plugins:kept";

/// Whether its code may be given what an agent wrote and did, to draw it.
pub fn may_draw(m: &Manifest) -> bool {
    m.permissions.iter().any(|g| perm::covers(g, DRAWS_NEED))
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
    let slashes: Vec<String> = e.actions.iter().filter_map(|a| a.get("slash").and_then(Value::as_str)).map(|k| format!("/{k}")).collect();
    if !slashes.is_empty() {
        out.push(("button", format!("Commands in the prompt box: {}", slashes.join(", "))));
    }
    if e.adds {
        out.push(("button", "Adds actions, keys and commands of its own as it runs".to_owned()));
    }
    if !e.hears.is_empty() {
        out.push(("reads", "Runs while the app is open, and is told when your tasks start, ask, finish or fail".to_owned()));
    }
    for (k, says) in [
        ("mark", "A few words on a task's row in the list"),
        ("under", "A line under a task's last answer"),
        ("foot", "A line under the prompt box"),
    ] {
        if e.shows.iter().any(|x| x == k) {
            out.push(("page", says.to_owned()));
        }
    }
    if !e.draws.is_empty() {
        out.push(("block", format!("Draws code blocks in answers its own way: {}", e.draws.join(", "))));
    }
    if !e.steps.is_empty() {
        out.push(("block", format!("Draws what agents did its own way: {}", e.steps.join(", "))));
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
    if (!e.draws.is_empty() || !e.steps.is_empty()) && !may_draw(m) {
        r.problems.push(format!("{} draws what agents wrote or did, which needs \"{DRAWS_NEED}\": add it to permissions", e.id));
    }
    for (k, has) in [("mark", &e.shows), ("under", &e.shows), ("foot", &e.shows)] {
        let calls = text.contains(&format!("wisp.{k}("));
        if calls && !has.iter().any(|x| x == k) {
            r.problems.push(format!("{path} calls wisp.{k}, which shows nothing until \"{k}\" is in the entry's shows"));
        }
    }
    let on = |name: &str| ['\'', '"', '`'].iter().any(|q| text.contains(&format!("{q}{name}{q}")));
    let acts = e.actions.iter().filter_map(|a| a.get("id").and_then(Value::as_str)).map(|id| format!("action.{id}"));
    for name in acts.chain(e.hears.iter().cloned()).filter(|n| !on(n)) {
        r.notes.push(format!("{path} never names '{name}': nothing happens then unless it has wisp.on('{name}', …)"));
    }
    let steps = e.steps.iter().map(|s| format!("step.{s}"));
    for name in e.draws.iter().cloned().chain(steps).filter(|n| !on(n)) {
        r.notes.push(format!("{path} never names '{name}': it stays as the app draws it unless it has wisp.draw('{name}', …)"));
    }
    if text.contains("wisp.action(") && !e.adds {
        r.problems.push(format!("{path} calls wisp.action, which adds nothing until the entry has \"adds\": true"));
    }
    if text.contains("wisp.render") {
        r.notes.push(format!("{path}: wisp.render draws nothing for code that runs by itself"));
    }
}
