//! A document in an answer: its opening in the conversation, the whole of it once it's pressed.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

const SIZES: [(f32, f32); 4] = [(1280.0, 820.0), (390.0, 844.0), (320.0, 640.0), (844.0, 390.0)];

fn answered(size: (f32, f32), text: &str) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    let row = |e: &str, id: &str, v| Row { e: e.to_owned(), id: id.to_owned(), v };
    let task = json!({ "id": "t", "agent": "claude", "state": "idle", "title": "Plan the move", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "done" } });
    let turn = json!({ "id": "u", "idx": 0, "session_id": "t", "status": "done", "by": "user", "prompt": "Plan it", "started_at": 1,
        "answer": "Here is the plan.",
        "presentation": { "blocks": [{ "type": "doc", "path": "docs/plan.md", "title": "The plan", "text": text }] } });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", task.clone())])]);
        s.go(Page::Task("t".to_owned()));
        s.hear(vec![News::Snapshot("session:t".to_owned(), vec![row("session", "t", task), row("turn", "u", turn)])]);
    });
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..30 {
        rt.frame(0.02);
    }
}

fn at(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect)
}

#[test]
fn a_long_document_is_a_look_at_it_and_opens_whole() {
    let long = format!("# The plan\n\n{}", "- Move one more table, and check it\n\n".repeat(400));
    for size in SIZES {
        let mut rt = answered(size, &long);
        let block = at(&rt, "block-0").unwrap();
        assert!(block[3] < 280.0, "{size:?}: {block:?}");
        assert!(at(&rt, "doc-look").is_some(), "{size:?}");
        rt.update(|s, tx| {
            let b = s.turns_of("t")[0].blocks[0].clone();
            s.read_doc("t", &b, tx);
        });
        settle(&mut rt);
        let (card, whole) = (at(&rt, "card").unwrap(), at(&rt, "doc-tall").unwrap());
        assert!(whole[3] > 100.0, "{size:?}: {whole:?}");
        assert!(card[0] >= 0.0 && card[0] + card[2] <= size.0 && card[1] + card[3] <= size.1, "{size:?}: {card:?}");
        rt.update(|s, _| {
            assert_eq!(s.reading_doc().map(|d| (d.turn.as_str(), d.text.len())), Some(("u", long.len())));
            s.shut_doc();
        });
        settle(&mut rt);
        assert!(at(&rt, "card").is_none(), "{size:?}");
    }
}

#[test]
fn a_short_one_takes_only_its_room_and_one_without_words_is_a_line() {
    let short = answered(SIZES[0], "Two words.");
    assert!(at(&short, "doc-look").unwrap()[3] < 60.0);
    let none = answered(SIZES[0], "");
    assert!(at(&none, "doc-look").is_none() && at(&none, "open").unwrap()[3] < 60.0);
}
