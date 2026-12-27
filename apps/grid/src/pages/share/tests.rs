//! What the shared page shows of each kind of message, that nothing in it is markup, and that an old share still reads.
use serde_json::json;

use super::*;
use crate::pages::share_page;

fn cfg() -> PageCfg {
    PageCfg { name: "wisp Grid".into(), domain: "wisp.localhost".into(), public_url: "http://wisp.localhost:8080".into() }
}

fn card(title: &str) -> ShareCard {
    ShareCard { id: "abc".into(), kind: "task".into(), title: title.into(), from: "ada".into(), version: 1, ..ShareCard::default() }
}

fn page(content: &Value) -> String {
    share_page(&cfg(), &card("Fix login"), content, None)
}

fn full(turn: &Value, steps: &Value) -> Value {
    json!({ "needs": ["harness:claude"], "spec": { "prompt": "p", "model": "claude-opus-5-6" }, "history": [{ "turn": turn, "steps": steps }] })
}

#[test]
fn a_full_share_reads_as_the_conversation_it_was() {
    let steps = json!([
        { "kind": "text", "text": "Looking first." },
        { "kind": "thinking", "text": "a private thought" },
        { "kind": "tool", "tool": "run", "label": "npm test", "callId": "a" },
        { "kind": "tool_error", "name": "Bash", "callId": "a", "text": "1 failed" },
        { "kind": "tool", "tool": "read", "label": "Read a.ts", "callId": "b" },
        { "kind": "text", "text": "All **done**." },
    ]);
    let turn = json!({ "prompt": "Fix it, see @[Login](wisp:01aa0000)", "status": "done", "agent": "claude", "model": "claude-opus-5-6",
        "startedAt": 1_000, "endedAt": 193_000, "text": "All **done**.", "attachments": [{ "name": "shot.png" }] });
    let p = page(&full(&turn, &steps));
    assert!(p.contains("Fix it, see @Login</p>") && p.contains("With 1 file: shot.png"), "{p}");
    assert!(p.contains("Shared by <b>ada</b>, Claude Code, Opus 5.6"), "{p}");
    assert!(p.contains("Worked for 3m 12s, 2 steps, 1 failed"), "{p}");
    assert!(p.contains("Looking first.") && p.contains(">1 failed</pre>") && !p.contains("a private thought"), "{p}");
    assert_eq!(p.matches("All <strong>done</strong>.").count(), 1, "the answer once, not again among the steps: {p}");
    let (ask, work, answer) = (p.find("Fix it,"), p.find("Worked for"), p.find("All <strong>"));
    assert!(ask < work && work < answer, "in the order it went");
    assert!(!p.contains("<script") && !p.contains(" style="), "no script and no style of its own: the CSP refuses both");
}

#[test]
fn each_kind_of_block_is_drawn_and_what_only_works_there_is_left_out() {
    let blocks = json!([
        { "type": "hero", "title": "Login fixed", "summary": "It holds now." },
        { "type": "markdown", "text": "- one\n- two" },
        { "type": "diff", "file": "a.ts", "before": "x\ny", "after": "x\nz" },
        { "type": "tests", "command": "npm test", "passed": 12, "failed": 1, "failures": [{ "name": "holds", "message": "got 200", "file": "t.ts:4" }] },
        { "type": "image", "path": "/Users/ada/shot.png", "caption": "The new page" },
        { "type": "image", "src": "data:image/png;base64,iVBORw0KGgo=", "caption": "Its picture" },
        { "type": "image", "src": "data:image/svg+xml;base64,PHN2Zz4=" },
        { "type": "checklist", "items": [{ "text": "Ship it", "done": true }] },
        { "type": "code", "code": "let a = 1;" },
        { "type": "terminal", "command": "ls", "output": "a.ts" },
        { "type": "files", "items": [{ "path": "a.ts", "change": "modified", "note": "the check" }] },
        { "type": "stats", "items": [{ "label": "passing", "value": 12 }] },
        { "type": "chart", "items": [{ "label": "after", "value": 95 }] },
        { "type": "question", "question": "Which one?", "options": [{ "label": "The first" }] },
        { "type": "preview", "url": "http://localhost:5173/x", "title": "a preview" },
        { "type": "actions", "items": [{ "label": "Deploy", "command": "make deploy" }] },
    ]);
    let p = page(
        &json!({ "spec": { "prompt": "p" }, "report": { "answers": [{ "prompt": "p", "status": "done", "blocks": blocks }], "files": ["a.ts"] } }),
    );
    for shown in [
        "Login fixed",
        "It holds now.",
        "<li>one</li>",
        "- y</span>",
        "+ z</span>",
        "12 passed, 1 failed",
        "got 200",
        "t.ts:4",
        "The new page",
        "isn’t part of the shared page",
        r#"src="data:image/png;base64,iVBORw0KGgo=""#,
        "Ship it",
        "let a = 1;",
        "$ ls\na.ts",
        "the check",
        "passing",
        "95",
        "Which one?",
        "The first",
    ] {
        assert!(p.contains(shown), "{shown}: {p}");
    }
    for gone in ["/Users/ada", "svg+xml", "localhost:5173", "make deploy", "a preview", "file changed"] {
        assert!(!p.contains(gone), "{gone}: {p}");
    }
}

