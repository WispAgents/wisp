//! What the TUI knows, from the sync stream: the task list (the runtime's list topic) in the GUI's sections, and the
//! open task's transcript (its topic: the session row, its turns and its event log), folded as the CLI's attach view
//! folds them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};
use wisp_protocol::{Change, EntityOp, Row};
pub use wisp_runtime_api::model::{replies, still_open};

pub use crate::sections::{Project, Projects, Section, TASK_ORDER, list_row, move_step, move_to_top, parse_task_order, reset_order};
use crate::sections::{later, project_of_row, truthy};

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// A row's fields, its `body`'s and its `summary`'s, as one object: the store keeps hot fields at the top, the
/// rest in `body`, and a list row's own view (camelCase: `status`, `preview`, `forLater`…) in `summary`. The top
/// wins over the body; the summary adds what neither has.
pub fn merged(v: &Value) -> Value {
    let mut out = Map::new();
    if let Some(o) = v.as_object() {
        for (k, x) in o {
            if k != "body" && k != "summary" {
                out.insert(k.clone(), x.clone());
            }
        }
    }
    for part in ["body", "summary"] {
        if let Some(b) = v.get(part).and_then(Value::as_object) {
            for (k, x) in b {
                out.entry(k.clone()).or_insert_with(|| x.clone());
            }
        }
    }
    Value::Object(out)
}

