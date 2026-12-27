//! Where a line stands, read from its task's row (`runtime.list`'s summary, the `list` topic) and its pull request.

use serde_json::Value;
use wisp_pad_api::{By, Line};

/// The Board's columns, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stand {
    /// not started
    Open,
    Working,
    /// it waits for you: a question, a pull request to look at, or it stopped
    Needs,
    Done,
}

pub const COLUMNS: [(Stand, &str); 4] =
    [(Stand::Open, "To do"), (Stand::Working, "Working"), (Stand::Needs, "Needs you"), (Stand::Done, "Done")];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Where {
    pub stand: Stand,
    /// what stands on the line's right; '' for one that isn't started
    pub words: String,
}

fn at(stand: Stand, words: impl Into<String>) -> Where {
    Where { stand, words: words.into() }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

/// The task's pull requests, its own first.
fn prs(t: &Value) -> Vec<&Value> {
    let more = t.get("prs").and_then(Value::as_array).into_iter().flatten().map(|x| x.get("pr").unwrap_or(x));
    let mut all: Vec<&Value> = t.get("pr").into_iter().chain(more).filter(|p| n(p, "number") > 0).collect();
    let mut seen = Vec::new();
    all.retain(|p| {
        let id = (s(p, "url"), n(p, "number"));
        let new = !seen.contains(&id);
        seen.push(id);
        new
    });
    all
}

/// The task's merged pull request, when every one it has is merged or closed.
#[must_use]
pub fn merged(t: &Value) -> Option<i64> {
    let all = prs(t);
    let over = all.iter().all(|p| matches!(s(p, "state"), "MERGED" | "CLOSED"));
    all.iter().find(|p| over && s(p, "state") == "MERGED").map(|p| n(p, "number"))
}

/// Where a line stands. `task` is its task's row; none while the task isn't known here.
#[must_use]
pub fn of(line: &Line, task: Option<&Value>) -> Where {
    if let Some(d) = &line.done {
        return at(
            Stand::Done,
            match (d.pr, d.by) {
                (Some(pr), _) => format!("Merged #{pr}"),
                (None, By::You) if line.task.is_some() => "Done by you".to_owned(),
                _ => "Done".to_owned(),
            },
        );
    }
    let Some(t) = task else {
        return if line.task.is_some() { at(Stand::Working, "Starting") } else { at(Stand::Open, "") };
    };
    match s(t, "state") {
        "running" if s(t, "status") == "held" => return at(Stand::Needs, "Waiting to start"),
        "running" => return at(Stand::Working, "Working"),
        "waiting" | "asking" => return at(Stand::Needs, asks(t)),
        _ => {}
    }
    if t.get("asks") == Some(&Value::Bool(true)) {
        return at(Stand::Needs, asks(t));
    }
    if let Some(pr) = merged(t) {
        return at(Stand::Done, format!("Merged #{pr}"));
    }
    if let Some(p) = prs(t).into_iter().find(|p| s(p, "state") == "OPEN") {
        let (no, c) = (n(p, "number"), |k: &str| p.pointer("/checks").map_or(0, |c| n(c, k)));
        return if p.get("conflict") == Some(&Value::Bool(true)) {
            at(Stand::Needs, format!("PR #{no} has a conflict"))
        } else if c("fail") > 0 {
            at(Stand::Needs, format!("PR #{no}, a check failed"))
        } else if c("pending") > 0 {
            at(Stand::Working, format!("PR #{no}, checks"))
        } else {
            at(Stand::Needs, format!("PR #{no} is ready"))
        };
    }
    if t.get("archived") == Some(&Value::Bool(true)) || s(t, "state") == "done" {
        return at(Stand::Done, "Finished");
    }
    match s(t, "status") {
        "blocked" => return at(Stand::Needs, "Needs you"),
        "failed" => return at(Stand::Needs, "Stopped"),
        "held" => return at(Stand::Needs, "Waiting to start"),
        _ if s(t, "state") == "error" || t.get("stopped") == Some(&Value::Bool(true)) => return at(Stand::Needs, "Stopped"),
        _ => {}
    }
    if t.get("toShip").is_some_and(|x| ["dirty", "ahead"].iter().any(|k| n(x, k) > 0)) {
        return at(Stand::Needs, "Finished, not shipped");
    }
    at(Stand::Done, "Finished")
}

fn asks(t: &Value) -> String {
    let q = t.pointer("/ext/wisp.runtime/ask/question").and_then(Value::as_str).unwrap_or_else(|| s(t, "question"));
    let says = crate::words::title(if q.is_empty() { s(t, "preview") } else { q });
    if says.is_empty() { "Asks you".to_owned() } else { format!("Asks you: {says}") }
}

/// How many of a line's parts are done, of how many.
#[must_use]
pub fn parts_done<'a>(lines: &[Line], i: usize, task: impl Fn(&str) -> Option<&'a Value>) -> Option<(usize, usize)> {
    let under: Vec<usize> = crate::outline::leaves(lines, i).into_iter().filter(|k| *k != i).collect();
    let done = under.iter().filter(|k| of(&lines[**k], lines[**k].task.as_deref().and_then(&task)).stand == Stand::Done).count();
    (!under.is_empty()).then_some((done, under.len()))
}
