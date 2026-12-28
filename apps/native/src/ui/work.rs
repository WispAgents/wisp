//! What stands around a task's conversation: the goal over it, the helpers under it, and over the prompt box what the
//! agent is doing and where the pull request stands.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::{Look, ago, button, dot, ic, key_hint};
use crate::icons;
use crate::link::For;
use crate::panel::{Item, Keep, Stand, Tab, ship_items};
use crate::state::{App, Page, Pop};
use crate::theme;

/// What a goal's check says, in a word a person would use.
fn round_mark(v: &str, l: &Look) -> El {
    match v {
        "met" => ic(&icons::CHECK, 16.0, l.t.fin),
        "" => super::at_work(13.0, l),
        _ => ic(&icons::X, 16.0, l.t.bad),
    }
}

/// The task's goal, unless it has none.
fn aim(t: &Value) -> Option<&Value> {
    t.get("goal").filter(|g| g.is_object() && !s(g, "text").is_empty())
}

/// It works until its goal holds, and that isn't yet.
#[must_use]
pub fn aims(t: &Value) -> bool {
    aim(t).is_some_and(|g| !matches!(s(g, "status"), "met" | "handed"))
}

/// How the goal stands, in a word or two. Empty: it's being worked on, and nothing has judged it yet.
fn aimed(g: &Value) -> String {
    let round = g.get("round").and_then(Value::as_i64).unwrap_or(0);
    let status = s(g, "status");
    let said = match status {
        "met" => "it holds".to_owned(),
        "paused" if g.get("held").is_some_and(|h| !h.is_null() && *h != Value::Bool(false)) => "waiting for your plan".to_owned(),
        "paused" => "paused".to_owned(),
        "impossible" => "it can't be done".to_owned(),
        "handed" => "another run carries it on".to_owned(),
        // rounds or a plan that ran out, or a check that gave no verdict
        "out" => "it stopped trying".to_owned(),
        "checking" => "checking".to_owned(),
        _ if round > 0 => format!("round {round}"),
        _ => String::new(),
    };
    match far(g).filter(|_| status != "met") {
        Some(p) if said.is_empty() => format!("{p}%"),
        Some(p) => format!("{said}, {p}%"),
        None => said,
    }
}

const GOAL: &str = "goal";

fn goal_mark(g: &Value, l: &Look) -> El {
    match s(g, "status") {
        "met" => ic(&icons::CHECK, 16.0, l.t.fin),
        "out" | "impossible" => ic(&icons::GOAL, 16.0, l.t.ask),
        "checking" => super::at_work(12.0, l),
        _ => ic(&icons::GOAL, 16.0, l.t.mut_),
    }
}

/// The goal in one word over the box, in sight wherever you've scrolled to: a press opens it.
pub fn goal_chip(app: &App, t: &Value, named: bool, words: bool, l: &Look) -> Option<El> {
    if told(app, l) {
        return None;
    }
    let g = aim(t)?;
    let mark = goal_mark(g, l);
    let open = app.pop == Some(Pop::Aim);
    // what needs you or is over is said even where there's little room
    let over = matches!(s(g, "status"), "met" | "out" | "impossible" | "paused");
    let says = if named && (words || over) { aimed(g) } else { String::new() };
    Some(
        chip("goal-chip", mark, "Goal", if named { "Goal" } else { "" }, says, Some(open), l)
            .help(s(g, "text").chars().take(200).collect::<String>())
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Aim, tx)),
    )
}

/// The goal, opened over its word: all of it, who judges it and what they said, and what to do with it.
pub fn goal_list(app: &App, id: &str, l: &Look) -> El {
    let Some(g) = app.task(id).and_then(aim) else { return el() };
    // its own scroll: a goal of a page leaves the conversation its room
    let list =
        col().key("goal").w_full().min_h(0.0).shrink().max_h((l.height * 0.5).max(180.0)).px(8.0).scroll(rune::ScrollSpec::default());
    col().w_full().child(headed("Goal", aimed(g), l)).child(list.child(goal_open(app, id, g, l)))
}

/// The name of an opened list, and how what's in it stands.
fn headed(name: &str, says: String, l: &Look) -> El {
    row()
        .w_full()
        .px(16.0)
        .pt(12.0)
        .pb(4.0)
        .gap(8.0)
        .center_y()
        .child(text(name.to_owned()).font(theme::small_b()).color(l.t.ink).nowrap().shrink_by(0.0))
        .child(text(says).font(theme::small()).color(l.t.mut_).truncate().shrink().min_w(0.0))
}

