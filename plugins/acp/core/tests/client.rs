//! An ACP run end to end through the sans-IO client: what it writes, what it reports (ADR-0158 §6).
#![allow(clippy::assert_is_empty, clippy::needless_pass_by_value)]

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_acp_core::{AcpClient, Plan};
use wisp_runtime_api::harness::{Exit, HarnessChangeOp, HarnessEvent, HarnessParser, ParserInput, ParserOutput, StopHow};
use wisp_runtime_api::model::{Mode, ToolKind};

fn plan(mode: Mode) -> Plan {
    Plan { cwd: "/r/app".into(), prompt: "fix the add bug".into(), mode, ..Plan::default() }
}

fn feed(c: &mut AcpClient, input: ParserInput<'_>) -> ParserOutput {
    let mut out = ParserOutput::default();
    c.on(input, 0, &mut out);
    out
}

fn line(c: &mut AcpClient, v: &Value) -> ParserOutput {
    feed(c, ParserInput::Stdout(&v.to_string()))
}

fn writes(out: &ParserOutput) -> Vec<Value> {
    out.writes
        .iter()
        .flat_map(|w| String::from_utf8_lossy(w).lines().map(|l| serde_json::from_str(l).unwrap_or(Value::Null)).collect::<Vec<_>>())
        .collect()
}

fn update(u: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": u } })
}

fn init_ok(caps: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 0, "result": { "protocolVersion": 1, "agentCapabilities": caps, "agentInfo": { "name": "gemini-cli", "version": "0.72.0" } } })
}

/// initialize → session/new → session/prompt, the session id reported.
fn opened(mode: Mode) -> AcpClient {
    let mut c = AcpClient::new(plan(mode));
    let out = line(&mut c, &init_ok(json!({})));
    let w = writes(&out);
    assert_eq!(w[0]["method"], "session/new");
    assert_eq!(w[0]["params"]["cwd"], "/r/app");
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "result": { "sessionId": "s1" } }));
    assert!(out.events.contains(&HarnessEvent::Session { id: "s1".into(), at: None }));
    let w = writes(&out);
    assert_eq!(w[0]["method"], "session/prompt");
    assert_eq!(w[0]["params"]["prompt"][0], json!({ "type": "text", "text": "fix the add bug" }));
    c
}

#[test]
fn the_first_write_is_initialize_with_no_client_fs_or_terminal() {
    let w: Value = serde_json::from_slice(&AcpClient::first()).unwrap_or(Value::Null);
    assert_eq!(w["id"], 0);
    assert_eq!(w["method"], "initialize");
    assert_eq!(w["params"]["protocolVersion"], 1);
    assert_eq!(w["params"]["clientCapabilities"]["terminal"], false);
    assert_eq!(w["params"]["clientCapabilities"]["fs"]["writeTextFile"], false);
}

