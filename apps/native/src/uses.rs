//! What a task takes of its computer: memory, processor, its folder on the disk, what it has running and the commands it
//! ran. Read again every few seconds while its Resources tab is on the page, and only then.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::{Value, json};
use wisp_view::model::{Transcript, s};

use crate::panel::Tab;
use crate::state::{App, now_ms};
use crate::sys::Instant;

const EVERY: Duration = Duration::from_secs(5);
/// What a command sent to the background answers with, at once.
const BEHIND: &str = "Command running in background";
/// The runtime's step once a turn's background work is over (`waiting_step`).
const NONE_LEFT: &str = "Background work finished";
/// The commands kept, the newest first.
const MOST: usize = 150;

#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub pid: i64,
    pub command: String,
    pub memory: f64,
    /// percent of one core
    pub cpu: f64,
    pub since: i64,
    /// the agent itself: stopping the task stops it
    pub agent: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ran {
    pub key: String,
    pub command: String,
    /// what its agent said it's for
    pub what: String,
    pub at: i64,
    pub took: Option<i64>,
    pub running: bool,
}

/// A task's part of what its computer said.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Uses {
    pub on: Vec<Proc>,
    /// what finished runs left behind
    pub left: Vec<Proc>,
    pub memory: f64,
    pub cpu: f64,
    /// everything, the few biggest of which are in `on`
    pub count: usize,
    pub folder: Option<f64>,
    /// what of the folder a build makes again
    pub build: f64,
    /// what listens on a port
    pub servers: Vec<crate::activity::Server>,
    /// something works in the folder
    pub busy: bool,
    pub cores: f64,
    pub all_memory: f64,
    pub all_disk: f64,
}

/// The folder a task works in, as `worktrees.folder` says it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Folder {
    pub bytes: Option<f64>,
    pub build: f64,
    /// a worktree of its own, not the project's folder
    pub own: bool,
    pub measuring: bool,
}

impl Folder {
    #[must_use]
    pub fn of(v: &Value) -> Self {
        let is = |k: &str| v.get(k) == Some(&Value::Bool(true));
        Self { bytes: v.get("bytes").and_then(Value::as_f64), build: num(v, "build"), own: is("own"), measuring: is("measuring") }
    }
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn int(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(Value::as_i64)
}

fn proc(v: &Value) -> Proc {
    Proc {
        pid: int(v, "pid").unwrap_or(0),
        command: s(v, "command").to_owned(),
        memory: num(v, "rss"),
        cpu: num(v, "cpu"),
        since: int(v, "since").unwrap_or(0),
        agent: v.get("root") == Some(&Value::Bool(true)),
    }
}

impl Uses {
    /// The task's share of `machine.read`.
    #[must_use]
    pub fn of(m: &Value, id: &str) -> Self {
        let list = |k: &str| m.get(k).and_then(Value::as_array).into_iter().flatten();
        let run = list("tasks").find(|x| s(x, "id") == id);
        let folder = list("folders").find(|x| s(x, "id") == id);
        let left: Vec<Proc> = list("leftovers").filter(|x| s(x, "task") == id).map(proc).collect();
        let on: Vec<Proc> = run.and_then(|r| r.get("list")).and_then(Value::as_array).into_iter().flatten().map(proc).collect();
        let of_run = |k: &str| run.map_or(0.0, |r| num(r, k));
        let sized = folder.and_then(|f| f.get("bytes")).or_else(|| run.and_then(|r| r.get("worktreeBytes")));
        Self {
            memory: of_run("rss") + left.iter().map(|p| p.memory).sum::<f64>(),
            cpu: of_run("cpu") + left.iter().map(|p| p.cpu).sum::<f64>(),
            count: run.and_then(|r| int(r, "procs")).and_then(|n| usize::try_from(n).ok()).unwrap_or(0).max(on.len()),
            folder: sized.and_then(Value::as_f64),
            build: folder.map_or(0.0, |f| num(f, "build")),
            busy: run.is_some() || folder.is_some_and(|f| f.get("busy") == Some(&Value::Bool(true))),
            cores: m.pointer("/cpu/cores").and_then(Value::as_f64).unwrap_or(1.0).max(1.0),
            all_memory: m.pointer("/mem/total").and_then(Value::as_f64).unwrap_or(0.0),
            all_disk: m.pointer("/disk/total").and_then(Value::as_f64).unwrap_or(0.0),
            servers: crate::activity::servers(m, id),
            on,
            left,
        }
    }

