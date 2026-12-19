//! The chat feed's reducer (ADR-0221 §1): a turn's steps in, its items out, one step at a time. Pure and incremental:
//! `apply` touches the items one step changes and returns their ids, so a frontend patches one row per event. The
//! final items depend only on the set of steps, never on their arrival order: an output that comes before its call is
//! held until the call does, and a repeated `seq` is ignored.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::feed::{Item, ItemKind, ItemOut, ItemStatus, Via};
use crate::model::{Activity, Step, ToolKind};

/// How a turn ended, as far as its open items are concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEnd {
    /// it finished: what's still open ran to its end without saying so
    Finished,
    /// it was stopped, failed or cut off: what's still open never ended
    Cut,
}

/// What closes a call: its output or its error.
#[derive(Debug, Clone)]
struct Closing {
    seq: u64,
    t: i64,
    out: ItemOut,
    failed: bool,
}

/// One turn's items, built step by step.
#[derive(Debug, Clone, Default)]
pub struct Reducer {
    items: BTreeMap<u64, Item>,
    seen: HashSet<u64>,
    /// a call id → the item it opened
    calls: HashMap<String, u64>,
    /// outputs and errors whose call hasn't come yet, by call id
    waiting: HashMap<String, Vec<Closing>>,
    /// how the turn ended, once it has: a call that arrives after it is closed the same way
    ended: Option<(TurnEnd, i64)>,
}

