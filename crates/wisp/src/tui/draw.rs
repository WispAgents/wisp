//! Drawing, in the app's calm look (docs/v2-tui-design.md, "The look"; ADR-0233): neutral surfaces instead of rules
//! and frames, one reading column in the middle, and a colour only where it says a task's state. The sidebar is in
//! `rail.rs`, Home in `home.rs`, the box with what's around it in `dock.rs`. Every line is drawn whole each frame
//! through ratatui's buffer; nothing is printed outside `Terminal::draw`.
//!
//! Pure: [`draw`] reads the [`App`] and returns where things went, for the mouse ([`Hit`]).

#![allow(clippy::many_single_char_names)] // ratatui's `f` (the frame) and `r` (a rect), with widths and heights

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph};
use serde_json::Value;
use wisp_runtime_api::feed_words::Mark;
use wisp_tui_api::diff;
use wisp_tui_api::{InputCx, Slot, Theme, cell};

use super::app::{App, Hit, Overlay, Side, Zone};
use super::keys::{KEYS, Where};
use super::model::{Transcript, s};

/// Narrower than this, one zone shows at a time.
pub const ONE_ZONE: u16 = 100;
/// The frames the light on the live line stays where it is.
pub(super) const LIGHT_TICKS: u64 = 6;
/// How far it goes each time, how wide it is, and how long it stays away, in letters.
const LIGHT: (u64, u64, u64) = (3, 8, 12);

/// From one half turn of what's at work to the next, and how long its middle shows, in frames (2.4 s and 0.3 s).
const TURN: (u64, u64) = (150, 18);

/// Whether the half turn draws something else on this frame than on the one before.
pub(super) fn turns_at(tick: u64) -> bool {
    let at = tick % TURN.0;
    at == 0 || at == TURN.0 - TURN.1
}

/// A line being worked on: its words in the muted ink, with a light passing over them (ADR-0236). One a screen.
pub(super) fn shine(line: Line<'static>, app: &App) -> Line<'static> {
    let th = &app.th;
    let long = line.spans.iter().map(|s| s.content.chars().count()).sum::<usize>() as u64;
    let at = app.tick / LIGHT_TICKS * LIGHT.0 % (long + LIGHT.1 + LIGHT.2);
    let mut n = 0;
    let mut out = Vec::new();
    for s in line.spans {
        for c in s.content.chars() {
            let lit = n < at && n + LIGHT.1 >= at;
            n += 1;
            let st = s.style.fg(if lit { th.ink } else { th.muted });
            match out.last_mut() {
                Some(Span { content, style }) if *style == st => content.to_mut().push(c),
                _ => out.push(Span::styled(c.to_string(), st)),
            }
        }
    }
    Line::from(out).style(line.style)
}

/// The glyphs (docs/v2-tui-design.md: `◆ ● ◐ ○ ✓ ✗ › ⋯ ↳`), or ASCII when `$TERM` is dumb.
pub(super) struct G {
    ascii: bool,
    tick: u64,
    /// told when something at work is drawn
    at_work: Arc<AtomicBool>,
}

impl G {
    pub(super) fn pick(&self, fancy: &'static str, plain: &'static str) -> &'static str {
        if self.ascii { plain } else { fancy }
    }
    pub(super) fn dot(&self) -> &'static str {
        self.pick("●", "*")
    }
    pub(super) fn ok(&self) -> &'static str {
        self.pick("✓", "v")
    }
    pub(super) fn no(&self) -> &'static str {
        self.pick("✗", "x")
    }
    pub(super) fn prompt(&self) -> &'static str {
        self.pick("›", ">")
    }
    pub(super) fn more(&self) -> &'static str {
        self.pick("⋯", "...")
    }
    pub(super) fn sub(&self) -> &'static str {
        self.pick("↳", "->")
    }
    pub(super) fn bar(&self) -> &'static str {
        self.pick("▌", "|")
    }
    fn rule(&self) -> &'static str {
        self.pick("─", "-")
    }
    /// At work: a circle half full that turns over, all of them together (ADR-0240).
    pub(super) fn half(&self) -> &'static str {
        if self.ascii {
            return "~";
        }
        self.at_work.store(true, Ordering::Relaxed);
        let over = !(self.tick / TURN.0).is_multiple_of(2);
        match (over, self.tick % TURN.0 >= TURN.0 - TURN.1) {
            (false, false) => "◐",
            (false, true) => "◓",
            (true, false) => "◑",
            (true, true) => "◒",
        }
    }
}

pub(super) fn g(app: &App) -> G {
    G { ascii: app.ascii, tick: app.tick, at_work: Arc::clone(&app.at_work) }
}

/// The words' widest column, as the app's: past it a line is hard to read back to its start.
const COLUMN: u16 = 94;
/// From this many lines a page has an empty one over it.
const TALL: u16 = 28;

fn width(l: &Line<'_>) -> usize {
    l.width()
}

/// The columns `t` takes: a CJK letter or an emoji takes two.
pub(super) fn cols(t: &str) -> usize {
    if t.is_ascii() { t.len() } else { Span::raw(t).width() }
}

/// How much of `t` fits in `w` columns, in bytes.
fn fits(t: &str, w: usize) -> usize {
    let mut used = 0;
    for (i, c) in t.char_indices() {
        used += cols(&t[i..i + c.len_utf8()]);
        if used > w {
            return i;
        }
    }
    t.len()
}

/// The mark on the picked row where no surface can show it: 16 colours have none between the page and a card.
pub(super) fn chosen(app: &App) -> Option<&'static str> {
    (app.th.sel == app.th.bg2).then(|| g(app).bar())
}

