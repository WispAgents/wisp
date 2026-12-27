//! Tasks side by side: dragged, sized, put away, and each one's words its own.

#![allow(clippy::unwrap_used, reason = "a test")]

use std::sync::{Mutex, MutexGuard, PoisonError};

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::panel::Tab;
use wisp_native::state::{App, Page};
use wisp_native::tiles::{At, Col, Row as Tall, SHOW, To, aimed, ids, kept, next, stand, taken, with, without};
use wisp_native::ui;
use wisp_protocol::Row;

/// What's dragged is the whole process's: one test at a time holds something.
static HAND: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    HAND.lock().unwrap_or_else(PoisonError::into_inner)
}

fn row(id: &str) -> Row {
    let v = json!({ "id": id, "agent": "claude", "state": "review", "title": format!("Task {id}"), "created_at": 1, "updated_at": 2,
        "cwd": "/code/web" });
    Row { e: "session".to_owned(), id: id.to_owned(), v }
}

fn open(on: bool, size: (f32, f32)) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(false, 1.0));
    rt.frame(0.02);
    rt.update(move |s, _| {
        s.conf.insert(SHOW.to_owned(), json!({ "value": on }));
        s.hear(vec![News::Snapshot("list".to_owned(), ["a", "b", "c", "d", "e", "f"].map(row).to_vec())]);
        s.go(Page::Task("a".to_owned()));
    });
    rest(&mut rt);
    rt
}

fn rest(rt: &mut Runtime<App>) {
    for _ in 0..12 {
        rt.frame(0.05);
    }
}

fn at(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}")).rect
}

fn sees(rt: &Runtime<App>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn on(rt: &Runtime<App>) -> String {
    match &rt.state.page {
        Page::Task(id) => id.clone(),
        p => format!("{p:?}"),
    }
}

fn shown(rt: &Runtime<App>) -> String {
    ids(&rt.state.tiles.cols).join(" ")
}

/// The ones that are read beside the page.
fn seats(rt: &Runtime<App>) -> String {
    rt.state.tiles.seats.keys().cloned().collect::<Vec<_>>().join(" ")
}

/// Takes hold of something and carries it there, in steps, as a hand does.
fn carry(rt: &mut Runtime<App>, from: (f32, f32), to: (f32, f32)) {
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    for i in 1..=10_u8 {
        let k = f32::from(i) / 10.0;
        rt.pointer_move(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
        rt.frame(0.02);
    }
    rest(rt);
}

fn drop_at(rt: &mut Runtime<App>, to: (f32, f32)) {
    rt.pointer_up(to.0, to.1);
    rest(rt);
}

/// The row of a task in the list.
fn listed(rt: &Runtime<App>, id: &str) -> (f32, f32) {
    let name = format!("Task {id}");
    let e = rt.elements();
    let r = e.iter().find(|e| e.rect[0] < 250.0 && e.label.as_deref().is_some_and(|l| l.contains(&name))).unwrap().rect;
    (r[0] + 60.0, r[1] + r[3] / 2.0)
}

fn press(rt: &mut Runtime<App>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rest(rt);
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}

fn same(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| near(*a, b))
}

#[test]
fn a_task_from_the_list_lands_on_the_side_you_let_it_go() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    let page = at(&rt, "tile-a");
    let (from, to) = (listed(&rt, "b"), (page[0] + page[2] - 40.0, 400.0));
    carry(&mut rt, from, to);
    assert!(sees(&rt, "lands-here"), "where it would land is shown");
    let half = at(&rt, "tile-a");
    assert!(near(half[2], page[2] / 2.0), "the other makes room: {half:?} of {page:?}");
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("", "a"), "nothing has happened yet");
    drop_at(&mut rt, to);
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("a b", "b"));
    assert!(!sees(&rt, "lands-here") && rt.state.tiles.seats.contains_key("a"));
    // under it
    let b = at(&rt, "tile-b");
    let (from, to) = (listed(&rt, "c"), (b[0] + b[2] / 2.0, 780.0));
    carry(&mut rt, from, to);
    drop_at(&mut rt, to);
    let (a, b, c) = (at(&rt, "tile-a"), at(&rt, "tile-b"), at(&rt, "tile-c"));
    assert!(near(a[3], 800.0) && near(b[3], 400.0) && near(c[1], 400.0) && near(b[0], c[0]), "{a:?} {b:?} {c:?}");
    // in the middle: it takes its place
    let (from, to) = (listed(&rt, "d"), (a[0] + a[2] / 2.0, 400.0));
    carry(&mut rt, from, to);
    drop_at(&mut rt, to);
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("d b c", "d"));
}

