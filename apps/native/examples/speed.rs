//! The app's speed, measured on its real state and screens with a heavy user's data: 5,000 tasks, 12 of them working,
//! and an open task of 200 turns. `cargo run --release --example speed`; a number over its budget exits 1.
//!
//! What a frame costs here is everything but the GPU: hearing the news, building the view, layout and paint lists.

#![allow(clippy::print_stdout, reason = "its numbers are what it's for")]

use std::process::ExitCode;
use std::time::Instant;

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::{Change, EntityOp, Row, Topic};

const TASKS: usize = 5_000;
const TURNS: usize = 200;
const WORKING: usize = 12;
const OPEN: &str = "t00000";

fn task(i: usize) -> Value {
    let state = if i < WORKING {
        "running"
    } else if i < 40 {
        "waiting"
    } else if i < 400 {
        "review"
    } else {
        "done"
    };
    let at = 1_790_000_000_000_i64 + i64::try_from(i).unwrap_or(0) * 1000;
    json!({ "id": format!("t{i:05}"), "agent": "claude", "state": state, "title": format!("Task {i}: make the list render only what is on screen"), "created_at": at, "updated_at": at,
        "body": { "cwd": format!("/code/project-{}", i % 12), "mode": "auto" },
        "summary": { "project": format!("project-{}", i % 12), "status": state, "preview": "The list draws only the rows on screen now.", "live": "Editing src/list.rs" } })
}

fn event(seq: usize, turn: usize) -> Value {
    let body = match seq % 4 {
        0 => {
            json!({ "kind": "text", "text": "The slow part is the **sort**. I'll measure it with `cargo bench` before I change anything, then compare." })
        }
        1 => {
            json!({ "kind": "tool", "tool": "run", "label": "Running tests", "callId": format!("c{seq}"), "detail": "cargo test -p list" })
        }
        2 => json!({ "kind": "tool_output", "callId": format!("c{}", seq - 1), "text": "ok. 41 passed" }),
        _ => json!({ "kind": "tool", "tool": "edit", "label": "Editing src/list.rs", "callId": format!("c{seq}"), "file": "src/list.rs" }),
    };
    json!({ "id": seq, "seq": seq, "t": 1_790_000_000_000_i64 + i64::try_from(seq).unwrap_or(0), "kind": body["kind"], "turn_id": format!("u{turn:04}"), "session_id": OPEN, "body": body })
}

fn row(e: &str, id: String, v: Value) -> Row {
    Row { e: e.to_owned(), id, v }
}

fn transcript() -> Vec<Row> {
    let mut rows = vec![row("session", OPEN.to_owned(), task(0))];
    let mut seq = 0;
    for t in 0..TURNS {
        let status = if t + 1 == TURNS { "running" } else { "done" };
        let mut v = json!({ "id": format!("u{t:04}"), "idx": t, "session_id": OPEN, "status": status, "prompt": "Make it faster and show me the numbers", "started_at": 1, "body": { "agent": "claude" },
            "answer": "## It is faster\n\nThe sort ran on every keystroke. It runs once per change now.\n\n- 5,000 rows: **2 ms**\n- Before: 41 ms\n\n```rust\nlist.sort_by_key(|r| r.at);\n```" });
        if status == "done" {
            v["ended_at"] = json!(90_000);
        }
        rows.push(row("turn", format!("u{t:04}"), v));
        for _ in 0..20 {
            rows.push(row("event", seq.to_string(), event(seq, t)));
            seq += 1;
        }
    }
    rows
}

struct Budget {
    name: &'static str,
    ms: f64,
}

