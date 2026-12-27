//! The app's speed, measured on its real state and screens with a heavy user's data: 5,000 tasks, 12 of them working,
//! and an open task of 200 turns. `cargo run --release --example speed`; a number over its budget exits 1. It draws a
//! desktop window and then a phone. `WISP_SPEED_ROOM=3` gives every budget three times its room, for a shared computer
//! whose clock is noisy (CI): what it catches there is work that grew with the list, not a slow minute.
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

fn event(of: &str, seq: usize, turn: usize) -> Value {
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
    json!({ "id": seq, "seq": seq, "t": 1_790_000_000_000_i64 + i64::try_from(seq).unwrap_or(0), "kind": body["kind"], "turn_id": format!("u{turn:04}"), "session_id": of, "body": body })
}

fn row(e: &str, id: String, v: Value) -> Row {
    Row { e: e.to_owned(), id, v }
}

fn transcript(i: usize) -> Vec<Row> {
    let of = format!("t{i:05}");
    let mut rows = vec![row("session", of.clone(), task(i))];
    let mut seq = 0;
    for t in 0..TURNS {
        let status = if t + 1 == TURNS { "running" } else { "done" };
        let mut v = json!({ "id": format!("u{t:04}"), "idx": t, "session_id": of, "status": status, "prompt": "Make it faster and show me the numbers", "started_at": 1, "body": { "agent": "claude" },
            "answer": "## It is faster\n\nThe sort ran on every keystroke. It runs once per change now.\n\n- 5,000 rows: **2 ms**\n- Before: 41 ms\n\n```rust\nlist.sort_by_key(|r| r.at);\n```" });
        if status == "done" {
            v["ended_at"] = json!(90_000);
        }
        rows.push(row("turn", format!("u{t:04}"), v));
        for _ in 0..20 {
            rows.push(row("event", seq.to_string(), event(&of, seq, t)));
            seq += 1;
        }
    }
    rows
}

/// The app under a stopwatch: what each thing took, against what it may take.
struct Bench {
    rt: Runtime<App>,
    over: bool,
    room: f64,
    size: (f32, f32),
}

const TICK: f64 = 1.0 / 120.0;

fn topic(t: &str) -> Topic {
    Topic::parse(t).unwrap_or_else(|| std::process::exit(2))
}

fn op(topic: Topic, e: &str, id: String, change: Change) -> Vec<News> {
    vec![News::Ops(vec![EntityOp { topic, e: e.to_owned(), id, change }])]
}

impl Bench {
    fn say(&mut self, name: &str, budget: f64, mut took: Vec<f64>) {
        let budget = budget * self.room;
        took.sort_by(f64::total_cmp);
        let at = |p: usize| took[(took.len() * p / 100).min(took.len() - 1)];
        let bad = at(95) > budget;
        self.over |= bad;
        let over = if bad { "  OVER" } else { "" };
        println!("{name:<44} p50 {:>7.2} ms  p95 {:>7.2} ms  budget {budget:>5.1} ms{over}", at(50), at(95));
    }

    /// How long `f` and the frame that shows it took.
    fn time(&mut self, f: impl FnOnce(&mut Runtime<App>)) -> f64 {
        let t = Instant::now();
        f(&mut self.rt);
        self.rt.frame(TICK);
        t.elapsed().as_secs_f64() * 1000.0
    }

    /// The same for news that comes from the wisp.
    fn hear(&mut self, news: Vec<News>) -> f64 {
        self.time(|rt| {
            rt.update(|s, _| {
                s.hear(news);
            });
        })
    }

    fn home(&mut self) {
        let list: Vec<Row> = (0..TASKS).map(|i| row("session", format!("t{i:05}"), task(i))).collect();
        let t = self.time(|_| ());
        self.say("first frame, nothing loaded", 40.0, vec![t]);
        let t = self.hear(vec![News::Snapshot("list".to_owned(), list)]);
        self.say("the list arrives: 5,000 tasks to a frame", 40.0, vec![t]);
        let took = (0..200)
            .map(|i| {
                let ops =
                    serde_json::from_value(json!([{ "op": "replace", "path": "/summary/live", "value": format!("Reading file {i}") }]));
                self.hear(op(topic("list"), "session", format!("t{:05}", i % WORKING), Change::Patch { ops: ops.unwrap_or_default() }))
            })
            .collect();
        self.say("a working task says something, on Home", 4.0, took);
    }