#[test]
fn escape_or_letting_go_elsewhere_leaves_them_as_they_were() {
    let _one = alone();
    for esc in [true, false] {
        let mut rt = open(true, (1400.0, 800.0));
        let was = at(&rt, "tile-a");
        let from = listed(&rt, "b");
        carry(&mut rt, from, (1350.0, 400.0));
        if esc {
            rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        } else {
            rt.pointer_move(120.0, 60.0);
        }
        rest(&mut rt);
        drop_at(&mut rt, if esc { (1350.0, 400.0) } else { (120.0, 60.0) });
        assert_eq!((shown(&rt).as_str(), on(&rt).as_str(), at(&rt, "tile-a")), ("", "a", was));
    }
}

#[test]
fn a_task_moves_by_its_title_and_goes_back_to_the_list() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    rt.update(|s, _| s.open_tile("b"));
    rest(&mut rt);
    let title = |rt: &Runtime<App>, id: &str| {
        let r = at(rt, &format!("take-{id}"));
        (r[0] + 40.0, r[1] + r[3] / 2.0)
    };
    // the first one goes to the far side of the second
    let from = title(&rt, "a");
    carry(&mut rt, from, (1380.0, 400.0));
    drop_at(&mut rt, (1380.0, 400.0));
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("b a", "a"));
    // let go over the list, it's put away, and the last one is alone as before
    let from = title(&rt, "a");
    carry(&mut rt, from, (120.0, 500.0));
    drop_at(&mut rt, (120.0, 500.0));
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("", "b"));
    assert!(!sees(&rt, "take-b") && rt.state.tiles.seats.is_empty());
}

#[test]
fn you_are_in_the_one_you_press_and_only_it_has_the_box() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    rt.update(|s, _| {
        s.open_tile("b");
        s.drafts.insert("a".to_owned(), rune::TextEdit::new("for a"));
        s.drafts.insert("b".to_owned(), rune::TextEdit::new("for b"));
    });
    rest(&mut rt);
    let boxes = |rt: &Runtime<App>| rt.elements().iter().filter(|e| e.key.as_deref() == Some("prompt") && !e.exiting).count();
    assert_eq!(boxes(&rt), 1);
    let a = at(&rt, "tile-a");
    press(&mut rt, (a[0] + a[2] / 2.0, 300.0));
    assert_eq!((on(&rt).as_str(), boxes(&rt)), ("a", 1));
    assert!(same(at(&rt, "tile-a"), a), "nothing moves as you go from one to another");
    assert_eq!(rt.state.drafts["a"].text, "for a");
    // where the other's box is: you write there next
    let b = at(&rt, "tile-b");
    press(&mut rt, (b[0] + b[2] / 2.0, b[3] - 30.0));
    assert_eq!((on(&rt).as_str(), rt.state.drafts["b"].text.as_str()), ("b", "for b"));
    assert_eq!(seats(&rt), "a");
}

#[test]
fn the_panel_stays_as_you_go_from_one_to_another() {
    let _one = alone();
    let mut rt = open(true, (1700.0, 800.0));
    rt.update(|s, _| {
        s.open_tile("b");
        s.show(Some(Tab::Notes));
    });
    rest(&mut rt);
    let was = (at(&rt, "panel"), at(&rt, "tile-a"), at(&rt, "tile-b"));
    let a = was.1;
    press(&mut rt, (a[0] + a[2] / 2.0, 300.0));
    assert_eq!(on(&rt), "a");
    assert!(same(at(&rt, "panel"), was.0) && same(at(&rt, "tile-a"), was.1) && same(at(&rt, "tile-b"), was.2));
}

#[test]
fn a_line_between_two_is_pulled_and_pressed_twice_evens_them() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    rt.update(|s, _| s.open_tile("b"));
    rest(&mut rt);
    let a = at(&rt, "tile-a");
    let x = a[0] + a[2];
    carry(&mut rt, (x, 400.0), (x + 100.0, 400.0));
    drop_at(&mut rt, (x + 100.0, 400.0));
    assert!(near(at(&rt, "tile-a")[2], a[2] + 100.0), "{:?} was {a:?}", at(&rt, "tile-a"));
    // it stops where the other can't be read
    carry(&mut rt, (x + 100.0, 400.0), (1390.0, 400.0));
    drop_at(&mut rt, (1390.0, 400.0));
    assert!(near(at(&rt, "tile-b")[2], 360.0), "{:?}", at(&rt, "tile-b"));
    let x = at(&rt, "tile-b")[0];
    rt.frame(2.0);
    for _ in 0..2 {
        rt.pointer_move(x, 400.0);
        rt.pointer_down(x, 400.0);
        rt.pointer_up(x, 400.0);
        rt.frame(0.02);
    }
    rest(&mut rt);
    assert!(near(at(&rt, "tile-a")[2], a[2]), "{:?} was {a:?}", at(&rt, "tile-a"));
}

