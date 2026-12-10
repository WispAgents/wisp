//! A run's trace (ADR-0204): every decision the runner made, in order, with what it read. The scheduler records an
//! entry when it starts, skips or fails a step, when a step's task ends, when a `foreach` fans out, and when the run is
//! stopped; the host adds what only it sees (a step held before it starts, a change made while it goes, where an output
//! came from). The host keeps each entry in `workflows_trace`; `why`, `inspect`, `replay` and `diff` read them back.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::expr;

/// What happened to a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceKind {
    /// its task was made: the prompt as sent, and what each `${{ }}` in it read
    Started,
    /// it won't run: its `if` was false (with what it read), a step it needs failed, the budget, a stop
    Skipped,
    /// it failed before its task was made (an expression that didn't read, a wrong mode)
    Failed,
    /// its task ended: done, failed, or failed with a try left
    Finished,
    /// a `foreach` became one step per item
    Fanned,
    /// its task waits before it starts (a limit, the plan, a breakpoint)
    Held,
    /// someone changed the run while it went (skip, retry, add, change)
    Edited,
    /// the run was stopped while it worked or waited
    Stopped,
}

/// One entry of a run's trace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceEntry {
    /// when (ms)
    pub at: i64,
    /// the node (`audit[agent=codex]`, `fix[2]`); empty for the run itself
    pub node: String,
    pub kind: TraceKind,
    /// in words
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// the details (prompt, reads, output, …)
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// At most this many characters of a value a read kept (a whole step's answer read by `${{ tasks.x.output }}` can be
/// long: the prompt as sent keeps all of it).
pub const READ_CHARS: usize = 2_000;
/// At most this many characters of a prompt kept in the trace.
pub const PROMPT_CHARS: usize = 32_000;

/// A value cut to `n` characters of its JSON (text cut as text), with a mark that it was.
pub fn cut(v: &Value, n: usize) -> Value {
    match v {
        Value::String(s) if s.chars().count() > n => json!(format!("{}…", s.chars().take(n).collect::<String>())),
        Value::String(_) | Value::Null | Value::Bool(_) | Value::Number(_) => v.clone(),
        other => {
            let t = other.to_string();
            if t.chars().count() > n { json!({ "cut": format!("{}…", t.chars().take(n).collect::<String>()) }) } else { other.clone() }
        }
    }
}

/// Text cut to `n` characters.
pub fn cut_text(s: &str, n: usize) -> String {
    if s.chars().count() > n { format!("{}…", s.chars().take(n).collect::<String>()) } else { s.to_owned() }
}

/// What one `${{ }}` read: the expression, its value (or why it couldn't be read), and the value of each path in it,
/// with the step it comes from and that step's state.
pub fn read_of(field: &str, e: &str, scope: &Value) -> Value {
    let value = match expr::eval(e, scope) {
        Ok(v) => json!({ "value": cut(&v, READ_CHARS) }),
        Err(why) => json!({ "error": why }),
    };
    let paths: Vec<Value> = expr::paths(e)
        .into_iter()
        .map(|p| {
            let got = expr::eval(&p, scope).unwrap_or(Value::Null);
            let mut o = Map::new();
            o.insert("path".into(), json!(p));
            o.insert("value".into(), cut(&got, READ_CHARS));
            let dotted = p.replace('[', ".").replace(']', "");
            let mut parts = dotted.split('.');
            if let (Some("tasks"), Some(step)) = (parts.next(), parts.next()) {
                o.insert("step".into(), json!(step));
                let state = scope.pointer(&format!("/tasks/{step}/state")).cloned().unwrap_or(Value::Null);
                o.insert("stepState".into(), state);
                // a path into a step that never ran (skipped, failed) reads nothing: said, as it's the usual surprise
                if got.is_null() {
                    o.insert("empty".into(), json!(empty_why(scope, step, &dotted)));
                }
            } else if got.is_null() {
                o.insert("empty".into(), json!("nothing there"));
            }
            Value::Object(o)
        })
        .collect();
    let mut out = json!({ "field": field, "expr": e.trim() });
    if let (Some(o), Some(v)) = (out.as_object_mut(), value.as_object()) {
        o.extend(v.clone());
        o.insert("paths".into(), Value::Array(paths));
    }
    out
}