/// A line wrapped at `w` columns, at spaces where it can (a word longer than the line is cut). The line's own
/// style (a band's background) carries to every piece.
pub fn wrap(line: Line<'static>, w: usize) -> Vec<Line<'static>> {
    if w == 0 || width(&line) <= w {
        return vec![line];
    }
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut cur: Vec<Span<'static>> = Vec::new();
    let mut n = 0;
    let base = line.style;
    for span in line.spans {
        let st = span.style;
        let mut word = String::new();
        let push = |word: &mut String, cur: &mut Vec<Span<'static>>, n: &mut usize, out: &mut Vec<Line<'static>>| {
            let len = cols(word);
            if *n + len > w && *n > 0 {
                out.push(Line::from(std::mem::take(cur)).style(base));
                *n = 0;
                let t = word.trim_start().to_owned();
                *word = t;
            }
            while cols(word) > w {
                // at least a letter a line, however narrow
                let at = fits(word, w - *n).max(if *n == 0 { word.chars().next().map_or(0, char::len_utf8) } else { 0 });
                let rest = word.split_off(at);
                cur.push(Span::styled(std::mem::take(word), st));
                out.push(Line::from(std::mem::take(cur)).style(base));
                *n = 0;
                *word = rest;
            }
            *n += cols(word);
            if !word.is_empty() {
                cur.push(Span::styled(std::mem::take(word), st));
            }
        };
        for ch in span.content.chars() {
            if ch == ' ' && !word.is_empty() && !word.ends_with(' ') {
                push(&mut word, &mut cur, &mut n, &mut out);
            }
            word.push(ch);
        }
        push(&mut word, &mut cur, &mut n, &mut out);
    }
    if !cur.is_empty() {
        out.push(Line::from(cur).style(base));
    }
    out
}

pub(super) fn wrap_all(lines: Vec<Line<'static>>, w: usize) -> Vec<Line<'static>> {
    lines.into_iter().flat_map(|l| wrap(l, w)).collect()
}

/// At most `w` columns, ending in `…` when cut.
pub(super) fn cut(t: &str, w: usize) -> String {
    if cols(t) <= w {
        return t.to_owned();
    }
    let mut s = t[..fits(t, w.saturating_sub(1))].to_owned();
    s.push('…');
    s
}

/// A line filled to `w` columns with `bg` (a band, the selected row): every cell is drawn.
pub(super) fn band(mut spans: Vec<Span<'static>>, w: usize, bg: Color) -> Line<'static> {
    let n: usize = spans.iter().map(Span::width).sum();
    if n < w {
        spans.push(Span::raw(" ".repeat(w - n)));
    }
    // a span with its own background (a pill) keeps it
    Line::from(spans.into_iter().map(|s| if s.style.bg.is_some() { s } else { s.patch_style(Style::default().bg(bg)) }).collect::<Vec<_>>())
        .style(Style::default().bg(bg))
}

/// `left` and `right` on one line of `w` columns, `right` flush to the edge (`left` cut to make room).
pub(super) fn split(left: Vec<Span<'static>>, right: Vec<Span<'static>>, w: usize) -> Vec<Span<'static>> {
    let rw: usize = right.iter().map(Span::width).sum();
    let room = w.saturating_sub(rw + 1);
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut used = 0;
    for sp in left {
        let n = sp.width();
        if used + n <= room {
            used += n;
            out.push(sp);
        } else {
            let t = cut(&sp.content, room.saturating_sub(used));
            used += cols(&t);
            out.push(Span::styled(t, sp.style));
            break;
        }
    }
    out.push(Span::raw(" ".repeat(w.saturating_sub(used + rw))));
    out.extend(right);
    out
}

/// "now", "5m", "2h", "3d" (the list's times).
pub(super) fn ago(now: i64, at: i64) -> String {
    if now <= 0 || at <= 0 || at > now + 60_000 {
        return String::new();
    }
    // v1 format.js ago(): now under 45 s, then each unit rounded
    let s = (now - at) / 1000;
    let round = |n: i64, d: i64| (n + d / 2) / d;
    match s {
        ..45 => "now".into(),
        45..3600 => format!("{}m", round(s, 60).max(1)),
        3600..86_400 => format!("{}h", round(s, 3600)),
        _ => format!("{}d", round(s, 86_400)),
    }
}

/// A rect less its padding: two columns each side, one in a narrow one.
fn padded(r: Rect) -> Rect {
    let n = if r.width < 60 { 1 } else { 2 };
    Rect { x: r.x + n, width: r.width.saturating_sub(n * 2), ..r }
}

/// The reading column in the middle of a pane.
fn column(r: Rect) -> Rect {
    let w = r.width.saturating_sub(if r.width < 60 { 2 } else { 4 }).min(COLUMN);
    Rect { x: r.x + (r.width - w) / 2, width: w, ..r }
}

/// A surface `w` columns wide with half a line of padding over and under it, as the app's cards.
pub(super) fn card(app: &App, body: Vec<Vec<Span<'static>>>, w: usize, bg: Color) -> Vec<Line<'static>> {
    // without half blocks, or without a colour of its own to draw them in, the padding is a whole line
    let edge = |half: &'static str| {
        if app.ascii { band(Vec::new(), w, bg) } else { Line::from(Span::styled(half.repeat(w), Style::default().fg(bg))) }
    };
    let mut out = vec![edge("▄")];
    out.extend(body.into_iter().map(|l| band([vec![Span::raw("  ")], l].concat(), w, bg)));
    out.push(edge("▀"));
    out
}

/// The whole screen.
pub fn draw(f: &mut Frame<'_>, app: &App) -> Hit {
    let th = &app.th;
    let area = f.area();
    // every cell gets the page's colours first: a cell nothing else draws is still drawn, so nothing stale stays
    f.render_widget(Clear, area);
    f.render_widget(Block::default().style(Style::default().bg(th.bg).fg(th.ink)), area);
    let mut hit = Hit::default();
    let mut main = area;
    if !app.online && area.height > 0 {
        offline(f, th, Rect { height: 1, ..area });
        main = Rect { y: area.y + 1, height: area.height - 1, ..area };
    }
    let one = main.width < ONE_ZONE;
    hit.narrow = one;
    // one zone at a time, a focused side pane takes the whole width, as the focused list does
    let side_w = match app.side {
        Some(_) if one && app.focus == Zone::Side => main.width,
        Some(_) if !one => app.widths.1.min(main.width / 2),
        _ => 0,
    };
    let list_w = if one { if app.focus == Zone::List { main.width } else { 0 } } else { app.widths.0.min(main.width / 3) };
    let list = Rect { width: list_w, ..main };
    let side_r = Rect { x: main.x + main.width - side_w, width: side_w, ..main };
    let mid = Rect { x: main.x + list_w, width: main.width.saturating_sub(list_w + side_w), ..main };
    if list_w > 0 {
        hit.list = list;
        // alone on the screen, the list has the keys' line under it
        let foot = u16::from(one && main.height > 1);
        hit.rows = super::rail::draw(f, app, Rect { height: list.height - foot, ..list });
        if foot > 0 {
            let r = Rect { x: list.x + 2, y: list.y + list.height - 1, width: list.width.saturating_sub(4), height: 1 };
            f.render_widget(Paragraph::new(super::dock::keys(app, usize::from(r.width))), r);
        }
    }
    if mid.width > 0 {
        let col = column(mid);
        let (page, comp) = super::dock::draw(f, app, mid, col);
        hit.task = page;
        hit.composer = comp;
        let pad = u16::from(area.height >= TALL);
        let below = |r: Rect, n: u16| Rect { y: r.y + n.min(r.height), height: r.height.saturating_sub(n), ..r };
        let col = below(Rect { height: page.height, ..col }, pad);
        match app.screen.as_deref() {
            _ if app.new_task => new_task(f, app, col),
            Some(super::app::HOME) => hit.home = super::home::draw(f, app, col),
            Some(v) => view(f, app, v, below(page, pad)),
            None => hit.tools = task(f, app, below(page, pad), col, &mut hit),
        }
    }
    if side_w > 0 {
        hit.side = side_r;
        f.render_widget(Block::default().style(Style::default().bg(th.rail)), side_r);
        let (max, page) = side(f, app, side_r);
        hit.side_max = Some(max);
        hit.side_page = page;
    }
    toasts(f, app, main);
    overlay(f, app, area);
    hit
}

fn offline(f: &mut Frame<'_>, th: &Theme, r: Rect) {
    // nothing is queued while it's down: a send fails and its text comes back to the box
    let say = "  ○ Connection lost. Reconnecting; a send now won't go through, and its text stays in the box.";
    let st = Style::default().fg(th.on_accent).add_modifier(Modifier::BOLD);
    f.render_widget(Paragraph::new(band(vec![Span::styled(say, st)], usize::from(r.width), th.warn)), r);
}

/// What's over the screen: the help, the palette, a question.
fn overlay(f: &mut Frame<'_>, app: &App, area: Rect) {
    let th = &app.th;

    match &app.overlay {
        Some(Overlay::Help) => help(f, th, &app.reg, area, app.help_scroll),
        Some(Overlay::Context) => went_in(f, app, area, app.help_scroll),
        Some(Overlay::Palette(p, _)) => palette(f, app, p, area),
        Some(Overlay::AskAct(label, _, _, text)) => ask_box(f, app, area, label, text, "go"),
        Some(Overlay::Ask(_, label, text)) => ask_box(f, app, area, label, text, "show"),
        Some(Overlay::Confirm(q, _, _)) => {
            // a question longer than its line takes the lines it needs, its keys under it
            const KEYS: usize = "   y yes  any key no".len();
            // what's left of it inside its edge and its padding
            let inner = usize::from(56.min(area.width.saturating_sub(2)).saturating_sub(4));
            let mut body = wrap(Line::from(Span::styled(q.clone(), th.strong())), inner);
            if body.len() > 1 || cols(q) + KEYS > inner {
                body.push(Line::from(""));
            }
            if let Some(l) = body.last_mut() {
                let gap = if l.width() > 0 { "   " } else { "" };
                l.spans.extend([
                    Span::styled(format!("{gap}y"), th.text()),
                    Span::styled(" yes  ", th.dim()),
                    Span::styled("any key", th.text()),
                    Span::styled(" no", th.dim()),
                ]);
            }
            let r = centered(area, 56, u16::try_from(body.len()).unwrap_or(1) + 2);
            f.render_widget(Clear, r);
            f.render_widget(Paragraph::new(body).block(frame(th, "Sure?")), r);
        }
        None => {}
    }
}

/// What floats over the page: a card with a thin edge, or it would run into what's under it.
fn frame<'a>(th: &Theme, title: &str) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(th.line2))
        .style(Style::default().bg(th.bg2).fg(th.ink))
        .title(Span::styled(format!(" {title} "), th.strong()))
        .padding(Padding::horizontal(1))
}

pub(super) fn inputs(app: &App, slot: Slot, cx: &InputCx) -> Vec<Span<'static>> {
    app.reg.inputs.iter().filter(|i| i.slot() == slot).filter_map(|i| i.render(cx, &app.th)).flat_map(|sp| [Span::raw("  "), sp]).collect()
}

