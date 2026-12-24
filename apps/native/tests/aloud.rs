//! Every page, read the way a screen reader does: what you can press has a name that holds the words on it, takes the
//! keyboard, is big enough to hit, and its text stands out from what's behind it (WCAG 2.2 AA), light and dark, at a
//! computer's width and a phone's. The rules are Rune's own audit.

#![allow(clippy::unwrap_used, reason = "a test")]

use rune::{A11yAuditOptions, Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::panel::Tab;
use wisp_native::settings::PARTS;
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

const OPEN: &str = "t0";

/// What a plugin puts in every prompt box (ADR-0237): one button that opens a card, and one that doesn't.
fn buttons(rt: &mut Runtime<App>) {
    rt.update(|s, _| {
        s.change.drawn = (0..2).map(|n| json!({ "plugin": "user.a", "id": format!("user.a.{n}"), "place": "shell.box", "title": if n == 0 { "Checklist" } else { "Count words" },
            "icon": "clock", "module": "1", "silent": n == 0, "reads": n == 1 })).collect();
        s.dress();
    });
}

fn task(i: usize, state: &str) -> Value {
    let agent = if i.is_multiple_of(2) { "claude" } else { "codex" };
    json!({ "id": format!("t{i}"), "agent": agent, "state": state, "title": format!("Task {i}: draw only what's on screen"),
        "created_at": 1, "updated_at": 2, "body": { "cwd": "/code/web", "mode": "auto" },
        "summary": { "project": "web", "status": state, "preview": "It draws only the rows on screen now.", "live": "Editing src/list.rs", "changed": { "plus": 12, "minus": 3 } } })
}

fn row(e: &str, id: &str, v: Value) -> Row {
    Row { e: e.to_owned(), id: id.to_owned(), v }
}

fn list() -> Vec<Row> {
    let states = ["review", "running", "waiting", "error", "review", "done"];
    states.iter().enumerate().map(|(i, s)| row("session", &format!("t{i}"), task(i, s))).collect()
}

fn talk() -> Vec<Row> {
    let step = json!({ "kind": "tool", "tool": "run", "label": "Running tests", "callId": "c1", "detail": "cargo test" });
    vec![
        row("session", OPEN, task(0, "review")),
        row(
            "turn",
            "u1",
            json!({ "id": "u1", "idx": 0, "session_id": OPEN, "status": "done", "prompt": "Make it faster", "started_at": 1, "ended_at": 9000, "body": { "agent": "claude" },
            "answer": "## It is faster\n\nThe sort ran on every key. Now [`src/list.rs`](src/list.rs) sorts once.\n\n```rust\nlist.sort();\n```",
            "presentation": { "blocks": [
                { "type": "actions", "items": [{ "label": "Commit and open a PR", "reply": "Commit this and open a PR" }, { "label": "Start the app", "command": "npm run dev" }] },
                { "type": "next", "items": ["Always show the numbers, not only while ⌘ is held", { "label": "Ctrl on Windows and Linux", "reply": "Show Ctrl there" }] },
            ] } }),
        ),
        row("event", "1", json!({ "id": 1, "seq": 1, "t": 2, "kind": "tool", "turn_id": "u1", "session_id": OPEN, "body": step })),
    ]
}

fn pages() -> Vec<Page> {
    let mut all = vec![Page::New, Page::Task(OPEN.to_owned()), Page::Crew, Page::Scheduled, Page::Later, Page::Settled, Page::Stuff];
    all.extend(PARTS.iter().flat_map(|g| g.iter()).map(|p| Page::Settings(p.0)));
    all
}

fn wrong(dark: bool, size: (f32, f32)) -> Vec<String> {
    let mut out = Vec::new();
    walk(dark, size, |rt, name| {
        let found = rt.a11y_audit_with(&A11yAuditOptions::new().with_contrast(true));
        out.extend(found.into_iter().map(|x| format!("{name}: {} {:?} {}: {}", x.role, x.key, x.rule, x.detail)));
    });
    out
}

/// Every page, and what opens over one, handed to `look`.
fn walk(dark: bool, size: (f32, f32), mut look: impl FnMut(&mut Runtime<App>, &str)) {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(dark, 2.0));
    rt.frame(0.02);
    rt.update(|s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), list())]);
    });
    buttons(&mut rt);
    for page in pages() {
        let name = format!("{page:?}");
        rt.update(|s, _| {
            s.go(page);
            s.hear(vec![News::Snapshot(format!("session:{OPEN}"), talk())]);
        });
        for _ in 0..90 {
            rt.frame(0.02);
        }
        look(&mut rt, &name);
    }
    // what opens over a page
    let mut over = |rt: &mut Runtime<App>, name: &str| {
        for _ in 0..60 {
            rt.frame(0.02);
        }
        look(rt, name);
    };
    rt.update(App::open_find);
    over(&mut rt, "Search");
    rt.update(|s, _| {
        s.find = None;
        s.go(Page::New);
        s.press_box("user.a.1", false);
    });
    over(&mut rt, "The card of a plugin's button");
    rt.update(|s, tx| {
        s.find = None;
        s.go(Page::Crew);
        s.new_member(&json!({ "agent": "claude" }), None, tx);
    });
    over(&mut rt, "A form");
    rt.update(|s, _| {
        s.sheet = None;
        s.go(Page::Task(OPEN.to_owned()));
        s.panel.tab = Some(Tab::Review);
    });
    over(&mut rt, "Review");
    // a page and a small app in an answer, each under its cover
    rt.update(|s, _| {
        s.panel.tab = None;
        let mut said = talk();
        said[1].v["presentation"] = json!({ "blocks": [
            { "type": "preview", "url": "http://localhost:1/", "title": "The new list", "device": "mobile", "caption": "Scroll it" },
            { "type": "app", "title": "Pick a colour", "html": "<h1>Pick</h1><button>Blue</button>" },
        ] });
        s.hear(vec![News::Snapshot(format!("session:{OPEN}"), said)]);
    });
    over(&mut rt, "Covers");
    // whose task it is, beside their face
    rt.update(|s, _| {
        s.crew = vec![json!({ "id": "m1", "name": "Ada", "role": "Reviews what's ready", "agent": "claude" })];
        s.nav.card = Some("m1".to_owned());
        s.nav.only = Some("m1".to_owned());
    });
    over(&mut rt, "A member's card");
}