/// The goal in the Activity panel: how it stands and its first lines; a press opens it all, there.
pub fn goal_part(app: &App, id: &str, t: &Value, l: &Look) -> Option<El> {
    let g = aim(t)?;
    let key = (GOAL.to_owned(), 0);
    let open = app.opened.contains(&key);
    let head = row()
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .center_y()
        .child(text("Goal").font(theme::small_b()).color(l.t.mut_).grow(1.0))
        .child(text(aimed(g)).font(theme::small()).color(l.t.mut_).nowrap())
        .child(goal_mark(g, l));
    let c = col().key("act-goal").w_full().child(head);
    if open {
        let less = super::desk::act("goal-less", "Show less", l).mx(-8.0).on_press(move |s: &mut App| s.toggle_open(&key));
        return Some(c.child(goal_open(app, id, g, l).px(0.0)).child(less));
    }
    let words = s(g, "text").split_whitespace().collect::<Vec<_>>().join(" ");
    Some(
        c.child(
            el().key("act-goal-words")
                .role("button")
                .label("Open the goal")
                .expanded(false)
                .focusable(true)
                .px(8.0)
                .py(4.0)
                .mx(-8.0)
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.up)
                .child(text(words).font(theme::row()).color(l.t.ink).wrap().max_lines(3).w_full())
                .on_press(move |s: &mut App| s.toggle_open(&key)),
        ),
    )
}

/// Activity says the goal, the helpers and the pull request right beside: once is enough.
pub fn told(app: &App, l: &Look) -> bool {
    !l.phone && app.panel.activity
}

/// Who helps, a line each, for the Activity panel.
pub fn helper_rows(app: &App, id: &str, l: &Look) -> Vec<El> {
    kids(app, id).into_iter().map(|(k, t)| task_row(k, t, l)).collect()
}

/// The task's side discussions, a line each, for the Activity panel.
pub fn side_rows(app: &App, id: &str, l: &Look) -> Vec<El> {
    app.sides_of(id).into_iter().map(|(k, t)| task_row(k, t, l)).collect()
}

/// The task that handed this one its work, or that it talks about, while it's still there.
pub fn caller_row(app: &App, t: &Value, l: &Look) -> Option<El> {
    let lead = [s(t, "parentId"), s(t, "calledFrom")].into_iter().find(|l| !l.is_empty()).unwrap_or_default();
    app.task(lead).map(|t| task_row(lead, t, l))
}

/// The task this one was forked from: a press opens it. Deleted since, its name still says which it was.
pub fn fork_row(app: &App, t: &Value, l: &Look) -> Option<El> {
    let f = t.get("forkedFrom")?;
    let id = s(f, "id");
    if let Some(of) = app.task(id) {
        return Some(task_row(id, of, l));
    }
    let name = s(f, "title");
    let name = if name.is_empty() { "A deleted task" } else { name };
    let name = text(name.to_owned()).font(theme::row()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0);
    Some(row().key("act-fork-gone").w_full().h(if l.finger { 44.0 } else { 32.0 }).center_y().child(name))
}

fn task_row(k: &str, t: &Value, l: &Look) -> El {
    let end = text(ago(wisp_view::model::updated(t))).font(theme::small()).color(l.t.mut_).shrink_by(0.0);
    let name = text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0);
    way_in(k, t, l).h(if l.finger { 44.0 } else { 32.0 }).px(8.0).mx(-8.0).child(name).child(end).help(says(t))
}

/// How far along the last check said it is.
fn far(g: &Value) -> Option<i64> {
    let told = g.pointer("/last/progress").or_else(|| g.get("progress")).and_then(Value::as_i64);
    told.or_else(|| g.get("checks")?.as_array()?.iter().rev().find_map(|c| c.get("progress").and_then(Value::as_i64)))
}

/// A line that opens what its judge did.
fn reads(line: El, id: &str, run: &str, l: &Look) -> El {
    let to = (id.to_owned(), run.to_owned());
    line.role("button").focusable(true).radius(theme::round(8.0)).hover_fill(l.t.hov).help("What it did").on_press(move |s: &mut App| {
        s.check = Some(to.clone());
        s.card = Some(super::Card::Check);
    })
}