/// A turn's blocks, as its agent gave them.
#[must_use]
pub fn blocks_of(turn: &Value) -> &[Value] {
    turn.pointer("/presentation/blocks").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Whether question `q` of a turn still waits, `later` being the turns after it.
#[must_use]
pub fn waits(q: &Value, later: &[Value]) -> bool {
    still_open(q, later.iter().map(|t| (replies(s(t, "by")), blocks_of(t))))
}

/// The task list: each row as the server sent it (patches apply to it) and flat, as it's drawn ([`list_row`]); and the
/// projects (the `config` topic's `project` rows), which the sidebar files tasks under and filters by.
#[derive(Debug, Default)]
pub struct Tasks {
    pub rows: BTreeMap<String, Value>,
    raw: BTreeMap<String, Value>,
    pub projects: Projects,
    /// your manual task order (`runtime.taskOrder`) across Needs you, Working, Scheduled and For later
    pub order: Vec<String>,
    raw_order: Value,
    /// the machine a task's row came from (All computers): its id; absent, this computer
    pub on: BTreeMap<String, String>,
    /// Settings → Chat as the transcript draws it (`settings.chatFeed`, `settings.chatThinking`): key → value
    pub chat: BTreeMap<String, Value>,
}

/// The settings the transcript reads (ADR-0221: the feed's density and whether a finished turn keeps its thoughts).
pub const CHAT_KEYS: [&str; 2] = ["settings.chatFeed", "settings.chatThinking"];

/// The setting that keeps the order of your projects, kept with the chat's keys.
pub const PROJECT_ORDER: &str = "runtime.projectOrder";

fn kept(id: &str) -> bool {
    id == PROJECT_ORDER || id == crate::themes::THEME || CHAT_KEYS.contains(&id)
}

/// A task's section, whether it's another's helper, its project, and where it sorts in the section.
pub type Place = (Section, bool, Option<String>, (usize, i64, i64));

/// Where a section's tasks sort (sections.ts): Needs you asking first then the latest, Working in launch order (the
/// list doesn't reshuffle on every tool call), Waiting soonest first (then the latest), For later latest saved first, the rest latest.
fn sort_key(sec: Section, id: &str, t: &Value, order: &[String]) -> (usize, i64, i64) {
    let rank = if sec.is_orderable() { order.iter().position(|x| x == id).unwrap_or(usize::MAX) } else { usize::MAX };
    let (a, b) = match sec {
        Section::NeedsYou => (i64::from(s(t, "state") != "waiting"), -updated(t)),
        Section::Working => (0, -created(t)),
        // Waiting: soonest first, then what has no time ahead (a shipped PR, an awaited run) latest first
        Section::Scheduled => (later(t).iter().filter_map(|l| l.get("at").and_then(Value::as_i64)).min().unwrap_or(i64::MAX), -updated(t)),
        Section::Later => (0, -t.pointer("/forLater/at").and_then(Value::as_i64).unwrap_or(0)),
        _ => (0, -updated(t)),
    };
    (rank, a, b)
}

/// Whether you started it with `/side` to talk about its parent: nobody's helper (ADR-0241).
#[must_use]
pub fn is_side(t: &Value) -> bool {
    t.get("sideOf").is_some_and(Value::is_object) && truthy(t, "parentId")
}

/// A voice call: a task of its own, or a part of the one you called from (its parent), read in that one's conversation.
#[must_use]
pub fn is_call(t: &Value) -> bool {
    t.get("call").is_some_and(Value::is_object)
}

impl Tasks {
    /// Whether it's read from the task it's part of. A side discussion of a task on another computer that isn't in
    /// sight stands by itself: nothing here would lead to it.
    fn under_another(&self, t: &Value) -> bool {
        let away = is_side(t) && t.pointer("/sideOf/on").is_some_and(|on| on != "") && !self.rows.contains_key(s(t, "parentId"));
        !away && (truthy(t, "parentId") || truthy(t, "parent_id"))
    }

    /// All that decides where a task is in [`Self::ordered`]: the same before and after a change, nothing moved.
    pub fn place(&self, id: &str) -> Option<Place> {
        let t = self.rows.get(id)?;
        let sec = Section::of(t);
        let sub = self.under_another(t);
        Some((sec, sub, project_of_row(t, &self.projects.list).map(|p| p.id.clone()), sort_key(sec, id, t, &self.order)))
    }

    /// The tasks in their sections, in the GUI's order: subagents left out (they sit under their lead), and with
    /// `project` only that project's (None: every project).
    pub fn ordered(&self, project: Option<&str>) -> Vec<(Section, &String, &Value)> {
        let mut v: Vec<(Section, &String, &Value)> = self
            .rows
            .iter()
            .filter(|(_, t)| !self.under_another(t))
            .filter(|(_, t)| project.is_none_or(|p| project_of_row(t, &self.projects.list).is_some_and(|x| x.id == p)))
            .map(|(id, t)| (Section::of(t), id, t))
            .collect();
        v.sort_by_cached_key(|(sec, id, t)| (*sec, sort_key(*sec, id, t, &self.order), *id));
        v
    }

    /// Row `id` as the server last sent it: a change shown before it was accepted, and turned down, comes off, and what
    /// came in the meantime stays.
    pub fn reset(&mut self, id: &str) {
        match self.raw.get(id) {
            Some(v) => self.rows.insert(id.to_owned(), list_row(v)),
            None => self.rows.remove(id),
        };
    }

    /// Fold `runtime.taskOrder` from the home machine's `config` topic (`setting` rows).
    pub fn fold_task_order(&mut self, rows: Option<&[Row]>, ops: &[EntityOp]) {
        self.fold_chat(rows, ops);
        if let Some(rows) = rows {
            if let Some(r) = rows.iter().find(|r| r.e == "setting" && r.id == TASK_ORDER) {
                self.raw_order = r.v.clone();
                self.order = parse_task_order(&self.raw_order);
            } else {
                self.raw_order = Value::Null;
                self.order.clear();
            }
        }
        for op in ops.iter().filter(|o| o.e == "setting" && o.id == TASK_ORDER) {
            match &op.change {
                Change::Upsert { v } => {
                    self.raw_order = v.clone();
                    self.order = parse_task_order(&self.raw_order);
                }
                Change::Del => {
                    self.raw_order = Value::Null;
                    self.order.clear();
                }
                Change::Patch { ops } => {
                    let _ = wisp_protocol::apply_patch(&mut self.raw_order, ops);
                    self.order = parse_task_order(&self.raw_order);
                }
                Change::Append { .. } => {}
            }
        }
    }

    /// Fold Settings → Chat's feed keys ([`CHAT_KEYS`]) from the same `setting` rows.
    fn fold_chat(&mut self, rows: Option<&[Row]>, ops: &[EntityOp]) {
        if let Some(rows) = rows {
            self.chat = rows.iter().filter(|r| r.e == "setting" && kept(&r.id)).map(|r| (r.id.clone(), r.v.clone())).collect();
        }
        for op in ops.iter().filter(|o| o.e == "setting" && kept(&o.id)) {
            match &op.change {
                Change::Upsert { v } => {
                    self.chat.insert(op.id.clone(), v.clone());
                }
                Change::Del => {
                    self.chat.remove(&op.id);
                }
                Change::Patch { ops } => {
                    if let Some(v) = self.chat.get_mut(&op.id) {
                        let _ = wisp_protocol::apply_patch(v, ops);
                    }
                }
                Change::Append { .. } => {}
            }
        }
    }

    /// The feed's prefs from Settings → Chat: Quiet unless Detailed; thoughts kept unless switched off.
    pub fn feed_prefs(&self) -> wisp_runtime_api::feed::Prefs {
        let value = |k: &str| self.chat.get(k).map(|v| v.get("value").unwrap_or(v).clone());
        let detailed = value("settings.chatFeed").is_some_and(|v| v == "detailed");
        let thinking = value("settings.chatThinking").is_none_or(|v| v != false);
        wisp_runtime_api::feed::Prefs {
            density: if detailed { wisp_runtime_api::feed::Density::Detailed } else { wisp_runtime_api::feed::Density::Quiet },
            thinking,
            opened: Vec::new(),
        }
    }

    /// The theme you picked (`settings.theme`): its name, or `wisp`.
    pub fn theme(&self) -> &str {
        self.chat.get(crate::themes::THEME).and_then(|v| v.get("value").unwrap_or(v).as_str()).unwrap_or(crate::themes::OWN)
    }

    /// Your projects' names in the order you put them; the ones you never moved aren't in it.
    pub fn project_order(&self) -> Vec<String> {
        let v = self.chat.get(PROJECT_ORDER).map(|v| v.get("value").unwrap_or(v));
        v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    }

    /// The project a task is in (None: none of them).
    pub fn project_of(&self, t: &Value) -> Option<&Project> {
        project_of_row(t, &self.projects.list)
    }

    pub fn fold(&mut self, rows: Option<Vec<Row>>, ops: Vec<EntityOp>) -> Vec<String> {
        self.fold_on(None, rows, ops)
    }

    /// The list topic of machine `on` (None: this computer): a snapshot replaces that machine's tasks alone, so All
    /// computers holds every machine's list at once. Task ids are ULIDs, the same nowhere else.
    pub fn fold_on(&mut self, on: Option<&str>, rows: Option<Vec<Row>>, ops: Vec<EntityOp>) -> Vec<String> {
        let mut changed = Vec::new();
        if let Some(rows) = rows {
            let theirs: Vec<String> = self.raw.keys().filter(|id| self.on.get(*id).map(String::as_str) == on).cloned().collect();
            for id in theirs {
                self.raw.remove(&id);
                self.rows.remove(&id);
                self.on.remove(&id);
                changed.push(id);
            }
            for r in rows.into_iter().filter(|r| r.e == "session") {
                changed.push(r.id.clone());
                if let Some(m) = on {
                    self.on.insert(r.id.clone(), m.to_owned());
                }
                self.rows.insert(r.id.clone(), list_row(&r.v));
                self.raw.insert(r.id, r.v);
            }
        }
        for op in ops.into_iter().filter(|o| o.e == "session") {
            changed.push(op.id.clone());
            match op.change {
                Change::Upsert { v } => {
                    self.raw.insert(op.id.clone(), v);
                }
                Change::Del => {
                    self.raw.remove(&op.id);
                }
                Change::Patch { ops } => {
                    if let Some(v) = self.raw.get_mut(&op.id) {
                        let _ = wisp_protocol::apply_patch(v, &ops);
                    }
                }
                Change::Append { .. } => {}
            }
            let Some(v) = self.raw.get(&op.id) else {
                self.on.remove(&op.id);
                self.rows.remove(&op.id);
                continue;
            };
            if let Some(m) = on {
                self.on.insert(op.id.clone(), m.to_owned());
            }
            self.rows.insert(op.id, list_row(v));
        }
        changed
    }
}

pub fn updated(t: &Value) -> i64 {
    t.get("updated_at").or_else(|| t.get("updatedAt")).and_then(Value::as_i64).unwrap_or(0)
}

pub fn created(t: &Value) -> i64 {
    t.get("created_at").or_else(|| t.get("createdAt")).and_then(Value::as_i64).unwrap_or(0)
}

/// A question waiting for an answer (an ask, or a tool approval with its allow / always / deny).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub id: String,
    pub question: String,
    pub options: Vec<String>,
}

