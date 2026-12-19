//! ADR-0221 §2: with `--include-partial-messages`, grok writes Claude Code's `stream_event` lines before each whole
//! message. Each text or thinking delta is a live `Delta`; the whole messages are still said as before. The lines are
//! grok 1.0.112's (grok-4.7, a two-sentence answer), its `system` line left out.
#![allow(clippy::unwrap_used)]

use wisp_grok_core::{GrokArgs, GrokParser, args};
use wisp_harness_kit::{Exit, HarnessEvent, NoDisk, RunPaths, replay};

fn events() -> Vec<HarnessEvent> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/partial/partial-messages.jsonl")).unwrap();
    let mut parser = GrokParser::new(RunPaths::same("/tmp/wisp-partial"));
    let exit = Exit { code: Some(0), signal: None, stderr: String::new(), stopped: false, stop_requested: false };
    replay(&mut parser, &text.lines().collect::<Vec<_>>(), &exit, &mut NoDisk, |i| i64::try_from(i).unwrap_or(0))
}

#[test]
fn text_and_thinking_deltas_are_live_pieces_and_the_text_still_comes_whole() {
    let got = events();
    let live = |thinking: bool| -> String {
        got.iter()
            .filter_map(|e| match e {
                HarnessEvent::Delta { text, thinking: t } if *t == thinking => Some(text.as_str()),
                _ => None,
            })
            .collect()
    };
    let texts: String = got
        .iter()
        .filter_map(|e| match e {
            HarnessEvent::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(!live(true).is_empty(), "grok thinks out loud: {got:?}");
    assert_ne!(texts, "", "grok answered");
    assert!(texts.contains(live(false).trim()), "the live pieces are the message:\n{}\nvs\n{texts}", live(false));
}

#[test]
fn a_streaming_run_asks_for_partial_messages() {
    let a = GrokArgs { prompt_file: "p", mode: "auto", rules: "r", stream: true, ..GrokArgs::default() };
    assert!(args(&a).iter().any(|x| x == "--include-partial-messages"));
    assert!(!args(&GrokArgs { stream: false, ..a }).iter().any(|x| x == "--include-partial-messages"));
}
