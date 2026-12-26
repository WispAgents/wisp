//! ADR-0217: a Codex turn over `codex app-server`: the requests the client writes, the server's notifications read as
//! `exec --json` lines (through the parser `exec` runs use), and a follow-up steered into the turn under way. The shapes
//! are `codex app-server` 0.177's (`generate-json-schema`, and a probe of a real server).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use wisp_codex_core::{AppClient, AppStart, AppStep, CodexOptions, CodexParser};
use wisp_harness_kit::{Exit, HarnessEvent, LineParser, Out, TurnResult};

fn start() -> AppStart {
    AppStart { cwd: "/r".into(), prompt: "sleep then say done".into(), model: Some("gpt-5".into()), full: true, ..AppStart::default() }
}

fn step(c: &mut AppClient, v: &Value) -> AppStep {
    let mut s = AppStep::default();
    c.line(&v.to_string(), &mut s);
    s
}

fn writes(s: &AppStep) -> Vec<Value> {
    s.writes.iter().map(|w| serde_json::from_slice(w).unwrap()).collect()
}

fn note(method: &str, params: &Value) -> Value {
    json!({ "method": method, "params": params })
}

/// initialize → thread/start (id 1) → turn/start (id 2) answered: the turn runs.
fn running() -> AppClient {
    let mut c = AppClient::new(start());
    let s = step(&mut c, &json!({ "id": 0, "result": { "userAgent": "wisp/0.177.1" } }));
    let w = writes(&s);
    assert_eq!(w[0], json!({ "jsonrpc": "2.0", "method": "initialized" }));
    assert_eq!(w[1]["method"], "thread/start");
    assert_eq!(w[1]["params"], json!({ "cwd": "/r", "approvalPolicy": "never", "model": "gpt-5", "sandbox": "danger-full-access" }));
    let s = step(&mut c, &json!({ "id": 1, "result": { "thread": { "id": "th-1" } } }));
    assert_eq!(s.lines, [json!({ "type": "thread.started", "thread_id": "th-1" }).to_string()]);
    let w = writes(&s);
    assert_eq!(w[0]["method"], "turn/start");
    assert_eq!(w[0]["params"], json!({ "threadId": "th-1", "input": [{ "type": "text", "text": "sleep then say done" }] }));
    step(&mut c, &json!({ "id": 2, "result": { "turn": { "id": "tu-1", "status": "inProgress" } } }));
    c
}

#[test]
fn a_turn_reads_as_an_exec_turn_and_ends_the_server() {
    let mut c = running();
    let mut p = CodexParser::new(CodexOptions::default());
    let mut out: Vec<Out> = Vec::new();
    let mut feed = |s: &AppStep, out: &mut Vec<Out>| {
        for l in &s.lines {
            p.line(l, 0, out);
        }
    };
    let cmd = json!({ "type": "commandExecution", "id": "c1", "command": "sleep 15", "status": "inProgress", "aggregatedOutput": null, "exitCode": null });
    feed(&step(&mut c, &note("item/started", &json!({ "threadId": "th-1", "turnId": "tu-1", "item": cmd }))), &mut out);
    let done = json!({ "type": "commandExecution", "id": "c1", "command": "sleep 15", "status": "completed", "aggregatedOutput": "slept\n", "exitCode": 0 });
    feed(&step(&mut c, &note("item/completed", &json!({ "threadId": "th-1", "turnId": "tu-1", "item": done }))), &mut out);
    let usage = json!({ "total": { "inputTokens": 30, "cachedInputTokens": 6, "outputTokens": 15, "reasoningOutputTokens": 0, "totalTokens": 45 }, "last": {} });
    feed(
        &step(&mut c, &note("thread/tokenUsage/updated", &json!({ "threadId": "th-1", "turnId": "tu-1", "tokenUsage": usage }))),
        &mut out,
    );
    let msg = json!({ "type": "agentMessage", "id": "m1", "text": "done." });
    feed(&step(&mut c, &note("item/completed", &json!({ "threadId": "th-1", "turnId": "tu-1", "item": msg }))), &mut out);
    let end = step(&mut c, &note("turn/completed", &json!({ "threadId": "th-1", "turn": { "id": "tu-1", "status": "completed" } })));
    assert!(end.close, "its turn is over: the server goes");
    feed(&end, &mut out);
    let ev: Vec<&HarnessEvent> = out.iter().filter_map(|o| if let Out::Event(e) = o { Some(e) } else { None }).collect();
    assert!(ev.iter().any(|e| matches!(e, HarnessEvent::Tool(t) if t.detail.as_deref() == Some("sleep 15"))), "{ev:?}");
    assert!(ev.iter().any(|e| matches!(e, HarnessEvent::ToolOutput { text, .. } if text == "slept\n")), "{ev:?}");
    let Some(HarnessEvent::Result(TurnResult { text, is_error, stats, .. })) = ev.last() else { panic!("a result last: {ev:?}") };
    assert_eq!((text.as_str(), *is_error), ("done.", false));
    let stats = serde_json::to_value(stats).unwrap();
    assert_eq!(stats["outputTokens"], 15, "the thread's counters, as exec's turn.completed carries them: {stats}");
}

