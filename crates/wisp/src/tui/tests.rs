#![allow(clippy::unwrap_used, clippy::many_single_char_names)] // `a` the app, `t` a terminal, `w`×`h`, as through the TUI's code

use std::fmt::Write as _;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use serde_json::{Value, json};
use wisp_protocol::Row;
use wisp_tui_api::Theme;

use super::app::{App, Effect, Overlay, Then, Zone};
use super::draw;
use super::model::Transcript;

fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}

fn ch(c: char) -> KeyEvent {
    key(KeyCode::Char(c))
}

fn row(e: &str, id: &str, v: Value) -> Row {
    Row { e: e.into(), id: id.into(), v }
}

const DIFF: &str = "--- a/src/auth.ts\n+++ b/src/auth.ts\n@@ -1,3 +1,3 @@\n import { session } from './session';\n-export const ttl = 60;\n+export const ttl = 3600;\n export function login() {}\n";

/// The clock the fixtures read: 2026-11-09 12:00 UTC.
const NOW: i64 = 1_793_966_400_000;
const MIN: i64 = 60_000;

fn app() -> App {
    let mut a = App::new(super::views::registry(), Theme::DARK, "/w/api");
    a.now = NOW;
    a.tasks.rows.insert("t1".into(), json!({ "id": "t1", "title": "Fix the login", "state": "review", "agent": "claude", "cwd": "/w/api", "updated_at": NOW - 12 * MIN }));
    a.tasks.rows.insert(
        "t2".into(),
        json!({ "id": "t2", "title": "Add dark mode", "state": "running", "agent": "codex", "cwd": "/w/web", "updated_at": NOW - 2 * MIN }),
    );
    a.tasks.rows.insert("t0".into(), json!({ "id": "t0", "title": "Old one", "state": "done", "agent": "claude", "cwd": "/w/api", "updated_at": NOW - 3 * 24 * 60 * MIN }));
    a.tasks
        .rows
        .insert("t3".into(), json!({ "id": "t3", "title": "Archived", "state": "done", "archived": true, "updated_at": NOW - MIN }));
    a
}

/// `app()` with t2 open: a finished turn with an answer, and a running one with an edit, streaming text and an ask.
fn opened() -> App {
    let mut a = app();
    assert_eq!(a.listed(&[]), vec![Effect::Watch(Some("t1".into()))], "Needs you leads, as in the GUI");
    let fx = a.key(ch('j'));
    assert_eq!(fx, vec![Effect::Watch(Some("t2".into()))]);
    let long = "The session cookie now lives for an hour instead of a minute, and the refresh path reads the same constant, so the two can't drift again.";
    let t = a.open.as_mut().unwrap();
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "running", "cwd": "/w/api", "agent": "codex", "body": { "model": "gpt-5", "branch": "wisp/dark", "ext": { "wisp.goal": { "state": "judging", "rounds": 1 }, "wisp.runtime": { "ask": { "id": "q1", "question": "Use the system theme by default?", "options": ["Yes", "No, dark"] } } }, "queue": [{ "id": "u1", "text": "then add a toggle", "at": 1 }] } })),
        row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "done", "prompt": "Make sessions last longer", "presentation": { "blocks": [{ "type": "hero", "title": "Sessions last an hour", "status": "done", "summary": "ttl 60 → 3600" }, { "type": "markdown", "text": long }] } } })),
        row("turn", "T2", json!({ "id": "T2", "idx": 1, "body": { "status": "running", "prompt": "Add dark mode" } })),
        row("event", "1", json!({ "seq": 1, "turn_id": "T1", "body": { "kind": "tool", "tool": "edit", "label": "Edit", "file": "/w/api/src/auth.ts", "detail": DIFF } })),
        row("event", "2", json!({ "seq": 2, "turn_id": "T2", "body": { "kind": "tool", "tool": "read", "label": "Read", "file": "/w/api/src/theme.ts" } })),
        row("event", "3", json!({ "seq": 3, "turn_id": "T2", "body": { "kind": "text", "text": "Reading the theme tokens first." } })),
    ]);
    a
}

fn screen(a: &App, w: u16, h: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| {
        draw::draw(f, a);
    })
    .unwrap();
    let buf = t.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_owned()).collect::<String>().trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A golden under `crates/wisp/tests/goldens/tui/`: written when missing (or with `WISP_GOLDENS=update`), compared
/// otherwise. Changing one is a deliberate act in the PR.
fn golden(name: &str, got: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/goldens/tui").join(format!("{name}.txt"));
    if std::env::var("WISP_GOLDENS").as_deref() == Ok("update") || !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(got, want, "{name} changed; WISP_GOLDENS=update rewrites it");
}

/// v1 #788: the task's topic resyncs as a window (older turns as stubs, without their steps); the whole turns its
/// `/all` read brought stay, with their steps, and a turn the window sends whole replaces them.
#[test]
fn a_window_resync_keeps_the_older_turns_whole_with_their_steps_v1_788() {
    let mut a = opened();
    let t = a.open.as_mut().unwrap();
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "running" })),
        row(
            "turn",
            "T1",
            json!({ "id": "T1", "idx": 0, "body": { "stub": true, "status": "done", "prompt": "Make sessions last longer" } }),
        ),
        row("turn", "T2", json!({ "id": "T2", "idx": 1, "body": { "status": "running", "prompt": "Add dark mode, again" } })),
    ]);
    let turns = t.turns();
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0]["presentation"]["blocks"][0]["title"], "Sessions last an hour", "the whole T1 stays over its stub: {}", turns[0]);
    assert_eq!(t.events("T1").len(), 1, "with its steps");
    assert_eq!(turns[1]["prompt"], "Add dark mode, again", "a turn sent whole is the window's");
    assert!(t.events("T2").is_empty(), "a whole turn's steps are the window's: none now");
}

#[test]
fn the_list_starts_on_the_newest_task_in_its_sections() {
    // round-6 nit: the selection started on whichever task the snapshot gave first (the oldest)
    let mut a = app();
    a.listed(&[]);
    assert_eq!(a.sel.as_deref(), Some("t1"), "the top row: Needs you leads, as in the GUI");
    assert_eq!(
        a.order(),
        vec!["t1", "t2", "§done", "§archived"],
        "each project's tasks, then Settled and Archived folded to their heading"
    );
    let s = screen(&a, 160, 48);
    let heads = ["  api", "  web", "  Settled ›", "  Archived ›"].map(|h| s.lines().position(|l| l.starts_with(h)));
    assert!(heads.iter().all(Option::is_some) && heads.is_sorted(), "each project, then what's settled:\n{s}");
    assert!(s.find("Fix the login").unwrap() < s.find("Add dark mode").unwrap());
    assert!(!s.contains("Old one"), "Done is folded:\n{s}");
}

#[test]
fn answers_wrap_at_the_panes_width_not_eighty() {
    // round-6 nit: answers were rendered at 80 columns and wrapped again inside a wider pane
    let a = opened();
    let (lines, _) = draw::transcript(&a, a.open.as_ref().unwrap(), 140);
    let text: Vec<String> = lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect();
    let long = text.iter().find(|l| l.contains("The session cookie")).unwrap();
    assert!(long.chars().count() > 100 && long.contains("drift again."), "one line at 140: {long}");
    let (narrow, _) = draw::transcript(&a, a.open.as_ref().unwrap(), 40);
    assert!(narrow.iter().all(|l| l.spans.iter().map(|s| s.content.chars().count()).sum::<usize>() <= 40), "and wrapped at a narrow one");
}

#[test]
fn a_tool_step_shows_its_counts_and_opens_to_its_diff() {
    let mut a = opened();
    a.focus = Zone::Task;
    let s = screen(&a, 160, 48);
    // Quiet (ADR-0221): the finished turn's edits are one line, which opens to the calls; a turn that only edited has
    // no Worked line over it (it would fold nothing)
    assert!(!s.contains("✓ Worked 0ms · 0 actions") && s.contains("✓ Edited 1 file  ⋯"), "folded:\n{s}");
    assert!(!s.contains("Edit src/auth.ts"), "the call is inside it");
    a.key(ch('k'));
    a.key(ch('k'));
    a.key(ch(' '));
    let s = screen(&a, 160, 48);
    assert!(s.contains("✓ Edited src/auth.ts  +1 −1"), "open: the call, said once it ended, with its counts:\n{s}");
    assert!(!s.contains("ttl = 3600"), "closed: no diff");
    a.key(ch('j'));
    assert_eq!(a.cursor, Some(1), "j walks into it, to the edit");
    a.key(ch(' '));
    let s = screen(&a, 160, 48);
    assert!(s.contains("ttl = 60;") && s.contains("ttl = 3600;"), "open: the diff, side by side when wide:\n{s}");
    a.key(ch(' '));
    assert!(!screen(&a, 160, 48).contains("ttl = 3600"));
}

/// A thought is one line (ADR-0221): "Thinking 2s" once the next step came, "Thinking…" while it's the newest, never a
/// pile of bare "thinking" lines.
#[test]
fn a_thought_is_one_line_and_only_the_newest_says_it_is_thinking_now() {
    let mut a = opened();
    let ev = |seq: i64, b: Value| row("event", &seq.to_string(), json!({ "seq": seq, "turn_id": "T2", "t": seq * 1000, "body": b }));
    let text = |a: &App| {
        let (lines, _) = draw::transcript(a, a.open.as_ref().unwrap(), 120);
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let t = a.open.as_mut().unwrap();
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "running" })),
        row("turn", "T2", json!({ "id": "T2", "idx": 1, "body": { "status": "running", "prompt": "Add dark mode" } })),
        ev(4, json!({ "kind": "thinking", "text": "Which file holds the tokens?" })),
        ev(6, json!({ "kind": "text", "text": "Reading the tokens." })),
        ev(7, json!({ "kind": "thinking" })),
    ]);
    let s = text(&a);
    assert_eq!(s.matches("Thinking…").count(), 1, "one, the newest:\n{s}");
    assert!(s.contains("Thinking 2s  ⋯"), "the earlier one, timed, opens to its words:\n{s}");
    assert!(!s.contains("Which file"), "closed");
    assert!(s.find("Reading the tokens.").unwrap() < s.find("Thinking…").unwrap(), "after the last phrase:\n{s}");
    let t = a.open.as_mut().unwrap();
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "running" })),
        row("turn", "T2", json!({ "id": "T2", "idx": 1, "body": { "status": "running", "prompt": "Add dark mode" } })),
        ev(4, json!({ "kind": "thinking" })),
        ev(6, json!({ "kind": "text", "text": "Done thinking it through." })),
    ]);
    assert!(!text(&a).contains("Thinking…"), "a phrase came after it:\n{}", text(&a));
}

/// `opened()` with its open ask replaced by `ask`.
fn asking(ask: &Value) -> App {
    let mut a = opened();
    a.focus = Zone::Task;
    a.open.as_mut().unwrap().snapshot(vec![row(
        "session",
        "t2",
        json!({ "id": "t2", "title": "Add dark mode", "state": "running", "body": { "ext": { "wisp.runtime": { "ask": ask.clone() } } } }),
    )]);
    a
}

fn answer(text: &str, ask: &str) -> Effect {
    Effect::Cmd { id: "runtime.answer".into(), args: json!({ "id": "t2", "text": text, "askId": ask }), then: Then::Answered }
}

/// An answer named no ask (`{id, text}`): a setup card can't be answered without one, and one for a question since
/// answered or replaced landed on the next. It names the open ask now, and a refusal says so without a retry.
#[test]
fn an_ask_is_answered_by_number_naming_the_ask() {
    let mut a = opened();
    a.focus = Zone::Task;
    assert!(screen(&a, 160, 48).contains("Use the system theme by default?"));
    assert_eq!(a.key(ch('2')), vec![answer("No, dark", "q1")]);
    let fx = a.done(Then::Answered, Err("That question was already answered or replaced: nothing was sent.".into()));
    assert!(fx.is_empty(), "never sent again");
    assert!(a.toasts.iter().any(|t| t.bad && t.text.contains("already answered or replaced")), "{:?}", a.toasts);
}

/// y a n answered any ask with allow / always / deny, a question's too ("Postgres or SQLite?" got "deny").
#[test]
fn y_a_n_answer_an_approval_with_its_own_words_and_never_a_question() {
    let mut a = asking(&json!({ "id": "q2", "question": "Which database?", "options": ["Postgres", "SQLite"] }));
    for c in ['y', 'a', 'n'] {
        let fx = a.key(ch(c));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Cmd { id, .. } if id == "runtime.answer")), "{c} on a question: {fx:?}");
    }
    let s = screen(&a, 160, 48);
    assert!(s.contains("1-9 choose") && !s.contains("y allow"), "{s}");
    let mut a = asking(&json!({ "id": "p1", "question": "Run npm test?", "options": ["Allow", "Always", "Deny"] }));
    assert!(screen(&a, 160, 48).contains("y allow"));
    assert_eq!(a.key(ch('y')), vec![answer("Allow", "p1")]);
    assert_eq!(a.key(ch('a')), vec![answer("Always", "p1")]);
    assert_eq!(a.key(ch('n')), vec![answer("Deny", "p1")]);
}

/// A question asked before a check-in, and one asked in it, keep their answers until someone replies.
#[test]
fn a_question_keeps_its_answers_when_a_check_in_comes() {
    let shown = |turns: &[(&str, bool)]| {
        let mut a = app();
        a.listed(&[]);
        let ask =
            json!([{ "type": "question", "question": "What next?", "options": [{ "label": "The loop", "reply": "Build the loop" }] }]);
        let mut rows = vec![row("session", "t1", json!({ "id": "t1", "title": "Fix the login", "state": "review", "cwd": "/w/api" }))];
        rows.extend(turns.iter().enumerate().map(|(i, (by, asks))| {
            let (blocks, id) = (if *asks { ask.clone() } else { json!([]) }, format!("T{i}"));
            let ext = if *by == "later" {
                json!({ "wisp.later": { "checkIn": { "by": "agent", "text": "Look at the checks" } } })
            } else {
                json!({})
            };
            let body = json!({ "status": "done", "by": by, "prompt": "Build the loop", "ext": ext, "presentation": { "blocks": blocks } });
            row("turn", &id, json!({ "id": id, "idx": i, "body": body }))
        }));
        a.open.as_mut().unwrap().snapshot(rows);
        a.focus = Zone::Task;
        let s = screen(&a, 160, 48);
        let sent = matches!(a.key(ch('1')).as_slice(), [Effect::Send { text, .. }] if text == "Build the loop");
        (s.contains("1 The loop"), s.contains("✓ The loop"), sent)
    };
    assert_eq!(shown(&[("user", true), ("wisp", false)]), (true, false, true), "checks ended");
    assert_eq!(shown(&[("user", false), ("later", true), ("later", false)]), (true, false, true), "asked in a check-in, then another");
    assert_eq!(shown(&[("user", true), ("wisp", false), ("user", false)]), (false, true, false), "you replied");
}

#[test]
fn a_follow_up_shows_at_once_and_a_refused_one_comes_back() {
    let mut a = opened();
    a.key(ch('i'));
    assert_eq!(a.focus, Zone::Composer);
    for c in "use tokens".chars() {
        a.key(ch(c));
    }
    let fx = a.key(key(KeyCode::Enter));
    let Some(Effect::Send { task, text, queue, local, .. }) = fx.first().cloned() else { panic!("{fx:?}") };
    assert_eq!((task.as_deref(), text.as_str(), queue), (Some("t2"), "use tokens", true), "queued: a turn runs");
    assert!(
        a.composer.is_empty() && screen(&a, 160, 48).contains("↑ sending  use tokens"),
        "the box clears and the follow-up shows at once"
    );
    a.done(Then::Sent(local), Err("the task is gone".into()));
    assert_eq!(a.composer.text(), "use tokens", "refused: the text is back");
    assert!(a.toasts.iter().any(|t| t.bad && t.text.contains("Not sent")));
}

#[test]
fn a_new_task_appears_at_once_and_the_real_one_replaces_it() {
    let mut a = opened();
    a.focus = Zone::List;
    a.key(ch('n'));
    for c in "write docs".chars() {
        a.key(ch(c));
    }
    let fx = a.key(key(KeyCode::Enter));
    let Some(Effect::Send { task: None, local, mode, .. }) = fx.first().cloned() else { panic!("{fx:?}") };
    assert_eq!(mode, Some(super::app::Mode::Auto), "a new task always says its mode");
    assert_eq!(a.sel.as_deref(), Some(local.as_str()), "selected at once");
    assert!(screen(&a, 160, 48).contains("write docs"));
    let fx = a.done(Then::Created(local.clone(), "write docs".into(), Vec::new()), Ok(json!({ "id": "t9", "title": "write docs" })));
    assert_eq!((a.sel.as_deref(), fx), (Some("t9"), vec![Effect::Watch(Some("t9".into()))]));
    assert!(!a.tasks.rows.contains_key(&local));
}

fn stop(id: &str) -> Effect {
    Effect::Cmd { id: "runtime.stop".into(), args: json!({ "id": id }), then: Then::Stopped(id.into()) }
}

/// Esc stopped a running task (in the task, and in an empty composer), as `s` did, at once: the key that goes back
/// ended the run. Esc only goes back now.
#[test]
fn shift_tab_cycles_the_mode_and_esc_only_goes_back() {
    let mut a = opened();
    a.key(key(KeyCode::BackTab));
    assert_eq!(a.mode, super::app::Mode::Plan);
    a.focus = Zone::Task;
    assert!(a.running());
    assert_eq!(a.key(key(KeyCode::Esc)), vec![], "a running task: no stop");
    assert_eq!((a.focus, &a.overlay), (Zone::List, &None), "back to the list");
    a.key(ch('i'));
    assert_eq!(a.focus, Zone::Composer);
    assert!(a.composer.is_empty());
    assert_eq!(a.key(key(KeyCode::Esc)), vec![], "an empty composer, a turn running: no stop");
    assert_eq!((a.focus, &a.overlay), (Zone::Task, &None), "it leaves the composer");
    assert_eq!(a.stopping, Vec::<String>::new());
}