#[test]
fn more_than_fit_slide_and_the_one_you_open_is_in_sight() {
    let _one = alone();
    let mut rt = open(true, (1280.0, 800.0));
    for id in ["b", "c", "d"] {
        rt.update(move |s, _| s.open_tile(id));
        rest(&mut rt);
        rt.update(|s, tx| tx.scroll_into_view(ui::tiles::key(&s.tiles.reveal.take().unwrap())));
        rest(&mut rt);
    }
    let d = at(&rt, "tile-d");
    assert!(near(d[2], 380.0) && d[0] + d[2] <= 1281.0, "{d:?}");
    assert!(at(&rt, "tile-a")[0] < 0.0);
}

#[test]
fn a_task_that_is_done_leaves_its_room_to_the_others() {
    let _one = alone();
    let mut rt = open(true, (1700.0, 800.0));
    rt.update(|s, _| {
        s.open_tile("b");
        s.open_tile("c");
        s.settle("c");
    });
    rest(&mut rt);
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("a b", "b"));
    // what opens from the list takes the place of the one you're in
    let d = listed(&rt, "d");
    press(&mut rt, d);
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("a d", "d"));
    // away and back, they stand as they did
    rt.update(|s, _| s.go(Page::Crew));
    assert!(rt.state.tiles.seats.is_empty(), "nothing is read that isn't on screen");
    rt.update(|s, _| s.go(Page::Task("a".to_owned())));
    assert!(rt.state.tiled() && seats(&rt) == "d");
}

#[test]
fn off_or_on_a_phone_a_task_is_alone_as_ever() {
    let _one = alone();
    for (on_, size) in [(false, (1400.0, 800.0)), (true, (390.0, 844.0))] {
        let mut rt = open(on_, size);
        rt.update(|s, _| s.open_tile("b"));
        rest(&mut rt);
        assert_eq!((shown(&rt).as_str(), on(&rt).as_str(), sees(&rt, "tiles")), ("", "b", false));
    }
}

#[test]
fn one_fills_the_window_and_they_all_stand_again() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    rt.update(|s, _| {
        s.open_tile("b");
        s.fill_tile("a");
    });
    rest(&mut rt);
    assert!(!sees(&rt, "tile-b") && sees(&rt, "tiles-all") && on(&rt) == "a");
    let all = at(&rt, "tiles-all");
    press(&mut rt, (all[0] + 10.0, all[1] + 10.0));
    assert!(sees(&rt, "tile-b") && on(&rt) == "a");
}

fn cols(all: &[&[&str]]) -> Vec<Col> {
    all.iter().map(|c| Col { w: 1.0, rows: c.iter().map(|id| Tall { id: (*id).to_owned(), h: 1.0 }).collect() }).collect()
}

#[test]
fn wherever_one_goes_none_is_lost_and_they_fill_the_room() {
    let all = cols(&[&["a"], &["b", "c"], &["d"]]);
    for id in ["a", "b", "c", "d", "new"] {
        for by in ["a", "b", "c", "d"] {
            for at in [At::Left, At::Right, At::Over, At::Under, At::In] {
                let now = with(&all, id, &To { id: by.to_owned(), at });
                let mut there = ids(&now);
                there.sort_unstable();
                let n = there.len();
                there.dedup();
                assert_eq!(n, there.len(), "{id} {at:?} {by}: twice");
                let want = if id == "new" && at != At::In { 5 } else { 4 };
                assert_eq!(n, want, "{id} {at:?} {by}: {there:?}");
                let (tiles, wide) = stand(&now, [1600.0, 900.0]);
                let area: f32 = tiles.iter().map(|t| t.w * t.h).sum();
                assert!((area - wide * 900.0).abs() < 10.0, "{id} {at:?} {by}: a hole");
                assert!(tiles.iter().all(|t| t.w >= 359.0));
                for t in &tiles {
                    assert_eq!(aimed(&tiles, t.x + t.w / 2.0, t.y + t.h / 2.0), Some(To { id: t.id.clone(), at: At::In }));
                }
            }
        }
    }
    assert_eq!(ids(&without(&all, "a")), ["b", "c", "d"]);
    assert_eq!(aimed(&stand(&all, [1600.0, 900.0]).0, -5.0, 10.0), None);
}

