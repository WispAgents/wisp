//! Every page, read the way a screen reader does: what you can press has a name that holds the words on it, takes the
//! keyboard, is big enough to hit, and its text stands out from what's behind it (WCAG 2.2 AA), light and dark, at a
//! computer's width and a phone's. The rules are Rune's own audit.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{A11yAuditOptions, Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::panel::Tab;
use wisp_native::settings::PARTS;
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

const OPEN: &str = "t0";

fn task(i: usize, state: &str) -> Value {
    let agent = if i.is_multiple_of(2) { "claude" } else { "codex" };
    json!({ "id": format!("t{i}"), "agent": agent, "state": state, "title": format!("Task {i}: draw only what's on screen"),
        "created_at": 1, "updated_at": 2, "body": { "cwd": "/code/web", "mode": "auto" },
        "summary": { "project": "web", "status": state, "preview": "It draws only the rows on screen now.", "live": "Editing src/list.rs", "changed": { "plus": 12, "minus": 3 } } })
}

fn row(e: &str, id: &str, v: Value) -> Row {
    Row { e: e.to_owned(), id: id.to_owned(), v }
}

fn list() -> Vec<Row> {
    let states = ["review", "running", "waiting", "error", "review", "done"];
    states.iter().enumerate().map(|(i, s)| row("session", &format!("t{i}"), task(i, s))).collect()
}

fn talk() -> Vec<Row> {
    let step = json!({ "kind": "tool", "tool": "run", "label": "Running tests", "callId": "c1", "detail": "cargo test" });
    vec![
        row("session", OPEN, task(0, "review")),
        row(
            "turn",
            "u1",
            json!({ "id": "u1", "idx": 0, "session_id": OPEN, "status": "done", "prompt": "Make it faster", "started_at": 1, "ended_at": 9000, "body": { "agent": "claude" },
            "answer": "## It is faster\n\nThe sort ran on every key. Now [`src/list.rs`](src/list.rs) sorts once.\n\n```rust\nlist.sort();\n```" }),
        ),
        row("event", "1", json!({ "id": 1, "seq": 1, "t": 2, "kind": "tool", "turn_id": "u1", "session_id": OPEN, "body": step })),
    ]
}

fn pages() -> Vec<Page> {
    let mut all =
        vec![Page::Home, Page::New, Page::Task(OPEN.to_owned()), Page::Crew, Page::Scheduled, Page::Later, Page::Settled, Page::Stuff];
    all.extend(PARTS.iter().flat_map(|g| g.iter()).map(|p| Page::Settings(p.0)));
    all
}

fn wrong(dark: bool, size: (f32, f32)) -> Vec<String> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(dark, 2.0));
    rt.frame(0.02);
    rt.update(|s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), list())]);
    });
    let mut out = Vec::new();
    for page in pages() {
        let name = format!("{page:?}");
        rt.update(|s, _| {
            s.go(page);
            s.hear(vec![News::Snapshot(format!("session:{OPEN}"), talk())]);
        });
        for _ in 0..90 {
            rt.frame(0.02);
        }
        let found = rt.a11y_audit_with(&A11yAuditOptions::new().with_contrast(true));
        out.extend(found.into_iter().map(|x| format!("{name}: {} {:?} {}: {}", x.role, x.key, x.rule, x.detail)));
    }
    // what opens over a page
    let mut over = |rt: &mut Runtime<App>, name: &str| {
        for _ in 0..60 {
            rt.frame(0.02);
        }
        let found = rt.a11y_audit_with(&A11yAuditOptions::new().with_contrast(true));
        out.extend(found.into_iter().map(|x| format!("{name}: {} {:?} {}: {}", x.role, x.key, x.rule, x.detail)));
    };
    rt.update(App::open_find);
    over(&mut rt, "Search");
    rt.update(|s, tx| {
        s.find = None;
        s.go(Page::Crew);
        s.new_member(&json!({ "agent": "claude" }), None, tx);
    });
    over(&mut rt, "A form");
    rt.update(|s, _| {
        s.sheet = None;
        s.go(Page::Task(OPEN.to_owned()));
        s.panel.tab = Some(Tab::Review);
    });
    over(&mut rt, "Review");
    // a page and a small app in an answer, each under its cover
    rt.update(|s, _| {
        s.panel.tab = None;
        let mut said = talk();
        said[1].v["presentation"] = json!({ "blocks": [
            { "type": "preview", "url": "http://localhost:1/", "title": "The new list", "device": "mobile", "caption": "Scroll it" },
            { "type": "app", "title": "Pick a colour", "html": "<h1>Pick</h1><button>Blue</button>" },
        ] });
        s.hear(vec![News::Snapshot(format!("session:{OPEN}"), said)]);
    });
    over(&mut rt, "Covers");
    // whose task it is, beside their face
    rt.update(|s, _| {
        s.crew = vec![json!({ "id": "m1", "name": "Ada", "role": "Reviews what's ready", "agent": "claude" })];
        s.nav.card = Some("m1".to_owned());
        s.nav.only = Some("m1".to_owned());
    });
    over(&mut rt, "A member's card");
    out
}

#[test]
fn every_page_can_be_heard_and_pressed() {
    let looks = [(false, (1280.0, 820.0)), (true, (1280.0, 820.0)), (false, (390.0, 820.0)), (true, (390.0, 820.0))];
    let runs = looks.map(|(dark, size)| (dark, size, std::thread::spawn(move || wrong(dark, size))));
    for (dark, size, run) in runs {
        let bad = run.join().unwrap();
        assert!(bad.is_empty(), "dark {dark}, {size:?}:\n{}", bad.join("\n"));
    }
}