/// The run of this judge in this round, while it's at it.
fn judging(app: &App, id: &str, round: i64, i: usize) -> Option<String> {
    let o = app.open_of(id)?;
    let mut all: Vec<&Value> = o.of("goal_run").filter(|r| r.get("round").and_then(Value::as_i64) == Some(round)).collect();
    all.sort_by_key(|r| s(r, "id"));
    all.get(i).map(|r| s(r, "id").to_owned())
}

fn goal_open(app: &App, id: &str, g: &Value, l: &Look) -> El {
    let line = |k: String, mark: El, head: String, rest: String| {
        row()
            .key(k)
            .w_full()
            .gap(12.0)
            .items_start()
            .py(4.0)
            .child(el().size(16.0, 20.0).center().child(mark))
            .child(text(head).font(theme::row_b()).color(l.t.ink).shrink_by(0.0))
            .child(text(rest).font(theme::row()).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
    };
    let list = |k: &str| g.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut c = col().key("goal-open").w_full().px(8.0).pb(8.0).child(
        text(s(g, "text").trim().to_owned()).key("goal-words").font(theme::body()).color(l.t.ink).wrap().w_full().selectable(true).pb(8.0),
    );
    for (i, x) in list("checks").iter().enumerate() {
        let n = x.get("round").and_then(Value::as_i64).unwrap_or(0);
        let one = line(format!("round-{i}"), round_mark(s(x, "verdict"), l), format!("Round {n}"), app.plainly(s(x, "why")));
        let votes = x.get("votes").and_then(Value::as_array).into_iter().flatten();
        let run = std::iter::once(x).chain(votes).map(|v| s(v, "run")).find(|r| !r.is_empty());
        c = c.child(match run {
            Some(r) => reads(one, id, r, l),
            None => one,
        });
    }
    let round = g.get("round").and_then(Value::as_i64).unwrap_or(0);
    let votes = g.pointer("/last/votes").and_then(Value::as_array).cloned().unwrap_or_default();
    let judges = list("judges");
    // one judge's word is its round's, said above already
    let told = judges.len() == 1 && !list("checks").is_empty() && s(g, "status") != "checking";
    for (i, j) in judges.iter().enumerate().filter(|_| !told) {
        let (agent, model) = app.named(s(j, "agent"), s(j, "model"));
        let name = if s(j, "crew").is_empty() { if model.is_empty() { agent } else { model } } else { s(j, "name").to_owned() };
        let vote = votes.get(i);
        let logo = crate::logos::of(s(j, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
        // the check under way, else the last one
        let run = vote.map(|v| s(v, "run")).filter(|r| !r.is_empty()).map(str::to_owned).or_else(|| judging(app, id, round, i));
        let one = line(
            format!("judge-{i}"),
            ic(logo.0, 16.0, logo.1),
            name,
            vote.map_or_else(|| "judges it when a round ends".to_owned(), |v| app.plainly(s(v, "why"))),
        );
        c = c.child(match run {
            Some(r) => reads(one, id, &r, l),
            None => one,
        });
    }
    let act = |k: &'static str, name: &str, cmd: &'static str| {
        let id = id.to_owned();
        button(k, name, false, l).on_press(move |s: &mut App| s.on(&id).cmd(cmd, json!({ "id": id }), For::Other))
    };
    let mut r = row().w_full().flex_wrap().mt(8.0).gap(8.0);
    match s(g, "status") {
        "met" | "handed" => {}
        "paused" | "out" | "impossible" => r = r.child(act("goal-on", "Carry on", "goal.resume")),
        _ => {
            if s(g, "status") != "checking" && app.open_of(id).is_some_and(|o| o.running().is_none()) {
                r = r.child(act("goal-check", "Check it now", "goal.check"));
            }
            r = r.child(act("goal-pause", "Pause", "goal.pause"));
        }
    }
    let was = g.clone();
    r = r.child(button("goal-edit", "Change it", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.edit_goal(&was, tx)));
    c.child(r.child(act("goal-drop", "Drop the goal", "goal.drop")))
}

/// The tasks this one handed parts of its work to, but for the steps of a run: it shows its own. Who needs you is first,
/// then who works, then the rest; the newest first in each.
fn kids<'a>(app: &'a App, id: &str) -> Vec<(&'a String, &'a Value)> {
    let all = app.kids.get(id).into_iter().flatten().filter_map(|k| Some((k, app.task(k)?)));
    let mut all: Vec<_> = all.filter(|(_, t)| !super::runs::is_step(t)).collect();
    all.sort_by_key(|(_, t)| turn(t));
    all
}

/// A helper's place among them. One that works stays where it is while its times move; one that ended goes by when.
fn turn(t: &Value) -> (usize, std::cmp::Reverse<i64>) {
    use wisp_view::model::{created, updated};
    match stands(t) {
        at @ (ASKS | 1) => (at, std::cmp::Reverse(created(t))),
        _ => (2, std::cmp::Reverse(updated(t))),
    }
}

/// Whoever helps and needs you stands over the prompt box by itself; the rest are in the list.
pub fn helpers(app: &App, id: &str, l: &Look) -> Option<El> {
    // a side discussion that asks is said here too: nothing else is on screen when the panel is closed
    let looking = app.in_sight(crate::panel::Tab::Side);
    let sides = app.sides_of(id).into_iter().filter(|_| !looking);
    let list: Vec<El> =
        kids(app, id).into_iter().chain(sides).filter(|(_, t)| stands(t) == ASKS).map(|(k, t)| helper_line(k, t, l)).collect();
    (!list.is_empty() && app.pop != Some(Pop::Helpers))
        .then(|| col().key("helpers").w_full().max_h(LINE * 3.5).pb(4.0).scroll(rune::ScrollSpec::default()).children(list))
}

/// Everyone who helps, opened over their word.
pub fn helpers_list(app: &App, id: &str, l: &Look) -> El {
    let kids = kids(app, id);
    let rows = kids.iter().map(|(k, t)| helper_line(k, t, l)).collect();
    let says = tally(kids.iter().map(|(_, t)| stands(t)));
    col().w_full().child(headed(&crate::member::count(kids.len(), "helper"), says, l)).child(super::picker::lines(rows))
}

/// One quiet word over the box, to press: a mark, what it is, and how it stands when there's room to say it.
/// A mark, its name (`shown` is what the line has room for of it) and how it stands.
fn chip(key: &str, mark: El, name: &str, shown: &str, says: String, open: Option<bool>, l: &Look) -> El {
    let r = row()
        .key(key.to_owned())
        .role("button")
        .label(if says.is_empty() { name.to_owned() } else { format!("{name}, {says}") })
        .focusable(true)
        .h(l.tall(28.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .shrink()
        .child(el().size(16.0, 16.0).center().shrink_by(0.0).child(mark))
        .children((!shown.is_empty()).then(|| text(shown.to_owned()).font(theme::row()).color(l.t.ink).nowrap().shrink_by(0.0)))
        .children((!says.is_empty()).then(|| text(says).font(theme::row()).color(l.t.mut_).truncate().shrink().min_w(0.0)));
    match open {
        Some(true) => r.expanded(true).fill(l.t.hov),
        Some(false) => r.expanded(false),
        None => r,
    }
}

/// The helpers in one word, beside the computer the task is on.
pub fn helpers_chip(app: &App, id: &str, named: bool, words: bool, l: &Look) -> Option<El> {
    if told(app, l) {
        return None;
    }
    let kids = kids(app, id);
    let worst = kids.iter().map(|(_, t)| stands(t)).min()?;
    let mark = match worst {
        ASKS => super::mark(l.t.ask),
        1 => super::at_work(12.0, l),
        2 => ic(&icons::X, 14.0, l.t.bad),
        _ => ic(&icons::CREW, 16.0, l.t.mut_),
    };
    let name = if kids.len() == 1 { "1 helper".to_owned() } else { format!("{} helpers", kids.len()) };
    let all_done = kids.iter().all(|(_, t)| stands(t) == 4);
    let says = if words && !all_done { tally(kids.iter().map(|(_, t)| stands(t))) } else { String::new() };
    let open = app.pop == Some(Pop::Helpers);
    let few = kids.len().to_string();
    Some(
        chip("helpers-all", mark, &name, if named { &name } else { &few }, says, Some(open), l)
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Helpers, tx)),
    )
}

const LINE: f32 = 32.0;
const ASKS: usize = 0;

/// Where a helper stands, as an index into the words that count them.
fn stands(t: &Value) -> usize {
    match s(t, "state") {
        "waiting" | "asking" => ASKS,
        "running" | "starting" | "queued" => 1,
        _ if super::home::halted_by_you(t) => 3,
        "error" => 2,
        "review" if s(t, "status") == "failed" => 2,
        _ => 4,
    }
}

/// A helper's mark. One cut off with its wisp is its lead's to pick up: it stopped, it doesn't ask you.
fn its_mark(t: &Value, l: &Look) -> El {
    if super::home::cut(t) { super::halted(l) } else { dot(t, l) }
}

/// "2 working, 1 failed, 9 finished": what there is none of isn't said.
fn tally(of: impl Iterator<Item = usize>) -> String {
    let mut n = [0_usize; 5];
    of.for_each(|i| n[i] += 1);
    let words = [if n[ASKS] == 1 { "needs you" } else { "need you" }, "working", "failed", "stopped", "finished"];
    n.iter().zip(words).filter(|(n, _)| **n > 0).map(|(n, w)| format!("{n} {w}")).collect::<Vec<_>>().join(", ")
}

/// What it's doing, else what came of it.
fn says(t: &Value) -> String {
    let live = s(t, "state") == "running" && !s(t, "live").is_empty();
    super::home::first_line(if live { s(t, "live") } else { s(t, "preview") })
}

/// A helper as something to press: its own page, beside this one, or its menu.
fn way_in(k: &str, t: &Value, l: &Look) -> El {
    let (go, menu, side) = (k.to_owned(), k.to_owned(), wisp_view::model::is_side(t));
    row()
        .key(format!("helper-{k}"))
        .role("button")
        .label(s(t, "title").to_owned())
        .focusable(true)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .hover_group()
        .child(el().size(16.0, 16.0).center().shrink_by(0.0).child(its_mark(t, l)))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.open_task_menu(&menu, at, tx))
        .on_press(move |s: &mut App| if side { s.open_beside(&go) } else { s.go(Page::Task(go.clone())) })
}

fn beside(k: &str, l: &Look) -> Option<El> {
    let next = k.to_owned();
    (!l.phone).then(|| {
        let b = super::icon_button("beside", &icons::SIDE, "Open it beside this one", l).size(l.tall(28.0), l.tall(28.0));
        b.group_opacity(l.kept(), 1.0).on_press(move |s: &mut App| {
            s.pop = None;
            s.open_beside(&next);
        })
    })
}

/// One of many: a single line, its name first and what it says in what's left.
fn helper_line(k: &str, t: &Value, l: &Look) -> El {
    let logo = crate::logos::of(s(t, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let title = text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).truncate();
    let said = (!l.phone).then(|| text(says(t)).font(theme::small()).color(l.t.mut_).truncate().grow(1.0).flex_basis(0.0).min_w(0.0));
    way_in(k, t, l)
        .h(l.tall(LINE))
        .shrink_by(0.0)
        .child(ic(logo.0, 16.0, logo.1))
        .child(if l.phone { title.grow(1.0).min_w(0.0) } else { title.max_w(330.0).shrink_by(0.0) })
        .children(said)
        .child(text(ago(wisp_view::model::updated(t))).font(theme::small()).color(l.t.mut_).shrink_by(0.0))
        .children(beside(k, l))
}

/// What it's doing right now: the last line of the conversation, where its answer goes on.
#[must_use]
pub fn now(t: &Value, doing: Option<(String, String)>, l: &Look) -> Option<El> {
    // a run's own steps say what goes on
    if s(t, "state") != "running" || super::runs::stands_alone(t) {
        return None;
    }
    let (words, steps) = doing.unwrap_or_else(|| (super::home::first_line(s(t, "live")), String::new()));
    let words = if words.is_empty() { "Thinking".to_owned() } else { words };
    Some(
        row()
            .key("now")
            .w_full()
            .min_h(24.0)
            .mt(16.0)
            .gap(8.0)
            .center_y()
            // the agent's own words are in ink: what it does while you wait is quieter, with a light passing over it
            .child(super::shine(&words, theme::row(), l))
            .child(text(steps).font(theme::small()).color(l.t.mut_).shrink_by(0.0).nowrap()),
    )
}

/// What the line over the box needs for each thing on it, with its name. 0: it isn't there.
#[derive(Debug, Default, Clone, Copy)]
pub struct Room {
    goal: f32,
    ship: f32,
    act: f32,
    more: f32,
    helpers: f32,
}

/// What the line has room for.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // four things on a line, each there whole or not
pub struct Fold {
    /// their names, or only their marks
    pub place: bool,
    pub goal: bool,
    pub helpers: bool,
    /// the button that moves the pull request on
    pub act: bool,
    /// for how things stand, in words
    pub left: f32,
}

impl Room {
    pub fn of(app: &App, id: &str, t: Option<&Value>, l: &Look) -> Self {
        let Some(t) = t.filter(|_| !told(app, l)) else { return Self::default() };
        // a mark, its room and the gap before the next one
        let (one, pad) = (|name: &str| super::prompt::letters(name) + 42.0, if l.phone { 36.0 } else { 28.0 });
        let kids = kids(app, id).len();
        let mut r =
            Self { goal: aim(t).map_or(0.0, |_| one("Goal")), helpers: if kids == 0 { 0.0 } else { one("12 helpers") }, ..Self::default() };
        let items = ship_items(t);
        let first = items.first().filter(|i| i.number > 0 || crate::panel::live(i));
        let Some(first) = first.filter(|_| l.phone || !app.in_sight(Tab::Review)) else { return r };
        r.ship = one(&if first.number > 0 { format!("#{}", first.number) } else { first.words.clone() });
        let act = match first.stand {
            Stand::Ready if s(t, "state") != "running" => Some("Merge"),
            stand if first.number > 0 => keeps(stand, &first.keep).map(|k| k.0),
            _ => None,
        };
        r.act = act.map_or(0.0, |a| super::prompt::letters(a) + pad);
        r.more = if items.iter().skip(1).any(crate::panel::live) { 68.0 } else { 0.0 };
        r
    }

    /// Fitted into `room`: the computer's name goes first, then the goal's, the helpers' and the button.
    #[must_use]
    pub fn fold(self, room: f32, place: f32) -> Fold {
        const MARK: f32 = 46.0;
        let mut f = Fold { place: true, goal: true, helpers: true, act: true, left: 0.0 };
        let mut need = place + self.goal + self.ship + self.act + self.more + self.helpers;
        for (on, full, folded) in [
            (&mut f.place, place, MARK),
            (&mut f.goal, self.goal, MARK),
            (&mut f.helpers, self.helpers, MARK + 14.0),
            (&mut f.act, self.act, 0.0),
        ] {
            if need <= room {
                break;
            }
            if full > folded {
                need -= full - folded;
                *on = false;
            }
        }
        f.left = (room - need).max(0.0);
        f
    }
}

/// The pull request most worth knowing about, in one word beside the computer, and what moves it on.
pub fn ship_chip(app: &App, id: &str, t: &Value, left: f32, act: bool, l: &Look) -> Vec<El> {
    // Review says it whole, right beside
    if told(app, l) || !l.phone && app.in_sight(crate::panel::Tab::Review) {
        return Vec::new();
    }
    let items = ship_items(t);
    // a run that went through is in Review: it isn't something to act on
    let Some(first) = items.first().filter(|i| i.number > 0 || crate::panel::live(i)) else { return Vec::new() };
    let (n, on, working) = (first.number, id.to_owned(), s(t, "state") == "running");
    let name = if n > 0 { format!("#{n}") } else { first.words.clone() };
    let says = match first.stand {
        _ if n == 0 => String::new(),
        _ if matches!(first.keep, Keep::Fixing(_)) => tried(&first.keep),
        // how many are done is in Review: here it has to fit
        Stand::Running => "Checks are running".to_owned(),
        _ => first.words.clone(),
    };
    #[allow(clippy::cast_precision_loss)] // letters in a line
    let fits = says.chars().count() as f32 * 7.2 <= left;
    let says = if fits { says } else { String::new() };
    let mut all = vec![
        chip("ship-0", super::panel::stand_mark(first.stand, l), &name, &name, says, None, l)
            .on_press(|s: &mut App| s.show(Some(Tab::Review))),
    ];
    match first.stand {
        // what to do about it is in Review, a press on its number away
        _ if !act => {}
        Stand::Ready if !working => {
            all.push(small("merge", "Merge", true, l).on_press(move |s: &mut App| s.merge(&on)));
        }
        stand if n > 0 => all.extend(keeps(stand, &first.keep).map(|(name, go)| {
            let (url, why) = (first.url.clone(), if let Keep::Stopped(why) = &first.keep { why.clone() } else { String::new() });
            let b = small("fix", name, false, l);
            let b = if why.is_empty() { b } else { b.help(why) };
            b.on_press(move |s: &mut App| s.keep_fixing(&on, &url, go))
        })),
        _ => {}
    }
    // what's over needs no word here: Review has all of it
    let more = items.iter().skip(1).filter(|i| crate::panel::live(i)).count();
    if more > 0 {
        let open = app.pop == Some(Pop::Ships);
        let words = format!("{more} more");
        let r = if open { row().fill(l.t.hov) } else { row() };
        all.push(
            r.key("ship-more")
                .role("button")
                .label(words.clone())
                .expanded(open)
                .focusable(true)
                .h(l.tall(28.0))
                .px(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .shrink_by(0.0)
                .hover_fill(l.t.hov)
                .child(text(words).font(theme::small()).color(l.t.mut_).nowrap())
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Ships, tx)),
        );
    }
    all
}

/// "Fixing it", and which try it is after the first.
pub fn tried(k: &Keep) -> String {
    match k {
        Keep::Fixing(n) if *n > 1 => format!("Fixing it, try {n}"),
        Keep::Fixing(_) => "Fixing it".to_owned(),
        _ => String::new(),
    }
}

/// What to press beside a pull request about what fails on it, and whether that switches the fixing on.
pub(super) fn keeps(stand: Stand, k: &Keep) -> Option<(&'static str, bool)> {
    let bad = matches!(stand, Stand::Failed | Stand::Conflict);
    match k {
        Keep::On | Keep::Fixing(_) if bad || matches!(stand, Stand::Running | Stand::Open) => Some(("Stop fixing", false)),
        Keep::Stopped(_) if bad => Some(("Try again", true)),
        Keep::Off if bad => Some(("Fix it", true)),
        // before it fails: whoever waits for the checks can leave
        Keep::Off | Keep::Stopped(_) if stand == Stand::Running => Some(("Fix what fails", true)),
        _ => None,
    }
}

/// A button as low as the line it stands in.
pub(super) fn small(key: &str, label: &str, main: bool, l: &Look) -> El {
    let b = button(key, label, main, l).shrink_by(0.0);
    if l.phone { b } else { b.h(28.0).px(12.0) }
}

/// The task's pull requests and runs, opened over their word. Review has more of each: a press leads there.
pub fn ship_list(app: &App, id: &str, l: &Look) -> El {
    let items = app.task(id).map_or_default(ship_items);
    let live: Vec<&Item> = items.iter().filter(|i| i.number > 0 || crate::panel::live(i)).collect();
    let (prs, runs) = (live.iter().filter(|i| i.number > 0).count(), live.iter().filter(|i| i.number == 0).count());
    let of = |n: usize, what: &str| (n > 0).then(|| crate::member::count(n, what));
    let name = of(prs, "pull request").into_iter().chain(of(runs, "run")).collect::<Vec<_>>().join(", ");
    let rows = live.iter().enumerate().map(|(i, x)| item(x, i, l)).collect();
    col().w_full().child(headed(&name, String::new(), l)).child(super::picker::lines(rows))
}

fn item(it: &Item, i: usize, l: &Look) -> El {
    let calm = matches!(it.stand, Stand::Running | Stand::Merged | Stand::Ran | Stand::Closed | Stand::Open);
    let mut name = row()
        .key("item")
        .role("button")
        .label(format!("{} {}", it.title, it.words).trim().to_owned())
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(l.tall(32.0))
        .gap(8.0)
        .center_y()
        .child(el().size(16.0, 16.0).center().child(super::panel::stand_mark(it.stand, l)));
    if it.number > 0 {
        name = name.child(text(format!("#{}", it.number)).font(theme::row_b()).color(l.t.ink));
    }
    let tone = if calm { l.t.mut_ } else { l.t.ink };
    let name = if it.title.is_empty() {
        name.child(text(it.words.clone()).font(theme::row()).color(tone).truncate())
    } else {
        // what it is, then how it stands at the end: on a phone its sign says that
        name.child(text(it.title.clone()).font(theme::row()).color(tone).truncate().grow(1.0).flex_basis(0.0).min_w(0.0))
            .children((!l.phone).then(|| text(it.words.clone()).font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0)))
    };
    let name = name.on_press(|s: &mut App| {
        s.pop = None;
        s.show(Some(Tab::Review));
    });
    row()
        .key(format!("ship-{i}"))
        .w_full()
        .min_h(32.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.hov)
        .child(name)
}

