//! A turn's steps as `wisp attach` prints them (ADR-0221): the chat feed's rows (Quiet), in the words every frontend
//! says ([`wisp_runtime_api::feed_words`]), on a terminal that only appends. A row prints once it can't change any
//! more (a later row came, or the turn ended); what's still moving (the growing group, the text being written, what the
//! agent does now) is the one transient line under them; a finished turn ends with its "Worked 2m · 14 actions" line.

use std::collections::{HashMap, HashSet};

use serde_json::Value;
use wisp_cli_api::Style;
use wisp_runtime_api::feed::{Density, Item, ItemStatus, Prefs, Row, RowKind, Via};
use wisp_runtime_api::feed_project::project;
use wisp_runtime_api::feed_reduce::Reducer;
use wisp_runtime_api::feed_words::{LiveText, Mark, Said, SubagentInfo, end_of, handoff_records, said, said_with, step_of};

use crate::term::{self, DIM, RED, YELLOW, paint};

/// How many rows of a turn already running when you attach are shown (the rest are counted).
pub const BACKLOG: usize = 12;

/// What the feed has printed so far.
#[derive(Debug)]
pub struct Printed {
    /// `(turn, row id, row kind)` printed
    rows: HashSet<(String, u64, u8)>,
    /// turns whose every row (and Worked line) is out
    whole: HashSet<String>,
    /// the transient line last drawn
    transient: Option<String>,
    /// the block the harness is writing now (the task's `live` notices)
    pub live: Option<LiveText>,
    /// Settings → Chat's Feed: Quiet, or Detailed (owner, QA D)
    pub prefs: Prefs,
    /// the subagents' turns a hand-off went to, as last looked up (turn id → its row): what it says of them (QA #7)
    pub children: HashMap<String, Value>,
    /// `(task, turn)` of subagents to look up: asked for by a hand-off still unsettled
    need: Vec<(String, String)>,
    /// subagents' turns asked for once: an ended turn waits on each one lookup, never more
    asked: std::collections::HashSet<String>,
    /// the ended turn waiting on that lookup (its rows and its answer print after it, QA r2: a finished task read
    /// "Delegated to a, b · 696ms")
    pub held: Option<String>,
}

impl Printed {
    /// The subagents' turns to look up now (each asked once per look).
    pub fn needs(&mut self) -> Vec<(String, String)> {
        let mut n = std::mem::take(&mut self.need);
        n.sort();
        n.dedup();
        n
    }

    /// Hand-off `h` has subagents not looked up yet and never asked for: asks for them (once).
    fn unknown(&mut self, h: &Item, records: &[Value]) -> bool {
        let mut any = false;
        for (_, sid, tid) in handoff_records(h.label.as_deref().unwrap_or(""), h.t, records) {
            if !self.children.contains_key(&tid) && self.asked.insert(tid.clone()) {
                self.need.push((sid, tid));
                any = true;
            }
        }
        any
    }

    /// How the subagents of hand-off `h` stand, from `records` (the lead's delegation records) and what was looked up;
    /// `settled`: every one is known and none still works.
    fn subagents(&mut self, h: &Item, records: &[Value]) -> (Vec<SubagentInfo>, bool) {
        let mut out = Vec::new();
        let found = handoff_records(h.label.as_deref().unwrap_or(""), h.t, records);
        // no record of who it went to yet (written as the call runs): not settled, so a running turn waits for it
        // rather than print "Delegated to a, b · 4s" (QA r3)
        let mut settled = !found.is_empty();
        for (name, sid, tid) in found {
            let Some(t) = self.children.get(&tid) else {
                settled = false;
                self.need.push((sid, tid));
                continue;
            };
            let status = match st(t, "status") {
                "running" | "held" | "" => ItemStatus::Running,
                "error" => ItemStatus::Failed,
                "stopped" => ItemStatus::Interrupted,
                _ => ItemStatus::Done,
            };
            if status.open() {
                settled = false;
                self.need.push((sid, tid));
            }
            let took = took(t);
            out.push(SubagentInfo { name, status, took, doing: None });
        }
        (out, settled)
    }
}

/// A turn's time, `snake` or `camel` (a synced row says `ended_at`, `runtime.turns` says `endedAt`: QA r3, a looked-up
/// subagent's hand-off line had no time), at its top or in its body.
fn at(t: &Value, snake: &str, camel: &str) -> Option<i64> {
    [t.get(snake), t.get(camel), t.pointer(&format!("/body/{camel}"))].into_iter().flatten().find_map(Value::as_i64)
}

/// How long a turn took, once it ended.
fn took(t: &Value) -> Option<i64> {
    match (at(t, "started_at", "startedAt"), at(t, "ended_at", "endedAt")) {
        (Some(a), Some(b)) if b >= a => Some(b - a),
        _ => None,
    }
}

fn st<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

#[allow(clippy::cast_possible_truncation)]
const fn tag(k: RowKind) -> u8 {
    k as u8
}

pub use wisp_runtime_api::feed_words::relative;

