//! An open question stands over what it says about it, and that over its answers, on a computer and on a phone.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

const SIZES: [(f32, f32); 4] = [(1280.0, 820.0), (390.0, 844.0), (320.0, 640.0), (844.0, 390.0)];

fn asking(size: (f32, f32), question: &str) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    let v = json!({ "id": "t", "agent": "claude", "state": "waiting", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web", "ext": { "wisp.runtime": { "ask": { "id": "a", "question": question, "options": ["Yes", "No"] } } } } });
    let row = |v| Row { e: "session".to_owned(), id: "t".to_owned(), v };
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![row(v.clone())])]);
        s.go(Page::Task("t".to_owned()));
        s.hear(vec![News::Snapshot("session:t".to_owned(), vec![row(v)])]);
    });
    for _ in 0..30 {
        rt.frame(0.02);
    }
    rt
}

fn at(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect)
}

#[test]
fn what_a_question_says_is_drawn_under_it() {
    for size in SIZES {
        let rt = asking(size, "May I use **AWS**?\n\nWhat this covers:\n\n- **Install** the CLI\n- Run `aws login`");
        let (ask, q, about) = (at(&rt, "ask").unwrap(), at(&rt, "md-ask-q").unwrap(), at(&rt, "md-ask-about").unwrap());
        assert!(q[1] + q[3] <= about[1], "{size:?}: {q:?} {about:?}");
        assert!(about[3] > 60.0, "{size:?}: a paragraph and a list: {about:?}");
        assert!(about[1] + about[3] < ask[1] + ask[3], "{size:?}: the answers are under it");
        assert!(about[0] >= 0.0 && about[0] + about[2] <= size.0, "{size:?}: {about:?}");
        let short = asking(size, "Which branch?");
        assert!(at(&short, "md-ask-q").is_some() && at(&short, "md-ask-about").is_none(), "{size:?}");
    }
}

/// A task that asked "What next?", then these turns: who sent each.
fn asked_then(size: (f32, f32), rich: bool, after: &[&str]) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    let row = |e: &str, id: &str, v| Row { e: e.to_owned(), id: id.to_owned(), v };
    let task = json!({ "id": "t", "agent": "claude", "state": "idle", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "done" } });
    let note = if rich { "What it means" } else { "" };
    let ask = json!([{ "type": "question", "question": "What next?", "options": [
        { "label": "The loop", "reply": "Build the loop", "note": note }, { "label": "Speed", "note": note }] }]);
    let turn = |i: usize, by: &str, blocks| {
        json!({ "id": format!("u{i}"), "idx": i, "session_id": "t", "status": "done", "by": by, "prompt": "The checks passed",
            "started_at": i + 1, "answer": "Done.", "presentation": { "blocks": blocks } })
    };
    let mut rows = vec![row("session", "t", task.clone()), row("turn", "u0", turn(0, "user", ask))];
    rows.extend(after.iter().enumerate().map(|(i, by)| row("turn", &format!("u{}", i + 1), turn(i + 1, by, json!([])))));
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", task)])]);
        s.go(Page::Task("t".to_owned()));
        s.hear(vec![News::Snapshot("session:t".to_owned(), rows)]);
    });
    for _ in 0..30 {
        rt.frame(0.02);
    }
    rt
}

#[test]
fn a_question_keeps_its_answers_until_you_reply() {
    for size in [SIZES[0], SIZES[1]] {
        for (rich, key) in [(false, "o0"), (true, "way-0")] {
            let there = |after: &[&str]| at(&asked_then(size, rich, after), key).is_some();
            assert!(there(&[]) && there(&["wisp"]) && there(&["later", "goal"]), "{size:?} {key}: nobody replied");
            assert!(rich || !there(&["wisp", "user"]), "{size:?} {key}: you replied");
        }
    }
}

#[test]
fn a_question_you_answered_keeps_its_answer_in_its_card() {
    let row = |e: &str, id: &str, v| Row { e: e.to_owned(), id: id.to_owned(), v };
    let task = json!({ "id": "t", "agent": "claude", "state": "idle", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "done" } });
    let ask = json!([{ "type": "question", "question": "What next?", "options": [{ "label": "The loop", "reply": "Build the loop" }] }]);
    let turn = |i: usize, prompt: &str, blocks: serde_json::Value| {
        json!({ "id": format!("u{i}"), "idx": i, "session_id": "t", "status": "done", "by": "user", "prompt": prompt, "started_at": i + 1,
            "answer": "Done.", "presentation": { "blocks": blocks } })
    };
    let step = |n: usize, tool: &str, label: &str| {
        let body = json!({ "kind": "tool", "tool": tool, "label": label, "detail": "" });
        row("event", &n.to_string(), json!({ "id": n, "seq": n, "t": n, "kind": "tool", "turn_id": "u0", "session_id": "t", "body": body }))
    };
    for size in SIZES {
        for (reply, picked) in [("Build the loop", true), ("Neither, stop here", false)] {
            let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
            let task = task.clone();
            let rows = vec![
                row("session", "t", task.clone()),
                row("turn", "u0", turn(0, "Fix it", ask.clone())),
                row("turn", "u1", turn(1, reply, json!([]))),
                step(1, "ask", "Asked you: Which **branch**?"),
                step(2, "answer", "You answered: main"),
            ];
            rt.update(move |s, _| {
                s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", task)])]);
                s.go(Page::Task("t".to_owned()));
                s.hear(vec![News::Snapshot("session:t".to_owned(), rows)]);
            });
            for _ in 0..30 {
                rt.frame(0.02);
            }
            let keys: Vec<String> =
                rt.elements().iter().filter(|e| !e.exiting).filter_map(|e| e.key.as_deref().map(str::to_owned)).collect();
            let count = |k: &str| keys.iter().filter(|x| *x == k).count();
            assert!(keys.iter().any(|k| k.starts_with("asked-")), "{size:?}: the one it stopped for: {keys:?}");
            assert!(!keys.iter().any(|k| k.starts_with("r-")), "{size:?}: its answer is told once");
            assert_eq!(count("picked"), 1 + usize::from(picked), "{size:?} {reply}: {keys:?}");
        }
    }
}

#[test]
fn the_card_has_your_answer_as_you_press_it() {
    for size in SIZES {
        let mut live = asking(size, "Which branch?");
        let mut done = asked_then(size, false, &[]);
        for (rt, key) in [(&mut live, "answer-0"), (&mut done, "o0")] {
            let r = at(rt, key).unwrap();
            rt.pointer_down(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            rt.pointer_up(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            for _ in 0..3 {
                rt.frame(0.02);
            }
            assert!(at(rt, "picked").is_some() && at(rt, key).is_none(), "{size:?} {key}");
        }
    }
}
