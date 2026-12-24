//! The chat feed's projection (ADR-0221 §3): a turn's items in, the rows every frontend draws out. Pure, and the same
//! function for every frontend: the web's TypeScript port is checked against the same goldens
//! (`tests/goldens/feed/`). The rules (`docs/research/chat-feed-rewrite.md` §4):
//!
//! - Quiet: reads, searches, commands and the like in a row are one `group`; an edit, an ask, a refusal, an error and a
//!   notice get a row of their own. Detailed: every call is its own row (owner, QA B);
//! - a call that failed or was cut gets its own row, but in a running Quiet turn, where it joins the group under way and
//!   counts in its `failed` (one fold, not a line per failure: QA #1); the call under way is on the `now` line only;
//! - a thought is a `thinking` line in Detailed while the turn runs, and only when asked (`Prefs.thinking`) otherwise;
//!   a running Quiet turn shows its thinking live, never as rows;
//! - a finished Quiet turn keeps long prose written before its tools (`LONG_PROSE`) on its own row (owner, QA A);
//! - a subagent's items (`parent` = its call) are drawn inside it, one level deep; wisp's hand-off joins the row of
//!   the harness's call that asked for it (one delegation, one row);
//! - Quiet: a running turn ends with a `now` line; a finished one folds its work and commentary into one `worked`
//!   line, its edits into one `edits` line, and keeps the prose after its last call as the `answer`. A turn the
//!   reader opened something in never folds under them;
//! - what you added while it ran stays in its place: each stretch between folds by itself, and the agent's reply to it
//!   (the first words after yours, the last before your next) is on its own row.

use std::collections::HashMap;

use crate::feed::{Count, Density, Item, ItemKind, ItemStatus, Prefs, Row, RowKind, Via};
use crate::model::ToolKind;

/// The rows of one turn's `items` (oldest first, as `Reducer::items` gives them). `running`: the turn hasn't ended.
pub fn project<'a>(items: impl IntoIterator<Item = &'a Item>, running: bool, prefs: &Prefs) -> Vec<Row> {
    let all: Vec<&Item> = items.into_iter().collect();
    // a harness subagent's items go inside it; one whose call isn't in this turn stays where it is
    let subagents: HashMap<&str, u64> =
        all.iter().filter(|i| i.kind == ItemKind::Subagent).filter_map(|i| Some((i.call.as_deref()?, i.id))).collect();
    let mut children: HashMap<u64, Vec<&Item>> = HashMap::new();
    let mut top = Vec::new();
    for i in &all {
        match i.parent.as_deref().and_then(|p| subagents.get(p)) {
            Some(s) if *s != i.id => children.entry(*s).or_default().push(*i),
            _ => top.push(*i),
        }
    }
    let joined = handoffs(&top, &children);
    top.retain(|i| !joined.contains_key(&i.id));
    let mut joins: HashMap<u64, Vec<u64>> = HashMap::new();
    for (w, c) in &joined {
        joins.entry(*c).or_default().push(*w);
    }
    let quiet_now = running && prefs.density == Density::Quiet && !top.is_empty();
    let counted: Vec<&Item> = all.iter().copied().filter(|i| !joined.contains_key(&i.id)).collect();
    let now_row = quiet_now.then(|| now(&counted));
    // the call under way is said on the `now` line only, never also in a group above it (QA #1)
    let under_way = now_row
        .as_ref()
        .and_then(|r| r.items.first().copied())
        .filter(|n| top.iter().any(|i| i.id == *n && i.kind == ItemKind::Tool && i.status.open()));
    if let Some(n) = under_way {
        top.retain(|i| i.id != n);
    }
    let p = Projection { prefs, children: &children, joins: &joins };
    let mut rows = p.rows(&top, running, true);
    rows.extend(now_row);
    rows
}

/// Prose this long (characters) written before a finished Quiet turn's last call stays on its own row: it's what was
/// asked for (an explanation), not narration (owner, QA A).
pub const LONG_PROSE: usize = 500;

struct Projection<'a> {
    prefs: &'a Prefs,
    children: &'a HashMap<u64, Vec<&'a Item>>,
    /// a call's wisp hand-offs (`handoffs`): drawn on the call's row, never on their own
    joins: &'a HashMap<u64, Vec<u64>>,
}

