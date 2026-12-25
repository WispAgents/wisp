//! What's under a task (ADR-0233), the app's: a line on where it stands (its goal, its pull request, its helpers), the
//! box you write in, which says what it runs on, and the keys that work here, in small.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use serde_json::Value;
use wisp_tui_api::{Slot, cell};

use super::app::{App, HOME, Mode, Zone};
use super::draw::{card, cols, cut, cx, g, hints, inputs, split};
use super::home::{self, Stand};
use super::model::{Transcript, is_side, s};

/// The screen has the height for an empty line in the box.
const TALL: u16 = 30;

fn box_h(app: &App, tall: bool) -> u16 {
    u16::try_from(app.composer.rows()).unwrap_or(1) + 3 + u16::from(tall)
}

/// Lays out and draws what's under `r`'s page. → (the page's rect, the box's)
pub fn draw(f: &mut Frame<'_>, app: &App, r: Rect, col: Rect) -> (Rect, Rect) {
    let tall = f.area().height >= TALL;
    let w = usize::from(col.width);
    // the queue and where it stands are the open task's: a page hides them
    let task = app.screen.is_none() && !app.fresh();
    let mut over = if task { super::draw::queue_lines(app, w.saturating_sub(4)) } else { Vec::new() };
    over.truncate(if tall { 8 } else { 5 });
    if let Some(l) = strip(app, w.saturating_sub(4)).filter(|_| task) {
        over.push(l);
    }
    // nothing of the page touches the box
    over.insert(0, Line::from(""));
    let (oh, bh) = (u16::try_from(over.len()).unwrap_or(0), box_h(app, tall));
    let end = r.y + r.height;
    let top = end.saturating_sub(oh + bh + 1).max(r.y);
    f.render_widget(Paragraph::new(over), Rect { x: col.x + 2, y: top, width: col.width.saturating_sub(4), height: oh.min(end - top) });
    let comp = Rect { x: col.x, y: (top + oh).min(end), width: col.width, height: bh.min(end.saturating_sub(top + oh)) };
    composer(f, app, comp, tall);
    f.render_widget(
        Paragraph::new(keys(app, w.saturating_sub(4))),
        Rect { x: col.x + 2, y: end.saturating_sub(1), width: col.width.saturating_sub(4), height: 1.min(r.height) },
    );
    (Rect { height: top - r.y, ..r }, comp)
}

/// Where the task stands, a word each: what caps or holds it, its goal and what else a plugin says, its pull request, its helpers, how worn
/// its thread is. None: nothing to say.
fn strip(app: &App, w: usize) -> Option<Line<'static>> {
    let th = &app.th;
    let gl = g(app);
    let t = app.open.as_ref()?;
    let session = app.session();
    // what holds it back first: a line too short for all of it drops its end
    let warn = Style::default().fg(th.warn);
    let mut out: Vec<Span<'static>> = Vec::new();
    if let Some(cap) = app.cap() {
        out.extend([Span::raw("  "), Span::styled(format!("capped at {}", cap.wire()), warn)]);
    }
    let hold = cell(&session, "/budget/hold");
    if !hold.is_empty() {
        out.extend([Span::raw("  "), Span::styled(format!("held: {hold}"), warn)]);
    }
    // in the line's own weight: only its colour says how it goes
    out.extend(inputs(app, Slot::TaskHeader, &cx(app)).into_iter().map(|s| s.remove_modifier(Modifier::BOLD)));
    if let Some((n, stand, words)) = home::pr(&session) {
        let (m, tone) = match stand {
            Stand::Bad => (gl.no(), th.bad),
            Stand::Runs => (gl.half(), th.info),
            Stand::Ready => (gl.ok(), th.good),
            Stand::Open => (gl.pick("○", "o"), th.muted),
            Stand::Over => (gl.ok(), th.muted),
        };
        out.extend([
            Span::raw("  "),
            Span::styled(format!("{m} "), Style::default().fg(tone)),
            Span::styled(format!("#{n}"), th.text()),
            Span::styled(format!(" {words}"), th.dim()),
        ]);
    }
    let helpers = app.helpers(&t.task);
    if helpers > 0 {
        out.extend([Span::raw("  "), Span::styled(format!("{helpers} helper{}", if helpers == 1 { "" } else { "s" }), th.dim())]);
    }
    // how worn the thread is, when it isn't Fine (the GUI's Thread tab tip; `t` opens the pane)
    if let Some((line, level)) = super::thread::health_line(&t.thread_health()) {
        out.extend([Span::raw("  "), Span::styled(line, Style::default().fg(if level == "worn" { th.bad } else { th.warn }))]);
    }
    if out.is_empty() {
        return None;
    }
    // every part comes with its gap before it, a span of its own
    if out[0].content.trim().is_empty() {
        out.remove(0);
    }
    Some(Line::from(split(out, Vec::new(), w)))
}