/// `s` sent runtime.stop at once, a running task or not. It asks now, only a running task, and y sends one stop.
#[test]
fn s_asks_before_it_stops_a_running_task_and_only_a_running_one() {
    let mut a = opened();
    for zone in [Zone::List, Zone::Task] {
        a.focus = zone;
        assert_eq!(a.key(ch('s')), vec![]);
        let Some(Overlay::Confirm(q, cmd, args)) = a.overlay.clone() else { panic!("{:?}", a.overlay) };
        assert_eq!((q.as_str(), cmd.as_str(), args), ("Stop Add dark mode?", "runtime.stop", json!({ "id": "t2" })));
        assert!(screen(&a, 160, 48).contains("Stop Add dark mode?"));
        assert_eq!(a.key(key(KeyCode::Esc)), vec![], "Esc: no");
        assert_eq!(a.overlay, None);
        a.key(ch('s'));
        assert_eq!(a.key(ch('n')), vec![], "n: no");
    }
    a.key(ch('s'));
    assert_eq!(a.key(ch('y')), vec![stop("t2")], "y: one stop");
    assert!(screen(&a, 160, 48).contains("(stopping)"), "pending, on the row");
    assert_eq!(a.key(ch('s')), vec![]);
    assert_eq!(a.overlay, None, "one stop on its way at a time: nothing to ask");
    a.done(Then::Stopped("t2".into()), Ok(json!({})));
    a.key(ch('s'));
    assert_eq!(a.key(key(KeyCode::Enter)), vec![stop("t2")], "Enter: yes");
    // an idle task (review) and a finished one (done): nothing to stop, nothing asked
    a.focus = Zone::List;
    a.key(ch('k'));
    assert_eq!(a.sel.as_deref(), Some("t1"));
    assert_eq!(a.key(ch('s')), vec![]);
    assert_eq!(a.overlay, None, "t1: no stop to ask about");
    // Done, folded: its heading, Enter opens it, and its task is next
    a.key(ch('j'));
    a.key(ch('j'));
    assert_eq!((a.sel.as_deref(), a.head), (None, Some(super::model::Section::Done)));
    assert_eq!(a.key(ch('s')), vec![], "a heading: nothing to stop");
    a.key(key(KeyCode::Enter));
    a.key(ch('j'));
    assert_eq!(a.sel.as_deref(), Some("t0"));
    assert_eq!(a.key(ch('s')), vec![]);
    assert_eq!(a.overlay, None, "t0: no stop to ask about");
}

fn set_state(id: &str, state: &str, before: Value) -> Effect {
    Effect::Cmd { id: "runtime.setState".into(), args: json!({ "id": id, "state": state }), then: Then::StateSet(id.into(), before) }
}

/// `e` marks the selected task done (the GUI's `E`), from the list or the open task: the row moves to Done at once,
/// out of For later, and `e` again reopens it. A running task is refused with a word, nothing sent.
#[test]
fn e_marks_the_task_done_and_again_reopens_it() {
    let mut a = opened();
    a.tasks.rows.get_mut("t1").unwrap()["forLater"] = json!({ "at": NOW });
    let before = a.tasks.rows["t1"].clone();
    a.sel = Some("t1".into());
    for zone in [Zone::List, Zone::Task] {
        a.focus = zone;
        a.tasks.rows.insert("t1".into(), before.clone());
        assert_eq!(a.key(ch('e')), vec![set_state("t1", "done", before.clone())], "{zone:?}");
        assert_eq!(a.tasks.rows["t1"]["state"], "done", "at once");
        assert!(a.tasks.rows["t1"].get("forLater").is_none(), "out of For later");
        let done = a.tasks.rows["t1"].clone();
        assert_eq!(a.key(ch('e')), vec![set_state("t1", "review", done)], "again: reopen");
        assert_eq!(a.tasks.rows["t1"]["state"], "review");
    }
    a.sel = Some("t2".into());
    a.toasts.clear();
    assert_eq!(a.key(ch('e')), vec![], "a running task can't be marked done");
    assert_eq!(a.tasks.rows["t2"]["state"], "running");
    assert!(a.toasts.iter().any(|t| t.bad && t.text.contains("Still working")), "{:?}", a.toasts);
}

/// The server refused the mark: the row goes back as it was (For later included) and the toast says so.
#[test]
fn a_refused_mark_done_puts_the_row_back() {
    let mut a = opened();
    a.tasks.rows.get_mut("t1").unwrap()["forLater"] = json!({ "at": NOW });
    let before = a.tasks.rows["t1"].clone();
    a.sel = Some("t1".into());
    a.focus = Zone::List;
    let fx = a.key(ch('e'));
    let Some(Effect::Cmd { then, .. }) = fx.first().cloned() else { panic!("{fx:?}") };
    a.toasts.clear();
    a.done(then, Err("offline".into()));
    assert_eq!(a.tasks.rows["t1"], before);
    assert!(a.toasts.iter().any(|t| t.bad && t.text == "Not settled: offline"), "{:?}", a.toasts);
}

/// `text` in the composer (a `/` line, past the picker that typing it opens), then Enter.
fn said(a: &mut App, text: &str) -> Vec<Effect> {
    a.composer.set(text);
    a.key(key(KeyCode::Enter))
}

/// ADR-0202: typing `/sandbox …` in New task asks for a sandbox made ahead (`sandbox.warm`, its folder and the
/// destination the prompt names) on the first key, then at most every 30 s; nothing for a plain task.
#[test]
fn typing_slash_sandbox_on_new_task_warms_a_sandbox_at_most_every_30_s() {
    let mut a = opened();
    a.focus = Zone::List;
    a.key(ch('n'));
    a.composer.set("fix the flak");
    assert_eq!(a.key(ch('e')), [], "a plain task: nothing to warm");
    a.composer.set("/sandbox @aws-work fix the flak");
    let fx = a.key(ch('e'));
    let [Effect::Cmd { id, args, .. }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!(id, "sandbox.warm");
    assert_eq!(args["destination"], "aws-work");
    assert_eq!(args["cwd"].as_str(), Some(a.launch_cwd().as_str()), "where the launch will start");
    assert_eq!(a.key(ch('s')), [], "the next keys: not again");
    a.now += 30_000;
    assert_eq!(a.key(ch('!')).len(), 1, "30 s on: asked again, so the spare keeps");
}

/// `/sandbox @aws-work fix it` on New task starts a sandbox launch (wisp.sandbox reads the @destination); a bare one asks
/// for the task and sends nothing.
#[test]
fn slash_sandbox_on_new_task_starts_a_launch_with_its_destination() {
    let mut a = opened();
    a.focus = Zone::List;
    a.key(ch('n'));
    let fx = said(&mut a, "/sandbox @aws-work fix the flake");
    let [Effect::Cmd { id, args, .. }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!((id.as_str(), &args["prompt"]), ("sandbox.start", &json!("@aws-work fix the flake")));
    assert_eq!(args["cwd"].as_str(), Some(a.launch_cwd().as_str()), "where a new task would start");
    assert!(args["id"].as_str().unwrap().starts_with("tui-"));
    let again = said(&mut a, "/sandbox @aws-work fix the flake");
    let [Effect::Cmd { args: second, .. }] = again.as_slice() else { panic!() };
    assert_ne!(args["id"], second["id"], "each launch its own id: the same one is taken as a retried request");
    assert_eq!(said(&mut a, "/sandbox @aws-work"), []);
    // alone: where a sandbox runs, to pick (slash_sandbox_alone_picks_where_sandboxes_run)
    assert!(said(&mut a, "/sandbox").iter().any(|e| matches!(e, Effect::Cmd { id, .. } if id == "sandbox.info")));
}

/// /stop stopped at once too: it goes through the same question.
#[test]
fn slash_stop_asks_first() {
    let mut a = opened();
    a.key(ch('i'));
    assert_eq!(said(&mut a, "/stop"), vec![]);
    assert!(matches!(&a.overlay, Some(Overlay::Confirm(q, c, _)) if q == "Stop Add dark mode?" && c == "runtime.stop"), "{:?}", a.overlay);
    assert_eq!(a.key(ch('y')), vec![stop("t2")]);
}

/// /fork said nothing and stayed on the task: the fork opens, unless you've gone to another task since.
#[test]
fn slash_fork_opens_the_fork() {
    let mut a = opened();
    a.key(ch('i'));
    let fx = said(&mut a, "/fork");
    let [Effect::Cmd { id, then, .. }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!((id.as_str(), then), ("runtime.fork", &Then::Forked(Some("t2".into()))));
    assert_eq!(a.done(then.clone(), Ok(json!({ "id": "t9" }))), vec![Effect::Watch(Some("t9".into()))]);
    // it's t9 that's open now: another fork of t2 stays in the list
    assert_eq!(a.done(then.clone(), Ok(json!({ "id": "t10" }))), vec![]);
}

/// /rewind lists what you sent; the files stay unless the line that says what they'd lose is picked (ADR-0256).
#[test]
fn slash_rewind_asks_which_message_and_says_what_the_files_lose() {
    let mut a = opened();
    a.key(ch('i'));
    assert_eq!(said(&mut a, "/rewind"), vec![]);
    let Some(Overlay::Palette(p, _)) = &a.overlay else { panic!("{:?}", a.overlay) };
    assert_eq!(p.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["Add dark mode", "Make sessions last longer"]);
    let fx = a.key(key(KeyCode::Enter));
    let [Effect::Cmd { id, args, then }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!((id.as_str(), args), ("runtime.rewindPreview", &json!({ "id": "t2", "turnId": "T2" })));
    let look =
        json!({ "messages": 1, "agent": "Codex", "how": "native", "running": true, "files": { "files": ["a.rs", "b.rs"], "commits": 1 } });
    a.done(then.clone(), Ok(look));
    let Some(Overlay::Palette(p, _)) = &a.overlay else { panic!("{:?}", a.overlay) };
    assert_eq!(p.title, "Edit from here · 1 message out, Codex forgets it · stops it first");
    assert_eq!(p.items[1].label, "Put the files back too: loses changes to 2 files and 1 commit");
    let fx = a.key(key(KeyCode::Enter));
    let [Effect::Cmd { id, args, then }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!((id.as_str(), args), ("runtime.rewind", &json!({ "id": "t2", "turnId": "T2", "files": false, "stop": true })));
    a.done(then.clone(), Ok(json!({ "text": "Add dark mode", "attachments": [], "messages": 1 })));
    assert_eq!(a.composer.text(), "Add dark mode");
    let fx = said(&mut a, "/rewind undo");
    assert!(matches!(fx.as_slice(), [Effect::Cmd { id, .. }] if id == "runtime.rewindUndo"), "{fx:?}");
}

/// /btw sent `{id, text}`, which runtime.btw (`BtwArgs`: `question`) refused every time, and its answer went nowhere.
#[test]
fn btw_asks_with_question_on_the_open_task_and_shows_the_answer() {
    let mut a = opened();
    a.key(ch('i'));
    let fx = said(&mut a, "/btw what is X");
    let [Effect::Cmd { id, args, then }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!((id.as_str(), args, then), ("runtime.btw", &json!({ "id": "t2", "question": "what is X" }), &Then::Btw("t2".into())));
    assert!(args.get("text").is_none());
    // the entry it answers with is pending; the session's copy brings the answer
    a.done(Then::Btw("t2".into()), Ok(json!({ "id": "b1", "question": "what is X", "answer": "", "at": 1, "pending": true })));
    let s = screen(&a, 160, 48);
    assert!(s.contains("btw what is X") && s.contains("answering on the side"), "{s}");
    a.done(Then::Btw("t2".into()), Ok(json!({ "id": "b1", "question": "what is X", "answer": "X is the theme token.", "at": 1 })));
    let s = screen(&a, 160, 48);
    assert!(s.contains("X is the theme token.") && !s.contains("answering on the side"), "{s}");
    // empty, or no task to ask on: nothing sent, a toast says why
    a.key(ch('i'));
    assert_eq!(said(&mut a, "/btw"), vec![]);
    assert!(a.toasts.iter().any(|t| t.text == "/btw needs a question"));
    a.key(key(KeyCode::Esc));
    a.focus = Zone::List;
    a.key(ch('n'));
    assert_eq!(said(&mut a, "/btw what is X"), vec![], "the New task page has no task to ask");
    assert!(a.toasts.iter().any(|t| t.text == "Open a task to ask it on the side"));
}

/// The keys every handler matches, by where (kept by hand next to `list_key`, `task_key` and `composer_key`): each
/// has a row in KEYS, so `?` never leaves one out again (s, p, h, /, Ctrl-A were missing).
#[test]
fn every_handled_key_has_a_row_in_the_keymap() {
    use super::keys::{KEYS, Where};
    let handled: &[(Where, &[&str])] = &[
        (Where::List, &["j", "k", "↑", "↓", "Enter", "l", "→", "i", "n", "/", "s"]),
        (
            Where::Task,
            &[
                "1-9", "y", "a", "n", "i", "Enter", "j", "k", "o", "Space", "c", "d", "t", "p", "s", "Esc", "h", "←", "PgUp", "PgDn", "G",
                "Home", "End", "/",
            ],
        ),
        (Where::Composer, &["Enter", "Alt-Enter", "Ctrl-J", "Ctrl-A", "Ctrl-E", "Ctrl-S", "Alt-↑", "Alt-↓", "Esc", "@", "/", "↑"]),
    ];
    for (w, keys) in handled {
        for k in *keys {
            let row = KEYS.iter().any(|(at, ks, _)| (at == w || *at == Where::Everywhere) && ks.split_whitespace().any(|x| x == *k));
            assert!(row, "{k} ({}) has no row in KEYS", w.title());
        }
    }
}

#[test]
fn the_composer_opens_the_at_and_slash_pickers() {
    let mut a = opened();
    a.catalogue = vec![("goal.set".into(), "Set a goal".into())];
    a.cat = wisp_cli_core::verbs::Catalogue::new(vec![cmd("goal.set", "Set a goal", "{ id: SessionId, text: string, }")]);
    a.key(ch('i'));
    a.key(ch('/'));
    assert!(matches!(a.overlay, Some(Overlay::Palette(_, super::app::For::Slash))));
    a.key(ch('g'));
    a.key(ch(' '));
    a.key(key(KeyCode::Enter));
    assert_eq!(a.composer.text(), "/goal set ", "typed as the CLI types it (TRY-7)");
    a.composer.clear();
    let fx = a.key(ch('@'));
    assert!(
        fx.contains(&Effect::Files)
            && fx.contains(&Effect::Cmd { id: "crew.list".into(), args: json!({}), then: Then::Mentions("crew".into()) }),
        "{fx:?}"
    );
    a.done(Then::Mentions("file".into()), Ok(json!(["src/auth.ts"])));
    a.key(ch('f'));
    a.key(ch('i'));
    a.key(ch('x'));
    a.key(key(KeyCode::Enter));
    assert_eq!(a.composer.text(), "@[Fix the login](task:t1) ");
    // files come from `git ls-files`
    a.key(ch('@'));
    for c in "auth".chars() {
        a.key(ch(c));
    }
    a.key(key(KeyCode::Enter));
    assert_eq!(a.composer.text(), "@[Fix the login](task:t1) @src/auth.ts ");
}

#[test]
fn the_palette_goes_to_a_view_and_its_row_actions_run() {
    let mut a = opened();
    a.focus = Zone::List;
    a.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    for c in "crew".chars() {
        a.key(ch(c));
    }
    let fx = a.key(key(KeyCode::Enter));
    assert_eq!(fx, vec![Effect::Cmd { id: "crew.list".into(), args: json!({}), then: Then::View("crew".into()) }]);
    a.done(Then::View("crew".into()), Ok(json!([{ "id": "m1", "name": "Ada", "role": "reviewer", "running": 1, "jobs": 4 }])));
    let s = screen(&a, 160, 48);
    assert!(s.contains("Ada") && s.contains("reviewer") && s.contains("w wake"), "{s}");
    let fx = a.key(ch('w'));
    assert_eq!(fx, vec![Effect::Cmd { id: "crew.wake".into(), args: json!({ "id": "m1" }), then: Then::View("crew".into()) }]);
    a.key(key(KeyCode::Esc));
    assert_eq!(a.screen, None);
    // g then a letter goes straight there
    assert_eq!(a.key(ch('g')), vec![]);
    assert_eq!(a.key(ch('m')), vec![Effect::Cmd { id: "machines.list".into(), args: json!({}), then: Then::View("machines".into()) }]);
}

#[test]
fn the_mouse_picks_a_row_and_drags_a_border() {
    let mut a = opened();
    let mut t = Terminal::new(TestBackend::new(160, 48)).unwrap();
    t.draw(|f| a.hit = draw::draw(f, &a)).unwrap();
    let list = a.hit.list;
    let at = |col, row, kind| MouseEvent { kind, column: col, row, modifiers: KeyModifiers::NONE };
    let row = a.hit.rows.iter().find(|(_, id)| *id == "t1").map(|(y, _)| *y).unwrap();
    assert_eq!(a.hit.rows.values().filter(|id| *id == "t1").count(), 1, "a task is one line");
    let fx = a.mouse(at(list.x + 3, row, MouseEventKind::Down(MouseButton::Left)));
    assert_eq!((a.sel.as_deref(), fx), (Some("t1"), vec![Effect::Watch(Some("t1".into()))]));
    a.mouse(at(list.x + list.width, list.y + 2, MouseEventKind::Down(MouseButton::Left)));
    a.mouse(at(list.x + 50, list.y + 2, MouseEventKind::Drag(MouseButton::Left)));
    a.mouse(at(list.x + 50, list.y + 2, MouseEventKind::Up(MouseButton::Left)));
    assert_eq!((a.widths.0, a.dragging), (50, None), "the border follows the drag");
}

#[test]
fn the_help_is_the_keymap() {
    let mut a = opened();
    a.key(ch('?'));
    let s = screen(&a, 160, 64);
    for (_, k, _) in super::keys::KEYS.iter().take(10) {
        assert!(s.contains(k), "{k} in the help:\n{s}");
    }
    // the goto row is the registered views' letters, a plugin's (history's Blame, b) too
    let letters: Vec<String> = a.reg.views.iter().filter_map(|v| v.goto()).map(String::from).collect();
    assert!(letters.contains(&"b".to_owned()), "{letters:?}");
    let goto = s.lines().find(|l| l.contains("g then")).unwrap_or_default().to_owned();
    for c in &letters {
        assert!(goto.split_whitespace().any(|x| x == c), "{c} in the goto row: {goto}");
    }
    assert!(s.contains("back to the list") && s.contains("leave the composer") && s.contains("stop the running task (asks first)"), "{s}");
    assert!(!s.contains("interrupt"), "Esc doesn't interrupt any more:\n{s}");
    a.key(ch('x'));
    assert_eq!(a.overlay, None, "any key closes it");
    // at 100×30 it's taller than the screen: j scrolls to what's below, and it says how much is left
    a.key(ch('?'));
    let s = screen(&a, 100, 30);
    assert!(s.contains("more") && !s.contains("the row's action"), "{s}");
    for _ in 0..30 {
        a.key(ch('j'));
    }
    assert!(screen(&a, 100, 30).contains("the row's action"), "scrolled to the end");
    assert!(a.overlay.is_some(), "j scrolls, it doesn't close");
}

#[test]
fn one_zone_under_a_hundred_columns() {
    let mut a = opened();
    a.focus = Zone::List;
    let s = screen(&a, 80, 24);
    assert!(s.contains("Fix the login") && !s.contains("Sessions last an hour"), "the list alone:\n{s}");
    a.key(key(KeyCode::Enter));
    let s = screen(&a, 80, 24);
    assert!(!s.contains("Fix the login") && s.contains("Add dark mode"), "the task alone:\n{s}");
}

#[test]
fn goldens_at_80x24_and_160x48() {
    let mut a = opened();
    a.focus = Zone::Task;
    golden("task-80x24", &screen(&a, 80, 24));
    golden("task-160x48", &screen(&a, 160, 48));
    golden("home-80x24", &screen(&home(), 80, 24));
    golden("home-160x48", &screen(&home(), 160, 48));
    a.focus = Zone::List;
    golden("list-80x24", &screen(&a, 80, 24));
    a.side = Some(super::app::Side::Changes);
    golden("changes-160x48", &screen(&a, 160, 48));
    a.side = None;
    a.open_view("crew");
    a.done(Then::View("crew".into()), Ok(json!([{ "id": "m1", "name": "Ada", "role": "reviewer", "running": 1, "jobs": 4 }, { "id": "m2", "name": "Lin", "role": "docs", "running": 0, "jobs": 2, "machine": "box" }])));
    golden("crew-80x24", &screen(&a, 80, 24));
    golden("crew-160x48", &screen(&a, 160, 48));
    a.open_view("blame");
    a.overlay = None;
    a.views.entry("blame".into()).or_default().asked = Some("src/auth.ts".into());
    a.done(Then::View("blame".into()), Ok(blame_answer()));
    golden("blame-160x48", &screen(&a, 160, 48));
    a.screen = None;
    a.key(ch('?'));
    golden("help-160x48", &screen(&a, 160, 48));
    let t: &Transcript = a.open.as_ref().unwrap();
    assert_eq!(t.task, "t2");
}

/// The screen as styled HTML (each cell's colours and weight), for looking at it in a browser: the owner's
/// "visual check every round" (docs/v2-tui-design.md, "The look"). PNGs come from it outside the repo.
fn html(a: &App, w: u16, h: u16) -> String {
    use ratatui::style::{Color, Modifier};
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| {
        draw::draw(f, a);
    })
    .unwrap();
    let buf = t.backend().buffer().clone();
    let css = |c: Color, dflt: Color| -> String {
        match if c == Color::Reset { dflt } else { c } {
            Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
            // xterm's 256: the 16, the 6×6×6 cube, the grey ramp (what Terminal.app draws)
            Color::Indexed(i) => {
                let (r, g, b) = match i {
                    0..=15 => [
                        (0, 0, 0),
                        (205, 0, 0),
                        (0, 205, 0),
                        (205, 205, 0),
                        (0, 0, 238),
                        (205, 0, 205),
                        (0, 205, 205),
                        (229, 229, 229),
                        (127, 127, 127),
                        (255, 0, 0),
                        (0, 255, 0),
                        (255, 255, 0),
                        (92, 92, 255),
                        (255, 0, 255),
                        (0, 255, 255),
                        (255, 255, 255),
                    ][usize::from(i)],
                    16..=231 => {
                        let step = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
                        let n = i - 16;
                        (step(n / 36), step(n / 6 % 6), step(n % 6))
                    }
                    _ => {
                        let v = 8 + 10 * (i - 232);
                        (v, v, v)
                    }
                };
                format!("#{r:02x}{g:02x}{b:02x}")
            }
            other => format!("{other:?}").to_lowercase(),
        }
    };
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut out = format!(
        "<!doctype html><meta charset=utf-8><style>body{{margin:0;background:{bg}}}pre{{display:inline-block;margin:0;padding:12px;font:15px/1.25 'SF Mono',Menlo,monospace;background:{bg}}}span{{white-space:pre}}</style><pre>",
        bg = css(a.th.bg, a.th.bg)
    );
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let c = &buf[(x, y)];
            let (mut fg, mut bg) = (css(c.fg, a.th.ink), css(c.bg, a.th.bg));
            if c.modifier.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let weight = if c.modifier.contains(Modifier::BOLD) { "font-weight:700;" } else { "" };
            let italic = if c.modifier.contains(Modifier::ITALIC) { "font-style:italic;" } else { "" };
            let under = if c.modifier.contains(Modifier::UNDERLINED) { "text-decoration:underline;" } else { "" };
            let sym = if c.symbol().is_empty() { " " } else { c.symbol() };
            // a terminal draws half blocks edge to edge; a browser's font leaves a seam
            if let Some(way) = [("▄", "0deg"), ("▀", "180deg")].iter().find(|(x, _)| *x == sym).map(|x| x.1) {
                let _ = write!(out, "<span style=\"background:linear-gradient({way},{fg} 50%,{bg} 50%)\"> </span>");
                continue;
            }
            let _ = write!(out, "<span style=\"color:{fg};background:{bg};{weight}{italic}{under}\">{}</span>", esc(sym));
        }
        out.push('\n');
    }
    out.push_str("</pre>");
    out
}

/// `WISP_TUI_LOOK=<dir>`: every view at 100×30 and 160×45, dark and light, as HTML in that dir (nothing otherwise).
#[test]
fn every_view_renders_to_html_for_the_visual_check() {
    let Ok(dir) = std::env::var("WISP_TUI_LOOK") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for (th, mode) in
        [(Theme::DARK, "dark"), (Theme::LIGHT, "light"), (Theme::DARK.indexed(), "dark-256"), (Theme::LIGHT.indexed(), "light-256")]
    {
        for (w, h) in [(100u16, 30u16), (160, 45)] {
            let mut shots: Vec<(&str, App)> = Vec::new();
            let mut a = opened();
            a.focus = Zone::Task;
            shots.push(("task", a));
            let mut a = opened();
            a.focus = Zone::List;
            shots.push(("list", a));
            let mut a = opened();
            a.key(ch('i'));
            for c in "use the tokens".chars() {
                a.key(ch(c));
            }
            shots.push(("composer", a));
            let mut a = opened();
            a.focus = Zone::Task;
            a.key(ch('k'));
            a.key(ch('k'));
            a.key(ch(' '));
            a.side = Some(super::app::Side::Changes);
            shots.push(("changes", a));
            let mut a = opened();
            a.open_view("crew");
            a.done(Then::View("crew".into()), Ok(json!([{ "id": "m1", "name": "Ada", "role": "reviewer", "running": 1, "jobs": 4 }, { "id": "m2", "name": "Lin", "role": "docs", "running": 0, "jobs": 2, "machine": "box" }])));
            shots.push(("crew", a));
            let mut a = opened();
            a.key(ch('?'));
            shots.push(("help", a));
            let mut a = opened();
            a.open_view("blame");
            a.views.entry("blame".into()).or_default().asked = Some("src/auth.ts".into());
            a.overlay = None;
            a.done(Then::View("blame".into()), Ok(blame_answer()));
            a.key(ch('j'));
            a.key(ch('j'));
            shots.push(("blame", a));
            let mut a = opened();
            a.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
            shots.push(("palette", a));
            shots.push(("home", home()));
            let mut a = home();
            a.key(ch('n'));
            shots.push(("new", a));
            let mut a = opened();
            let q = json!({ "id": "q", "question": "Postgres or SQLite?", "options": ["Postgres", "SQLite"] });
            a.open.as_mut().unwrap().snapshot(vec![row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "waiting", "agent": "codex", "ext": { "wisp.runtime": { "ask": q } } }))]);
            a.focus = Zone::Task;
            shots.push(("ask", a));
            for (name, mut a) in shots {
                a.th = th;
                std::fs::write(format!("{dir}/{name}-{w}x{h}-{mode}.html"), html(&a, w, h)).unwrap();
            }
        }
    }
}

