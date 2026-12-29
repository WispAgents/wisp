//! A wisp without calls says so in Settings, where its options would be.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::Link;
use wisp_native::settings::Part;
use wisp_native::state::{App, Page};
use wisp_native::ui;

fn says(key: &str, grid: Value) -> Vec<String> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, (400.0, 800.0), Env::new(false, 2.0));
    rt.update(|s, _| {
        s.settings = vec![json!({ "key": key, "value": true, "decl": { "type": "bool" } })];
        s.ask_account();
        s.read_came("grid", Ok(grid));
        s.go(Page::Settings(Part::Calls));
    });
    (0..4).for_each(|_| _ = rt.frame(0.02));
    rt.accessibility_tree().nodes.iter().filter_map(|(_, n)| n.label().or_else(|| n.value()).map(str::to_owned)).collect()
}

#[test]
fn a_wisp_without_calls_says_why() {
    let has = |all: &[String], x: &str| all.iter().any(|a| a.starts_with(x));
    let cloud = says("settings.notify", json!({ "home": "https://grid.trywisp.dev" }));
    assert!(has(&cloud, "Calls don\u{2019}t work on wisp Cloud."), "{cloud:?}");
    assert!(has(&says("settings.notify", json!({})), "This wisp has no calls."));
    let own = says("call.on", json!({}));
    assert!(has(&own, "Call an agent") && !has(&own, "This wisp has no calls."), "{own:?}");
}