/// A quiet button with its icon.
fn marked(key: &str, i: &'static rune::Icon, label: &str, l: &Look) -> El {
    super::pressable(key, label, false, l).child(ic(i, 16.0, l.t.mut_)).child(text(label.to_owned()).font(theme::row_b()).color(l.t.ink))
}

/// Settle and For later, under an answer that's in; then the next task that needs you, if any does.
pub fn away(app: &App, id: &str, l: &Look) -> El {
    let (a, b) = (id.to_owned(), id.to_owned());
    let mut r = row()
        .key("away")
        .w_full()
        .center_y()
        .mt(24.0)
        .gap(8.0)
        .child(
            marked("settle", &icons::SETTLED, "Settle", l)
                .children(
                    (!l.finger).then(|| key_hint(&app.key(crate::keys::Do::Settle), l).opacity(if app.typing_now { 0.0 } else { 1.0 })),
                )
                .on_press(move |s: &mut App| s.settle(&a)),
        )
        .child(
            marked(&format!("later-{id}"), &icons::LATER, "For later", l)
                .children(
                    (!l.finger).then(|| key_hint(&app.key(crate::keys::Do::Later), l).opacity(if app.typing_now { 0.0 } else { 1.0 })),
                )
                .on_press(move |s: &mut App| s.back = Some(b.clone())),
        );
    // large words on a small phone take two lines
    if l.phone {
        r = r.flex_wrap();
    }
    if let Some((next, t)) = super::home::needs(app).into_iter().find(|(x, _)| *x != id && !l.phone && !super::task::tight(app, l)) {
        let go = next.clone();
        r = r.child(el().grow(1.0)).child(
            row()
                .key("next-one")
                .role("button")
                .label(format!("Next: {}", s(t, "title")))
                .focusable(true)
                .max_w(300.0)
                .shrink()
                .min_w(0.0)
                .h(l.tall(32.0))
                .px(12.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov)
                .child(text("Next:").font(theme::row()).color(l.t.mut_).shrink_by(0.0))
                .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).shrink().min_w(0.0).truncate())
                .child(ic(&icons::CHEV, 14.0, l.t.mut_))
                .on_press(move |s: &mut App| s.go(Page::Task(go.clone()))),
        );
    }
    r
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{stands, tally};

    #[test]
    fn who_needs_you_then_who_works_then_the_newest_of_the_rest() {
        let t = |id: &str, state: &str, status: &str, created: i64, updated: i64| json!({ "id": id, "state": state, "status": status, "createdAt": created, "updatedAt": updated });
        let mut all = [
            t("old", "review", "done", 1, 20),
            t("failed", "review", "failed", 2, 10),
            t("works", "running", "", 3, 90),
            t("last", "review", "done", 4, 30),
            t("works-newer", "running", "", 5, 60),
            t("asks", "waiting", "", 0, 5),
        ];
        all.sort_by_key(super::turn);
        let order: Vec<&str> = all.iter().map(|x| x["id"].as_str().unwrap()).collect();
        assert_eq!(order, ["asks", "works-newer", "works", "last", "old", "failed"]);
    }

    #[test]
    fn many_helpers_are_counted_in_words() {
        let of = [
            json!({ "state": "review", "status": "done" }),
            json!({ "state": "running" }),
            json!({ "state": "review", "status": "failed" }),
            json!({ "state": "waiting" }),
            json!({ "state": "review", "stopped": true }),
            json!({ "state": "running" }),
        ];
        assert_eq!(tally(of.iter().map(stands)), "1 needs you, 2 working, 1 failed, 1 stopped, 1 finished");
        assert_eq!(tally([0, 0].into_iter()), "2 need you");
        assert_eq!(tally([4, 4, 4].into_iter()), "3 finished");
    }

    #[test]
    fn a_line_with_too_much_on_it_lets_names_go_before_it_runs_over() {
        let all = super::Room { goal: 72.0, ship: 72.0, act: 80.0, more: 0.0, helpers: 118.0 };
        let f = all.fold(700.0, 140.0);
        assert!(f.place && f.goal && f.helpers && f.act && f.left > 200.0);
        for (room, want) in
            [(400.0, (false, true, true, true)), (350.0, (false, false, false, true)), (244.0, (false, false, false, false))]
        {
            let f = all.fold(room, 140.0);
            assert_eq!((f.place, f.goal, f.helpers, f.act), want, "{room}");
        }
    }
}
