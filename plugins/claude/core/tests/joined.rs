//! ADR-0217: a follow-up that joins a running turn. With `--replay-user-messages`, Claude Code echoes each user line it
//! takes from stdin (`isReplay: true`), as it takes it: the parser says so (`UserMessage`), so the runtime knows whether
//! the CLI read the follow-up into the turn (echo before the result) or runs it as its next turn (echo after). The
//! lines are Claude Code 2.1.345's, from a turn that ran `sleep 8` while a follow-up was written mid-tool.
#![allow(clippy::unwrap_used)]

use wisp_claude_core::{ClaudeOptions, ClaudeParser};
use wisp_harness_kit::{Exit, HarnessEvent, NoDisk, RunPaths, replay};

fn events(lines: &[&str]) -> Vec<HarnessEvent> {
    let mut parser = ClaudeParser::new(ClaudeOptions { paths: RunPaths::same("/tmp/wisp-join"), prior: None, unknown_prior: false });
    let exit = Exit { code: Some(0), signal: None, stderr: String::new(), stopped: false, stop_requested: false };
    replay(&mut parser, lines, &exit, &mut NoDisk, |i| i64::try_from(i).unwrap_or(0))
}

const PROMPT: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Run sleep 8 with Bash, then reply."}]},"session_id":"s1","parent_tool_use_id":null,"uuid":"u1","isReplay":true}"#;
const TOOL: &str = r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"sleep 8; echo slept"}}],"stop_reason":null},"session_id":"s1","parent_tool_use_id":null,"uuid":"a1"}"#;
const OUTPUT: &str = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"slept","is_error":false}]},"session_id":"s1","parent_tool_use_id":null,"uuid":"u2","tool_use_result":{"stdout":"slept","stderr":""}}"#;
const JOINED: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Also: end your reply with the word BANANA."}]},"session_id":"s1","parent_tool_use_id":null,"uuid":"u3","isReplay":true}"#;
const ANSWER: &str = r#"{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"text","text":"slept\n\nBANANA"}],"stop_reason":"end_turn"},"session_id":"s1","parent_tool_use_id":null,"uuid":"a2"}"#;
const RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false,"duration_ms":10500,"num_turns":2,"result":"slept\n\nBANANA","session_id":"s1","total_cost_usd":0.01,"usage":{"input_tokens":10,"output_tokens":5}}"#;

#[test]
fn an_echoed_user_line_is_a_user_message_and_a_tool_result_stays_one() {
    let got = events(&[PROMPT, TOOL, OUTPUT, JOINED, ANSWER, RESULT]);
    let users: Vec<&str> = got
        .iter()
        .filter_map(|e| match e {
            HarnessEvent::UserMessage { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(users, ["Run sleep 8 with Bash, then reply.", "Also: end your reply with the word BANANA."]);
    assert!(got.iter().any(|e| matches!(e, HarnessEvent::ToolOutput { id, text } if id == "toolu_1" && text == "slept")), "{got:?}");
    // the follow-up's echo comes before the result: it was read into this turn
    let joined = got.iter().position(|e| matches!(e, HarnessEvent::UserMessage { text } if text.contains("BANANA"))).unwrap();
    let result = got.iter().position(|e| matches!(e, HarnessEvent::Result(_))).unwrap();
    assert!(joined < result);
    assert_eq!(got.iter().filter(|e| matches!(e, HarnessEvent::Result(_))).count(), 1, "one turn");
}

#[test]
fn a_user_line_that_is_not_an_echo_says_nothing() {
    let plain = JOINED.replace(r#","isReplay":true"#, "");
    assert!(!events(&[&plain]).iter().any(|e| matches!(e, HarnessEvent::UserMessage { .. })));
}
