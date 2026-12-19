//! A task seen live from the terminal (ADR-0022): the rows of its topic (`session:<id>`: the session,
//! its turns, the event log) in, what to print out. Activity lines as the run goes, the answer drawn
//! with the block renderers when a turn ends, and the question or approval it waits on. Sans-IO: the
//! host feeds sync's snapshots and ops in and does the reading and writing.

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;
use wisp_cli_api::Style;
use wisp_protocol::{Change, EntityOp, Row, apply_patch};

use crate::blocks::Renderers;
use crate::term::{GREEN, RED, YELLOW, paint};

pub use crate::attach_feed::BACKLOG;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// an activity or status line
    Line(String),
    /// "… thinking": shown only while it's the newest line; a terminal draws the next line over it, so a run reads
    /// thinking, then its phrase, then thinking again, never a column of old "thinking" lines
    Thinking(String),
    /// the answer of a turn, drawn
    Answer(Vec<String>),
    /// the task waits on the user: a question or an approval, with its choices
    Ask { id: String, question: String, options: Vec<String> },
    /// the question was answered (here or elsewhere)
    Answered,
    /// no turn is running any more: the task's state (`review`, `done`, `error`, `waiting`)
    Idle { state: String },
}

#[derive(Debug, Default)]
pub struct View {
    task: String,
    /// (entity, id) → the row's value
    rows: BTreeMap<(String, String), Value>,
    /// the turns' steps as the chat feed prints them (ADR-0221)
    feed: crate::attach_feed::Printed,
    answered: HashSet<String>,
    ask: Option<String>,
    idle: Option<String>,
    started: bool,
    /// launched from this terminal just now: every step from the start, not the backlog of an attach
    fresh: bool,
    session: Value,
}

fn st<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn body(v: &Value) -> &Value {
    v.get("body").unwrap_or(v)
}

/// A store row as one object: its columns (`state`, `title`, `seq`) with its JSON `body` over them.
fn merged(v: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(o) = v.as_object() {
        for (k, x) in o.iter().filter(|(k, _)| *k != "body" && *k != "summary") {
            out.insert(k.clone(), x.clone());
        }
    }
    if let Some(b) = v.get("body").and_then(Value::as_object) {
        for (k, x) in b {
            out.entry(k.clone()).or_insert_with(|| x.clone());
        }
    }
    Value::Object(out)
}

/// A turn's answer: its presentation's blocks, else its text as markdown.
pub fn answer(turn: &Value, s: &Style, r: &Renderers) -> Vec<String> {
    let p = turn.get("presentation");
    let blocks = p.and_then(|p| p.get("blocks")).and_then(Value::as_array).filter(|b| !b.is_empty());
    let fallback = p.and_then(|p| p.get("fallback")).and_then(Value::as_bool) == Some(true);
    match blocks {
        Some(b) if !fallback => r.answer(b, s),
        _ => crate::md::render(s, st(turn, "text")),
    }
}

fn ended(status: &str) -> bool {
    matches!(status, "done" | "error" | "stopped")
}

impl View {
    pub fn new(task: impl Into<String>) -> Self {
        Self { task: task.into(), ..Self::default() }
    }

    /// A task this terminal just started: its steps are shown from the first one.
    pub fn launched(task: impl Into<String>) -> Self {
        Self { fresh: true, ..Self::new(task) }
    }

    pub fn session(&self) -> Option<&Value> {
        Some(&self.session).filter(|s| !s.is_null())
    }

    /// The task's state (`running`, `waiting`, `review`, `done`, `error`).
    pub fn state(&self) -> &str {
        self.session().map_or("", |s| st(s, "state"))
    }

    /// Settings → Chat's Feed (`settings.chatFeed`): `detailed` prints every call on its own row (owner, QA D).
    pub fn set_density(&mut self, value: &Value) {
        let detailed = value.get("value").unwrap_or(value) == "detailed";
        self.feed.prefs.density = if detailed { wisp_runtime_api::feed::Density::Detailed } else { wisp_runtime_api::feed::Density::Quiet };
    }

    /// The subagents' `(task, turn)` a hand-off waits to say: look them up and hand them to [`Self::children`].
    pub fn needs(&mut self) -> Vec<(String, String)> {
        self.feed.needs()
    }