/// WCAG contrast of two colours (1 to 21).
fn contrast(a: ratatui::style::Color, b: ratatui::style::Color) -> f64 {
    let lum = |c: ratatui::style::Color| {
        let ratatui::style::Color::Rgb(r, g, b) = c else { return 0.0 };
        let ch = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.039_28 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The owner's "ghost text" (docs/v2-tui-design.md, "The look"): every glyph that's text, on every view, in both
/// themes, reads at 3:1 or better against its own background (rules and bars, which are decoration, aside).
#[test]
fn no_ghost_text_every_glyph_reads_against_its_background() {
    let of = |id: &str, side: &'static str| {
        super::themed::themed(id, &move |k| match k {
            "COLORTERM" => Some("truecolor".into()),
            "WISP_THEME" => Some(side.into()),
            _ => None,
        })
    };
    let picked = wisp_view::themes::THEMES.iter().flat_map(|t| [of(t.id, "dark"), of(t.id, "light")]);
    for th in [Theme::DARK, Theme::LIGHT].into_iter().chain(picked) {
        let mut views: Vec<App> = vec![home()];
        for focus in [Zone::List, Zone::Task] {
            let mut a = opened();
            a.focus = focus;
            views.push(a);
        }
        let mut a = opened();
        a.focus = Zone::Task;
        a.key(ch('k'));
        a.key(ch('k'));
        a.key(ch(' '));
        a.side = Some(super::app::Side::Changes);
        views.push(a);
        let mut a = opened();
        a.open_view("crew");
        a.done(Then::View("crew".into()), Ok(json!([{ "id": "m1", "name": "Ada", "role": "reviewer", "running": 1, "jobs": 4 }])));
        views.push(a);
        for mut a in views {
            a.th = th;
            let mut t = Terminal::new(TestBackend::new(160, 45)).unwrap();
            t.draw(|f| {
                draw::draw(f, &a);
            })
            .unwrap();
            let buf = t.backend().buffer().clone();
            for y in 0..buf.area.height {
                for x in 0..buf.area.width {
                    let c = &buf[(x, y)];
                    let sym = c.symbol();
                    let deco = sym.chars().all(|ch| ch == ' ' || ('\u{2500}'..='\u{259f}').contains(&ch));
                    if deco {
                        continue;
                    }
                    let fg = if c.fg == ratatui::style::Color::Reset { th.ink } else { c.fg };
                    let bg = if c.bg == ratatui::style::Color::Reset { th.bg } else { c.bg };
                    let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_owned()).collect();
                    assert!(
                        contrast(fg, bg) >= 3.0,
                        "{:?}: '{sym}' at {x},{y} reads at {:.1}:1 in {}",
                        th.mode,
                        contrast(fg, bg),
                        row.trim_end()
                    );
                }
            }
        }
    }
}

/// The owner's stray bright character ("toggl**e**"): a frame that draws less than the one before leaves nothing
/// of it behind. Two frames through one terminal (ratatui writes only the cells that changed), then the screen
/// is compared with a fresh draw of the second state.
#[test]
fn a_redraw_leaves_nothing_of_the_frame_before() {
    let mut a = opened();
    a.focus = Zone::Task;
    let mut t = Terminal::new(TestBackend::new(120, 34)).unwrap();
    t.draw(|f| {
        draw::draw(f, &a);
    })
    .unwrap();
    // the queue and the ask go, the side pane opens, the selection moves: most lines shrink or shift
    a.open.as_mut().unwrap().ops(vec![wisp_protocol::EntityOp {
        topic: wisp_protocol::Topic::parse("session:t2").unwrap(),
        e: "session".into(),
        id: "t2".into(),
        change: wisp_protocol::Change::Upsert { v: json!({ "id": "t2", "title": "Add dark mode", "state": "review", "cwd": "/w/api" }) },
    }]);
    a.side = Some(super::app::Side::Files);
    a.toast("Saved", false);
    t.draw(|f| {
        draw::draw(f, &a);
    })
    .unwrap();
    let mut fresh = Terminal::new(TestBackend::new(120, 34)).unwrap();
    fresh
        .draw(|f| {
            draw::draw(f, &a);
        })
        .unwrap();
    assert_eq!(t.backend().buffer(), fresh.backend().buffer(), "every cell of the second frame is the second frame's");
    let text: String = (0..34).map(|y| (0..120).map(|x| t.backend().buffer()[(x, y)].symbol().to_owned()).collect::<String>()).collect();
    assert!(!text.contains("toggle"), "the queue that went is gone");
}

fn blame_answer() -> Value {
    json!({ "target": "src/auth.ts", "kind": "file", "byLine": [
        { "n": 1, "text": "import { session } from './session';", "task": "01a1bc12ab34", "title": "Fix the login", "why": "Sessions expire too soon; make them last an hour.", "commit": "a8c8f27e01b2" },
        { "n": 2, "text": "export const ttl = 3600;", "task": "01a1bc12ab34", "title": "Fix the login", "why": "Sessions expire too soon; make them last an hour.", "commit": "a8c8f27e01b2" },
        { "n": 3, "text": "// tuned by hand", "task": null, "commit": "77aa01bb02cc" },
        { "n": 4, "text": "export function login() {}", "task": "02b2cd", "title": "Add dark mode", "why": "Dark mode everywhere", "commit": "c3d4e5f6a7b8" }
    ] })
}

/// The repo-history blame (a plugin's own `tui/` crate, wisp-history-tui): `g b` asks for a file, then shows each
/// line beside the task that wrote it; `A` asks for another.
#[test]
fn the_blame_view_asks_for_a_file_then_shows_the_why_gutter() {
    let mut a = opened();
    a.focus = Zone::List;
    assert_eq!(a.key(ch('g')), vec![]);
    assert_eq!(a.key(ch('b')), vec![], "nothing loads before the file is named");
    assert!(matches!(&a.overlay, Some(Overlay::Ask(v, label, _)) if v == "blame" && label == "File"));
    for c in "src/auth.ts".chars() {
        a.key(ch(c));
    }
    let fx = a.key(key(KeyCode::Enter));
    assert_eq!(
        fx,
        vec![Effect::Cmd {
            id: "history.blame".into(),
            args: json!({ "target": "src/auth.ts", "repo": "/w/api", "byLine": true }),
            then: Then::View("blame".into())
        }]
    );
    a.done(Then::View("blame".into()), Ok(blame_answer()));
    let s = screen(&a, 160, 45);
    assert!(s.contains("Fix the login") && s.contains("by hand") && s.contains("export const ttl = 3600;"), "{s}");
    assert!(s.contains("Sessions expire too soon"), "the selected line's task: what it was asked\n{s}");
    assert_eq!(s.matches("Fix the login").count(), 3, "the gutter names a run once (and the detail, and the sidebar, once)\n{s}");
    a.key(ch('A'));
    assert!(matches!(&a.overlay, Some(Overlay::Ask(_, _, t)) if t == "src/auth.ts"), "A asks again, with the last answer");
    a.key(key(KeyCode::Esc));
    assert_eq!(a.screen.as_deref(), Some("blame"), "Esc keeps the file shown");
}

/// The plugins' points are real: wisp.goal's own tui crate puts its input in the task header, and
/// wisp.history's adds a view, through the same registry the built-ins use.
#[test]
fn plugins_contribute_through_the_tui_points() {
    let a = opened();
    let s = screen(&a, 160, 45);
    assert!(s.contains("○ goal: judging · round 1"), "wisp-goal-tui's TaskHeader input\n{s}");
    assert!(a.reg.find("blame").is_some(), "wisp-history-tui's view");
    assert!(!a.reg.blocks.is_empty(), "the built-in term.block renderer");
}

/// `o` is Open in <harness> (v1's Take over, renamed 2026-11-10): the task goes to `wisp open`; Space opens a step.
#[test]
fn o_opens_the_task_in_its_harness_and_space_opens_a_step() {
    let mut a = opened();
    a.focus = Zone::Task;
    assert_eq!(a.key(ch('o')), vec![Effect::OpenIn("t2".into())]);
    a.key(ch('k'));
    a.key(ch(' '));
    assert!(a.open.as_ref().unwrap().expanded.contains(&a.cursor.unwrap()), "Space toggles the step");
    let mut b = opened();
    b.key(ch('?'));
    assert!(screen(&b, 160, 48).contains("open in its harness"), "the help says so");
}

/// A failed command's step: its label carries the whole output (`Exit code 1\ntotal 16…`); the step's line shows its
/// first line only, never the output run together (TRY-7).
#[test]
fn a_failed_steps_line_is_its_labels_first_line_not_its_output_run_together() {
    let mut a = opened();
    let t = a.open.as_mut().unwrap();
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "review", "cwd": "/w/api", "agent": "codex" })),
        row("turn", "T2", json!({ "id": "T2", "idx": 0, "body": { "status": "done", "prompt": "List the files" } })),
        row("event", "4", json!({ "seq": 4, "turn_id": "T2", "body": { "kind": "tool", "tool": "run", "callId": "c4", "label": "Exit code 1\ntotal 16\ndrwxr-xr-x  4 me wheel 128 .\n-rw-r--r--  1 me wheel 1458 hello.mjs" } })),
        row("event", "5", json!({ "seq": 5, "turn_id": "T2", "body": { "kind": "tool_error", "name": "Bash", "callId": "c4", "text": "ls: hello.mjs: denied" } })),
    ]);
    let sc = screen(&a, 120, 40);
    assert!(sc.contains("✗ Exit code 1"), "a failed call keeps a row of its own, marked failed, in a folded turn too:\n{sc}");
    // Worked counts what ran, not what failed: the failure is the row's own mark (QA r2)
    assert!(!sc.contains("1 failed"), "{sc}");
    assert!(sc.contains("Exit code 1"), "{sc}");
    assert!(!sc.contains("Exit code 1total"), "the output ran into the label:\n{sc}");
    assert!(!sc.contains("hello.mjs"), "the output belongs to the open step:\n{sc}");
}

