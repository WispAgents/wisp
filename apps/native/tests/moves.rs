//! A window is moved by the bar at its top: the main one, and a task's own.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::panel::Tab;
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

fn open(solo: bool, size: (f32, f32)) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(false, 2.0));
    rt.frame(0.02);
    rt.update(move |s, _| {
        let v = json!({ "id": "t", "agent": "claude", "state": "review", "title": "Fix the login", "created_at": 1, "updated_at": 2,
            "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "review" } });
        s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v }])]);
        (s.solo, s.nav.shut) = (solo, solo);
        s.go(Page::Task("t".to_owned()));
    });
    for _ in 0..4 {
        rt.frame(0.02);
    }
    rt
}

/// Whether a press there moves the window.
fn moved(rt: &mut Runtime<App>, x: f32) -> bool {
    rt.pointer_move(x, 26.0);
    rt.pointer_down(x, 26.0);
    let at_once = rt.take_titlebar_action();
    rt.pointer_move(x + 9.0, 30.0);
    let then = rt.take_titlebar_action();
    rt.frame(0.6);
    rt.pointer_up(x + 9.0, 30.0);
    at_once.or(then).is_some()
}

/// The bar, twenty pixels at a time: `#` where it moves the window.
fn bar(rt: &mut Runtime<App>, w: f32) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "a few steps")]
    (0..(w / 20.0) as usize).map(|i| if moved(rt, i as f32 * 20.0 + 10.0) { '#' } else { '.' }).collect()
}

#[test]
fn the_bar_at_the_top_moves_the_window() {
    let tabs = [None, Some(Tab::Review), Some(Tab::Preview), Some(Tab::Notes), Some(Tab::Uses)];
    for (solo, size) in [(false, (1280.0, 820.0)), (true, (1280.0, 820.0)), (true, (900.0, 700.0)), (true, (700.0, 700.0))] {
        for tab in tabs {
            let mut rt = open(solo, size);
            rt.update(move |s, _| s.show(tab));
            rt.frame(0.4);
            let got = bar(&mut rt, size.0);
            let half = got.len() / 2;
            assert!(got.matches('#').count() * 2 > got.len(), "too little of the bar moves it: {solo} {size:?} {tab:?} {got}");
            // beside the panel's tabs too, whichever half of the window they're in
            assert!(got[..half].contains("##") || got[..half].matches('#').count() > 3, "{solo} {size:?} {tab:?} {got}");
            assert!(got[half..].contains("###"), "{solo} {size:?} {tab:?} {got}");
        }
    }
}

#[test]
fn pointing_at_a_page_leaves_the_sidebar_alone() {
    let mut rt = open(false, (1280.0, 820.0));
    rt.update(|s, _| {
        s.design();
        assert!(s.designing() && !s.side_shut(), "it stays open");
        s.toggle_side();
        s.end_design();
        assert!(s.side_shut(), "what you did to it meanwhile stays");
    });
}