pub(super) fn cx(app: &App) -> InputCx {
    let t = app.open.as_ref();
    InputCx {
        task: t.map(Transcript::session).unwrap_or_default(),
        turn: t.and_then(Transcript::running).unwrap_or_default(),
        online: app.online,
    }
}

/// The task's one line: its title, where it works, whose it is; at the right its state and what it changed.
fn header(app: &App, session: &Value, w: usize) -> Line<'static> {
    let th = &app.th;
    let title = s(session, "title");
    let mut left = vec![Span::styled(if title.is_empty() { "Untitled task" } else { title }.to_owned(), th.strong())];
    let project = app.tasks.project_of(session).map_or_else(|| project_label(s(session, "cwd")), |p| p.id.clone());
    let place = [project, cell(session, "/branch")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" / ");
    let crew = cell(session, "/crew");
    for x in [place, if crew.is_empty() { crew } else { format!("@{crew}") }].into_iter().filter(|x| !x.is_empty()) {
        left.push(Span::styled(format!("   {x}"), th.dim()));
    }
    let n = |k: &str| session.pointer(k).and_then(Value::as_i64).unwrap_or(0);
    let (a, d) = (n("/changed/plus"), n("/changed/minus"));
    let mut right = Vec::new();
    // its state in words: with the sidebar away, nothing else says it
    // (the list's row, so the sidebar and this line can't differ)
    let row = app.sel.as_ref().and_then(|id| app.tasks.rows.get(id)).unwrap_or(session);
    let (_, tone) = super::rail::mark(&g(app), th, row);
    let word = super::rail::word(row);
    if !word.is_empty() {
        right.push(Span::styled(word, Style::default().fg(tone)));
    }
    if a + d > 0 {
        right.push(Span::styled(format!("   +{a}"), Style::default().fg(th.add)));
        right.push(Span::styled(format!(" −{d}"), Style::default().fg(th.del)));
    }
    Line::from(split(left, right, w))
}

/// What you said: a card at the right, as in the app.
fn bubble(app: &App, text: &str, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    // it stops short of the left edge, so whose words they are shows without a mark
    let most = if w > 60 { w * 4 / 5 } else { w };
    let body: Vec<Line<'static>> =
        text.lines().flat_map(|l| wrap(Line::from(Span::styled(l.to_owned(), th.text())), most.saturating_sub(4))).collect();
    let n = body.iter().map(width).max().unwrap_or(0) + 4;
    let lead = " ".repeat(w.saturating_sub(n));
    let body = body.into_iter().map(|l| l.spans).collect();
    card(app, body, n, th.bg2).into_iter().map(|l| Line::from([vec![Span::raw(lead.clone())], l.spans].concat())).collect()
}

/// A quiet line at the right, over or under what you said.
fn aside(t: &str, w: usize, st: Style) -> Line<'static> {
    let t = cut(t, w.saturating_sub(2));
    Line::from(Span::styled(format!("{}{t}", " ".repeat(w.saturating_sub(cols(&t) + 2))), st))
}

/// The project a task works in, by its folder's name: a wisp worktree (`…/worktrees/<project>-<12 or 32 hex>`) is its
/// project's, as the app names it, never `wisp-01a1e9…` (TRY-7).
pub fn project_label(cwd: &str) -> String {
    let mut parts = cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']);
    let name = parts.next().unwrap_or_default();
    if parts.next() == Some("worktrees")
        && let Some((project, id)) = name.rsplit_once('-')
        && (id.len() == 12 || id.len() == 32)
        && id.bytes().all(|b| b.is_ascii_hexdigit())
        && !project.is_empty()
    {
        return project.to_owned();
    }
    name.to_owned()
}

/// A call's one line: its state's mark (`state`: from its item, ADR-0221), its verb and target, a diff's counts.
pub(super) fn tool_line(app: &App, b: &Value, state: Mark, open: bool, at: bool, w: usize) -> Line<'static> {
    let th = &app.th;
    let gl = g(app);
    // one line: a label can carry a failed command's whole output (`Exit code 1\ntotal 16…`), which the open step shows
    let label = if s(b, "label").is_empty() { s(b, "tool") } else { s(b, "label") };
    // paths as the task's folder names them, not this terminal's (QA r4: "Edited /private/tmp/…/math.py")
    let cwd = app.open.as_ref().map(|t| s(&t.session(), "cwd").to_owned()).filter(|c| !c.is_empty()).unwrap_or_else(|| app.cwd.clone());
    let label = wisp_runtime_api::feed_words::relative(label.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim_end(), &cwd);
    let label = label.as_str();
    let file = wisp_runtime_api::feed_words::relative(s(b, "file"), &cwd);
    let rel = file.as_str();
    let (verb, target) = match label.split_once(' ') {
        _ if !rel.is_empty() && !label.contains(rel) => (label.to_owned(), rel.to_owned()),
        Some((v, t)) => (v.to_owned(), t.to_owned()),
        None => (label.to_owned(), String::new()),
    };
    let (mark, mark_st) = match state {
        Mark::Running => (gl.half(), Style::default().fg(th.info)),
        Mark::Failed => (gl.no(), Style::default().fg(th.bad)),
        Mark::Interrupted => (gl.pick("○", "o"), th.dim()),
        _ => (gl.ok(), th.faint()),
    };
    let mut spans = vec![
        Span::styled(if at { gl.bar() } else { " " }, Style::default().fg(th.accent)),
        Span::raw(" "),
        Span::styled(format!("{mark} "), mark_st.add_modifier(Modifier::BOLD)),
        Span::styled(verb, Style::default().fg(th.ink2)),
    ];
    if !target.is_empty() {
        spans.push(Span::styled(format!(" {target}"), th.text()));
    }
    if let Some(rows) = diff::parse_unified(s(b, "detail")) {
        let (a, d) = diff::counts(&rows);
        spans.push(Span::styled(format!("  +{a}"), Style::default().fg(th.add)));
        spans.push(Span::styled(format!(" −{d}"), Style::default().fg(th.del)));
    }
    let more = !s(b, "detail").is_empty() || !s(b, "output").is_empty();
    if more && !open {
        spans.push(Span::styled(format!("  {}", gl.more()), th.dim()));
    }
    if at { band(spans, w, th.sel) } else { Line::from(spans) }
}

