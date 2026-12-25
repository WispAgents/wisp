//! What waits for a working task takes one line over the box, and shows the rest when asked.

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

/// A working task with this many messages queued and this many check-ins set.
fn with(size: (f32, f32), queued: usize, set: usize) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    rt.frame(0.02);
    let queue: Vec<Value> = (1..=queued).map(|i| json!({ "id": format!("q{i}"), "text": format!("Message number {i}") })).collect();
    let later: Vec<Value> = (1..=set)
        .map(|i| json!({ "id": format!("l{i}"), "text": "Look", "waitingOn": format!("check {i}"), "at": 4_102_444_800_000_i64 + i64::try_from(i).unwrap() }))
        .collect();
    let v = json!({ "id": "t", "agent": "claude", "state": "running", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web", "mode": "auto" }, "summary": { "project": "web", "status": "running" }, "queue": queue, "later": later });
    let turn = json!({ "id": "u1", "idx": 0, "session_id": "t", "status": "running", "prompt": "Make it faster", "started_at": 1, "body": { "agent": "claude" } });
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

/// The lines that wait, by their keys, and where each is.
fn lines(rt: &Runtime<App>) -> Vec<(String, [f32; 4])> {
    let waits = |k: &str| k.starts_with("next-q") || k.starts_with("due-");
    rt.elements().iter().filter(|e| !e.exiting).filter_map(|e| Some((e.key.clone().filter(|k| waits(k))?, e.rect))).collect()
}

fn press(rt: &mut Runtime<App>) {
    let [x, y, w, h] = rt.elements().iter().find(|e| e.key.as_deref() == Some("next-more")).unwrap().rect;
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
    settle(rt);
}

#[test]
fn many_that_wait_take_one_line_and_open_in_place() {
    for size in [(1280.0, 820.0), (390.0, 844.0), (320.0, 640.0)] {
        for (queued, set) in [(3, 0), (0, 3), (2, 2), (12, 5)] {
            let mut rt = with(size, queued, set);
            let first = if queued > 0 { "next-q1" } else { "due-l1" };
            let now = lines(&rt);
            assert_eq!(now.len(), 1, "{size:?} {queued}+{set}: {now:?}");
            assert_eq!(now[0].0, first);
            let more = rt.elements().iter().find(|e| e.key.as_deref() == Some("next-more")).map(|e| e.rect).unwrap();
            assert!(
                more[1] >= now[0].1[1] - 1.0 && more[1] + more[3] <= now[0].1[1] + now[0].1[3] + 1.0,
                "on the same line: {more:?} {now:?}"
            );
            press(&mut rt);
            let all = lines(&rt);
            assert!(all.len() > 1 && all[0].0 == first, "{size:?} {queued}+{set}: {all:?}");
            let at = |key: &str| rt.elements().iter().filter(|e| e.key.as_deref() == Some(key)).map(|e| e.rect).collect::<Vec<_>>();
            let less = at("next-more")[0];
            assert!(less[1] + less[3] <= all[0].1[1] + 1.0, "the way to fold them is over them: {less:?} {all:?}");
            if size.0 >= 360.0 {
                // the sidebar's row says "now" too, of its time
                let sends = at("now").into_iter().filter(|r| r[1] >= less[1]).count();
                assert_eq!(sends, queued, "each message can be sent now, the first too");
            }
            let list = at("next-rest")[0];
            let end = list[1] + list[3];
            if all.iter().any(|(_, r)| r[1] + r[3] > end + 2.0) {
                let cut = all.iter().any(|(_, r)| r[1] + 8.0 < end && r[1] + r[3] > end + 8.0);
                assert!(cut, "{size:?} {queued}+{set}: a line is cut, so there's more to scroll to: {list:?} {all:?}");
            }
            press(&mut rt);
            assert_eq!(lines(&rt).len(), 1, "folded again");
        }
    }
}

#[test]
fn one_that_waits_says_nothing_of_more() {
    for (queued, set) in [(1, 0), (0, 1)] {
        let rt = with((390.0, 844.0), queued, set);
        assert_eq!(lines(&rt).len(), 1);
        assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some("next-more")));
    }
    assert_eq!(lines(&with((390.0, 844.0), 0, 0)), []);
}