    /// Subagents' turns looked up (each a `runtime.turns` row): what a hand-off says of them, and what that prints.
    pub fn children(&mut self, turns: Vec<Value>, s: &Style, r: &Renderers) -> Vec<Out> {
        for t in turns {
            let id = st(&t, "id").to_owned();
            if !id.is_empty() {
                self.feed.children.insert(id, t);
            }
        }
        self.settle(s, r)
    }

    pub fn title(&self) -> &str {
        self.session().map_or("", |s| st(s, "title"))
    }

    /// The pending question's options, for a typed number.
    pub fn options(&self) -> Vec<String> {
        self.pending().map(|(_, _, o)| o).unwrap_or_default()
    }

    fn pending(&self) -> Option<(String, String, Vec<String>)> {
        let ask = self.session()?.get("ext")?.get("wisp.runtime")?.get("ask")?;
        if ask.is_null() {
            return None;
        }
        let options = ask
            .get("options")
            .and_then(Value::as_array)
            .map(|o| o.iter().map(|x| x.as_str().map_or_else(|| st(x, "label").to_owned(), str::to_owned)).collect())
            .unwrap_or_default();
        let id = if st(ask, "id").is_empty() { st(ask, "question").to_owned() } else { st(ask, "id").to_owned() };
        Some((id, st(ask, "question").to_owned(), options))
    }

    /// The turns, oldest first, each as one object.
    fn turns(&self) -> Vec<Value> {
        let mut t: Vec<Value> = self.rows.iter().filter(|((e, _), _)| e == "turn").map(|(_, v)| merged(v)).collect();
        t.sort_by_key(|v| v.get("idx").and_then(Value::as_i64).unwrap_or(0));
        t
    }

    /// A first look (or a resubscribe): the rows replace what the view held.
    pub fn snapshot(&mut self, rows: Vec<Row>, s: &Style, r: &Renderers) -> Vec<Out> {
        self.rows.clear();
        for row in rows {
            self.rows.insert((row.e, row.id), row.v);
        }
        self.settle(s, r)
    }

    pub fn ops(&mut self, ops: Vec<EntityOp>, s: &Style, r: &Renderers) -> Vec<Out> {
        for op in ops {
            let key = (op.e, op.id);
            match op.change {
                Change::Upsert { v } => {
                    self.rows.insert(key, v);
                }
                Change::Del => {
                    self.rows.remove(&key);
                }
                Change::Patch { ops } => {
                    if let Some(v) = self.rows.get_mut(&key) {
                        let _ = apply_patch(v, &ops);
                    }
                }
                // an event log: `append` on the task's id carries the new rows, each with its own id
                Change::Append { v } => {
                    for item in v {
                        let id = item.get("id").map_or_else(
                            || item.get("seq").map(Value::to_string).unwrap_or_default(),
                            |i| i.as_str().map_or_else(|| i.to_string(), str::to_owned),
                        );
                        self.rows.insert((key.0.clone(), id), item);
                    }
                }
            }
        }
        self.settle(s, r)
    }

    /// A `live` notice's data (ADR-0221 §2): the text the harness is writing now, as the transient line.
    pub fn live(&mut self, data: &Value, s: &Style, r: &Renderers) -> Vec<Out> {
        self.feed.live = wisp_runtime_api::feed_words::LiveText::frames(self.feed.live.take(), data, &self.task);
        self.settle(s, r)
    }