/// The task's transcript, top to bottom, wrapped at `w`. → lines, and the tool seq each line is (for clicks).
// size-ok: one pass over the turns, each kind of step a short arm
#[allow(clippy::too_many_lines)]
pub fn transcript(app: &App, t: &Transcript, w: u16) -> (Vec<Line<'static>>, Vec<Option<i64>>) {
    let th = &app.th;
    let gl = g(app);
    let wu = usize::from(w);
    let mut out: Vec<(Line<'static>, Option<i64>)> = Vec::new();
    let add = |lines: Vec<Line<'static>>, seq: Option<i64>, out: &mut Vec<(Line<'static>, Option<i64>)>| {
        out.extend(wrap_all(lines, wu).into_iter().map(|l| (l, seq)));
    };
    let turns = t.turns();
    let mark = app.search.as_ref().filter(|q| !q.is_empty() && app.focus == Zone::Task).map(|q| q.to_lowercase());
    // the agent's own check-ins (resume_later): a run of them is one heading and a line each, the earlier ones' answers
    // folded away, as the GUI's strip (the owner's pick C)
    let checks: Vec<Option<String>> = turns.iter().map(check_in).collect();
    for (k, turn) in turns.iter().enumerate() {
        let status = s(turn, "status");
        let live = !matches!(status, "done" | "error" | "stopped");
        // a mention reads `@Title`, as the GUI's chip (a terminal can't open it)
        let prompt = super::mention::plain(&strip_later_note(s(turn, "by"), s(turn, "prompt")));
        if let Some(words) = &checks[k] {
            let first = k == 0 || checks[k - 1].is_none();
            let last = checks.get(k + 1).is_none_or(Option::is_none);
            if first {
                if !out.is_empty() {
                    out.push((Line::from(""), None));
                }
                let n = checks[k..].iter().take_while(|c| c.is_some()).count();
                // what the agent waits on, as it last said it (resume_later's `waitingOn`), as the GUI's strip title
                let waiting = turns[k..k + n]
                    .iter()
                    .rev()
                    .find_map(|t| t.pointer("/ext/wisp.later/checkIn/waitingOn").and_then(Value::as_str).filter(|w| !w.trim().is_empty()));
                let count = if n == 1 { "1 check-in".to_owned() } else { format!("{n} check-ins") };
                let head = match waiting {
                    Some(w) => format!("Waiting on {} · {count}", w.trim()),
                    None if n == 1 => "A check-in the agent scheduled".to_owned(),
                    None => format!("{n} check-ins the agent scheduled"),
                };
                out.push((Line::from(Span::styled(format!(" {} {head}", gl.pick("◷", "@")), Style::default().fg(th.accent_ink))), None));
            }
            let when = ago(app.now, turn.get("started_at").and_then(Value::as_i64).unwrap_or(0));
            let result = if live {
                "working now".to_owned()
            } else if matches!(status, "error" | "stopped") {
                "stopped".to_owned()
            } else {
                turn.pointer("/presentation/blocks/0/title").and_then(Value::as_str).unwrap_or("done").to_owned()
            };
            let line = format!("   {when:>4}  {words}  · {result}");
            out.push((Line::from(Span::styled(cut(&line, wu), th.dim())), None));
            let asks = |b: &Value| s(b, "type") == "question" && super::model::waits(b, &turns[k + 1..]);
            if !last && !super::model::blocks_of(turn).iter().any(asks) {
                continue;
            }
            out.push((Line::from(""), None));
        } else if !out.is_empty() {
            out.push((Line::from(""), None));
        }
        let prompt = if checks[k].is_some() { String::new() } else { prompt };
        if let Some(m) = message_from(app, s(turn, "by")) {
            // a message another task sent (ADR-0184): who sent it, over its words
            out.push((aside(&m, wu, th.dim()), None));
        }
        if !prompt.is_empty() {
            out.extend(bubble(app, &prompt, wu).into_iter().map(|l| (l, None)));
            // what went into the first request (ADR-0208), as the GUI's chip under it
            if let Some(c) = crate::context_text::context_line(turn) {
                out.push((aside(&c, wu, th.faint()), None));
            }
            out.push((Line::from(""), None));
        }
        // its steps as the chat feed draws them (ADR-0221)
        out.extend(super::feed_draw::turn_feed(app, t, turn, live, wu));
        if !live {
            let blocks = turn.pointer("/presentation/blocks").and_then(Value::as_array).filter(|b| !b.is_empty());
            let fallback = turn.pointer("/presentation/fallback").and_then(Value::as_bool) == Some(true);
            let mut answer: Vec<Line<'static>> = Vec::new();
            match blocks {
                Some(bs) if !fallback => {
                    for (i, b) in bs.iter().enumerate() {
                        if i > 0 {
                            answer.push(Line::from(""));
                        }
                        // an answered question marks its pick: the prompt of the turn that replied (a check-in in between doesn't)
                        let next = turns[k + 1..].iter().find(|n| super::model::replies(s(n, "by")));
                        let next = next.map(|n| s(n, "prompt")).filter(|p| !p.is_empty());
                        if s(b, "type") == "question" {
                            let mut q = b.clone();
                            if let Some(p) = next {
                                q["picked"] = Value::from(p);
                            }
                            // on a card, as the one it stops for
                            let lines = wrap_all(app.reg.render_block(&q, w.saturating_sub(4), th), wu.saturating_sub(4));
                            answer.extend(card(app, lines.into_iter().map(|l| l.spans).collect(), wu, th.bg2));
                        } else {
                            answer.extend(app.reg.render_block(b, w, th));
                        }
                    }
                }
                _ => answer.extend(wisp_tui_api::blocks::markdown(s(turn, "text"), th)),
            }
            if !answer.is_empty() {
                out.push((Line::from(""), None));
                add(answer, None, &mut out);
            }
            if status == "stopped" {
                add(vec![Line::from(Span::styled("○ stopped", th.dim()))], None, &mut out);
            }
        }
    }
    // the /btw side questions: kept on the task, never in its conversation, so after the turns, set apart
    for e in t.btw() {
        out.push((Line::from(""), None));
        add(
            vec![Line::from(vec![
                Span::styled("  btw ", Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD)),
                Span::styled(s(&e, "question").to_owned(), th.strong()),
            ])],
            None,
            &mut out,
        );
        let error = s(&e, "error");
        let lines = if !error.is_empty() {
            vec![Line::from(vec![
                Span::styled(format!("    {} ", gl.no()), Style::default().fg(th.bad).add_modifier(Modifier::BOLD)),
                Span::styled(error.to_owned(), th.text()),
            ])]
        } else if s(&e, "answer").is_empty() {
            vec![Line::from(vec![Span::raw("    "), Span::styled("answering on the side", th.dim())])]
        } else {
            wisp_tui_api::blocks::markdown(s(&e, "answer"), th)
                .into_iter()
                .map(|l| Line::from([vec![Span::raw("    ")], l.spans].concat()).style(l.style))
                .collect()
        };
        add(lines, None, &mut out);
    }
    if let Some(ask) = t.ask() {
        out.push((Line::from(""), None));
        out.extend(ask_card(app, &ask, wu).into_iter().map(|l| (l, None)));
    }
    if turns.is_empty() && t.ask().is_none() {
        add(vec![Line::from(Span::styled("Starting", th.dim()))], None, &mut out);
    }
    if let Some(q) = mark {
        for (l, _) in &mut out {
            let text: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            if text.to_lowercase().contains(&q) {
                *l = band(l.spans.clone(), wu, th.accent_soft);
            }
        }
    }
    out.into_iter().unzip()
}

/// What the agent asks: a card with its choices, each by its number.
fn ask_card(app: &App, ask: &super::model::Ask, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let inner = w.saturating_sub(4);
    let mut lines: Vec<Line<'static>> =
        ask.question.lines().flat_map(|l| wrap(Line::from(Span::styled(l.to_owned(), th.strong())), inner)).collect();
    lines.push(Line::from(""));
    lines.extend(ask.options.iter().enumerate().flat_map(|(i, o)| {
        let num = Span::styled(format!("{}  ", i + 1), th.dim());
        wrap(Line::from(vec![num, Span::styled(o.clone(), th.text())]), inner)
    }));
    let keys: &[(&str, &str)] = if ask.is_approval() {
        &[("y", "allow"), ("a", "always"), ("n", "deny")]
    } else if ask.options.is_empty() {
        &[("i", "write an answer")]
    } else {
        &[("1-9", "choose"), ("i", "write an answer")]
    };
    if !ask.options.is_empty() {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(hints(th, keys)));
    card(app, lines.into_iter().map(|l| l.spans).collect(), w, th.bg2)
}