impl Ask {
    /// A tool approval (its options Allow / Always / Deny), not a question: only an approval is answered by y a n,
    /// which on a question ("Postgres or SQLite?") sent a word that was none of its choices.
    pub fn is_approval(&self) -> bool {
        self.options.iter().any(|o| o.eq_ignore_ascii_case("allow"))
    }

    /// The option that is `word` (allow, always, deny), as the ask itself writes it.
    pub fn option(&self, word: &str) -> Option<&str> {
        self.options.iter().find(|o| o.eq_ignore_ascii_case(word)).map(String::as_str)
    }
}

/// A turn row the task's window sent as a stub (`body.stub`).
fn is_stub(v: &Value) -> bool {
    v.get("body").and_then(|b| b.get("stub")).and_then(Value::as_bool) == Some(true)
}

/// How much of a tool step's output an open step shows before it says how much more there is.
pub const OUTPUT_LINES: usize = 40;

/// The open task, from its topic.
#[derive(Debug, Default)]
pub struct Transcript {
    pub task: String,
    rows: BTreeMap<(String, String), Value>,
    /// tool rows opened by the user, by their seq
    pub expanded: BTreeSet<i64>,
    /// open tool rows whose whole output shows, past the first [`OUTPUT_LINES`] (Enter, or Space again, on the step)
    pub full: BTreeSet<i64>,
    /// /btw entries `runtime.btw` answered with, until the session's own copy of them comes
    pub asked: Vec<Value>,
    /// the block the harness is writing now, from the task's `live` notices (ADR-0221 §2); never stored
    pub live: Option<wisp_runtime_api::feed_words::LiveText>,
}

