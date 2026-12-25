//! Home (ADR-0233), the app's: how many tasks need you, each question on a card you answer by number without opening
//! the task, then what works, what waits and what finished. `go` opens it, and the TUI starts on it.

use std::collections::BTreeMap;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use serde_json::Value;

use super::app::App;
use super::draw::{ago, band, card, cut, g, split, wrap};
use super::model::{Ask, Section, is_side, s, updated};
use super::sections::{later, truthy};

/// How many of the finished ones Home shows: the newest, the rest are in the sidebar.
const FINISHED: usize = 12;
/// How many lines of a question a card shows.
const QUESTION: usize = 5;

/// It ended without doing what was asked: signed out, at a limit, turned down, blocked or failed.
pub fn stuck(t: &Value) -> bool {
    !matches!(s(t, "state"), "running" | "done") && (matches!(s(t, "status"), "blocked" | "failed" | "held") || cut_off(t))
}

/// Cut off with its wisp, not by you.
fn cut_off(t: &Value) -> bool {
    truthy(t, "stopped") && s(t, "preview").starts_with("wisp restarted")
}

/// How a pull request stands, in the words of the app's line over the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stand {
    Bad,
    Runs,
    Open,
    Ready,
    Over,
}

/// A task's pull request: its number, how it stands, and that in words.
pub fn pr(t: &Value) -> Option<(i64, Stand, String)> {
    stands(t.get("pr")?)
}

fn stands(p: &Value) -> Option<(i64, Stand, String)> {
    let number = p.get("number").and_then(Value::as_i64).filter(|n| *n > 0)?;
    let c = |k: &str| p.pointer(&format!("/checks/{k}")).and_then(Value::as_i64).unwrap_or(0);
    let yes = |k: &str| p.get(k) == Some(&Value::Bool(true));
    let (stand, words) = match s(p, "state") {
        "MERGED" => (Stand::Over, "merged".to_owned()),
        "CLOSED" => (Stand::Over, "closed".to_owned()),
        _ if yes("conflict") => (Stand::Bad, "has conflicts".to_owned()),
        _ if c("fail") == 1 => (Stand::Bad, "a check failed".to_owned()),
        _ if c("fail") > 1 => (Stand::Bad, format!("{} checks failed", c("fail"))),
        _ if c("pending") > 0 => (Stand::Runs, format!("checks are running, {} of {} passed", c("pass"), c("pass") + c("pending"))),
        _ if yes("draft") => (Stand::Open, "is a draft".to_owned()),
        _ => match s(p, "review") {
            "CHANGES_REQUESTED" => (Stand::Bad, "changes asked for".to_owned()),
            "REVIEW_REQUIRED" => (Stand::Open, "waits for a review".to_owned()),
            _ => (Stand::Ready, "is ready to merge".to_owned()),
        },
    };
    Some((number, stand, words))
}

/// Finished, with nothing in the way of its open pull requests: it waits for you, as a question does. All of them (its
/// branch's, its other repos', the attached ones), since `ship.merge` merges them all: one that isn't ready holds back
/// the rest.
pub fn to_merge(t: &Value) -> Option<Vec<i64>> {
    if s(t, "state") != "review" {
        return None;
    }
    let more = |k: &str| t.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.get("pr"));
    let mut seen: Vec<&str> = Vec::new();
    let mut all = Vec::new();
    for p in t.get("pr").into_iter().chain(more("also")).chain(more("prs")) {
        let url = s(p, "url");
        if !url.is_empty() && seen.contains(&url) {
            continue;
        }
        seen.push(url);
        match stands(p) {
            Some((n, Stand::Ready, _)) => all.push(n),
            Some((_, Stand::Over, _)) | None => {}
            Some(_) => return None,
        }
    }
    (!all.is_empty()).then_some(all)
}

/// `#213`, `#213 and #214`, `#213, #214 and #9`.
pub fn numbers(all: &[i64]) -> String {
    let all: Vec<String> = all.iter().map(|n| format!("#{n}")).collect();
    match all.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => all.concat(),
    }
}

/// The question a list row carries, with its choices.
pub fn ask(t: &Value) -> Option<Ask> {
    let a = t.pointer("/ext/wisp.runtime/ask").filter(|a| a.is_object())?;
    let options = a.get("options").and_then(Value::as_array).into_iter().flatten();
    let options = options.map(|o| o.as_str().map_or_else(|| s(o, "label").to_owned(), str::to_owned)).filter(|o| !o.is_empty());
    Some(Ask { id: s(a, "id").to_owned(), question: s(a, "question").to_owned(), options: options.collect() })
}