/// Why a path into step `step`'s result read nothing: it hasn't given one, or the field isn't in what it gave (and what
/// it did give).
fn empty_why(scope: &Value, step: &str, dotted: &str) -> String {
    let Some(t) = scope.pointer(&format!("/tasks/{step}")) else { return format!("no step {step}") };
    let state = t.get("state").and_then(Value::as_str).unwrap_or("waiting");
    if state != "done" {
        return format!("{step} is {state}: it gave no output");
    }
    let out = t.get("output").unwrap_or(&Value::Null);
    if out.is_null() {
        return format!("{step} gave no output");
    }
    // the deepest part of the path that is there, and the keys beside it
    let parts: Vec<&str> = dotted.split('.').skip(2).filter(|x| !x.is_empty()).collect();
    let mut cur = t;
    let mut at = format!("tasks.{step}");
    for p in parts {
        let next = match cur {
            Value::Object(o) => o.get(p),
            Value::Array(a) => p.parse::<usize>().ok().and_then(|i| a.get(i)),
            _ => None,
        };
        let Some(n) = next else {
            let has = match cur {
                Value::Object(o) => format!("it has {}", o.keys().cloned().collect::<Vec<_>>().join(", ")),
                Value::Array(a) => format!("it is a list of {}", a.len()),
                Value::Null => "it is empty".to_owned(),
                other => format!("it is {}", cut_text(&other.to_string(), 80)),
            };
            return format!("{at} has no {p} ({has})");
        };
        cur = n;
        at = format!("{at}.{p}");
    }
    "it is null".to_owned()
}

/// Every `${{ }}` in `text` read against `scope` (one entry per expression).
pub fn reads_in(field: &str, text: &str, scope: &Value) -> Vec<Value> {
    expr::exprs(text).iter().filter(|e| !e.trim().is_empty()).map(|e| read_of(field, e, scope)).collect()
}

/// Where a step's output came from, read from its last turn (`Turn` as JSON), as [`crate::output_of`] decides it.
pub fn output_source(turn: &Value) -> &'static str {
    let blocks = turn.pointer("/presentation/blocks").and_then(Value::as_array);
    let has = |t: &str| blocks.is_some_and(|b| b.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(t)));
    if has("output") {
        "output block"
    } else if has("hero") || has("stats") || has("tests") {
        "answer blocks"
    } else if turn.get("text").and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty()) {
        "answer text"
    } else {
        "nothing"
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_read_says_its_value_and_why_a_path_is_empty() {
        let scope = json!({
            "tasks": {
                "tests": { "state": "done", "output": { "failed": 2, "status": "done" } },
                "lint": { "state": "skipped", "output": null },
            },
            "inputs": { "pr": 7 },
        });
        let r = read_of("if", "tasks.tests.output.failures > 0 && inputs.pr", &scope);
        assert_eq!(r["value"], json!(false));
        let p = &r["paths"][0];
        assert_eq!(p["path"], "tasks.tests.output.failures");
        assert_eq!(p["step"], "tests");
        assert_eq!(p["empty"], "tasks.tests.output has no failures (it has failed, status)");
        assert_eq!(r["paths"][1]["value"], json!(7));
        let r = read_of("prompt", "tasks.lint.output.text", &scope);
        assert_eq!(r["paths"][0]["empty"], "lint is skipped: it gave no output");
        let r = read_of("prompt", "tasks.x >", &scope);
        assert!(r["error"].is_string(), "{r}");
    }

    #[test]
    fn a_long_value_is_cut_and_says_so() {
        let long = "x".repeat(READ_CHARS + 10);
        assert_eq!(cut(&json!(long), 5), json!("xxxxx…"));
        assert!(cut(&json!({ "a": "y".repeat(50) }), 10)["cut"].as_str().unwrap().ends_with('…'));
        assert_eq!(cut(&json!(3), 1), json!(3));
    }

    #[test]
    fn where_an_output_came_from() {
        assert_eq!(output_source(&json!({ "presentation": { "blocks": [{ "type": "output", "value": 1 }] } })), "output block");
        assert_eq!(output_source(&json!({ "presentation": { "blocks": [{ "type": "hero" }] }, "text": "x" })), "answer blocks");
        assert_eq!(output_source(&json!({ "text": "ok" })), "answer text");
        assert_eq!(output_source(&json!({})), "nothing");
    }
}
