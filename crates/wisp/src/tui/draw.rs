//! Drawing, in wisp's look (docs/v2-tui-design.md, "The look"): colours from `@wisp/tokens`, few borders (one rule
//! between the panes, the composer the one framed thing), a column of padding inside every pane, the sidebar's
//! two-line rows with the selected one on a surface and an accent bar, a state pill in the task header, the
//! prompt as a band, coloured tool rows, styled answer blocks and a status bar on `bg-2`. Every line is drawn
//! whole each frame through ratatui's buffer; nothing is printed outside `Terminal::draw`.
//!
//! Pure: [`draw`] reads the [`App`] and returns where things went, for the mouse ([`Hit`]).

#![allow(clippy::many_single_char_names)] // ratatui's `f` (the frame) and `r` (a rect), with widths and heights

use std::collections::BTreeMap;

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph};
use serde_json::Value;
use wisp_tui_api::diff;
use wisp_tui_api::{InputCx, Slot, Theme, cell};

use super::app::{App, Hit, Mode, Overlay, Side, Zone};
use super::keys::{KEYS, Where};
use super::model::{OUTPUT_LINES, Transcript, s};

/// Narrower than this, one zone shows at a time.
pub const ONE_ZONE: u16 = 100;
const SPIN: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPIN_ASCII: [&str; 4] = ["|", "/", "-", "\\"];

/// The glyphs (docs/v2-tui-design.md: `◆ ● ○ ✓ ✗ › ⋯ ↳` and braille), or ASCII when `$TERM` is dumb.
struct G {
    ascii: bool,
}

impl G {
    fn pick(&self, fancy: &'static str, plain: &'static str) -> &'static str {
        if self.ascii { plain } else { fancy }
    }
    fn dot(&self) -> &'static str {
        self.pick("●", "*")
    }
    fn ok(&self) -> &'static str {
        self.pick("✓", "v")
    }
    fn no(&self) -> &'static str {
        self.pick("✗", "x")
    }
    fn prompt(&self) -> &'static str {
        self.pick("›", ">")
    }
    fn more(&self) -> &'static str {
        self.pick("⋯", "...")
    }
    fn sub(&self) -> &'static str {
        self.pick("↳", "->")
    }
    fn bar(&self) -> &'static str {
        self.pick("▌", "|")
    }
    fn rule(&self) -> &'static str {
        self.pick("─", "-")
    }
    fn vrule(&self) -> &'static str {
        self.pick("│", "|")
    }
    fn spin(&self, tick: u64) -> &'static str {
        if self.ascii { SPIN_ASCII[usize::try_from(tick / 8 % 4).unwrap_or(0)] } else { SPIN[usize::try_from(tick / 6 % 10).unwrap_or(0)] }
    }
}

fn g(app: &App) -> G {
    G { ascii: app.ascii }
}

/// A task state's glyph in the list's tone (the GUI's dots).
pub fn glyph(state: &str) -> &'static str {
    match state {
        "waiting" | "asking" => "◆",
        "done" => "✓",
        "error" => "✗",
        "stopped" => "○",
        _ => "●",
    }
}

/// A state's tone colour.
fn tone(th: &Theme, state: &str) -> Color {
    match state {
        "running" | "starting" | "queued" => th.accent,
        "waiting" | "asking" => th.warn,
        "review" => th.info,
        "done" => th.good,
        "error" | "failed" => th.bad,
        _ => th.muted,
    }
}

fn width(l: &Line<'_>) -> usize {
    l.width()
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
            let len = word.chars().count();
            if *n + len > w && *n > 0 {
                out.push(Line::from(std::mem::take(cur)).style(base));
                *n = 0;
                let t = word.trim_start().to_owned();
                *word = t;
            }
            while word.chars().count() > w {
                let head: String = word.chars().take(w - *n).collect();
                let rest: String = word.chars().skip(w - *n).collect();
                cur.push(Span::styled(head, st));
                out.push(Line::from(std::mem::take(cur)).style(base));
                *n = 0;
                *word = rest;
            }
            *n += word.chars().count();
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

fn wrap_all(lines: Vec<Line<'static>>, w: usize) -> Vec<Line<'static>> {
    lines.into_iter().flat_map(|l| wrap(l, w)).collect()
}

/// At most `w` columns, ending in `…` when cut.
fn cut(t: &str, w: usize) -> String {
    if t.chars().count() <= w {
        return t.to_owned();
    }
    let mut s: String = t.chars().take(w.saturating_sub(1)).collect();
    s.push('…');
    s
}

/// A line filled to `w` columns with `bg` (a band, the selected row): every cell is drawn.
fn band(mut spans: Vec<Span<'static>>, w: usize, bg: Color) -> Line<'static> {
    let n: usize = spans.iter().map(Span::width).sum();
    if n < w {
        spans.push(Span::raw(" ".repeat(w - n)));
    }
    // a span with its own background (a pill) keeps it
    Line::from(spans.into_iter().map(|s| if s.style.bg.is_some() { s } else { s.patch_style(Style::default().bg(bg)) }).collect::<Vec<_>>())
        .style(Style::default().bg(bg))
}

/// `left` and `right` on one line of `w` columns, `right` flush to the edge (`left` cut to make room).
fn split(left: Vec<Span<'static>>, right: Vec<Span<'static>>, w: usize) -> Vec<Span<'static>> {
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
            used += t.chars().count();
            out.push(Span::styled(t, sp.style));
            break;
        }
    }
    out.push(Span::raw(" ".repeat(w.saturating_sub(used + rw))));
    out.extend(right);
    out
}

