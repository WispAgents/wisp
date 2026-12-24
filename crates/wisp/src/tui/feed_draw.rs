//! A turn's steps as the chat feed draws them (ADR-0221): its items projected into rows (Settings → Chat → Feed:
//! Quiet or Detailed), each row in the words every frontend says ([`wisp_runtime_api::feed_words`]), then the text
//! the harness is writing now. Quiet: the work between two messages is one line of counts, a running turn ends with
//! what it does now, and a finished one folds its work into "Worked 2m · 14 actions", which Space opens.
//!
//! Keys (what the step cursor sits on and Space opens): a call is its item's `seq`; a row that holds others (a group,
//! the edits, the folded work, a subagent, a thought) is `-(id × 8 + its kind)`, so the two never meet.

use std::collections::{BTreeMap, HashMap};

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use serde_json::Value;
use wisp_runtime_api::feed::{Item, ItemKind, ItemStatus, Row, RowKind, Via};
use wisp_runtime_api::feed_reduce::Reducer;
use wisp_runtime_api::feed_words::{Mark, Said, SubagentInfo, handoff_records, said, said_with};
use wisp_tui_api::diff;

use super::app::App;
use super::draw::{G, band, cut, g, shine, tool_line, wrap_all};
use super::model::{OUTPUT_LINES, Transcript, s};