/// wisp's hand-off ("Delegated to …", `Via::Wisp`) is written while the harness's call that asked for it (wisp's
/// `delegate` tool, read as an agent call) still runs: the two are one delegation, one row. Each hand-off joins the
/// newest agent call of the harness that has no subagent steps of its own, opened at or before it and not ended
/// before it. Hand-off id → call id; pure, so the same items join the same way whatever order their steps came in.
fn handoffs(top: &[&Item], children: &HashMap<u64, Vec<&Item>>) -> HashMap<u64, u64> {
    let mut out = HashMap::new();
    for w in top.iter().filter(|i| i.kind == ItemKind::Subagent && i.via == Some(Via::Wisp)) {
        let call = top
            .iter()
            .filter(|c| c.kind == ItemKind::Subagent && c.via == Some(Via::Harness) && c.id < w.id && !children.contains_key(&c.id))
            .filter(|c| c.end.is_none_or(|e| e >= w.t))
            .max_by_key(|c| c.id);
        if let Some(c) = call {
            out.insert(w.id, c.id);
        }
    }
    out
}

impl Projection<'_> {
    /// `items`' rows; `nest`: a subagent among them draws its own items (one level deep, never deeper).
    fn rows(&self, items: &[&Item], running: bool, nest: bool) -> Vec<Row> {
        let opened = items.iter().any(|i| self.prefs.opened.contains(&i.id));
        if !running
            && !opened
            && self.prefs.density == Density::Quiet
            && let Some(rows) = self.stretches(items, nest).or_else(|| self.folded(items, nest))
        {
            return rows;
        }
        let quiet = self.prefs.density == Density::Quiet;
        let mut out = Vec::new();
        let mut group: Vec<&Item> = Vec::new();
        for (n, i) in items.iter().enumerate() {
            if self.groups(i, running) {
                group.push(i);
                continue;
            }
            // a running Quiet turn's thought never splits its group (QA r2 #2): with Show thinking it joins the group
            // it sits in (opens with it, counts as nothing), else it isn't drawn; the one being written is the working
            // line's "Thinking…"
            if i.kind == ItemKind::Thinking && running && quiet {
                if self.prefs.thinking && !group.is_empty() && !i.status.open() {
                    group.push(i);
                }
                if !self.prefs.thinking || !group.is_empty() || i.status.open() {
                    continue;
                }
            }
            flush(&mut group, &mut out);
            match i.kind {
                ItemKind::Thinking if (running && !quiet) || self.prefs.thinking => {
                    let mut r = row(RowKind::Thinking, i);
                    r.end = items.get(n + 1).map(|x| x.t).or(if running { None } else { i.end });
                    out.push(r);
                }
                ItemKind::Thinking => {}
                ItemKind::Text => out.push(row(RowKind::Prose, i)),
                _ => out.push(self.own(i, nest)),
            }
        }
        flush(&mut group, &mut out);
        out
    }

    /// A call that goes in a group (Quiet only: Detailed draws every call on its own row): one that isn't an edit, a
    /// subagent or an ask, and that ended well or still runs; one that failed or was cut too while the turn runs.
    fn groups(&self, i: &Item, running: bool) -> bool {
        self.prefs.density == Density::Quiet && i.kind == ItemKind::Tool && i.tool != Some(ToolKind::Edit) && (running || fine(i))
    }

    /// The row of an item that is never grouped or folded away.
    fn own(&self, i: &Item, nest: bool) -> Row {
        let mut r = row(
            match i.kind {
                ItemKind::Subagent => RowKind::Subagent,
                ItemKind::Ask => RowKind::Ask,
                ItemKind::Blocked => RowKind::Blocked,
                ItemKind::Error => RowKind::Error,
                ItemKind::Notice => RowKind::Notice,
                ItemKind::Text => RowKind::Prose,
                ItemKind::Thinking => RowKind::Thinking,
                ItemKind::Tool => RowKind::Tool,
            },
            i,
        );
        if let Some(w) = self.joins.get(&i.id) {
            r.items.extend(w);
        }
        if nest
            && i.kind == ItemKind::Subagent
            && let Some(kids) = self.children.get(&i.id)
        {
            r.children = self.rows(kids, i.status.open(), false);
        }
        r
    }

    /// A finished Quiet turn you wrote into while it ran: what you added stays where you said it, each stretch between
    /// folds by itself, and what the agent answered you with is never in a fold: the first thing it said after your
    /// words, and the last thing before your next ones. `None`: you added nothing.
    fn stretches(&self, items: &[&Item], nest: bool) -> Option<Vec<Row>> {
        items.iter().any(|i| added(i)).then_some(())?;
        let mut out = Vec::new();
        let mut after_you = false;
        let mut left = items;
        loop {
            let next = left.iter().position(|i| added(i));
            let part = &left[..next.unwrap_or(left.len())];
            let says = |i: &&Item| i.kind == ItemKind::Text;
            let call = |i: &&Item| matches!(i.kind, ItemKind::Tool | ItemKind::Subagent);
            // the one thing it said before it set to work stays above that work
            let only = part.iter().filter(|i| says(i)).count() == 1;
            let first = part.iter().position(says).filter(|n| (after_you || only) && !part[..*n].iter().any(call));
            // the turn's own answer is after its last call already
            let last = part.iter().rposition(says).filter(|n| Some(*n) != first && (next.is_some() || part[*n..].iter().any(call)));
            let work: Vec<&Item> =
                part.iter().enumerate().filter(|(n, _)| Some(*n) != first && Some(*n) != last).map(|(_, i)| *i).collect();
            out.extend(first.map(|n| row(RowKind::Prose, part[n])));
            match self.folded(&work, nest) {
                Some(rows) => out.extend(rows),
                None => out.extend(work.iter().filter(|i| i.kind != ItemKind::Thinking || self.prefs.thinking).map(|i| self.own(i, nest))),
            }
            out.extend(last.map(|n| row(RowKind::Prose, part[n])));
            let Some(n) = next else { return Some(out) };
            out.push(self.own(left[n], nest));
            after_you = true;
            left = &left[n + 1..];
        }
    }

    /// A finished Quiet turn: its work and commentary as one `worked` line, its edits as one `edits` line, what must
    /// never hide (failures, asks, subagents, refusals, errors, notices) on its own rows, then the answer. `None`: it
    /// called nothing, so there's nothing to fold.
    fn folded(&self, items: &[&Item], nest: bool) -> Option<Vec<Row>> {
        let last = items.iter().rposition(|i| matches!(i.kind, ItemKind::Tool | ItemKind::Subagent))?;
        let (work, after) = items.split_at(last + 1);
        // the thoughts after the last call belong to the work too: only the prose is the answer (QA #2)
        let tail = after.iter().position(|i| i.kind != ItemKind::Thinking).unwrap_or(after.len());
        let (thoughts, answer) = after.split_at(tail);
        let mut worked = Row {
            id: items[0].id,
            kind: RowKind::Worked,
            status: turn_status(items),
            items: Vec::new(),
            counts: Vec::new(),
            failed: 0,
            t: items[0].t,
            end: work.iter().filter_map(|i| i.end.or(Some(i.t))).max(),
            children: Vec::new(),
        };
        let mut held: Vec<&Item> = Vec::new();
        let mut edits: Vec<&Item> = Vec::new();
        let mut shown = Vec::new();
        // long prose written before any of the work it folds: above the Worked line, where it was (QA r2)
        let mut before = Vec::new();
        for i in work.iter().chain(thoughts) {
            match i.kind {
                // a thought is kept only when asked (QA #5)
                ItemKind::Thinking if self.prefs.thinking => worked.items.push(i.id),
                ItemKind::Thinking => {}
                ItemKind::Text if i.text.as_deref().is_some_and(|t| t.chars().count() >= LONG_PROSE) => {
                    if held.is_empty() && edits.is_empty() && shown.is_empty() {
                        before.push(row(RowKind::Prose, i));
                    } else {
                        shown.push(row(RowKind::Prose, i));
                    }
                }
                ItemKind::Text => worked.items.push(i.id),
                // a call that ended well hides in the fold; one that failed or was cut never does (one still open in
                // a finished subagent ended with it: its harness never said)
                ItemKind::Tool if fine(i) && i.tool == Some(ToolKind::Edit) => edits.push(i),
                ItemKind::Tool if fine(i) => {
                    worked.items.push(i.id);
                    held.push(i);
                }
                _ => shown.push(self.own(i, nest)),
            }
        }
        // what it says it did is what it holds (QA #2)
        worked.counts = counts(&held);
        // keyed by the first item it folds, never by one drawn on its own row (`0`: it folds nothing, all failed)
        worked.id = worked.items.first().copied().unwrap_or(0);
        // the failed calls are drawn on their own rows below it: it doesn't count what it doesn't hold (QA r2)
        // a fold that holds no call says nothing ("Worked 7s · 0 actions" over thoughts, an only-edits turn or a failed
        // call: QA r3): what it would hold stays in its place, a row each
        let mut out = before;
        if held.is_empty() {
            out.extend(
                work.iter()
                    .chain(thoughts)
                    .filter(|i| worked.items.contains(&i.id))
                    .map(|i| row(if i.kind == ItemKind::Thinking { RowKind::Thinking } else { RowKind::Prose }, i)),
            );
        } else {
            out.push(worked);
        }
        if let Some(first) = edits.first() {
            let mut r = row(RowKind::Edits, first);
            r.items = edits.iter().map(|i| i.id).collect();
            // files, not calls: two edits to one file are "Edited 1 file" (QA r2)
            let mut files: Vec<&str> = edits.iter().map(|i| i.file.as_deref().unwrap_or("")).collect();
            files.sort_unstable();
            files.dedup();
            r.counts = vec![Count { tool: ToolKind::Edit, n: u32::try_from(files.len()).unwrap_or(u32::MAX) }];
            r.end = edits.iter().filter_map(|i| i.end).max();
            out.push(r);
        }
        out.extend(shown);
        out.extend(answer.iter().filter(|i| i.kind != ItemKind::Thinking || self.prefs.thinking).map(|i| match i.kind {
            ItemKind::Text => row(RowKind::Answer, i),
            ItemKind::Thinking => row(RowKind::Thinking, i),
            _ => self.own(i, nest),
        }));
        Some(out)
    }
}