/// The lists over the box, and what waits for a working task: many rows, one under the other.
fn lists(size: (f32, f32), mut look: impl FnMut(&mut Runtime<App>, &str)) {
    use wisp_native::state::Pop;
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    rt.frame(0.02);
    buttons(&mut rt);
    let queue: Vec<Value> = ["Then the docs", "Then ship it"].iter().map(|x| json!({ "id": x, "text": x })).collect();
    let mut busy = task(0, "running");
    busy["queue"] = json!(queue);
    rt.update(move |s, _| {
        let mut all = list();
        all[0].v = busy.clone();
        s.hear(vec![News::Snapshot("list".to_owned(), all)]);
        s.go(Page::Task(OPEN.to_owned()));
        let mut said = talk();
        said[0].v = busy.clone();
        said[1].v["status"] = json!("running");
        s.hear(vec![News::Snapshot(format!("session:{OPEN}"), said)]);
    });
    let mut on = |rt: &mut Runtime<App>, name: &str| {
        for _ in 0..40 {
            rt.frame(0.02);
        }
        look(rt, name);
    };
    on(&mut rt, "A working task");
    for pop in [Pop::Mode, Pop::Place, Pop::Plus, Pop::Agent] {
        rt.update(move |s, tx| s.open_pop(pop, tx));
        on(&mut rt, &format!("{pop:?}"));
    }
    rt.update(|s, tx| {
        s.pop = None;
        s.go(Page::New);
        s.open_pop(Pop::Project, tx);
    });
    on(&mut rt, "Project");
}

#[test]
fn every_page_can_be_heard_and_pressed() {
    let looks = [(false, (1280.0, 820.0)), (true, (1280.0, 820.0)), (false, (390.0, 820.0)), (true, (390.0, 820.0))];
    let runs = looks.map(|(dark, size)| (dark, size, std::thread::spawn(move || wrong(dark, size))));
    for (dark, size, run) in runs {
        let bad = run.join().unwrap();
        assert!(bad.is_empty(), "dark {dark}, {size:?}:\n{}", bad.join("\n"));
    }
}

/// What lights up under the pointer, drawn as its own shape: a row, a button, a tab.
fn lights(e: &rune::ElementInfo) -> bool {
    e.radius >= 4.0 && !e.exiting && matches!(e.role, "button" | "menuitem" | "menuitemradio" | "tab" | "option" | "radio" | "link")
}

/// Two things to press whose shapes touch: pointing at one draws its fill against the other.
fn touching(rt: &Runtime<App>, name: &str, out: &mut Vec<String>) {
    let all = rt.elements();
    let inside = |mut i: usize, of: usize| loop {
        match all[i].parent {
            Some(p) if p == of => return true,
            Some(p) => i = p,
            None => return false,
        }
    };
    let over: Vec<usize> = (0..all.len())
        .filter(|i| all[*i].role == "dialog" || matches!(all[*i].key.as_deref(), Some("pop" | "offered" | "find" | "box-card")))
        .collect();
    let each: Vec<usize> = (0..all.len()).filter(|i| lights(&all[*i]) && all[*i].visible[3] > 1.0).collect();
    for (n, &a) in each.iter().enumerate() {
        for &b in &each[n + 1..] {
            // what floats over the page (a list, a menu, a form) touches nothing on it
            let floats = |i: usize| over.iter().any(|o| inside(i, *o));
            if floats(a) != floats(b) || inside(a, b) || inside(b, a) || all[a].raised != all[b].raised {
                continue;
            }
            let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (all[a].rect, all[b].rect);
            let apart = [(bx - ax - aw).max(ax - bx - bw), (by - ay - ah).max(ay - by - bh)];
            // side by side, or one over the other: never a corner, never something that floats over the page
            let (x, y) = (apart[0], apart[1]);
            if (-1.0..1.9).contains(&y) && x < -8.0 || (-1.0..1.9).contains(&x) && y < -8.0 {
                let say = |i: usize| all[i].key.clone().or_else(|| all[i].label.clone()).unwrap_or_default();
                out.push(format!("{name}: {:?} and {:?} are {:.1} apart", say(a), say(b), x.max(y)));
            }
        }
    }
}

#[test]
fn what_lights_up_under_the_pointer_stands_apart() {
    let runs = [(1280.0, 820.0), (390.0, 820.0)].map(|size| {
        std::thread::spawn(move || {
            let mut bad = Vec::new();
            walk(true, size, |rt, name| touching(rt, name, &mut bad));
            lists(size, |rt, name| touching(rt, name, &mut bad));
            bad
        })
    });
    let mut bad: Vec<String> = runs.into_iter().flat_map(|r| r.join().unwrap()).collect();
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{} touch:\n{}", bad.len(), bad.join("\n"));
}