/// A one-line question over the screen (a view's file to blame, a new member's name): what's typed, Enter does `enter`.
fn ask_box(f: &mut Frame<'_>, app: &App, area: Rect, label: &str, text: &str, enter: &str) {
    let th = &app.th;
    let r = centered(area, 64, 3);
    f.render_widget(Clear, r);
    let line = Line::from(vec![
        Span::styled(format!("{} ", g(app).prompt()), Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD)),
        Span::styled(text.to_owned(), th.text()),
        Span::styled("▏", Style::default().fg(th.accent)),
    ]);
    let b = frame(th, label).title_bottom(Line::from(hints(th, &[("Enter", enter), ("Esc", "back")])).right_aligned());
    f.render_widget(Paragraph::new(line).block(b), r);
}

/// New task as a page (TRY-7, the app's New task): where it runs, on which agent and in which mode, each with the key
/// that changes it; the box below takes the prompt. The task that was open doesn't show under it.
fn new_task(f: &mut Frame<'_>, app: &App, r: Rect) {
    let th = &app.th;
    let key = |k: &str| Span::styled(k.to_owned(), th.text().add_modifier(Modifier::BOLD));
    let agent = if app.launch_agent.is_empty() {
        "Auto: wisp picks the agent".to_owned()
    } else {
        app.agents.iter().find(|(id, _)| *id == app.launch_agent).map_or_else(|| app.launch_agent.clone(), |(_, n)| n.clone())
    };
    let mode = match app.launch_mode {
        super::app::Mode::Plan => "Plan: reads and plans, changes nothing",
        super::app::Mode::Edits => "Edits: asks before it runs a command",
        super::app::Mode::Auto => "Full auto: no permission prompts",
    };
    let row = |name: &str, value: String, k: &str, what: &str| {
        Line::from(vec![
            Span::styled(format!("{name:<8}"), th.dim()),
            Span::styled(value, th.strong()),
            Span::raw("   "),
            key(k),
            Span::styled(format!(" {what}"), th.dim()),
        ])
    };
    let mut lines = vec![
        Line::from(Span::styled("What should get done?", th.strong())),
        Line::from(""),
        Line::from(vec![Span::styled(format!("{:<8}", "in"), th.dim()), Span::styled(project_label(&app.cwd), th.strong())]),
        row("agent", agent, "Ctrl-A", "changes it"),
        row("mode", mode.to_owned(), "Shift-Tab", "changes it"),
    ];
    // where `/sandbox …` goes, once there are destinations of the user's own to pick from (ADR-0192)
    if let Some(at) = app.sandbox.label() {
        lines.push(row("sandbox", at, "/sandbox", "changes it"));
    }
    lines.extend([
        Line::from(""),
        Line::from(vec![
            Span::styled("Write it below, ", th.dim()),
            key("Enter"),
            Span::styled(" starts it · ", th.dim()),
            key("@"),
            Span::styled(" a task, file or crew member · ", th.dim()),
            key("/"),
            Span::styled(" a command · ", th.dim()),
            key("Esc"),
            Span::styled(" back", th.dim()),
        ]),
    ]);
    f.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), r);
}
/// The task: its line over the pane, its transcript in the column. → screen row → tool seq.
fn task(f: &mut Frame<'_>, app: &App, r: Rect, col: Rect, hit: &mut Hit) -> BTreeMap<u16, i64> {
    let th = &app.th;
    let Some(t) = &app.open else {
        let mut keys = vec![Line::from(Span::styled("No task open", th.strong())), Line::from("")];
        keys.push(Line::from(hints(th, &[("n", "starts one"), ("^K", "finds anything")])));
        f.render_widget(Paragraph::new(keys), col);
        return BTreeMap::new();
    };
    let top = Rect { height: 1.min(r.height), ..padded(r) };
    f.render_widget(Paragraph::new(header(app, &app.session(), usize::from(top.width))), top);
    let inner = col;
    let body = Rect { y: inner.y + 2.min(inner.height), height: inner.height.saturating_sub(2), ..inner };
    let (lines, seqs) = transcript(app, t, body.width);
    let h = usize::from(body.height);
    // the lines the search matches, for its jumps (the same lines `transcript` marks)
    let q = app.search.as_ref().filter(|q| !q.is_empty() && app.focus == Zone::Task).map(|q| q.to_lowercase());
    hit.matches = q.map_or_else(Vec::new, |q| {
        lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>().to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    });
    (hit.lines, hit.body_h) = (lines.len(), h);
    if let Some(q) = app.search.as_ref().filter(|_| app.focus == Zone::Task && inner.height > 2) {
        search_line(f, app, q, hit.matches.len(), Rect { y: inner.y + 1, height: 1, ..inner });
    }
    let end = lines.len().saturating_sub(usize::from(app.scroll)).max(h.min(lines.len()));
    let start = end.saturating_sub(h);
    let mut tools = BTreeMap::new();
    for (i, seq) in seqs[start..end].iter().enumerate() {
        if let Some(seq) = seq {
            tools.insert(body.y + u16::try_from(i).unwrap_or(0), *seq);
        }
    }
    f.render_widget(Paragraph::new(lines[start..end].to_vec()), body);
    if app.scroll > 0 && start > 0 {
        let more = Rect { y: body.y + body.height.saturating_sub(1), height: 1, ..body };
        let text = format!(" ↓ {} more · G follows ", lines.len() - end);
        let tw = u16::try_from(text.chars().count()).unwrap_or(20);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(text, Style::default().fg(th.on_accent).bg(th.accent)))),
            Rect { x: more.x + more.width.saturating_sub(tw), width: tw.min(more.width), ..more },
        );
    }
    tools
}

/// The transcript search, on the line under the header: the query, which match is in sight of how many, the keys.
fn search_line(f: &mut Frame<'_>, app: &App, q: &str, n: usize, r: Rect) {
    let th = &app.th;
    let left = vec![Span::styled("/", th.accent()), Span::styled(q.to_owned(), th.text()), Span::styled("▏", th.accent())];
    let count = match app.search_at.filter(|i| *i < n) {
        _ if q.is_empty() => String::new(),
        _ if n == 0 => "no match".to_owned(),
        Some(i) => format!("{}/{n}", i + 1),
        None => format!("{n} match{}", if n == 1 { "" } else { "es" }),
    };
    let mut right = vec![Span::styled(format!("{count}   "), th.dim())];
    right.extend(hints(th, &[("↓ Enter", "next"), ("↑", "previous"), ("Esc", "close")]));
    f.render_widget(Paragraph::new(Line::from(split(left, right, usize::from(r.width)))), r);
}

/// A file's recorded edits (`before`/`after`) as its diff sees them: an edit whose old text is inside an earlier
/// one's new text rewrote it, so the two are one (the web's `chainEdits`; QA r4: the TUI said "+0 −0").
pub fn chain_edits(edits: &[Value]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for e in edits {
        let (before, after) = (s(e, "before").to_owned(), s(e, "after").to_owned());
        match out.iter_mut().rev().find(|(_, a)| !before.is_empty() && a.contains(&before)) {
            Some((_, a)) => *a = a.replacen(&before, &after, 1),
            None => out.push((before, after)),
        }
    }
    out
}

/// A turn's changed files with their line rows, from what the turn recorded (`ext.wisp.runtime.changes`).
pub fn turn_changes(turn: &Value) -> Vec<(String, Vec<diff::Row>)> {
    let list = turn.pointer("/ext/wisp.runtime/changes").and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .map(|c| {
            let edits = c.get("edits").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            let rows = chain_edits(edits).iter().flat_map(|(b, a)| diff::lines(b, a)).collect();
            (s(c, "file").to_owned(), rows)
        })
        .collect()
}

/// The changes the open task made: each turn's recorded edits, else its edit steps' diffs: (file, rows).
pub fn changes(t: &Transcript) -> Vec<(String, Vec<diff::Row>)> {
    let mut out: Vec<(String, Vec<diff::Row>)> = Vec::new();
    let mut add = |file: String, rows: Vec<diff::Row>| match out.iter_mut().find(|(f, _)| *f == file) {
        Some((_, r)) => r.extend(rows),
        None => out.push((file, rows)),
    };
    for turn in t.turns() {
        let recorded = turn_changes(&turn);
        for (_, b) in t.events(s(&turn, "id")) {
            if !recorded.iter().any(|(f, _)| f == s(&b, "file"))
                && let Some(rows) = diff::parse_unified(s(&b, "detail"))
            {
                add(s(&b, "file").to_owned(), rows);
            }
        }
        for (file, rows) in recorded {
            add(file, rows);
        }
    }
    out
}

