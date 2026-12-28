//! The goal is a line in the box: it stays until it's sent or taken out, whatever else you press.

#![allow(clippy::unwrap_used, clippy::panic)]

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page, Pop};
use wisp_native::ui;
use wisp_protocol::Row;

fn open(size: (f32, f32), page: Page, goal: &Value) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    let row = json!({ "id": "t", "agent": "claude", "state": "review", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "goal": goal, "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "review" } });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])]);
        s.go(page);
    });
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
}

fn has(rt: &Runtime<App>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn press(rt: &mut Runtime<App>, key: &str) {
    let r = rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}")).rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Typed with the keyboard, wherever that is.
fn types(rt: &mut Runtime<App>, words: &str) {
    for c in words.chars() {
        rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
    }
    settle(rt);
}

fn words(rt: &Runtime<App>) -> Option<String> {
    rt.state.extra.goal.as_ref().map(|g| g.text.clone())
}

fn pages() -> [Page; 2] {
    [Page::New, Page::Task("t".to_owned())]
}

#[test]
fn the_same_line_in_a_new_task_and_a_follow_up_and_nothing_closes_it() {
    for page in pages() {
        let mut rt = open((1100.0, 760.0), page.clone(), &Value::Null);
        press(&mut rt, "set-goal");
        assert!(has(&rt, "goal-line") && rt.state.pop.is_none(), "{page:?}: a line, no form");
        types(&mut rt, "all tests pass");
        assert_eq!(words(&rt).as_deref(), Some("all tests pass"), "{page:?}: what's typed goes in it");
        press(&mut rt, "goal-who");
        assert_eq!(rt.state.pop, Some(Pop::Goal));
        press(&mut rt, "scrim");
        assert_eq!(rt.state.focus, Some("goal-in"), "{page:?}: you write on in it");
        press(&mut rt, "prompt");
        press(&mut rt, "set-goal");
        assert_eq!(words(&rt).as_deref(), Some("all tests pass"), "{page:?}: pressing elsewhere keeps it");
        press(&mut rt, "goal-off");
        assert!(!has(&rt, "goal-line"), "{page:?}: its x takes it out");
    }
}

#[test]
fn who_checks_is_kept_before_a_word_is_written() {
    let mut rt = open((1100.0, 760.0), Page::New, &Value::Null);
    press(&mut rt, "set-goal");
    rt.update(|s, _| s.extra.judges = vec!["codex".to_owned()]);
    press(&mut rt, "goal-who");
    press(&mut rt, "scrim");
    assert_eq!(rt.state.extra.judges, ["codex"]);
    assert!(has(&rt, "goal-line"));
}

#[test]
fn a_goal_that_stands_is_changed_from_its_own_word_and_starts_with_its_words() {
    let goal = json!({ "text": "the build is green", "status": "active", "judges": [{ "agent": "codex", "model": "", "effort": "" }], "vote": "majority" });
    let mut rt = open((1100.0, 760.0), Page::Task("t".to_owned()), &goal);
    assert!(!has(&rt, "set-goal"), "one Goal on the page");
    press(&mut rt, "goal-chip");
    press(&mut rt, "goal-edit");
    assert_eq!(words(&rt).as_deref(), Some("the build is green"));
    assert_eq!(rt.state.extra.judges, ["codex"]);
    assert!(rt.state.pop.is_none() && has(&rt, "goal-line"));
    types(&mut rt, "!");
    assert_eq!(words(&rt).map(|w| w.len()), Some("the build is green!".len()), "you write on in it");
}

#[test]
fn it_is_one_press_or_in_the_plus_at_every_width_and_the_line_fits() {
    for page in pages() {
        for w in [1100.0, 400.0, 320.0] {
            let mut rt = open((w, 760.0), page.clone(), &Value::Null);
            if has(&rt, "set-goal") {
                press(&mut rt, "set-goal");
            } else {
                press(&mut rt, "plus");
                press(&mut rt, "add-goal");
            }
            assert_eq!(rt.state.focus, Some("goal-in"), "{page:?} at {w}: not the prompt, once the + has closed");
            types(&mut rt, "it holds");
            assert_eq!(words(&rt).as_deref(), Some("it holds"), "{page:?} at {w}");
            let at = |k: &str| rt.elements().iter().find(|e| e.key.as_deref() == Some(k)).unwrap_or_else(|| panic!("no {k}")).rect;
            let (b, i, x) = (at("box"), at("goal-in"), at("goal-off"));
            assert!(i[2] > 80.0, "{page:?} at {w}: room to write, {i:?}");
            assert!(x[0] + x[2] <= b[0] + b[2] + 1.0, "{page:?} at {w}: {x:?} in {b:?}");
        }
    }
}

#[test]
fn escape_keeps_what_is_written_and_puts_an_empty_line_away() {
    let mut rt = open((1100.0, 760.0), Page::Task("t".to_owned()), &Value::Null);
    let escape = |rt: &mut Runtime<App>| {
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        settle(rt);
    };
    press(&mut rt, "set-goal");
    types(&mut rt, "it holds");
    escape(&mut rt);
    assert_eq!(words(&rt).as_deref(), Some("it holds"));
    press(&mut rt, "goal-off");
    press(&mut rt, "set-goal");
    escape(&mut rt);
    assert!(!has(&rt, "goal-line") && rt.state.page == Page::Task("t".to_owned()));
}

#[test]
fn the_command_opens_the_line_and_keeps_what_is_in_it() {
    let mut rt = open((1100.0, 760.0), Page::Task("t".to_owned()), &Value::Null);
    press(&mut rt, "set-goal");
    types(&mut rt, "it holds");
    rt.update(|s, tx| {
        s.extra.judges = vec!["codex".to_owned()];
        assert!(s.slash("/goal", tx));
    });
    settle(&mut rt);
    assert_eq!((words(&rt).as_deref(), &rt.state.extra.judges[..]), (Some("it holds"), &["codex".to_owned()][..]));
    rt.update(|s, tx| assert!(s.slash("/goal all is green", tx)));
    settle(&mut rt);
    assert!(!has(&rt, "goal-line") && rt.state.extra.judges.is_empty(), "it's set, and the next one starts afresh");
}

#[test]
fn a_goal_that_stands_isnt_set_again_unchanged() {
    let goal = json!({ "text": "it holds", "status": "active", "judges": [{ "agent": "codex", "model": "", "effort": "" }], "vote": "majority", "round": 3 });
    let mut rt = open((1100.0, 760.0), Page::Task("t".to_owned()), &goal);
    press(&mut rt, "goal-chip");
    press(&mut rt, "goal-edit");
    press(&mut rt, "send");
    assert!(!has(&rt, "goal-line"));
    assert!(rt.state.toasts.iter().any(|t| t.text == "It works towards that already"), "its rounds go on");
}
