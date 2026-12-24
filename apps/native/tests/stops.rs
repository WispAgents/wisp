//! What stops a task on its page: the prompt box's own button, at every width, and nothing in the header.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

fn row(e: &str, id: &str, v: Value) -> Row {
    Row { e: e.to_owned(), id: id.to_owned(), v }
}

/// A task's page, with its conversation or while that is still on its way.
fn open(state: &str, size: (f32, f32), here: bool) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(false, 2.0));
    rt.frame(0.02);
    let task = json!({ "id": "t", "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": state } });
    let status = if state == "running" { "running" } else { "done" };
    let turn = json!({ "id": "u", "idx": 0, "session_id": "t", "status": status, "prompt": "Fix it", "started_at": 1 });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", task.clone())])]);
        s.go(Page::Task("t".to_owned()));
        if here {
            s.hear(vec![News::Snapshot("session:t".to_owned(), vec![row("session", "t", task), row("turn", "u", turn)])]);
        }
    });
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..20 {
        rt.frame(0.02);
    }
}

/// What the box's button says it does, and whether the page has a Stop of its own beside it.
fn says(rt: &mut Runtime<App>) -> (String, bool) {
    let all = rt.elements();
    let on = |k: &str| all.iter().find(|e| e.key.as_deref() == Some(k) && !e.exiting);
    (on("send").and_then(|e| e.label.clone()).unwrap_or_default().to_string(), on("stop").is_some())
}

#[test]
fn the_box_s_button_stops_the_run_while_nothing_is_written() {
    for size in [(1280.0, 820.0), (390.0, 844.0)] {
        for here in [true, false] {
            let mut rt = open("running", size, here);
            assert_eq!(says(&mut rt), ("Stop".to_owned(), false), "{size:?}, its conversation here: {here}");
        }
        let mut rt = open("running", size, true);
        rt.update(|s, _| {
            let of = s.draft_key().to_owned();
            s.drafts.entry(of).or_default().text = "And the tests".into();
        });
        settle(&mut rt);
        assert_eq!(says(&mut rt).0, "Send", "{size:?}: what you wrote goes first");
        let mut rt = open("review", size, true);
        assert_eq!(says(&mut rt), ("Send".to_owned(), false), "{size:?}: nothing runs");
    }
}