/// A task in a wisp worktree reads as its project's, as in the app (TRY-7).
#[test]
fn a_worktree_task_reads_as_its_projects_not_its_folders() {
    assert_eq!(draw::project_label("/Users/me/.wisp/worktrees/wisp-01a1e9e05eb6"), "wisp");
    assert_eq!(draw::project_label("/Users/me/.wisp/worktrees/my-app-0123456789ab/"), "my-app");
    assert_eq!(draw::project_label("/h/.wisp/worktrees/wisp-01a1e9e05eb676c799c41712ad5656b7"), "wisp", "a task's whole id");
    assert_eq!(draw::project_label("/w/api"), "api");
    assert_eq!(draw::project_label("/w/build-2024"), "build-2024", "a folder that only looks like one stays itself");
    assert_eq!(draw::project_label("/w/worktrees/x-zzzzzzzzzzzz"), "x-zzzzzzzzzzzz");
}

fn cmd(id: &str, title: &str, args: &str) -> wisp_kernel::CommandInfo {
    wisp_kernel::CommandInfo {
        id: id.into(),
        plugin: "wisp.x".into(),
        title: Some(title.into()),
        read_only: false,
        permission: id.replace('.', ":"),
        args: Some(args.into()),
        ui_only: None,
    }
}

fn cat() -> wisp_cli_core::verbs::Catalogue {
    wisp_cli_core::verbs::Catalogue::new(vec![
        cmd("machines.add", "Add a machine", "{ \n/**\n * what to call it\n */\nname: string, address?: string, port?: number, }"),
        cmd("runtime.archive", "Archive or unarchive a task", "{ id: SessionId, archived?: boolean, }"),
        cmd("crew.create", "Add a crew member", "{ name?: string, paused?: boolean, }"),
    ])
}

/// TRY-7: commands read by their title with the words they're typed as, say how to use them while typed, and run
/// from `/machines add studio --address me@studio` as the CLI would (the open task fills a required id).
#[test]
fn commands_read_by_title_say_how_to_use_them_and_run_as_the_cli_types_them() {
    use super::commands::{items, parse, split, usage};
    let c = cat();
    let it = items(&c, false);
    assert_eq!(
        it.iter().map(|i| (i.label.as_str(), i.kind.as_str())).collect::<Vec<_>>(),
        [("Add a crew member", "crew create"), ("Add a machine", "machines add"), ("Archive or unarchive a task", "runtime archive")]
    );
    assert_eq!(usage(&c, "/machines add stu").unwrap(), "Add a machine: machines add <name> [--address] [--port]   <name> what to call it");
    assert_eq!(usage(&c, "/nothing here"), None);
    assert_eq!(
        parse(&c, "/machines add studio --address me@studio --port 22", None),
        Some(Ok(("machines.add".to_owned(), json!({ "name": "studio", "address": "me@studio", "port": 22 }))))
    );
    assert_eq!(parse(&c, "/runtime archive", Some("t2")), Some(Ok(("runtime.archive".to_owned(), json!({ "id": "t2" })))), "the open task");
    assert_eq!(
        parse(&c, "/runtime archive --no-archived", Some("t2")),
        Some(Ok(("runtime.archive".to_owned(), json!({ "id": "t2", "archived": false }))))
    );
    let no_task = parse(&c, "/runtime archive", None);
    assert!(matches!(&no_task, Some(Err(e)) if e.contains("needs a task")), "{no_task:?}");
    assert!(matches!(parse(&c, "/machines add --nope x", None), Some(Err(e)) if e.contains("--nope")));
    assert_eq!(parse(&c, "/fix the bug", None), None, "not a command: the line is a reply");
    assert_eq!(split("a \"b c\" 'd' e"), ["a", "b c", "d", "e"]);
}

#[test]
fn a_palette_opened_before_the_catalogue_came_gets_its_commands_and_slash_runs_a_verb() {
    let mut a = opened();
    a.overlay = None;
    let v = serde_json::to_value(vec![cmd("machines.add", "Add a machine", "{ name: string, }")]).unwrap();
    let _ = a.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    let _ = a.done(Then::Catalogue, Ok(v));
    let sc = screen(&a, 120, 40);
    assert!(sc.contains("Add a machine") && sc.contains("machines add"), "{sc}");
}

/// TRY-7: the crew view manages the crew: a new member (asked for a name, even with no crew yet), a job for the one
/// picked (asked for), check in, pause and resume, remove (confirmed).
#[test]
fn the_crew_view_adds_members_gives_jobs_pauses_and_removes() {
    let mut a = opened();
    a.open_view("crew");
    a.done(Then::View("crew".into()), Ok(json!([])));
    let typed = |a: &mut App, s: &str| {
        for c in s.chars() {
            a.key(ch(c));
        }
        a.key(key(KeyCode::Enter))
    };
    assert_eq!(a.key(ch('n')), vec![]);
    assert!(matches!(&a.overlay, Some(Overlay::AskAct(l, _, _, _)) if l == "New member's name"), "{:?}", a.overlay);
    assert!(screen(&a, 120, 30).contains("New member's name"));
    assert_eq!(
        typed(&mut a, "Ada"),
        vec![Effect::Cmd { id: "crew.create".into(), args: json!({ "name": "Ada" }), then: Then::View("crew".into()) }]
    );
    a.done(Then::View("crew".into()), Ok(json!([{ "id": "m1", "name": "Ada", "role": "", "running": 0, "jobs": 0 }])));
    a.key(ch('a'));
    assert_eq!(
        typed(&mut a, "review the PR"),
        vec![Effect::Cmd {
            id: "crew.assign".into(),
            args: json!({ "id": "m1", "prompt": "review the PR" }),
            then: Then::View("crew".into())
        }]
    );
    assert_eq!(
        a.key(ch('p')),
        vec![Effect::Cmd { id: "crew.update".into(), args: json!({ "id": "m1", "paused": true }), then: Then::View("crew".into()) }]
    );
    assert_eq!(
        a.key(ch('c')),
        vec![Effect::Cmd { id: "crew.checkin".into(), args: json!({ "id": "m1" }), then: Then::View("crew".into()) }]
    );
    assert_eq!(a.key(ch('x')), vec![], "remove asks first");
    assert!(matches!(&a.overlay, Some(Overlay::Confirm(q, c, _)) if q.contains("Ada") && c == "crew.remove"));
}

#[test]
fn crew_checkin_in_tui_opens_the_started_task_or_toasts_when_queued() {
    let mut a = opened();
    a.open_view("crew");
    a.done(Then::View("crew".into()), Ok(json!([{ "id": "m1", "name": "Ada", "role": "reviewer", "running": 0, "jobs": 1 }])));
    // queued: stays on crew, shows a toast, and refreshes the table
    let fx = a.done(Then::View("crew".into()), Ok(json!({ "queued": "q1", "position": 2 })));
    assert_eq!(a.screen.as_deref(), Some("crew"));
    assert!(a.toasts.iter().any(|t| !t.bad && t.text.contains("Queued (#2)")), "{:?}", a.toasts);
    assert_eq!(fx, vec![Effect::Cmd { id: "crew.list".into(), args: json!({}), then: Then::View("crew".into()) }]);
    // started: leaves the crew table and opens the check-in task
    let fx = a.done(Then::View("crew".into()), Ok(json!({ "session": { "id": "t-chk", "title": "Ada · Check-in" } })));
    assert_eq!(a.screen, None);
    assert_eq!(a.sel.as_deref(), Some("t-chk"));
    assert_eq!(a.focus, Zone::Task);
    assert_eq!(fx, vec![Effect::Watch(Some("t-chk".into()))]);
}

/// TRY-7: New task is a page (where, agent, mode, each with its key), not the last task under an empty box; Ctrl-A
/// steps the agent through Auto and the installed harnesses, and the new task starts on the one picked.
#[test]
fn new_task_is_a_page_and_ctrl_a_picks_its_agent() {
    let mut a = opened();
    let _ = a.done(Then::Agents, Ok(json!([{ "id": "claude", "name": "Claude Code", "available": true }, { "id": "copilot", "name": "Copilot", "available": false }, { "id": "codex", "name": "Codex", "available": true }])));
    a.focus = Zone::List;
    a.key(ch('n'));
    assert!(a.new_task);
    let sc = screen(&a, 140, 40);
    assert!(sc.contains("What should get done?") && sc.contains("Auto: wisp picks the agent") && sc.contains("Ctrl-A"), "{sc}");
    assert!(!sc.contains("Make sessions last longer"), "the last task's transcript isn't under it:\n{sc}");
    let ctrl_a = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL);
    a.key(ctrl_a);
    assert!(screen(&a, 140, 40).contains("Claude Code"));
    a.key(ctrl_a);
    assert_eq!(a.launch_agent, "codex", "Copilot isn't installed: skipped");
    a.key(ctrl_a);
    assert_eq!(a.launch_agent, "", "back to Auto");
    a.key(ctrl_a);
    for c in "fix it".chars() {
        a.key(ch(c));
    }
    let fx = a.key(key(KeyCode::Enter));
    assert!(fx.iter().any(|e| matches!(e, Effect::Send { task: None, agent: Some(x), .. } if x == "claude")), "{fx:?}");
}

/// ADR-0097: the task's header says how worn its thread is (nothing when Fine), and `t` opens the Thread pane with that
/// line and the Notes, as the GUI's Thread tab; `t` again closes it.
#[test]
fn the_thread_pane_shows_the_notes_and_the_header_how_worn_it_is() {
    use wisp_protocol::{Change, EntityOp, Topic};
    let mut a = opened();
    let fine = screen(&a, 160, 48);
    assert!(!fine.contains("Worn") && !fine.contains("Getting long"), "{fine}");
    let up = |e: &str, id: &str, v: Value| EntityOp {
        topic: Topic::parse("session:t2").unwrap(),
        e: e.into(),
        id: id.into(),
        change: Change::Upsert { v },
    };
    a.open.as_mut().unwrap().ops(vec![
        up("threads_notes", "t2|goal", json!({ "id": "t2|goal", "task_id": "t2", "section": "goal", "text": "Dark mode everywhere", "rev": 1, "by": "you" })),
        up("threads_notes", "t2|constraints", json!({ "id": "t2|constraints", "task_id": "t2", "section": "constraints", "text": "No new deps\nKeep tokens", "rev": 1, "by": "agent" })),
        up("threads_health", "t2", json!({ "id": "t2", "body": { "task": "t2", "level": "worn", "share": 0.85, "compactions": 3, "turns": 12, "reverted": 0, "reasons": [] } })),
    ]);
    a.focus = Zone::Task;
    let head = screen(&a, 160, 48);
    assert!(head.contains("Worn · context 85% full · 3 compactions"), "the header says it:\n{head}");
    a.key(ch('t'));
    assert_eq!(a.side, Some(super::app::Side::Thread));
    let s = screen(&a, 160, 48);
    assert!(s.contains("Thread") && s.contains("Goal") && s.contains("Dark mode everywhere"), "{s}");
    assert!(s.contains("- No new deps") && s.contains("- Keep tokens"), "{s}");
    a.key(ch('t'));
    assert_eq!(a.side, None);
}

/// A TUI new task skipped `scripted::in_project`: from a git repo it edited the checkout in place, filed under no
/// project. It now goes out as `wisp "task"` from the same folder does; a follow-up as it was.
#[test]
fn a_new_task_from_a_git_repo_gets_its_own_worktree_and_a_follow_up_none() {
    let root = std::env::temp_dir().join(format!("wisp-tui-launch-{}", std::process::id()));
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let cwd = root.display().to_string();
    let sent = |task: Option<String>, mode| {
        let (id, mut args, _) = super::send_cmd(task, "fix it", &[], Some(mode), false, "local-1".into(), &cwd);
        if super::launches(&id) {
            crate::scripted::file_in(&mut args, &json!([]));
        }
        args
    };
    assert_eq!(sent(None, super::app::Mode::Edits)["worktree"], json!(true));
    assert_eq!(sent(None, super::app::Mode::Plan)["worktree"], json!(false), "plan mode writes nothing");
    assert!(sent(Some("t1".into()), super::app::Mode::Edits).get("worktree").is_none(), "a follow-up stays as it is");
    // a project's own spelling of the folder, and an explicit worktree kept
    let projects = json!([{ "spec": { "path": "/var/p" } }]);
    let mut a = json!({ "prompt": "x", "cwd": "/private/var/p/src", "worktree": false });
    crate::scripted::file_in(&mut a, &projects);
    assert_eq!((a["cwd"].as_str(), a["worktree"].as_bool()), (Some("/var/p/src"), Some(false)));
    let _ = std::fs::remove_dir_all(&root);
}

// `wisp tui </dev/null >out` panicked in ratatui::init: without a terminal it says what works there and exits 2
#[test]
fn no_terminal_is_a_usage_line_never_a_panic() {
    for (stdin, stdout) in [(false, true), (true, false), (false, false)] {
        let e = super::terminal_guard(stdin, stdout).unwrap_err();
        assert_eq!(e.to_string(), "wisp tui needs a terminal: try wisp ls --watch or wisp attach <id>");
        assert_eq!(e.exit_code(), crate::cli::USAGE_EXIT);
    }
    assert!(super::terminal_guard(true, true).is_ok());
}

fn typed(a: &mut App, text: &str) -> Vec<Effect> {
    for c in text.chars() {
        a.key(ch(c));
    }
    a.key(key(KeyCode::Enter))
}

/// A reply sent the bar's mode (Auto by default) to every task: a plan-capped task (a channel's) read it as the user
/// lifting its cap. The bar now shows the open task's own mode, and a reply carries a mode only once the user picked
/// one with Shift-Tab, warned when that lifts the cap.
#[test]
fn a_reply_keeps_the_open_tasks_mode_unless_the_user_picks_one() {
    use super::app::Mode;
    let mut a = app();
    a.tasks.rows.insert(
        "tp".into(),
        json!({ "id": "tp", "title": "From Slack", "state": "running", "mode": "plan", "capped": "plan", "cwd": "/w/api", "updated_at": NOW }),
    );
    // its project leads the sidebar, and nothing else is in it
    a.tasks.rows.remove("t1");
    a.listed(&[]);
    assert_eq!((a.sel.as_deref(), a.mode), (Some("tp"), Mode::Plan), "the bar shows the selected task's mode");
    assert!(screen(&a, 160, 48).contains("   Plan ") && screen(&a, 160, 48).contains("capped at plan"));
    // its session row says otherwise later: the bar follows, the user having picked nothing
    a.open.as_mut().unwrap().snapshot(vec![row("session", "tp", json!({ "id": "tp", "mode": "edits" }))]);
    a.task_mode_came();
    assert_eq!(a.mode, Mode::Edits);
    a.open.as_mut().unwrap().snapshot(vec![row("session", "tp", json!({ "id": "tp", "mode": "plan" }))]);
    a.task_mode_came();
    a.key(ch('i'));
    let fx = typed(&mut a, "go on");
    let Some(Effect::Send { task, text, attachments, mode, queue, local, .. }) = fx.first().cloned() else { panic!("{fx:?}") };
    assert_eq!(mode, None, "no mode picked: none sent");
    let (id, args, _) = super::send_cmd(task.clone(), &text, &attachments, mode, queue, local, "/w/api");
    assert_eq!(id, "runtime.followUp");
    assert!(args.get("mode").is_none(), "the task keeps its mode and its cap: {args}");
    // Shift-Tab picks one: above the cap, a toast says sending lifts it, and the reply carries it
    a.key(key(KeyCode::BackTab));
    assert_eq!(a.mode, Mode::Edits);
    assert!(a.toasts.iter().any(|t| t.text.contains("lifts this task's plan cap")), "{:?}", a.toasts);
    let fx = typed(&mut a, "now edit");
    let Some(Effect::Send { task, text, attachments, mode, queue, local, .. }) = fx.first().cloned() else { panic!("{fx:?}") };
    assert_eq!(mode, Some(Mode::Edits));
    let (_, args, _) = super::send_cmd(task, &text, &attachments, mode, queue, local, "/w/api");
    assert_eq!(args["mode"], "edits");
    // another task opened: picked afresh from its row, nothing carried over
    a.focus = Zone::List;
    a.key(ch('j'));
    assert_eq!((a.sel.as_deref(), a.mode, a.mode_touched), (Some("t2"), Mode::Auto, false));
}

/// A new task that didn't start (wisp down) jumped to another task, its prompt gone, with reqwest's words in the
/// toast. The prompt now comes back to New task, said plainly.
#[test]
fn a_new_task_that_did_not_start_puts_its_prompt_back() {
    let mut a = opened();
    a.focus = Zone::List;
    a.key(ch('n'));
    let fx = typed(&mut a, "write docs");
    let Some(Effect::Send { task: None, text, attachments, local, mode, .. }) = fx.first().cloned() else { panic!("{fx:?}") };
    let (_, _, then) = super::send_cmd(None, &text, &attachments, mode, false, local.clone(), "/w/api");
    assert_eq!(then, Then::Created(local.clone(), "write docs".into(), Vec::new()));
    let err = "wisp at http://127.0.0.1:4477: error sending request for url (http://127.0.0.1:4477/api/cmd/runtime.create)";
    a.done(then, Err(err.into()));
    assert_eq!((a.composer.text().as_str(), a.new_task, a.focus), ("write docs", true, Zone::Composer));
    assert_eq!(a.sel, None, "no other task selected");
    assert!(!a.tasks.rows.contains_key(&local));
    let toast = a.toasts.last().unwrap();
    assert!(toast.text.contains("isn't answering") && !toast.text.contains("error sending request"), "{}", toast.text);
    // the list coming back doesn't take the box away
    a.listed(&[]);
    assert_eq!((a.composer.text().as_str(), a.sel.as_ref()), ("write docs", None));
}

