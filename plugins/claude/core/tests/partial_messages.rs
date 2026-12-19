//! ADR-0221 §2: with `--include-partial-messages`, Claude Code writes each piece of the main thread's prose as a
//! `stream_event` line (`content_block_delta` / `text_delta`) before the whole message. The parser says each as a live
//! `Delta`, and still says the whole message as `Text`: the text kept is the same either way. The lines are Claude
//! Code 2.1.345's (Haiku, a two-sentence answer), its `system` lines left out.
#![allow(clippy::unwrap_used)]

use wisp_claude_core::{ClaudeOptions, ClaudeParser};
use wisp_harness_kit::{Exit, HarnessEvent, NoDisk, RunPaths, replay};

fn events(lines: &[&str]) -> Vec<HarnessEvent> {
    let mut parser = ClaudeParser::new(ClaudeOptions { paths: RunPaths::same("/tmp/wisp-partial"), prior: None, unknown_prior: false });
    let exit = Exit { code: Some(0), signal: None, stderr: String::new(), stopped: false, stop_requested: false };
    replay(&mut parser, lines, &exit, &mut NoDisk, |i| i64::try_from(i).unwrap_or(0))
}

fn fixture() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/partial/partial-messages.jsonl")).unwrap()
}

#[test]
fn each_text_delta_is_a_live_piece_and_they_add_up_to_the_whole_message() {
    let text = fixture();
    let got = events(&text.lines().collect::<Vec<_>>());
    let live: String = got
        .iter()
        .filter_map(|e| match e {
            HarnessEvent::Delta { text, thinking: false } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let whole = got
        .iter()
        .find_map(|e| match e {
            HarnessEvent::Text { text } => Some(text.clone()),
            _ => None,
        })
        .unwrap();
    assert!(got.iter().filter(|e| matches!(e, HarnessEvent::Delta { .. })).count() >= 10, "{got:?}");
    assert_eq!(live, whole, "the pieces are the message");
    // the empty thinking and signature deltas say nothing; a thought's start is told once (an empty thought piece)
    let starts = text.lines().filter(|l| l.contains(r#""content_block":{"type":"thinking""#)).count();
    let empty = got.iter().filter(|e| matches!(e, HarnessEvent::Delta { text, .. } if text.is_empty())).count();
    assert_eq!(empty, starts);
    assert!(!got.iter().any(|e| matches!(e, HarnessEvent::Delta { text, thinking: false } if text.is_empty())));
    // and a stream_event line never repeats the session event
    let sessions = got.iter().filter(|e| matches!(e, HarnessEvent::Session { .. })).count();
    assert!(sessions <= 3, "{sessions} session events: one per stream line?");
}

#[test]
fn a_subagents_pieces_are_not_the_main_threads() {
    let line = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"sub says"}},"session_id":"s1","parent_tool_use_id":"toolu_9","uuid":"x"}"#;
    assert!(!events(&[line]).iter().any(|e| matches!(e, HarnessEvent::Delta { .. })));
}

#[test]
fn a_thinking_delta_is_a_live_thought() {
    let line = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me check"}},"session_id":"s1","parent_tool_use_id":null}"#;
    assert!(events(&[line]).iter().any(|e| matches!(e, HarnessEvent::Delta { text, thinking: true } if text == "Let me check")));
}

#[test]
fn a_thought_whose_words_are_hidden_is_still_told_at_its_start() {
    let line = r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}},"session_id":"s1","parent_tool_use_id":null}"#;
    assert!(events(&[line]).iter().any(|e| matches!(e, HarnessEvent::Delta { text, thinking: true } if text.is_empty())));
    let text = r#"{"type":"stream_event","event":{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}},"session_id":"s1","parent_tool_use_id":null}"#;
    assert!(!events(&[text]).iter().any(|e| matches!(e, HarnessEvent::Delta { .. })));
}
