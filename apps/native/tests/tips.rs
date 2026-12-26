//! New task with nothing on it says what else you can make of wisp, until you hide it or there is something.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

fn open() -> Runtime<App> {
    Runtime::new(App::with(Link::offline()), ui::view, (1280.0, 820.0), Env::new(false, 2.0))
}

fn list(rt: &mut Runtime<App>, states: &[&str]) {
    let row = |(i, state): (usize, &&str)| {
        let id = format!("t{i}");
        let v = json!({ "id": id, "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2,
            "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": state } });
        Row { e: "session".to_owned(), id, v }
    };
    let rows = states.iter().enumerate().map(row).collect();
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), rows)]);
    });
    settle(rt);
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..4 {
        rt.frame(0.02);
    }
}

fn has(rt: &mut Runtime<App>, words: &str) -> bool {
    rt.accessibility_tree().nodes.iter().any(|(_, n)| n.label().or_else(|| n.value()).is_some_and(|x| x.starts_with(words)))
}

const TIPS: [&str; 3] = ["Set up your agents", "Change wisp itself", "Connect your computers"];

#[test]
fn the_tips_are_there_only_while_nothing_is_listed() {
    let mut rt = open();
    settle(&mut rt);
    assert!(!has(&mut rt, TIPS[0]), "not before the list came");
    list(&mut rt, &[]);
    assert!(TIPS.iter().all(|t| has(&mut rt, t)), "before the first task");
    list(&mut rt, &["done", "done"]);
    assert!(TIPS.iter().all(|t| has(&mut rt, t)), "and with all of them settled");
    list(&mut rt, &["running"]);
    assert!(!TIPS.iter().any(|t| has(&mut rt, t)), "a task takes their place");
}

#[test]
fn a_connected_computer_is_not_asked_for_and_hidden_tips_stay_hidden() {
    let mut rt = open();
    list(&mut rt, &[]);
    rt.update(|s, _| s.machines = vec![json!({ "id": "m1", "name": "Studio", "state": "online" })]);
    settle(&mut rt);
    assert!(has(&mut rt, TIPS[0]) && !has(&mut rt, TIPS[2]));
    rt.update(|s, _| s.hide_tips());
    settle(&mut rt);
    assert!(!TIPS.iter().any(|t| has(&mut rt, t)));
}

#[test]
fn the_change_tip_opens_the_page_that_asks() {
    let mut rt = open();
    list(&mut rt, &[]);
    rt.update(|s, _| s.ask_change());
    settle(&mut rt);
    rt.update(|s, _| assert!(s.page == Page::New && s.change.asking));
    assert!(has(&mut rt, "What should change?") && !has(&mut rt, TIPS[1]));
}

#[test]
fn what_other_agents_did_is_offered_and_opens_with_the_last_month_ticked() {
    let mut rt = open();
    list(&mut rt, &[]);
    assert!(!has(&mut rt, "Bring in your past"), "not before it's known there are some");
    let now = wisp_native::state::now_ms();
    let past = json!([
        { "harness": "claude", "id": "a", "title": "Fix the cart", "root": "/code/shop", "updatedAt": now - 1000 },
        { "harness": "codex", "id": "b", "title": "Add a page", "root": "/code/site", "updatedAt": now - 86_400_000 },
        { "harness": "codex", "id": "c", "title": "From long ago", "root": "/code/site", "updatedAt": 1 },
    ]);
    rt.update(move |s, _| s.read_came("olds", Ok(past)));
    settle(&mut rt);
    assert!(has(&mut rt, "Bring in your past sessions. 3 from"));
    rt.update(|s, _| s.open_olds());
    settle(&mut rt);
    assert!(has(&mut rt, "Past sessions") && has(&mut rt, "Fix the cart") && has(&mut rt, "site, 1 of 2"));
    assert!(has(&mut rt, "Bring in 2"));
}