/// `/` in the list: ↓ (Ctrl-N) and ↑ move between the matches and Enter opens the highlighted one; Enter with no
/// match did open nothing and left the list, and the list said "No tasks yet".
#[test]
fn list_search_moves_between_matches_and_enter_with_none_does_nothing() {
    let mut a = app();
    a.listed(&[]);
    a.key(ch('/'));
    a.key(ch('o'));
    assert_eq!(a.order(), vec!["t1", "t2", "t0"], "three match, Done opened to show its match, no headings to stop on");
    a.key(key(KeyCode::Down));
    a.key(key(KeyCode::Enter));
    assert_eq!((a.sel.as_deref(), a.focus, a.search.as_ref()), (Some("t2"), Zone::Task, None), "the second match");
    let mut b = app();
    b.listed(&[]);
    b.key(ch('/'));
    b.key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
    b.key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
    b.key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert_eq!(b.sel.as_deref(), Some("t2"), "Ctrl-N Ctrl-N Ctrl-P");
    b.key(ch('z'));
    b.key(ch('z'));
    assert_eq!(b.key(key(KeyCode::Enter)), Vec::new());
    assert_eq!((b.sel.as_deref(), b.focus), (Some("t2"), Zone::List), "nothing matched: nothing changed");
    let s = screen(&b, 160, 48);
    assert!(s.contains("No task matches \"zz\"") && !s.contains("No tasks yet"), "{s}");
}

/// `o` ran `wisp open` on whichever wisp `server.json` named, not the TUI's, and a failure flashed past.
#[test]
fn open_in_goes_to_the_tuis_own_wisp_and_a_failure_says_so() {
    assert_eq!(super::open_args("t2", Some(4800), Some("laptop")), ["--port", "4800", "--on", "laptop", "open", "t2"]);
    assert_eq!(super::open_args("t2", None, None), ["open", "t2"]);
    assert_eq!(crate::client::Client::new(4801).port(), Some(4801));
    let mut a = opened();
    a.opened_in("t2", Ok(()));
    assert_eq!(a.toasts, Vec::new());
    a.opened_in("t2", Err("exit 1".into()));
    assert!(a.toasts.iter().any(|t| t.bad && t.text == "Couldn't open in codex (exit 1)"), "{:?}", a.toasts);
}

/// `$EDITOR` that didn't save (missing, non-zero exit) left no word; the box stays as it was, and a toast says why.
#[test]
fn an_editor_that_did_not_save_leaves_the_box_and_says_so() {
    let mut a = opened();
    a.key(ch('i'));
    for c in "draft".chars() {
        a.key(ch(c));
    }
    a.edited(Err("exit 1".into()));
    assert_eq!(a.composer.text(), "draft");
    assert!(a.toasts.iter().any(|t| t.bad && t.text == "Editor didn't save (exit 1)"));
    a.edited(Ok("draft, edited\n".into()));
    assert_eq!(a.composer.text(), "draft, edited");
}

/// The editor's file was `wisp-tui-<pid>.md` in the shared temp dir, readable by anyone and written through any
/// link left at that name. It is now made new (`O_EXCL`), 0600, under a random name.
#[cfg(unix)]
#[test]
fn the_editors_file_is_private_and_new() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("wisp-tui-ed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = super::editor_file(&dir, "a secret").unwrap();
    let q = super::editor_file(&dir, "another").unwrap();
    assert_ne!(p, q, "a name no one can guess, never reused");
    assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "a secret");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A command picked in the palette replaced the draft (its pastes and images too); and with no task, `i` did nothing
/// though the empty list's hint is about starting one.
#[test]
fn a_palette_command_keeps_the_draft_and_i_with_no_task_starts_one() {
    use super::palette::{Item, Palette, Pick};
    let mut a = opened();
    a.key(ch('i'));
    for c in "hello".chars() {
        a.key(ch(c));
    }
    a.composer.attachments.push("/tmp/shot.png".into());
    let it = Item { label: "goal set".into(), kind: "goal set".into(), pick: Pick::Command("goal set".into()) };
    a.overlay = Some(Overlay::Palette(Palette::new("Go to", vec![it]), super::app::For::Everything));
    a.key(key(KeyCode::Enter));
    assert_eq!(a.composer.text(), "/goal set hello");
    assert_eq!(a.composer.attachments, vec!["/tmp/shot.png".to_owned()]);
    let mut b = App::new(super::views::registry(), Theme::DARK, "/w/api");
    b.listed(&[]);
    b.key(ch('i'));
    b.key(ch('h'));
    b.key(ch('i'));
    assert_eq!((b.focus, b.new_task, b.composer.text().as_str()), (Zone::Composer, true, "hi"));
}

/// The screen, drawn the way the run loop draws it: what went where (`hit`) kept for the keys and the mouse after it.
fn drawn(a: &mut App, w: u16, h: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| a.hit = draw::draw(f, a)).unwrap();
    let buf = t.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_owned()).collect::<String>().trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Steps landing on the open task (seq, turn, step), as its topic sends them.
fn add_steps(a: &mut App, steps: &[(i64, &str, Value)]) {
    use wisp_protocol::{Change, EntityOp, Topic};
    let ops = steps
        .iter()
        .map(|(seq, turn, body)| EntityOp {
            topic: Topic::parse("session:t2").unwrap(),
            e: "event".into(),
            id: seq.to_string(),
            change: Change::Upsert { v: json!({ "seq": seq, "turn_id": turn, "body": body }) },
        })
        .collect();
    a.open.as_mut().unwrap().ops(ops);
}

/// `opened()` with these steps added to its finished turn (T1).
fn with_steps(steps: &[(i64, Value)]) -> App {
    let mut a = opened();
    let steps: Vec<(i64, &str, Value)> = steps.iter().map(|(seq, b)| (*seq, "T1", b.clone())).collect();
    add_steps(&mut a, &steps);
    a
}

fn big_diff() -> String {
    let rows: String = (1..=200).fold(String::new(), |mut s, i| {
        let _ = writeln!(s, "+row-{i:04}");
        s
    });
    format!("--- a/src/big.rs\n+++ b/src/big.rs\n@@ -0,0 +1,200 @@\n{rows}")
}

fn shell_out(n: usize) -> String {
    (1..=n).map(|i| format!("out-{i:03}")).collect::<Vec<_>>().join("\n")
}

/// The side pane had no scroll: j k `PgUp` `PgDn` moved the transcript beside it, so a long diff showed its first screen
/// only. With the pane focused they scroll the pane, and the transcript stays where it is.
#[test]
fn a_focused_side_pane_scrolls_and_the_transcript_stays() {
    let mut a =
        with_steps(&[(10, json!({ "kind": "tool", "tool": "edit", "label": "Edit", "file": "/w/api/src/big.rs", "detail": big_diff() }))]);
    a.side = Some(super::app::Side::Changes);
    a.focus = Zone::Side;
    let first = drawn(&mut a, 160, 48);
    assert!(first.contains("row-0001") && !first.contains("row-0090"), "{first}");
    assert!(first.contains("more · G ends"), "a pane with more below says so:\n{first}");
    a.key(key(KeyCode::PageDown));
    drawn(&mut a, 160, 48);
    a.key(key(KeyCode::PageDown));
    let s = drawn(&mut a, 160, 48);
    assert!(s.contains("row-0090") && !s.contains("row-0001"), "two pages down:\n{s}");
    assert_eq!((a.scroll, a.cursor), (0, None), "the transcript and its cursor didn't move");
}

/// The Terminal counts from its end: 0 shows the newest output and follows it; k and `PgUp` go back, with the pill.
#[test]
fn the_terminal_follows_its_tail_and_scrolls_back() {
    let mut a =
        with_steps(&[(10, json!({ "kind": "tool", "tool": "bash", "label": "npm test", "callId": "c1", "output": shell_out(300) }))]);
    a.side = Some(super::app::Side::Terminal);
    a.focus = Zone::Side;
    let s = drawn(&mut a, 160, 48);
    assert!(s.contains("out-300") && !s.contains("G follows"), "the newest line, following:\n{s}");
    a.key(ch('k'));
    let s = drawn(&mut a, 160, 48);
    assert!(!s.contains("out-300") && s.contains("out-299") && s.contains("↓ 1 more · G follows"), "{s}");
    a.key(key(KeyCode::PageUp));
    let s = drawn(&mut a, 160, 48);
    assert!(!s.contains("out-299") && s.contains("out-250") && s.contains("G follows"), "{s}");
    a.key(ch('G'));
    assert!(drawn(&mut a, 160, 48).contains("out-300"), "G follows again");
}

/// The wheel over the side pane scrolled the transcript (or nothing): now it scrolls the pane.
#[test]
fn the_wheel_over_the_side_pane_scrolls_it() {
    let mut a =
        with_steps(&[(10, json!({ "kind": "tool", "tool": "edit", "label": "Edit", "file": "/w/api/src/big.rs", "detail": big_diff() }))]);
    a.side = Some(super::app::Side::Changes);
    drawn(&mut a, 160, 48);
    let r = a.hit.side;
    a.mouse(MouseEvent { kind: MouseEventKind::ScrollDown, column: r.x + 4, row: r.y + 10, modifiers: KeyModifiers::NONE });
    assert_eq!((a.side_scroll, a.scroll), (3, 0));
    a.mouse(MouseEvent { kind: MouseEventKind::ScrollUp, column: r.x + 4, row: r.y + 10, modifiers: KeyModifiers::NONE });
    assert_eq!((a.side_scroll, a.scroll), (0, 0));
}

/// `PgUp` past the top kept counting, so as many `PgDn`s went by before the pane moved: it stops at the top.
#[test]
fn page_up_past_the_top_leaves_no_dead_zone() {
    let mut a = with_steps(&[(10, json!({ "kind": "tool", "tool": "bash", "label": "npm test", "output": shell_out(300) }))]);
    a.side = Some(super::app::Side::Terminal);
    a.focus = Zone::Side;
    drawn(&mut a, 160, 48);
    for _ in 0..50 {
        a.key(key(KeyCode::PageUp));
    }
    let top = drawn(&mut a, 160, 48);
    assert!(top.contains("out-001"), "{top}");
    a.key(key(KeyCode::PageDown));
    let s = drawn(&mut a, 160, 48);
    assert!(!s.contains("out-001") && s != top, "one PgDn moves it at once:\n{s}");
}

/// Under 100 columns the side pane never showed: d opened it where nothing drew it, and Tab put the focus there.
#[test]
fn under_a_hundred_columns_a_side_pane_takes_the_tasks_place() {
    let mut a = opened();
    a.side = Some(super::app::Side::Changes);
    a.focus = Zone::Side;
    let s = drawn(&mut a, 80, 24);
    assert!(s.contains("Changes") && s.contains("ttl = 3600"), "the pane at the full width:\n{s}");
    let mut a = opened();
    a.focus = Zone::Task;
    drawn(&mut a, 80, 24);
    a.key(ch('d'));
    assert_eq!((a.side, a.focus), (Some(super::app::Side::Changes), Zone::Side), "d opens it and goes there");
    assert!(drawn(&mut a, 80, 24).contains("ttl = 3600"));
    let w = a.widths;
    a.key(ch(']'));
    assert_eq!(a.widths, w, "no width to change one zone at a time");
    a.key(key(KeyCode::Esc));
    assert_eq!(a.focus, Zone::Task);
    let s = drawn(&mut a, 80, 24);
    assert!(s.contains("Reading the theme tokens first."), "back to the transcript:\n{s}");
    a.key(key(KeyCode::Tab));
    assert_eq!(a.focus, Zone::Side, "Tab goes to the open pane");
    a.key(key(KeyCode::Tab));
    assert_eq!(a.focus, Zone::Task, "and back to the task it stands in for");
}

/// d (or t) closing the pane left the focus on it, where no key did what it said.
#[test]
fn closing_the_side_pane_gives_the_focus_to_the_task_and_tab_skips_it() {
    let mut a = opened();
    a.side = Some(super::app::Side::Changes);
    a.focus = Zone::Side;
    a.key(ch('d'));
    assert_eq!((a.side, a.focus), (None, Zone::Task));
    a.key(key(KeyCode::Tab));
    assert_eq!(a.focus, Zone::List, "no pane open: Tab skips it");
}

/// The Terminal showed every call's `tool_output`: a file a Read returned read as if a command had printed it.
#[test]
fn the_terminal_shows_shell_commands_and_their_own_output_only() {
    let mut a = with_steps(&[
        (10, json!({ "kind": "tool", "tool": "read", "label": "Read src/secret.ts", "callId": "c1" })),
        (11, json!({ "kind": "tool_output", "callId": "c1", "text": "SECRET-FILE-LINE" })),
        // the output before its command: it still goes under it
        (12, json!({ "kind": "tool_output", "callId": "c2", "text": "npm ok" })),
        (13, json!({ "kind": "tool", "tool": "bash", "label": "npm test", "callId": "c2" })),
    ]);
    a.side = Some(super::app::Side::Terminal);
    a.focus = Zone::Side;
    let s = drawn(&mut a, 160, 48);
    let (cmd, out) = (s.find("$ npm test").unwrap(), s.find("npm ok").unwrap());
    assert!(cmd < out, "the output under its command:\n{s}");
    assert!(!s.contains("SECRET-FILE-LINE"), "a Read's output isn't the terminal's:\n{s}");
}

/// `/` in the side pane opened a search nothing typed into: d closed the pane, s asked to stop the task.
#[test]
fn slash_in_the_side_pane_searches_and_typing_runs_no_command() {
    let mut a = opened();
    a.side = Some(super::app::Side::Changes);
    a.focus = Zone::Side;
    a.key(ch('/'));
    a.key(ch('d'));
    a.key(ch('s'));
    assert_eq!(a.side, Some(super::app::Side::Changes), "the pane is still open");
    assert!(a.overlay.is_none(), "no stop asked");
    assert_eq!((a.search.as_deref(), a.focus), (Some("ds"), Zone::Task));
}

/// The transcript search only marked what matched: following the end, a match near the top stayed off screen. Ctrl-N
/// (↓, Enter) scrolls to it and the line says which of how many.
#[test]
fn transcript_search_jumps_to_a_match_off_screen() {
    let items: String = (1..=300).fold(String::new(), |mut s, i| {
        let _ = writeln!(s, "- filler {i}");
        s
    });
    let mut a = opened();
    add_steps(
        &mut a,
        // the running turn's prose (a finished turn folds its commentary into its Worked line)
        &[(10, "T2", json!({ "kind": "text", "text": "NEEDLE here" })), (11, "T2", json!({ "kind": "text", "text": items }))],
    );
    a.focus = Zone::Task;
    assert!(!drawn(&mut a, 160, 48).contains("NEEDLE"), "following the end");
    a.key(ch('/'));
    for c in "needle".chars() {
        a.key(ch(c));
    }
    let s = drawn(&mut a, 160, 48);
    assert!(s.contains("/needle") && s.contains("1 match") && !s.contains("NEEDLE"), "{s}");
    a.key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
    let s = drawn(&mut a, 160, 48);
    assert!(s.contains("NEEDLE here") && s.contains("1/1"), "scrolled to it:\n{s}");
    a.key(key(KeyCode::Esc));
    assert_eq!(a.search, None);
}

/// An open step showed 40 lines of its output and nothing after: it now says how much more and Enter shows it all.
#[test]
fn a_long_output_says_it_is_cut_and_enter_shows_all_of_it() {
    let out: String = (1..=300).map(|i| format!("o-{i:03}")).collect::<Vec<_>>().join("\n");
    let mut a = with_steps(&[(10, json!({ "kind": "tool", "tool": "bash", "label": "npm test", "output": out }))]);
    a.focus = Zone::Task;
    a.cursor = Some(10);
    a.key(ch(' '));
    let text = |a: &App| -> String {
        let (lines, _) = draw::transcript(a, a.open.as_ref().unwrap(), 140);
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let t = text(&a);
    assert!(t.contains("o-040") && !t.contains("o-041") && t.contains("… 260 more lines · Enter shows all"), "{t}");
    assert!(a.key(key(KeyCode::Enter)).is_empty() && a.focus == Zone::Task, "Enter shows all, it doesn't write");
    let t = text(&a);
    assert!(t.contains("o-300") && !t.contains("more lines"), "{t}");
    a.key(ch(' '));
    a.key(ch(' '));
    assert!(!text(&a).contains("o-041"), "closed and opened again, it's cut again");
}

/// ADR-0184: a message another task sent reads "Message from <that task>" over its prompt and on its queue line; a
/// sender that is gone reads as its short id.
#[test]
fn a_message_from_another_task_names_its_sender_on_the_turn_and_the_queue_adr_0184() {
    let mut a = app();
    let _ = a.listed(&[]);
    let _ = a.key(ch('j'));
    let t = a.open.as_mut().unwrap();
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "running", "cwd": "/w/api", "agent": "codex", "body": { "queue": [{ "id": "u1", "text": "and the toggle", "at": 1, "by": "task:01gone99zz" }] } })),
        row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "running", "prompt": "build 214 is up", "by": "task:t1" } })),
    ]);
    let s = screen(&a, 120, 30);
    assert!(s.contains("Message from Fix the login"), "{s}");
    assert!(s.contains("1 queued  Message from 01gone99  and the toggle"), "{s}");
}

/// Several queued follow-ups take one line, which says how many more; Alt-Q shows them, and moving one does too.
#[test]
fn queued_follow_ups_take_one_line_until_asked_for() {
    let mut a = app();
    let _ = a.listed(&[]);
    let _ = a.key(ch('j'));
    let queue =
        |n: usize| (1..=n).map(|i| json!({ "id": format!("u{i}"), "text": format!("job number {i}"), "at": i })).collect::<Vec<_>>();
    let fill = |a: &mut App, n: usize| {
        a.open.as_mut().unwrap().snapshot(vec![
            row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "running", "cwd": "/w/api", "agent": "codex", "body": { "queue": queue(n) } })),
            row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "running", "prompt": "go" } })),
        ]);
    };
    fill(&mut a, 3);
    a.focus = Zone::Composer;
    let s = screen(&a, 120, 40);
    assert!(s.contains("job number 1  2 more") && !s.contains("job number 2"), "{s}");
    a.key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::ALT));
    let s = screen(&a, 120, 40);
    assert!(s.contains("job number 2") && s.contains("job number 3") && !s.contains("2 more"), "{s}");
    a.key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::ALT));
    assert!(!screen(&a, 120, 40).contains("job number 2"), "folded again");
    a.key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
    assert!(screen(&a, 120, 40).contains("job number 3"), "what moves is in sight");
    // a long one: the first, the last ones and how many are between, and the keys still show
    fill(&mut a, 12);
    let s = screen(&a, 120, 40);
    assert!(s.contains("job number 1  6 more") && s.contains("job number 12") && s.contains("only the first"), "{s}");
}