    /// Its part of all the processor there is, 0 to 1.
    #[must_use]
    pub fn processor(&self) -> f64 {
        (self.cpu / (self.cores * 100.0)).clamp(0.0, 1.0)
    }
}

/// When each call ended, by its id: its output or its error is a step of its own. A command sent to the background
/// answers at once and goes on: it ends when a later step says no background work is left (or with its turn).
fn ends(o: &Transcript) -> HashMap<&str, i64> {
    let (mut ends, mut behind, mut idle) = (HashMap::new(), Vec::new(), HashMap::<&str, (i64, i64)>::new());
    for v in o.of("event") {
        let Some(b) = v.get("body") else { continue };
        let (turn, seq, t) = (s(v, "turn_id"), int(v, "seq").unwrap_or(0), int(v, "t").unwrap_or(0));
        match s(b, "kind") {
            "tool_output" if s(b, "text").starts_with(BEHIND) => behind.push((s(b, "callId"), turn, seq)),
            "tool_output" | "tool_error" if !s(b, "callId").is_empty() => {
                ends.insert(s(b, "callId"), t);
            }
            "tool" if s(b, "tool") == "background" && s(b, "label").starts_with(NONE_LEFT) => {
                let last = idle.entry(turn).or_insert((seq, t));
                *last = (*last).max((seq, t));
            }
            _ => {}
        }
    }
    for (call, turn, seq) in behind {
        if let Some((_, t)) = idle.get(turn).filter(|x| x.0 > seq) {
            ends.insert(call, *t);
        }
    }
    ends
}

/// The shell commands it ran, the newest first.
#[must_use]
pub fn ran(o: &Transcript) -> Vec<Ran> {
    let now = o.running().map(|t| s(&t, "id").to_owned());
    let ends = ends(o);
    let mut all: Vec<(i64, Ran)> = o
        .of("event")
        .filter_map(|v| {
            let b = v.get("body")?;
            let command = s(b, "detail").trim();
            if s(b, "kind") != "tool" || s(b, "tool") != "run" || command.is_empty() {
                return None;
            }
            let what = [s(b, "title"), s(b, "label")].into_iter().find(|x| !x.trim().is_empty()).unwrap_or_default().trim();
            let (at, seq, end) = (int(v, "t").unwrap_or(0), int(v, "seq").unwrap_or(0), ends.get(s(b, "callId")).copied());
            Some((
                seq,
                Ran {
                    key: format!("{}:{seq}", s(v, "turn_id")),
                    command: command.to_owned(),
                    what: if what == command { String::new() } else { what.to_owned() },
                    at,
                    took: end.filter(|_| at > 0).map(|e| (e - at).max(0)),
                    running: end.is_none() && now.as_deref() == Some(s(v, "turn_id")),
                },
            ))
        })
        .collect();
    all.sort_by_key(|x| std::cmp::Reverse((x.1.at, x.0)));
    all.into_iter().take(MOST).map(|x| x.1).collect()
}

/// 800 ms, 12 s, 3 min.
#[must_use]
pub fn took(ms: i64) -> String {
    match ms {
        ..1_000 => format!("{} ms", ms.max(1)),
        1_000..60_000 => format!("{} s", (ms + 500) / 1_000),
        _ => format!("{} min", (ms + 30_000) / 60_000),
    }
}

/// What the tab last read.
#[derive(Debug, Default)]
pub struct Tally {
    pub task: String,
    pub now: Option<Uses>,
    /// its folder, once its wisp answered
    pub folder: Option<Folder>,
    pub ran: Vec<Ran>,
    /// why nothing could be read
    pub bad: String,
    /// every command, not only the newest few
    pub all: bool,
    /// its build output goes
    pub clearing: bool,
    asked: Option<Instant>,
    busy: bool,
}

impl Tally {
    /// The task's folder: as measured for it, else as the computer's own look has it (worktrees only, and all an older
    /// wisp says).
    #[must_use]
    pub fn place(&self) -> Option<Folder> {
        let said = self.folder?;
        let looked =
            self.now.as_ref().and_then(|u| u.folder.map(|b| Folder { bytes: Some(b), build: u.build, own: true, measuring: false }));
        Some(if said.bytes.is_some() { said } else { looked.unwrap_or(said) })
    }
}

impl App {
    /// Opens a task on what it uses.
    pub fn show_resources(&mut self, id: &str) {
        self.go(crate::state::Page::Task(id.to_owned()));
        self.show(Some(Tab::Uses));
    }

