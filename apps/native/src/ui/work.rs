//! What stands around a task's conversation: the goal over it, the helpers under it, and over the prompt box what the
//! agent is doing and where the pull request stands.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::{Look, ago, button, dot, ic, key_hint};
use crate::icons;
use crate::link::For;
use crate::panel::{Item, Stand, Tab, ship_items};
use crate::state::{App, Page};
use crate::theme;

/// What a goal's check says, in a word a person would use.
fn round_mark(v: &str, l: &Look) -> El {
    match v {
        "met" => ic(&icons::CHECK, 15.0, l.t.fin),
        "" => super::ring(13.0, l),
        _ => ic(&icons::X, 15.0, l.t.bad),
    }
}

/// "Until …": the goal, its rounds and its judges when opened.
pub fn goal(app: &App, id: &str, t: &Value, l: &Look) -> Option<El> {
    let g = t.get("goal").filter(|g| g.is_object() && !s(g, "text").is_empty())?;
    let status = s(g, "status");
    let round = g.get("round").and_then(Value::as_i64).unwrap_or(0);
    let said = match status {
        "met" => "It holds".to_owned(),
        "paused" if g.get("held").is_some_and(|h| !h.is_null() && *h != Value::Bool(false)) => "Waiting for your plan".to_owned(),
        "paused" => "Paused".to_owned(),
        "impossible" => "It can't be done".to_owned(),
        "handed" => "Another run carries it on".to_owned(),
        // rounds or a plan that ran out, or a check that gave no verdict
        "out" => "It stopped trying".to_owned(),
        "checking" => "Checking".to_owned(),
        _ if round > 0 => format!("Round {round}"),
        _ => String::new(),
    };
    let said = match far(g).filter(|_| status != "met") {
        Some(p) if said.is_empty() => format!("{p}%"),
        Some(p) => format!("{said}, {p}%"),
        None => said,
    };
    let key = ("goal".to_owned(), 0);
    let open = app.opened.contains(&key);
    let mark = if status == "met" { ic(&icons::CHECK, 16.0, l.t.fin) } else { ic(&icons::GOAL, 16.0, l.t.mut_) };
    let mut c = col().key("goal").w_full().mb(10.0).child(
        row()
            .key("goal-line")
            .role("button")
            .focusable(true)
            .label("The goal")
            .w_full()
            .min_h(38.0)
            .gap(11.0)
            .center_y()
            .child(mark)
            .child(text("Until").font(theme::ROW_B).color(l.t.ink))
            .child(text(s(g, "text").to_owned()).font(theme::ROW).color(l.t.ink).grow(1.0).truncate())
            .child(text(said).font(theme::ROW).color(if status == "met" { l.t.fin } else { l.t.mut_ }))
            .child(ic(&icons::CHEV, 13.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
            .on_press(move |s: &mut App| {
                s.toggle_open(&key);
            }),
    );
    if open {
        c = c.child(goal_open(app, id, g, l));
    }
    Some(c)
}

/// How far along the last check said it is.
fn far(g: &Value) -> Option<i64> {
    let told = g.pointer("/last/progress").or_else(|| g.get("progress")).and_then(Value::as_i64);
    told.or_else(|| g.get("checks")?.as_array()?.iter().rev().find_map(|c| c.get("progress").and_then(Value::as_i64)))
}

/// A line that opens what its judge did.
fn reads(line: El, id: &str, run: &str, l: &Look) -> El {
    let to = (id.to_owned(), run.to_owned());
    line.role("button").focusable(true).radius(8.0).hover_fill(l.t.hov).help("What it did").on_press(move |s: &mut App| {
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
            .gap(11.0)
            .items_start()
            .py(4.0)
            .child(el().size(16.0, 20.0).center().child(mark))
            .child(text(head).font(theme::ROW_B).color(l.t.ink).shrink_by(0.0))
            .child(text(rest).font(theme::ROW).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
    };
    let list = |k: &str| g.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut c = col().key("goal-open").w_full().pl(27.0).pb(10.0);
    for (i, x) in list("checks").iter().enumerate() {
        let n = x.get("round").and_then(Value::as_i64).unwrap_or(0);
        let one = line(format!("round-{i}"), round_mark(s(x, "verdict"), l), format!("Round {n}"), crate::plain::plain(s(x, "why")));
        let votes = x.get("votes").and_then(Value::as_array).into_iter().flatten();
        let run = std::iter::once(x).chain(votes).map(|v| s(v, "run")).find(|r| !r.is_empty());
        c = c.child(match run {
            Some(r) => reads(one, id, r, l),
            None => one,
        });
    }
    let round = g.get("round").and_then(Value::as_i64).unwrap_or(0);
    let votes = g.pointer("/last/votes").and_then(Value::as_array).cloned().unwrap_or_default();
    for (i, j) in list("judges").iter().enumerate() {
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
            vote.map_or_else(|| "judges it when a round ends".to_owned(), |v| crate::plain::plain(s(v, "why"))),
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
    let mut r = row().mt(8.0).gap(8.0);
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

/// The tasks this one handed parts of its work to.
pub fn helpers(app: &App, id: &str, l: &Look) -> Option<El> {
    let kids = app.kids.get(id)?;
    let mut c = col().key("helpers").w_full().mt(12.0);
    for k in kids {
        // a run shows its own steps
        let Some(t) = app.task(k).filter(|t| !super::runs::is_step(t)) else { continue };
        let logo = crate::logos::of(s(t, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
        let live = s(t, "state") == "running";
        let says = super::home::first_line(if live && !s(t, "live").is_empty() { s(t, "live") } else { s(t, "preview") });
        let (go, next, menu) = (k.clone(), k.clone(), k.clone());
        c = c.child(
            row()
                .key(format!("helper-{k}"))
                .role("button")
                .label(s(t, "title").to_owned())
                .focusable(true)
                .w_full()
                .px(10.0)
                .py(7.0)
                .gap(11.0)
                .center_y()
                .radius(10.0)
                .hover_fill(l.t.up)
                .child(dot(t, l))
                .child(ic(logo.0, 16.0, logo.1))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(s(t, "title").to_owned()).font(theme::ROW_B).color(l.t.ink).truncate())
                        .child(text(says).font(theme::SMALL).color(l.t.mut_).truncate()),
                )
                .child(text(ago(wisp_view::model::updated(t))).font(theme::SMALL).color(l.t.mut_))
                .children((!l.phone).then(|| {
                    let b = super::icon_button("beside", &icons::SIDE, "Open it beside this one", l).size(28.0, 28.0);
                    b.group_opacity(0.0, 1.0).on_press(move |s: &mut App| s.open_beside(&next))
                }))
                .hover_group()
                .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.open_task_menu(&menu, at, tx))
                .on_press(move |s: &mut App| s.go(Page::Task(go.clone()))),
        );
    }
    Some(c)
}

/// What it's doing right now, over the box, so it's there wherever you've scrolled to.
#[must_use]
pub fn now(t: &Value, doing: Option<(String, String)>, l: &Look) -> Option<El> {
    // a run's own steps say what goes on
    if s(t, "state") != "running" || super::runs::stands_alone(t) {
        return None;
    }
    let (words, steps) = doing.unwrap_or_else(|| (super::home::first_line(s(t, "live")), String::new()));
    let words = if words.is_empty() { "Reading your message".to_owned() } else { words };
    Some(
        row()
            .key("now")
            .w_full()
            .h(34.0)
            .px(12.0)
            .gap(10.0)
            .center_y()
            .child(super::ring(12.0, l))
            .child(text(words).font(theme::ROW).color(l.t.ink).shrink().min_w(0.0).truncate())
            .child(text(steps).font(theme::SMALL).color(l.t.mut_).shrink_by(0.0).nowrap()),
    )
}

/// The pull requests and runs in one line: the one most worth knowing, and what moves it on.
pub fn ship_line(app: &App, id: &str, t: &Value, l: &Look) -> Option<El> {
    // Review says it whole, right beside
    if !l.phone && app.panel.tab == Some(crate::panel::Tab::Review) {
        return None;
    }
    let items = ship_items(t);
    let first = items.first()?;
    let key = ("ship".to_owned(), 0);
    let open = app.opened.contains(&key);
    let working = s(t, "state") == "running";
    let mut top = item(first, 0, l);
    let on = id.to_owned();
    let n = first.number;
    match first.stand {
        Stand::Ready if !working => {
            top = top.child(button("merge", "Merge", true, l).on_press(move |s: &mut App| s.merge(&on)));
        }
        Stand::Failed | Stand::Conflict if working => top = top.child(text("being fixed").font(theme::ROW).color(l.t.mut_)),
        Stand::Failed | Stand::Conflict if n > 0 => {
            let conflict = first.stand == Stand::Conflict;
            top = top.child(button("fix", "Fix it", false, l).on_press(move |s: &mut App| s.fix(&on, n, conflict)));
        }
        _ => {}
    }
    if items.len() > 1 {
        let words = if open { "Less".to_owned() } else { format!("{} more", items.len() - 1) };
        top = top.child(text(words).key("ship-more").role("button").focusable(true).font(theme::SMALL).color(l.t.mut_).px(6.0).on_press(
            move |s: &mut App| {
                s.toggle_open(&key);
            },
        ));
    }
    let mut c = col().key("ship").w_full().pb(8.0).child(top);
    if open {
        c = c.children(items.iter().enumerate().skip(1).map(|(i, x)| item(x, i, l)));
    }
    Some(c)
}

fn item(it: &Item, i: usize, l: &Look) -> El {
    let calm = matches!(it.stand, Stand::Running | Stand::Merged | Stand::Ran | Stand::Closed | Stand::Open);
    let mut name = row()
        .key("item")
        .role("button")
        .label(it.words.clone())
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(34.0)
        .gap(9.0)
        .center_y()
        .child(el().size(16.0, 16.0).center().child(super::panel::stand_mark(it.stand, l)));
    if it.number > 0 {
        name = name.child(text(format!("#{}", it.number)).font(theme::ROW_B).color(l.t.ink));
    }
    let name = name
        .child(text(it.words.clone()).font(theme::ROW).color(if calm { l.t.mut_ } else { l.t.ink }).truncate())
        .on_press(|s: &mut App| s.show(Some(Tab::Review)));
    row().key(format!("ship-{i}")).w_full().min_h(36.0).pl(12.0).pr(4.0).gap(10.0).center_y().child(name)
}

/// A quiet button with its icon.
fn marked(key: &str, i: &'static rune::Icon, label: &str, l: &Look) -> El {
    super::pressable(key, label, false, l).child(ic(i, 15.0, l.t.mut_)).child(text(label.to_owned()).font(theme::ROW_B).color(l.t.ink))
}

/// Settle and For later, under an answer that's in; then the next task that needs you, if any does.
pub fn away(app: &App, id: &str, l: &Look) -> El {
    let (a, b) = (id.to_owned(), id.to_owned());
    let mut r = row()
        .key("away")
        .w_full()
        .center_y()
        .mt(26.0)
        .gap(8.0)
        .child(
            marked("settle", &icons::CHECK, "Settle", l)
                .child(key_hint(&app.key(crate::keys::Do::Settle), l))
                .on_press(move |s: &mut App| s.settle(&a)),
        )
        .child(
            marked(&format!("later-{id}"), &icons::LATER, "For later", l)
                .child(key_hint(&app.key(crate::keys::Do::Later), l))
                .on_press(move |s: &mut App| s.back = Some(b.clone())),
        );
    if let Some((next, t)) = super::home::needs(app).into_iter().find(|(x, _)| *x != id && !super::task::tight(app, l)) {
        let go = next.clone();
        r = r.child(el().grow(1.0)).child(
            row()
                .key("next-one")
                .role("button")
                .label("The next task that needs you")
                .focusable(true)
                .max_w(300.0)
                .shrink()
                .min_w(0.0)
                .h(34.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(8.0)
                .hover_fill(l.t.hov)
                .child(text("Next:").font(theme::ROW).color(l.t.mut_).shrink_by(0.0))
                .child(text(s(t, "title").to_owned()).font(theme::ROW).color(l.t.ink).shrink().min_w(0.0).truncate())
                .child(ic(&icons::CHEV, 13.0, l.t.mut_))
                .on_press(move |s: &mut App| s.go(Page::Task(go.clone()))),
        );
    }
    r
}