    /// New task with a gradient that moves under it, by hand: beside the same page without.
    fn scene(&mut self) {
        self.rt.window_focus(true);
        self.rt.update(|s, _| s.go(Page::New));
        self.rt.frame(TICK);
        let again = |b: &mut Self| (0..60).map(|_| b.time(|rt| rt.update(|s, _| s.dress()))).collect();
        let took = again(self);
        self.say("New task made again", 4.0, took);
        self.rt.update(|s, _| {
            let g = json!({ "gradient": "linear", "stops": [["#17203f", 0], ["#111111", 0.5], ["#33182c", 1]], "motion": "drift" });
            s.change.styles = json!([{ "plugin": "user.a", "look": { "scenes": { "home": g } } }]);
            s.dress();
        });
        let took = again(self);
        self.say("the same over a moving gradient", 4.0, took);
        let took = (0..60)
            .map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(35));
                self.time(|_| ())
            })
            .collect();
        self.say("a frame in which only the gradient moved", 2.0, took);
    }

    fn task(&mut self) {
        let rows = transcript(0);
        let t = self.time(|rt| {
            rt.update(|s, _| {
                s.go(Page::Task(OPEN.to_owned()));
                s.hear(vec![News::Snapshot(format!("session:{OPEN}"), rows)]);
            });
        });
        self.say("opening a task: 200 turns, 4,000 steps", 30.0, vec![t]);
        for _ in 0..30 {
            self.rt.frame(TICK);
        }
        let took = (TURNS * 20..TURNS * 20 + 200)
            .map(|seq| {
                let v = vec![event(OPEN, seq, TURNS - 1)];
                self.hear(op(topic(&format!("session:{OPEN}")), "event", seq.to_string(), Change::Append { v }))
            })
            .collect();
        self.say("a step arrives in the open task", 8.0, took);
        let (x, y) = (self.size.0 / 2.0, self.size.1 / 2.0);
        let took = (0..240).map(|i| self.time(|rt| rt.wheel_xy(x, y, 0.0, if i < 120 { 90.0 } else { -90.0 }))).collect();
        self.say("scrolling the task, a frame", 8.0, took);
    }

    fn hands(&mut self) {
        self.keys("a key typed, to its frame");
        // the same with the box a plugin shaped, and two buttons of plugins in it
        self.rt.update(|s, _| {
            s.change.styles = json!([{ "plugin": "user.a", "look": { "box": { "corners": 4, "border": { "width": 2 }, "shadow": "deep", "padding": "roomy", "lines": 3,
                "letters": { "size": 17, "font": "serif" }, "hints": { "new": "What now?", "follow": "And then?" } } } }]);
            s.change.drawn = (0..2).map(|n| json!({ "plugin": "user.a", "id": format!("user.a.{n}"), "place": "shell.box", "title": "Checklist", "icon": "clock", "module": "1" })).collect();
            s.dress();
        });
        self.keys("the same in a plugin's box, with two buttons");
        self.rt.update(|s, _| {
            s.change.styles = json!([]);
            s.change.drawn = Vec::new();
            s.dress();
        });
        self.switch();
    }

    fn keys(&mut self, said: &str) {
        self.rt.update(|s, _| s.write(""));
        self.rt.update(|_, tx| tx.focus("prompt", false));
        self.rt.frame(TICK);
        let took = (0..100)
            .map(|i| {
                let c = char::from(b'a' + u8::try_from(i % 26).unwrap_or(0)).to_string();
                self.time(|rt| {
                    rt.key(rune::KeyEvent { key: rune::Key::Text(c.as_str().into()), mods: rune::Mods::default() });
                })
            })
            .collect();
        self.say(said, 4.0, took);
    }

    fn switch(&mut self) {
        let took = (0..60)
            .map(|i| {
                let to = format!("t{:05}", i % 2);
                self.time(|rt| {
                    rt.update(|s, _| s.go(Page::Task(to)));
                })
            })
            .collect();
        self.say("switching tasks, to its frame", 8.0, took);
    }

    /// Four long tasks side by side, all at work.
    fn tiles(&mut self) {
        self.rt.update(|s, _| {
            s.conf.insert(wisp_native::tiles::SHOW.to_owned(), json!({ "value": true }));
            s.go(Page::Task(OPEN.to_owned()));
            (1..4).for_each(|i| s.open_tile(&format!("t{i:05}")));
            s.hear((0..4).map(|i| News::Snapshot(format!("session:t{i:05}"), transcript(i))).collect());
        });
        for _ in 0..30 {
            self.rt.frame(TICK);
        }
        let took = (TURNS * 20..TURNS * 20 + 200)
            .map(|seq| {
                let of = format!("t{:05}", seq % 4);
                let v = vec![event(&of, seq, TURNS - 1)];
                self.hear(op(topic(&format!("session:{of}")), "event", seq.to_string(), Change::Append { v }))
            })
            .collect();
        self.say("a step arrives in one of four side by side", 8.0, took);
        let took = (0..60).map(|i| self.time(|rt| rt.update(|s, _| s.go(Page::Task(format!("t{:05}", i % 4)))))).collect();
        self.say("going from one of the four to another", 8.0, took);
        self.rt.update(|s, _| s.hold_line(0, None));
        let took = (0..120_u8).map(|i| self.time(|rt| rt.update(|s, _| s.pull_line(0, None, f32::from(i))))).collect();
        self.say("pulling the line between two, a frame", 8.0, took);
    }
}

/// Letters no font of ours has, laid out before anything is timed. A window draws at once and puts them right when the
/// system's fonts are read; without one, whatever is laid out first waits for them, and was timed with it: opening a task
/// took 21 ms in one run and 98 in the next.
fn fonts_first() {
    let view = |(): &(), _: &mut rune::Cx<()>| {
        let odd = "\u{2318}\u{2713}\u{2192}\u{1f600}\u{6f22}\u{0e01}";
        rune::col().child(rune::text(odd)).child(rune::text(odd).font(wisp_native::theme::CODE))
    };
    let mut rt = Runtime::new((), view, (400.0, 200.0), Env::new(true, 2.0));
    rt.frame(TICK);
}

fn main() -> ExitCode {
    let room = std::env::var("WISP_SPEED_ROOM").ok().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    let mut over = false;
    let mut done = vec![];
    // as the app does at its start, and it's long done by the time a hand opens a task
    rune::text::prewarm_system_fonts();
    println!("{} font families here", rune::text::installed_families().len());
    fonts_first();
    for (name, size, scale) in [("a desktop window", (1280.0, 820.0), 2.0), ("a phone", (390.0, 844.0), 3.0)] {
        println!("{name}");
        let rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, scale));
        let mut b = Bench { rt, over: false, room, size };
        b.home();
        b.task();
        b.hands();
        if name == "a desktop window" {
            b.tiles();
        }
        done.push((name, b));
    }
    // last: it waits between frames, and what's timed after a wait is slower for it
    for (name, b) in &mut done {
        println!("{name}, with a gradient");
        b.scene();
        over |= b.over;
    }
    if over { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
