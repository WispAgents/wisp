//! The one prompt box, in the same place on every page: what to do, and under it which agent, project and mode.

use rune::{El, Icon, col, el, row, text, text_input};
use serde_json::json;
use wisp_view::model::s;

use super::{COLUMN, Look, ic, icon_button};
use crate::icons;
use crate::link::For;
use crate::state::{App, Page, Pop};
use crate::theme;

const MODES: [(&str, &str, &str); 3] = [
    ("plan", "Plan", "Reads and plans, changes nothing"),
    ("edits", "Edits", "Edits files, asks before commands"),
    ("auto", "Full auto", "Works without asking"),
];

pub fn mode_name(m: &str) -> &'static str {
    MODES.iter().find(|x| x.0 == m).map_or("Full auto", |x| x.1)
}

/// The box; `id` is the open task's, None for a new one.
pub fn view(app: &App, id: Option<&str>, over: Vec<El>, l: &Look) -> El {
    let t = &l.t;
    let task = id.and_then(|id| app.task(id));
    let pick = |k: &str, new: &str| task.map_or_else(|| new.to_owned(), |t| s(t, k).to_owned());
    let agent_id = pick("agent", &app.pick.agent);
    let (agent, model) = app.named(&agent_id, &pick("model", &app.pick.model));
    let working = app.open.as_ref().is_some_and(|o| o.running().is_some());
    let asked = app.open.as_ref().is_some_and(|o| o.ask().is_some());
    let hint = match (id, asked, working) {
        (None, ..) => "What should get done?",
        (_, true, _) => "Answer in your own words",
        (_, _, true) => "Add something for when it finishes this",
        _ => "Follow up",
    };
    let empty = app.drafts.get(app.draft_key()).is_none_or(|d| d.text.trim().is_empty());
    let field = app.drafts.get(app.draft_key()).map(|d| {
        text_input(d, theme::BODY)
            .key("prompt")
            .label(hint)
            .placeholder(hint, t.mut_)
            .color(t.ink)
            .w_full()
            .wrap()
            .min_h(24.0)
            .max_h(200.0)
            .on_edit_opt(|s: &mut App| s.draft())
            .on_submit(|s: &mut App, tx: &mut rune::Tx| s.send(tx))
    });
    let agent = if agent.is_empty() { "Agent".to_owned() } else { agent };
    let shown = if model.is_empty() || model == "Default" {
        agent
    } else if l.phone {
        model
    } else {
        format!("{agent}, {model}")
    };
    // three names don't fit a phone: the project keeps its own, the agent is its mark and the mode its shield
    let room = !l.phone || id.is_some();
    let mut bar = row().key("bar").w_full().h(36.0).gap(4.0).center_y().child(picker(
        "pick-agent",
        crate::logos::of(&agent_id, t).unwrap_or((&icons::CREW, t.mut_)),
        shown,
        room,
        Pop::Agent,
        l,
    ));
    if id.is_none() {
        let p = if app.pick.project.is_empty() { "No project".to_owned() } else { app.pick.project.clone() };
        bar = bar.child(picker("pick-project", (&icons::FOLDER, t.mut_), p, true, Pop::Project, l));
    }
    let mode = pick("mode", &app.pick.mode);
    bar = bar.child(picker("pick-mode", (&icons::SHIELD, t.mut_), mode_name(&mode).to_owned(), room, Pop::Mode, l)).child(el().grow(1.0));
    let stop = working && empty;
    let go = el()
        .key("send")
        .role("button")
        .label(if stop { "Stop" } else { "Send" })
        .focusable(true)
        .size(34.0, 34.0)
        .radius(17.0)
        .center()
        .fill(if empty && !stop { t.line } else { t.ink })
        .child(ic(if stop { &icons::STOP } else { &icons::UP }, 17.0, if empty && !stop { t.mut_ } else { t.bg }));
    bar = bar.child(match (stop, id) {
        (true, Some(id)) => {
            let id = id.to_owned();
            go.on_press(move |s: &mut App| s.stop(&id))
        }
        _ => go.on_press(|s: &mut App, tx: &mut rune::Tx| s.send(tx)),
    });
    let mut inside = col()
        .key("box")
        .w_full()
        .pt(12.0)
        .pb(8.0)
        .pl(16.0)
        .pr(10.0)
        .gap(8.0)
        .radius(16.0)
        .fill(t.up)
        .border(1.0, t.line)
        .shadow(6.0, 24.0, t.shade);
    if let Some(f) = field {
        inside = inside.child(f);
    }
    inside = inside.child(bar);
    let mut dock =
        col().w_full().max_w(COLUMN + 48.0).px(if l.phone { 12.0 } else { 24.0 }).pb(if l.phone { 10.0 + l.bottom } else { 20.0 });
    dock = dock.children(over);
    if let Some(p) = app.pop {
        dock = dock.child(list(app, id, p, l));
    }
    if let Some(o) = app.open.as_ref().filter(|_| id.is_some()) {
        for (item, words, _) in o.queue() {
            dock = dock.child(waiting(&item, &words, id.unwrap_or_default(), l));
        }
    }
    row().key("dock").w_full().justify_center().child(dock.child(inside))
}