#[test]
fn nothing_a_sharer_or_an_agent_wrote_is_markup() {
    let evil = "<script>alert(1)</script><img src=x onerror=alert(1)>\"'><svg/onload=alert(1)>[x](javascript:alert(1))";
    let every: Vec<Value> = [
        "hero", "markdown", "callout", "checklist", "steps", "tests", "files", "tree", "image", "video", "question", "stats", "chart", "code",
        "terminal", "diff", "commits", "graph", "compare", "walk", "flow", "map", "doc", "blocked", "preview", "app", evil,
    ]
    .iter()
    .map(|kind| {
        let item = json!({ "title": evil, "text": evil, "detail": evil, "label": evil, "value": evil, "delta": evil, "path": evil, "note": evil,
            "change": evil, "name": evil, "message": evil, "file": evil, "hash": evil, "branch": evil, "address": evil, "why": evil, "tone": evil, "status": evil });
        json!({ "type": kind, "title": evil, "summary": evil, "text": evil, "command": evil, "caption": evil, "src": format!("data:image/png;base64,{evil}"),
            "question": evil, "code": evil, "language": evil, "output": evil, "file": evil, "before": { "label": evil, "items": [evil] }, "after": evil,
            "unit": evil, "tone": evil, "into": evil, "merge": "ready", "items": [item], "options": [item], "stops": [{ "title": evil, "say": evil, "file": evil, "code": evil }], "failures": [item], "commits": [item],
            "conflicts": [item], "places": [item], "nodes": [{ "id": evil, "label": evil }], "edges": [[evil, evil, evil]],
            "fallback": [{ "type": "markdown", "text": evil }] })
    })
    .chain([json!({ "type": "diff", "file": evil, "before": evil, "after": "x" })])
    .collect();
    let turn = json!({ "prompt": evil, "agent": evil, "model": evil, "status": evil, "text": evil, "presentation": { "blocks": every }, "attachments": [{ "name": evil }] });
    let steps = json!([
        { "kind": "tool", "tool": evil, "label": evil, "title": format!("{evil}!"), "callId": "a" }, { "kind": "tool_output", "callId": "a", "text": evil },
        { "kind": "tool_error", "name": evil, "text": evil }, { "kind": "blocked", "detail": evil }, { "kind": "notice", "text": evil }, { "kind": "text", "text": format!("{evil}.") },
    ]);
    let content =
        json!({ "needs": [format!("harness:{evil}")], "history": [{ "turn": turn, "steps": steps }], "report": { "files": [evil] } });
    let c = ShareCard {
        from: evil.into(),
        summary: evil.into(),
        source: evil.into(),
        access: evil.into(),
        avatar: Some(format!("https://x.test/{evil}")),
        ..card(evil)
    };
    let p = share_page(&cfg(), &c, &content, None);
    let own = p.to_ascii_lowercase();
    assert!(!own.contains("<script") && !own.contains("<img src=x") && !own.contains("<svg/") && !own.contains("href=\"javascript"), "{p}");
    // every quote of the evil text is written as a reference, so it can't leave an attribute either
    assert!(!p.contains("alert(1)>") && !p.contains("\"'>"), "{p}");
}

