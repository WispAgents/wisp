//! Tasks side by side: dragged, sized, put away, and each one's words its own.

#![allow(clippy::unwrap_used, reason = "a test")]

use std::sync::{Mutex, MutexGuard, PoisonError};

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::json;
use wisp_native::halves::Spot;
use wisp_native::link::{For, Link, News};
use wisp_native::panel::Tab;
use wisp_native::state::{App, Page};
use wisp_native::tiles::{At, Col, Row as Tall, SHOW, To, aimed, ids, kept, next, part_of, stand, taken, with, without};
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
        // each keeps its own (#1771): here both have it open
        s.show(Some(Tab::Notes));
        s.open_tile("b");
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
fn activity_is_in_its_task_under_the_buttons() {
    let _hand = alone();
    for tiled in [false, true] {
        let mut rt = open(tiled, (1700.0, 900.0));
        let before = at(&rt, "more");
        rt.update(|s, _| s.toggle_activity());
        rest(&mut rt);
        let (more, list) = (at(&rt, "more"), at(&rt, "activity-side"));
        assert!(same(before, more), "{tiled}: the buttons stay: {before:?} then {more:?}");
        assert!(more[0] > list[0] && more[1] + more[3] <= list[1], "{tiled}: over it: {more:?} {list:?}");
        assert!(near(list[0] + list[2], 1700.0), "{tiled}: {list:?}");
    }
    let mut rt = open(true, (1700.0, 900.0));
    rt.update(|s, _| {
        s.open_tile("b");
        s.toggle_activity();
    });
    rest(&mut rt);
    for id in ["a", "b"] {
        rt.update(move |s, _| s.go(Page::Task(id.to_owned())));
        rest(&mut rt);
        let (tile, list, more) = (at(&rt, &format!("tile-{id}")), at(&rt, "activity-side"), at(&rt, "more"));
        assert!(near(tile[0] + tile[2], list[0] + list[2]) && list[0] > tile[0], "{id}: {tile:?} {list:?}");
        assert!(more[1] + more[3] <= list[1], "{id}: {more:?} {list:?}");
    }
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
        s.show(Some(Tab::Shell));
        s.open_tile("b");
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
    for (id, tab) in [("a", Some(Tab::Shell)), ("b", None)] {
        rt.update(move |s, _| s.go(Page::Task(id.to_owned())));
        assert_eq!((on(&rt).as_str(), rt.state.panel.tab), (id, tab), "closed for the one you closed it for");
    }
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

/// Its middle.
fn mid(rt: &Runtime<App>, key: &str) -> (f32, f32) {
    let t = at(rt, key);
    (t[0] + t[2] / 2.0, t[1] + t[3] / 2.0)
}

fn spot(tab: Tab) -> Spot {
    Spot { tab, nth: 0, app: String::new() }
}

/// Two tasks, and the panel of the one you're in on Review.
fn with_review() -> Runtime<App> {
    let mut rt = open(true, (1800.0, 900.0));
    rt.update(|s, _| {
        s.open_tile("b");
        s.go(Page::Task("a".to_owned()));
        s.show(Some(Tab::Review));
    });
    rest(&mut rt);
    rt
}

fn files(rt: &Runtime<App>, id: &str) -> usize {
    rt.state.seen(id).panel.files.as_ref().map_or(0, Vec::len)
}

/// What the wisp says changed in a task's folder.
fn came(rt: &mut Runtime<App>, id: &str, names: &[&str]) {
    let one = |n: &&str| {
        let mut d = wisp_git_api::FileDiff::new(*n, 'M');
        d.rows.push(wisp_git_api::Row { op: '+', text: Some("one".to_owned()), a: None, b: Some(1), count: None });
        d
    };
    let v = json!({ "body": { "files": names.iter().map(one).collect::<Vec<_>>() } });
    let id = id.to_owned();
    rt.update(move |s, _| s.panel_came(For::Files(id), Ok(v)));
    rest(rt);
}

#[test]
fn a_tab_pulled_out_of_the_panel_stands_among_the_tasks() {
    let _one = alone();
    let mut rt = with_review();
    let (from, b) = (mid(&rt, "tab-review"), at(&rt, "tile-b"));
    // the middle of a conversation isn't a tab's to take
    carry(&mut rt, from, (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0));
    assert!(rt.state.tiles.aim.is_none());
    let to = (b[0] + b[2] - 20.0, b[1] + b[3] / 2.0);
    rt.pointer_move(to.0, to.1);
    rest(&mut rt);
    assert_eq!(rt.state.tiles.aim.as_ref().map(|a| a.id.as_str()), Some("a#review"));
    let place = at(&rt, "tile-a#review");
    assert!(place[0] + place[2] <= at(&rt, "panel")[0] + 1.0, "where it lands is in sight, beside the panel: {place:?}");
    drop_at(&mut rt, to);
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("a b a#review", "a"));
    assert!(rt.state.panel.tab.is_none(), "it was all the panel showed");
    // the panel has the others, and going to Review is going there
    rt.update(|s, _| s.toggle_panel());
    rest(&mut rt);
    assert!(!sees(&rt, "tab-review") && sees(&rt, "tab-shell"));
    rt.update(|s, _| s.show(Some(Tab::Review)));
    rest(&mut rt);
    assert_eq!((rt.state.panel.tab, rt.state.tiles.part.as_deref()), (Some(Tab::Preview), Some("a#review")));
}