/// "now", "5m", "2h", "3d" (the list's times).
fn ago(now: i64, at: i64) -> String {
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

/// A rect less a column of padding each side.
fn padded(r: Rect) -> Rect {
    Rect { x: r.x + 1, width: r.width.saturating_sub(2), ..r }
}

/// The whole screen.
pub fn draw(f: &mut Frame<'_>, app: &App) -> Hit {
    let th = &app.th;
    let area = f.area();
    // every cell gets the page's colours first: a cell nothing else draws is still drawn, so nothing stale stays
    f.render_widget(Clear, area);
    f.render_widget(Block::default().style(Style::default().bg(th.bg).fg(th.ink)), area);
    let mut hit = Hit::default();
    let banner = u16::from(!app.online);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(banner), Constraint::Min(3), Constraint::Length(1)])
        .split(area);
    if banner > 0 {
        let w = usize::from(rows[0].width);
        f.render_widget(
            Paragraph::new(band(
                vec![Span::styled(
                    // nothing is queued while it's down: a send fails and its text comes back to the box
                    " ○ Connection lost. Reconnecting; a send now won't go through, and its text stays in the box.",
                    Style::default().fg(th.on_accent).add_modifier(Modifier::BOLD),
                )],
                w,
                th.warn,
            )),
            rows[0],
        );
    }
    let main = rows[1];
    let one = main.width < ONE_ZONE;
    hit.narrow = one;
    // one zone at a time, a focused side pane takes the whole width, as the focused list does
    let side_w = match app.side {
        Some(_) if one && app.focus == Zone::Side => main.width,
        Some(_) if !one => app.widths.1.min(main.width / 2),
        _ => 0,
    };
    let list_w = if one { if app.focus == Zone::List { main.width } else { 0 } } else { app.widths.0.min(main.width / 3) };
    let rule = |w: u16| u16::from(!(one || w == 0));
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(list_w),
            Constraint::Length(rule(list_w)),
            Constraint::Min(0),
            Constraint::Length(rule(side_w)),
            Constraint::Length(side_w),
        ])
        .split(main);
    let gl = g(app);
    for i in [1, 3] {
        if cols[i].width > 0 {
            let lines: Vec<Line<'static>> =
                (0..cols[i].height).map(|_| Line::from(Span::styled(gl.vrule(), Style::default().fg(th.line2)))).collect();
            f.render_widget(Paragraph::new(lines), cols[i]);
        }
    }
    if list_w > 0 {
        hit.list = cols[0];
        hit.rows = sidebar(f, app, cols[0]);
    }
    if cols[2].width > 0 {
        let (body, comp) = task_column(f, app, cols[2]);
        hit.task = body;
        hit.composer = comp;
        match &app.screen {
            Some(v) => view(f, app, v, body),
            None => hit.tools = task(f, app, body, &mut hit),
        }
    }
    if side_w > 0 {
        hit.side = cols[4];
        let (max, page) = side(f, app, cols[4]);
        hit.side_max = Some(max);
        hit.side_page = page;
    }
    status(f, app, rows[2]);
    toasts(f, app, main);
    match &app.overlay {
        Some(Overlay::Help) => help(f, th, &app.reg, area, app.help_scroll),
        Some(Overlay::Context) => went_in(f, app, area, app.help_scroll),
        Some(Overlay::Palette(p, _)) => palette(f, app, p, area),
        Some(Overlay::AskAct(label, _, _, text)) => ask_box(f, app, area, label, text, "go"),
        Some(Overlay::Ask(_, label, text)) => ask_box(f, app, area, label, text, "show"),
        Some(Overlay::Confirm(q, _, _)) => {
            let r = centered(area, 56, 3);
            f.render_widget(Clear, r);
            f.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(q.clone(), th.strong()),
                    Span::styled("   y", th.text()),
                    Span::styled(" yes  ", th.dim()),
                    Span::styled("any key", th.text()),
                    Span::styled(" no", th.dim()),
                ]))
                .block(frame(th, "Sure?", true)),
                r,
            );
        }
        None => {}
    }
    hit
}

/// The one framed thing's frame: rounded, `accent` when focused, `line-2` when not, on the page's colour.
fn frame<'a>(th: &Theme, title: &str, focused: bool) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if focused { th.accent } else { th.line2 }))
        .style(Style::default().bg(th.bg).fg(th.ink))
        .title(Span::styled(
            format!(" {title} "),
            if focused { Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD) } else { th.dim() },
        ))
        .padding(Padding::horizontal(1))
}

/// The task column: the body (header and transcript, or a view), the queue, and the composer under them.
/// → (the body's rect, the composer's rect)
fn task_column(f: &mut Frame<'_>, app: &App, r: Rect) -> (Rect, Rect) {
    // the queue is the open task's: a view hides it; a blank line keeps it off the transcript
    let mut queue = if app.screen.is_some() { Vec::new() } else { queue_lines(app, usize::from(r.width.saturating_sub(4))) };
    if !queue.is_empty() {
        queue.insert(0, Line::from(""));
    }
    let qh = u16::try_from(queue.len()).unwrap_or(0).min(5);
    let ch = u16::try_from(app.composer.rows()).unwrap_or(1) + 2;
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(qh), Constraint::Length(ch)])
        .split(r);
    if qh > 0 {
        f.render_widget(Paragraph::new(queue), Rect { x: r.x + 2, width: r.width.saturating_sub(4), ..parts[1] });
    }
    let comp = Rect { x: r.x + 1, width: r.width.saturating_sub(2), ..parts[2] };
    composer(f, app, comp);
    (parts[0], comp)
}

