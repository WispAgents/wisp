//! After wisp restarts, a card names the tasks it cut off: carry on with all of them at once, or not now.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::App;
use wisp_native::ui;
use wisp_protocol::Row;

const CUT: &str = "wisp restarted while this was running. Follow up to pick it back up.";

fn task(id: &str, state: &str, preview: &str, began: i64) -> Row {
    let v = json!({ "id": id, "agent": "claude", "state": state, "title": format!("Task {id}"), "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" },
        "summary": { "project": "web", "status": "info", "stopped": state == "review", "preview": preview, "startedAt": began } });
    Row { e: "session".to_owned(), id: id.to_owned(), v }
}

fn hears(rt: &mut Runtime<App>, rows: Vec<Row>) {
    rt.update(move |s, _| _ = s.hear(vec![News::Snapshot("list".to_owned(), rows)]));
    (0..4).for_each(|_| _ = rt.frame(0.02));
}

fn says(rt: &mut Runtime<App>, words: &str) -> bool {
    rt.accessibility_tree().nodes.iter().any(|(_, n)| n.label().or_else(|| n.value()).is_some_and(|x| x == words))
}

fn opened(size: (f32, f32)) -> Runtime<App> {
    Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(false, 2.0))
}

#[test]
fn it_names_what_the_restart_cut_off_and_nothing_you_stopped() {
    for size in [(1100.0, 800.0), (390.0, 844.0)] {
        let mut rt = opened(size);
        hears(&mut rt, vec![task("a", "review", CUT, 5), task("b", "review", CUT, 5), task("c", "review", "You stopped it.", 5)]);
        assert!(says(&mut rt, "2 tasks stopped when wisp restarted") && says(&mut rt, "Carry on with all 2"));
        assert_eq!(rt.state.cut_card().unwrap().0.len(), 2);
        assert!(!says(&mut rt, "Carry on with them"), "Home leaves them to the card");
        rt.update(|s, _| s.carry_all_on());
        (0..4).for_each(|_| _ = rt.frame(0.02));
        assert!(says(&mut rt, "Carrying on with 2 tasks") && !says(&mut rt, "Not now"));
    }
}

#[test]
fn not_now_is_for_that_restart_only() {
    let mut rt = opened((1100.0, 800.0));
    hears(&mut rt, vec![task("a", "review", CUT, 5)]);
    assert!(says(&mut rt, "1 task stopped when wisp restarted"));
    rt.update(|s, _| s.not_now());
    (0..4).for_each(|_| _ = rt.frame(0.02));
    assert!(says(&mut rt, "Carry on") && !says(&mut rt, "Not now"), "Home has it now");
    hears(&mut rt, vec![task("a", "review", CUT, 5)]);
    assert!(rt.state.cut_card().is_none(), "the same run isn't asked about twice");
    hears(&mut rt, vec![task("a", "running", "", 9)]);
    hears(&mut rt, vec![task("a", "review", CUT, 9)]);
    assert!(rt.state.cut_card().is_some(), "the next restart asks again");
}