type Out = Vec<(Line<'static>, Option<i64>)>;

/// A row that holds others: its key (see the module's doc).
fn holder(id: u64, kind: RowKind) -> i64 {
    let tag = match kind {
        RowKind::Group => 1,
        RowKind::Edits => 2,
        RowKind::Worked => 3,
        RowKind::Subagent => 4,
        _ => 5,
    };
    -(i64::try_from(id).unwrap_or(i64::MAX / 8) * 8 + tag)
}

fn key(id: u64) -> i64 {
    i64::try_from(id).unwrap_or(i64::MAX)
}

/// Words compared as words: line ends and runs of spaces don't make two texts different.
fn squash(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A file's lines: each recorded edit's `(+, −)`, then the file's net.
type Figures = (Vec<(usize, usize)>, (usize, usize));

struct Cx<'a> {
    app: &'a App,
    t: &'a Transcript,
    f: &'a Reducer,
    /// the stored steps by seq: a call's line reads its own step (its verb, file and diff)
    steps: BTreeMap<i64, Value>,
    gl: G,
    w: usize,
    /// the turn's own time, for its `worked` line
    took: Option<i64>,
    /// how the subagents of each wisp hand-off stand, by the hand-off's item (QA #7)
    subs: HashMap<u64, Vec<SubagentInfo>>,
    /// each changed file's lines, from what the turn recorded: every edit's own, then the file's net (QA r4: the
    /// TUI's edit rows had no figures, Claude's edit steps carry no diff)
    figures: HashMap<String, Figures>,
}

/// How the subagents of each wisp hand-off in `f` stand: the lead's delegation records (any of its turns) matched by
/// name and time, then each child's list row (the web's hand-off card reads the same: delegations.ts).
fn handoffs(app: &App, t: &Transcript, f: &Reducer) -> HashMap<u64, Vec<SubagentInfo>> {
    let mut out = HashMap::new();
    let hands: Vec<&Item> = f.items().filter(|i| i.via == Some(Via::Wisp)).collect();
    if hands.is_empty() {
        return out;
    }
    let records: Vec<Value> = t
        .turns()
        .iter()
        .filter_map(|x| x.pointer("/ext/wisp.runtime/delegations").or_else(|| x.pointer("/body/ext/wisp.runtime/delegations")))
        .filter_map(Value::as_array)
        .flatten()
        .cloned()
        .collect();
    let now = app.now;
    for h in hands {
        let list = handoff_records(h.label.as_deref().unwrap_or(""), h.t, &records)
            .into_iter()
            .map(|(name, sid, _)| {
                let row = app.tasks.rows.get(&sid).or_else(|| app.tasks.rows.iter().find(|(k, _)| k.ends_with(&sid)).map(|(_, v)| v));
                sub_info(name, row, now)
            })
            .collect();
        out.insert(h.id, list);
    }
    out
}

/// A subagent as its list row says it stands (the web's `subagentState`); no row (another computer's): done.
fn sub_info(name: String, row: Option<&Value>, now: i64) -> SubagentInfo {
    let Some(r) = row else { return SubagentInfo { name, status: ItemStatus::Done, took: None, doing: None } };
    let (state, status, halt) = (s(r, "state"), s(r, "status"), s(r, "halt"));
    let st = if state == "running" || state == "waiting" {
        ItemStatus::Running
    } else if r.get("stopped") == Some(&Value::Bool(true)) || status == "stopped" {
        ItemStatus::Interrupted
    } else if halt == "failed" || halt == "refused" || status == "error" || status == "failed" || state == "error" {
        ItemStatus::Failed
    } else {
        ItemStatus::Done
    };
    let n = |k: &str| r.get(k).and_then(Value::as_i64).filter(|x| *x > 0);
    let start = n("startedAt").or_else(|| n("createdAt"));
    let end = n("endedAt").or(if st.open() { Some(now) } else { n("updatedAt") });
    let took = start.zip(end).map(|(a, b)| b - a).filter(|d| *d >= 0);
    // its paths as its own folder names them (QA #15)
    let cwd = s(r, "cwd");
    let live = s(r, "live");
    let doing =
        (st.open() && !live.is_empty()).then(|| if cwd.is_empty() { live.to_owned() } else { live.replace(&format!("{cwd}/"), "") });
    SubagentInfo { name, status: st, took, doing }
}

impl Cx<'_> {
    fn indent(depth: usize) -> Span<'static> {
        Span::raw("  ".repeat(depth))
    }

    fn add(&self, lines: Vec<Line<'static>>, k: Option<i64>, out: &mut Out) {
        out.extend(wrap_all(lines, self.w).into_iter().map(|l| (l, k)));
    }

    fn open(&self, k: i64) -> bool {
        self.t.expanded.contains(&k)
    }

    fn mark(&self, m: Mark) -> (String, Style) {
        let (th, gl) = (&self.app.th, &self.gl);
        match m {
            Mark::Running => (gl.half().to_owned(), Style::default().fg(th.info)),
            Mark::Done => (gl.ok().to_owned(), th.faint()),
            Mark::Failed => (gl.no().to_owned(), Style::default().fg(th.bad)),
            Mark::Interrupted => (gl.pick("○", "o").to_owned(), th.dim()),
            Mark::Thinking => (gl.pick("✻", "*").to_owned(), th.dim()),
            Mark::Agent => (gl.pick("◇", "+").to_owned(), Style::default().fg(th.accent_ink)),
            Mark::Ask => ("?".to_owned(), Style::default().fg(th.warn)),
            Mark::Reply => (gl.prompt().to_owned(), Style::default().fg(th.accent_ink)),
            Mark::Warn => ("!".to_owned(), Style::default().fg(th.warn)),
            Mark::Info | Mark::Prose => ("·".to_owned(), th.dim()),
        }
    }

    /// One line in words: the cursor's bar, the mark, the text, its note, and `⋯` when it opens to more.
    fn line(&self, said: &Said, k: Option<i64>, opens: bool, depth: usize) -> Line<'static> {
        let th = &self.app.th;
        let at = k.is_some() && self.app.cursor == k;
        let (mark, mark_st) = self.mark(said.mark);
        let text_st = match said.mark {
            Mark::Thinking | Mark::Interrupted => th.dim(),
            Mark::Failed => th.text(),
            Mark::Reply => Style::default().fg(th.accent_ink),
            _ => Style::default().fg(th.ink2),
        };
        let first = said.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
        let mut spans = vec![
            Span::styled(if at { self.gl.bar() } else { " " }, Style::default().fg(th.accent)),
            Self::indent(depth),
            Span::raw(" "),
            Span::styled(format!("{mark} "), mark_st.add_modifier(Modifier::BOLD)),
            Span::styled(first, text_st),
        ];
        if let Some(n) = said.note.as_ref().filter(|n| !n.is_empty()) {
            spans.push(Span::styled(format!(" · {n}"), th.dim()));
        }
        if opens && k.is_some_and(|k| !self.open(k)) {
            spans.push(Span::styled(format!("  {}", self.gl.more()), th.dim()));
        }
        if at { band(spans, self.w, th.sel) } else { Line::from(spans) }
    }

    /// `+a −d` after a line, when there's something to say.
    fn nums(&self, l: &mut Line<'static>, (a, d): (usize, usize)) {
        if a + d > 0 {
            let th = &self.app.th;
            l.spans.push(Span::styled(format!("  +{a}"), Style::default().fg(th.add)));
            l.spans.push(Span::styled(format!(" −{d}"), Style::default().fg(th.del)));
        }
    }

    /// An edit's own lines: the how-manyth edit to its file that worked, among the turn's recorded edits to it.
    fn edit_nums(&self, i: &Item) -> Option<(usize, usize)> {
        let file = i.file.as_deref()?;
        let ok = |x: &Item| x.tool == Some(wisp_runtime_api::model::ToolKind::Edit) && x.status != ItemStatus::Failed;
        if !ok(i) {
            return None;
        }
        let nth = self.f.items().take_while(|x| x.id != i.id).filter(|x| ok(x) && x.file.as_deref() == Some(file)).count();
        self.figures.get(file).and_then(|(each, _)| each.get(nth).copied())
    }

    /// The text under an open row, quieter, behind `↳`.
    fn under(&self, lines: Vec<Line<'static>>, depth: usize) -> Vec<Line<'static>> {
        let th = &self.app.th;
        let lead = |i: usize| Span::styled(format!("{}    {} ", "  ".repeat(depth), if i == 0 { self.gl.sub() } else { " " }), th.dim());
        lines.into_iter().enumerate().map(|(i, l)| Line::from([vec![lead(i)], l.spans].concat()).style(l.style)).collect()
    }

    /// One item on its own line (inside a group, the folded work, or a row of one call).
    fn item(&self, id: u64, depth: usize, out: &mut Out) {
        let Some(i) = self.f.get(id) else { return };
        let th = &self.app.th;
        match i.kind {
            ItemKind::Tool => {
                let k = key(id);
                let open = self.open(k);
                let state = match i.status {
                    s if s.open() => Mark::Running,
                    wisp_runtime_api::feed::ItemStatus::Failed => Mark::Failed,
                    wisp_runtime_api::feed::ItemStatus::Interrupted => Mark::Interrupted,
                    _ => Mark::Done,
                };
                let mut step = self.steps.get(&k).cloned().unwrap_or(Value::Null);
                // "Reading a.ts" while it runs, "Read a.ts" once it ended (QA #3)
                if let Some(l) = step.get("label").and_then(Value::as_str).map(|l| wisp_runtime_api::feed_words::settled_label(l, i.status))
                {
                    step["label"] = Value::String(l);
                }
                let mut l = tool_line(self.app, &step, state, open, self.app.cursor == Some(k), self.w);
                // a diff-less edit (Claude's) says its lines from what the turn recorded
                if s(&step, "detail").is_empty()
                    && let Some(n) = self.edit_nums(i)
                {
                    self.nums(&mut l, n);
                }
                if depth > 0 {
                    l.spans.insert(1, Self::indent(depth));
                }
                out.push((l, Some(k)));
                if open {
                    let text = i.out.as_ref().map_or("", |o| o.text.as_str());
                    // wisp's "Waiting on subagents" opens to what each came back with, not its JSON (QA #9)
                    let reports = (i.tool == Some(wisp_runtime_api::model::ToolKind::Wait))
                        .then(|| wisp_runtime_api::feed_words::wait_reports(text))
                        .flatten();
                    let body = self.tool_body(&step, reports.as_deref().unwrap_or(text), k);
                    self.add(self.under(body, depth), Some(k), out);
                }
            }
            ItemKind::Text => {
                let said = Said { mark: Mark::Prose, text: i.text.clone().unwrap_or_default(), note: None, body: None };
                if !said.text.trim().is_empty() {
                    let first = said.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
                    out.push((
                        Line::from(vec![
                            Span::raw(format!("   {}", "  ".repeat(depth))),
                            Span::styled(cut(&first, self.w.saturating_sub(3 + depth * 2)), th.dim()),
                        ]),
                        None,
                    ));
                }
            }
            _ => {
                // anything else (a thought, a subagent, an ask, an error) as its own row says it
                let row = Row {
                    id,
                    kind: row_kind(i.kind),
                    status: i.status,
                    items: vec![id],
                    counts: Vec::new(),
                    failed: 0,
                    t: i.t,
                    end: i.end,
                    children: Vec::new(),
                };
                self.row(&row, depth, out);
            }
        }
    }

    /// An open call's detail (a diff drawn as one) and its output, cut at [`OUTPUT_LINES`] unless shown whole.
    fn tool_body(&self, step: &Value, output: &str, k: i64) -> Vec<Line<'static>> {
        let th = &self.app.th;
        let detail = s(step, "detail");
        let mut body: Vec<Line<'static>> = match diff::parse_unified(detail) {
            Some(rows) => diff::render(&rows, u16::try_from(self.w.saturating_sub(6)).unwrap_or(u16::MAX), th).0,
            None => detail.lines().map(|l| Line::from(Span::styled(l.to_owned(), th.text()))).collect(),
        };
        let output = if s(step, "output").is_empty() { output } else { s(step, "output") };
        // a long output is cut, and says so: 40 lines with nothing after them read as all of it
        let all = self.t.full.contains(&k);
        let n = output.lines().count();
        body.extend(
            output
                .lines()
                .take(if all { n } else { OUTPUT_LINES })
                .map(|l| Line::from(Span::styled(l.to_owned(), Style::default().fg(th.ink2)))),
        );
        if !all && n > OUTPUT_LINES {
            body.push(Line::from(Span::styled(
                format!("{} {} more lines · Enter shows all", self.gl.pick("…", "..."), n - OUTPUT_LINES),
                th.dim(),
            )));
        }
        body
    }

    /// One projected row, and what it holds when it's open.
    fn row(&self, r: &Row, depth: usize, out: &mut Out) {
        let th = &self.app.th;
        match r.kind {
            RowKind::Prose | RowKind::Answer => {
                if let Some(said) = said(self.f, r, None) {
                    let md = wisp_tui_api::blocks::markdown(&said.text, th);
                    let md = if depth == 0 {
                        md
                    } else {
                        md.into_iter().map(|l| Line::from([vec![Self::indent(depth + 1)], l.spans].concat()).style(l.style)).collect()
                    };
                    self.add(md, None, out);
                }
            }
            RowKind::Tool => self.item(r.id, depth, out),
            // Detailed: one call is its own row, not a group of one
            RowKind::Group if r.items.len() == 1 && self.app.tasks.feed_prefs().density == wisp_runtime_api::feed::Density::Detailed => {
                self.item(r.id, depth, out);
            }
            RowKind::Group | RowKind::Edits | RowKind::Worked | RowKind::Thinking | RowKind::Subagent => {
                let look = |i: &Item| self.subs.get(&i.id).cloned().unwrap_or_default();
                let Some(said) = said_with(self.f, r, if r.kind == RowKind::Worked { self.took } else { None }, &look) else { return };
                let k = holder(r.id, r.kind);
                let handed: Vec<SubagentInfo> = if r.kind == RowKind::Subagent && r.children.is_empty() {
                    r.items.iter().filter_map(|n| self.f.get(*n)).find(|x| x.via == Some(Via::Wisp)).map(look).unwrap_or_default()
                } else {
                    Vec::new()
                };
                // a call opened inside keeps its row open: what the reader opened never folds away under them
                let inside = r.items.iter().any(|n| self.open(key(*n)));
                let opens = match r.kind {
                    RowKind::Thinking => said.body.is_some(),
                    // a hand-off opens to its subagents, one line each (QA #7)
                    RowKind::Subagent => !r.children.is_empty() || !handed.is_empty(),
                    _ => !r.items.is_empty(),
                };
                let mut l = self.line(&said, Some(k), opens, depth);
                if r.kind == RowKind::Edits {
                    // the files' net lines, each file once, as the diff counts them (QA r4)
                    let mut files: Vec<&str> = r.items.iter().filter_map(|n| self.f.get(*n)).filter_map(|i| i.file.as_deref()).collect();
                    files.sort_unstable();
                    files.dedup();
                    let sum = files.iter().filter_map(|f| self.figures.get(*f)).fold((0, 0), |(a, d), (_, n)| (a + n.0, d + n.1));
                    self.nums(&mut l, sum);
                }
                out.push((l, Some(k)));
                if !(self.open(k) || inside) || !opens {
                    return;
                }
                match r.kind {
                    RowKind::Thinking => {
                        let body = wisp_tui_api::blocks::markdown(said.body.as_deref().unwrap_or(""), th);
                        let body = body.into_iter().map(|l| Line::from(l.spans).style(th.dim())).collect();
                        self.add(self.under(body, depth), Some(k), out);
                    }
                    RowKind::Subagent => {
                        for c in &r.children {
                            self.row(c, depth + 1, out);
                        }
                        for x in &handed {
                            let (mark, word) = match x.status {
                                ItemStatus::Streaming | ItemStatus::Running => (Mark::Running, "working"),
                                ItemStatus::Failed => (Mark::Failed, "failed"),
                                ItemStatus::Interrupted => (Mark::Interrupted, "stopped"),
                                ItemStatus::Done => (Mark::Done, "done"),
                            };
                            let mut note = vec![word.to_owned()];
                            note.extend(x.doing.clone());
                            note.extend(x.took.map(wisp_runtime_api::feed_words::duration));
                            let said = Said { mark, text: x.name.clone(), note: Some(note.join(" · ")), body: None };
                            out.push((self.line(&said, None, false, depth + 1), None));
                        }
                    }
                    _ => {
                        for n in &r.items {
                            self.item(*n, depth + 1, out);
                        }
                    }
                }
            }
            RowKind::Ask | RowKind::Blocked | RowKind::Error | RowKind::Notice | RowKind::Now => {
                if let Some(said) = said(self.f, r, None) {
                    // a refusal or an error says all of itself: its first line here, the rest under it
                    let rest: Vec<String> = said.text.lines().skip(1).filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
                    out.push((self.line(&said, None, false, depth), None));
                    if matches!(r.kind, RowKind::Error | RowKind::Blocked) && !rest.is_empty() {
                        let lines = rest
                            .into_iter()
                            .take(OUTPUT_LINES)
                            .map(|l| Line::from(Span::styled(l, Style::default().fg(th.ink2))))
                            .collect();
                        self.add(self.under(lines, depth), None, out);
                    }
                }
            }
        }
    }
}