/// The sidebar: "wisp" and the count, the project and machine shown, then the tasks in the GUI's sections, two lines
/// each (Done and Archived fold to their heading). → screen row → task (or a heading's `§key`).
fn sidebar(f: &mut Frame<'_>, app: &App, r: Rect) -> BTreeMap<u16, String> {
    let th = &app.th;
    let gl = g(app);
    let focused = app.focus == Zone::List && app.screen.is_none();
    let inner = padded(r);
    let w = usize::from(inner.width);
    let full = usize::from(r.width);
    let sections = app.sections();
    let order: Vec<&String> = sections.iter().flat_map(|x| &x.1).collect();
    let cur = app.cur();
    let mut head = vec![Span::styled("wisp", Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD))];
    if let Some(q) = app.search.as_ref().filter(|_| app.focus == Zone::List) {
        head = vec![Span::styled("/", th.accent()), Span::styled(q.clone(), th.text()), Span::styled("▏", th.accent())];
    }
    // archived ones aren't counted, as before the sections came
    let n = sections.iter().filter(|x| x.0 != super::model::Section::Archived).map(|x| x.1.len()).sum::<usize>();
    let count = format!("{n} task{}", if n == 1 { "" } else { "s" });
    // where the list is: the project shown and the machine (Ctrl-K, /project or /machine, changes them)
    let wh = format!(
        "{} · {}",
        app.project.as_deref().unwrap_or("All projects"),
        if app.all { "All computers" } else { app.machine.as_ref().map_or("this computer", |m| m.1.as_str()) }
    );
    let mut top = vec![
        Line::from(split(head, vec![Span::styled(count, th.dim())], w)),
        Line::from(split(vec![Span::styled(wh, th.dim())], Vec::new(), w)),
    ];
    // the rows: (line, the row it belongs to: a task's id or a heading's key)
    let mut body: Vec<(Line<'static>, Option<String>)> = vec![(Line::from(""), None)];
    let bar = |sel: bool| Span::styled(if sel { gl.bar() } else { " " }, Style::default().fg(if focused { th.accent } else { th.muted }));
    for (i, (sec, ids, folded)) in sections.iter().enumerate() {
        if i > 0 {
            body.push((Line::from(""), None));
        }
        let key = sec.key().to_owned();
        let selected = cur.as_deref() == Some(key.as_str());
        let arrow = match (sec.folded_at_first(), folded, gl.ascii) {
            (false, ..) => "",
            (true, true, false) => "▸ ",
            (true, false, false) => "▾ ",
            (true, true, true) => "> ",
            (true, false, true) => "v ",
        };
        let mut row = vec![
            bar(selected),
            Span::styled(format!("{arrow}{}", sec.title().to_uppercase()), th.dim().add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {}", ids.len()), th.dim()),
        ];
        if *folded && selected {
            row.push(Span::styled("  Enter opens", th.dim()));
        }
        let mapped = sec.folded_at_first().then(|| key.clone());
        body.push((if selected { band(row, full, th.bg2) } else { Line::from(row) }, mapped));
        if *folded {
            continue;
        }
        for id in ids {
            body.extend(task_row(app, id, w, full, focused).into_iter().map(|l| (l, Some(id.clone()))));
        }
    }
    if order.is_empty() {
        // a search that matches nothing says so, not that there are no tasks
        let empty = match app.search.as_ref().filter(|q| !q.is_empty() && app.focus == Zone::List) {
            Some(q) => format!(" No task matches \"{q}\""),
            None if app.project.is_some() => " No tasks in this project. n starts one.".to_owned(),
            None => " No tasks yet. n starts one.".to_owned(),
        };
        body.push((Line::from(Span::styled(empty, th.dim())), None));
    }
    // the selected row stays in sight
    let h = usize::from(r.height).saturating_sub(top.len());
    let sel_end = body.iter().rposition(|(_, id)| id.is_some() && *id == cur).map_or(0, |i| i + 1);
    let skip = sel_end.saturating_sub(h);
    let mut map = BTreeMap::new();
    for (i, (line, id)) in body.into_iter().skip(skip).take(h).enumerate() {
        if let Some(id) = id {
            map.insert(r.y + 2 + u16::try_from(i).unwrap_or(0), id);
        }
        top.push(line);
    }
    // the header lines take the padding; the rows run edge to edge so the bar and the band reach the rule
    let header: Vec<Line<'static>> = top.drain(..2).collect();
    f.render_widget(Paragraph::new(header), Rect { height: 2.min(r.height), ..inner });
    f.render_widget(Paragraph::new(top), Rect { y: r.y + 2, height: r.height.saturating_sub(2), ..r });
    map
}

/// A task's two lines in the sidebar: its title and age; its state's dot, the agent, its project (when every project
/// shows) and its PR's number.
fn task_row(app: &App, id: &String, w: usize, full: usize, focused: bool) -> Vec<Line<'static>> {
    let th = &app.th;
    let gl = g(app);
    let t = &app.tasks.rows[id];
    let state = s(t, "state");
    let selected = Some(id) == app.sel.as_ref();
    let unread = t.get("unread").and_then(Value::as_bool) == Some(true);
    let title_st = if unread || selected { th.strong() } else { th.text() };
    let mut title = s(t, "title").to_owned();
    if title.is_empty() {
        title = "Untitled task".into();
    }
    if app.stopping.contains(id) {
        title = format!("{title} (stopping)");
    }
    let time = ago(app.now, super::model::updated(t));
    let line1 = split(vec![Span::styled(title, title_st)], vec![Span::styled(time, th.dim())], w);
    let dot = if matches!(state, "running" | "starting") {
        gl.spin(app.tick)
    } else if gl.ascii {
        gl.dot()
    } else {
        glyph(state)
    };
    let project = if app.project.is_some() {
        String::new()
    } else {
        app.tasks.project_of(t).map_or_else(|| project_label(s(t, "cwd")), |p| p.id.clone())
    };
    // All computers: a task on another machine says which, first (the app's row)
    let machine = if app.all { app.tasks.on.get(id).map(|m| app.machine_name(m)).unwrap_or_default() } else { String::new() };
    let meta = [machine, s(t, "agent").to_owned(), project].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    // the PR's number, and why it wants you when it does ("#412 · Conflicts", in the bad tone)
    let pr = t.pointer("/pr/number").and_then(Value::as_i64).map(|n| format!("#{n}")).unwrap_or_default();
    let why = if pr.is_empty() { None } else { super::sections::pr_why(t) };
    let pr_st = if why.is_some() { Style::default().fg(th.bad) } else { th.dim() };
    let pr = match why {
        Some(w) => format!("{pr} · {w}"),
        None => pr,
    };
    let line2 = split(
        vec![
            Span::styled(format!("{dot} "), Style::default().fg(tone(th, state))),
            Span::styled(if meta.is_empty() { state.to_owned() } else { meta }, th.dim()),
        ],
        vec![Span::styled(pr, pr_st)],
        w,
    );
    [line1, line2]
        .into_iter()
        .map(|spans| {
            // a column of bar (the selected row's accent), the padding, the text, filled to the pane's width
            let mut row =
                vec![Span::styled(if selected { gl.bar() } else { " " }, Style::default().fg(if focused { th.accent } else { th.muted }))];
            row.extend(spans);
            if selected { band(row, full, th.bg2) } else { Line::from(row) }
        })
        .collect()
}

