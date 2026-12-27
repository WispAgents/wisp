//! What an agent may put on the call's screen.
#![allow(clippy::unwrap_used)]

use serde_json::json;
use wisp_call_core::screen::{MOST, kept, picked, read, tour};

#[test]
fn links_tasks_and_blocks_go_on_and_what_answers_for_the_user_does_not() {
    let ok = read(&json!([
        { "type": "link", "url": "https://www.google.com/maps?q=Noiraigue", "title": "Gare de Noiraigue" },
        { "type": "link", "url": "https://www.google.com/maps" },
        { "type": "task", "id": "t1" },
        { "type": "chart", "items": [] },
    ]));
    let ok = ok.unwrap();
    assert_eq!((ok.len(), &ok[1]["title"]), (4, &json!("google.com")), "a link with no title is its site");
    for no in ["actions", "next", "app", "blocked", "nothing"] {
        assert!(read(&json!([{ "type": no }])).unwrap_err().contains("Use one of"), "{no}");
    }
    assert!(read(&json!([{ "type": "task" }])).unwrap_err().contains("wisp_sessions"));
    for url in ["", "javascript:alert(1)", "file:///etc/passwd", "maps.google.com", "https://", "https://a b"] {
        assert!(read(&json!([{ "type": "link", "url": url }])).is_err(), "{url}");
    }
    // the site is where it goes, not what's written before an @
    assert_eq!(read(&json!([{ "type": "link", "url": "https://bank.com@evil.io/x" }])).unwrap()[0]["title"], "evil.io");
}

#[test]
fn a_list_written_as_text_or_one_block_alone_is_read_too() {
    assert_eq!(read(&json!("[{\"type\":\"markdown\",\"text\":\"hi\"}]")).unwrap().len(), 1);
    assert_eq!(read(&json!({ "type": "markdown", "text": "hi" })).unwrap().len(), 1);
    assert_eq!(read(&json!([])).unwrap().len(), 0, "clears it");
    assert!(read(&json!("nope")).is_err() && read(&json!(null)).is_err());
    assert!(read(&json!(vec![json!({ "type": "markdown" }); MOST + 1])).is_err());
}

#[test]
fn a_link_is_kept_as_words_that_open() {
    let b = kept(&json!({ "type": "link", "url": "https://a.io/x_(1)", "title": "The [new] page", "note": "Start here" }));
    assert_eq!(b, [json!({ "type": "markdown", "text": "[The \\[new\\] page](<https://a.io/x_(1)>)\nStart here" })]);
    let t = json!({ "type": "task", "id": "t" });
    assert_eq!(kept(&t), [t]);
}

/// A page is one to load, and there's one question at a time with a name on each way.
#[test]
fn a_page_and_a_choice_are_whole_or_refused() {
    assert!(read(&json!([{ "type": "preview", "url": "http://localhost:5173/pricing" }])).is_ok());
    for url in ["", "localhost:5173", "file:///etc/passwd", "javascript:alert(1)"] {
        assert!(read(&json!([{ "type": "preview", "url": url }])).unwrap_err().contains("whole `url`"), "{url}");
    }
    let ask = |labels: &[&str]| json!({ "type": "question", "question": "Which?", "options": labels.iter().map(|l| json!({ "label": l })).collect::<Vec<_>>() });
    assert!(read(&json!([ask(&["A", "B"])])).is_ok());
    for no in [&["A"][..], &["A", "A"], &["A", " "], &["A", "B", "C", "D", "E"], &[]] {
        assert!(read(&json!([ask(no)])).unwrap_err().contains("2 to 4"), "{no:?}");
    }
    assert!(read(&json!([ask(&["A", "B"]), ask(&["C", "D"])])).unwrap_err().contains("One question"));
}

#[test]
fn a_press_is_told_by_its_number_and_only_while_it_is_there() {
    let on = [
        json!({ "type": "markdown", "text": "x" }),
        json!({ "type": "question", "options": [{ "label": "Price first" }, { "label": "Three plans" }] }),
    ];
    assert_eq!(picked(&on, "Three plans").as_deref(), Some("2. Three plans"));
    assert_eq!(picked(&on, "Something else"), None);
    assert_eq!(picked(&[], "Three plans"), None);
}

/// The call's own task keeps what there was to pick from, never a question: that would say it waits for you.
#[test]
fn a_choice_is_kept_as_words_and_pictures() {
    let q = json!({ "type": "question", "question": "Which *one*?", "options": [
        { "label": "Price first", "note": "One price", "path": "/s/1.png", "size": [8, 5], "source": "a.png" }, { "label": "Three plans" } ] });
    assert_eq!(
        kept(&q),
        [
            json!({ "type": "markdown", "text": "**Which \\*one\\*?**\n\n1. Price first: One price\n2. Three plans" }),
            json!({ "type": "image", "path": "/s/1.png", "size": [8, 5], "source": "a.png", "caption": "1. Price first" }),
        ]
    );
}

#[test]
fn a_walk_is_said_stop_after_stop() {
    let w = json!({ "type": "walk", "stops": [{ "say": " First. " }, { "say": "" }, { "say": "Then." }] });
    assert_eq!(tour(&[json!({ "type": "image" }), w]), ["First.", "Then."]);
    assert_eq!(tour(&[]), Vec::<String>::new());
}