#[test]
fn it_stays_with_its_task_and_a_press_there_takes_you_to_it() {
    let _one = alone();
    let mut rt = with_review();
    rt.update(|s, _| s.stand_tab(&spot(Tab::Review)));
    came(&mut rt, "a", &["one.rs", "two.rs"]);
    rt.update(|s, _| {
        s.go(Page::Task("b".to_owned()));
        s.show(Some(Tab::Review));
    });
    came(&mut rt, "b", &["three.rs"]);
    assert_eq!((files(&rt, "a"), files(&rt, "b")), (2, 1));
    // what comes for it while you're elsewhere is its own
    came(&mut rt, "a", &["one.rs", "two.rs", "four.rs"]);
    assert_eq!((files(&rt, "a"), files(&rt, "b"), on(&rt).as_str()), (3, 1, "b"));
    let was = shown(&rt);
    // pressed once: you're in it, and the file you pressed folds
    let head = rt.elements().iter().find(|e| e.label.as_deref() == Some("two.rs")).unwrap().rect;
    let open = |rt: &Runtime<App>| rt.state.seen("a").panel.open.contains("two.rs");
    let before = open(&rt);
    press(&mut rt, (head[0] + 40.0, head[1] + 10.0));
    assert_eq!((on(&rt).as_str(), shown(&rt)), ("a", was));
    assert_ne!(open(&rt), before);
    // its panel is as you left it, closed; opened there, it says where this one's is
    assert_eq!(rt.state.panel.tab, None);
    rt.update(|s, _| s.panel.tab = Some(Tab::Review));
    rest(&mut rt);
    let back = mid(&rt, "back-here");
    press(&mut rt, back);
    assert_eq!((shown(&rt).as_str(), rt.state.panel.tab, files(&rt, "a")), ("a b", Some(Tab::Review), 3));
}

#[test]
fn it_goes_back_by_its_title_or_with_its_task() {
    let _one = alone();
    let mut rt = with_review();
    rt.update(|s, _| {
        s.stand_tab(&spot(Tab::Review));
        s.show(Some(Tab::Shell));
    });
    rest(&mut rt);
    let (t, to) = (at(&rt, "take-a#review"), mid(&rt, "tab-shell"));
    carry(&mut rt, (t[0] + 20.0, t[1] + 16.0), to);
    drop_at(&mut rt, to);
    assert_eq!((shown(&rt).as_str(), rt.state.panel.tab), ("a b", Some(Tab::Review)));
    // its task alone put away: it stays, and you're in what's left
    rt.update(|s, _| {
        s.stand_tab(&spot(Tab::Review));
        s.put_tile_away("a");
    });
    rest(&mut rt);
    assert_eq!(shown(&rt), "a#review b");
    // the task opened again takes a task's place, not its
    rt.update(|s, _| s.go(Page::Task("b".to_owned())));
    rt.update(|s, _| s.go_tile("a#review"));
    rt.update(|s, _| s.go(Page::Task("a".to_owned())));
    rest(&mut rt);
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("a#review a", "a"));
    // gone from the list, it takes its tabs with it
    rt.update(|s, _| s.open_tile("c"));
    rt.update(|s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), ["b", "c"].map(row).to_vec())]);
    });
    rest(&mut rt);
    assert_eq!((shown(&rt).as_str(), on(&rt).as_str()), ("", "c"));
}

