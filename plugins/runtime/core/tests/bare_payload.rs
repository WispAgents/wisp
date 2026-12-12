//! A model that forgets the `wisp` fence (Haiku, building an APK: prose, then its payload as a bare paragraph) still
//! gets its blocks shown, not raw JSON; JSON that is not a wisp payload stays prose.

use serde_json::Value;
use wisp_runtime_core::blocks::{parse, parse_chat};

const HAIKU: &str = "make apk succeeded, and the APK is in My Stuff for download to your phone.\n\n\
{\"topic\":\"Build hello-debug.apk\",\"status\":\"done\",\"blocks\":[{\"type\":\"stuff\",\"id\":\"01a2\",\"note\":\"hello-debug.apk\"},\
{\"type\":\"next\",\"items\":[\"Rebuild\"]}],\"next_status\":\"done\"}\n\n\
To install: open the stuff card on your phone.";

fn types(blocks: &[Value]) -> Vec<&str> {
    blocks.iter().filter_map(|b| b.get("type").and_then(Value::as_str)).collect()
}

#[test]
fn an_unfenced_payload_is_read_as_blocks_in_chat_mode_with_the_prose_around_it() {
    let p = parse_chat(HAIKU);
    assert!(!p.fallback);
    assert_eq!(types(&p.blocks), ["markdown", "stuff", "next", "markdown"]);
    assert_eq!(p.blocks[0]["text"], "make apk succeeded, and the APK is in My Stuff for download to your phone.");
    assert_eq!(p.blocks[3]["text"], "To install: open the stuff card on your phone.");
    assert_eq!(p.topic.as_deref(), Some("Build hello-debug.apk"));
    assert_eq!(p.status.as_deref(), Some("done"));
}

#[test]
fn an_unfenced_payload_is_read_as_blocks_in_report_mode() {
    let p = parse(HAIKU);
    assert!(!p.fallback);
    assert_eq!(types(&p.blocks), ["stuff", "next"]);
    assert_eq!(p.notes.as_deref(), Some("make apk succeeded, and the APK is in My Stuff for download to your phone."));
    assert_eq!(p.topic.as_deref(), Some("Build hello-debug.apk"));
}

#[test]
fn json_that_is_not_a_wisp_payload_stays_prose() {
    for text in [
        "Your config:\n\n{\"name\":\"app\",\"version\":2}",
        "No typed blocks:\n{\"blocks\":[{\"text\":\"x\"}]}",
        "Mid-line is prose: see {\"blocks\":[{\"type\":\"markdown\",\"text\":\"x\"}]}",
    ] {
        let p = parse_chat(text);
        assert_eq!(types(&p.blocks), ["markdown"], "{text}");
        assert_eq!(p.blocks[0]["text"], text);
    }
}

#[test]
fn a_fenced_block_wins_over_bare_json_in_the_same_answer() {
    let text = "Example payload:\n{\"blocks\":[{\"type\":\"markdown\",\"text\":\"sample\"}]}\n\n```wisp\n{\"blocks\":[{\"type\":\"callout\",\"text\":\"real\"}]}\n```";
    let p = parse_chat(text);
    assert_eq!(types(&p.blocks), ["markdown", "callout"]);
    assert!(p.blocks[0]["text"].as_str().is_some_and(|t| t.contains("sample")));
}