#[test]
fn the_next_one_on_a_side_is_the_nearest() {
    let t = stand(&cols(&[&["a", "b"], &["c"], &["d", "e"]]), [1600.0, 900.0]).0;
    let go = |id: &str, at| next(&t, id, at);
    assert_eq!(go("b", At::Right).as_deref(), Some("c"));
    assert_eq!(go("a", At::Under).as_deref(), Some("b"));
    assert_eq!((go("a", At::Left), go("c", At::Under)), (None, None));
}

#[test]
fn they_are_as_you_left_them_when_the_app_opens_again() {
    let mut all = cols(&[&["a"], &["b", "c"]]);
    all[0].w = 700.0;
    assert_eq!(taken(&kept(&all)), all);
    for bad in [json!(null), json!([[1, [["a", 1]]]]), json!([[0, [["a", 1]]], [1, [["b", 1]]]]), json!([[1, [["a", 1]]], [1, [["a", 1]]]])]
    {
        assert!(taken(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_title_pressed_twice_has_the_window_wherever_you_were() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    rt.update(|s, _| s.open_tile("b"));
    rest(&mut rt);
    let id = if on(&rt) == "a" { "b" } else { "a" };
    let t = at(&rt, &format!("take-{id}"));
    let (x, y) = (t[0] + 20.0, t[1] + 16.0);
    rt.pointer_move(x, y);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
    }
    rest(&mut rt);
    assert!(rt.state.tiles.full && on(&rt) == id);
}

#[test]
fn with_less_room_the_one_you_are_in_stays_in_sight() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    rt.update(|s, _| s.open_tile("b"));
    rest(&mut rt);
    rt.update(|s, _| s.tiles.reveal = None);
    rt.update(|s, _| s.show(Some(Tab::Review)));
    rest(&mut rt);
    assert_eq!(rt.state.tiles.reveal.as_deref(), Some(on(&rt).as_str()));
}

#[test]
fn the_panel_is_on_what_it_was_for_the_one_you_go_to() {
    let _one = alone();
    let mut rt = open(true, (1600.0, 800.0));
    rt.update(|s, _| {
        s.open_tile("b");
        s.show(Some(Tab::Shell));
    });
    rest(&mut rt);
    let was = at(&rt, "panel");
    for id in ["a", "b"] {
        rt.update(move |s, _| s.go(Page::Task(id.to_owned())));
        rest(&mut rt);
        assert_eq!((on(&rt).as_str(), rt.state.panel.tab), (id, Some(Tab::Shell)));
        assert!(same(at(&rt, "panel"), was));
    }
    rt.update(|s, _| s.show(None));
    rt.update(|s, _| s.go(Page::Task("a".to_owned())));
    assert!(rt.state.panel.tab.is_none(), "going to one never opens it");
}

#[test]
fn a_press_on_words_goes_there_and_selects_none() {
    let _one = alone();
    let mut rt = open(true, (1400.0, 800.0));
    rt.update(|s, _| {
        s.open_tile("b");
        let turn = json!({ "id": "u", "idx": 0, "session_id": "a", "status": "done", "prompt": "Go", "started_at": 1, "ended_at": 2,
            "answer": "Some words to press on.", "body": { "agent": "claude" } });
        let turn = Row { e: "turn".to_owned(), id: "u".to_owned(), v: turn };
        s.hear(vec![News::Snapshot("session:a".to_owned(), vec![row("a"), turn])]);
    });
    rest(&mut rt);
    let words =
        |rt: &Runtime<App>| rt.elements().iter().find(|e| e.text.as_deref().is_some_and(|t| t.contains("Some words"))).unwrap().rect;
    let sweep = |rt: &mut Runtime<App>, w: [f32; 4]| {
        rt.pointer_move(w[0] + 10.0, w[1] + 8.0);
        rt.pointer_down(w[0] + 10.0, w[1] + 8.0);
        rt.pointer_move(w[0] + 80.0, w[1] + 8.0);
        rt.pointer_up(w[0] + 80.0, w[1] + 8.0);
        rest(rt);
    };
    let w = words(&rt);
    sweep(&mut rt, w);
    assert_eq!((on(&rt).as_str(), rt.selected_text()), ("a", None));
    let w = words(&rt);
    sweep(&mut rt, w);
    assert!(rt.selected_text().is_some(), "in the one you're in they can be selected");
}