/// The row kind an item stands as alone.
const fn row_kind(k: ItemKind) -> RowKind {
    match k {
        ItemKind::Text => RowKind::Prose,
        ItemKind::Thinking => RowKind::Thinking,
        ItemKind::Tool => RowKind::Tool,
        ItemKind::Subagent => RowKind::Subagent,
        ItemKind::Ask => RowKind::Ask,
        ItemKind::Blocked => RowKind::Blocked,
        ItemKind::Error => RowKind::Error,
        ItemKind::Notice => RowKind::Notice,
    }
}

/// The answer under the feed is drawn from the turn: its last prose isn't drawn twice when it is that answer, in any of
/// the ways it may be written (the shell's `shownAnswers`: the raw answer, the turn's text, its last markdown block).
fn drawn_below(turn: &Value, last: &str) -> bool {
    let blocks = turn.pointer("/presentation/blocks").and_then(Value::as_array);
    let markdown =
        blocks.and_then(|b| b.iter().rev().find(|x| s(x, "type") == "markdown" && !s(x, "text").trim().is_empty())).map(|x| s(x, "text"));
    let b = squash(last);
    !b.is_empty()
        && [Some(s(turn, "answer")), Some(s(turn, "text")), markdown]
            .into_iter()
            .flatten()
            .map(squash)
            .filter(|a| !a.is_empty())
            .any(|a| a == b || a.starts_with(&b) || b.starts_with(&a))
}

