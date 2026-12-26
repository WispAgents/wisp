//! A task whose answer is in offers Settle and For later by name under it, on a computer and on a phone, and once each.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

const SIZES: [(f32, f32); 4] = [(1280.0, 820.0), (390.0, 844.0), (320.0, 640.0), (844.0, 390.0)];

fn row(e: &str, id: &str, v: Value) -> Row {
    Row { e: e.to_owned(), id: id.to_owned(), v }
}

/// A task in this state, open on its page.
fn with(size: (f32, f32), state: &str, status: &str) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    rt.frame(0.02);
    let v = json!({ "id": "t", "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web", "mode": "auto" }, "summary": { "project": "web", "status": status } });
    let turn = json!({ "id": "u1", "idx": 0, "session_id": "t", "status": status, "prompt": "Make it faster", "started_at": 1,
        "body": { "agent": "claude" } });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", v.clone())])]);
        s.go(Page::Task("t".to_owned()));
        s.hear(vec![News::Snapshot("session:t".to_owned(), vec![row("session", "t", v), row("turn", "u1", turn)])]);
    });
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..30 {
        rt.frame(0.02);
    }
}

fn at(rt: &Runtime<App>, key: &str) -> Vec<[f32; 4]> {
    rt.elements().iter().filter(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect).collect()
}

fn press(rt: &mut Runtime<App>, [x, y, w, h]: [f32; 4]) {
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
    settle(rt);
}

#[test]
fn a_finished_task_offers_both_by_name_under_its_answer() {
    for size in SIZES {
        let mut rt = with(size, "review", "done");
        let foot = at(&rt, "away");
        assert_eq!(foot.len(), 1, "{size:?}: the line is under the answer");
        for key in ["settle", "later-t"] {
            let all = at(&rt, key);
            assert_eq!(all.len(), 1, "{size:?}: {key} is there once: {all:?}");
            let [x, y, w, h] = all[0];
            assert!(w > 60.0, "{size:?}: {key} has its name, not only its mark: {w}");
            assert!(x >= 0.0 && x + w <= size.0 && y + h <= size.1, "{size:?}: {key} is on the screen: {:?}", all[0]);
            assert!(y >= foot[0][1] - 1.0, "{size:?}: {key} is in that line");
        }
        let later = at(&rt, "later-t")[0];
        press(&mut rt, later);
        assert!(!at(&rt, "back-0").is_empty(), "{size:?}: For later asks when it comes back");
        let mut rt = with(size, "review", "done");
        let done = at(&rt, "settle")[0];
        press(&mut rt, done);
        assert!(at(&rt, "away").is_empty(), "{size:?}: settled, it has nothing to settle");
    }
}

#[test]
fn a_working_phone_keeps_them_in_its_top_bar() {
    let rt = with((390.0, 844.0), "running", "running");
    assert_eq!(at(&rt, "away").len(), 0, "nothing is under an answer that is still coming");
    for key in ["settle", "later-t"] {
        let all = at(&rt, key);
        assert!(all.len() == 1 && all[0][1] < 60.0, "{key}: {all:?}");
    }
}
