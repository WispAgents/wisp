//! Chat mode prompt & inline block parsing: chat mode drops the end-of-turn report while keeping wisp blocks
//! independently toggleable and splicing inline `wisp` blocks right between chat prose.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wisp_runtime_core::blocks::parse_chat;
use wisp_runtime_core::prompt::system::{SystemOpts, block_docs, system_prompt};

#[test]
fn chat_mode_prompt_drops_report_and_keeps_blocks_independent() {
    let with_blocks = system_prompt(&SystemOpts { chat_mode: true, blocks: true, ..SystemOpts::default() });
    assert!(with_blocks.contains("Chat mode"));
    assert!(with_blocks.contains("Your responses in Chat mode"));
    assert!(with_blocks.contains("### Blocks"));
    assert!(!with_blocks.contains("will NOT\nread your transcript"));
    assert!(!with_blocks.contains("Text outside the block is hidden"));

    let plain = system_prompt(&SystemOpts { chat_mode: true, blocks: false, ..SystemOpts::default() });
    assert!(plain.contains("Chat mode"));
    assert!(plain.contains("no `wisp` block"));
    assert!(!plain.contains("### Blocks"));
}

#[test]
fn chat_mode_prompt_keeps_picking_blocks_and_names_the_task_without_a_hero() {
    let chat = system_prompt(&SystemOpts { chat_mode: true, blocks: true, ..SystemOpts::default() });
    // the rules that save the user a follow-up (ship step, preview, checklist) were cut with the report section
    assert!(chat.contains("### Picking blocks"), "{chat}");
    assert!(chat.contains("Changed code the user still has to ship"));
    // no hero in Chat mode: its entry, its "Always first" and its line in the example are gone, and the
    // opening sentence and a top-level topic do its jobs
    assert!(!chat.contains("\"type\":\"hero\""), "{chat}");
    assert!(!chat.contains("Always first"));
    assert!(chat.contains("{\"topic\":\"Rate limit on /login\",\"tags\":[\"auth\",\"rate-limit\"],\"status\":\"done\",\"blocks\":["));
    assert!(chat.contains("Your last message is the turn's answer"));
    // the order a reader meets them in
    let at = |s: &str| chat.find(s).unwrap();
    assert!(at("## Your responses in Chat mode") < at("### Picking blocks"));
    assert!(at("### Picking blocks") < at("### Blocks"));

    // the report keeps its hero
    let report = system_prompt(&SystemOpts::default());
    assert!(report.contains("Always first"));
    assert!(report.contains("\"title\":\"Login now rate-limited\""));
}

#[test]
fn parse_chat_preserves_prose_and_splices_inline_blocks_in_order() {
    let plain = parse_chat("All 12 tests pass after updating `login.ts`.");
    assert!(!plain.fallback);
    assert_eq!(plain.blocks.len(), 1);
    assert_eq!(plain.blocks[0]["type"], "markdown");
    assert_eq!(plain.blocks[0]["text"], "All 12 tests pass after updating `login.ts`.");

    let mixed = "I fixed the timeout in `login.ts`:\n\n```wisp\n{\"blocks\":[{\"type\":\"diff\",\"file\":\"src/login.ts\"}]}\n```\n\nTests are green now.";
    let parsed = parse_chat(mixed);
    assert!(!parsed.fallback);
    assert_eq!(parsed.blocks.len(), 3);
    assert_eq!(parsed.blocks[0]["type"], "markdown");
    assert_eq!(parsed.blocks[0]["text"], "I fixed the timeout in `login.ts`:");
    assert_eq!(parsed.blocks[1]["type"], "diff");
    assert_eq!(parsed.blocks[1]["file"], "src/login.ts");
    assert_eq!(parsed.blocks[2]["type"], "markdown");
    assert_eq!(parsed.blocks[2]["text"], "Tests are green now.");
}