/// A pane's title line: the title, quieter while the keys go elsewhere, and hints at the right.
fn pane_head(app: &App, title: &str, right: Vec<Span<'static>>, focused: bool, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let st = if focused { th.strong() } else { th.dim().add_modifier(Modifier::BOLD) };
    vec![Line::from(split(vec![Span::styled(title.to_owned(), st)], right, w))]
}

/// Keys and what they do, in small: the key a shade over its word.
pub(super) fn hints(th: &Theme, keys: &[(&str, &str)]) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, (k, word)) in keys.iter().enumerate() {
        if i > 0 {
            out.push(Span::raw("   "));
        }
        out.push(Span::styled((*k).to_owned(), th.dim()));
        out.push(Span::styled(format!(" {word}"), th.faint()));
    }
    out
}

/// The side pane, scrolled as `side_scroll` says (kept inside what there is). → (how far it scrolls, its height)
fn side(f: &mut Frame<'_>, app: &App, r: Rect) -> (usize, usize) {
    let th = &app.th;
    let which = app.side.unwrap_or(Side::Changes);
    let pad = u16::from(f.area().height >= TALL);
    let inner = padded(Rect { y: r.y + pad, height: r.height.saturating_sub(pad), ..r });
    let w = usize::from(inner.width);
    let cwd = app.open.as_ref().map(|t| s(&t.session(), "cwd").to_owned()).filter(|c| !c.is_empty()).unwrap_or_else(|| app.cwd.clone());
    let rel = |file: &str| wisp_runtime_api::feed_words::relative(file, &cwd);
    let mut lines: Vec<Line<'static>> =
        pane_head(app, which.title(), hints(th, &[("p", "next"), ("d", "close")]), app.focus == Zone::Side, w);
    lines.push(Line::from(""));
    let mut body: Vec<Line<'static>> = Vec::new();
    if let Some(t) = &app.open {
        match which {
            Side::Changes => {
                for (file, rows) in changes(t) {
                    let (a, d) = diff::counts(&rows);
                    body.push(Line::from(vec![
                        Span::styled(rel(&file), th.strong()),
                        Span::styled(format!("  +{a}"), Style::default().fg(th.add)),
                        Span::styled(format!(" −{d}"), Style::default().fg(th.del)),
                    ]));
                    body.extend(diff::render(&rows, inner.width, th).0);
                    body.push(Line::from(""));
                }
            }
            Side::Files => {
                for (file, rows) in changes(t) {
                    let (a, d) = diff::counts(&rows);
                    body.push(Line::from(split(
                        vec![Span::styled(rel(&file), th.text())],
                        vec![
                            Span::styled(format!("+{a}"), Style::default().fg(th.add)),
                            Span::styled(format!(" −{d}"), Style::default().fg(th.del)),
                        ],
                        w,
                    )));
                }
            }
            Side::Terminal => {
                for turn in t.turns() {
                    let events = t.events(s(&turn, "id"));
                    // the shell's own output only, under its command whichever came first: every call's tool_output
                    // went in, so a file a Read returned or a page a fetch got showed as if a command had printed it
                    let outputs: BTreeMap<&str, &str> =
                        events.iter().filter(|(_, b)| s(b, "kind") == "tool_output").map(|(_, b)| (s(b, "callId"), s(b, "text"))).collect();
                    for (_, b) in &events {
                        if s(b, "kind") != "tool" || !matches!(s(b, "tool"), "bash" | "shell" | "run") {
                            continue;
                        }
                        body.push(Line::from(vec![
                            Span::styled("$ ", Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD)),
                            Span::styled(s(b, "label").to_owned(), th.strong()),
                        ]));
                        let call = s(b, "callId");
                        let own = s(b, "output");
                        let output = if own.is_empty() && !call.is_empty() { outputs.get(call).copied().unwrap_or_default() } else { own };
                        body.extend(output.lines().map(|l| Line::from(Span::styled(l.to_owned(), Style::default().fg(th.ink2)))));
                    }
                }
            }
            Side::Setup => body.extend(t.session().get("setup").map(|v| wisp_tui_api::detail_of(v, th)).unwrap_or_default()),
            Side::Thread => {
                if let Some((line, level)) = super::thread::health_line(&t.thread_health()) {
                    body.push(Line::from(Span::styled(line, Style::default().fg(if level == "worn" { th.bad } else { th.warn }))));
                    body.push(Line::from(""));
                }
                let notes = super::thread::notes_lines(&t.thread_notes());
                if notes.is_empty() {
                    body.push(Line::from(Span::styled(
                        "No notes yet: the agent keeps them with wisp_notes, you with wisp notes.",
                        th.dim(),
                    )));
                }
                body.extend(notes.into_iter().map(|l| match l.strip_prefix("## ") {
                    Some(h) => Line::from(Span::styled(h.to_owned(), th.strong())),
                    None => Line::from(Span::styled(l, th.text())),
                }));
            }
        }
    }
    if body.is_empty() {
        body.push(Line::from(Span::styled("Nothing here yet.", th.dim())));
    }
    let body = wrap_all(body, w);
    let page = usize::from(inner.height).saturating_sub(lines.len());
    let max = body.len().saturating_sub(page);
    let off = app.side_scroll.min(max);
    // the Terminal counts from its end, so 0 shows the newest output and follows it; the others count from the top
    let terminal = which == Side::Terminal;
    let start = if terminal { max - off } else { off };
    let below = body.len().saturating_sub(start + page);
    lines.extend(body.into_iter().skip(start).take(page));
    f.render_widget(Paragraph::new(lines), inner);
    if below > 0 && inner.height > 0 {
        let text = format!(" ↓ {below} more · G {} ", if terminal { "follows" } else { "ends" });
        let tw = u16::try_from(text.chars().count()).unwrap_or(20);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(text, Style::default().fg(th.on_accent).bg(th.accent)))),
            Rect { x: inner.x + inner.width.saturating_sub(tw), y: inner.y + inner.height - 1, width: tw.min(inner.width), height: 1 },
        );
    }
    (max, page)
}

