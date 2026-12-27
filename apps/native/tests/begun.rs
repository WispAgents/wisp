//! A new task's page while its worktree is made: your words, and that it's being prepared. The turn takes their place.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

const ASKED: &str = "Fix the login redirect loop";

fn row(e: &str, id: &str, v: Value) -> Row {
    Row { e: e.to_owned(), id: id.to_owned(), v }
}

fn hear(rt: &mut Runtime<App>, state: &str, held: bool, turn: bool) {
    let v = json!({ "id": "t", "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web", "mode": "auto", "queueHeld": held },
        "summary": { "project": "web", "status": "info", "turnCount": 0, "queueHeld": held } });
    let mut rows = vec![row("session", "t", v.clone())];
    if turn {
        let t = json!({ "id": "u1", "idx": 0, "session_id": "t", "status": "running", "prompt": ASKED, "started_at": 1, "body": { "agent": "claude" } });
        rows.push(row("turn", "u1", t));
    } else {
        rows.push(row("queue_item", "q1", json!({ "id": "q1", "pos": 0, "text": ASKED })));
    }
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", v)])]);
        s.go(Page::Task("t".to_owned()));
        s.hear(vec![News::Snapshot("session:t".to_owned(), rows)]);
    });
    for _ in 0..40 {
        rt.frame(0.02);
    }
}

fn begun(size: (f32, f32)) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    rt.frame(0.02);
    rt
}

fn at(rt: &Runtime<App>, key: &str) -> Vec<[f32; 4]> {
    rt.elements().iter().filter(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect).collect()
}

#[test]
fn your_words_are_there_before_the_turn_and_stay_where_they_are() {
    for size in [(1100.0, 720.0), (390.0, 844.0), (320.0, 640.0)] {
        let mut rt = begun(size);
        hear(&mut rt, "running", true, false);
        let words = at(&rt, "own");
        assert_eq!(words.len(), 1, "{size:?}");
        assert_eq!(at(&rt, "opening").len(), 0, "{size:?}");
        assert_eq!(at(&rt, "next-q1").len(), 0, "not said twice {size:?}");
        hear(&mut rt, "running", false, true);
        assert_eq!(at(&rt, "own"), words, "{size:?}");
    }
}

#[test]
fn stopped_before_it_began_it_can_still_be_sent() {
    let mut rt = begun((1100.0, 720.0));
    hear(&mut rt, "review", true, false);
    assert_eq!(at(&rt, "queue-go").len(), 1);
}

#[test]
fn enter_opens_the_task_before_the_wisp_answers_and_nothing_moves_when_it_does() {
    for size in [(1100.0, 720.0), (390.0, 844.0), (320.0, 640.0)] {
        let mut rt = begun(size);
        rt.update(|s, tx| {
            s.hear(vec![News::Snapshot("list".to_owned(), Vec::new())]);
            s.pick.agent = "claude".to_owned();
            s.turn_to(Page::New);
            s.drafts.insert(String::new(), rune::TextEdit::new(ASKED.to_owned()));
            s.send(tx);
        });
        for _ in 0..40 {
            rt.frame(0.02);
        }
        let words = at(&rt, "own");
        assert_eq!(words.len(), 1, "{size:?}");
        assert_eq!(at(&rt, "opening").len(), 0, "{size:?}");
        hear(&mut rt, "running", false, true);
        // its width is the time's under it, which goes on
        let place = |w: &[[f32; 4]]| w.iter().map(|[x, y, w, h]| [x + w, *y, *h]).collect::<Vec<_>>();
        assert_eq!(place(&at(&rt, "own")), place(&words), "{size:?}");
    }
}
