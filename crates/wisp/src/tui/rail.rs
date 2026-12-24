//! The sidebar (ADR-0233), the app's: a darker surface with where you can go, then your tasks under their project, a
//! line each, and Settled at the bottom. A mark says a task's state (`●` asks, a spinner works, `✓` finished, `✗`
//! failed, `○` waits by itself), and it's the only thing with a colour.

use std::collections::BTreeMap;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use serde_json::Value;
use wisp_tui_api::Theme;

use super::app::{App, Group, HOME, Head, Zone};
use super::draw::{G, ago, band, cut, g, split};
use super::model::{Section, s};
use super::sections::waiting;

/// A row that goes somewhere, in a click's words (`§nav:home`), beside the task ids and the headings' keys.
pub const NAV: &str = "§nav:";

/// The sidebar's first rows: what it says, its key, where a click goes.
const PLACES: [(&str, &str, &str); 6] = [
    ("New task", "n", "new"),
    ("Search", "^K", "search"),
    ("Home", "go", HOME),
    ("Crew", "gc", "crew"),
    ("Automations", "ga", "automations"),
    ("My Stuff", "gs", "stuff"),
];

/// Under this many lines the views leave the sidebar to the tasks (Ctrl-K and `g` still open them).
const TALL: u16 = 30;
/// From this many columns a row has room for whose task it is and what its pull request wants, in words.
const WIDE: usize = 60;

/// A task's mark and its tone: what the app's dot says.
pub fn mark(gl: &G, th: &Theme, t: &Value, tick: u64) -> (&'static str, Color) {
    match s(t, "state") {
        "running" | "starting" | "queued" => (gl.spin(tick), th.info),
        "waiting" | "asking" => (gl.dot(), th.warn),
        "error" => (gl.no(), th.bad),
        // a pull request ready to merge waits for you, though it finished
        _ if super::home::to_merge(t).is_some() => (gl.pick("◆", "+"), th.good),
        _ if waiting(t) => (gl.pick("○", "o"), th.muted),
        "review" if s(t, "status") == "failed" => (gl.no(), th.bad),
        "review" if super::home::stuck(t) => (gl.dot(), th.warn),
        "review" if super::sections::truthy(t, "stopped") => (gl.pick("■", "#"), th.muted),
        "review" => (gl.ok(), th.good),
        _ => (gl.pick("·", "."), th.faint),
    }
}

/// The same in a word, for the task's own page.
pub fn word(t: &Value) -> &'static str {
    match s(t, "state") {
        "running" => "Working",
        "starting" | "queued" => "Starting",
        "waiting" | "asking" => "Needs you",
        "error" => "Failed",
        "done" => "Settled",
        _ if super::home::to_merge(t).is_some() => "Ready to merge",
        _ if waiting(t) => "Waiting",
        "review" if s(t, "status") == "failed" => "Failed",
        "review" if super::home::stuck(t) => "Needs you",
        "review" if super::sections::truthy(t, "stopped") => "Stopped",
        "review" => "Finished",
        _ => "",
    }
}

/// A task's title, never empty.
pub fn title(app: &App, id: &str) -> String {
    let t = s(app.tasks.rows.get(id).unwrap_or(&Value::Null), "title");
    let t = if t.is_empty() { "Untitled task" } else { t };
    if app.stopping.iter().any(|x| x == id) { format!("{t} (stopping)") } else { t.to_owned() }
}