fn view(f: &mut Frame<'_>, app: &App, id: &str, r: Rect) {
    let th = &app.th;
    let gl = g(app);
    let Some(v) = app.reg.find(id) else { return };
    let rows = app.views.get(id).cloned().unwrap_or_default();
    let inner = padded(r);
    let w = usize::from(inner.width);
    // the columns that fit: from the right, a fixed one goes when the row would run past the pane
    let mut cols = v.columns();
    while cols.len() > 1 && cols.iter().map(|c| usize::from(c.width.max(8)) + 2).sum::<usize>() + 1 > w {
        cols.pop();
    }
    let fixed: usize = cols.iter().map(|c| usize::from(c.width) + 2).sum();
    let rest = w.saturating_sub(fixed + 1).max(8);
    let widths: Vec<usize> = cols.iter().map(|c| if c.width == 0 { rest } else { usize::from(c.width) }).collect();
    let mut keys: Vec<(String, String)> = v.actions().iter().map(|a| (a.key.to_string(), a.label.clone())).collect();
    if let wisp_tui_api::Source::Command { args, .. } = v.source()
        && let Some(label) = wisp_tui_api::asks(&args)
    {
        keys.push(("A".to_owned(), label.to_lowercase()));
    }
    keys.extend([("r".to_owned(), "reload".to_owned()), ("Esc".to_owned(), "back".to_owned())]);
    // a view that asked for something (the file it blames) names it
    let head = rows.asked.as_ref().map_or_else(|| format!("{}  {}", v.title(), rows.rows.len()), |x| format!("{}  {x}", v.title()));
    // the title always shows: the actions that don't fit after it go from the end, Esc back stays (TRY-7)
    let room = w.saturating_sub(head.chars().count() + 3);
    let width = |ks: &[(String, String)]| ks.iter().map(|(k, l)| k.chars().count() + l.chars().count() + 3).sum::<usize>();
    while keys.len() > 1 && width(&keys) > room {
        keys.remove(keys.len() - 2);
    }
    let key_refs: Vec<(&str, &str)> = keys.iter().map(|(k, l)| (k.as_str(), l.as_str())).collect();
    let mut lines = pane_head(app, &head, hints(th, &key_refs), true, w);
    lines.push(Line::from(""));
    let row_of = |row: &Value, st: Style| -> Vec<Span<'static>> {
        let mut spans = Vec::new();
        for (c, cw) in cols.iter().zip(&widths) {
            // the view may colour a cell (a gutter); the selection's weight stays
            let own = v.style(row, c, th).map_or(st, |x| st.patch(x));
            spans.push(Span::styled(format!("{:<cw$}  ", cut(&cell(row, &c.pointer), *cw), cw = *cw), own));
        }
        spans
    };
    let mut head = vec![Span::raw(" ")];
    head.extend(cols.iter().zip(&widths).map(|(c, cw)| Span::styled(format!("{:<cw$}  ", cut(&c.title, *cw), cw = *cw), th.faint())));
    lines.push(Line::from(head));
    let detail_h = usize::from(r.height / 3);
    let list_h = usize::from(r.height).saturating_sub(lines.len() + detail_h + 2);
    let skip = rows.sel.saturating_sub(list_h.saturating_sub(1));
    for (i, row) in rows.rows.iter().enumerate().skip(skip).take(list_h) {
        let sel = i == rows.sel;
        let mut spans = vec![Span::styled(if sel { gl.bar() } else { " " }, Style::default().fg(th.accent))];
        spans.extend(row_of(row, if sel { th.strong() } else { th.text() }));
        lines.push(if sel { band(spans, w, th.sel) } else { Line::from(spans) });
    }
    if rows.rows.is_empty() {
        lines.push(Line::from(Span::styled(
            if rows.loading {
                " Loading…"
            } else if rows.error.is_empty() {
                " Nothing here yet."
            } else {
                rows.error.as_str()
            },
            th.dim(),
        )));
    }
    let used = lines.len();
    let to = usize::from(r.height).saturating_sub(detail_h + 1);
    lines.extend((used..to).map(|_| Line::from("")));
    if let Some(row) = rows.rows.get(rows.sel) {
        lines.push(Line::from(Span::styled(gl.rule().repeat(w), Style::default().fg(th.line))));
        let detail = v.detail(row, u16::try_from(w).unwrap_or(80), th).into_iter().map(|l| {
            Line::from(l.spans.into_iter().map(|s| if s.style.fg == Some(th.muted) { s } else { s.style(th.text()) }).collect::<Vec<_>>())
        });
        lines.extend(wrap_all(detail.collect(), w).into_iter().take(detail_h));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

/// wisp.later's note to the agent before a follow-up's words (`(wisp: this is the follow-up … scheduled …)`), dropped:
/// the transcript shows what the follow-up says.
fn strip_later_note(by: &str, prompt: &str) -> String {
    const NOTE: &str = "(wisp: this is the follow-up ";
    if by != "later" || !prompt.starts_with(NOTE) {
        return prompt.to_owned();
    }
    prompt.find(')').map_or_else(|| prompt.to_owned(), |i| prompt[i + 1..].trim_start().to_owned())
}

/// A check-in the agent scheduled for itself (`by: "later"`, later's `ext["wisp.later"].checkIn.by == "agent"`, or
/// an older turn's note saying "you scheduled"): its own words' first line.
fn check_in(turn: &Value) -> Option<String> {
    if s(turn, "by") != "later" {
        return None;
    }
    let stamp = turn.get("ext").and_then(|e| e.get("wisp.later")).and_then(|l| l.get("checkIn"));
    let mine = stamp.map_or_else(|| s(turn, "prompt").starts_with("(wisp: this is the follow-up you scheduled"), |c| s(c, "by") == "agent");
    if !mine {
        return None;
    }
    let words =
        stamp.map(|c| s(c, "text").to_owned()).filter(|t| !t.is_empty()).unwrap_or_else(|| strip_later_note("later", s(turn, "prompt")));
    Some(words.lines().next().unwrap_or("").trim().to_owned())
}

/// A message another task sent (ADR-0184, `by: "task:<id>"`): "Message from <its title>", or its short id once it's gone.
fn message_from(app: &App, by: &str) -> Option<String> {
    let id = by.strip_prefix("task:").filter(|i| !i.is_empty())?;
    let title = app.tasks.rows.get(id).map(|t| s(t, "title").trim().to_owned()).filter(|t| !t.is_empty());
    Some(format!("Message from {}", title.unwrap_or_else(|| id.chars().take(8).collect())))
}

/// Queued follow-ups in sight once they're all asked for: more would push the conversation off a small screen.
const QUEUE_SHOWN: usize = 6;

/// What waits for the run: the first and how many more on its line, each on its own once Alt-Q asks for them.
pub(super) fn queue_lines(app: &App, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let mut out: Vec<Line<'static>> = Vec::new();
    let queued = app.open.as_ref().map(Transcript::queue).unwrap_or_default();
    let many = queued.len() > 1;
    let open = many && app.queue_open.is_some() && app.queue_open == app.sel;
    // the last is what Alt-arrows move, so it's always one of those in sight
    let first = if open && queued.len() > QUEUE_SHOWN { queued.len() - (QUEUE_SHOWN - 1) } else { 1 };
    for (i, (_, text, by)) in queued.iter().enumerate() {
        if i > 0 && (!open || i < first) {
            continue;
        }
        let hidden = if i > 0 {
            0
        } else if open {
            first - 1
        } else {
            queued.len() - 1
        };
        let more = if hidden > 0 { format!("  {hidden} more") } else { String::new() };
        let mut spans = vec![Span::styled(format!("{} queued  ", i + 1), th.dim())];
        // a message another task sent (ADR-0184): its sender first, as the GUI's chip
        let from = message_from(app, by).map(|m| format!("{}  ", cut(&m, w / 2)));
        let left = w.saturating_sub(12 + more.chars().count() + from.as_deref().map_or(0, |f| f.chars().count()));
        if let Some(f) = from {
            spans.push(Span::styled(f, Style::default().fg(th.accent_ink)));
        }
        spans.push(Span::styled(cut(text.lines().next().unwrap_or_default(), left), th.text()));
        spans.push(Span::styled(more, th.dim()));
        out.push(Line::from(spans));
    }
    for super::app::Sending { text, .. } in app.sending.iter().filter(|x| Some(&x.task) == app.sel.as_ref()) {
        out.push(Line::from(vec![
            Span::styled("↑ sending  ", Style::default().fg(th.accent_ink)),
            Span::styled(cut(text.lines().next().unwrap_or_default(), w.saturating_sub(12)), th.text()),
        ]));
    }
    if !queued.is_empty() {
        let mut keys = Vec::new();
        if many {
            keys.extend([("Alt-Q", if open { "only the first" } else { "show all" }), ("Alt-↑↓", "reorder")]);
        }
        keys.push(("Ctrl-S", "send the first now"));
        out.push(Line::from(hints(th, &keys)));
    }
    out
}
fn toasts(f: &mut Frame<'_>, app: &App, r: Rect) {
    let th = &app.th;
    for (i, t) in app.toasts.iter().rev().take(3).enumerate() {
        let w = u16::try_from(t.text.chars().count() + 6).unwrap_or(40).min(r.width.saturating_sub(2)).max(12);
        let a = Rect { x: r.x + r.width.saturating_sub(w + 1), y: r.y + 1 + u16::try_from(i * 3).unwrap_or(0), width: w, height: 3 };
        if a.y + 3 > r.y + r.height {
            break;
        }
        f.render_widget(Clear, a);
        let tone = Style::default().fg(if t.bad { th.bad } else { th.good });
        let mark = if t.bad { "✗ " } else { "✓ " };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(mark, tone),
                Span::styled(cut(&t.text, usize::from(w.saturating_sub(6))), th.text()),
            ]))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(th.line2))
                    .style(Style::default().bg(th.bg2))
                    .padding(Padding::horizontal(1)),
            ),
            a,
        );
    }
}