#[test]
fn a_follow_up_steers_the_turn_under_way_and_its_echo_is_taken() {
    let mut c = running();
    let mut s = AppStep::default();
    c.join("also say BANANA", &mut s);
    let w = writes(&s);
    assert_eq!(w[0]["method"], "turn/steer");
    assert_eq!(
        w[0]["params"],
        json!({ "threadId": "th-1", "expectedTurnId": "tu-1", "clientUserMessageId": "wisp-join-1", "input": [{ "type": "text", "text": "also say BANANA" }] })
    );
    let steer_id = w[0]["id"].clone();
    step(&mut c, &json!({ "id": steer_id, "result": { "turnId": "tu-1" } }));
    // the turn's own prompt (no client id) is not a follow-up
    let prompt =
        json!({ "type": "userMessage", "id": "u0", "clientId": null, "content": [{ "type": "text", "text": "sleep then say done" }] });
    assert_eq!(step(&mut c, &note("item/completed", &json!({ "threadId": "th-1", "item": prompt }))).took, Vec::<String>::new());
    let echo =
        json!({ "type": "userMessage", "id": "u1", "clientId": "wisp-join-1", "content": [{ "type": "text", "text": "also say BANANA" }] });
    assert!(
        step(&mut c, &note("item/started", &json!({ "threadId": "th-1", "item": echo.clone() }))).took.is_empty(),
        "taken once completed"
    );
    let s = step(&mut c, &note("item/completed", &json!({ "threadId": "th-1", "item": echo.clone() })));
    assert_eq!(s.took, ["also say BANANA"]);
    assert!(s.lines.is_empty(), "your words are no step of the agent's");
    assert!(step(&mut c, &note("item/completed", &json!({ "threadId": "th-1", "item": echo }))).took.is_empty(), "taken once");
}

#[test]
fn a_steer_turned_down_or_too_late_is_never_taken() {
    let mut c = running();
    let mut s = AppStep::default();
    c.join("also this", &mut s);
    let id = writes(&s)[0]["id"].clone();
    let s = step(&mut c, &json!({ "id": id, "error": { "code": -32600, "message": "expected turn tu-1 is not active" } }));
    assert!(s.took.is_empty() && s.writes.is_empty() && s.lines.is_empty());
    step(&mut c, &note("turn/completed", &json!({ "threadId": "th-1", "turn": { "id": "tu-1", "status": "completed" } })));
    let mut s = AppStep::default();
    c.join("late", &mut s);
    assert!(s.writes.is_empty(), "its turn is over");
    let mut c = AppClient::new(start());
    let mut s = AppStep::default();
    c.join("early", &mut s);
    assert!(s.writes.is_empty(), "no turn yet");
}