/// The sidebar is the app's (ADR-0233): Pinned, then each project's tasks with what needs you first and Working in launch
/// order, the ones in no project last; Settled and Archived open from their heading, and helpers stay out of it.
#[test]
fn the_sidebar_lists_tasks_under_their_project() {
    let mut a = app();
    a.tasks.rows.insert("sub".into(), json!({ "id": "sub", "title": "A subagent", "state": "running", "parentId": "t2" }));
    a.tasks.rows.insert(
        "tw".into(),
        json!({ "id": "tw", "title": "Waiting on you", "state": "waiting", "cwd": "/w/web", "updated_at": NOW - 60 * MIN }),
    );
    a.tasks.rows.insert(
        "told".into(),
        json!({ "id": "told", "title": "Launched first", "state": "running", "cwd": "/w/web", "created_at": 1, "updated_at": NOW }),
    );
    a.tasks.rows.insert("tnone".into(), json!({ "id": "tnone", "title": "Nowhere", "state": "running" }));
    a.tasks
        .rows
        .insert("tl".into(), json!({ "id": "tl", "title": "Not now", "state": "review", "forLater": { "at": 1 }, "cwd": "/w/api" }));
    a.tasks.rows.insert("tpin".into(), json!({ "id": "tpin", "title": "Pinned one", "state": "done", "pinned": true }));
    // t2 launched after `told`, which changed last: Working keeps launch order, newest launch first
    a.tasks.rows.get_mut("t2").unwrap()["created_at"] = json!(100);
    a.listed(&[]);
    assert_eq!(a.order(), vec!["tpin", "t1", "tw", "t2", "told", "tnone", "tl", "§done", "§archived"]);
    assert_eq!(a.sel.as_deref(), Some("tpin"));
    let s = screen(&a, 120, 44);
    for h in ["Pinned", "api", "web", "No project", "For later", "Settled ›", "Archived ›"] {
        assert!(s.lines().any(|l| l.starts_with(&format!("  {h}"))), "{h}:\n{s}");
    }
    assert!(!s.contains("A subagent"), "{s}");
    // your own order of the projects comes first
    a.tasks.chat.insert("runtime.projectOrder".into(), json!({ "value": ["web"] }));
    assert_eq!(a.order()[..5], ["tpin", "tw", "t2", "told", "t1"]);
    // Settled: Enter folds it open, its task shows and j reaches it; Enter again shuts it
    while a.head.is_none() {
        a.key(ch('j'));
    }
    a.key(key(KeyCode::Enter));
    assert!(screen(&a, 120, 44).contains("Old one") && screen(&a, 120, 44).contains("Settled ⌄"));
    assert_eq!(a.order()[7..], ["§done", "t0", "§archived"]);
    a.key(key(KeyCode::Enter));
    assert!(!screen(&a, 120, 44).contains("Old one"));
}

/// Home with one of each: a question, an approval, a pull request to merge, one stuck, and what works, waits and finished.
fn home() -> App {
    let mut a = app();
    let mut add = |id: &str, title: &str, state: &str, cwd: &str, age: i64, more: Value| {
        let mut v = json!({ "id": id, "title": title, "state": state, "agent": "claude", "cwd": cwd, "updated_at": NOW - age * MIN });
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        a.tasks.rows.insert(id.into(), v);
    };
    let ask = |id: &str, q: &str, o: &[&str]| json!({ "ext": { "wisp.runtime": { "ask": { "id": id, "question": q, "options": o } } } });
    add(
        "q1",
        "Sign the macOS build",
        "waiting",
        "/w/wisp",
        2,
        ask("a1", "Can I use your Developer ID key to sign this build?", &["Allow once", "Don't sign"]),
    );
    add(
        "q2",
        "Migrate the box image",
        "waiting",
        "/w/grid",
        300,
        ask("a2", "The new image won't start. Pin the old version, or patch it?", &["Pin the old version", "Patch the image"]),
    );
    add("q3", "Rate limit /login", "review", "/w/api", 12, json!({ "pr": { "number": 213, "state": "OPEN", "checks": { "pass": 9 } } }));
    add("w1", "Bump the Android app to SDK 36", "running", "/w/mobile", 4, json!({ "live": "Building the debug app", "created_at": 9 }));
    add("w1a", "a helper", "running", "/w/mobile", 1, json!({ "parentId": "w1" }));
    // you talk about it on the side: that's nobody helping (ADR-0241)
    add("w1b", "a side", "running", "/w/mobile", 1, json!({ "parentId": "w1", "sideOf": { "id": "w1", "title": "Bump" } }));
    add(
        "c1",
        "Ship the parser",
        "review",
        "/w/wisp",
        20,
        json!({ "pr": { "number": 77, "state": "OPEN", "checks": { "pass": 2, "pending": 3 } } }),
    );
    add(
        "f1",
        "Why is the list query slow",
        "review",
        "/w/wisp",
        40,
        json!({ "status": "done", "preview": "A missing index on state: 41 ms is 3 ms." }),
    );
    a.go_home();
    a.listed(&[]);
    a
}

/// Home (ADR-0233): what needs you first, answered by number without opening the task; the answer names its question,
/// the card leaves at once, and a refused answer brings it back.
#[test]
fn home_answers_a_question_without_opening_its_task() {
    let mut a = home();
    let s = screen(&a, 160, 60);
    for x in [
        "Three tasks need you",
        "2 working, 1 waiting, 2 finished",
        "Can I use your Developer ID key",
        " 1 Allow once ",
        "#213 is ready to merge",
        "Building the debug app, one helper",
        "#77 checks are running, 2 of 5 passed",
        "A missing index on state",
    ] {
        assert!(s.contains(x), "{x}:\n{s}");
    }
    assert_eq!(a.sel.as_deref(), Some("q1"), "the cursor starts on the first one that needs you");
    served(&mut a, "q1", None);
    let row = a.tasks.rows["q1"].clone();
    let mut fx = a.key(ch('2'));
    let Some(Effect::Cmd { id, args, then }) = fx.pop() else { panic!("an answer") };
    assert_eq!((id.as_str(), args), ("runtime.answer", json!({ "id": "q1", "text": "Don't sign", "askId": "a1" })));
    assert!(screen(&a, 160, 60).contains("Two tasks need you"), "the card is gone at once");
    a.done(then, Err("the question changed".into()));
    assert_eq!(a.tasks.rows["q1"], row, "refused: it asks again");
    // refused because it asks something else by now: the new question stays, not the one from before the key
    let mut fx = a.key(ch('2'));
    let Some(Effect::Cmd { then, .. }) = fx.pop() else { panic!("an answer") };
    let mut newer = row;
    newer["ext"]["wisp.runtime"]["ask"] = json!({ "id": "a9", "question": "Which key?", "options": ["Mine", "Yours"] });
    served(&mut a, "q1", Some(newer));
    a.done(then, Err("the question changed".into()));
    assert!(screen(&a, 160, 60).contains("Which key?"));
    // a number past the choices answers nothing
    assert!(a.key(ch('7')).is_empty() && a.overlay.is_none());
}

/// On a pull request that's ready, 1 merges it (it asks first) and 2 opens the task.
#[test]
fn home_merges_a_ready_pull_request_after_asking() {
    let mut a = home();
    a.go_row_for_test("q3");
    a.key(ch('1'));
    assert!(
        matches!(&a.overlay, Some(Overlay::Confirm(q, ..)) if q.starts_with("Merge #213? It goes in as one commit")),
        "{:?}",
        a.overlay
    );
    let fx = a.key(ch('y'));
    assert_eq!(
        fx,
        vec![Effect::Cmd { id: "ship.merge".into(), args: json!({ "session": "q3", "admin": false }), then: Then::Merged("q3".into()) }]
    );
    assert!(screen(&a, 160, 48).contains("Merging") && a.key(ch('1')).is_empty() && a.overlay.is_none(), "one at a time");
    a.done(Then::Merged("q3".into()), Err("the base branch moved".into()));
    assert!(screen(&a, 160, 48).contains("Not merged: the base branch moved"));
    a.key(ch('2'));
    assert_eq!((a.screen.as_deref(), a.focus), (None, Zone::Task));
}

/// Home's keys: j k go over every part it lists, Enter opens the task, Esc goes to the sidebar, `g o` comes back; a new
/// task started from it goes back to it on Esc.
#[test]
fn home_moves_opens_and_comes_back() {
    let mut a = home();
    let mut seen = vec![a.sel.clone().unwrap()];
    for _ in 0..12 {
        a.key(ch('j'));
        seen.push(a.sel.clone().unwrap());
    }
    seen.dedup();
    assert_eq!(seen, ["q1", "q2", "q3", "w1", "t2", "c1", "t1", "f1"], "needs you, working, waiting, finished, and it stops at the end");
    a.key(ch('n'));
    assert!(a.new_task && screen(&a, 160, 48).contains("Auto: wisp picks the agent"));
    a.key(key(KeyCode::Esc));
    assert!(!a.new_task && screen(&a, 160, 48).contains("tasks need you"), "back on Home");
    a.key(key(KeyCode::Enter));
    assert_eq!((a.screen.as_deref(), a.focus, a.sel.as_deref()), (None, Zone::Task, Some("f1")));
    a.key(ch('g'));
    a.key(ch('o'));
    assert_eq!((a.screen.as_deref(), a.sel.as_deref()), (Some("home"), Some("f1")), "the cursor stays on it");
    a.key(key(KeyCode::Esc));
    assert_eq!((a.screen.as_deref(), a.focus), (None, Zone::List));
}

/// `L` saves a finished task for later and brings it back, as the app does; a working one says why it can't, and a
/// refusal puts the row back.
#[test]
fn l_saves_for_later_and_back() {
    let mut a = app();
    a.listed(&[]);
    served(&mut a, "t1", None);
    let before = a.tasks.rows["t1"].clone();
    let mut fx = a.key(ch('L'));
    let Some(Effect::Cmd { id, args, then }) = fx.pop() else { panic!("a command") };
    assert_eq!((id.as_str(), args), ("runtime.forLater", json!({ "id": "t1", "forLater": true })));
    assert_eq!(a.order(), ["t2", "t1", "§done", "§archived"], "under For later, after the projects");
    a.done(then, Err("offline".into()));
    assert_eq!(a.tasks.rows["t1"], before);
    a.key(ch('L'));
    let fx = a.key(ch('L'));
    assert!(matches!(&fx[0], Effect::Cmd { args, .. } if args["forLater"] == false), "{fx:?}");
    a.go_row_for_test("t2");
    assert!(a.key(ch('L')).is_empty(), "it works");
}

/// The sidebar's places take a click, and one on a task leaves the page that shows.
#[test]
fn the_sidebars_places_take_a_click() {
    let mut a = home();
    click(&mut a, "§nav:crew");
    assert_eq!(a.screen.as_deref(), Some("crew"));
    click(&mut a, "§nav:new");
    assert!(a.new_task && a.focus == Zone::Composer);
    click(&mut a, "§nav:home");
    assert!(!a.new_task && a.screen.as_deref() == Some("home"));
    click(&mut a, "q2");
    assert_eq!((a.screen.as_deref(), a.sel.as_deref(), a.focus), (None, Some("q2"), Zone::List));
    click(&mut a, "§nav:search");
    assert!(matches!(a.overlay, Some(Overlay::Palette(..))));
}

fn palette_query(a: &mut App, q: &str) {
    a.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    for c in q.chars() {
        a.key(ch(c));
    }
}

fn palette_shown(a: &App) -> Vec<String> {
    match &a.overlay {
        Some(super::app::Overlay::Palette(p, _)) => p.shown().iter().map(|i| i.label.clone()).collect(),
        o => panic!("no palette: {o:?}"),
    }
}

/// One shortcut switches project (owner, 2026-12-07): Ctrl-K, `/project`, pick one, and the sidebar shows its tasks
/// alone, a worktree run's under the repo it came from; a new task starts in its folder.
#[test]
fn ctrl_k_slash_project_shows_one_project() {
    let mut a = app();
    a.tasks.projects.fold_on(
        None,
        Some(vec![
            Row { e: "project".into(), id: "api".into(), v: json!({ "id": "api", "body": { "path": "/w/api/" } }) },
            Row { e: "project".into(), id: "web".into(), v: json!({ "id": "web", "body": { "path": "/w/web" } }) },
        ]),
        Vec::new(),
    );
    a.tasks.rows.insert(
        "wt".into(),
        json!({ "id": "wt", "title": "In a worktree", "state": "review", "cwd": "/h/.wisp/worktrees/api-0123456789ab", "updated_at": NOW, "ext": { "wisp.worktrees": { "root": "/w/api" } } }),
    );
    a.listed(&[]);
    palette_query(&mut a, "/");
    assert_eq!(palette_shown(&a), ["/task", "/machine", "/project", "/sandbox"], "the scopes");
    a.key(ch('p'));
    a.key(key(KeyCode::Tab));
    assert_eq!(palette_shown(&a), ["All projects", "api", "web"], "Tab completes /project");
    a.key(ch('a'));
    a.key(ch('p'));
    assert!(a.key(key(KeyCode::Enter)).iter().all(|e| matches!(e, Effect::Watch(_))));
    assert_eq!((a.project.as_deref(), a.overlay.is_none()), (Some("api"), true));
    assert_eq!(a.task_order(), vec!["wt", "t1"], "api's tasks alone (t0 in Done, folded), the worktree run with them");
    let s = screen(&a, 120, 40);
    assert!(s.contains("api · this computer") && !s.contains("Add dark mode"), "{s}");
    assert_eq!(a.launch_cwd(), "/w/api", "a new task starts in the project's folder");
    // and back to every project
    palette_query(&mut a, "/project all");
    a.key(key(KeyCode::Enter));
    assert_eq!((a.project.as_deref(), a.task_order().len()), (None, 3));
    assert_eq!(a.launch_cwd(), "/w/api", "no project shown: the folder the TUI started in");
}

/// One shortcut switches computer: Ctrl-K, `/machine`, pick one; the list empties until that machine's comes, and
/// the run loop moves the TUI there. A new task there starts in its own default folder, not this one.
#[test]
fn ctrl_k_slash_machine_moves_the_tui() {
    let mut a = app();
    a.listed(&[]);
    // the machines (and where a sandbox can run) load the first time the palette opens
    let fx = {
        let mut b = app();
        b.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL))
    };
    assert_eq!(
        fx,
        vec![
            Effect::Cmd { id: "machines.list".into(), args: json!({}), then: Then::Machines },
            Effect::Cmd { id: "sandbox.info".into(), args: json!({}), then: Then::SandboxInfo }
        ]
    );
    palette_query(&mut a, "/machine ");
    a.done(Then::Machines, Ok(json!([{ "id": "m-box", "name": "box", "state": "online" }])));
    assert_eq!(palette_shown(&a), ["All computers", "This computer", "box"], "the open palette gets them");
    a.key(ch('b'));
    let fx = a.key(key(KeyCode::Enter));
    assert!(fx.contains(&Effect::Machine(Some("m-box".into()))), "{fx:?}");
    assert_eq!(a.machine, Some(("m-box".into(), "box".into())));
    assert!(a.tasks.rows.is_empty() && a.sel.is_none(), "this computer's list is gone");
    assert!(screen(&a, 120, 40).contains("All projects · box"));
    assert_eq!(a.launch_cwd(), "", "this folder means nothing on box");
    palette_query(&mut a, "/machine this");
    assert!(a.key(key(KeyCode::Enter)).contains(&Effect::Machine(None)));
    assert_eq!(a.machine, None);
}

/// A sandbox is a machine named after its task, whose wisp calls itself This computer: `/machine`, the sidebar and the
/// status bar say Sandbox and where, as the app's details do (e2e on sbx, 2026-12-08: it said "Run `uname -a` …").
#[test]
fn a_sandbox_machine_says_sandbox_and_where_not_its_tasks_title() {
    let mut a = app();
    a.listed(&[]);
    palette_query(&mut a, "/machine ");
    a.done(
        Then::Machines,
        Ok(json!([
            { "id": "384139", "name": "Run `uname -a` and `cat", "state": "online", "sandbox": "9be6b709", "destination": "sbx", "peer": "this computer" },
            { "id": "g1", "name": "Fix the build", "state": "online", "sandbox": "g1", "destination": "grid" },
            { "id": "m-box", "name": "box", "state": "online" },
        ])),
    );
    assert_eq!(palette_shown(&a), ["All computers", "This computer", "Sandbox · sbx", "Sandbox", "box"]);
    a.key(key(KeyCode::Down));
    a.key(key(KeyCode::Down));
    assert!(a.key(key(KeyCode::Enter)).contains(&Effect::Machine(Some("384139".into()))));
    assert!(screen(&a, 120, 40).contains("All projects · Sandbox · sbx"), "{}", screen(&a, 120, 40));
    let mut o = opened();
    o.machine = Some(("384139".into(), "Sandbox · sbx".into()));
    assert!(screen(&o, 160, 40).contains("   Sandbox · sbx"), "the open task's bar says where it runs");
}