/// The tasks Home lists, a part at a time, in the order they're drawn.
#[derive(Debug, Default)]
pub struct Parts {
    pub needs: Vec<String>,
    pub working: Vec<String>,
    pub waiting: Vec<String>,
    pub finished: Vec<String>,
    /// finished ones past the newest [`FINISHED`]
    pub more: usize,
}

impl Parts {
    /// What j and k move between.
    pub fn order(&self) -> Vec<String> {
        [&self.needs, &self.working, &self.waiting, &self.finished].into_iter().flatten().cloned().collect()
    }
}

fn wants_you(sec: Section, t: &Value) -> bool {
    let stopped = truthy(t, "stopped") && !cut_off(t);
    match sec {
        Section::Later | Section::Done | Section::Archived => false,
        _ if to_merge(t).is_some() => true,
        Section::NeedsYou if s(t, "state") == "review" => stuck(t) && !stopped,
        Section::NeedsYou => !stopped,
        _ => false,
    }
}

/// The section a row's own state puts it in: a pinned task still asks, works or waits.
fn section(sec: Section, t: &Value) -> Section {
    if sec != Section::Pinned {
        return sec;
    }
    let mut t = t.clone();
    if let Some(o) = t.as_object_mut() {
        o.remove("pinned");
    }
    Section::of(&t)
}

pub fn parts(app: &App) -> Parts {
    let mut p = Parts::default();
    for (sec, id, t) in app.tasks.ordered(app.project.as_deref()) {
        let sec = section(sec, t);
        let to = match sec {
            _ if wants_you(sec, t) => &mut p.needs,
            Section::Working => &mut p.working,
            Section::Scheduled => &mut p.waiting,
            Section::NeedsYou => &mut p.finished,
            _ => continue,
        };
        to.push(id.clone());
    }
    p.finished.sort_by_key(|id| std::cmp::Reverse(app.tasks.rows.get(id).map_or(0, updated)));
    p.more = p.finished.len().saturating_sub(FINISHED);
    p.finished.truncate(FINISHED);
    p
}

/// How many ask, failed or are ready to merge: what [`parts`] puts first, counted on every frame, so without its sort.
pub fn needs(app: &App) -> usize {
    let mine = |t: &Value| app.project.as_deref().is_none_or(|p| app.tasks.project_of(t).is_some_and(|x| x.id == p));
    let rows = app.tasks.rows.values().filter(|t| matches!(s(t, "state"), "waiting" | "asking" | "review" | "error"));
    rows.filter(|t| !truthy(t, "parentId") && !truthy(t, "parent_id") && wants_you(section(Section::of(t), t), t) && mine(t)).count()
}

/// "Three tasks need you".
pub fn sentence(n: usize) -> String {
    const WORDS: [&str; 10] = ["", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
    match n {
        0 => "What should get done?".to_owned(),
        1 => "One task needs you".to_owned(),
        n => format!("{} tasks need you", WORDS.get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())),
    }
}

fn first_line(t: &str) -> String {
    t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_owned()
}

/// What a task that needs you wants, in a sentence.
fn question(t: &Value) -> String {
    if let Some(a) = ask(t).filter(|a| !a.question.trim().is_empty()) {
        // all of it: what it asks is often in its last line
        return a.question.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    }
    if let Some(all) = to_merge(t) {
        return format!("{} {} ready to merge", numbers(&all), if all.len() == 1 { "is" } else { "are" });
    }
    if let Some((n, Stand::Bad, words)) = pr(t) {
        return format!("#{n} {words}");
    }
    [s(t, "question"), s(t, "preview")]
        .into_iter()
        .map(first_line)
        .find(|x| !x.is_empty())
        .unwrap_or_else(|| "It stopped with an error.".to_owned())
}

/// The answers a card offers: the question's own, or what to do with a pull request.
pub fn choices(t: &Value) -> Vec<String> {
    match ask(t) {
        Some(a) => a.options.into_iter().take(9).collect(),
        None if to_merge(t).is_some() => vec!["Merge".to_owned(), "Look first".to_owned()],
        None => Vec::new(),
    }
}

/// What a waiting one waits for.
fn waits(app: &App, t: &Value) -> String {
    let next = later(t).iter().filter_map(|x| x.get("at").and_then(Value::as_i64)).min();
    match (pr(t), next) {
        (_, Some(at)) if at <= app.now => "Carries on in a moment".to_owned(),
        (_, Some(at)) => format!("Carries on in {}", ago(at, app.now)),
        (Some((n, _, words)), None) => format!("#{n} {words}"),
        _ => first_line(s(t, "preview")),
    }
}

