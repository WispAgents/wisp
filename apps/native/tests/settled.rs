//! The sidebar's Settled line says how many its page lists, as they come and go.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::App;
use wisp_native::ui;
use wisp_protocol::Row;

/// The line's name after these tasks, one per state.
fn says(rt: &mut Runtime<App>, states: &[&str]) -> String {
    let row = |(i, state): (usize, &&str)| {
        let id = format!("t{i}");
        let v = json!({ "id": id, "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2,
            "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": state } });
        Row { e: "session".to_owned(), id, v }
    };
    let list = states.iter().enumerate().map(row).collect();
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), list)]);
    });
    for _ in 0..4 {
        rt.frame(0.02);
    }
    let tree = rt.accessibility_tree();
    tree.nodes.iter().filter_map(|(_, n)| n.label()).find(|x| x.starts_with("Settled")).unwrap().to_owned()
}

#[test]
fn the_settled_line_counts_what_its_page_lists() {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, (1280.0, 820.0), Env::new(false, 2.0));
    assert_eq!(says(&mut rt, &["review", "running"]), "Settled", "none has no number");
    assert_eq!(says(&mut rt, &["review", "done", "done", "archived"]), "Settled, 3", "the archive's are on the page too");
    assert_eq!(says(&mut rt, &["review", "done", "running", "review"]), "Settled, 1", "one brought back leaves it");
}