#[test]
#[allow(clippy::many_single_char_names)]
fn a_resume_a_fork_images_and_a_failed_turn() {
    let mut c = AppClient::new(AppStart {
        resume: Some("th-0".into()),
        images: vec!["/a.png".into()],
        hook_trust: true,
        full: false,
        model: None,
        ..start()
    });
    let w = writes(&step(&mut c, &json!({ "id": 0, "result": {} })));
    assert_eq!(w[1]["method"], "thread/resume");
    assert_eq!(
        w[1]["params"],
        json!({ "cwd": "/r", "approvalPolicy": "never", "threadId": "th-0", "config": { "bypass_hook_trust": true } })
    );
    let w = writes(&step(&mut c, &json!({ "id": 1, "result": { "thread": { "id": "th-0" } } })));
    assert_eq!(w[0]["params"]["input"][1], json!({ "type": "localImage", "path": "/a.png" }));
    step(&mut c, &json!({ "id": 2, "result": { "turn": { "id": "tu-9" } } }));
    let s = step(
        &mut c,
        &note(
            "turn/completed",
            &json!({ "threadId": "th-0", "turn": { "id": "tu-9", "status": "failed", "error": { "message": "401 Unauthorized" } } }),
        ),
    );
    assert!(s.close);
    let mut p = CodexParser::new(CodexOptions::default());
    let mut out = Vec::new();
    for l in &s.lines {
        p.line(l, 0, &mut out);
    }
    p.close(&Exit { code: Some(0), ..Exit::default() }, 0, &mut out);
    let Some(Out::Event(HarnessEvent::Result(r))) = out.last() else { panic!("{out:?}") };
    assert_eq!((r.text.as_str(), r.is_error), ("401 Unauthorized", true));

    let mut c = AppClient::new(AppStart { resume: Some("th-0".into()), fork: true, ..start() });
    assert_eq!(writes(&step(&mut c, &json!({ "id": 0, "result": {} })))[1]["method"], "thread/fork");
}

#[test]
fn another_threads_events_and_the_servers_requests_never_stall_the_turn() {
    let mut c = running();
    let sub = json!({ "type": "agentMessage", "id": "x", "text": "a subagent's" });
    assert_eq!(step(&mut c, &note("item/completed", &json!({ "threadId": "th-sub", "item": sub }))).lines, Vec::<String>::new());
    let s = step(&mut c, &note("turn/completed", &json!({ "threadId": "th-1", "turn": { "id": "tu-other", "status": "completed" } })));
    assert!(!s.close, "not this turn");
    let ask = json!({ "id": 7, "method": "item/commandExecution/requestApproval", "params": { "threadId": "th-1" } });
    assert_eq!(writes(&step(&mut c, &ask))[0], json!({ "jsonrpc": "2.0", "id": 7, "result": { "decision": "decline" } }));
    let odd = json!({ "id": "r8", "method": "item/tool/requestUserInput", "params": {} });
    assert_eq!(writes(&step(&mut c, &odd))[0]["error"]["code"], -32601);
}

/// ADR-0256: a copy of the thread ends with the turn asked, and each turn says which one it is.
#[test]
fn a_fork_can_end_at_a_turn_and_a_turn_says_its_id() {
    let mut c = AppClient::new(AppStart { resume: Some("th-0".into()), fork: true, until: Some("tu-0".into()), ..start() });
    let w = writes(&step(&mut c, &json!({ "id": 0, "result": {} })));
    assert_eq!((&w[1]["method"], &w[1]["params"]["lastTurnId"]), (&json!("thread/fork"), &json!("tu-0")));
    let s = step(&mut c, &json!({ "id": w[1]["id"], "result": { "thread": { "id": "th-1" } } }));
    let turn = writes(&s)[0]["id"].clone();
    let s = step(&mut c, &json!({ "id": turn, "result": { "turn": { "id": "tu-1" } } }));
    let mut p = CodexParser::new(CodexOptions::default());
    let mut ev = Vec::new();
    for l in &s.lines {
        p.line(l, 0, &mut ev);
    }
    assert!(ev.contains(&Out::Event(HarnessEvent::Session { id: "th-1".into(), at: Some("tu-1".into()) })), "{ev:?}");
}