/// `/sandbox` alone in New task's box opens Go to on where a sandbox runs (ADR-0192, the app's Run on): the grid and
/// each destination; picking one names it on New task and sends `/sandbox …` there, unless the prompt names its own.
#[test]
fn slash_sandbox_alone_picks_where_sandboxes_run() {
    let mut a = opened();
    a.focus = Zone::List;
    a.key(ch('n'));
    let fx = said(&mut a, "/sandbox");
    assert!(fx.iter().any(|e| matches!(e, Effect::Cmd { id, then: Then::SandboxInfo, .. } if id == "sandbox.info")), "{fx:?}");
    let more = a.done(Then::SandboxInfo, Ok(json!({ "enabled": false, "destinations": ["mac", "aws"], "defaultDestination": "mac" })));
    assert!(more.iter().any(|e| matches!(e, Effect::Cmd { id, then: Then::DestList, .. } if id == "sandbox.dest.list")), "{more:?}");
    a.done(
        Then::DestList,
        Ok(json!({ "default": "mac", "destinations": [
            { "name": "mac", "bootstrappedAt": 1, "active": 0, "maxSandboxes": 3, "default": true, "missing": false },
            { "name": "aws", "bootstrappedAt": 1, "active": 1, "maxSandboxes": 5, "default": false, "missing": false },
        ]})),
    );
    assert_eq!(palette_shown(&a), ["mac", "aws"], "no grid signed in: the destinations alone");
    a.key(ch('a'));
    a.key(ch('w'));
    a.key(key(KeyCode::Enter));
    assert_eq!(a.sandbox.picked.as_deref(), Some("aws"));
    assert!(screen(&a, 120, 40).contains("Sandbox · aws"), "New task names it");
    let fx = said(&mut a, "/sandbox fix the flaky test");
    let [Effect::Cmd { args, .. }] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!(args["destination"], json!("aws"));
    let fx = said(&mut a, "/sandbox @mac fix it");
    let [Effect::Cmd { args, .. }] = fx.as_slice() else { panic!("{fx:?}") };
    assert!(args.get("destination").is_none(), "the prompt's own @mac wins: {args}");
}

fn session(id: &str, title: &str, state: &str) -> Row {
    row("session", id, json!({ "id": id, "title": title, "state": state, "agent": "claude", "updated_at": NOW }))
}

/// All computers (the app's): this computer's list and every linked machine's in one. Each machine's snapshot replaces
/// its own rows alone, a row on another machine says which, and a command on it goes there.
#[test]
fn all_computers_shows_every_linked_machine_and_routes_to_each() {
    let mut a = app();
    a.listed(&[]);
    a.done(
        Then::Machines,
        Ok(json!([
            { "id": "m-box", "name": "box", "state": "online", "peer": "p-box" },
            { "id": "m-old", "name": "old laptop", "state": "asleep", "peer": null },
        ])),
    );
    palette_query(&mut a, "/machine all");
    let fx = a.key(key(KeyCode::Enter));
    assert!(fx.contains(&Effect::Machine(None)), "the TUI's own list is this computer's: {fx:?}");
    assert!(fx.contains(&Effect::Follow(vec!["m-box".into()])), "linked machines only: {fx:?}");
    assert!(a.all && a.machine.is_none() && a.tasks.rows.is_empty());
    // this computer's list, then box's: each its own
    a.tasks.fold_on(None, Some(vec![session("h1", "Here", "review")]), Vec::new());
    a.tasks.fold_on(Some("m-box"), Some(vec![session("b1", "On box", "review"), session("b2", "Also box", "done")]), Vec::new());
    a.tasks.fold_on(None, Some(vec![session("h1", "Here", "review"), session("h2", "Here too", "running")]), Vec::new());
    a.listed(&[]);
    assert_eq!(a.tasks.rows.len(), 4, "a snapshot from here left box's rows alone");
    a.tasks.fold_on(Some("m-box"), Some(vec![session("b1", "On box", "review")]), Vec::new());
    assert!(!a.tasks.rows.contains_key("b2") && a.tasks.rows.contains_key("h2"), "box's snapshot replaced box's rows alone");
    assert_eq!((a.machine_of("b1").as_deref(), a.machine_of("h1")), (Some("m-box"), None), "where a command on each goes");
    let s = screen(&a, 120, 40);
    assert!(
        s.contains("All projects · All computers") && s.lines().any(|l| l.contains("On box") && l.contains("  box")),
        "box's row says box: {s}"
    );
    assert!(!s.lines().any(|l| l.contains("Here") && l.contains("  box")), "{s}");
    assert_eq!(a.launch_cwd(), "/w/api", "a new task starts here");
    // a machine linked since: followed too
    let fx = a.done(
        Then::Machines,
        Ok(json!([{ "id": "m-box", "name": "box", "peer": "p-box" }, { "id": "m-old", "name": "old laptop", "peer": "p-old" }])),
    );
    assert_eq!(fx, vec![Effect::Follow(vec!["m-box".into(), "m-old".into()])]);
    // and back to one computer: no more following, box's rows gone
    palette_query(&mut a, "/machine this");
    assert!(a.key(key(KeyCode::Enter)).contains(&Effect::Machine(None)));
    assert!(!a.all && a.tasks.rows.is_empty() && a.machine_of("b1").is_none());
}

/// Alt-1 to Alt-9 open the task at that place in the sidebar, as ⌘1 to ⌘9 do in the app: from the box too, whose
/// draft stays with its own task; a digit alone still answers.
#[test]
fn alt_and_a_number_open_the_task_at_that_place() {
    let mut a = app();
    let o = a.task_order();
    assert!(o.len() > 1, "{o:?}");
    let at = |n: char| KeyEvent::new(KeyCode::Char(n), KeyModifiers::ALT);
    a.key(at('2'));
    assert_eq!((a.sel.as_ref(), a.focus), (Some(&o[1]), Zone::Task));
    a.key(ch('i'));
    a.key(ch('x'));
    a.key(at('1'));
    assert_eq!((a.sel.as_ref(), a.focus), (Some(&o[0]), Zone::Task));
    assert_eq!(a.composer.text(), "", "no digit typed, and the draft is the other task's");
    a.key(at('9'));
    assert_eq!(a.sel.as_ref(), Some(&o[0]), "no ninth task: you stay");
    a.key(at('2'));
    assert_eq!(a.composer.text(), "x");
}

/// Manual task ordering (`runtime.taskOrder`) puts tasks first in Needs you, Working, Scheduled and For later
/// via T (top), K/J or Alt-↑/↓ (up/down), U (reset), and Ctrl-K palette — while Done and Archived ignore it.
#[test]
fn task_order_reorders_active_sections_and_done_ignores_it() {
    let mut a = app();
    a.tasks.rows.clear();
    a.tasks.rows.insert("n1".into(), json!({ "id": "n1", "title": "Needs old", "state": "review", "updated_at": 1 }));
    a.tasks.rows.insert("n2".into(), json!({ "id": "n2", "title": "Needs new", "state": "review", "updated_at": 10 }));
    a.tasks.rows.insert("w1".into(), json!({ "id": "w1", "title": "Work old", "state": "running", "created_at": 1 }));
    a.tasks.rows.insert("w2".into(), json!({ "id": "w2", "title": "Work new", "state": "running", "created_at": 10 }));
    a.tasks.rows.insert("s1".into(), json!({ "id": "s1", "title": "Sched early", "state": "review", "later": [{ "at": 100 }] }));
    a.tasks.rows.insert("s2".into(), json!({ "id": "s2", "title": "Sched late", "state": "review", "later": [{ "at": 500 }] }));
    a.tasks.rows.insert("l1".into(), json!({ "id": "l1", "title": "Later old", "state": "review", "forLater": { "at": 1 } }));
    a.tasks.rows.insert("l2".into(), json!({ "id": "l2", "title": "Later new", "state": "review", "forLater": { "at": 10 } }));
    a.tasks.rows.insert("d1".into(), json!({ "id": "d1", "title": "Done old", "state": "done", "updated_at": 1 }));
    a.tasks.rows.insert("d2".into(), json!({ "id": "d2", "title": "Done new", "state": "done", "updated_at": 10 }));
    a.listed(&[]);

    // Fold runtime.taskOrder from the config topic: active sections obey it, Done ignores it
    a.tasks.fold_task_order(
        Some(&[Row {
            e: "setting".into(),
            id: "runtime.taskOrder".into(),
            v: json!({ "key": "runtime.taskOrder", "value": ["n1", "w1", "s2", "l1", "d1"] }),
        }]),
        &[],
    );
    a.folded.remove(&super::model::Section::Done);
    assert_eq!(
        a.task_order(),
        vec!["n1", "n2", "w1", "w2", "s2", "s1", "l1", "l2", "d2", "d1"],
        "Needs you, Working, Scheduled, For later follow runtime.taskOrder; Done stays newest-first"
    );

    // Move n2 to top with T: optimistic update + settings.set command
    a.sel = Some("n2".into());
    let fx = a.key(ch('T'));
    assert_eq!(a.task_order()[0..2], ["n2", "n1"]);
    let Effect::Cmd { id, args, then } = fx.into_iter().next().expect("settings.set effect") else { panic!("expected Cmd") };
    assert_eq!(id, "settings.set");
    assert_eq!(args["key"], "runtime.taskOrder");
    assert_eq!(args["value"][0], "n2");

    // Refusal rolls back and toasts
    a.toasts.clear();
    a.done(then, Err("denied".into()));
    assert_eq!(a.task_order()[0..2], ["n1", "n2"]);
    assert!(a.toasts.iter().any(|t| t.bad && t.text.contains("denied")), "{:?}", a.toasts);

    // K / Alt-Up moves n2 above n1; J / Alt-Down moves it back; U resets it
    a.sel = Some("n2".into());
    let fx = a.key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
    assert_eq!(fx.len(), 1);
    assert_eq!(a.task_order()[0..2], ["n2", "n1"]);

    let fx = a.key(ch('J'));
    assert_eq!(fx.len(), 1);
    assert_eq!(a.task_order()[0..2], ["n1", "n2"]);

    // Done ignores T / K / J / U completely (no command sent)
    a.sel = Some("d1".into());
    assert_eq!(a.key(ch('T')), Vec::<Effect>::new());
    assert_eq!(a.key(ch('K')), Vec::<Effect>::new());
    assert_eq!(a.key(ch('J')), Vec::<Effect>::new());
    assert_eq!(a.key(ch('U')), Vec::<Effect>::new());
    assert_eq!(&a.task_order()[8..10], ["d2", "d1"]);

    // Palette offers Move task to top on an orderable task, not on a Done task
    palette_query(&mut a, "Move task");
    assert_eq!(palette_shown(&a), Vec::<String>::new(), "Done task offers no reorder items");
    a.key(key(KeyCode::Esc));
    a.sel = Some("n2".into());
    palette_query(&mut a, "Move task to top");
    assert!(palette_shown(&a).contains(&"Move task to top".to_owned()));
}

/// `c` on a task opens what went into its first request (ADR-0208) in the dialog's words, and the line under the first
/// prompt says it in short; any key but j k closes it.
#[test]
fn c_shows_what_went_into_the_first_request() {
    let mut a = opened();
    a.agents = vec![("codex".into(), "Codex".into())];
    let ctx = json!({ "total": 12_400, "files": [{ "path": "/w/api/AGENTS.md", "kind": "project", "tokens": 300, "approx": true }], "mcp": [{ "name": "wisp", "status": "configured" }, { "name": "drive", "status": "failed" }], "mode": "plan" });
    // a snapshot is the whole topic: the session row comes again with it
    a.open.as_mut().unwrap().snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "done", "cwd": "/w/api", "agent": "codex" })),
        row(
            "turn",
            "T1",
            json!({ "id": "T1", "idx": 0, "body": { "status": "done", "prompt": "Make sessions last longer", "ext": { "wisp.runtime": { "context": ctx } } } }),
        ),
    ]);
    a.focus = Zone::Task;
    a.key(ch('c'));
    assert_eq!(a.overlay, Some(Overlay::Context));
    assert_eq!(
        draw::went_in_lines(&a),
        [
            "12.4k input tokens",
            "",
            "Instructions (1 file · ~300)",
            "  AGENTS.md · project · ~300",
            "",
            "MCP servers (2 · 1 not connected)",
            "  wisp · from wisp",
            "  ! drive · failed",
            "",
            "Codex · Plan",
        ]
    );
    let s = screen(&a, 120, 40);
    assert!(s.contains("What went into this request"), "{s}");
    assert!(s.contains("! drive · failed"), "{s}");
    a.key(ch('j'));
    assert_eq!(a.overlay, Some(Overlay::Context), "j scrolls");
    a.key(ch('x'));
    assert_eq!(a.overlay, None);
    assert!(screen(&a, 120, 40).contains("12.4k tokens in · 1 instruction file · 2 MCP servers (1 not connected)"));
}

/// The agent's own check-ins (`resume_later`) aren't the user's words: a run is one heading and a line each, wisp's note
/// to the agent never shows, the earlier ones' answers fold away and the last one's shows (the GUI's strip, pick C).
#[test]
fn a_run_of_the_agents_check_ins_is_one_heading_and_a_line_each() {
    let mut a = opened();
    let note = "(wisp: this is the follow-up you scheduled at 01:11 for 01:26. Carry on from where this conversation left off.)";
    let t = a.open.as_mut().unwrap();
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Add dark mode", "state": "review", "cwd": "/w/api", "agent": "codex", "body": {} })),
        row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "done", "prompt": "Open the PR" } })),
        row("turn", "T2", json!({ "id": "T2", "idx": 1, "body": { "status": "done", "by": "later", "prompt": format!("{note}\n\nCheck CI on #1502"),
            "ext": { "wisp.later": { "checkIn": { "by": "agent", "setAt": 1, "at": 2, "text": "Check CI on #1502", "waitingOn": "CI on #1502" } } },
            "presentation": { "blocks": [{ "type": "hero", "title": "2 of 3 green", "status": "info" }, { "type": "markdown", "text": "EARLIER ANSWER" }] } } })),
        row("turn", "T3", json!({ "id": "T3", "idx": 2, "body": { "status": "done", "by": "later", "prompt": format!("{note}\n\nCheck CI again"),
            "presentation": { "blocks": [{ "type": "hero", "title": "Merged #1502", "status": "done" }, { "type": "markdown", "text": "LAST ANSWER" }] } } })),
        row("turn", "T4", json!({ "id": "T4", "idx": 3, "body": { "status": "done", "by": "later",
            "prompt": "(wisp: this is the follow-up the user scheduled at 9:00 for 9:30. Carry on from where this conversation left off.)\n\nShip it" } })),
    ]);
    let (lines, _) = draw::transcript(&a, a.open.as_ref().unwrap(), 120);
    let text = lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n");
    assert!(!text.contains("(wisp: this is the follow-up"), "wisp's note to the agent never shows:\n{text}");
    assert_eq!(text.matches("Waiting on CI on #1502 · 2 check-ins").count(), 1, "one heading for the run, what it waits on:\n{text}");
    assert!(text.contains("Check CI on #1502  · 2 of 3 green") && text.contains("Check CI again  · Merged #1502"), "a line each:\n{text}");
    assert!(!text.contains("EARLIER ANSWER") && text.contains("LAST ANSWER"), "the earlier answer folds, the last shows:\n{text}");
    assert!(text.contains("  Ship it"), "one the user scheduled stays their prompt, without the note:\n{text}");
}

/// Settings → Chat → Feed: Detailed draws every call on its own row and folds nothing; Quiet (the default) folds a
/// finished turn into its Worked line (ADR-0221).
#[test]
fn detailed_draws_every_call_quiet_folds_a_finished_turn() {
    let mut a = opened();
    let text = |a: &App| {
        let (lines, _) = draw::transcript(a, a.open.as_ref().unwrap(), 120);
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let s = text(&a);
    assert!(s.contains("Edited 1 file") && !s.contains("Edit src/auth.ts"), "Quiet:\n{s}");
    a.tasks.chat.insert("settings.chatFeed".into(), json!({ "key": "settings.chatFeed", "value": "detailed" }));
    let s = text(&a);
    assert!(!s.contains("Worked") && s.contains("✓ Edited src/auth.ts  +1 −1"), "Detailed:\n{s}");
    assert!(s.contains("✓ Read src/theme.ts") && !s.contains("· 1 action"), "a call of its own, no now line:\n{s}");
}

/// The text a harness is writing streams in from the task's `live` notices (ADR-0221 §2), under the stored rows, and
/// goes once its stored step lands.
#[test]
fn live_text_streams_under_the_rows_until_its_stored_step_lands() {
    let mut a = opened();
    let text = |a: &App| {
        let (lines, _) = draw::transcript(a, a.open.as_ref().unwrap(), 120);
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let frame = |offset: u64, text: &str, end: bool| json!({ "session": "t2", "frames": [{ "key": "T2:1", "after": 3, "offset": offset, "text": text, "end": end }] });
    let t = a.open.as_mut().unwrap();
    t.live = wisp_runtime_api::feed_words::LiveText::frames(None, &frame(0, "The toggle goes ", false), "t2");
    t.live = wisp_runtime_api::feed_words::LiveText::frames(t.live.take(), &frame(16, "in the header.", true), "t2");
    let s = text(&a);
    let at = s.find("The toggle goes in the header.").unwrap_or_else(|| panic!("streaming:\n{s}"));
    assert!(
        s.find("Reading the theme tokens first.").unwrap() < at && at < s.find("Working · 1 action").unwrap(),
        "under the rows, over the now line:\n{s}"
    );
    add_steps(&mut a, &[(4, "T2", json!({ "kind": "text", "text": "The toggle goes in the header." }))]);
    assert_eq!(text(&a).matches("The toggle goes in the header.").count(), 1, "the stored step took its place");
}

/// An answered `wisp` question block marks the option the user sent (the next turn's prompt) and dims the rest, as
/// the GUI does (QA r2 nit 8); the open question keeps its numbers.
#[test]
fn an_answered_question_block_marks_its_pick() {
    let mut a = opened();
    let t = a.open.as_mut().unwrap();
    let q = json!({ "blocks": [{ "type": "question", "question": "Which next?", "options": [{ "label": "Add div" }, { "label": "Add tests", "reply": "Add tests for calc" }] }] });
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Calc", "state": "review", "cwd": "/w/api", "agent": "codex" })),
        row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "done", "prompt": "Start", "presentation": q } })),
        row("turn", "T2", json!({ "id": "T2", "idx": 1, "body": { "status": "done", "prompt": "Add tests for calc", "presentation": q } })),
    ]);
    let (lines, _) = draw::transcript(&a, a.open.as_ref().unwrap(), 120);
    let text = lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n");
    assert_eq!(text.matches("  ✓ Add tests").count(), 1, "the first one is answered, by its reply:\n{text}");
    assert!(text.contains("  1 Add div") && text.contains("  2 Add tests"), "the last one is still open:\n{text}");
    let on_card = lines.iter().filter(|l| l.spans.iter().any(|s| s.content.contains("Which next?") && s.style.bg == Some(a.th.bg2)));
    assert_eq!(on_card.count(), 2, "each on its card");
    // a number answers it, sending the option's reply as the follow-up (QA r3 nit 7)
    a.focus = Zone::Task;
    let fx = a.key(ch('2'));
    assert!(matches!(fx.as_slice(), [Effect::Send { text, queue: false, .. }] if text == "Add tests for calc"), "{fx:?}");
}

