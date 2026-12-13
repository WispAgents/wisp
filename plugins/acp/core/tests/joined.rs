//! ADR-0217: a follow-up for an ACP turn under way is one more `session/prompt` on its session; the turn goes on until
//! the last prompt answers, and the follow-up counts as taken once the agent works on it or answers it.
#![allow(clippy::needless_pass_by_value)]

use serde_json::{Value, json};
use wisp_acp_core::{AcpClient, Plan};
use wisp_runtime_api::harness::{HarnessEvent, HarnessParser, ParserInput, ParserOutput, StopHow};
use wisp_runtime_api::model::Mode;

fn feed(c: &mut AcpClient, input: ParserInput<'_>) -> ParserOutput {
    let mut out = ParserOutput::default();
    c.on(input, 0, &mut out);
    out
}

fn line(c: &mut AcpClient, v: &Value) -> ParserOutput {
    feed(c, ParserInput::Stdout(&v.to_string()))
}

fn writes(out: &ParserOutput) -> Vec<Value> {
    out.writes.iter().map(|w| serde_json::from_slice(w).unwrap_or(Value::Null)).collect()
}

fn say(text: &str) -> Value {
    let u = json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text } });
    json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": u } })
}

fn answer(id: u64, reason: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": reason } })
}

fn results(out: &ParserOutput) -> Vec<(String, bool)> {
    out.events
        .iter()
        .filter_map(|e| match e {
            HarnessEvent::Result { text, stopped, .. } => Some((text.clone(), *stopped)),
            _ => None,
        })
        .collect()
}

fn echoed(out: &ParserOutput) -> Vec<String> {
    out.events
        .iter()
        .filter_map(|e| match e {
            HarnessEvent::UserMessage { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// initialize → session/new (id 1) → session/prompt (id 2) under way.
fn running() -> AcpClient {
    let mut c = AcpClient::new(Plan { cwd: "/r/app".into(), prompt: "sleep then say done".into(), mode: Mode::Auto, ..Plan::default() });
    line(&mut c, &json!({ "jsonrpc": "2.0", "id": 0, "result": { "protocolVersion": 1, "agentCapabilities": {} } }));
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": 1, "result": { "sessionId": "s1" } }));
    assert_eq!(writes(&out)[0]["id"], 2);
    c
}

#[test]
fn a_follow_up_the_agent_queues_runs_in_the_same_turn() {
    let mut c = running();
    let out = feed(&mut c, ParserInput::Join("also say BANANA"));
    let w = writes(&out);
    assert_eq!((w[0]["id"].as_u64(), w[0]["method"].as_str()), (Some(3), Some("session/prompt")));
    assert_eq!(w[0]["params"], json!({ "sessionId": "s1", "prompt": [{ "type": "text", "text": "also say BANANA" }] }));
    assert!(echoed(&out).is_empty(), "not taken until the agent works on it");

    line(&mut c, &say("slept."));
    let out = line(&mut c, &answer(2, "end_turn"));
    assert_eq!(results(&out), [("slept.".to_owned(), false)], "the first answer, held by the runtime");
    assert_eq!((out.stop, out.close_stdin), (None, false), "the agent stays for the follow-up");

    let out = line(&mut c, &say("BANANA"));
    assert_eq!(echoed(&out), ["also say BANANA"], "it works on the follow-up: taken");
    let out = line(&mut c, &answer(3, "end_turn"));
    assert!(echoed(&out).is_empty(), "echoed once");
    assert_eq!(results(&out), [("BANANA".to_owned(), false)]);
    assert_eq!((out.stop, out.close_stdin), (Some(StopHow::Terminate), true));
}

#[test]
fn a_follow_up_the_agent_turns_down_is_never_taken() {
    let mut c = running();
    feed(&mut c, ParserInput::Join("also this"));
    let refused = json!({ "jsonrpc": "2.0", "id": 3, "error": { "code": -32600, "message": "a prompt is already running" } });
    let out = line(&mut c, &refused);
    assert!(echoed(&out).is_empty() && results(&out).is_empty(), "the turn under way goes on");
    line(&mut c, &say("done."));
    let out = line(&mut c, &answer(2, "end_turn"));
    assert!(echoed(&out).is_empty(), "the runtime runs it as its own turn");
    assert_eq!(results(&out), [("done.".to_owned(), false)]);
    assert_eq!(out.stop, Some(StopHow::Terminate));
}

#[test]
fn an_agent_that_cancels_its_prompt_for_the_follow_up_is_not_stopped() {
    let mut c = running();
    feed(&mut c, ParserInput::Join("do this instead"));
    let out = line(&mut c, &answer(2, "cancelled"));
    assert_eq!(results(&out), [(String::new(), false)], "no stop of yours");
    let out = line(&mut c, &answer(3, "end_turn"));
    assert_eq!(echoed(&out), ["do this instead"], "answered: taken");
    assert_eq!(results(&out).len(), 1);
    assert_eq!(out.stop, Some(StopHow::Terminate));
}

#[test]
fn no_follow_up_joins_a_turn_that_is_over_or_stopped() {
    let mut c = running();
    line(&mut c, &answer(2, "end_turn"));
    assert!(feed(&mut c, ParserInput::Join("late")).writes.is_empty(), "its answers are in");
    let mut c = running();
    feed(&mut c, ParserInput::Stop);
    assert!(feed(&mut c, ParserInput::Join("late")).writes.is_empty(), "stopped");
    let mut c = AcpClient::new(Plan { prompt: "p".into(), ..Plan::default() });
    assert!(feed(&mut c, ParserInput::Join("early")).writes.is_empty(), "no session yet");
}
