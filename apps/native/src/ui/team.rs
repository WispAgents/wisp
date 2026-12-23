//! Who a task may hand work to: the helpers it has, each to open and change, the teams you kept, and who else there is.

use rune::{El, col, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::picker::{foot, head, lines, marked, rule, with_icon};
use super::prompt::option;
use super::{Look, ic, icon_button};
use crate::icons;
use crate::state::App;
use crate::team::Helper;
use crate::theme;

/// A helper as people read it: its name, else the member it is, else the agent and model it runs on.
pub fn title(app: &App, h: &Helper) -> String {
    if let Some(m) = app.member(&h.crew) {
        return s(m, "name").to_owned();
    }
    if !h.name.is_empty() && h.name != h.agent {
        return h.name.clone();
    }
    if !h.label.is_empty() {
        return h.label.clone();
    }
    let (agent, model) = app.named(&h.agent, &h.model);
    if h.model.is_empty() || model.is_empty() { agent } else { format!("{agent}, {model}") }
}

/// What a helper is for and how it runs, under its name.
fn under(app: &App, h: &Helper) -> String {
    let mut v = Vec::new();
    if !h.job.is_empty() {
        v.push(h.job.clone());
    } else if !h.role.is_empty() {
        v.push(h.role.clone());
    }
    let (agent, model) = app.named(&h.agent, &h.model);
    if title(app, h) == h.name {
        v.push(if h.model.is_empty() || model.is_empty() { agent } else { model });
    }
    if !h.effort.is_empty() {
        v.push(super::prompt::effort_name(&h.effort));
    }
    if h.count > 1 {
        v.push(format!("{} copies", h.count));
    }
    match h.machine.as_str() {
        "" => {}
        "here" => v.push("this computer".to_owned()),
        "sandbox" => v.push("a sandbox".to_owned()),
        id => v.push(
            app.machines.iter().find(|m| s(m, "id") == id).map_or_else(|| "another computer".to_owned(), |m| s(m, "name").to_owned()),
        ),
    }
    if v.is_empty() { "For anything it can hand over".to_owned() } else { v.join(", ") }
}

pub fn mark(app: &App, h: &Helper, l: &Look) -> El {
    rune::el().size(18.0, 18.0).center().shrink_by(0.0).child(logo(app, h, l))
}

fn logo(app: &App, h: &Helper, l: &Look) -> El {
    if let Some(m) = app.member(&h.crew) {
        return super::crew::face(m, 18.0);
    }
    let logo = crate::logos::of(&h.agent, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    ic(logo.0, 16.0, logo.1)
}

fn picked(app: &App, i: usize, h: &Helper, l: &Look) -> El {
    let name = title(app, h);
    row()
        .key(format!("helper-{i}"))
        .hover_group()
        .role("menuitem")
        .label(name.clone())
        .focusable(true)
        .w_full()
        .pl(12.0)
        .pr(6.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(mark(app, h, l).ml(-1.0).mr(-1.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(name.clone()).font(theme::row()).color(l.t.ink).truncate())
                .child(text(under(app, h)).font(theme::small()).color(l.t.mut_).truncate()),
        )
        .child(
            icon_button(&format!("helper-x-{i}"), &icons::X, &format!("Take {name} off"), l)
                .size(l.tall(28.0), l.tall(28.0))
                .on_press(move |s: &mut App| s.drop_helper(i)),
        )
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.edit_helper(i, tx))
}

pub fn view(app: &App, l: &Look) -> El {
    let team = app.team();
    let mut rows = Vec::new();
    if !team.is_empty() {
        rows.push(head("It may hand work to", l));
        rows.extend(team.iter().enumerate().map(|(i, h)| picked(app, i, h, l)));
    }
    rows.extend(kept(app, l));
    rows.push(head(if team.is_empty() { "It may hand parts of the work to" } else { "Add another" }, l));
    for a in &app.agents {
        let logo = crate::logos::of(&a.id, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
        for (m, name) in &a.models {
            let label = if m.is_empty() { a.name.clone() } else { format!("{}, {name}", a.name) };
            let who = Helper { agent: a.id.clone(), model: m.clone(), count: 1, ..Helper::default() };
            rows.push(
                with_icon(logo, option(&format!("team-{}:{m}", a.id), &label, None, false, l))
                    .on_press(move |s: &mut App| s.add_helper(who.clone())),
            );
        }
    }
    for m in app.crew.iter().filter(|m| !team.iter().any(|h| h.crew == s(m, "id"))) {
        let of = |k: &str| s(m, k).to_owned();
        let who = Helper {
            name: s(m, "handle").to_owned(),
            agent: of("agent"),
            model: of("model"),
            effort: of("effort"),
            crew: of("id"),
            label: of("name"),
            role: of("role"),
            count: 1,
            ..Helper::default()
        };
        let line = option(&format!("team-crew-{}", s(m, "id")), s(m, "name"), None, false, l);
        rows.push(marked(super::crew::face(m, 18.0), line).on_press(move |s: &mut App| s.add_helper(who.clone())));
    }
    let c = col().w_full().child(lines(rows));
    let (always, any) = (app.always_team(), app.conf("runtime.subagents").as_array().is_some_and(|l| !l.is_empty()));
    let mut c = c;
    if !team.is_empty() || any && !always {
        c = c.child(rule(l));
    }
    if !always && (!team.is_empty() || any) {
        let name = if team.is_empty() { "Start new tasks without helpers" } else { "Start every new task with them" };
        c = c.child(foot("team-always", &icons::AGAIN, name, l).on_press(|s: &mut App| s.use_always()));
    }
    if team.len() > 1 {
        c = c.child(foot("team-keep", &icons::PLUS, "Keep this team", l).on_press(|s: &mut App, tx: &mut rune::Tx| s.keep_team(tx)));
    }
    c
}

/// The teams you kept.
fn kept(app: &App, l: &Look) -> Vec<El> {
    let kept: Vec<Value> = app.conf("runtime.teams").as_array().cloned().unwrap_or_default();
    if kept.is_empty() {
        return Vec::new();
    }
    let mut v = vec![head("Your teams", l)];
    for (i, t) in kept.into_iter().enumerate() {
        let all: Vec<String> = crate::team::read(t.get("members").unwrap_or(&Value::Null)).iter().map(|h| title(app, h)).collect();
        let of = t.clone();
        let line = option(&format!("kept-{i}"), s(&t, "name"), Some(&all.join(", ")), false, l);
        v.push(
            with_icon((&icons::CREW, l.t.mut_), line)
                .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.team_menu(&of, at, tx))
                .on_press(move |s: &mut App| s.use_team(&t)),
        );
    }
    v
}