fn inputs(app: &App, slot: Slot, cx: &InputCx) -> Vec<Span<'static>> {
    app.reg.inputs.iter().filter(|i| i.slot() == slot).filter_map(|i| i.render(cx, &app.th)).flat_map(|sp| [Span::raw("  "), sp]).collect()
}

fn cx(app: &App) -> InputCx {
    let t = app.open.as_ref();
    InputCx {
        task: t.map(Transcript::session).unwrap_or_default(),
        turn: t.and_then(Transcript::running).unwrap_or_default(),
        online: app.online,
    }
}

/// The task header: the title bold with its state pill, then `project · branch · harness model` and the inputs,
/// then a rule.
fn header(app: &App, session: &Value, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let state = s(session, "state");
    let pill = format!(" {state} ");
    let mut first = vec![Span::styled(cut(s(session, "title"), w.saturating_sub(pill.chars().count() + 2)), th.strong())];
    if !state.is_empty() {
        first.push(Span::raw("  "));
        first.push(Span::styled(pill, Style::default().bg(tone(th, state)).fg(th.on_accent).add_modifier(Modifier::BOLD)));
    }
    let project = project_label(s(session, "cwd"));
    let run = [cell(session, "/agent"), cell(session, "/model")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    let mut meta: Vec<String> = [project, cell(session, "/branch"), run].into_iter().filter(|x| !x.is_empty()).collect();
    // the goal comes from wisp.goal's own tui crate (a TaskHeader input), as the GUI's band does
    for (label, v) in [("PR #", cell(session, "/pr/number")), ("@", cell(session, "/crew"))] {
        if !v.is_empty() {
            meta.push(format!("{label}{v}"));
        }
    }
    let mut second = vec![Span::styled(cut(&meta.join(" · "), w), th.dim())];
    // how worn the thread is, when it isn't Fine (the GUI's Thread tab tip; `t` opens the pane)
    if let Some((line, level)) = app.open.as_ref().and_then(|t| super::thread::health_line(&t.thread_health())) {
        second.push(Span::styled(format!("  {line}"), Style::default().fg(if level == "worn" { th.bad } else { th.warn })));
    }
    second.extend(inputs(app, Slot::TaskHeader, &cx(app)));
    vec![Line::from(first), Line::from(second), Line::from(Span::styled(g(app).rule().repeat(w), Style::default().fg(th.line)))]
}

/// A tool step's one line: `✓ Edit src/auth.ts +12 −3` (a spinner while it runs), the verb in `ink-2`, the target
/// in `ink`; the cursor's row on a band with the accent bar.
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

fn tool_line(app: &App, b: &Value, live: bool, open: bool, at: bool, w: usize) -> Line<'static> {
    let th = &app.th;
    let gl = g(app);
    // one line: a label can carry a failed command's whole output (`Exit code 1\ntotal 16…`), which the open step shows
    let label = if s(b, "label").is_empty() { s(b, "tool") } else { s(b, "label") };
    let label = label.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim_end();
    let file = s(b, "file");
    let rel = file.strip_prefix(&format!("{}/", app.cwd)).unwrap_or(file);
    let (verb, target) = match label.split_once(' ') {
        _ if !rel.is_empty() && !label.contains(rel) => (label.to_owned(), rel.to_owned()),
        Some((v, t)) => (v.to_owned(), t.to_owned()),
        None => (label.to_owned(), String::new()),
    };
    let failed = s(b, "status") == "error";
    let (mark, mark_st) = if live {
        (gl.spin(app.tick), Style::default().fg(th.accent))
    } else if failed {
        (gl.no(), Style::default().fg(th.bad))
    } else {
        (gl.ok(), Style::default().fg(th.good))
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
    if at { band(spans, w, th.bg2) } else { Line::from(spans) }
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
        let id = s(turn, "id");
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
            if !last {
                continue;
            }
            out.push((Line::from(""), None));
        } else if !out.is_empty() {
            out.push((Line::from(""), None));
        }
        let prompt = if checks[k].is_some() { String::new() } else { prompt };
        if let Some(m) = message_from(app, s(turn, "by")) {
            // a message another task sent (ADR-0184): who sent it, over its words
            out.push((Line::from(Span::styled(format!(" {}", cut(&m, wu.saturating_sub(1))), Style::default().fg(th.accent_ink))), None));
        }
        if !prompt.is_empty() {
            // the prompt as a band: `›` and the text on bg-2, the full width, wrapped inside the band
            let inner = wu.saturating_sub(3);
            let mut lines = vec![band(Vec::new(), wu, th.bg2)];
            for (i, l) in prompt.lines().enumerate() {
                for (j, piece) in wrap(Line::from(Span::styled(l.to_owned(), th.text())), inner).into_iter().enumerate() {
                    let lead = if i == 0 && j == 0 { format!(" {} ", gl.prompt()) } else { "   ".to_owned() };
                    let mut spans = vec![Span::styled(lead, Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD))];
                    spans.extend(piece.spans);
                    lines.push(band(spans, wu, th.bg2));
                }
            }
            lines.push(band(Vec::new(), wu, th.bg2));
            out.extend(lines.into_iter().map(|l| (l, None)));
            // what went into the first request (ADR-0208), as the GUI's chip under it
            if let Some(c) = crate::context_text::context_line(turn) {
                out.push((Line::from(Span::styled(format!(" {}", cut(&c, wu.saturating_sub(1))), th.dim())), None));
            }
            out.push((Line::from(""), None));
        }
        let events = t.events(id);
        let outputs: BTreeMap<String, String> = events
            .iter()
            .filter(|(_, b)| s(b, "kind") == "tool_output")
            .map(|(_, b)| (s(b, "callId").to_owned(), s(b, "text").to_owned()))
            .collect();
        let last = events.last().map(|(seq, _)| *seq);
        for (seq, b) in &events {
            match s(b, "kind") {
                "tool" => {
                    let open = t.expanded.contains(seq);
                    let done = !live || outputs.contains_key(s(b, "callId")) || Some(*seq) != last;
                    out.push((tool_line(app, b, !done, open, app.cursor == Some(*seq), wu), Some(*seq)));
                    if open {
                        let detail = s(b, "detail");
                        let mut body: Vec<Line<'static>> = match diff::parse_unified(detail) {
                            Some(rows) => diff::render(&rows, w.saturating_sub(6), th).0,
                            None => detail.lines().map(|l| Line::from(Span::styled(l.to_owned(), th.text()))).collect(),
                        };
                        let output = if s(b, "output").is_empty() {
                            outputs.get(s(b, "callId")).map(String::as_str).unwrap_or_default()
                        } else {
                            s(b, "output")
                        };
                        // a long output is cut, and says so: 40 lines with nothing after them read as all of it
                        let all = t.full.contains(seq);
                        let n = output.lines().count();
                        body.extend(
                            output
                                .lines()
                                .take(if all { n } else { OUTPUT_LINES })
                                .map(|l| Line::from(Span::styled(l.to_owned(), Style::default().fg(th.ink2)))),
                        );
                        if !all && n > OUTPUT_LINES {
                            body.push(Line::from(Span::styled(
                                format!("{} {} more lines · Enter shows all", gl.pick("…", "..."), n - OUTPUT_LINES),
                                th.dim(),
                            )));
                        }
                        let lead =
                            |i: usize| Span::styled(if i == 0 { format!("    {} ", gl.sub()) } else { "      ".to_owned() }, th.dim());
                        let body = body
                            .into_iter()
                            .enumerate()
                            .map(|(i, l)| Line::from([vec![lead(i)], l.spans].concat()).style(l.style))
                            .collect();
                        add(body, Some(*seq), &mut out);
                    }
                }
                // text streams in full while the turn runs; once it's done the answer says it, so a done turn
                // keeps only its first line, as a note
                "text" if live => add(wisp_tui_api::blocks::markdown(s(b, "text"), th), None, &mut out),
                "text" => {
                    let first = s(b, "text").lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned();
                    add(vec![Line::from(vec![Span::raw("   "), Span::styled(first, Style::default().fg(th.ink2))])], None, &mut out);
                }
                "thinking" if live && Some(*seq) == last => add(
                    vec![Line::from(vec![
                        Span::styled(format!("   {} ", gl.spin(app.tick)), Style::default().fg(th.accent)),
                        Span::styled("thinking", th.dim()),
                    ])],
                    None,
                    &mut out,
                ),
                "tool_error" => add(
                    vec![Line::from(vec![
                        Span::styled(format!("   {} ", gl.no()), Style::default().fg(th.bad).add_modifier(Modifier::BOLD)),
                        Span::styled(s(b, "name").to_owned(), Style::default().fg(th.ink2)),
                        Span::styled(format!(" {}", s(b, "text")), th.text()),
                    ])],
                    None,
                    &mut out,
                ),
                "blocked" => add(
                    vec![Line::from(vec![
                        Span::styled(format!("   {} ", gl.no()), Style::default().fg(th.bad).add_modifier(Modifier::BOLD)),
                        Span::styled(format!("{} blocked", s(b, "tool")), Style::default().fg(th.ink2)),
                        Span::styled(format!(" {}", s(b, "detail")), th.text()),
                    ])],
                    None,
                    &mut out,
                ),
                "notice" => add(
                    vec![Line::from(vec![
                        Span::styled("   ! ", Style::default().fg(th.warn).add_modifier(Modifier::BOLD)),
                        Span::styled(s(b, "text").to_owned(), th.text()),
                    ])],
                    None,
                    &mut out,
                ),
                _ => {}
            }
        }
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
                        answer.extend(app.reg.render_block(b, w, th));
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
            vec![Line::from(vec![
                Span::styled(format!("    {} ", gl.spin(app.tick)), Style::default().fg(th.accent)),
                Span::styled("answering on the side", th.dim()),
            ])]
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
        let mut lines = vec![Line::from(vec![
            Span::styled("◆ ", Style::default().fg(th.warn).add_modifier(Modifier::BOLD)),
            Span::styled(ask.question.clone(), th.strong()),
        ])];
        lines.extend(ask.options.iter().enumerate().map(|(i, o)| {
            Line::from(vec![
                Span::styled(format!("  {} ", i + 1), Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD)),
                Span::styled(o.clone(), th.text()),
            ])
        }));
        let keys: &[(&str, &str)] = if ask.is_approval() {
            &[("y", "allow"), ("a", "always"), ("n", "deny")]
        } else {
            &[("1-9", "choose"), ("i", "write an answer")]
        };
        let mut hint = vec![Span::raw("  ")];
        for (k, word) in keys {
            hint.push(Span::styled((*k).to_owned(), th.text().add_modifier(Modifier::BOLD)));
            hint.push(Span::styled(format!(" {word}   "), th.dim()));
        }
        lines.push(Line::from(hint));
        add(lines, None, &mut out);
    }
    if turns.is_empty() && t.ask().is_none() {
        add(
            vec![Line::from(vec![
                Span::styled(format!("{} ", gl.spin(app.tick)), Style::default().fg(th.accent)),
                Span::styled("Starting", th.dim()),
            ])],
            None,
            &mut out,
        );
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

/// The task: its header and transcript, a column of padding each side. → screen row → tool seq.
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
    let b = frame(th, label, true).title_bottom(Line::from(hints(th, &[("Enter", enter), ("Esc", "back")])).right_aligned());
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
        Line::from(""),
        Line::from(Span::styled("What should wisp do next?", Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD))),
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
    f.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), padded(r));
}