    /// Reads it when it's time to: at once for a task just opened. True: something to draw.
    pub fn uses_due(&mut self) -> bool {
        if self.panel.tab != Some(Tab::Uses) && !self.panel.activity {
            return false;
        }
        let Some(id) = self.open.as_ref().map(|o| o.task.clone()) else { return false };
        let new = self.uses.task != id;
        if new {
            self.uses = Tally { task: id.clone(), ..Tally::default() };
        }
        if self.uses.busy || self.uses.asked.is_some_and(|t| t.elapsed() < EVERY) {
            return new;
        }
        (self.uses.asked, self.uses.busy) = (Some(Instant::now()), true);
        let is = self.open.as_ref().map_or_default(ran);
        let moved = std::mem::replace(&mut self.uses.ran, is) != self.uses.ran;
        let of = id.clone();
        self.then(&id, "worktrees.folder", json!({ "id": id }), move |me, r| {
            if me.uses.task == of {
                me.uses.folder = Some(r.map_or_else(|_| Folder::default(), |v| Folder::of(&v)));
            }
        });
        let of = id.clone();
        self.then(&id, "machine.read", json!({}), move |me, r| {
            if me.uses.task != of {
                return;
            }
            me.uses.busy = false;
            match r {
                Ok(m) => {
                    me.uses.now = Some(Uses::of(&m, &of));
                    me.uses.bad.clear();
                }
                Err(e) => me.uses.bad = e,
            }
            me.link.wake_in(EVERY.as_secs());
        });
        new || moved
    }

    /// Stops processes of the task on the page: their rows go at once, and come back if they wouldn't.
    pub fn stop_procs(&mut self, pids: &[i64]) {
        let Some(u) = &mut self.uses.now else { return };
        for list in [&mut u.on, &mut u.left] {
            list.retain(|p| !pids.contains(&p.pid));
        }
        u.servers.retain(|x| !pids.contains(&x.pid));
        let id = self.uses.task.clone();
        self.then(&id, "machine.stop", json!({ "pids": pids }), |me, r| {
            if let Err(e) = r {
                me.say(e);
            }
            me.uses.asked = None;
        });
    }

    /// Deletes what a build makes again in the task's folder.
    pub fn clear_build(&mut self) {
        self.uses.clearing = true;
        let id = self.uses.task.clone();
        self.then(&id, "worktrees.clean", json!({ "ids": [id], "build": true }), |me, r| {
            me.uses.clearing = false;
            me.uses.asked = None;
            me.say(match r {
                Ok(_) => "Build output deleted".to_owned(),
                Err(e) => e,
            });
        });
    }

    /// How long ago one started, in words.
    #[must_use]
    pub fn since(at: i64) -> String {
        if at <= 0 || now_ms() - at < 60_000 { "just started".to_owned() } else { format!("for {}", crate::ui::ago(at)) }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::float_cmp, reason = "tests")]
    use super::*;
    use wisp_protocol::Row;

    #[test]
    fn a_folder_is_as_measured_else_as_the_computer_looked() {
        let said = Folder::of(&json!({ "bytes": 16e9, "build": 9e9, "own": false, "measuring": false }));
        assert_eq!(said, Folder { bytes: Some(16e9), build: 9e9, own: false, measuring: false });
        let looked = Uses { folder: Some(4e9), build: 3e9, ..Uses::default() };
        let of = |folder, now| Tally { folder, now, ..Tally::default() }.place();
        assert_eq!(of(None, Some(looked.clone())), None, "not asked yet");
        assert_eq!(of(Some(said), Some(looked.clone())), Some(said));
        let first = Folder::of(&json!({ "bytes": null, "build": null, "own": true, "measuring": true }));
        assert_eq!(of(Some(first), Some(looked)).unwrap().bytes, Some(4e9));
        assert!(of(Some(first), None).unwrap().measuring);
        assert_eq!(of(Some(Folder::default()), None), Some(Folder::default()), "a folder nobody measures");
    }

