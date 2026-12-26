//! A computer that can't be reached is said in an alert, on a phone's page and in the sidebar, once it's been a moment.

#![allow(clippy::unwrap_used, reason = "a test")]

use std::time::Duration;

use rune::{Env, Runtime};
use wisp_native::link::{Link, News};
use wisp_native::state::App;
use wisp_native::{sys::Instant, ui};
use wisp_sync::client::State as Conn;

const PHONE: (f32, f32) = (360.0, 780.0);
const DESK: (f32, f32) = (1280.0, 820.0);

fn open(size: (f32, f32), url: &str) -> Runtime<App> {
    let mut app = App::with(Link::offline());
    app.here.url = url.to_owned();
    app.conn = Conn::Live;
    let mut rt = Runtime::new(app, ui::view, size, Env::new(false, 2.0));
    rt.update(|s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), Vec::new())]);
    });
    settle(&mut rt);
    rt
}

fn drop_line(rt: &mut Runtime<App>, ago: u64) {
    rt.update(move |s, _| {
        s.conn = Conn::Offline;
        s.pocket.since = Instant::now().checked_sub(Duration::from_secs(ago));
    });
    settle(rt);
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..4 {
        rt.frame(0.02);
    }
}

fn press(rt: &mut Runtime<App>, key: &str) {
    let [x, y, w, h] = rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect;
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
}

fn has(rt: &mut Runtime<App>, words: &str) -> bool {
    rt.accessibility_tree().nodes.iter().any(|(_, n)| n.label().or_else(|| n.value()).is_some_and(|x| x == words))
}

const GRID: &str = "https://studio--ana.grid.trywisp.dev";

#[test]
fn it_says_which_computer_and_retry_answers_the_press() {
    for (size, key) in [(PHONE, "away-retry"), (DESK, "lost-retry")] {
        let mut rt = open(size, GRID);
        assert!(!has(&mut rt, "Can't reach your computer"), "it's there");
        drop_line(&mut rt, 0);
        assert!(!has(&mut rt, "Can't reach your computer"), "most come back at once");
        drop_line(&mut rt, 5);
        assert!(has(&mut rt, "Can't reach your computer") && has(&mut rt, "Trying studio"));
        press(&mut rt, key);
        settle(&mut rt);
        assert!(has(&mut rt, "Trying") && !has(&mut rt, "Retry"));
        rt.update(|s, _| s.conn = Conn::Live);
        settle(&mut rt);
        assert!(!has(&mut rt, "Can't reach your computer"), "it goes by itself");
    }
}

#[test]
fn an_app_too_old_for_its_wisp_has_nothing_to_retry() {
    for size in [PHONE, DESK] {
        let mut rt = open(size, GRID);
        rt.update(|s, _| s.conn = Conn::Incompatible);
        settle(&mut rt);
        assert!(has(&mut rt, "Update wisp") && !has(&mut rt, "Retry"));
    }
}
