//! What an answer gives you to open: a document's opening in the conversation, its files as rows, and each one's tab.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_native::files::Shows;
use wisp_native::link::{For, Link, News};
use wisp_native::panel::Tab;
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

const SIZES: [(f32, f32); 4] = [(1280.0, 820.0), (390.0, 844.0), (320.0, 640.0), (844.0, 390.0)];

fn answered(size: (f32, f32), text: &str) -> Runtime<App> {
    gave(size, "docs/plan.md", text)
}

fn gave(size: (f32, f32), path: &str, text: &str) -> Runtime<App> {
    with(size, &json!([{ "type": "doc", "path": path, "title": "The plan", "text": text }]))
}

fn with(size: (f32, f32), blocks: &serde_json::Value) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    let row = |e: &str, id: &str, v| Row { e: e.to_owned(), id: id.to_owned(), v };
    let task = json!({ "id": "t", "agent": "claude", "state": "idle", "title": "Plan the move", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "ext": { "wisp.worktrees": { "path": "/code/web", "baseRef": "main" } }, "summary": { "project": "web", "status": "done" } });
    let turn = json!({ "id": "u", "idx": 0, "session_id": "t", "status": "done", "by": "user", "prompt": "Plan it", "started_at": 1,
        "answer": "Here is the plan.",
        "presentation": { "blocks": blocks } });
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

fn press(rt: &mut Runtime<App>, key: &str) {
    rt.click(key);
    settle(rt);
}

/// The file whose tab is open, and how it's shown.
fn shown(rt: &Runtime<App>) -> Option<(&str, Shows)> {
    let f = rt.state.file_in(false).filter(|_| rt.state.panel.tab == Some(Tab::File))?;
    Some((f.path.as_str(), rt.state.shown_as(f)))
}

/// What the wisp says when that file is read.
fn read(rt: &mut Runtime<App>, path: &str, r: Result<&str, &str>) {
    let (path, r) = (path.to_owned(), r.map(|t| json!({ "text": t, "hash": "1" })).map_err(str::to_owned));
    rt.update(move |s, _| s.file_read(&path, r));
    settle(rt);
}

/// What the wisp says the task changed.
fn changed(rt: &mut Runtime<App>, files: &[(&str, char)]) {
    let one = |(path, status): &(&str, char)| {
        let mut d = wisp_git_api::FileDiff::new(*path, *status);
        d.rows.push(wisp_git_api::Row { op: '+', text: Some("one".to_owned()), a: None, b: Some(1), count: None });
        d
    };
    let v = json!({ "body": { "files": files.iter().map(one).collect::<Vec<_>>() } });
    rt.update(move |s, _| s.panel_came(For::Files("t".to_owned()), Ok(v)));
    settle(rt);
}

#[test]
fn a_long_document_is_a_look_at_it_and_opens_beside_the_conversation() {
    let long = format!("# The plan\n\n{}", "- Move one more table, and check it\n\n".repeat(400));
    for size in SIZES {
        let mut rt = answered(size, &long);
        let block = at(&rt, "block-0").unwrap();
        assert!(block[3] < 280.0, "{size:?}: {block:?}");
        assert!(at(&rt, "doc-look").is_some(), "{size:?}");
        press(&mut rt, "open");
        assert_eq!(shown(&rt), Some(("docs/plan.md", Shows::Read)), "{size:?}");
        assert!(at(&rt, "card").is_none(), "{size:?}");
        // its words are there before the file is
        assert!(at(&rt, "file-md").unwrap()[3] > 1_000.0, "{size:?}");
        read(&mut rt, "docs/plan.md", Err("no such file"));
        assert!(at(&rt, "file-md").unwrap()[3] > 1_000.0, "{size:?}: a file that's gone still reads as the answer had it");
    }
}

#[test]
fn a_document_with_no_file_in_the_folder_is_read_over_the_page() {
    for size in SIZES {
        let mut rt = gave(size, "/elsewhere/plan.md", "# The plan");
        press(&mut rt, "open");
        assert!(at(&rt, "card").is_some() && rt.state.panel.tab.is_none(), "{size:?}");
        rt.update(|s, _| s.shut_doc());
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

#[test]
fn a_file_in_an_answer_opens_in_a_tab_with_its_changes_a_press_away() {
    let files = json!([{ "type": "files", "items": [
        { "path": "src/list.rs", "change": "modified", "note": "Keeps its order" },
        { "path": "/code/web/src/old.rs", "change": "deleted" },
        { "path": "/etc/hosts" },
    ] }]);
    for size in SIZES {
        let mut rt = with(size, &files);
        press(&mut rt, "f0");
        assert_eq!(shown(&rt), Some(("src/list.rs", Shows::Words)), "{size:?}");
        read(&mut rt, "src/list.rs", Ok("one\ntwo\n"));
        assert!(at(&rt, "set-file-as").is_none(), "{size:?}: nothing changed, nothing to switch to");
        changed(&mut rt, &[("src/list.rs", 'M'), ("src/old.rs", 'D')]);
        assert!(at(&rt, "set-file-as-diff").or_else(|| at(&rt, "set-file-as")).is_some(), "{size:?}");
        rt.update(|s, _| s.show_as("src/list.rs", Shows::Diff));
        settle(&mut rt);
        assert!(at(&rt, "file-diff").is_some() && at(&rt, "r0:src/list.rs").is_some(), "{size:?}");
        // put back as it was: there's only the file left
        changed(&mut rt, &[("src/old.rs", 'D')]);
        assert_eq!(shown(&rt), Some(("src/list.rs", Shows::Words)), "{size:?}");
        rt.update(|s, _| s.show(None));
        settle(&mut rt);
        press(&mut rt, "f1");
        assert_eq!(shown(&rt), Some(("src/old.rs", Shows::Diff)), "{size:?}");
        rt.update(|s, _| s.show(None));
        settle(&mut rt);
        press(&mut rt, "f2");
        assert_eq!(rt.state.panel.tab, None, "{size:?}: outside the folder");
    }
}

#[test]
fn a_diff_in_an_answer_opens_that_files_changes() {
    let mut rt = with(SIZES[0], &json!([{ "type": "diff", "file": "list.rs", "before": "a\nb", "after": "a\nc" }]));
    changed(&mut rt, &[("src/list.rs", 'M')]);
    press(&mut rt, "diff-head");
    assert_eq!(shown(&rt), Some(("src/list.rs", Shows::Diff)), "named by its end alone");
    press(&mut rt, "set-file-as-file");
    assert_eq!(shown(&rt), Some(("src/list.rs", Shows::Words)));
    press(&mut rt, "set-file-as-diff");
    assert!(at(&rt, "r0:src/list.rs").is_some());
}