    #[test]
    fn a_task_reads_only_its_own_part() {
        let m = json!({
            "cpu": { "cores": 8 }, "mem": { "total": 16e9 }, "disk": { "total": 1e12 },
            "tasks": [
                { "id": "a", "rss": 3e9, "cpu": 200.0, "procs": 40, "worktreeBytes": 5, "list": [
                    { "pid": 1, "command": "claude -p", "rss": 1e9, "cpu": 10.0, "since": 5, "root": true },
                    { "pid": 2, "command": "node dev.js", "rss": 2e9, "cpu": 190.0, "since": 6, "root": false } ] },
                { "id": "b", "rss": 9e9, "cpu": 1.0, "procs": 1, "list": [] } ],
            "leftovers": [{ "pid": 7, "command": "vite", "rss": 1e9, "cpu": 0.0, "task": "a", "since": 1 },
                { "pid": 8, "command": "vite", "rss": 1e9, "cpu": 0.0, "task": null, "since": 1 }],
            "folders": [{ "id": "a", "bytes": 4e9, "build": 3e9, "busy": true }],
        });
        let u = Uses::of(&m, "a");
        assert_eq!((u.memory, u.cpu, u.count, u.folder, u.build, u.busy), (4e9, 200.0, 40, Some(4e9), 3e9, true));
        assert_eq!((u.on.len(), u.left.len(), u.on[0].agent, u.processor()), (2, 1, true, 0.25));
        let gone = Uses::of(&m, "z");
        assert_eq!((gone.memory, gone.folder, gone.count, gone.busy), (0.0, None, 0, false));
        assert_eq!(Uses::of(&Value::Null, "a").on, vec![]);
    }

    #[test]
    fn its_commands_are_the_newest_first_with_what_they_took() {
        let mut o = Transcript::new("a");
        let row = |seq: i64, turn: &str, body: Value| Row {
            e: "event".into(),
            id: format!("{turn}:{seq}"),
            v: json!({ "seq": seq, "turn_id": turn, "t": 1_000 * seq, "body": body }),
        };
        o.snapshot(vec![
            Row { e: "turn".into(), id: "t1".into(), v: json!({ "id": "t1", "idx": 0, "status": "done" }) },
            Row { e: "turn".into(), id: "t2".into(), v: json!({ "id": "t2", "idx": 1, "status": "running" }) },
            row(1, "t1", json!({ "kind": "tool", "tool": "run", "detail": "npm test", "label": "Run the tests", "callId": "c1" })),
            row(2, "t1", json!({ "kind": "tool", "tool": "run", "detail": "" })),
            row(3, "t1", json!({ "kind": "tool", "tool": "read", "detail": "a.rs" })),
            row(4, "t2", json!({ "kind": "tool", "tool": "run", "detail": "cargo build", "label": "cargo build", "callId": "c4" })),
            row(13, "t1", json!({ "kind": "tool_output", "callId": "c1", "text": "ok" })),
        ]);
        let r = ran(&o);
        assert_eq!(r.iter().map(|x| x.command.as_str()).collect::<Vec<_>>(), ["cargo build", "npm test"]);
        assert_eq!((r[0].running, r[0].what.as_str(), r[0].took), (true, "", None));
        assert_eq!((r[1].running, r[1].what.as_str(), r[1].took), (false, "Run the tests", Some(12_000)));
        assert_eq!([took(0), took(800), took(12_400), took(200_000)], ["1 ms", "800 ms", "12 s", "3 min"]);
    }

    #[test]
    fn a_command_stops_running_when_it_ends_not_when_its_turn_does() {
        let row = |seq: i64, body: Value| Row {
            e: "event".into(),
            id: format!("t:{seq}"),
            v: json!({ "seq": seq, "turn_id": "t", "t": 1_000 * seq, "body": body }),
        };
        let run = |seq: i64, call: &str| row(seq, json!({ "kind": "tool", "tool": "run", "detail": call, "callId": call }));
        let mut o = Transcript::new("a");
        let mut rows = vec![
            Row { e: "turn".into(), id: "t".into(), v: json!({ "id": "t", "idx": 0, "status": "running" }) },
            run(1, "ends"),
            run(2, "fails"),
            run(3, "behind"),
            run(4, "at work"),
            row(5, json!({ "kind": "tool_output", "callId": "ends", "text": "" })),
            row(6, json!({ "kind": "tool_error", "callId": "fails", "text": "exit 1" })),
            row(7, json!({ "kind": "tool_output", "callId": "behind", "text": "Command running in background with ID: b1." })),
        ];
        let running = |o: &Transcript| ran(o).into_iter().filter(|r| r.running).map(|r| r.command).collect::<Vec<_>>();
        o.snapshot(rows.clone());
        assert_eq!(running(&o), ["at work", "behind"]);
        rows.push(row(9, json!({ "kind": "tool", "tool": "background", "label": "Background work finished, wrapping up" })));
        o.snapshot(rows);
        assert_eq!(running(&o), ["at work"]);
        assert_eq!(ran(&o).iter().map(|r| r.took).collect::<Vec<_>>(), [None, Some(6_000), Some(4_000), Some(4_000)]);
    }
}