fn doing(helpers: &BTreeMap<&str, usize>, id: &str, t: &Value) -> String {
    let live = first_line(s(t, "live"));
    let live = if live.is_empty() { "Starting".to_owned() } else { live };
    match helpers.get(id).copied().unwrap_or(0) {
        0 => live,
        1 => format!("{live}, one helper"),
        n => format!("{live}, {n} helpers"),
    }
}

/// Before the first task: where to begin, and what else can be set up, each with its keys.
fn tips(th: &wisp_tui_api::Theme) -> Vec<Line<'static>> {
    [
        ("n", "starts a task, and Ctrl-A there picks its agent"),
        ("g m", "your computers: tasks can run on any of them"),
        ("g ,", "settings: how wisp and your agents work"),
        ("?", "every key"),
    ]
    .into_iter()
    .map(|(k, says)| Line::from(vec![Span::styled(format!("  {k:<6}"), th.strong()), Span::styled(says, th.dim())]))
    .collect()
}

/// Home's lines at `w` columns, each with the task it belongs to.
fn lines(app: &App, w: usize) -> Vec<(Line<'static>, Option<String>)> {
    let th = &app.th;
    let p = parts(app);
    let count = |n: usize, word: &str| (n > 0).then(|| format!("{n} {word}"));
    let sub = [count(p.working.len(), "working"), count(p.waiting.len(), "waiting"), count(p.finished.len() + p.more, "finished")];
    let mut out: Vec<(Line<'static>, Option<String>)> = vec![
        (Line::from(Span::styled(sentence(p.needs.len()), th.strong())), None),
        (Line::from(Span::styled(sub.into_iter().flatten().collect::<Vec<_>>().join(", "), th.dim())), None),
        (Line::from(""), None),
    ];
    if app.tasks.rows.is_empty() {
        out.extend(tips(th).into_iter().map(|l| (l, None)));
    }
    for id in &p.needs {
        out.extend(asks(app, id, w).into_iter().map(|l| (l, Some(id.clone()))));
    }
    // counted once: a list of thousands isn't gone through for every working task
    let mut helpers: BTreeMap<&str, usize> = BTreeMap::new();
    for t in app.tasks.rows.values().filter(|t| !is_side(t) && matches!(s(t, "state"), "running" | "starting" | "queued")) {
        *helpers.entry(s(t, "parentId")).or_default() += 1;
    }
    let part = |title: &str, ids: &[String], say: &dyn Fn(&str, &Value) -> String, out: &mut Vec<_>| {
        if ids.is_empty() {
            return;
        }
        out.push((Line::from(""), None));
        out.push((Line::from(super::rail::heading(th, title)), None));
        for id in ids {
            let null = Value::Null;
            let t = app.tasks.rows.get(id).unwrap_or(&null);
            out.extend(two(app, id, t, &say(id, t), w).into_iter().map(|l| (l, Some(id.clone()))));
        }
    };
    part("Working", &p.working, &|id, t| doing(&helpers, id, t), &mut out);
    part("Waiting", &p.waiting, &|_, t| waits(app, t), &mut out);
    part("Finished", &p.finished, &|_, t| first_line(s(t, "preview")), &mut out);
    if p.more > 0 {
        out.push((Line::from(Span::styled(format!("  {} more in the sidebar", p.more), th.faint())), None));
    }
    out
}

/// Where a task runs and how long ago it said something.
fn when(app: &App, id: &str, t: &Value) -> String {
    let machine = if app.all { app.tasks.on.get(id).map(|m| app.machine_name(m)).unwrap_or_default() } else { String::new() };
    [machine, ago(app.now, updated(t))].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("  ")
}