/// A turn's items, from the stored events of turn `id` among `events` (`(seq, t, turn, body)`), closed by its end.
fn reducer(events: &[(u64, i64, String, Value)], id: &str, turn: &Value) -> Reducer {
    let steps: Vec<_> = events.iter().filter(|e| e.2 == id).filter_map(|(seq, t, _, b)| step_of(*seq, *t, b)).collect();
    let at = at(turn, "ended_at", "endedAt").or_else(|| steps.iter().map(|x| x.t).max()).unwrap_or(0);
    Reducer::from_steps(&steps, end_of(st(turn, "status")).map(|how| (how, at)))
}

const QUIET: Prefs = Prefs { density: Density::Quiet, thinking: false, opened: Vec::new() };

impl Default for Printed {
    fn default() -> Self {
        Self {
            rows: HashSet::new(),
            whole: HashSet::new(),
            transient: None,
            live: None,
            prefs: QUIET,
            children: HashMap::new(),
            need: Vec::new(),
            asked: std::collections::HashSet::new(),
            held: None,
        }
    }
}

/// One row as a printed line (`None`: nothing to print for it: a thought, an empty prose).
fn line(f: &Reducer, r: &Row, s: &Style, cwd: &str, subs: &[SubagentInfo]) -> Option<String> {
    let width = s.width.saturating_sub(4);
    let one = |t: &str| t.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
    // a group of one call reads as that call
    let row = if r.kind == RowKind::Group && r.items.len() == 1 { Row { kind: RowKind::Tool, ..r.clone() } } else { r.clone() };
    let said: Said = said_with(f, &row, None, &|_| subs.to_vec())?;
    let text = relative(&one(&said.text), cwd);
    let note = said.note.as_deref().map(|n| relative(n, cwd)).filter(|n| !n.is_empty());
    let body = |mark: String| {
        let txt = match &note {
            Some(quiet) if row.kind == RowKind::Tool => format!("{text} {}", paint(s, DIM, quiet)),
            Some(quiet) => format!("{text} {}", paint(s, DIM, &format!("· {quiet}"))),
            None => text.clone(),
        };
        format!("  {mark} {}", term::truncate(&txt, width))
    };
    Some(match said.mark {
        Mark::Thinking => return None,
        // long prose (a plan written before the tools) is read whole, as the feed keeps it on its own row (QA r3)
        Mark::Prose if said.text.chars().count() >= wisp_runtime_api::feed_project::LONG_PROSE => said
            .text
            .lines()
            .flat_map(|l| if l.trim().is_empty() { vec![String::new()] } else { term::wrap(&relative(l, cwd), width) })
            .map(|l| format!("  {} {}", paint(s, DIM, "┆"), paint(s, DIM, &l)))
            .collect::<Vec<_>>()
            .join("\n"),
        Mark::Prose => format!("  {} {}", paint(s, DIM, "┆"), paint(s, DIM, &term::truncate(&text, width))),
        Mark::Failed => body(paint(s, RED, if row.kind == RowKind::Blocked { "⊘" } else { "✗" })),
        Mark::Interrupted => body(paint(s, DIM, "○")),
        Mark::Agent => body(paint(s, DIM, "◇")),
        Mark::Reply => body(paint(s, DIM, "›")),
        Mark::Ask => body(paint(s, YELLOW, "?")),
        Mark::Warn | Mark::Info => body(paint(s, YELLOW, "!")),
        Mark::Running | Mark::Done => body(paint(s, DIM, "▸")),
    })
}

/// The wisp hand-off a row draws, if it's one.
fn handoff<'a>(f: &'a Reducer, r: &Row) -> Option<&'a Item> {
    (r.kind == RowKind::Subagent).then(|| r.items.iter().filter_map(|n| f.get(*n)).find(|x| x.via == Some(Via::Wisp))).flatten()
}

/// The transient line of a running turn: the text being written, a thought, else what it does now.
fn moving(f: &Reducer, rows: &[Row], live: Option<&LiveText>, s: &Style) -> Option<String> {
    let w = s.width.saturating_sub(4);
    if let Some(b) = live {
        return Some(if b.thinking {
            paint(s, DIM, "  … thinking")
        } else {
            let last = b.shown().lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            format!("  {} {}", paint(s, DIM, "┆"), paint(s, DIM, &term::truncate(last, w)))
        });
    }
    let newest: Option<&Item> = f.items().last();
    if newest.is_some_and(|i| i.kind == wisp_runtime_api::feed::ItemKind::Thinking) {
        return Some(paint(s, DIM, "  … thinking"));
    }
    let now = rows.iter().find(|r| r.kind == RowKind::Now)?;
    let said = said(f, now, None)?;
    let note = said.note.map(|n| format!(" · {n}")).unwrap_or_default();
    Some(paint(s, DIM, &format!("  … {}", term::truncate(&format!("{}{note}", said.text), w))))
}

