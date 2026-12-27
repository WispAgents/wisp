//! Call stands in every prompt box, a crew member's too, and never past its edge.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

fn open(size: (f32, f32), page: Page, on: bool) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    let row = json!({ "id": "t", "agent": "claude", "state": "review", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "review" } });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])]);
        s.crew = vec![
            json!({ "id": "ada", "name": "Ada", "agent": "claude", "model": "claude-a-model-with-a-long-name-20270101", "mode": "auto" }),
        ];
        s.conf.insert("call.on".to_owned(), json!({ "value": on }));
        s.go(page);
    });
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

/// `[x, y, w, h]` of what has this key.
fn find(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map(|e| e.rect)
}

#[test]
fn every_box_has_call_beside_send_when_calls_are_on() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        for page in [Page::New, Page::Task("t".to_owned()), Page::Crew, Page::Member("ada".to_owned())] {
            let rt = open(size, page.clone(), true);
            let call = find(&rt, "call").unwrap_or_else(|| panic!("no Call on {page:?} at {size:?}"));
            let send = find(&rt, "send").unwrap_or_else(|| panic!("no Send on {page:?} at {size:?}"));
            assert!(call[2] >= 28.0 && call[0] >= 0.0, "{call:?} on {page:?} at {size:?}");
            // a finger's room around each may touch the other's; what's drawn may not
            assert!(send[0] - call[0] >= 32.0, "Call {call:?} is over Send {send:?} on {page:?} at {size:?}");
            assert!(send[0] + send[2] <= size.0, "Send {send:?} is past the edge on {page:?} at {size:?}");
            assert!(find(&open(size, page.clone(), false), "call").is_none(), "calls are off on {page:?}");
        }
    }
}

/// A call that was a task of its own is written to like any once it's over; while it goes on, or as a part of another
/// task, it isn't.
#[test]
fn a_call_that_is_over_has_a_box() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        for (call, lead, has) in [(json!({ "seconds": 9 }), "", true), (json!({}), "", false), (json!({ "seconds": 9 }), "t", false)] {
            let mut rt = open(size, Page::New, true);
            let row = json!({ "id": "c", "agent": "claude", "state": "review", "title": "Call: how is it", "createdAt": 1, "updatedAt": 2,
                "call": call, "parentId": lead });
            rt.update(move |s, _| {
                s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "c".to_owned(), v: row }])]);
                s.go(Page::Task("c".to_owned()));
            });
            for _ in 0..60 {
                rt.frame(1.0 / 60.0);
            }
            assert_eq!(find(&rt, "send").is_some(), has, "{call} under {lead:?} at {size:?}");
        }
    }
}

/// Who works for a call is in its task, as a subagent is in its lead's: while it goes on and after, on a desktop and a phone.
/// A crew member's job is their own task, and one from before is the task the first job began.
#[test]
fn a_calls_helpers_are_in_its_task() {
    let row = |id: &str, more: serde_json::Value| {
        let mut v = json!({ "id": id, "agent": "claude", "state": "running", "title": id, "created_at": 1, "updated_at": 2,
            "body": { "cwd": "/code/web" }, "summary": { "project": "web" } });
        for (k, x) in more.as_object().unwrap() {
            if k == "parentId" { v[k] = x.clone() } else { v["summary"][k] = x.clone() }
        }
        Row { e: "session".to_owned(), id: id.to_owned(), v }
    };
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        for (call, helper) in [
            (json!({}), json!({ "parentId": "c" })),
            (json!({ "seconds": 9, "task": null }), json!({ "parentId": "c" })),
            (json!({}), json!({ "calledFrom": "c" })),
            (json!({ "seconds": 9, "task": "h" }), json!({})),
        ] {
            let mut rt = open(size, Page::New, true);
            let rows = vec![row("c", json!({ "call": call })), row("h", helper.clone())];
            rt.update(move |s, _| {
                s.hear(vec![News::Snapshot("list".to_owned(), rows)]);
                s.go(Page::Task("c".to_owned()));
            });
            for _ in 0..60 {
                rt.frame(1.0 / 60.0);
            }
            assert_eq!(rt.state.kids.get("c"), Some(&vec!["h".to_owned()]), "{call} {helper}");
            assert!(find(&rt, "helpers-all").is_some() || find(&rt, "act-Helpers").is_some(), "{call} {helper} at {size:?}");
        }
    }
}