/// What you added while it worked (the runtime's `join`), not an answer to something it asked.
fn added(i: &Item) -> bool {
    i.kind == ItemKind::Ask && i.label.as_deref().is_some_and(|l| l.starts_with("You added: "))
}

/// A call a fold may hide: not failed, not cut.
const fn fine(i: &Item) -> bool {
    !matches!(i.status, ItemStatus::Failed | ItemStatus::Interrupted)
}

/// Ends the group under way: one row where its first call was.
fn flush(group: &mut Vec<&Item>, out: &mut Vec<Row>) {
    let Some(first) = group.first() else { return };
    let mut r = row(RowKind::Group, first);
    r.items = group.iter().map(|i| i.id).collect();
    r.counts = counts(group);
    r.failed = u32::try_from(group.iter().filter(|i| i.status == ItemStatus::Failed).count()).unwrap_or(u32::MAX);
    r.status = if group.iter().any(|i| i.status.open()) { ItemStatus::Running } else { ItemStatus::Done };
    r.end = if r.status.open() { None } else { group.iter().filter_map(|i| i.end).max() };
    out.push(r);
    group.clear();
}

/// A running Quiet turn's last line: its newest call (or newest item), every call so far, since its first item.
fn now(all: &[&Item]) -> Row {
    let calls: Vec<&Item> = all.iter().copied().filter(|i| i.kind.is_call()).collect();
    let newest = all.iter().rev().find(|i| i.status.open()).or_else(|| calls.last()).or_else(|| all.last());
    Row {
        id: 0,
        kind: RowKind::Now,
        status: ItemStatus::Running,
        items: newest.map(|i| vec![i.id]).unwrap_or_default(),
        counts: counts(&calls),
        failed: 0,
        t: all.first().map_or(0, |i| i.t),
        end: None,
        children: Vec::new(),
    }
}