#[test]
fn a_turn_streams_text_tools_and_changes_then_one_result() {
    let mut c = opened(Mode::Auto);
    let mut events = Vec::new();
    // a message split over chunks is one Text, flushed when a tool call comes
    events.extend(
        line(&mut c, &update(json!({ "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "look at add" } })))
            .events,
    );
    events.extend(
        line(&mut c, &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "I'll " } }))).events,
    );
    events.extend(
        line(&mut c, &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "fix it." } }))).events,
    );
    events.extend(
        line(
            &mut c,
            &update(
                json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Edit src/add.ts", "kind": "edit", "status": "pending",
                "locations": [{ "path": "/r/app/src/add.ts" }] }),
            ),
        )
        .events,
    );
    events.extend(
        line(
            &mut c,
            &update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed",
                "content": [{ "type": "diff", "path": "/r/app/src/add.ts", "oldText": "a - b", "newText": "a + b" }] })),
        )
        .events,
    );
    // the same diff again (an agent repeating its content) is one change
    events.extend(
        line(
            &mut c,
            &update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed",
                "content": [{ "type": "diff", "path": "/r/app/src/add.ts", "oldText": "a - b", "newText": "a + b" }] })),
        )
        .events,
    );
    events.extend(
        line(&mut c, &update(json!({ "sessionUpdate": "tool_call", "toolCallId": "t2", "title": "npm test", "kind": "execute", "rawInput": { "command": "npm test" } })))
            .events,
    );
    events.extend(
        line(
            &mut c,
            &update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t2", "status": "completed",
                "content": [{ "type": "content", "content": { "type": "text", "text": "3 passed" } }] })),
        )
        .events,
    );
    events.extend(
        line(&mut c, &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "Fixed." } }))).events,
    );
    events.extend(line(&mut c, &update(json!({ "sessionUpdate": "plan", "entries": [] }))).events);
    let end = line(&mut c, &json!({ "jsonrpc": "2.0", "id": 2, "result": { "stopReason": "end_turn" } }));
    events.extend(end.events.clone());

    // ADR-0221 §2: each chunk is also said as it comes, a live piece the runtime shows and never stores
    let (pieces, events): (Vec<HarnessEvent>, Vec<HarnessEvent>) =
        events.into_iter().partition(|e| matches!(e, HarnessEvent::Delta { .. }));
    assert_eq!(
        pieces,
        [
            HarnessEvent::Delta { text: "look at add".into(), thinking: true },
            HarnessEvent::Delta { text: "I'll ".into(), thinking: false },
            HarnessEvent::Delta { text: "fix it.".into(), thinking: false },
            HarnessEvent::Delta { text: "Fixed.".into(), thinking: false },
        ]
    );
    assert_eq!(events[0], HarnessEvent::Thinking { text: Some("look at add".into()) });
    assert_eq!(events[1], HarnessEvent::Text { text: "I'll fix it.".into() });
    assert!(matches!(&events[2], HarnessEvent::Tool { kind: ToolKind::Edit, label, file: Some(f), id: Some(i), .. }
        if label == "Edit src/add.ts" && f == "src/add.ts" && i == "t1"));
    let changes: Vec<&HarnessEvent> = events.iter().filter(|e| matches!(e, HarnessEvent::Change { .. })).collect();
    assert_eq!(changes.len(), 1);
    assert!(
        matches!(changes[0], HarnessEvent::Change { file, op: HarnessChangeOp::Edit, edits, .. } if file == "src/add.ts" && edits[0].after == "a + b")
    );
    assert!(events.iter().any(|e| matches!(e, HarnessEvent::Tool { kind: ToolKind::Run, detail: Some(d), .. } if d == "npm test")));
    assert!(events.contains(&HarnessEvent::ToolOutput { id: "t2".into(), text: "3 passed".into() }));
    let results: Vec<&HarnessEvent> = events.iter().filter(|e| e.is_result()).collect();
    assert_eq!(results.len(), 1);
    assert!(
        matches!(results[0], HarnessEvent::Result { text, is_error: false, stopped: false, stop_reason: Some(r), .. } if text == "Fixed." && r == "end_turn")
    );
    assert!(end.close_stdin);
    assert_eq!(end.stop, Some(StopHow::Terminate));
    // the process going after its result adds nothing
    let exit = feed(&mut c, ParserInput::Exit(&Exit { code: Some(0), ..Exit::default() }));
    assert!(exit.events.is_empty());
}

#[test]
fn permissions_follow_the_mode_and_a_refusal_is_blocked_with_its_rule() {
    let ask = |id: &str, kind: &str| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": { "sessionId": "s1",
            "toolCall": { "toolCallId": "t9", "title": "rm -rf build", "kind": kind, "rawInput": { "command": "rm -rf build" } },
            "options": [ { "optionId": "yes", "name": "Allow", "kind": "allow_once" }, { "optionId": "always", "name": "Always", "kind": "allow_always" },
                         { "optionId": "no", "name": "Reject", "kind": "reject_once" } ] } })
    };
    let mut c = opened(Mode::Edits);
    let out = line(&mut c, &ask("p1", "edit"));
    assert_eq!(
        writes(&out)[0],
        json!({ "jsonrpc": "2.0", "id": "p1", "result": { "outcome": { "outcome": "selected", "optionId": "yes" } } })
    );
    assert!(out.events.is_empty());
    let out = line(&mut c, &ask("p2", "execute"));
    assert_eq!(writes(&out)[0]["result"]["outcome"], json!({ "outcome": "selected", "optionId": "no" }));
    assert_eq!(
        out.events,
        vec![HarnessEvent::Blocked { tool: "rm -rf build".into(), detail: "rm -rf build".into(), rule: Some("acp:execute".into()) }]
    );

    // the user allowed that rule: the retry runs it
    let mut p = plan(Mode::Edits);
    p.grants = vec!["acp:execute".into()];
    let mut c = AcpClient::new(p);
    let _ = line(&mut c, &init_ok(json!({})));
    let _ = line(&mut c, &json!({ "jsonrpc": "2.0", "id": 1, "result": { "sessionId": "s1" } }));
    let out = line(&mut c, &ask("p3", "execute"));
    assert_eq!(writes(&out)[0]["result"]["outcome"]["optionId"], "yes");

    // Plan mode reads only
    let mut c = opened(Mode::Plan);
    let out = line(&mut c, &ask("p4", "edit"));
    assert_eq!(writes(&out)[0]["result"]["outcome"]["optionId"], "no");
    let out = line(&mut c, &ask("p5", "read"));
    assert_eq!(writes(&out)[0]["result"]["outcome"]["optionId"], "yes");
}

