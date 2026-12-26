//! v1's words, verbatim: what an agent reads back from a tool (server/mcp-ask.js). A live prompt may
//! match on any of them, so they change only with the goldens.

use serde_json::{Value, json};

pub const ASK_CANCELLED: &str = "The user did not answer (the question was cancelled). Use your best judgment and note the assumption.";
pub const NO_USER: &str = "wisp could not reach the user";
pub const CAPPED: &str = "Refused: this task was started from a channel with a mode cap, so it can't use this. Say so in your report; the user can do it in wisp.";
pub const READ_ONLY: &str = "Not available in a side discussion: it only reads and changes nothing.";
pub const NOT_CAST: &str = "Not available in this task: the plugin-writing tools are only for a task started from Settings → Plugins → Cast a plugin. Say so in your report; the user can cast one there.";
pub const NOT_NAMED: &str = "Not available here: you are on a call, so work goes to a helper with hand_off.";
pub const APPROVE_CANCELLED: &str =
    "The user did not answer (the request was cancelled). Do not retry it; carry on without it and say what was skipped.";
pub const DENIED: &str = "The user denied this. Do not retry it; carry on without it or ask how to proceed.";

/// A setup card nobody answered (the task stopped, or the wait ran out): ADR-0113.
pub const SETUP_UNANSWERED: &str = "The user didn't answer, so nothing was changed.";
pub const CARD_CANCELLED: &str = "The card was cancelled; nothing changed. Carry on without it.";
pub const SIGNIN_SKIPPED: &str =
    "The user skipped it for now; it stays in Settings → Connectors, where they can sign in later. Carry on without it.";
pub const STILL_RUNNING: &str = "Still running (timed out waiting; call wait again for more).";

/// The wait a `wisp_task` / `wisp_launch` call gets unless it asks for longer, and the most it gets.
pub const WAIT_S: f64 = 240.0;
pub const MAX_WAIT_S: f64 = 1800.0;

pub fn answered(answer: &str) -> String {
    format!("The user answered: {answer}")
}

pub fn ask_answer(answer: Option<&str>) -> String {
    answer.map_or_else(|| ASK_CANCELLED.to_owned(), answered)
}

/// Claude's permission-prompt contract, as the text of the tool's answer.
pub fn allow_json(input: &Value) -> String {
    json!({ "behavior": "allow", "updatedInput": input }).to_string()
}

pub fn deny_json(message: &str) -> String {
    format!("{{\"behavior\":\"deny\",\"message\":{}}}", crate::rpc::quote(message))
}

pub fn denied(message: Option<&str>) -> String {
    match message.filter(|m| !m.is_empty()) {
        Some(m) => format!("The user denied this and said: {m}"),
        None => DENIED.to_owned(),
    }
}

/// `approve`'s answer once the prompt is decided, or `None` when nobody answered.
pub fn approve_answer(input: &Value, reply: Option<&wisp_mcp_api::AskReply>) -> String {
    match reply {
        Some(r) if r.decision == Some(wisp_mcp_api::Decision::Allow) => allow_json(input),
        Some(r) => deny_json(&denied(r.message.as_deref())),
        None => deny_json(APPROVE_CANCELLED),
    }
}

/// The sign-in card's end: "Done: …" from connectors, Skip, or whatever the user typed.
pub fn signin_answer(answer: Option<&str>) -> String {
    match answer {
        None => CARD_CANCELLED.to_owned(),
        Some(a) if a.starts_with("Done: ") => format!(
            "{}. Tasks get its tools from their next turn: harnesses load MCP servers when a turn starts, so this turn can't call them yet.",
            &a["Done: ".len()..]
        ),
        Some("Skip") => SIGNIN_SKIPPED.to_owned(),
        Some(a) => format!("The user answered instead: {a}"),
    }
}

/// A task that settled (finished or asks), or one still running when the wait ran out.
pub fn task_report(settled: bool, question: Option<&str>, text: &str) -> String {
    if !settled {
        return format!("{STILL_RUNNING}\n\n{text}");
    }
    match question.filter(|q| !q.is_empty()) {
        Some(q) => format!("It is asking: {q} (answer with wisp_task action \"reply\").\n\n{text}"),
        None => text.to_owned(),
    }
}

pub fn launched_and_waited(launch: &str, wait: &str) -> String {
    format!("{launch}\n\n---\n\n{wait}")
}

