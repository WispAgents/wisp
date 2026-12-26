//! Settings, Agents: how many stay running, with the number that suits the computer said, and when one stops.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{For, Link, News};
use wisp_native::settings::Part;
use wisp_native::state::{App, Page};
use wisp_native::ui;

fn open(keeps: bool, max: &Value, minutes: &Value) -> Runtime<App> {
    let row = |key: &str, decl: Value, value: &Value| json!({ "key": key, "owner": "wisp.runtime", "decl": decl, "scope": "server", "value": value });
    let rows = json!([
        row(
            "runtime.keepRunning",
            json!({ "key": "runtime.keepRunning", "type": "bool", "default": true, "title": "Keep" }),
            &json!(keeps)
        ),
        row(
            "runtime.keepRunningMax",
            json!({ "key": "runtime.keepRunningMax", "type": "int", "min": 1, "default": 3, "title": "Max" }),
            max
        ),
        row(
            "runtime.keepRunningFor",
            json!({ "key": "runtime.keepRunningFor", "type": "int", "min": 0, "default": 10, "title": "For" }),
            minutes
        ),
    ]);
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, (1100.0, 800.0), Env::new(false, 2.0));
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), Vec::new()), News::Answer(For::Settings, Ok(rows))]);
        s.go(Page::Settings(Part::Agents));
    });
    (0..4).for_each(|_| _ = rt.frame(0.02));
    rt
}

fn has(rt: &mut Runtime<App>, words: &str) -> bool {
    rt.accessibility_tree().nodes.iter().any(|(_, n)| n.label().or_else(|| n.value()).is_some_and(|x| x == words))
}

#[test]
fn both_say_what_they_are_on() {
    let mut rt = open(true, &json!(3), &json!(10));
    assert!(has(&mut rt, "How many stay running") && has(&mut rt, "3, best for this computer"));
    assert!(has(&mut rt, "Stop one after") && has(&mut rt, "10 minutes"));
    let mut rt = open(true, &json!(7), &json!(0));
    assert!(has(&mut rt, "7") && has(&mut rt, "Never"), "a number not in the list shows too");
    let mut rt = open(false, &json!(3), &json!(10));
    assert!(!has(&mut rt, "How many stay running") && !has(&mut rt, "Stop one after"), "nothing stays");
}