    /// What changed since the last look, as lines and prompts.
    fn settle(&mut self, s: &Style, r: &Renderers) -> Vec<Out> {
        let mut out = Vec::new();
        let first = !self.started && !self.fresh;
        self.started = true;
        self.session = self.rows.get(&("session".to_owned(), self.task.clone())).map_or(Value::Null, merged);
        let turns: Vec<(String, Value)> = self.turns().into_iter().map(|t| (st(&t, "id").to_owned(), t)).collect();
        if first {
            // attaching: the finished turns were seen before; only the last one's answer is shown
            let last = turns.last().map(|(id, _)| id.clone());
            for (id, t) in &turns {
                if ended(st(t, "status")) && Some(id) != last.as_ref() {
                    self.answered.insert(id.clone());
                }
            }
        }
        let events: Vec<(u64, i64, String, Value)> = self
            .rows
            .iter()
            .filter(|((e, _), _)| e == "event")
            .filter_map(|(_, v)| {
                Some((
                    v.get("seq")?.as_u64()?,
                    v.get("t").and_then(Value::as_i64).unwrap_or(0),
                    st(v, "turn_id").to_owned(),
                    body(v).clone(),
                ))
            })
            .collect();
        let cwd = st(&self.session, "cwd").to_owned();
        let running: Option<String> = turns.iter().rev().find(|(_, t)| !ended(st(t, "status"))).map(|(id, _)| id.clone());
        out.extend(self.feed.settle(&turns, &events, first, s, &cwd));
        let mut answered_now = false;
        for (id, t) in &turns {
            // its rows wait on its subagents' lookup: so does its answer
            if self.feed.held.as_ref() == Some(id) {
                break;
            }
            if ended(st(t, "status")) && self.answered.insert(id.clone()) {
                answered_now = true;
                let lines = answer(t, s, r);
                if st(t, "status") == "stopped" {
                    out.push(Out::Line(paint(s, YELLOW, "  ◼ stopped")));
                }
                if !lines.is_empty() {
                    out.push(Out::Answer(lines));
                }
            }
        }
        match (self.pending(), self.ask.clone()) {
            (Some((id, question, options)), had) if had.as_ref() != Some(&id) => {
                self.ask = Some(id.clone());
                out.push(Out::Ask { id, question, options });
            }
            (None, Some(_)) => {
                self.ask = None;
                out.push(Out::Answered);
            }
            _ => {}
        }
        let state = self.state().to_owned();
        let busy = running.is_some() || state == "running" || state.is_empty();
        if busy {
            self.idle = None;
        } else if self.idle.as_deref() != Some(&state) || answered_now {
            // a whole turn may land in one batch: each answer ends in an idle again
            self.idle = Some(state.clone());
            out.push(Out::Idle { state });
        }
        out
    }
}