#[test]
fn a_shell_out_there_keeps_its_program_and_takes_the_keys() {
    let _one = alone();
    let mut rt = with_review();
    rt.update(|s, _| s.show(Some(Tab::Shell)));
    rest(&mut rt);
    let key = rt.state.shell.as_ref().map(|t| t.key);
    assert!(key.is_some());
    rt.update(|s, _| s.stand_tab(&spot(Tab::Shell)));
    rest(&mut rt);
    let own = |rt: &Runtime<App>| rt.state.tiles.shells.get("a#shell").and_then(|x| x.term.as_ref()).map(|t| t.key);
    assert_eq!((own(&rt), rt.state.shell.is_none()), (key, true));
    // another task's shell in the panel is another one, and both are there
    rt.update(|s, _| {
        s.go(Page::Task("b".to_owned()));
        s.show(Some(Tab::Shell));
    });
    rest(&mut rt);
    assert_eq!(own(&rt), key);
    let of = |screen: &str| rt.state.shell_in(screen).map(|t| t.task.as_str());
    assert_eq!((of("screen-a#shell"), of("screen")), (Some("a"), Some("b")));
}

#[test]
fn one_page_is_live_and_the_other_says_so() {
    let _one = alone();
    let mut rt = with_review();
    rt.update(|s, _| {
        s.show(Some(Tab::Preview));
        s.stand_tab(&spot(Tab::Preview));
        s.go(Page::Task("b".to_owned()));
    });
    rest(&mut rt);
    assert_eq!(rt.state.preview.task, "a", "it stays live beside another task");
    rt.update(|s, _| s.stand_tab(&spot(Tab::Preview)));
    rest(&mut rt);
    assert_eq!((rt.state.preview.task.as_str(), shown(&rt).as_str()), ("b", "a a#preview b b#preview"));
    let here = mid(&rt, "page-here");
    press(&mut rt, here);
    assert_eq!((rt.state.preview.task.as_str(), on(&rt).as_str()), ("a", "a"));
}

#[test]
fn words_go_to_the_review_you_write_in() {
    let _one = alone();
    let mut rt = with_review();
    came(&mut rt, "a", &["x.rs"]);
    rt.update(|s, _| {
        s.stand_tab(&spot(Tab::Review));
        s.go(Page::Task("b".to_owned()));
        s.show(Some(Tab::Review));
    });
    for (to, place) in [("a#review", "tile-a#review"), ("b", "panel")] {
        rt.update(|s, _| s.go_tile(to));
        came(&mut rt, &to[..1], &["x.rs"]);
        rt.update(|s, tx| {
            s.write_on("x.rs", (false, 1), "one", tx);
        });
        rest(&mut rt);
        rt.update(|_, tx| {
            let on = tx.focused_path().unwrap_or_default();
            assert!(on.contains(place) && on.ends_with(&format!("comment-{}", &to[..1])), "{on}");
        });
        assert_eq!(on(&rt), to[..1]);
    }
    // both out there, and pressed in turn
    rt.update(|s, _| s.stand_tab(&spot(Tab::Review)));
    rest(&mut rt);
    for id in ["a", "b", "a"] {
        let box_ = format!("comment-{id}");
        let to = mid(&rt, &box_);
        press(&mut rt, to);
        rest(&mut rt);
        assert_eq!(on(&rt), id);
        rt.update(move |_, tx| assert!(tx.focused_path().is_some_and(|p| p.ends_with(&box_)), "{:?}", tx.focused_path()));
    }
}

#[test]
fn off_a_tab_has_no_place_of_its_own() {
    let mut rt = open(false, (1800.0, 900.0));
    rt.update(|s, _| {
        s.show(Some(Tab::Review));
        s.stand_tab(&spot(Tab::Review));
    });
    rest(&mut rt);
    assert_eq!((shown(&rt).as_str(), rt.state.panel.tab), ("", Some(Tab::Review)));
    let all = cols(&[&["a"], &["a#shell-2", "b#review"]]);
    assert_eq!(taken(&kept(&all)), all);
    let x = part_of("a#shell-2").unwrap();
    assert_eq!((x.0, x.1.tab, x.1.nth, part_of("a#notes")), ("a", Tab::Shell, 1, None));
}