/// One delegation as the runtime answers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Delegation {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub subagent: Option<String>,
    /// the harness it runs on
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// `delegate`'s words before any report: what was refused, and with wait=false what went out.
#[derive(Debug)]
pub enum Delegated {
    /// nothing went out: the whole answer
    Nothing(String),
    /// the head (refusals, maybe empty) and the ids to wait for
    Some { head: String, ids: Vec<String> },
}

pub fn delegated(all: &[Delegation]) -> Delegated {
    let s = |v: &Option<String>| v.clone().unwrap_or_default();
    let errors =
        all.iter().filter(|d| d.error.is_some()).map(|d| format!("- {}: {}", s(&d.subagent), s(&d.error))).collect::<Vec<_>>().join("\n");
    let ok: Vec<&Delegation> = all.iter().filter(|d| d.error.is_none()).collect();
    if ok.is_empty() {
        return Delegated::Nothing(format!("Nothing was delegated.\n{errors}"));
    }
    let head = if errors.is_empty() { String::new() } else { format!("Some tasks were not delegated:\n{errors}\n\n") };
    Delegated::Some { head, ids: ok.iter().map(|d| s(&d.id)).filter(|i| !i.is_empty()).collect() }
}

pub fn delegated_no_wait(head: &str, all: &[Delegation]) -> String {
    let s = |v: &Option<String>| v.clone().unwrap_or_default();
    // `auto` names no harness: the one it runs on is said (audit I, smaller notes: "Delegated: auto" for a task on Claude)
    let name = |d: &Delegation| {
        let n = d.name.clone().or_else(|| d.subagent.clone()).unwrap_or_default();
        if n == "auto" { d.agent.clone().filter(|a| !a.is_empty()).unwrap_or(n) } else { n }
    };
    let list = all.iter().filter(|d| d.error.is_none()).map(|d| format!("{} (id {})", name(d), s(&d.id))).collect::<Vec<_>>().join(", ");
    format!("{head}Delegated: {list}. Collect the reports with subagent_results.")
}

/// JavaScript's `Number(v)`, for v1's lenient numeric arguments ("30" counts).
pub fn js_number(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) if s.trim().is_empty() => 0.0,
        Some(Value::String(s)) => s.trim().parse().unwrap_or(f64::NAN),
        None | Some(_) => f64::NAN,
    }
}

/// `Number(v) || fallback`: zero and NaN fall back.
pub fn number_or(v: Option<&Value>, fallback: f64) -> f64 {
    let n = js_number(v);
    if n == 0.0 || n.is_nan() { fallback } else { n }
}

/// How long an agent's task wait lasts, in ms: 1 s to 30 min, 240 s by default.
#[allow(clippy::cast_possible_truncation)] // clamped to 1_800_000 first
pub fn task_wait_ms(seconds: Option<&Value>) -> i64 {
    (number_or(seconds, WAIT_S).clamp(1.0, MAX_WAIT_S) * 1000.0) as i64
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Audit H HS11: the runtime's per-task refusal was dropped and the lead read `{"reports":[]}`.
    #[test]
    fn a_task_that_did_not_go_is_said_by_name_and_why_audit_h_hs11() {
        let all: Vec<Delegation> = serde_json::from_value(json!([
            { "id": "", "subagent": "frob", "agent": "", "model": "", "effort": "", "turnId": "", "error": "no harness frob: name one of claude, codex" }
        ]))
        .unwrap();
        let Delegated::Nothing(t) = delegated(&all) else { panic!("nothing went") };
        assert_eq!(t, "Nothing was delegated.\n- frob: no harness frob: name one of claude, codex");
        let mixed: Vec<Delegation> = serde_json::from_value(json!([
            { "id": "", "subagent": "frob", "error": "no harness frob: name one of codex" },
            { "id": "t1", "subagent": "codex" }
        ]))
        .unwrap();
        let Delegated::Some { head, ids } = delegated(&mixed) else { panic!("one went") };
        assert_eq!(
            (head.as_str(), ids),
            ("Some tasks were not delegated:\n- frob: no harness frob: name one of codex\n\n", vec!["t1".to_owned()])
        );
        assert_eq!(delegated_no_wait(&head, &mixed), format!("{head}Delegated: codex (id t1). Collect the reports with subagent_results."));
        // `auto`: the harness it runs on is named (audit I, smaller notes)
        let auto =
            [Delegation { id: Some("t2".into()), subagent: Some("auto".into()), agent: Some("claude".into()), ..Delegation::default() }];
        assert_eq!(delegated_no_wait("", &auto), "Delegated: claude (id t2). Collect the reports with subagent_results.");
    }
}