impl Transcript {
    pub fn new(task: &str) -> Self {
        Self { task: task.to_owned(), ..Self::default() }
    }

    /// One of the task's own rows that isn't a turn or a step: `watch`, `watch_page`.
    pub fn row(&self, e: &str, id: &str) -> Option<&Value> {
        self.rows.get(&(e.to_owned(), id.to_owned()))
    }

    /// Every row of a kind the task's topic carries, as they come: `secrets_request`.
    pub fn rows_of<'a>(&'a self, e: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
        self.rows.iter().filter(move |((k, _), _)| k == e).map(|(_, v)| v)
    }

    /// A first look at one of the task's two topics: `session:<id>`, a window whose older turns are stubs
    /// (v1 #788), or `session:<id>/all`, every turn whole. A window keeps the whole turns (and their events)
    /// the other brought, so a resync of the window never empties the older turns.
    pub fn snapshot(&mut self, rows: Vec<Row>) {
        let held = std::mem::take(&mut self.rows);
        for r in rows {
            self.rows.insert((r.e, r.id), r.v);
        }
        let stubs: BTreeSet<String> =
            self.rows.iter().filter(|((e, _), v)| e == "turn" && is_stub(v)).map(|((_, id), _)| id.clone()).collect();
        if stubs.is_empty() {
            return;
        }
        for ((e, id), v) in held {
            let keep = match e.as_str() {
                "turn" => stubs.contains(&id) && !is_stub(&v),
                "event" => v.get("turn_id").and_then(Value::as_str).is_some_and(|t| stubs.contains(t)),
                _ => false,
            };
            if keep {
                self.rows.insert((e, id), v);
            }
        }
    }

    pub fn ops(&mut self, ops: Vec<EntityOp>) {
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
                        let _ = wisp_protocol::apply_patch(v, &ops);
                    }
                }
                // an event log: `append` carries the new rows, each with its own id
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
    }

    /// The rows of one kind on the task's topic, as they came: what a plugin keeps beside the conversation.
    pub fn of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Value> {
        self.rows.iter().filter(move |((e, _), _)| e == kind).map(|(_, v)| v)
    }

    /// The task's Notes, `(section, text)` (wisp.threads' `threads_notes` rows on the task's topic, ADR-0079).
    pub fn thread_notes(&self) -> Vec<(String, String)> {
        self.rows
            .iter()
            .filter(|((e, _), v)| e == "threads_notes" && s(v, "task_id") == self.task)
            .map(|(_, v)| (s(v, "section").to_owned(), s(v, "text").to_owned()))
            .collect()
    }

    /// The thread's health as last worked out (`threads_health`'s body), Null before it was.
    pub fn thread_health(&self) -> Value {
        self.rows.get(&("threads_health".to_owned(), self.task.clone())).and_then(|v| v.get("body")).cloned().unwrap_or(Value::Null)
    }

    pub fn session(&self) -> Value {
        self.rows.get(&("session".to_owned(), self.task.clone())).map_or(Value::Null, merged)
    }

    /// Oldest first.
    pub fn turns(&self) -> Vec<Value> {
        let mut t: Vec<Value> = self.rows.iter().filter(|((e, _), _)| e == "turn").map(|(_, v)| merged(v)).collect();
        t.sort_by_key(|v| v.get("idx").and_then(Value::as_i64).unwrap_or(0));
        t
    }

    /// Some turn is here without its answer and steps (a window's older ones): `session:<id>/all` brings them.
    pub fn has_stubs(&self) -> bool {
        self.rows.iter().any(|((e, _), v)| e == "turn" && is_stub(v))
    }

    /// One turn, by its id: what changed is read alone, not the whole transcript.
    pub fn turn(&self, id: &str) -> Option<Value> {
        self.rows.get(&("turn".to_owned(), id.to_owned())).map(merged)
    }

    /// A turn's steps, in order: `(seq, step)`.
    pub fn events(&self, turn: &str) -> Vec<(i64, Value)> {
        let mut e: Vec<(i64, Value)> = self
            .rows
            .iter()
            .filter(|((e, _), v)| e == "event" && s(v, "turn_id") == turn)
            .map(|(_, v)| {
                (
                    v.get("seq").and_then(Value::as_i64).unwrap_or(0),
                    v.get("body").filter(|b| b.is_object()).cloned().unwrap_or_else(|| v.clone()),
                )
            })
            .collect();
        e.sort_by_key(|x| x.0);
        e
    }

    pub fn running(&self) -> Option<Value> {
        // asked for every frame: only the one found is put together
        let of = |v: &'_ Value, k: &str| {
            let at = |v: &Value| v.get(k).cloned();
            at(v).or_else(|| v.get("body").and_then(at)).or_else(|| v.get("summary").and_then(at)).unwrap_or(Value::Null)
        };
        let turns = self.rows.iter().filter(|((e, _), _)| e == "turn").map(|(_, v)| v);
        let on = turns.filter(|v| !matches!(of(v, "status").as_str(), Some("done" | "error" | "stopped")));
        on.max_by_key(|v| of(v, "idx").as_i64().unwrap_or(0)).map(merged)
    }

    /// The replies of the newest question block nobody answered yet, whatever woke the agent since: a number key sends one, as a click on it does (QA r3 nit 7).
    pub fn block_options(&self) -> Vec<String> {
        let turns = self.turns();
        let open = turns
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, t)| s(t, "status") == "done")
            .find_map(|(i, t)| blocks_of(t).iter().rev().find(|b| s(b, "type") == "question" && waits(b, &turns[i + 1..])));
        let Some(q) = open else { return Vec::new() };
        q.get("options")
            .and_then(Value::as_array)
            .map(|o| o.iter().map(|x| if s(x, "reply").is_empty() { s(x, "label").to_owned() } else { s(x, "reply").to_owned() }).collect())
            .unwrap_or_default()
    }

    pub fn ask(&self) -> Option<Ask> {
        let session = self.session();
        let ask = session.get("ext")?.get("wisp.runtime")?.get("ask")?;
        if ask.is_null() {
            return None;
        }
        let options = ask
            .get("options")
            .and_then(Value::as_array)
            .map(|o| o.iter().map(|x| x.as_str().map_or_else(|| s(x, "label").to_owned(), str::to_owned)).collect())
            .unwrap_or_default();
        Some(Ask {
            id: if s(ask, "id").is_empty() { s(ask, "question").to_owned() } else { s(ask, "id").to_owned() },
            question: s(ask, "question").to_owned(),
            options,
        })
    }

    /// The task's /btw side questions (`BtwEntry`s), oldest first: the session's (`ext.wisp.runtime.btw`, where the
    /// answer lands), then those `runtime.btw` answered with that the session doesn't have yet.
    pub fn btw(&self) -> Vec<Value> {
        let session = self.session();
        let mut out: Vec<Value> = session.pointer("/ext/wisp.runtime/btw").and_then(Value::as_array).cloned().unwrap_or_default();
        for e in &self.asked {
            // one without an id was only just asked: the wisp may have it by now
            let new = s(e, "id").is_empty();
            let is = |x: &Value| if new { x["pending"] == true && s(x, "question") == s(e, "question") } else { s(x, "id") == s(e, "id") };
            if !out.iter().any(is) {
                out.push(e.clone());
            }
        }
        out
    }

    /// Follow-ups waiting while a turn runs, next first: `(item id, text, by)`. A server keeps each in a row of its own
    /// (`queue_item`); a mock may still put them in the session's body.
    pub fn queue(&self) -> Vec<(String, String, String)> {
        let one = |q: &Value| (s(q, "id").to_owned(), s(q, "text").to_owned(), s(q, "by").to_owned());
        let mut rows: Vec<(i64, Value)> = self
            .rows
            .iter()
            .filter(|((e, _), _)| e == "queue_item")
            .map(|((_, id), v)| {
                let mut m = merged(v);
                if s(&m, "id").is_empty() {
                    m["id"] = Value::from(id.as_str());
                }
                (m.get("pos").and_then(Value::as_i64).unwrap_or(0), m)
            })
            .collect();
        if rows.is_empty() {
            return self.session().get("queue").and_then(Value::as_array).into_iter().flatten().map(one).collect();
        }
        rows.sort_by_key(|r| r.0);
        rows.iter().map(|r| one(&r.1)).collect()
    }

    /// What waits first, as a turn's prompt with its files.
    pub fn first_queued(&self) -> Option<Value> {
        let rows = self.rows.iter().filter(|((e, _), _)| e == "queue_item").map(|(_, v)| merged(v));
        let first = rows.min_by_key(|q| q.get("pos").and_then(Value::as_i64).unwrap_or(0));
        let mut q = first.or_else(|| self.session().pointer("/queue/0").cloned())?;
        q["prompt"] = q["text"].take();
        Some(q)
    }

    /// A turn's feed (ADR-0221): its stored steps through the reducer, closed by its end, and the rows the projection
    /// draws for `prefs`.
    pub fn feed(
        &self,
        turn: &Value,
        prefs: &wisp_runtime_api::feed::Prefs,
    ) -> (wisp_runtime_api::feed_reduce::Reducer, Vec<wisp_runtime_api::feed::Row>) {
        use wisp_runtime_api::feed_words::{end_of, step_of};
        let id = s(turn, "id");
        let steps: Vec<wisp_runtime_api::model::Step> = self
            .rows
            .iter()
            .filter(|((e, _), v)| e == "event" && s(v, "turn_id") == id)
            .filter_map(|(_, v)| {
                let seq = v.get("seq").and_then(Value::as_u64)?;
                let body = v.get("body").filter(|b| b.is_object()).unwrap_or(v);
                step_of(seq, v.get("t").and_then(Value::as_i64).unwrap_or(0), body)
            })
            .collect();
        let status = s(turn, "status");
        let at = turn.get("ended_at").and_then(Value::as_i64).or_else(|| steps.iter().map(|x| x.t).max()).unwrap_or(0);
        let r = wisp_runtime_api::feed_reduce::Reducer::from_steps(&steps, end_of(status).map(|how| (how, at)));
        let rows = wisp_runtime_api::feed_project::project(r.items(), end_of(status).is_none(), prefs);
        (r, rows)
    }

    /// Toggles a tool row open or closed; closed, it opens cut at [`OUTPUT_LINES`] again next time.
    pub fn toggle(&mut self, seq: i64) {
        if self.expanded.remove(&seq) {
            self.full.remove(&seq);
        } else {
            self.expanded.insert(seq);
        }
    }

    /// A tool step's output: its own `output`, else the `tool_output` its call got (the two arrive either way).
    pub fn output(&self, seq: i64) -> String {
        for turn in self.turns() {
            let events = self.events(s(&turn, "id"));
            let Some((_, b)) = events.iter().find(|(x, _)| *x == seq) else { continue };
            if !s(b, "output").is_empty() {
                return s(b, "output").to_owned();
            }
            let call = s(b, "callId");
            return events
                .iter()
                .find(|(_, o)| s(o, "kind") == "tool_output" && !call.is_empty() && s(o, "callId") == call)
                .map(|(_, o)| s(o, "text").to_owned())
                .unwrap_or_default();
        }
        String::new()
    }

    /// An open step cut at [`OUTPUT_LINES`] shows all of its output; false: it wasn't cut (or isn't open).
    pub fn show_all(&mut self, seq: i64) -> bool {
        let cut = self.expanded.contains(&seq) && !self.full.contains(&seq) && self.output(seq).lines().count() > OUTPUT_LINES;
        if cut {
            self.full.insert(seq);
        }
        cut
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_side_of_a_task_that_isnt_in_sight_stands_by_itself() {
        let row = |v: Value| Row { e: "session".to_owned(), id: s(&v, "id").to_owned(), v };
        let side = |id: &str, on: &str| {
            row(serde_json::json!({ "id": id, "parentId": "t", "sideOf": { "id": "t", "on": on }, "state": "review" }))
        };
        let mut t = Tasks::default();
        t.fold(Some(vec![side("far", "studio"), side("near", "")]), Vec::new());
        assert_eq!(t.ordered(None).iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["far"]);
        t.fold(Some(vec![side("far", "studio"), row(serde_json::json!({ "id": "t", "state": "review" }))]), Vec::new());
        assert_eq!(t.ordered(None).iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["t"]);
    }

    /// y a n answered every ask: a question's options aren't allow / always / deny, so only an approval takes them.
    #[test]
    fn only_an_ask_with_allow_is_an_approval() {
        let ask = |o: &[&str]| Ask { id: "q".into(), question: "?".into(), options: o.iter().map(|x| (*x).to_owned()).collect() };
        assert!(ask(&["Allow", "Always", "Deny"]).is_approval());
        assert!(ask(&["allow", "deny"]).is_approval(), "any case");
        assert!(!ask(&["Postgres", "SQLite"]).is_approval());
        assert!(!ask(&[]).is_approval(), "a free-text question");
        assert_eq!(ask(&["Allow", "Always", "Deny"]).option("deny"), Some("Deny"), "its own words");
        assert_eq!(ask(&["Allow", "Deny"]).option("always"), None);
    }

    #[test]
    fn a_question_waits_through_what_wakes_the_agent_until_someone_replies() {
        let q = |words: &str, reply: &str| serde_json::json!([{ "type": "question", "question": words, "options": [{ "label": reply }] }]);
        let options = |turns: &[(&str, Value)]| {
            let mut t = Transcript::new("t1");
            t.rows.extend(turns.iter().enumerate().map(|(i, (by, blocks))| {
                let v = serde_json::json!({ "idx": i, "by": by, "status": "done", "presentation": { "blocks": blocks } });
                (("turn".to_owned(), format!("u{i}")), v)
            }));
            t.block_options()
        };
        let (asked, none) = (("user", q("Next?", "The loop")), serde_json::json!([]));
        for by in ["wisp", "later", "goal", "compact"] {
            assert_eq!(options(&[asked.clone(), (by, none.clone())]), ["The loop"], "{by}");
        }
        for by in ["", "user", "lead", "task:9f", "channel:slack"] {
            assert!(options(&[asked.clone(), ("wisp", none.clone()), (by, none.clone())]).is_empty(), "{by}");
        }
        assert_eq!(options(&[asked.clone(), ("wisp", q("Merge?", "Yes"))]), ["Yes"], "the newest one");
        assert!(!waits(&asked.1[0], &[serde_json::json!({ "by": "wisp", "presentation": { "blocks": asked.1 } })]), "asked again");
    }

    #[test]
    fn what_waits_is_read_from_its_own_rows_in_order() {
        let mut t = Transcript::new("t1");
        let row = |id: &str, pos: i64, text: &str| {
            (
                ("queue_item".to_owned(), id.to_owned()),
                serde_json::json!({ "session_id": "t1", "pos": pos, "body": { "id": id, "text": text } }),
            )
        };
        t.rows.extend([row("b", 1, "then this"), row("a", 0, "first")]);
        let got: Vec<String> = t.queue().into_iter().map(|q| q.1).collect();
        assert_eq!(got, ["first", "then this"]);
    }
}