/// Claude's edit steps carry no diff: the figures come from what the turn recorded, chained as the diff counts them
/// (a second edit rewording what the first added is +1 −0, not +2 −1), under the task's own paths (QA r4).
#[test]
fn edit_figures_come_from_the_turns_recorded_changes_under_relative_paths() {
    let mut a = opened();
    let t = a.open.as_mut().unwrap();
    let f = "/private/w/api/src/math.py";
    let changes = json!([{ "file": f, "op": "modify", "edits": [
        { "before": "def add(a, b):\n    return a + b", "after": "def add(a, b):\n    \"\"\"Add.\"\"\"\n    return a + b" },
        { "before": "    \"\"\"Add.\"\"\"", "after": "    \"\"\"Return the sum.\"\"\"" },
    ] }]);
    t.snapshot(vec![
        row("session", "t2", json!({ "id": "t2", "title": "Doc", "state": "review", "cwd": "/w/api", "agent": "claude" })),
        row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "done", "prompt": "Doc it", "ext": { "wisp.runtime": { "changes": changes } } } })),
        row("event", "1", json!({ "seq": 1, "turn_id": "T1", "body": { "kind": "tool", "tool": "edit", "callId": "e1", "file": f, "label": format!("Editing {f}") } })),
        row("event", "2", json!({ "seq": 2, "turn_id": "T1", "body": { "kind": "tool_output", "callId": "e1", "text": "ok" } })),
        row("event", "3", json!({ "seq": 3, "turn_id": "T1", "body": { "kind": "tool", "tool": "edit", "callId": "e2", "file": f, "label": format!("Editing {f}") } })),
        row("event", "4", json!({ "seq": 4, "turn_id": "T1", "body": { "kind": "tool_output", "callId": "e2", "text": "ok" } })),
    ]);
    let text = |a: &App| {
        let (lines, _) = draw::transcript(a, a.open.as_ref().unwrap(), 120);
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let s = text(&a);
    assert!(s.contains("Edited 1 file") && s.contains("+1 −0"), "the net lines on the edits row:\n{s}");
    a.tasks.chat.insert("settings.chatFeed".into(), json!({ "key": "settings.chatFeed", "value": "detailed" }));
    let s = text(&a);
    assert!(s.contains("Edited src/math.py  +1 −0") && s.contains("Edited src/math.py  +1 −1"), "each edit its own, relative:\n{s}");
    assert!(!s.contains("/private"), "{s}");
    let (file, rows) = draw::changes(a.open.as_ref().unwrap()).remove(0);
    assert_eq!((file.as_str(), wisp_tui_api::diff::counts(&rows)), (f, (1, 0)));
}

/// Row `id` as the server sends it: `v`, or as the fixture has it.
fn served(a: &mut App, id: &str, v: Option<Value>) {
    use wisp_protocol::{Change, EntityOp, Topic};
    let v = v.unwrap_or_else(|| a.tasks.rows[id].clone());
    a.tasks.fold(None, vec![EntityOp { topic: Topic::list(), e: "session".into(), id: id.into(), change: Change::Upsert { v } }]);
}

fn click(a: &mut App, to: &str) -> Vec<Effect> {
    drawn(a, 160, 48);
    let row = *a.hit.rows.iter().find(|(_, x)| *x == to).unwrap().0;
    a.mouse(MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: 5, row, modifiers: KeyModifiers::NONE })
}

fn wheel(a: &mut App, w: u16, h: u16) {
    drawn(a, w, h);
    let at = a.hit.task;
    a.mouse(MouseEvent { kind: MouseEventKind::ScrollDown, column: at.x + 2, row: at.y + 2, modifiers: KeyModifiers::NONE });
}

/// Home's box starts a task, however the text got in it: the cursor is only on a card, and a paste, a click or a pick
/// from Ctrl-K never writes to that card's task.
#[test]
fn what_is_written_on_home_never_goes_to_the_card_under_the_cursor() {
    let to = |a: &mut App| match a.key(key(KeyCode::Enter)).pop() {
        Some(Effect::Send { task, text, .. }) => (task, text),
        x => panic!("sent nothing: {x:?}"),
    };
    let mut a = home();
    a.paste("look at the cart");
    assert_eq!(to(&mut a), (None, "look at the cart".to_owned()));
    // typed on New task, then Search clicked and left: still a new task
    let mut a = home();
    a.key(ch('n'));
    "fix it".chars().for_each(|c| drop(a.key(ch(c))));
    click(&mut a, "§nav:search");
    a.key(key(KeyCode::Esc));
    assert_eq!(to(&mut a), (None, "fix it".to_owned()));
}

/// New task over Home hides its cards: Tab leaves for the sidebar and the wheel does nothing, so no key answers, settles
/// or moves what isn't on the screen; and what was typed is New task's own draft.
#[test]
fn new_task_over_home_keeps_the_hidden_cards_and_its_draft() {
    let mut a = home();
    a.key(ch('n'));
    "half a thought".chars().for_each(|c| drop(a.key(ch(c))));
    wheel(&mut a, 160, 48);
    assert_eq!((a.sel.as_deref(), a.composer.text().as_str()), (Some("q1"), "half a thought"));
    a.key(key(KeyCode::Tab));
    assert_eq!((a.new_task, a.screen.as_deref(), a.focus), (false, None, Zone::List));
    assert!(a.key(ch('1')).is_empty(), "the hidden question isn't answered");
    assert_eq!(a.composer.text(), "", "the open task's box is its own");
    a.key(ch('n'));
    assert_eq!(a.composer.text(), "half a thought", "and New task's comes back");
    // a view opened from it is drawn, not New task
    a.open_view("crew");
    a.key(ch('j'));
    assert!(!a.new_task && !screen(&a, 160, 48).contains("Auto: wisp picks the agent"));
}

/// A draft left for another task comes back whole: its long paste and its images too.
#[test]
fn a_draft_comes_back_with_its_paste_and_images() {
    let mut a = home();
    a.key(ch('n'));
    let long = vec!["line"; 40].join("\n");
    a.paste(&long);
    a.composer.attachments.push("/tmp/a.png".into());
    a.key(key(KeyCode::Tab));
    a.key(ch('n'));
    assert_eq!((a.composer.expanded(), a.composer.attachments.len()), (long, 1));
}

/// `ship.merge` merges every open pull request of the task: the question names them all, and one that isn't ready
/// holds back the rest.
#[test]
fn home_names_every_pull_request_it_would_merge() {
    let mut a = home();
    let pr = |n: i64, fail: i64| json!({ "number": n, "state": "OPEN", "url": format!("u{n}"), "checks": { "pass": 1, "fail": fail } });
    let set = |a: &mut App, own: Value, other: Value| {
        let r = a.tasks.rows.get_mut("q3").unwrap().as_object_mut().unwrap();
        r.insert("pr".into(), own);
        r.insert("prs".into(), json!([{ "repo": "o/docs", "pr": other }]));
    };
    set(&mut a, pr(213, 0), pr(8, 0));
    a.go_row_for_test("q3");
    a.key(ch('1'));
    assert!(matches!(&a.overlay, Some(Overlay::Confirm(q, ..)) if q.starts_with("Merge #213 and #8?")), "{:?}", a.overlay);
    a.key(key(KeyCode::Esc));
    // the task's other repos' too, which the list calls `also`
    let r = a.tasks.rows.get_mut("q3").unwrap().as_object_mut().unwrap();
    r.remove("prs");
    r.insert("also".into(), json!([{ "project": "web", "branch": "b", "pr": pr(9, 0) }]));
    a.key(ch('1'));
    assert!(matches!(&a.overlay, Some(Overlay::Confirm(q, ..)) if q.starts_with("Merge #213 and #9?")), "{:?}", a.overlay);
    a.key(key(KeyCode::Esc));
    a.tasks.rows.get_mut("q3").unwrap().as_object_mut().unwrap().remove("also");
    set(&mut a, pr(213, 0), pr(8, 1));
    assert!(a.key(ch('1')).is_empty() && a.overlay.is_none(), "#8 fails, so nothing is offered");
}

/// Shift-Tab on Home changes the mode the box there shows, never the next reply to the card under the cursor.
#[test]
fn shift_tab_on_home_is_the_new_tasks_mode() {
    let mut a = home();
    let was = a.launch_mode;
    a.key(key(KeyCode::BackTab));
    assert_ne!(a.launch_mode, was);
    assert!(!a.mode_touched);
}

/// Helpers and a worn thread both show on a task with no goal and no pull request (the first one was cut as a gap).
#[test]
fn the_line_over_the_box_keeps_its_first_part() {
    use wisp_protocol::{Change, EntityOp, Topic};
    let mut a = home();
    a.go_row_for_test("w1");
    (a.screen, a.focus) = (None, Zone::Task);
    assert!(screen(&a, 160, 48).contains("1 helper"));
    let v = json!({ "id": "w1", "body": { "task": "w1", "level": "worn", "share": 0.85, "compactions": 3, "turns": 12, "reverted": 0, "reasons": [] } });
    let topic = Topic::parse("session:w1").unwrap();
    a.open.as_mut().unwrap().ops(vec![EntityOp { topic, e: "threads_health".into(), id: "w1".into(), change: Change::Upsert { v } }]);
    let s = screen(&a, 160, 48);
    assert!(s.contains("1 helper") && s.contains("Worn · context 85% full"), "{s}");
}

/// With 16 colours the picked row has no surface of its own, so it has a mark.
#[test]
fn sixteen_colours_mark_the_picked_row() {
    let mut a = home();
    assert!(!screen(&a, 160, 48).contains('▌'));
    a.th = Theme::DARK.basic();
    assert!(screen(&a, 160, 48).contains("▌ Can I use your Developer ID key"));
    a.key(key(KeyCode::Esc));
    assert!(screen(&a, 160, 48).contains('▌'), "in the sidebar too");
}

/// A CJK letter takes two columns: what comes after it stays in its column, and nothing runs past the edge.
#[test]
fn wide_letters_keep_the_columns() {
    assert_eq!(draw::cut("漢字漢字", 5), "漢字…");
    let l = ratatui::text::Line::from("漢字漢字漢字");
    assert!(draw::wrap(l, 5).iter().all(|l| l.width() <= 5));
    assert_eq!(draw::wrap(ratatui::text::Line::from("漢字"), 1).len(), 2, "one a line where none fits");
}

/// What's at work turns over every 2.4 s and rests in between: two frames drawn for it, none with nothing at work in sight,
/// and none on a terminal that has no such circle (ADR-0240).
#[test]
fn what_is_at_work_turns_over_and_rests() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut a = home();
    let marks = |a: &App| draw::g(a).half();
    assert_eq!((0..300).filter(|_| super::ticked(&mut a)).count(), 0, "none in sight");
    a.tick = 0;
    let mut seen = vec![marks(&a)];
    let drawn = (0..300).filter(|_| super::ticked(&mut a)).count();
    assert_eq!(drawn, 4);
    a.tick = 0;
    for _ in 0..300 {
        a.frame();
        seen.push(marks(&a));
    }
    seen.dedup();
    assert_eq!(seen, ["◐", "◓", "◑", "◒", "◐"]);
    a.ascii = true;
    a.at_work.store(false, Relaxed);
    assert_eq!((marks(&a), a.at_work.load(Relaxed)), ("~", false));
}

/// The light passes over the live line's words and leaves them as they are.
#[test]
fn the_light_passes_over_the_words() {
    use ratatui::text::{Line, Span};
    let mut a = home();
    let lit = |a: &App| {
        let l = draw::shine(Line::from(vec![Span::raw("Running "), Span::raw("the login tests")]), a);
        let words: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(words, "Running the login tests");
        l.spans.iter().filter(|s| s.style.fg == Some(a.th.ink)).map(|s| s.content.to_string()).collect::<String>()
    };
    let mut seen = Vec::new();
    for _ in 0..240 {
        a.frame();
        seen.push(lit(&a));
    }
    seen.dedup();
    assert!(seen.len() > 8 && seen.contains(&String::new()), "it comes, passes and goes: {seen:?}");
}

/// A task sent from New task, and what's written while it has no id yet: `local`, then the answer.
fn starting(a: &mut App) -> String {
    a.key(ch('n'));
    let fx = typed(a, "write docs");
    let Some(Effect::Send { local, .. }) = fx.into_iter().next() else { panic!("not sent") };
    local
}

/// What's written for a task that is still starting is that task's once it has its id, and goes back to New task under
/// the prompt when it doesn't start; it can't be sent to a task that isn't there yet.
#[test]
fn a_reply_to_a_starting_task_is_never_lost() {
    let mut a = home();
    let local = starting(&mut a);
    a.key(ch('i'));
    assert!(typed(&mut a, "and tests").is_empty(), "no id to send it to");
    a.done(Then::Created(local, "write docs".into(), Vec::new()), Ok(json!({ "id": "n1", "title": "write docs" })));
    assert_eq!((a.sel.as_deref(), a.composer.text().as_str(), a.focus), (Some("n1"), "and tests", Zone::Composer));
    let mut a = home();
    let local = starting(&mut a);
    a.key(ch('i'));
    typed(&mut a, "and tests");
    a.done(Then::Created(local, "write docs".into(), Vec::new()), Err("no".into()));
    assert_eq!((a.new_task, a.composer.text().as_str()), (true, "write docs\nand tests"));
}

/// Another task's answer never moves you, or what you're writing, off the one you're on.
#[test]
fn a_task_that_starts_or_fails_leaves_your_reply_where_it_is() {
    for ok in [true, false] {
        let mut a = home();
        let local = starting(&mut a);
        a.go_row_for_test("f1");
        a.key(ch('i'));
        "half".chars().for_each(|c| drop(a.key(ch(c))));
        let got = if ok { Ok(json!({ "id": "n1", "title": "write docs" })) } else { Err("no".to_owned()) };
        a.done(Then::Created(local, "write docs".into(), vec!["/tmp/a.png".into()]), got);
        assert_eq!((a.sel.as_deref(), a.composer.text().as_str(), a.new_task), (Some("f1"), "half", false));
        if !ok {
            a.key(key(KeyCode::Esc));
            a.key(key(KeyCode::Esc));
            a.key(ch('n'));
            assert_eq!((a.composer.text().as_str(), a.composer.attachments.len()), ("write docs", 1), "in New task, whole");
        }
    }
}

/// A refused reply goes back to its own task's box, not to the one that's open now.
#[test]
fn a_refused_reply_goes_back_to_its_task() {
    let mut a = home();
    a.go_row_for_test("f1");
    a.key(key(KeyCode::Enter));
    a.key(ch('i'));
    let Some(Effect::Send { local, .. }) = typed(&mut a, "and tests").into_iter().next() else { panic!("not sent") };
    a.key(key(KeyCode::Esc));
    a.key(ch('g'));
    a.key(ch('o'));
    a.key(ch('n'));
    a.done(Then::Sent(local), Err("the task is gone".into()));
    assert_eq!(a.composer.text(), "", "New task's box isn't where it goes");
    a.key(key(KeyCode::Esc));
    a.key(key(KeyCode::Enter));
    assert_eq!((a.sel.as_deref(), a.composer.text().as_str()), (Some("f1"), "and tests"));
}

/// The task you're writing to goes (deleted elsewhere): the box doesn't turn into the next task's under your fingers.
#[test]
fn a_task_deleted_under_your_reply_keeps_the_text() {
    let mut a = home();
    a.go_row_for_test("f1");
    a.key(key(KeyCode::Enter));
    a.key(ch('i'));
    "half".chars().for_each(|c| drop(a.key(ch(c))));
    a.tasks.rows.remove("f1");
    a.listed(&[]);
    assert_eq!(a.key(ch('y')), Vec::new());
    assert_eq!((a.new_task, a.focus, a.composer.text().as_str()), (true, Zone::Composer, "halfy"), "a letter, not Allow");
}

/// A reply refused because its task went is in New task, the one box left for it; and a reply on its way shows on its
/// own task alone.
#[test]
fn a_reply_refused_after_its_task_went_is_in_new_task() {
    let mut a = home();
    a.go_row_for_test("f1");
    a.key(key(KeyCode::Enter));
    a.key(ch('i'));
    let Some(Effect::Send { local, .. }) = typed(&mut a, "and tests").into_iter().next() else { panic!("not sent") };
    assert!(screen(&a, 160, 48).contains("sending  and tests"));
    a.key(key(KeyCode::Esc));
    a.go_row_for_test("q1");
    assert!(!screen(&a, 160, 48).contains("sending  and tests"));
    a.tasks.rows.remove("f1");
    a.done(Then::Sent(local), Err("the task is gone".into()));
    a.key(key(KeyCode::Esc));
    a.key(ch('n'));
    assert_eq!(a.composer.text(), "and tests");
}

/// Two drafts made one keep each its images: the second's are renumbered after the first's.
#[test]
fn joined_drafts_keep_their_images() {
    let (text, images) =
        super::composer::joined(("a [image 1]", vec!["x".into()]), ("b [image 1] [image 2]", vec!["y".into(), "z".into()]));
    assert_eq!((text.as_str(), images.len()), ("a [image 1]\nb [image 2] [image 3]", 3));
}

/// The question before a merge shows whole, on a wide terminal and a narrow one.
#[test]
fn a_long_question_before_an_action_shows_whole() {
    let mut a = home();
    a.overlay = Some(Overlay::Confirm(format!("Merge #1366? {}", "word ".repeat(16).trim()), "ship.merge".into(), json!({})));
    for w in [160, 44] {
        let s = screen(&a, w, 40);
        assert!(s.matches("word").count() == 16 && s.contains("any key no"), "{s}");
    }
}

/// Before the first task Home says where to begin; a task takes the tips' place.
#[test]
fn home_with_no_task_says_where_to_begin() {
    let mut a = app();
    a.go_home();
    assert!(!screen(&a, 120, 40).contains("your computers: tasks can run"), "there are tasks");
    a.tasks.rows.clear();
    a.go_home();
    let sc = screen(&a, 120, 40);
    assert!(sc.contains("starts a task, and Ctrl-A") && sc.contains("your computers: tasks can run") && sc.contains("every key"), "{sc}");
}
