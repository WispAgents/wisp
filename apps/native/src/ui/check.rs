//! What a judge did for its verdict: what it says, what it saw, each step it took, and what it was asked.

use rune::{El, col, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, ic, words};
use crate::icons;
use crate::state::App;
use crate::theme;

/// What a verdict means, in words.
#[must_use]
pub fn verdict(v: &str) -> &'static str {
    match v {
        "met" => "It holds",
        "not_yet" => "Not yet",
        "impossible" => "It can't be done",
        _ => "No verdict",
    }
}

fn ended(end: &str) -> &'static str {
    match end {
        "timeout" => "It took too long.",
        "stopped" => "It was stopped.",
        "nojson" => "It answered, but gave no verdict.",
        "interrupted" => "wisp closed while it was at it.",
        _ => "It failed.",
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let run = app
        .check
        .as_ref()
        .and_then(|(task, id)| app.open_of(task)?.of("goal_run").find(|r| s(r, "id") == id.as_str()))
        .map(wisp_view::model::merged);
    let close = |s: &mut App| s.card = None;
    let Some(r) = run else {
        return super::desk::card("This check", 560.0, super::desk::quiet("Nothing was kept of it.", l), close, l);
    };
    let busy = s(&r, "status") == "running";
    let round = r.get("round").and_then(Value::as_i64).unwrap_or(0);
    let mut c = col().key("check").w_full().gap(16.0);
    let (mark, says) = match s(&r, "verdict") {
        "" if busy => (super::at_work(14.0, l), "Checking"),
        "met" => (ic(&icons::CHECK, 16.0, l.t.fin), "It holds"),
        "impossible" => (ic(&icons::X, 16.0, l.t.bad), "It can't be done"),
        v => (ic(&icons::X, 16.0, l.t.ask), verdict(v)),
    };
    c = c.child(row().gap(8.0).center_y().child(mark).child(text(says).font(theme::strong()).color(l.t.ink)));
    let why = if s(&r, "why").is_empty() && !s(&r, "end").is_empty() { ended(s(&r, "end")) } else { s(&r, "why") };
    if !why.is_empty() {
        c = c.child(words("why", why, theme::body(), l.t.ink).selectable(true));
    }
    let part = |name: &str, inner: Vec<El>| {
        col().key(name.to_owned()).w_full().gap(4.0).child(text(name.to_owned()).font(theme::small_b()).color(l.t.mut_)).children(inner)
    };
    let line =
        |i: usize, x: &str| text(x.to_owned()).key(format!("l{i}")).font(theme::row()).color(l.t.ink).wrap().w_full().selectable(true);
    if !s(&r, "next").is_empty() {
        c = c.child(part("What's next", vec![line(0, s(&r, "next"))]));
    }
    let saw: Vec<El> = r
        .get("evidence")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .enumerate()
        .map(|(i, x)| line(i, x))
        .collect();
    if !saw.is_empty() {
        c = c.child(part("What it saw", saw));
    }
    let steps: Vec<El> = r
        .pointer("/turn/activity")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|x| !s(x, "label").is_empty() || !s(x, "text").is_empty())
        .enumerate()
        .map(|(i, x)| step(i, x, l))
        .collect();
    if !steps.is_empty() {
        c = c.child(part("What it did", steps));
    }
    let asked = r.pointer("/turn/prompt").and_then(Value::as_str).unwrap_or_default();
    if !asked.is_empty() {
        c = c.child(part("What it was asked", vec![super::tall("asked", 220.0, line(0, asked).color(l.t.mut_))]));
    }
    let name = if s(&r, "crew").is_empty() && !s(&r, "agent").is_empty() {
        app.named(s(&r, "agent"), s(&r, "model")).0
    } else {
        s(&r, "name").to_owned()
    };
    super::desk::card(&format!("{name}, round {round}"), 600.0, c, close, l)
}

fn step(i: usize, x: &Value, l: &Look) -> El {
    let label = if s(x, "label").is_empty() { s(x, "text") } else { s(x, "label") };
    let mut r = row()
        .key(format!("step-{i}"))
        .w_full()
        .gap(8.0)
        .child(text(super::home::first_line(label)).font(theme::row()).color(l.t.ink).truncate().shrink());
    if !s(x, "detail").is_empty() {
        r = r.child(text(super::home::first_line(s(x, "detail"))).font(theme::small()).color(l.t.mut_).truncate().shrink().min_w(0.0));
    }
    r
}