#[test]
fn a_request_wisp_doesnt_serve_is_answered_not_left_hanging() {
    let mut c = opened(Mode::Auto);
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": 7, "method": "fs/read_text_file", "params": { "path": "/etc/hosts" } }));
    let w = writes(&out);
    assert_eq!(w[0]["id"], 7);
    assert_eq!(w[0]["error"]["code"], -32601);
}

#[test]
fn a_resume_loads_the_conversation_and_drops_its_replay() {
    let mut p = plan(Mode::Auto);
    p.resume_id = Some("old".into());
    let mut c = AcpClient::new(p);
    let out = line(&mut c, &init_ok(json!({ "loadSession": true })));
    let w = writes(&out);
    assert_eq!(w[0]["method"], "session/load");
    assert_eq!(w[0]["params"]["sessionId"], "old");
    let replay =
        line(&mut c, &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "an old answer" } })));
    assert!(replay.events.is_empty());
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "result": {} }));
    assert!(out.events.contains(&HarnessEvent::Session { id: "old".into(), at: None }));
    assert_eq!(writes(&out)[0]["params"]["sessionId"], "old");
    let end = line(&mut c, &json!({ "jsonrpc": "2.0", "id": 2, "result": { "stopReason": "end_turn" } }));
    assert!(matches!(&end.events[0], HarnessEvent::Result { text, .. } if text.is_empty()), "the replay isn't this turn's answer");
}

#[test]
fn a_resume_the_agent_cant_take_or_lost_starts_a_new_session() {
    // it can't load: a new session at once
    let mut p = plan(Mode::Auto);
    p.resume_id = Some("old".into());
    let mut c = AcpClient::new(p.clone());
    let w = writes(&line(&mut c, &init_ok(json!({}))));
    assert_eq!(w[0]["method"], "session/new");
    // it lost the conversation: a new session after the error
    let mut c = AcpClient::new(p);
    let w = writes(&line(&mut c, &init_ok(json!({ "loadSession": true }))));
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "error": { "code": -32002, "message": "no such session" } }));
    assert_eq!(writes(&out)[0]["method"], "session/new");
}

#[test]
fn signed_out_shows_the_sign_in_card() {
    let mut c = AcpClient::new(plan(Mode::Auto));
    let _ = line(&mut c, &init_ok(json!({})));
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": "Authentication required" } }));
    assert!(
        matches!(&out.events[0], HarnessEvent::Result { is_error: true, auth_failed: true, text, .. } if text.contains("Authentication required"))
    );
    assert_eq!(out.stop, Some(StopHow::Terminate));
}

#[test]
fn a_saved_authenticate_key_is_sent_before_every_session() {
    // ADR-0166: Gemini CLI keeps a key given in `authenticate` only while it runs, so each run sends it again
    let auth = Some(wisp_acp_core::auth::KeyAuth { method: "gemini-api-key".into(), key: "k1".into() });
    let mut c = AcpClient::new(Plan { auth: auth.clone(), ..plan(Mode::Auto) });
    let w = writes(&line(&mut c, &init_ok(json!({}))));
    assert_eq!(w[0]["method"], "authenticate");
    assert_eq!(w[0]["params"], json!({ "methodId": "gemini-api-key", "_meta": { "api-key": "k1" } }));
    let w = writes(&line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "result": {} })));
    assert_eq!(w[0]["method"], "session/new");
    // Codex's adapter reads `{apiKey}`: the string refused, the object goes once, and the session opens
    let mut c = AcpClient::new(Plan { auth: auth.clone(), ..plan(Mode::Auto) });
    let w = writes(&line(&mut c, &init_ok(json!({}))));
    let refused =
        json!({ "jsonrpc": "2.0", "id": w[0]["id"], "error": { "code": -32603, "message": "CODEX_API_KEY or OPENAI_API_KEY is not set" } });
    let w = writes(&line(&mut c, &refused));
    assert_eq!(w[0]["params"], json!({ "methodId": "gemini-api-key", "_meta": { "api-key": { "apiKey": "k1" } } }));
    let w = writes(&line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "result": {} })));
    assert_eq!(w[0]["method"], "session/new");
    // turned down both ways: the signed-out card, with the agent's reason
    let mut c = AcpClient::new(Plan { auth, ..plan(Mode::Auto) });
    let w = writes(&line(&mut c, &init_ok(json!({}))));
    let w =
        writes(&line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "error": { "code": -32000, "message": "API key not valid" } })));
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "error": { "code": -32000, "message": "API key not valid" } }));
    assert!(
        matches!(&out.events[0], HarnessEvent::Result { is_error: true, auth_failed: true, text, .. } if text.contains("API key not valid"))
    );
}

