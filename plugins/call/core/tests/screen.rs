//! What an agent may put on the call's screen.
#![allow(clippy::unwrap_used)]

use serde_json::json;
use wisp_call_core::screen::{MOST, kept, read};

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
    for no in ["question", "actions", "next", "app", "preview", "nothing"] {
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
    assert_eq!(b, json!({ "type": "markdown", "text": "[The \\[new\\] page](<https://a.io/x_(1)>)\nStart here" }));
    let t = json!({ "type": "task", "id": "t" });
    assert_eq!(kept(&t), t);
}
