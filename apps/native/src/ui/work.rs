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
        "paused" => "Paused".to_owned(),
        "stalled" | "failed" => "Gave up".to_owned(),
        "checking" => "Checking".to_owned(),
        _ if round > 0 => format!("Round {round}"),
        _ => String::new(),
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
                if !s.opened.remove(&key) {
                    s.opened.insert(key.clone());
                }
            }),
    );
    if open {
        c = c.child(goal_open(app, id, g, l));
    }
    Some(c)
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
        c = c.child(line(format!("round-{i}"), round_mark(s(x, "verdict"), l), format!("Round {n}"), s(x, "why").to_owned()));
    }
    let votes = g.pointer("/last/votes").and_then(Value::as_array).cloned().unwrap_or_default();
    for (i, j) in list("judges").iter().enumerate() {
        let (agent, model) = app.named(s(j, "agent"), s(j, "model"));
        let name = if s(j, "crew").is_empty() { if model.is_empty() { agent } else { model } } else { s(j, "name").to_owned() };
        let vote = votes.get(i);
        let logo = crate::logos::of(s(j, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
        c = c.child(line(
            format!("judge-{i}"),
            ic(logo.0, 16.0, logo.1),
            name,
            vote.map_or_else(|| "judges it when a round ends".to_owned(), |v| s(v, "why").to_owned()),
        ));
    }
    let act = |k: &'static str, name: &str, cmd: &'static str| {
        let id = id.to_owned();
        button(k, name, false, l).on_press(move |s: &mut App| s.on(&id).cmd(cmd, json!({ "id": id }), For::Other))
    };
    let mut r = row().mt(8.0).gap(8.0);
    match s(g, "status") {
        "met" => {}
        "paused" | "stalled" | "failed" => r = r.child(act("goal-on", "Carry on", "goal.resume")),
        _ => r = r.child(act("goal-pause", "Pause", "goal.pause")),
    }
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
        let go = k.clone();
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
                if !s.opened.remove(&key) {
                    s.opened.insert(key.clone());
                }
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

/// Settle and For later, under an answer that's in; then the next task that needs you, if any does.
/// A quiet button with its icon.
fn marked(key: &str, i: &'static rune::Icon, label: &str, l: &Look) -> El {
    super::pressable(key, label, false, l).child(ic(i, 15.0, l.t.mut_)).child(text(label.to_owned()).font(theme::ROW_B).color(l.t.ink))
}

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