impl Printed {
    /// What the turns' steps add since the last look: lines, then the transient line when it changed (a printed line
    /// clears it, so it's drawn again after one). `events`: every stored step (`(seq, t, turn, body)`); `first`: the
    /// first look at a task already running (its finished turns aren't replayed, its running one shows a short
    /// backlog); `took`: a turn's id → its own time.
    pub fn settle(
        &mut self,
        turns: &[(String, Value)],
        events: &[(u64, i64, String, Value)],
        first: bool,
        s: &Style,
        cwd: &str,
    ) -> Vec<super::attach::Out> {
        use super::attach::Out;
        let mut out = Vec::new();
        if first {
            let running = turns.iter().rev().find(|(_, t)| end_of(st(t, "status")).is_none()).map(|(id, _)| id.clone());
            let target = running.or_else(|| turns.last().map(|(id, _)| id.clone()));
            for (id, _) in turns.iter().filter(|(id, _)| Some(id) != target.as_ref()) {
                self.whole.insert(id.clone());
            }
        }
        let mut transient = None;
        // the lead's delegation records, any turn's: a hand-off's subagents (QA #7)
        let records: Vec<Value> = turns
            .iter()
            .filter_map(|(_, t)| t.pointer("/ext/wisp.runtime/delegations").and_then(Value::as_array))
            .flatten()
            .cloned()
            .collect();
        let prefs = self.prefs.clone();
        self.held = None;
        for (id, t) in turns {
            if self.whole.contains(id) {
                continue;
            }
            let ended = end_of(st(t, "status")).is_some();
            let f = reducer(events, id, t);
            let rows = project(f.items(), true, &prefs);
            let content: Vec<&Row> = rows.iter().filter(|r| r.kind != RowKind::Now).collect();
            // the last row may still grow (a group takes the next read): it prints once something follows it
            // an ended turn's last prose is its answer, printed whole under the feed: never cut above it too
            let answer = ended && content.last().is_some_and(|r| r.kind == RowKind::Prose);
            let ready = if !ended || answer { content.len().saturating_sub(1) } else { content.len() };
            let mut todo: Vec<&Row> = content[..ready]
                .iter()
                .copied()
                .filter(|r| (ended || !r.status.open()) && !self.rows.contains(&(id.clone(), r.id, tag(r.kind))))
                .collect();
            // an ended turn's hand-off whose subagents were never looked up: the turn waits for that one lookup,
            // and so does what follows it
            if ended && todo.iter().filter_map(|r| handoff(&f, r)).fold(false, |w, h| self.unknown(h, &records) | w) {
                self.held = Some(id.clone());
                break;
            }
            // a hand-off prints once its subagents are done (or the turn ended), saying how they did; what follows
            // it waits, so the lines stay in order
            let mut lines: Vec<(&Row, String)> = Vec::new();
            for r in todo.drain(..) {
                let (subs, settled) = match handoff(&f, r) {
                    Some(h) => self.subagents(h, &records),
                    None => (Vec::new(), true),
                };
                if !settled && !ended {
                    break;
                }
                lines.extend(line(&f, r, s, cwd, &subs).map(|l| (r, l)));
            }
            let skip = if first && lines.len() > BACKLOG { lines.len() - BACKLOG } else { 0 };
            if skip > 0 {
                out.push(Out::Line(paint(s, DIM, &format!("  … {skip} earlier steps"))));
            }
            for (i, (r, l)) in lines.into_iter().enumerate() {
                self.rows.insert((id.clone(), r.id, tag(r.kind)));
                if i >= skip {
                    out.push(Out::Line(l));
                }
            }
            // a thought printed nothing: never print it again either
            for r in content[..ready].iter().filter(|r| r.kind == RowKind::Thinking) {
                self.rows.insert((id.clone(), r.id, tag(r.kind)));
            }
            if ended {
                // its work, in one line
                let took = took(t);
                let folded = project(f.items(), false, &QUIET);
                if let Some(w) =
                    folded.iter().find(|r| r.kind == RowKind::Worked && (!r.counts.is_empty() || r.failed > 0 || !r.items.is_empty()))
                    && let Some(said) = said(&f, w, took)
                {
                    out.push(Out::Line(paint(
                        s,
                        DIM,
                        &format!("  {} {}", if said.mark == Mark::Interrupted { "○" } else { "✓" }, said.text),
                    )));
                }
                self.whole.insert(id.clone());
                if self.live.as_ref().is_some_and(|b| b.turn() == id) {
                    self.live = None;
                }
            } else {
                let last = events.iter().filter(|e| e.2 == *id).map(|e| e.0).max().unwrap_or(0);
                let live = self.live.as_ref().filter(|b| b.turn() == id && b.showing(last));
                transient = moving(&f, &rows, live, s);
            }
        }
        let printed = out.iter().any(|o| matches!(o, Out::Line(_)));
        if printed {
            self.transient = None;
        }
        if transient.is_some() && transient != self.transient {
            self.transient.clone_from(&transient);
            out.extend(transient.map(Out::Thinking));
        }
        out
    }
}