/// The rows over the tasks: where you can go, and whose tasks these are.
fn places(app: &App, w: usize, tall: bool) -> Vec<(Line<'static>, Option<String>)> {
    let mut top: Vec<(Line<'static>, Option<String>)> = Vec::new();
    if tall {
        top.push((Line::from(""), None));
    }
    for (name, k, to) in PLACES.iter().take(if tall { PLACES.len() } else { 3 }) {
        top.push((place(app, name, k, to, w), Some(format!("{NAV}{to}"))));
    }
    // which project and which computer, said once it's not simply all of them here (Ctrl-K /project, /machine)
    if app.project.is_some() || app.all || app.machine.is_some() {
        let on = if app.all { "All computers" } else { app.machine.as_ref().map_or("this computer", |m| m.1.as_str()) };
        let shown = format!("  {} · {on}", app.project.as_deref().unwrap_or("All projects"));
        top.push((Line::from(""), None));
        top.push((Line::from(Span::styled(cut(&shown, w.saturating_sub(1)), app.th.dim())), None));
    }
    top
}

/// The sidebar. → screen row → task (or a heading's `§key`, or a place's `§nav:`).
pub fn draw(f: &mut Frame<'_>, app: &App, r: Rect) -> BTreeMap<u16, String> {
    let th = &app.th;
    f.render_widget(Block::default().style(Style::default().bg(th.rail)), r);
    let w = usize::from(r.width);
    let mut map = BTreeMap::new();
    let tall = r.height >= TALL;
    let top = places(app, w, tall);
    let (body, foot) = lists(app, w);
    let height = usize::from(r.height);
    let room = height.saturating_sub(top.len());
    let cur = app.cur();
    let fits = body.len() + foot.len() < room;
    // Settled stays at the bottom while everything fits; a longer list scrolls whole, the cursor's row in sight
    let rows: Rows = if fits {
        let gap = room - body.len() - foot.len() - usize::from(tall);
        body.into_iter().chain((0..gap).map(|_| (Some(Line::from("")), None))).chain(foot).collect()
    } else {
        let all: Vec<_> = body.into_iter().chain(foot).collect();
        let at = all.iter().rposition(|(_, id)| id.is_some() && *id == cur).map_or(0, |i| i + 1);
        all.into_iter().skip(at.saturating_sub(room)).take(room).collect()
    };
    let mut lines = Vec::new();
    let focused = app.focus == Zone::List && app.screen.is_none();
    for (i, (l, id)) in top.into_iter().map(|(l, id)| (Some(l), id)).chain(rows).take(height).enumerate() {
        let l = l.unwrap_or_else(|| task(app, id.as_deref().unwrap_or_default(), w, focused));
        if let Some(id) = id {
            map.insert(r.y + u16::try_from(i).unwrap_or(0), id);
        }
        lines.push(l);
    }
    f.render_widget(Paragraph::new(lines), r);
    map
}

/// A row of the sidebar, a column in from each side; the one you're on on a surface of its own.
fn row(app: &App, spans: Vec<Span<'static>>, w: usize, on: bool, focused: bool) -> Line<'static> {
    let th = &app.th;
    if !on {
        return Line::from([vec![Span::raw("  ")], spans].concat());
    }
    // lighter in weight while the keys go elsewhere
    let spans = spans.into_iter().map(|s| if focused { s } else { s.remove_modifier(Modifier::BOLD) });
    let edge = super::draw::chosen(app).unwrap_or(" ");
    let inner = band(std::iter::once(Span::raw(edge)).chain(spans).collect(), w.saturating_sub(2), th.sel);
    Line::from([vec![Span::raw(" ")], inner.spans].concat())
}

fn place(app: &App, name: &str, k: &str, to: &str, w: usize) -> Line<'static> {
    let th = &app.th;
    let on = if to == "new" { app.new_task } else { !app.new_task && app.screen.as_deref() == Some(to) };
    let text = if on { th.strong() } else { th.dim() };
    let mut left = vec![Span::styled(name.to_owned(), text)];
    if to == "search"
        && let Some(q) = app.search.as_ref().filter(|_| app.focus == Zone::List)
    {
        left = vec![Span::styled("/ ", th.dim()), Span::styled(q.clone(), th.text()), Span::styled("▏", th.text())];
    }
    let mut right = Vec::new();
    let n = if to == HOME { super::home::needs(app) } else { 0 };
    if n > 0 {
        right.push(Span::styled(format!("{n}  "), Style::default().fg(th.warn)));
    }
    right.push(Span::styled(k.to_owned(), if on { th.dim() } else { th.faint() }));
    row(app, split(left, right, w.saturating_sub(4)), w, on, true)
}

/// A row's line (None: a task's, drawn only if it's in sight, since a list has thousands), and what a click on it is.
type Rows = Vec<(Option<Line<'static>>, Option<String>)>;

/// The tasks: (what scrolls, what sits at the bottom).
fn lists(app: &App, w: usize) -> (Rows, Rows) {
    let th = &app.th;
    let gl = g(app);
    let focused = app.focus == Zone::List && app.screen.is_none();
    let cur = app.cur();
    let (mut body, mut foot): (Rows, Rows) = (Vec::new(), Vec::new());
    let groups = app.groups();
    for Group { head, ids, folded } in &groups {
        let settled = matches!(head, Head::Section(Section::Done | Section::Archived));
        let out = if settled { &mut foot } else { &mut body };
        if settled {
            let Head::Section(sec) = head else { continue };
            let on = cur.as_deref() == Some(sec.key());
            let arrow = if *folded { gl.pick("›", ">") } else { gl.pick("⌄", "v") };
            let left = vec![Span::styled(format!("{} {arrow}", head.title()), if on { th.strong() } else { th.dim() })];
            let right = Span::styled(ids.len().to_string(), if on { th.dim() } else { th.faint() });
            out.push((Some(row(app, split(left, vec![right], w.saturating_sub(4)), w, on, focused)), Some(sec.key().to_owned())));
        } else {
            let name = Span::styled(format!("  {}", cut(&head.title(), w.saturating_sub(4))), th.faint());
            out.extend([(Some(Line::from("")), None), (Some(Line::from(name)), None)]);
        }
        if !*folded {
            out.extend(ids.iter().map(|id| (None, Some(id.clone()))));
        }
    }
    if groups.iter().all(|x| x.ids.is_empty()) {
        // a search that matches nothing says so, not that there are no tasks
        let empty = match app.search.as_ref().filter(|q| !q.is_empty() && app.focus == Zone::List) {
            Some(q) => format!("  No task matches \"{q}\""),
            None if app.project.is_some() => "  No tasks in this project. n starts one.".to_owned(),
            None => "  No tasks yet. n starts one.".to_owned(),
        };
        body.extend([(Some(Line::from("")), None), (Some(Line::from(Span::styled(cut(&empty, w), th.dim()))), None)]);
    }
    (body, foot)
}

/// A task's line: its mark, its title (bold while unread), what its pull request wants or how long ago.
fn task(app: &App, id: &str, w: usize, focused: bool) -> Line<'static> {
    let th = &app.th;
    let null = Value::Null;
    let t = app.tasks.rows.get(id).unwrap_or(&null);
    let on = app.sel.as_deref() == Some(id) && app.screen.is_none() && !app.new_task;
    let (m, tone) = mark(&g(app), th, t, app.tick);
    let unread = t.get("unread").and_then(Value::as_bool) == Some(true);
    let left = vec![
        Span::styled(format!("{m} "), Style::default().fg(tone)),
        Span::styled(title(app, id), if unread || on { th.strong() } else { th.text() }),
    ];
    let quiet = if on { th.dim() } else { th.faint() };
    let pr = t.pointer("/pr/number").and_then(Value::as_i64).map(|n| format!("#{n}"));
    let why = super::sections::pr_why(t);
    let machine = if app.all { app.tasks.on.get(id).map(|m| app.machine_name(m)) } else { None };
    let age = ago(app.now, super::model::updated(t));
    let mut right: Vec<Span<'static>> = Vec::new();
    let mut add = |x: String, st: Style| {
        if !x.is_empty() {
            right.push(Span::styled(format!("{}{x}", if right.is_empty() { "" } else { "  " }), st));
        }
    };
    // its number shows wherever the whole title leaves it room
    let machine = machine.map(|m| cut(&m, if w >= WIDE { 24 } else { 9 }));
    let taken = [pr.as_deref(), Some(age.as_str()), machine.as_deref()].map(cut_w).iter().sum::<usize>();
    let whole = left.iter().map(Span::width).sum::<usize>() + taken + 5 < w;
    // on a narrow sidebar the number in red is all there's room for; Home and the task say why
    let bad = Style::default().fg(th.bad);
    match (pr, why) {
        (Some(n), Some(why)) if w >= WIDE => add(format!("{n} · {why}"), bad),
        (Some(n), Some(_)) => add(n, bad),
        (Some(n), None) if w >= WIDE || whole => add(n, quiet),
        _ => {}
    }
    if w >= WIDE {
        add(s(t, "agent").to_owned(), quiet);
    }
    if let Some(m) = machine {
        add(m, quiet);
    }
    add(age, quiet);
    row(app, split(left, right, w.saturating_sub(4)), w, on, focused)
}

fn cut_w(t: Option<&str>) -> usize {
    t.map_or(0, |t| super::draw::cols(t) + 2)
}

/// Small words in bold: a list's heading on a page.
pub fn heading(th: &Theme, t: &str) -> Span<'static> {
    Span::styled(t.to_owned(), th.dim().add_modifier(Modifier::BOLD))
}
