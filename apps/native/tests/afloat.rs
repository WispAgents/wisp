//! A call's window on the desktop: everything in it has its place, however narrow the window or large the words.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test")]
#![cfg(debug_assertions)]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

fn open(size: (f32, f32), dark: bool) -> Runtime<App> {
    let mut a = App::with(Link::offline());
    let row = json!({ "id": "t", "agent": "claude", "state": "running", "title": "Fix the login page on small screens before Friday", "createdAt": 1, "updatedAt": 2 });
    a.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])]);
    a.go(Page::Task("t".to_owned()));
    a.pretend_call(1, "t");
    a.dark = Some(dark);
    let mut rt = Runtime::new(a, ui::call::afloat, size, Env::new(dark, 2.0));
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

fn find(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect).unwrap_or_else(|| panic!("no {key}"))
}

#[test]
fn mute_end_back_and_hide_are_all_in_it() {
    for size in [(264.0, 90.0), (296.0, 90.0), (296.0, 216.0), (640.0, 900.0)] {
        let rt = open(size, true);
        let all = ["back-to-call", "sink-call", "mute", "end-window"].map(|k| find(&rt, k));
        for [x, y, w, h] in all {
            assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 && y + h <= size.1, "{all:?} in {size:?}");
        }
        assert!(all[0][0] + all[0][2] <= all[1][0] && all[2][0] + all[2][2] <= all[3][0], "{all:?} in {size:?}");
    }
}