fn task(f: &mut Frame<'_>, app: &App, r: Rect, hit: &mut Hit) -> BTreeMap<u16, i64> {
    let th = &app.th;
    let inner = Rect { x: r.x + 1, y: r.y, width: r.width.saturating_sub(2), height: r.height };
    if app.new_task {
        new_task(f, app, inner);
        return BTreeMap::new();
    }
    let Some(t) = &app.open else {
        f.render_widget(
            Paragraph::new(vec![
                Line::from(""),
                Line::from(Span::styled("No task open.", th.strong())),
                Line::from(vec![
                    Span::styled("n", th.text().add_modifier(Modifier::BOLD)),
                    Span::styled(" starts one · ", th.dim()),
                    Span::styled("Ctrl-K", th.text().add_modifier(Modifier::BOLD)),
                    Span::styled(" finds anything", th.dim()),
                ]),
            ]),
            padded(inner),
        );
        return BTreeMap::new();
    };
    let session = t.session();
    let session = if session.is_null() { app.tasks.rows.get(&t.task).cloned().unwrap_or_default() } else { session };
    let head = header(app, &session, usize::from(inner.width));
    f.render_widget(Paragraph::new(head), Rect { height: 3.min(inner.height), ..inner });
    let body = Rect { y: inner.y + 4, height: inner.height.saturating_sub(4), ..inner };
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
    if let Some(q) = app.search.as_ref().filter(|_| app.focus == Zone::Task && inner.height > 4) {
        search_line(f, app, q, hit.matches.len(), Rect { y: inner.y + 3, height: 1, ..inner });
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

/// The changes the open task made, from its edit steps' diffs: (file, rows).
pub fn changes(t: &Transcript) -> Vec<(String, Vec<diff::Row>)> {
    let mut out: Vec<(String, Vec<diff::Row>)> = Vec::new();
    for turn in t.turns() {
        for (_, b) in t.events(s(&turn, "id")) {
            if let Some(rows) = diff::parse_unified(s(&b, "detail")) {
                let file = s(&b, "file").to_owned();
                match out.iter_mut().find(|(f, _)| *f == file) {
                    Some((_, r)) => r.extend(rows),
                    None => out.push((file, rows)),
                }
            }
        }
    }
    out
}

/// A pane's title line: the title bold (accent when focused), hints at the right, a rule under it.
fn pane_head(app: &App, title: &str, right: Vec<Span<'static>>, focused: bool, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let st = if focused { Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD) } else { th.strong() };
    vec![
        Line::from(split(vec![Span::styled(title.to_owned(), st)], right, w)),
        Line::from(Span::styled(g(app).rule().repeat(w), Style::default().fg(th.line))),
    ]
}

/// Keys and what they do: the key in `ink`, the word in `muted`.
fn hints(th: &Theme, keys: &[(&str, &str)]) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, (k, word)) in keys.iter().enumerate() {
        if i > 0 {
            out.push(Span::raw("  "));
        }
        out.push(Span::styled((*k).to_owned(), th.text().add_modifier(Modifier::BOLD)));
        out.push(Span::styled(format!(" {word}"), th.dim()));
    }
    out
}