impl Reducer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every step of a turn, in any order, then its end if it has one.
    pub fn from_steps<'a>(steps: impl IntoIterator<Item = &'a Step>, end: Option<(TurnEnd, i64)>) -> Self {
        let mut r = Self::new();
        for s in steps {
            r.apply(s);
        }
        if let Some((how, at)) = end {
            r.finish(how, at);
        }
        r
    }

    /// The items, oldest first.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.get(&id)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Takes one step; returns the ids of the items it opened or changed (none for a repeat, or an output still
    /// waiting for its call).
    pub fn apply(&mut self, step: &Step) -> Vec<u64> {
        if !self.seen.insert(step.seq) {
            return Vec::new();
        }
        let (seq, t) = (step.seq, step.t);
        match &step.activity {
            Activity::Text { text, .. } => self.open(text_item(seq, t, ItemKind::Text, Some(text.clone()))),
            Activity::Thinking { text, .. } => self.open(text_item(seq, t, ItemKind::Thinking, text.clone())),
            Activity::Notice { text, tone } => {
                let mut it = text_item(seq, t, ItemKind::Notice, Some(text.clone()));
                it.tone = *tone;
                self.open(it)
            }
            Activity::Blocked { tool, detail, .. } => {
                let mut it = Item::new(seq, ItemKind::Blocked, ItemStatus::Failed, t);
                it.label = Some(tool.clone());
                it.detail = Some(detail.clone());
                self.open(it)
            }
            Activity::Tool { tool, label, file, detail, call_id, output, title, parent, full, .. } => {
                // wisp's own "Waiting on subagents" (`subagent_results`) is a wait, not a subagent: every harness's
                // describer names it so, as an agent call, and it was drawn as a hand-off card (QA #2, #9)
                let tool = if *tool == ToolKind::Agent && label == WAITING_ON_SUBAGENTS { &ToolKind::Wait } else { tool };
                let kind = match tool {
                    ToolKind::Agent => ItemKind::Subagent,
                    ToolKind::Ask | ToolKind::Answer => ItemKind::Ask,
                    _ => ItemKind::Tool,
                };
                let call = call_id.clone().filter(|c| !c.is_empty());
                // run once reported, or nothing can ever close it: done now
                let done = output.is_some() || call.is_none() || kind == ItemKind::Ask;
                let mut it = Item::new(seq, kind, if done { ItemStatus::Done } else { ItemStatus::Running }, t);
                it.tool = Some(*tool);
                it.label = Some(label.clone());
                it.title.clone_from(title);
                it.detail.clone_from(detail);
                it.file.clone_from(file);
                it.parent = parent.clone().filter(|p| !p.is_empty());
                if kind == ItemKind::Subagent {
                    it.via = Some(if call.is_some() { Via::Harness } else { Via::Wisp });
                }
                if let Some(o) = output {
                    it.out = Some(ItemOut { text: o.clone(), seq, env: false, full: full.clone() });
                }
                if done {
                    it.end = Some(t);
                }
                it.call.clone_from(&call);
                let changed = self.open(it);
                if let Some(c) = call {
                    // the first call to name an id keeps it: a harness that repeats one (a bug) pairs by arrival
                    self.calls.entry(c.clone()).or_insert(seq);
                    for w in self.waiting.remove(&c).unwrap_or_default() {
                        self.close(seq, w);
                    }
                }
                if let Some((how, at)) = self.ended {
                    self.close_open(seq, how, at);
                }
                changed
            }
            Activity::ToolOutput { call_id, text, env, full, .. } => {
                let out = ItemOut { text: text.clone(), seq, env: *env, full: full.clone() };
                self.closing(call_id, Closing { seq, t, out, failed: false })
            }
            Activity::ToolError { name, text, call_id, full, .. } => {
                let out = ItemOut { text: text.clone(), seq, env: false, full: full.clone() };
                if let Some(c) = call_id.as_deref().filter(|c| !c.is_empty()) {
                    self.closing(c, Closing { seq, t, out, failed: true })
                } else {
                    let mut it = Item::new(seq, ItemKind::Error, ItemStatus::Failed, t);
                    it.label = Some(name.clone());
                    it.end = Some(t);
                    it.out = Some(out);
                    self.open(it)
                }
            }
        }
    }

    /// The turn ended: every item still open closes (`Interrupted` when it was cut, `Done` when it finished), and so
    /// does any call that arrives later. Returns the ids it closed.
    pub fn finish(&mut self, how: TurnEnd, at: i64) -> Vec<u64> {
        self.ended = Some((how, at));
        let mut open: Vec<u64> = self.items.values().filter(|i| i.status.open()).map(|i| i.id).collect();
        for id in &open {
            self.close_open(*id, how, at);
        }
        // a call the stop killed says so as an error ("Exit code 137"): it was cut, not failed (QA #4)
        if how == TurnEnd::Cut {
            for it in self.items.values_mut().filter(|i| killed(i)) {
                it.status = ItemStatus::Interrupted;
                open.push(it.id);
            }
        }
        open
    }

    fn open(&mut self, item: Item) -> Vec<u64> {
        let id = item.id;
        self.items.insert(id, item);
        vec![id]
    }

    /// An output or error for `call`: closes its item, or waits for it.
    fn closing(&mut self, call: &str, c: Closing) -> Vec<u64> {
        if let Some(id) = self.calls.get(call).copied() {
            self.close(id, c);
            vec![id]
        } else {
            self.waiting.entry(call.to_owned()).or_default().push(c);
            Vec::new()
        }
    }

    /// Applies a closing to item `id`. Of several, the error wins over an output and, between two of a kind, the later
    /// step: whatever order they came in.
    fn close(&mut self, id: u64, c: Closing) {
        let Some(it) = self.items.get_mut(&id) else { return };
        let next = if c.failed { ItemStatus::Failed } else { ItemStatus::Done };
        let had = it.out.as_ref().map(|o| o.seq);
        let had_failed = it.status == ItemStatus::Failed && had.is_some_and(|s| s != id);
        // keep the output that decides: an error over an output, else the later step
        let take = match (had_failed, c.failed) {
            (true, false) => false,
            (false, true) => true,
            _ => had.is_none_or(|s| s == id || c.seq > s),
        };
        if take {
            it.out = Some(c.out);
            it.end = Some(c.t);
        }
        // a real end that comes after the turn closed it as interrupted replaces that guess
        it.status = if it.status == ItemStatus::Interrupted { next } else { it.status.merge(next) };
        // ... unless it's the stop's own kill, after a cut end
        if matches!(self.ended, Some((TurnEnd::Cut, _))) && killed(it) {
            it.status = ItemStatus::Interrupted;
        }
    }

    fn close_open(&mut self, id: u64, how: TurnEnd, at: i64) {
        let Some(it) = self.items.get_mut(&id) else { return };
        if !it.status.open() {
            return;
        }
        it.status = it.status.merge(match how {
            TurnEnd::Finished => ItemStatus::Done,
            TurnEnd::Cut => ItemStatus::Interrupted,
        });
        it.end = Some(at.max(it.t));
    }
}

/// The label every harness gives wisp's `subagent_results` call.
pub const WAITING_ON_SUBAGENTS: &str = "Waiting on subagents";

/// A call that failed because a stop killed it: its error is a kill's exit (SIGINT 130, SIGKILL 137, SIGTERM 143) or
/// the harness saying the user interrupted it.
fn killed(i: &Item) -> bool {
    i.kind.is_call()
        && i.status == ItemStatus::Failed
        && i.out.as_ref().is_some_and(|o| {
            let t = o.text.trim();
            ["Exit code 130", "Exit code 137", "Exit code 143"].iter().any(|k| t.starts_with(k)) || t.contains("interrupted by user")
        })
}

fn text_item(seq: u64, t: i64, kind: ItemKind, text: Option<String>) -> Item {
    let mut it = Item::new(seq, kind, ItemStatus::Done, t);
    it.end = Some(t);
    it.text = text;
    it
}