/// A message sent while the agent works: it goes next, or now.
fn waiting(item: &str, words: &str, id: &str, l: &Look) -> El {
    let args = json!({ "id": id, "itemId": item });
    row()
        .key(format!("next-{item}"))
        .w_full()
        .h(38.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .child(text("Next").font(theme::SMALL_B).color(l.t.mut_))
        .child(text(super::home::first_line(words)).font(theme::ROW).color(l.t.ink).grow(1.0).truncate())
        .child({
            let gone = args.clone();
            icon_button("drop", &icons::X, "Don't send it", l).on_press(move |s: &mut App| s.link.cmd("runtime.queue.cancel", gone.clone(), For::Other))
        })
        .child(
            text("Send now")
                .key("now")
                .role("button")
                .focusable(true)
                .font(theme::SMALL_B)
                .color(l.t.ink)
                .on_press(move |s: &mut App| s.link.cmd("runtime.queue.sendNow", args.clone(), For::Other)),
        )
}

fn picker(key: &'static str, i: (&'static Icon, rune::Color), label: String, named: bool, pop: Pop, l: &Look) -> El {
    let r = row()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .h(if l.phone { 40.0 } else { 32.0 })
        .px(8.0)
        .gap(7.0)
        .center_y()
        .radius(8.0)
        .shrink()
        .min_w(0.0)
        .hover_fill(l.t.hov)
        .child(ic(i.0, if named { 16.0 } else { 19.0 }, i.1))
        .on_press(move |s: &mut App| s.pop = if s.pop == Some(pop) { None } else { Some(pop) });
    if named { r.child(text(label).font(theme::ROW).color(l.t.mut_).truncate()) } else { r.w(44.0).justify_center() }
}

/// The open list over the box: one tap picks and closes.
fn list(app: &App, id: Option<&str>, pop: Pop, l: &Look) -> El {
    let mut c = col()
        .key("pop")
        .role("menu")
        .w_full()
        .max_w(380.0)
        .max_h(340.0)
        .mb(8.0)
        .padding(6.0)
        .radius(12.0)
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .scroll(rune::ScrollSpec::default());
    // an open task keeps its agent for what it has done; what you pick here is what its next message runs on
    let on = id.map(str::to_owned);
    match pop {
        Pop::Agent => {
            for a in &app.agents {
                c = c.child(text(a.name.clone()).font(theme::SMALL_B).color(l.t.mut_).px(10.0).py(6.0));
                for (m, name) in &a.models {
                    let (agent, model, on) = (a.id.clone(), m.clone(), on.clone());
                    let picked = app.pick.agent == a.id && app.pick.model == *m;
                    c = c.child(option(&format!("{}:{m}", a.id), name, None, picked, l).on_press(move |s: &mut App| {
                        s.pop = None;
                        if let Some(id) = &on {
                            s.link.cmd("runtime.setAgent", json!({ "id": id, "agent": agent, "model": model }), For::Other);
                        } else {
                            s.pick.agent.clone_from(&agent);
                            s.pick.model.clone_from(&model);
                        }
                    }));
                }
            }
        }
        Pop::Mode => {
            for (m, name, says) in MODES {
                let on = on.clone();
                let now = id.and_then(|id| app.task(id)).map_or(app.pick.mode.as_str(), |t| s(t, "mode"));
                c = c.child(option(m, name, Some(says), now == m, l).on_press(move |s: &mut App| {
                    s.pop = None;
                    if let Some(id) = &on {
                        s.link.cmd("runtime.setMode", json!({ "id": id, "mode": m }), For::Other);
                    } else {
                        m.clone_into(&mut s.pick.mode);
                    }
                }));
            }
        }
        Pop::Project => {
            for p in app.tasks.projects.names() {
                let name = p.clone();
                c = c.child(option(&p, &p, None, app.pick.project == p, l).on_press(move |s: &mut App| {
                    s.pop = None;
                    s.pick.project.clone_from(&name);
                }));
            }
        }
    }
    c
}

fn option(key: &str, name: &str, says: Option<&str>, picked: bool, l: &Look) -> El {
    let mut w = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::ROW).color(l.t.ink).truncate());
    if let Some(x) = says {
        w = w.child(text(x.to_owned()).font(theme::SMALL).color(l.t.mut_).truncate());
    }
    let mut r = row()
        .key(key.to_owned())
        .role("menuitem")
        .label(name.to_owned())
        .focusable(true)
        .w_full()
        .px(10.0)
        .py(if l.phone { 12.0 } else { 7.0 })
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .hover_fill(l.t.hov)
        .child(w);
    if picked {
        r = r.child(ic(&icons::CHECK, 15.0, l.t.fin));
    }
    r
}

/// The page header's way out of a task.
pub fn back(l: &Look) -> El {
    icon_button("back", &icons::BACK, "Back to Home", l).on_press(|s: &mut App| s.go(Page::Home))
}