#[test]
fn parse_chat_unclosed_wisp_fence_keeps_the_prose_and_the_next_fence() {
    // render audit doc28a: an unclosed ```wisp block took the next unrelated ``` as its close, dropping the prose
    let text =
        "```wisp\n{\"blocks\":[{\"type\":\"markdown\",\"text\":\"hi\"}]}\n\nProse that should show.\n\n```ts\nconst x = 1;\n```\nafter";
    let parsed = parse_chat(text);
    assert_eq!(parsed.blocks.len(), 2);
    assert_eq!(parsed.blocks[0]["text"], "hi");
    let rest = parsed.blocks[1]["text"].as_str().unwrap_or_default();
    assert!(rest.contains("Prose that should show."), "{rest}");
    assert!(rest.contains("```ts\nconst x = 1;\n```"), "{rest}");
    assert!(rest.ends_with("after"), "{rest}");

    // a closed block still drops its fence
    let closed = parse_chat("```wisp\n{\"blocks\":[{\"type\":\"markdown\",\"text\":\"hi\"}]}\n```\ntail");
    assert_eq!(closed.blocks.len(), 2);
    assert_eq!(closed.blocks[1]["text"], "tail");
}

/// ADR-0243: the answer's block carries the task's tags, so the agent isn't told to call a tool for them first.
#[test]
fn a_chat_answer_carries_the_tasks_tags() {
    let p = parse_chat(
        "Done.\n\n```wisp\n{\"topic\":\"Login limit\",\"tags\":[\"Rate Limit\",\"#auth\",\"auth\"],\"status\":\"done\",\"blocks\":[]}\n```",
    );
    assert_eq!(p.tags, vec!["rate-limit", "auth"]);
    assert_eq!(parse_chat("Just prose.").tags, Vec::<String>::new());
    let chat = system_prompt(&SystemOpts { chat_mode: true, ..SystemOpts::default() });
    assert!(chat.contains("\"tags\":[") && !chat.contains("wisp_tag"));
    // without blocks there is nothing to carry them, and the report's rules are as they were
    for o in [SystemOpts { chat_mode: true, blocks: false, ..SystemOpts::default() }, SystemOpts::default()] {
        assert!(system_prompt(&o).contains("wisp_tag"));
    }
}

#[test]
fn a_chat_answer_says_how_it_ended_with_a_top_level_status() {
    // Chat mode has no hero: the last wisp block's status is the answer's (the row's and the notification's)
    let text = "Merged #1475.\n\n```wisp\n{\"topic\":\"Scroll jump\",\"status\":\"partial\",\"blocks\":[{\"type\":\"next\",\"items\":[\"Release\"]}]}\n```\n\nRelease is left.\n\n```wisp\n{\"status\":\"Done\",\"blocks\":[]}\n```";
    let p = parse_chat(text);
    assert_eq!((p.topic.as_deref(), p.status.as_deref()), (Some("Scroll jump"), Some("done")), "the last one wins, lower-cased");
    assert_eq!(p.blocks.len(), 3, "a status-only fence shows nothing: {:?}", p.blocks);
    // not one of done, partial, blocked, info: no status
    assert_eq!(parse_chat("x\n```wisp\n{\"status\":\"great\",\"blocks\":[{\"type\":\"next\",\"items\":[\"a\"]}]}\n```").status, None);
}

/// ADR-0246: with wisp's tools, Chat mode's instructions stay short, and every block type they name without its fields is
/// one `wisp_blocks` describes.
#[test]
fn chat_mode_with_tools_is_short_and_wisp_blocks_has_what_it_leaves_out() {
    let chat = system_prompt(&SystemOpts { chat_mode: true, apps: true, watch: true, ..SystemOpts::default() });
    assert!(chat.len() < 7_200, "{} bytes", chat.len());
    assert!(!chat.contains("{{") && !chat.contains("{tool}"), "{chat}");
    assert!(chat.contains("mcp__wisp__ask_user") && chat.contains("`wisp_watch`") && chat.contains(", app ("));
    for t in
        ["steps", "stats", "files", "commits", "graph", "tree", "code", "compare", "flow", "chart", "terminal", "map", "blocked", "app"]
    {
        assert!(chat.contains(t), "{t} is named");
        let doc = block_docs(&[t.to_owned()]);
        assert!(doc.starts_with(&format!("- {{\"type\":\"{t}\"")) && doc.matches("\n- {").count() == 0, "{t}: {doc}");
    }
    let bare = system_prompt(&SystemOpts { chat_mode: true, ..SystemOpts::default() });
    assert!(!bare.contains("wisp_watch") && !bare.contains(", app ("));
    // no tools to read them with: the fields are all there
    let without = system_prompt(&SystemOpts { chat_mode: true, ask_tool: None, ..SystemOpts::default() });
    assert!(without.contains("\"type\":\"flow\"") && without.contains("Your responses in Chat mode"));
}