/// A card: the question, whose it is, and its answers by number.
fn asks(app: &App, id: &str, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let gl = g(app);
    let null = Value::Null;
    let t = app.tasks.rows.get(id).unwrap_or(&null);
    let on = app.sel.as_deref() == Some(id);
    let bg = if on { th.sel } else { th.bg2 };
    let inner = w.saturating_sub(4);
    let (m, tone) = super::rail::mark(&gl, th, t);
    let merging = app.merging.contains(id);
    let say = if merging { "Merging".to_owned() } else { question(t) };
    let mut said: Vec<Line<'static>> = say.lines().flat_map(|l| wrap(Line::from(Span::styled(l.to_owned(), th.strong())), inner)).collect();
    if said.len() > QUESTION {
        // the rest is on the task: said, so nobody answers half a question without knowing
        said.truncate(QUESTION - 1);
        said.push(Line::from(Span::styled(format!("{} the rest is on the task", g(app).more()), th.dim())));
    }
    let mut body: Vec<Vec<Span<'static>>> = said.into_iter().map(|l| l.spans).collect();
    body.push(split(
        vec![Span::styled(format!("{m} "), Style::default().fg(tone)), Span::styled(super::rail::title(app, id), th.dim())],
        vec![Span::styled(when(app, id, t), th.dim())],
        inner,
    ));
    let picks = if merging { Vec::new() } else { choices(t) };
    if !picks.is_empty() {
        body.push(Vec::new());
        body.extend(buttons(app, &picks, inner, on));
    }
    let mut out = card(app, body, w, bg);
    if let Some(bar) = super::draw::chosen(app).filter(|_| on) {
        let last = out.len() - 1;
        for sp in out[1..last].iter_mut().filter_map(|l| l.spans.first_mut()) {
            sp.content = format!("{bar} ").into();
        }
    }
    out
}

/// The answers as buttons, the first the one you'd take; only the cursor's card answers to the numbers, so only it
/// has them lit. As many lines as they need.
fn buttons(app: &App, picks: &[String], w: usize, on: bool) -> Vec<Vec<Span<'static>>> {
    let th = &app.th;
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut used = 0;
    for (i, o) in picks.iter().enumerate() {
        let text = format!(" {} {} ", i + 1, cut(o, w.saturating_sub(5)));
        let n = super::draw::cols(&text) + 1;
        if used + n > w && used > 0 {
            rows.push(Vec::new());
            used = 0;
        }
        used += n;
        let st = if on && i == 0 {
            Style::default().bg(th.accent).fg(th.on_accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().bg(if on { th.line2 } else { th.sel }).fg(th.ink)
        };
        if let Some(r) = rows.last_mut() {
            r.extend([Span::styled(text, st), Span::raw(" ")]);
        }
    }
    rows
}

/// A working, waiting or finished task: its title, then what there is to say about it.
fn two(app: &App, id: &str, t: &Value, say: &str, w: usize) -> Vec<Line<'static>> {
    let th = &app.th;
    let on = app.sel.as_deref() == Some(id);
    let bar = super::draw::chosen(app).filter(|_| on);
    let room = w - usize::from(bar.is_some()).min(w);
    let (m, tone) = super::rail::mark(&g(app), th, t);
    let unread = t.get("unread").and_then(Value::as_bool) == Some(true);
    let name = if unread || on || s(t, "state") == "running" { th.strong() } else { th.text() };
    let first = split(
        vec![Span::styled(format!("{m} "), Style::default().fg(tone)), Span::styled(super::rail::title(app, id), name)],
        vec![Span::styled(when(app, id, t), if on { th.dim() } else { th.faint() })],
        room,
    );
    let mut rows = vec![first];
    if !say.is_empty() {
        rows.push(vec![Span::styled(format!("  {}", cut(say, room.saturating_sub(3))), th.dim())]);
    }
    let picked = |r: Vec<Span<'static>>| band(bar.map(Span::raw).into_iter().chain(r).collect(), w, th.sel);
    rows.into_iter().map(|r| if on { picked(r) } else { Line::from(r) }).collect()
}

/// Home, the cursor's task in sight. → screen row → task.
pub fn draw(f: &mut Frame<'_>, app: &App, r: Rect) -> BTreeMap<u16, String> {
    let all = lines(app, usize::from(r.width));
    let h = usize::from(r.height);
    // the first task in view keeps the sentence over it
    let first = all.iter().position(|x| x.1.is_some());
    let cur = app.sel.as_ref();
    let end = all.iter().rposition(|(_, id)| id.is_some() && id.as_ref() == cur).map_or(0, |i| i + 1);
    let start = if all.get(first.unwrap_or(0)).is_some_and(|x| x.1.as_ref() == cur) { 0 } else { end.saturating_sub(h) };
    let mut map = BTreeMap::new();
    let mut shown = Vec::new();
    for (i, (l, id)) in all.into_iter().skip(start).take(h).enumerate() {
        if let Some(id) = id {
            map.insert(r.y + u16::try_from(i).unwrap_or(0), id);
        }
        shown.push(l);
    }
    f.render_widget(Paragraph::new(shown), r);
    map
}