/// The box: a surface, what you write, and under it what it goes to.
fn composer(f: &mut Frame<'_>, app: &App, r: Rect, tall: bool) {
    let th = &app.th;
    let focused = app.focus == Zone::Composer;
    let inner = usize::from(r.width.saturating_sub(4));
    let rows = app.composer.rows();
    let top = app.composer.cur.0.saturating_sub(rows - 1);
    let mut body: Vec<Vec<Span<'static>>> =
        app.composer.lines.iter().skip(top).take(rows).map(|l| vec![Span::styled(cut(l, inner), th.text())]).collect();
    if app.composer.is_empty() {
        let say = if app.fresh() {
            "What should we work on?"
        } else if app.running() {
            "Add something for when it finishes this"
        } else {
            "Reply"
        };
        body = vec![vec![Span::styled(cut(say, inner), if focused { th.dim() } else { th.faint() })]];
    }
    if tall {
        body.push(Vec::new());
    }
    body.push(split(runs_on(app), sends(app, focused), inner));
    f.render_widget(Paragraph::new(card(app, body, usize::from(r.width), th.bg2)), r);
    if focused && app.overlay.is_none() {
        let (row, col) = app.composer.cur;
        let before: String = app.composer.lines.get(row).map(|l| l.chars().take(col).collect()).unwrap_or_default();
        let x = r.x + 2 + u16::try_from(cols(&before).min(inner)).unwrap_or(0);
        let y = r.y + 1 + u16::try_from(row - top).unwrap_or(0);
        f.set_cursor_position(Position { x, y });
    }
}

/// The agent, the model, the computer and how much it may do.
fn runs_on(app: &App) -> Vec<Span<'static>> {
    let th = &app.th;
    let fresh = app.fresh();
    let session = if fresh { Value::Null } else { app.session() };
    let agent = if fresh { app.launch_agent.clone() } else { cell(&session, "/agent") };
    let name = match app.agents.iter().find(|(id, _)| *id == agent) {
        Some((_, n)) if !n.is_empty() => n.clone(),
        _ if agent.is_empty() && fresh => "Auto".to_owned(),
        _ => agent,
    };
    let mut out = vec![Span::styled(name, th.text())];
    let run: Vec<String> = [cell(&session, "/model"), cell(&session, "/effort")].into_iter().filter(|x| !x.is_empty()).collect();
    if !run.is_empty() {
        out.push(Span::styled(format!(" {}", run.join(" ")), th.dim()));
    }
    // a task from another wisp has no machine of its own: it's on the one the TUI is on (a sandbox says Sandbox)
    let machine = Some(cell(&session, "/machine"))
        .filter(|m| !m.is_empty())
        .or_else(|| app.sel.as_deref().filter(|_| !fresh).and_then(|id| app.machine_of(id)).map(|m| app.machine_name(&m)))
        .or_else(|| app.machine.as_ref().map(|m| m.1.clone()))
        .unwrap_or_else(|| "This computer".to_owned());
    out.push(Span::styled(format!("   {machine}"), th.dim()));
    let mode = app.shown_mode();
    out.push(Span::styled(format!("   {}", mode.said()), if mode == Mode::Auto { th.dim() } else { th.text() }));
    out.extend(inputs(app, Slot::StatusLeft, &cx(app)));
    out
}

/// The box's right end: what's attached, what the running turn has used, and the key that sends.
fn sends(app: &App, focused: bool) -> Vec<Span<'static>> {
    let th = &app.th;
    let mut out = inputs(app, Slot::StatusRight, &cx(app));
    let n = app.composer.attachments.len();
    if n > 0 {
        out.push(Span::styled(format!("  {n} attached"), th.text()));
    }
    if app.screen.is_none() && !app.new_task {
        let turn = app.open.as_ref().and_then(Transcript::running).unwrap_or_default();
        let (tokens, cost) = (cell(&turn, "/stats/tokens"), cell(&turn, "/stats/cost"));
        if !tokens.is_empty() {
            out.push(Span::styled(format!("  {tokens} tok"), th.faint()));
        }
        if !cost.is_empty() {
            out.push(Span::styled(format!("  ${cost}"), th.faint()));
        }
    }
    // nothing written while it runs: the box's end stops it, as the app's button does (written in, `s` is a letter)
    if app.running() && app.screen.is_none() && !app.new_task && app.composer.is_empty() {
        out.extend([Span::styled(if focused { "  /stop " } else { "  s " }, th.faint()), Span::styled("Stop", th.text())]);
    }
    let send = g(app).pick("↵", "Enter");
    let word = if focused { format!("  {send} send") } else { "  i write".to_owned() };
    out.push(Span::styled(word, th.faint()));
    out
}

