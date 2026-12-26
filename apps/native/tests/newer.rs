//! A newer build of the phone's app is said on Home and in Settings, and one you put off isn't said on Home again.

#![allow(clippy::unwrap_used, reason = "a test")]

use std::sync::Mutex;

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::App;
use wisp_native::{native, ui};
use wisp_sync::client::State as Conn;

static ASKED: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

const URL: &str = "https://testflight.apple.com/join/AbC123xy";

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..4 {
        rt.update(|s, _| {
            s.poll_native();
        });
        rt.frame(0.02);
    }
}

fn press(rt: &mut Runtime<App>, key: &str) {
    let [x, y, w, h] = rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect;
    rt.pointer_move(x + w / 2.0, y + h / 2.0);
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
    settle(rt);
}

fn there(rt: &Runtime<App>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

#[test]
fn it_says_a_newer_build_until_you_put_that_one_off() {
    native::install(|n, name, args| {
        ASKED.lock().unwrap().push((name.to_owned(), args.to_owned()));
        native::answer(n, true, &if name == "newerBuild" { json!({ "build": 412, "url": URL }).to_string() } else { "{}".to_owned() });
    });
    let mut app = App::with(Link::offline());
    app.conn = Conn::Live;
    let mut rt = Runtime::new(app, ui::view, (360.0, 780.0), Env::new(false, 2.0));
    rt.update(|s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), Vec::new())]);
    });
    settle(&mut rt);
    assert!(!there(&rt, "newer"), "nothing was asked yet");

    rt.update(|s, _| s.look_newer());
    settle(&mut rt);
    assert!(there(&rt, "newer"));
    press(&mut rt, "newer-get");
    let opened = ASKED.lock().unwrap().iter().any(|(n, a)| n == "openExternal" && a.contains(URL));
    assert!(opened, "the store it came from");

    // within the hour it isn't asked again
    rt.update(|s, _| s.look_newer());
    assert_eq!(ASKED.lock().unwrap().iter().filter(|x| x.0 == "newerBuild").count(), 1);

    press(&mut rt, "newer-hide");
    assert!(!there(&rt, "newer"));
    rt.update(|s, _| s.pocket.newer.as_mut().unwrap().build = 413);
    settle(&mut rt);
    assert!(there(&rt, "newer"), "the one after it is news");
}