#[test]
fn an_old_share_still_opens() {
    // from before an answer carried its own prompt: the ask, then what it did
    let v = json!({ "spec": { "prompt": "Fix the flaky test" }, "report": { "answers": [{ "text": "Fixed.\n```wisp\n{\"blocks\":[{\"type\":\"hero\",\"title\":\"No longer flakes\"}]}\n```" }], "files": ["t.ts"] } });
    let p = page(&v);
    assert!(
        p.contains("Fix the flaky test") && p.contains("<p>Fixed.</p>") && p.contains("No longer flakes") && p.contains("1 file changed"),
        "{p}"
    );
    assert!(!p.contains("```") && !p.contains("\"blocks\""), "{p}");
    // only the ask; and what isn't a bundle at all: a page, never an error
    assert!(page(&json!({ "spec": { "prompt": "Do it" } })).contains("Only the ask was shared"));
    for odd in [json!({}), Value::Null, json!([1]), json!({ "history": [1, { "turn": 3, "steps": "x" }], "report": 4 })] {
        assert!(page(&odd).contains("<h1"), "{odd}");
    }
}

#[test]
fn an_answer_is_said_once_and_a_cut_off_block_never_shows() {
    let hero = json!({ "type": "hero", "title": "Fake claude finished", "summary": "No question asked." });
    let text = format!("All done.\n```wisp\n{}\n```\n", json!({ "blocks": [hero.clone()] }));
    // QA round 7 #2: the blocks parsed, and as the fenced text they came from
    let h = blocks::answer(&text, std::slice::from_ref(&hero));
    assert_eq!((h.matches("Fake claude finished").count(), h.matches("All done.").count()), (1, 1), "{h}");
    // the words again as a block of their own (what a wisp does with a plain answer)
    let h = blocks::answer("So it is.", &[json!({ "type": "markdown", "text": "So  it is." })]);
    assert_eq!(h.matches("it is.").count(), 1, "{h}");
    let h = blocks::answer("Half.\n```wisp\n{\"blocks\":[\n", &[]);
    assert!(h.contains("Half.") && !h.contains("blocks") && !h.contains("```"), "{h}");
    assert_eq!(blocks::answer("", &[]), "");
}

#[test]
fn how_a_turn_ended_is_said_when_its_answer_doesnt() {
    let one =
        |status: &str, blocks: &Value| page(&json!({ "report": { "answers": [{ "prompt": "p", "status": status, "blocks": blocks }] } }));
    assert!(one("error", &json!([])).contains("It stopped before it finished."));
    assert!(!one("error", &json!([{ "type": "hero", "title": "No network" }])).contains("It stopped before"));
    assert!(one("stopped", &json!([])).contains("It was stopped here."));
    assert!(one("running", &json!([])).contains("still working when this was shared"));
}

#[test]
fn a_long_message_shows_its_start_and_keeps_the_rest_on_the_page() {
    let long = "a line of what I want\n".repeat(60);
    let p = page(&json!({ "spec": { "prompt": long } }));
    assert!(p.contains("Show all of it") && p.matches("a line of what I want").count() == 60);
    assert!(!page(&json!({ "spec": { "prompt": "short" } })).contains("Show all of it"));
}

#[test]
fn the_page_allows_no_script_and_only_the_avatars_it_shows() {
    let c = csp(&[Some("https://avatars.example/u/1?v=4"), None, Some("javascript:x"), Some("http://plain.example/a.png")]);
    assert!(c.starts_with("default-src 'none'; style-src 'sha256-") && !c.contains("unsafe") && !c.contains("script-src"), "{c}");
    assert!(c.contains("img-src 'self' data: https://avatars.example;") && c.contains("frame-ancestors 'none'"), "{c}");
    let with = |a: &str| share_page(&cfg(), &ShareCard { avatar: Some(a.into()), ..card("T") }, &json!({}), None);
    assert!(with("https://avatars.example/u/1").contains(r#"<img src="https://avatars.example/u/1""#));
    assert!(!with("http://plain.example/a.png").contains("plain.example"));
    // an unlisted link stays out of search engines, a published one may be found
    assert!(page(&json!({})).contains("noindex"));
    assert!(!share_page(&cfg(), &ShareCard { published: true, ..card("T") }, &json!({}), None).contains("noindex"));
}

#[test]
fn models_read_as_people_say_them() {
    let all = ["claude-opus-5-6", "claude-sonnet-4-5-20250929", "claude-3-5-haiku-20241022", "gpt-5.2-codex", ""].map(model_name);
    assert_eq!(all, ["Opus 5.6", "Sonnet 4.5", "Haiku 3.5", "gpt-5.2-codex", ""]);
}