#[test]
fn a_chosen_method_is_picked_before_every_session_without_a_key() {
    // ADR-0167: Vertex AI reads its env; Gemini keeps one chosen method in its settings, so each run picks it
    let auth = Some(wisp_acp_core::auth::KeyAuth { method: "vertex-ai".into(), key: String::new() });
    let mut c = AcpClient::new(Plan { auth: auth.clone(), ..plan(Mode::Auto) });
    let w = writes(&line(&mut c, &init_ok(json!({}))));
    assert_eq!(w[0]["params"], json!({ "methodId": "vertex-ai" }));
    let w = writes(&line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "result": {} })));
    assert_eq!(w[0]["method"], "session/new");
    // refused: no key to send another way, so signed out at once
    let mut c = AcpClient::new(Plan { auth, ..plan(Mode::Auto) });
    let w = writes(&line(&mut c, &init_ok(json!({}))));
    let out = line(&mut c, &json!({ "jsonrpc": "2.0", "id": w[0]["id"], "error": { "code": -32000, "message": "no" } }));
    assert!(matches!(&out.events[0], HarnessEvent::Result { is_error: true, auth_failed: true, .. }), "{:?}", out.events);
}

#[test]
fn stop_cancels_the_session_and_ends_the_turn_once() {
    let mut c = opened(Mode::Auto);
    let _ = line(&mut c, &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "half" } })));
    let out = feed(&mut c, ParserInput::Stop);
    assert_eq!(writes(&out)[0], json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "s1" } }));
    assert!(out.events.iter().any(|e| matches!(e, HarnessEvent::Result { stopped: true, text, .. } if text == "half")));
    assert_eq!(out.stop, Some(StopHow::Terminate));
    // its late answer and a permission asked after Stop change nothing but the answer
    let late = line(&mut c, &json!({ "jsonrpc": "2.0", "id": 2, "result": { "stopReason": "cancelled" } }));
    assert!(late.events.is_empty());
    let ask = json!({ "jsonrpc": "2.0", "id": "p", "method": "session/request_permission", "params": { "toolCall": { "kind": "edit" }, "options": [] } });
    assert_eq!(writes(&line(&mut c, &ask))[0]["result"]["outcome"], json!({ "outcome": "cancelled" }));
}

#[test]
fn an_agent_that_dies_or_logs_on_stdout() {
    let mut c = AcpClient::new(plan(Mode::Auto));
    // log lines on stdout are skipped
    assert!(feed(&mut c, ParserInput::Stdout("Loaded cached credentials.")).events.is_empty());
    let out = feed(&mut c, ParserInput::Exit(&Exit { code: Some(1), stderr: "gemini: unknown option --acp".into(), ..Exit::default() }));
    assert!(matches!(&out.events[0], HarnessEvent::Result { is_error: true, text, .. } if text.contains("unknown option")));
    let mut c = AcpClient::new(plan(Mode::Auto));
    let out = feed(&mut c, ParserInput::Exit(&Exit { code: Some(0), ..Exit::default() }));
    assert!(matches!(&out.events[0], HarnessEvent::Result { is_error: true, text, .. } if text.contains("exited before it answered")));
}

#[test]
fn the_mcp_servers_and_folders_go_with_the_session() {
    let mut p = plan(Mode::Auto);
    p.dirs = vec!["/r/lib".into()];
    p.mcp_servers = BTreeMap::from([(
        "wisp".to_owned(),
        json!({ "type": "http", "url": "http://127.0.0.1:1/api/mcp", "headers": { "x-wisp-token": "t" } }),
    )]);
    let mut c = AcpClient::new(p);
    let w = writes(&line(&mut c, &init_ok(json!({ "mcpCapabilities": { "http": true } }))));
    assert_eq!(w[0]["params"]["additionalDirectories"], json!(["/r/lib"]));
    assert_eq!(w[0]["params"]["mcpServers"][0]["type"], "http");
    assert_eq!(w[0]["params"]["mcpServers"][0]["headers"][0]["name"], "x-wisp-token");
}