/// The keys that do something where you are, the commonest first; a `/command` being typed shows how to use it.
pub fn keys(app: &App, w: usize) -> Line<'static> {
    let th = &app.th;
    let typed = app.composer.lines.join("\n");
    if app.focus == Zone::Composer
        && typed.starts_with('/')
        && let Some(u) = super::commands::usage(&app.cat, &typed)
    {
        return Line::from(Span::styled(cut(&u, w), th.dim()));
    }
    let on_task = app.sel.is_some();
    let list: Vec<(&str, &str)> = if app.goto {
        vec![("g", "then a letter: o home, t tasks, ? shows the rest")]
    } else if app.focus == Zone::Composer {
        vec![("↵", "send"), ("⌥↵", "new line"), ("@", "mention"), ("/", "command"), ("⇧⇥", "mode"), ("esc", "back")]
    } else if app.screen.as_deref() == Some(HOME) {
        let answers = app.sel.as_ref().and_then(|id| app.tasks.rows.get(id)).is_some_and(|t| !home::choices(t).is_empty());
        let mut v = vec![("j k", "move")];
        v.extend(answers.then_some(("1 2", "answer")));
        v.extend([("↵", "open"), ("n", "new"), ("e", "settle"), ("L", "for later"), ("esc", "tasks"), ("?", "keys")]);
        v
    } else if app.screen.is_some() {
        vec![("j k", "move"), ("esc", "back"), ("^K", "search"), ("?", "keys")]
    } else {
        match app.focus {
            Zone::List => vec![
                ("j k", "move"),
                ("↵", "open"),
                ("n", "new"),
                ("/", "find"),
                ("go", "home"),
                ("e", "settle"),
                ("L", "for later"),
                ("?", "keys"),
            ],
            Zone::Side => vec![("j k", "scroll"), ("p", "next pane"), ("d", "close"), ("esc", "the task"), ("?", "keys")],
            _ if !on_task => vec![("n", "new"), ("^K", "search"), ("esc", "tasks"), ("?", "keys")],
            _ => vec![
                ("esc", "tasks"),
                ("i", "write"),
                ("j k", "steps"),
                ("d", "changes"),
                ("t", "thread"),
                ("^K", "search"),
                ("e", "settle"),
                ("?", "keys"),
            ],
        }
    };
    let mut right = Vec::new();
    if !app.online {
        right.push(Span::styled("○ offline", Style::default().fg(th.bad)));
    }
    // whole hints only: one that doesn't fit goes, the last (`?`) stays
    let mut list = list;
    // in plain letters first: `Alt-Enter` is longer than its glyph
    if app.ascii {
        for (k, _) in &mut list {
            *k = match *k {
                "↵" => "Enter",
                "⌥↵" => "Alt-Enter",
                "⇧⇥" => "Shift-Tab",
                k => k,
            };
        }
    }
    let len = |l: &[(&str, &str)]| l.iter().map(|(k, t)| k.chars().count() + t.chars().count() + 4).sum::<usize>();
    let room = w.saturating_sub(right.iter().map(Span::width).sum::<usize>());
    while list.len() > 1 && len(&list) > room + 2 {
        list.remove(list.len() - 2);
    }
    Line::from(split(hints(th, &list), right, w))
}

/// The open task's row: its topic's, or the list's until that comes.
impl App {
    pub fn session(&self) -> Value {
        let own = self.open.as_ref().map(Transcript::session).filter(|v| !v.is_null());
        let row = || self.sel.as_ref().and_then(|id| self.tasks.rows.get(id)).cloned().unwrap_or_default();
        let mut v = own.unwrap_or_else(row);
        // the list's row carries what the task's topic may not: its pull request, its changes
        if let (Some(o), Some(r)) = (v.as_object_mut(), self.sel.as_ref().and_then(|id| self.tasks.rows.get(id))) {
            for k in ["pr", "changed", "agent", "cwd", "title"] {
                if !o.contains_key(k)
                    && let Some(x) = r.get(k)
                {
                    o.insert(k.to_owned(), x.clone());
                }
            }
        }
        v
    }

    /// How many helpers work for this task now.
    pub fn helpers(&self, id: &str) -> usize {
        self.tasks
            .rows
            .values()
            .filter(|t| s(t, "parentId") == id && !is_side(t) && matches!(s(t, "state"), "running" | "starting" | "queued"))
            .count()
    }
}