/// How a finished turn ended, as its items say: cut when any was interrupted.
fn turn_status(items: &[&Item]) -> ItemStatus {
    if items.iter().any(|i| i.status == ItemStatus::Interrupted) { ItemStatus::Interrupted } else { ItemStatus::Done }
}

fn row(kind: RowKind, i: &Item) -> Row {
    Row { id: i.id, kind, status: i.status, items: vec![i.id], counts: Vec::new(), failed: 0, t: i.t, end: i.end, children: Vec::new() }
}

/// Calls by kind, in the order each kind first came; a subagent counts as `agent`, an ask as `ask`.
fn counts(calls: &[&Item]) -> Vec<Count> {
    let mut out: Vec<Count> = Vec::new();
    // a harness's wait line ("Waiting on 2 background tasks") shows, but is neither a tool nor an action (v1 R3-09)
    for i in calls.iter().filter(|i| {
        !matches!(i.kind, ItemKind::Thinking | ItemKind::Text) && !matches!(i.tool, Some(ToolKind::Wait | ToolKind::Background))
    }) {
        let tool = i.tool.unwrap_or_default();
        match out.iter_mut().find(|c| c.tool == tool) {
            Some(c) => c.n += 1,
            None => out.push(Count { tool, n: 1 }),
        }
    }
    out
}