fn main() -> ExitCode {
    let mut over = false;
    let mut say = |b: &Budget, mut took: Vec<f64>| {
        took.sort_by(f64::total_cmp);
        let at = |p: usize| took[(took.len() * p / 100).min(took.len() - 1)];
        let bad = at(95) > b.ms;
        over |= bad;
        println!(
            "{:<44} p50 {:>7.2} ms  p95 {:>7.2} ms  budget {:>5.1} ms{}",
            b.name,
            at(50),
            at(95),
            b.ms,
            if bad { "  OVER" } else { "" }
        );
    };
    let time = |f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        t.elapsed().as_secs_f64() * 1000.0
    };
    let tick = 1.0 / 120.0;
    let list: Vec<Row> = (0..TASKS).map(|i| row("session", format!("t{i:05}"), task(i))).collect();
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, (1280.0, 820.0), Env::new(true, 2.0));
    say(
        &Budget { name: "first frame, nothing loaded", ms: 40.0 },
        vec![time(&mut || {
            rt.frame(0.0);
        })],
    );

    let mut news = Some(vec![News::Snapshot("list".to_owned(), list)]);
    say(
        &Budget { name: "the list arrives: 5,000 tasks to a frame", ms: 40.0 },
        vec![time(&mut || {
            rt.update(|s, _| {
                s.hear(news.take().unwrap_or_default());
            });
            rt.frame(tick);
        })],
    );

    let topic = |t: &str| Topic::parse(t).unwrap_or_else(|| std::process::exit(2));
    let took = (0..200)
        .map(|i| {
            let id = format!("t{:05}", i % WORKING);
            let op = EntityOp {
                topic: topic("list"),
                e: "session".to_owned(),
                id,
                change: Change::Patch {
                    ops: serde_json::from_value(
                        json!([{ "op": "replace", "path": "/summary/live", "value": format!("Reading file {i}") }]),
                    )
                    .unwrap_or_default(),
                },
            };
            let mut op = Some(op);
            time(&mut || {
                rt.update(|s, _| {
                    s.hear(vec![News::Ops(op.take().into_iter().collect())]);
                });
                rt.frame(tick);
            })
        })
        .collect();
    say(&Budget { name: "a working task says something, on Home", ms: 4.0 }, took);

    let mut rows = Some(transcript());
    say(
        &Budget { name: "opening a task: 200 turns, 4,000 steps", ms: 30.0 },
        vec![time(&mut || {
            rt.update(|s, _| {
                s.go(Page::Task(OPEN.to_owned()));
                s.hear(vec![News::Snapshot(format!("session:{OPEN}"), rows.take().unwrap_or_default())]);
            });
            rt.frame(tick);
        })],
    );
    for _ in 0..30 {
        rt.frame(tick);
    }

    let mut seq = TURNS * 20;
    let took = (0..200)
        .map(|_| {
            let op = EntityOp {
                topic: topic(&format!("session:{OPEN}")),
                e: "event".to_owned(),
                id: seq.to_string(),
                change: Change::Append { v: vec![event(seq, TURNS - 1)] },
            };
            seq += 1;
            let mut op = Some(op);
            time(&mut || {
                rt.update(|s, _| {
                    s.hear(vec![News::Ops(op.take().into_iter().collect())]);
                });
                rt.frame(tick);
            })
        })
        .collect();
    say(&Budget { name: "a step arrives in the open task", ms: 8.0 }, took);

    rt.update(|_, tx| tx.focus("prompt", false));
    rt.frame(tick);
    let took = (0..100)
        .map(|i| {
            let c = char::from(b'a' + u8::try_from(i % 26).unwrap_or(0)).to_string();
            time(&mut || {
                rt.key(rune::KeyEvent { key: rune::Key::Text(c.as_str().into()), mods: rune::Mods::default() });
                rt.frame(tick);
            })
        })
        .collect();
    say(&Budget { name: "a key typed, to its frame", ms: 4.0 }, took);

    let took = (0..60)
        .map(|i| {
            let to = format!("t{:05}", i % 2);
            time(&mut || {
                rt.update(|s, _| s.go(Page::Task(to.clone())));
                rt.frame(tick);
            })
        })
        .collect();
    say(&Budget { name: "switching tasks, to its frame", ms: 8.0 }, took);
    if over { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
