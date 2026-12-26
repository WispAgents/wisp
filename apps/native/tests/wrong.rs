//! A page that couldn't be read says so, and offers to ask again: it isn't the same as one still on its way.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use wisp_native::link::{Link, News};
use wisp_native::settings::Part;
use wisp_native::state::{App, Page};
use wisp_native::ui;

fn has(rt: &mut Runtime<App>, words: &str) -> bool {
    rt.accessibility_tree().nodes.iter().any(|(_, n)| n.label().or_else(|| n.value()).is_some_and(|x| x.starts_with(words)))
}

#[test]
fn a_failed_read_is_no_wait() {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, (1100.0, 800.0), Env::new(false, 2.0));
    rt.update(|s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), Vec::new())]);
        s.go(Page::Settings(Part::Connectors));
    });
    (0..4).for_each(|_| _ = rt.frame(0.02));
    assert!(has(&mut rt, "One moment") && !has(&mut rt, "Try again"));
    rt.update(|s, _| s.read_came("connectors", Err("The database is locked.".to_owned())));
    (0..4).for_each(|_| _ = rt.frame(0.02));
    assert!(has(&mut rt, "This couldn\u{2019}t be read. The database is locked.") && has(&mut rt, "Try again"));
}
