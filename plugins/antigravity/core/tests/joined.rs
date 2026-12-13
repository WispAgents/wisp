//! ADR-0217: a follow-up written to agy's open input mid-turn. agy (1.x, probed 2026-12-13) answers its turn, then reads
//! the follow-up (a `user_input` step, no text) and runs it as its next turn on the same process: the second result is
//! the one the turn ends with.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use wisp_antigravity_core::AgyParser;
use wisp_harness_kit::{HarnessEvent, LineParser, Out, RunPaths};

const RUN: [&str; 7] = [
    r#"{"event":"init","conversation_id":"c1","init":{"cwd":"/w"}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c1","step_index":0,"state":"DONE","step_type":"user_input"}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c1","step_index":2,"state":"ACTIVE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"sleep 15; echo slept"}}}}"#,
    r#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"It printed `slept`.\n","num_turns":1}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c1","step_index":6,"state":"DONE","step_type":"user_input"}}"#,
    r#"{"event":"step_update","step_update":{"conversation_id":"c1","step_index":7,"state":"DONE","step_type":"agent_response","text_delta":"It printed `slept`, BANANA\n"}}"#,
    r#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"It printed `slept`, BANANA\n","num_turns":2}}"#,
];

#[test]
fn the_follow_up_agy_reads_after_its_answer_is_echoed_then_answered() {
    let mut p = AgyParser::new(RunPaths::same("/w".to_owned()));
    let mut out = Vec::new();
    for l in RUN {
        p.line(l, 0, &mut out);
    }
    let seq: Vec<String> = out
        .iter()
        .filter_map(|o| match o {
            Out::Event(HarnessEvent::UserMessage { text }) => Some(format!("took {text:?}")),
            Out::Event(HarnessEvent::Result(r)) => Some(format!("result {}", r.text.trim())),
            _ => None,
        })
        .collect();
    assert_eq!(seq, ["result It printed `slept`.", "took \"\"", "result It printed `slept`, BANANA"], "the prompt's own input is no echo");
}
