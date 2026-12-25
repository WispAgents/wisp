//! A screen on which nothing moves asks for no frames: a phone's battery pays for each. The half turn of what's at work
//! asks for its own, only while it turns (`turn.rs`).

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

fn task(id: &str, state: &str) -> Row {
    let v: Value = json!({ "id": id, "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": state } });
    Row { e: "session".to_owned(), id: id.to_owned(), v }
}

fn rests(size: (f32, f32), page: &Page, other: &str) -> bool {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(false, 2.0));
    rt.frame(0.02);
    let (page, list) = (page.clone(), vec![task("t", "review"), task("o", other)]);
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), list)]);
        s.go(page);
    });
    for _ in 0..240 {
        rt.frame(1.0 / 60.0);
    }
    !rt.animating()
}

#[test]
fn a_still_screen_asks_for_no_frames() {
    let pages = [Page::New, Page::Task("t".to_owned()), Page::Crew, Page::Scheduled, Page::Stuff];
    let mut bad = Vec::new();
    for p in &pages {
        for (size, other) in
            [((1280.0, 820.0), "review"), ((1280.0, 820.0), "running"), ((390.0, 844.0), "review"), ((390.0, 844.0), "running")]
        {
            if !rests(size, p, other) {
                bad.push(format!("{p:?} at {size:?} beside a {other} task"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn marks_turn_only_with_one_in_sight_and_never_with_less_motion() {
    let turns = |state: &str, less: bool| {
        let mut rt = Runtime::new(App::with(Link::offline()), ui::view, (1280.0, 820.0), Env::new(false, 2.0));
        rt.set_system_reduced_motion(less);
        rt.frame(0.02);
        let list = vec![task("o", state)];
        rt.update(move |s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), list)]);
        });
        rt.window_focus(true);
        rt.frame(0.02);
        rt.frame(0.02);
        wisp_native::turn::turning()
    };
    assert_eq!([turns("running", false), turns("review", false), turns("running", true)], [true, false, false]);
}