fn centered(r: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(r.width.saturating_sub(2));
    let h = h.min(r.height.saturating_sub(2));
    Rect { x: r.x + (r.width - w) / 2, y: r.y + (r.height - h) / 3, width: w, height: h }
}

/// The `?` overlay, from the keymap: one column, or two when it's taller than the screen and the screen is wide.
fn help(f: &mut Frame<'_>, th: &Theme, reg: &wisp_tui_api::Registry, area: Rect, scroll: u16) {
    let mut sections: Vec<Vec<Line<'static>>> = Vec::new();
    let mut last: Option<Where> = None;
    let goto = super::keys::goto(reg);
    for (w, k, what) in KEYS {
        // the goto row's letters are the registered views', so it's built here, not kept in the table
        let (k, what) = if *k == super::keys::GOTO { (goto.0.as_str(), goto.1.as_str()) } else { (*k, *what) };
        if last != Some(*w) {
            sections.push(vec![Line::from(Span::styled(w.title(), th.dim().add_modifier(Modifier::BOLD)))]);
            last = Some(*w);
        }
        if let Some(sec) = sections.last_mut() {
            sec.push(Line::from(vec![
                Span::styled(format!("  {k:<26}"), th.text().add_modifier(Modifier::BOLD)),
                Span::styled(what.to_owned(), Style::default().fg(th.ink2)),
            ]));
        }
    }
    let join = |secs: &[Vec<Line<'static>>]| -> Vec<Line<'static>> {
        secs.iter().enumerate().flat_map(|(i, s)| if i == 0 { s.clone() } else { [vec![Line::from("")], s.clone()].concat() }).collect()
    };
    let all = join(&sections);
    let tall = u16::try_from(all.len()).unwrap_or(u16::MAX) + 2 > area.height.saturating_sub(2);
    // wide enough for the goto row, which names every registered view
    let col_w: u16 = 114;
    if tall && area.width >= col_w * 2 + 4 {
        let half = all.len() / 2;
        let mut n = 0;
        let cut_at = sections.iter().position(|s| {
            n += s.len() + 1;
            n >= half
        });
        let k = cut_at.map_or(1, |i| i + 1).min(sections.len());
        let (left, right) = (join(&sections[..k]), join(&sections[k..]));
        let h = u16::try_from(left.len().max(right.len())).unwrap_or(u16::MAX) + 2;
        let r = centered(area, col_w * 2 + 2, h);
        f.render_widget(Clear, r);
        let b = frame(th, "Keys · any key closes");
        let inner = b.inner(r);
        f.render_widget(b, r);
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner);
        f.render_widget(Paragraph::new(left), cols[0]);
        f.render_widget(Paragraph::new(right), cols[1]);
        return;
    }
    // one column; taller than the screen, it scrolls with j k (the title says so)
    let h = u16::try_from(all.len()).unwrap_or(u16::MAX) + 2;
    let r = centered(area, col_w + 4, h);
    let shown = usize::from(r.height.saturating_sub(2));
    let top = usize::from(scroll).min(all.len().saturating_sub(shown));
    let title = if all.len() > shown { "Keys · j k scroll · any other key closes" } else { "Keys · any key closes" };
    let mut b = frame(th, title);
    if top + shown < all.len() {
        b = b.title_bottom(
            Line::from(Span::styled(format!(" ↓ {} more ", all.len() - top - shown), Style::default().fg(th.accent_ink))).right_aligned(),
        );
    }
    f.render_widget(Clear, r);
    f.render_widget(Paragraph::new(all[top..].to_vec()).block(b), r);
}

/// The lines of the `c` overlay: what went into the open task's first request (ADR-0208), in the GUI dialog's words.
pub fn went_in_lines(app: &App) -> Vec<String> {
    let Some(t) = app.open.as_ref() else { return Vec::new() };
    let turns = t.turns();
    let Some(first) = turns.first() else { return vec![crate::context_text::EMPTY.to_owned()] };
    let Some(c) = crate::context_text::of_turn(first) else { return vec![crate::context_text::EMPTY.to_owned()] };
    let session = t.session();
    let agent = [first.get("agent"), first.pointer("/body/agent"), session.get("agent")]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|a| !a.is_empty())
        .unwrap_or_default();
    let harness = app.agents.iter().find(|(id, _)| id == agent).map_or(agent, |(_, name)| name.as_str());
    let home = std::env::var("HOME").unwrap_or_default();
    crate::context_text::context_lines(c, s(&session, "cwd"), &home, harness)
}

/// The `c` overlay: [`went_in_lines`] in a box, scrolled with j k when taller than the screen; headings strong, a
/// server that didn't connect in the warning colour.
fn went_in(f: &mut Frame<'_>, app: &App, area: Rect, scroll: u16) {
    let th = &app.th;
    let lines = went_in_lines(app);
    let r = centered(area, 84, u16::try_from(lines.len()).unwrap_or(u16::MAX).saturating_add(2));
    let w = usize::from(r.width.saturating_sub(4));
    let all: Vec<Line<'static>> = lines
        .into_iter()
        .map(|l| {
            let style = if l.starts_with("  ! ") {
                Style::default().fg(th.warn)
            } else if l.starts_with("  ") {
                th.text()
            } else if l.contains('(') && !l.starts_with("Not in") && l != crate::context_text::EMPTY {
                th.strong()
            } else {
                th.dim()
            };
            Line::from(Span::styled(format!(" {}", cut(&l, w)), style))
        })
        .collect();
    let shown = usize::from(r.height.saturating_sub(2));
    let top = usize::from(scroll).min(all.len().saturating_sub(shown));
    let title = if all.len() > shown {
        format!("{} · j k scroll · any other key closes", crate::context_text::TITLE)
    } else {
        format!("{} · any key closes", crate::context_text::TITLE)
    };
    let mut b = frame(th, &title);
    if top + shown < all.len() {
        b = b.title_bottom(
            Line::from(Span::styled(format!(" ↓ {} more ", all.len() - top - shown), Style::default().fg(th.accent_ink))).right_aligned(),
        );
    }
    f.render_widget(Clear, r);
    f.render_widget(Paragraph::new(all[top..].to_vec()).block(b), r);
}

fn palette(f: &mut Frame<'_>, app: &App, p: &super::palette::Palette, area: Rect) {
    let th = &app.th;
    let r = centered(area, 72, 18);
    let w = usize::from(r.width.saturating_sub(4));
    let mut lines = vec![
        Line::from(vec![
            Span::styled(format!("{} ", g(app).prompt()), Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD)),
            Span::styled(p.query.clone(), th.text()),
            Span::styled("▏", Style::default().fg(th.accent)),
        ]),
        Line::from(Span::styled(g(app).rule().repeat(w), Style::default().fg(th.line))),
    ];
    let shown = p.shown();
    let h = usize::from(r.height.saturating_sub(4));
    let skip = p.sel.saturating_sub(h.saturating_sub(1));
    for (i, it) in shown.iter().enumerate().skip(skip).take(h) {
        let sel = i == p.sel;
        let row = split(
            vec![
                Span::styled(if sel { g(app).bar() } else { " " }, Style::default().fg(th.accent)),
                Span::styled(format!(" {}", it.label), if sel { th.strong() } else { th.text() }),
            ],
            vec![Span::styled(cut(&it.kind, 16), th.dim())],
            w,
        );
        lines.push(if sel { band(row, w, th.sel) } else { Line::from(row) });
    }
    if shown.is_empty() {
        lines.push(Line::from(Span::styled(" No match.", th.dim())));
    }
    f.render_widget(Clear, r);
    f.render_widget(Paragraph::new(lines).block(frame(th, &p.title)), r);
}