/// A turn's feed, top to bottom, wrapped at `w`: lines, and the key each line is (for the cursor and clicks).
pub fn turn_feed(app: &App, t: &Transcript, turn: &Value, live: bool, w: usize) -> Out {
    let prefs = app.tasks.feed_prefs();
    let (feed, mut rows) = t.feed(turn, &prefs);
    let id = s(turn, "id");
    let steps: BTreeMap<i64, Value> = t.events(id).into_iter().collect();
    let last_seq = steps.keys().next_back().copied().and_then(|x| u64::try_from(x).ok()).unwrap_or(0);
    // a synced row says `started_at`; its body (merged in) `endedAt` (QA r4: "Worked 0ms" after a restart)
    let at = |k: &str, c: &str| turn.get(k).or_else(|| turn.get(c)).and_then(Value::as_i64);
    let took = match (at("started_at", "startedAt"), at("ended_at", "endedAt")) {
        (Some(start), Some(end)) if end >= start => Some(end - start),
        _ => None,
    };
    if !live
        && let Some(last) = rows.last()
        && matches!(last.kind, RowKind::Prose | RowKind::Answer)
        && drawn_below(turn, last.items.first().and_then(|n| feed.get(*n)).and_then(|i| i.text.as_deref()).unwrap_or(""))
    {
        rows.pop();
    }
    let now = rows.last().filter(|r| r.kind == RowKind::Now).cloned();
    if now.is_some() {
        rows.pop();
    }
    let subs = handoffs(app, t, &feed);
    let figures = turn.pointer("/ext/wisp.runtime/changes").and_then(Value::as_array).into_iter().flatten().map(|c| {
        let edits = c.get("edits").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let each = edits.iter().map(|e| diff::counts(&diff::lines(s(e, "before"), s(e, "after")))).collect();
        let net = super::draw::chain_edits(edits)
            .iter()
            .map(|(b, a)| diff::counts(&diff::lines(b, a)))
            .fold((0, 0), |x, y| (x.0 + y.0, x.1 + y.1));
        (s(c, "file").to_owned(), (each, net))
    });
    let cx = Cx { app, t, f: &feed, steps, gl: g(app), w, took, subs, figures: figures.collect() };
    let mut out = Out::new();
    for r in &rows {
        cx.row(r, 0, &mut out);
    }
    // the block being written now, until its stored step lands
    if live && let Some(b) = t.live.as_ref().filter(|b| b.turn() == id && b.showing(last_seq)) {
        if b.thinking {
            let said = Said { mark: Mark::Thinking, text: "Thinking…".to_owned(), note: None, body: None };
            out.push((cx.line(&said, None, false, 0), None));
        } else {
            cx.add(wisp_tui_api::blocks::markdown(b.shown(), &app.th), None, &mut out);
        }
    }
    if let Some(r) = now {
        let first = out.len();
        // words being written live, with no call under way: it writes (or thinks), not the last call it ran (QA #6)
        let open_call = r.items.first().and_then(|n| feed.get(*n)).is_some_and(|i| i.kind.is_call() && i.status.open());
        match t.live.as_ref().filter(|b| !open_call && b.turn() == id && !b.ended && b.showing(last_seq)) {
            Some(b) => {
                let n = wisp_runtime_api::feed_words::calls(&r.counts);
                let text = if b.thinking { "Thinking…" } else { "Writing" }.to_owned();
                let said = Said { mark: Mark::Running, text, note: (n > 0).then(|| wisp_runtime_api::feed_words::actions(n)), body: None };
                out.push((cx.line(&said, None, false, 0), None));
            }
            None => cx.row(&r, 0, &mut out),
        }
        // the one line that moves: its bar and mark stay as they are
        if let Some((l, _)) = out.get_mut(first) {
            let at = l.spans.len().min(4);
            let words = Line::from(l.spans.split_off(at));
            l.spans.extend(shine(words, app).spans);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_holders_key_never_meets_a_calls() {
        assert!(holder(7, RowKind::Group) < 0);
        assert_ne!(holder(7, RowKind::Group), holder(7, RowKind::Worked));
        assert_eq!(key(7), 7);
    }

    #[test]
    fn the_answer_below_isnt_drawn_twice() {
        let turn = serde_json::json!({ "text": "All done.\n\nThe tests pass." });
        assert!(drawn_below(&turn, "All done. The tests pass."));
        assert!(!drawn_below(&turn, "Let me look at the config first."));
        let blocks = serde_json::json!({ "text": "", "presentation": { "blocks": [{ "type": "markdown", "text": "Fixed it." }, { "type": "hero", "title": "x" }] } });
        assert!(drawn_below(&blocks, "Fixed it."), "its last markdown block");
        assert!(!drawn_below(&blocks, "Looking at the logs."), "commentary isn't the answer");
    }
}