/// The side pane, scrolled as `side_scroll` says (kept inside what there is). → (how far it scrolls, its height)
fn side(f: &mut Frame<'_>, app: &App, r: Rect) -> (usize, usize) {
    let th = &app.th;
    let which = app.side.unwrap_or(Side::Changes);
    let inner = padded(r);
    let w = usize::from(inner.width);
    let rel = |file: &str| file.strip_prefix(&format!("{}/", app.cwd)).unwrap_or(file).to_owned();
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
    head.extend(cols.iter().zip(&widths).map(|(c, cw)| {
        Span::styled(format!("{:<cw$}  ", cut(&c.title.to_uppercase(), *cw), cw = *cw), th.dim().add_modifier(Modifier::BOLD))
    }));
    lines.push(Line::from(head));
    let detail_h = usize::from(r.height / 3);
    let list_h = usize::from(r.height).saturating_sub(lines.len() + detail_h + 2);
    let skip = rows.sel.saturating_sub(list_h.saturating_sub(1));
    for (i, row) in rows.rows.iter().enumerate().skip(skip).take(list_h) {
        let sel = i == rows.sel;
        let mut spans = vec![Span::styled(if sel { gl.bar() } else { " " }, Style::default().fg(th.accent))];
        spans.extend(row_of(row, if sel { th.strong() } else { th.text() }));
        lines.push(if sel { band(spans, w, th.bg2) } else { Line::from(spans) });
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

fn queue_lines(app: &App, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let mut out: Vec<Line<'static>> = Vec::new();
    let queued = app.open.as_ref().map(Transcript::queue).unwrap_or_default();
    for (i, (_, text, by)) in queued.iter().enumerate() {
        let mut spans = vec![Span::styled(format!("{} queued  ", i + 1), th.dim())];
        // a message another task sent (ADR-0184): its sender first, as the GUI's chip
        let from = message_from(app, by).map(|m| format!("{}  ", cut(&m, w / 2)));
        let left = w.saturating_sub(12 + from.as_deref().map_or(0, |f| f.chars().count()));
        if let Some(f) = from {
            spans.push(Span::styled(f, Style::default().fg(th.accent_ink)));
        }
        spans.push(Span::styled(cut(text.lines().next().unwrap_or_default(), left), th.text()));
        out.push(Line::from(spans));
    }
    for (_, text) in &app.sending {
        out.push(Line::from(vec![
            Span::styled("↑ sending  ", Style::default().fg(th.accent_ink)),
            Span::styled(cut(text.lines().next().unwrap_or_default(), w.saturating_sub(12)), th.text()),
        ]));
    }
    if !queued.is_empty() {
        out.push(Line::from(hints(th, &[("Alt-↑↓", "reorder"), ("Ctrl-S", "send the first now")])));
    }
    out
}

fn composer(f: &mut Frame<'_>, app: &App, r: Rect) {
    let th = &app.th;
    let focused = app.focus == Zone::Composer;
    let title = if app.new_task || app.sel.is_none() {
        "New task".to_owned()
    } else if app.running() {
        "Follow-up · queued while it runs".to_owned()
    } else {
        "Reply".to_owned()
    };
    let inner_w = usize::from(r.width.saturating_sub(4));
    let rows = app.composer.rows();
    let top = app.composer.cur.0.saturating_sub(rows - 1);
    let mut lines: Vec<Line<'static>> =
        app.composer.lines.iter().skip(top).take(rows).map(|l| Line::from(Span::styled(l.clone(), th.text()))).collect();
    if app.composer.is_empty() {
        lines = vec![Line::from(if focused {
            let mut h = vec![Span::styled("Write… ", th.dim())];
            h.extend(hints(th, &[("Enter", "send"), ("Alt-Enter", "new line"), ("@", "mention"), ("/", "command")]));
            h
        } else {
            hints(th, &[("i", "write"), ("?", "keys")])
        })];
    }
    let mut b = frame(th, &title, focused);
    // a `/command` being typed: how to use it, under the box (TRY-7)
    let typed = app.composer.lines.join("\n");
    if typed.starts_with('/')
        && let Some(u) = super::commands::usage(&app.cat, &typed)
    {
        let room = usize::from(r.width.saturating_sub(6));
        let u: String = if u.chars().count() > room { u.chars().take(room.saturating_sub(1)).chain(['…']).collect() } else { u };
        b = b.title_bottom(Line::from(Span::styled(format!(" {u} "), th.dim())));
    }
    if !app.composer.attachments.is_empty() {
        b = b.title_top(
            Line::from(Span::styled(format!(" {} attached ", app.composer.attachments.len()), Style::default().fg(th.accent_ink)))
                .right_aligned(),
        );
    }
    if focused && app.running() && app.composer.is_empty() {
        b = b.title_bottom(
            Line::from(vec![Span::styled(" Esc", th.text().add_modifier(Modifier::BOLD)), Span::styled(" interrupts ", th.dim())])
                .right_aligned(),
        );
    }
    f.render_widget(Paragraph::new(lines).block(b), r);
    if focused && app.overlay.is_none() {
        let (row, col) = app.composer.cur;
        let x = r.x + 2 + u16::try_from(col.min(inner_w)).unwrap_or(0);
        let y = r.y + 1 + u16::try_from(row - top).unwrap_or(0);
        f.set_cursor_position(Position { x, y });
    }
}

/// The status bar, one line on `bg-2`: the mode pill, harness, model and machine at the left; the connection,
/// tokens and cost, and the key hints at the right.
fn status(f: &mut Frame<'_>, app: &App, r: Rect) {
    let th = &app.th;
    // on New task the bar says what the new task will run on, not the last task's (TRY-7)
    let session = if app.new_task {
        serde_json::json!({ "agent": if app.launch_agent.is_empty() { "Auto" } else { app.launch_agent.as_str() } })
    } else {
        app.open.as_ref().map(Transcript::session).unwrap_or_default()
    };
    let turn = app.open.as_ref().and_then(Transcript::running).unwrap_or_default();
    let c = cx(app);
    // the open task's own mode (or New task's), never the last one picked elsewhere
    let mode = app.shown_mode();
    let mode_bg = match mode {
        Mode::Plan => th.info,
        Mode::Edits => th.warn,
        Mode::Auto => th.good,
    };
    let mut left: Vec<Span<'static>> = vec![
        Span::raw(" "),
        Span::styled(format!(" {} ", mode.wire()), Style::default().fg(th.on_accent).bg(mode_bg).add_modifier(Modifier::BOLD)),
        Span::raw(" "),
    ];
    if let Some(cap) = app.cap().filter(|_| !app.new_task) {
        left.push(Span::styled(format!(" capped at {}", cap.wire()), Style::default().fg(th.warn)));
    }
    let run = [cell(&session, "/agent"), cell(&session, "/model"), cell(&session, "/effort")]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>();
    if !run.is_empty() {
        left.push(Span::styled(format!(" {}", run.join(" · ")), th.text()));
    }
    // a task from another wisp has no machine of its own: it's on the one the TUI is on (a sandbox says Sandbox)
    let machine = Some(cell(&session, "/machine"))
        .filter(|m| !m.is_empty())
        .or_else(|| app.machine.as_ref().filter(|_| !app.new_task).map(|m| m.1.clone()))
        .unwrap_or_default();
    if !machine.is_empty() {
        left.push(Span::styled(format!(" · on {machine}"), th.dim()));
    }
    let hold = cell(&session, "/budget/hold");
    if !hold.is_empty() {
        left.push(Span::styled(format!("  held: {hold}"), Style::default().fg(th.warn)));
    }
    left.extend(inputs(app, Slot::StatusLeft, &c));
    let gl = g(app);
    let mut right: Vec<Span<'static>> = inputs(app, Slot::StatusRight, &c);
    let (tokens, cost) = (cell(&turn, "/stats/tokens"), cell(&turn, "/stats/cost"));
    if !tokens.is_empty() {
        right.push(Span::styled(format!("{tokens} tok  "), th.dim()));
    }
    if !cost.is_empty() {
        right.push(Span::styled(format!("${cost}  "), th.dim()));
    }
    right.push(if app.online {
        Span::styled(format!("{} live", gl.dot()), Style::default().fg(th.good).add_modifier(Modifier::BOLD))
    } else {
        Span::styled("○ offline", Style::default().fg(th.bad).add_modifier(Modifier::BOLD))
    });
    right.push(Span::raw("   "));
    right.extend(hints(th, &[("?", "keys"), ("^K", "go"), ("q", "quit")]));
    right.push(Span::raw(" "));
    f.render_widget(Paragraph::new(band(split(left, right, usize::from(r.width)), usize::from(r.width), th.bg2)), r);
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
        let edge = Style::default().fg(if t.bad { th.bad } else { th.good });
        let mark = if t.bad { "✗ " } else { "✓ " };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(mark, edge.add_modifier(Modifier::BOLD)),
                Span::styled(cut(&t.text, usize::from(w.saturating_sub(6))), th.text()),
            ]))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(edge)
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
            sections.push(vec![Line::from(Span::styled(
                w.title().to_uppercase(),
                Style::default().fg(th.accent_ink).add_modifier(Modifier::BOLD),
            ))]);
            last = Some(*w);
        }
        if let Some(sec) = sections.last_mut() {
            sec.push(Line::from(vec![
                Span::styled(format!("  {k:<24}"), th.text().add_modifier(Modifier::BOLD)),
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
    let col_w: u16 = 104;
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
        let b = frame(th, "Keys · any key closes", true);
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
    let mut b = frame(th, title, true);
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
    let mut b = frame(th, &title, true);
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
        lines.push(if sel { band(row, w, th.bg2) } else { Line::from(row) });
    }
    if shown.is_empty() {
        lines.push(Line::from(Span::styled(" No match.", th.dim())));
    }
    f.render_widget(Clear, r);
    f.render_widget(Paragraph::new(lines).block(frame(th, &p.title, true)), r);
}