/// The one-line state of a task, as `wisp ls` and the notices say it.
pub fn state_line(s: &Style, state: &str) -> String {
    match state {
        "review" | "done" => paint(s, GREEN, &format!("✓ {state}")),
        "error" => paint(s, RED, "✗ failed"),
        "waiting" => paint(s, YELLOW, "? waiting for you"),
        "running" => paint(s, YELLOW, "◌ running"),
        other => other.to_owned(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(e: &str, id: &str, v: Value) -> Row {
        Row { e: e.into(), id: id.into(), v }
    }

    fn up(e: &str, id: &str, v: Value) -> EntityOp {
        EntityOp { topic: wisp_protocol::Topic::parse("session:S").unwrap(), e: e.into(), id: id.into(), change: Change::Upsert { v } }
    }

    fn lines(out: &[Out]) -> Vec<String> {
        out.iter()
            .flat_map(|o| match o {
                Out::Line(l) => vec![l.clone()],
                Out::Thinking(l) => vec![format!("TRANSIENT{l}")],
                Out::Answer(a) => a.clone(),
                Out::Ask { question, .. } => vec![format!("ASK {question}")],
                Out::Answered => vec!["ANSWERED".into()],
                Out::Idle { state } => vec![format!("IDLE {state}")],
            })
            .collect()
    }

    #[allow(clippy::needless_pass_by_value)]
    fn session(state: &str, ask: Value) -> Value {
        // as the store writes it: columns, then the JSON body
        json!({ "id": "S", "state": state, "title": "fix", "body": { "cwd": "/w", "ext": { "wisp.runtime": { "ask": ask } } } })
    }

    #[test]
    fn a_run_streams_its_steps_then_its_answer_then_goes_idle() {
        let (s, r) = (Style::plain(60), Renderers::builtin());
        let mut v = View::new("S");
        let out = v.snapshot(
            vec![
                row("session", "S", session("running", Value::Null)),
                row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "running" } })),
            ],
            &s,
            &r,
        );
        assert_eq!(lines(&out), Vec::<String>::new());
        // the event log grows by `append` on the task's id, as the store sends it
        let ev = |seq: i64, b: Value| json!({ "id": seq + 6, "seq": seq, "turn_id": "T1", "body": b });
        let log = EntityOp {
            topic: wisp_protocol::Topic::parse("session:S").unwrap(),
            e: "event".into(),
            id: "S".into(),
            change: Change::Append {
                v: vec![
                    ev(1, json!({ "kind": "tool", "tool": "read", "label": "Read math.js", "file": "math.js" })),
                    ev(2, json!({ "kind": "thinking" })),
                ],
            },
        };
        let out = v.ops(vec![log], &s, &r);
        // a thought never splits the group: the read may still take the next call, so it waits (QA #1)
        assert_eq!(lines(&out), ["TRANSIENT  … thinking"]);
        let done = json!({ "id": "T1", "idx": 0, "body": { "status": "done", "presentation": { "v": 1, "blocks": [{ "type": "hero", "title": "Fixed add", "status": "done", "summary": "a + b" }] } } });
        // its last prose comes with its end: that's the answer, printed whole below, never also cut as a feed row
        let last = EntityOp {
            topic: wisp_protocol::Topic::parse("session:S").unwrap(),
            e: "event".into(),
            id: "S".into(),
            change: Change::Append { v: vec![ev(3, json!({ "kind": "text", "text": "Fixed add: it returns a + b now." }))] },
        };
        let out = v.ops(vec![last, up("turn", "T1", done), up("session", "S", session("review", Value::Null))], &s, &r);
        // the turn's work in one line (ADR-0221), then its answer
        assert_eq!(lines(&out), ["  ▸ Read math.js", "  ✓ Worked 0ms · 1 action", "✓ Fixed add", "  a + b", "IDLE review"]);
        assert_eq!(v.ops(vec![], &s, &r), Vec::new(), "nothing twice");
        // a follow-up that ran start to end between two looks: its answer, then idle again
        let t2 = json!({ "id": "T2", "idx": 1, "body": { "status": "done", "text": "**again**" } });
        assert_eq!(lines(&v.ops(vec![up("turn", "T2", t2)], &s, &r)), ["again", "IDLE review"]);
    }

    #[test]
    fn a_question_is_asked_once_and_its_answer_noticed() {
        let (s, r) = (Style::plain(60), Renderers::builtin());
        let mut v = View::new("S");
        v.snapshot(vec![row("session", "S", session("running", Value::Null))], &s, &r);
        let out = v.ops(
            vec![up("session", "S", session("waiting", json!({ "id": "a1", "question": "Which branch?", "options": ["main", "dev"] })))],
            &s,
            &r,
        );
        assert_eq!(out[0], Out::Ask { id: "a1".into(), question: "Which branch?".into(), options: vec!["main".into(), "dev".into()] });
        assert_eq!(v.options(), ["main", "dev"]);
        let out = v.ops(vec![up("session", "S", session("running", Value::Null))], &s, &r);
        assert_eq!(lines(&out), ["ANSWERED"]);
    }

    #[test]
    fn attaching_later_shows_the_last_answer_and_a_short_backlog() {
        let (s, r) = (Style::plain(60), Renderers::builtin());
        let mut v = View::new("S");
        let mut rows = vec![row("session", "S", session("running", Value::Null))];
        rows.push(row("turn", "T0", json!({ "id": "T0", "idx": 0, "body": { "status": "done", "text": "old answer" } })));
        rows.push(row("turn", "T1", json!({ "id": "T1", "idx": 1, "body": { "status": "running" } })));
        for n in 0..20 {
            rows.push(row(
                "event",
                &n.to_string(),
                // edits: each one a row of its own (reads and the like would be one growing group)
                json!({ "seq": n, "turn_id": "T1", "body": { "kind": "tool", "tool": "edit", "label": format!("Edit f{n}.rs") } }),
            ));
        }
        let got = lines(&v.snapshot(rows, &s, &r));
        // 19 rows can't change any more (the newest still may): the last BACKLOG of them, the rest counted
        assert_eq!(got.first().map(String::as_str), Some("  … 7 earlier steps"), "{got:?}");
        assert_eq!(got.len(), 1 + BACKLOG + 1, "{got:?}");
        assert_eq!(
            got.last().map(String::as_str),
            Some("TRANSIENT  … Working · 20 actions"),
            "what it does now, over the rest (no call is open)"
        );
        assert!(!got.iter().any(|l| l.contains("old answer")), "a finished turn before the running one isn't replayed");
    }

    /// A hand-off prints once wisp knows who it went to and how each did, with the time `runtime.turns` gives
    /// (camelCase `startedAt`/`endedAt`): never "Delegated to a · …" (QA r3).
    #[test]
    fn a_hand_off_waits_for_its_record_then_says_how_its_subagent_did_and_its_time() {
        let (s, r) = (Style::plain(80), Renderers::builtin());
        let mut v = View::new("S");
        let handoff =
            json!({ "seq": 1, "turn_id": "T1", "t": 1_000, "body": { "kind": "tool", "tool": "agent", "label": "Delegated to a" } });
        let mut rows = vec![
            row("session", "S", session("running", Value::Null)),
            row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "running" } })),
            row("event", "1", handoff),
            row("event", "2", json!({ "seq": 2, "turn_id": "T1", "body": { "kind": "tool", "tool": "read", "label": "Read x.rs" } })),
        ];
        let got = lines(&v.snapshot(rows.clone(), &s, &r));
        assert!(!got.iter().any(|l| l.contains("Delegated") || l.contains("Handed off")), "no record yet: it waits {got:?}");
        // the record lands with the turn's ext, then the subagent's turn is looked up
        let rec = json!([{ "name": "a", "sessionId": "C", "turnId": "CT", "startedAt": 1_000 }]);
        rows[1] = row(
            "turn",
            "T1",
            json!({ "id": "T1", "idx": 0, "body": { "status": "running", "ext": { "wisp.runtime": { "delegations": rec } } } }),
        );
        let _ = v.snapshot(rows, &s, &r);
        assert_eq!(v.needs(), vec![("C".to_owned(), "CT".to_owned())]);
        let got = lines(&v.children(vec![json!({ "id": "CT", "status": "done", "startedAt": 1_000, "endedAt": 4_000 })], &s, &r));
        assert!(got.iter().any(|l| l.contains("◇ Handed off to a") && l.contains("1 done") && l.contains("3s")), "{got:?}");
    }

    /// Quiet in a terminal that only appends: reads in a row are one line once something follows them, and the text
    /// being written (`live` notices) is the transient line until its stored step lands.
    #[test]
    fn a_group_prints_once_whole_and_live_text_is_the_transient_line() {
        let (s, r) = (Style::plain(80), Renderers::builtin());
        let mut v = View::new("S");
        let ev = |seq: u64, b: Value| row("event", &seq.to_string(), json!({ "seq": seq, "turn_id": "T1", "body": b }));
        let base = || {
            vec![
                row("session", "S", session("running", Value::Null)),
                row("turn", "T1", json!({ "id": "T1", "idx": 0, "body": { "status": "running" } })),
            ]
        };
        let read = |n: u64| ev(n, json!({ "kind": "tool", "tool": "read", "label": format!("Read a{n}.rs") }));
        let mut rows = base();
        rows.extend([read(1), read(2)]);
        assert_eq!(
            lines(&v.snapshot(rows, &s, &r)),
            ["TRANSIENT  … Working · 2 actions"],
            "the group may still grow; a call that ended isn't what it does now"
        );
        let up_ev = |seq: u64, b: Value| up("event", &seq.to_string(), json!({ "seq": seq, "turn_id": "T1", "body": b }));
        let out = v.ops(
            vec![
                up_ev(3, json!({ "kind": "tool", "tool": "read", "label": "Read a3.rs" })),
                up_ev(4, json!({ "kind": "text", "text": "Found it." })),
            ],
            &s,
            &r,
        );
        assert_eq!(lines(&out), ["  ▸ Read 3 files", "TRANSIENT  … Working · 3 actions"], "whole, once a phrase follows it");
        let frame =
            |offset: u64, text: &str| json!({ "session": "S", "frames": [{ "key": "T1:1", "after": 4, "offset": offset, "text": text }] });
        assert_eq!(lines(&v.live(&frame(0, "The fix is "), &s, &r)), ["TRANSIENT  ┆ The fix is"]);
        assert_eq!(lines(&v.live(&frame(11, "one line."), &s, &r)), ["TRANSIENT  ┆ The fix is one line."]);
        assert_eq!(lines(&v.live(&json!({ "session": "other", "frames": [] }), &s, &r)), Vec::<String>::new(), "another task's");
    }
}
