//! The crew: who needs you, what each one is at, who hands work to whom, and a member's own page.

use rune::{El, col, el, row, text, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::home::{card, first_line, line};
use super::{Look, ago, button, column, dot, header, ic, icon_button, prompt, words};
use crate::crew::{Doing, Form, log_line, map, starts};
use crate::icons;
use crate::link::For;
use crate::state::{App, Page};
use crate::theme;

#[must_use]
pub fn face(m: &Value, size: f32) -> El {
    rune::icon(crate::spirit::face(s(m, "avatar"), s(m, "name")), size)
}

fn paused(m: &Value) -> bool {
    m.get("paused") == Some(&Value::Bool(true))
}

/// "Release and Fixer need you".
fn sentence(app: &App) -> String {
    let of = |d: Doing| app.crew.iter().filter(|m| app.doing(m).0 == d).map(|m| s(m, "name")).collect::<Vec<_>>();
    let join = |v: &[&str]| match v {
        [a, b, rest @ ..] if !rest.is_empty() => format!("{a}, {b} and {} more", rest.len()),
        _ => v.join(" and "),
    };
    let (asks, works) = (of(Doing::Asks), of(Doing::Works));
    match (asks.len(), works.len()) {
        _ if app.crew.is_empty() => "Nobody works for you yet".to_owned(),
        (1, _) => format!("{} needs you", asks[0]),
        (n, _) if n > 1 => format!("{} need you", join(&asks)),
        (_, 1) => format!("{} is working", works[0]),
        (_, n) if n > 1 => format!("{} are working", join(&works)),
        _ => "Everyone is free".to_owned(),
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let tab = |k: &'static str, name: &str, on: bool, to: bool| {
        text(name.to_owned())
            .key(k)
            .role("tab")
            .focusable(true)
            .font(if on { theme::ROW_B } else { theme::ROW })
            .color(if on { l.t.ink } else { l.t.mut_ })
            .on_press(move |s: &mut App| s.map = to)
    };
    let n = app.crew.len();
    let sub = match n {
        0 => "A member has a name, one kind of work and a memory.".to_owned(),
        1 => "One member, with one kind of work".to_owned(),
        n => format!("{n} members, each with one kind of work"),
    };
    let mut bar = row().w_full().h(36.0).mt(22.0).mb(8.0).gap(20.0).center_y();
    if n > 0 {
        bar = bar.child(tab("crew-list", "List", !app.map, false)).child(tab("crew-map", "Who hands work to whom", app.map, true));
    }
    let bar = bar.child(el().grow(1.0)).child(button("crew-add", "Add a member", n == 0, l).on_press(|s: &mut App, tx: &mut rune::Tx| {
        s.form = Some(Form::default());
        tx.focus_when_shown("member-name", false);
    }));
    let mut c = col()
        .w_full()
        .child(words("line", sentence(app), theme::TITLE, l.t.ink))
        .child(words("sub", sub, theme::BODY, l.t.mut_).mt(4.0))
        .child(bar);
    if let Some(f) = &app.form {
        c = c.child(form(app, f, l));
    } else if app.map && n > 0 {
        c = c.child(who_hands(app, l));
    } else {
        c = c.children(app.crew.iter().map(|m| member_line(app, m, l)));
    }
    let look = *l;
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("crew", c, l)).child(prompt::view(
        app,
        None,
        named(app, &look),
        l,
    ))
}

/// While you type @ and a name: who that could be.
fn named(app: &App, l: &Look) -> Vec<El> {
    let Some(d) = app.drafts.get("") else { return Vec::new() };
    let Some(q) = d.text.strip_prefix('@').filter(|q| !q.contains(' ')) else { return Vec::new() };
    let q = q.to_lowercase();
    let hits: Vec<&Value> = app.crew.iter().filter(|m| s(m, "name").to_lowercase().starts_with(&q)).take(8).collect();
    if hits.is_empty() {
        return Vec::new();
    }
    let mut m = super::menu("who", 260.0, l).mb(8.0);
    for x in hits {
        let name = s(x, "name").to_owned();
        m = m.child(
            row()
                .key(format!("who-{name}"))
                .role("menuitem")
                .label(name.clone())
                .focusable(true)
                .w_full()
                .h(38.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(7.0)
                .hover_fill(l.t.hov)
                .child(face(x, 22.0))
                .child(text(name.clone()).font(theme::ROW).color(l.t.ink))
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    let words = format!("@{name} ");
                    let end = words.len();
                    let mut e = rune::TextEdit::new(words);
                    (e.anchor, e.focus) = (end, end);
                    s.drafts.insert(String::new(), e);
                    tx.focus("prompt", false);
                }),
        );
    }
    vec![m]
}

fn member_line(app: &App, m: &Value, l: &Look) -> El {
    let (d, task, says) = app.doing(m);
    let id = s(m, "id").to_owned();
    let off = d == Doing::Paused;
    let mark = match d {
        Doing::Free | Doing::Paused => None,
        _ => task.and_then(|id| app.task(id)).map(|t| dot(t, l)),
    };
    let now = row()
        .w(if l.phone { 130.0 } else { 330.0 })
        .shrink_by(0.0)
        .gap(9.0)
        .center_y()
        .children(mark)
        .child(text(first_line(&says)).font(theme::ROW).color(l.t.mut_).truncate());
    let of = id.clone();
    row()
        .key(format!("m-{id}"))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.member_menu(&of, at, tx))
        .role("button")
        .label(s(m, "name").to_owned())
        .focusable(true)
        .px(12.0)
        .py(10.0)
        .mx(-12.0)
        .gap(15.0)
        .center_y()
        .radius(10.0)
        .hover_fill(l.t.up)
        .child(face(m, 36.0).opacity(if off { 0.45 } else { 1.0 }))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(s(m, "name").to_owned()).font(theme::ROW_B).color(if off { l.t.mut_ } else { l.t.ink }).truncate())
                .child(text(role(m)).font(theme::ROW).color(l.t.mut_).truncate()),
        )
        .child(now)
        .on_press(move |s: &mut App| s.go(Page::Member(id.clone())))
}

fn role(m: &Value) -> String {
    if s(m, "role").is_empty() { first_line(s(m, "brief")) } else { s(m, "role").to_owned() }
}

/// Everyone in a hand-over as a box, an arrow to whoever they give work to.
fn who_hands(app: &App, l: &Look) -> El {
    const W: f32 = 176.0;
    const H: f32 = 72.0;
    const DX: f32 = 236.0;
    const DY: f32 = 106.0;
    let at = map(&app.hands);
    if at.is_empty() {
        return words(
            "nobody",
            "Nobody hands work on yet. Let a member's schedule wait for another's job, and they show here.",
            theme::ROW,
            l.t.mut_,
        )
        .mt(14.0);
    }
    let xy = |id: &str| at.iter().find(|x| x.0 == id).map_or((0.0, 0.0), |(_, c, r)| (cells(*c) * DX, cells(*r) * DY));
    let (cols, rows) = at.iter().fold((0, 0), |m, x| (m.0.max(x.1), m.1.max(x.2)));
    let mut c = el().key("map").w(cells(cols).mul_add(DX, W)).h(cells(rows).mul_add(DY, H)).mt(14.0).shrink_by(0.0);
    for (i, (a, b)) in app.hands.iter().enumerate() {
        let ((ax, ay), (bx, by)) = (xy(a), xy(b));
        // out of a box's side, along the gap before the next, then into the other's side
        let (from, to, mid) = (ax + W + 8.0, bx - 8.0, bx - (DX - W) / 2.0);
        let (y1, y2) = (ay + H / 2.0, by + H / 2.0);
        let mut arrow = el().key(format!("arrow-{i}")).absolute(0.0, 0.0);
        if (y1 - y2).abs() < 1.0 && to > from {
            arrow = arrow.child(el().absolute(from, y1 - 0.8).w(to - from).h(1.6).fill(l.t.mut_));
        } else {
            arrow = arrow
                .child(el().absolute(from, y1 - 0.8).w((mid - from).max(0.0)).h(1.6).fill(l.t.mut_))
                .child(el().absolute(mid - 0.8, y1.min(y2)).w(1.6).h((y1 - y2).abs()).fill(l.t.mut_))
                .child(el().absolute(mid, y2 - 0.8).w(to - mid).h(1.6).fill(l.t.mut_));
        }
        c = c.child(arrow.child(ic(&icons::CHEV, 13.0, l.t.mut_).absolute(to - 9.0, y2 - 6.5)));
    }
    for (id, _, _) in &at {
        let Some(m) = app.member(id) else { continue };
        let ((x, y), go) = (xy(id), id.clone());
        c = c.child(
            row()
                .key(format!("map-{id}"))
                .role("button")
                .label(s(m, "name").to_owned())
                .focusable(true)
                .absolute(x, y)
                .size(W, H)
                .px(16.0)
                .gap(13.0)
                .center_y()
                .radius(12.0)
                .fill(l.t.up)
                .hover_fill(l.t.hov)
                .child(face(m, 32.0))
                .child(text(s(m, "name").to_owned()).font(theme::ROW_B).color(l.t.ink).truncate())
                .on_press(move |s: &mut App| s.go(Page::Member(go.clone()))),
        );
    }
    el().w_full().scroll_x().child(c)
}

pub fn member(app: &App, id: &str, l: &Look) -> El {
    let Some(m) = app.member(id) else {
        let c = words("gone", if app.crew.is_empty() { "Opening" } else { "They're not in the crew any more." }, theme::BODY, l.t.mut_);
        return col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("member", c, l));
    };
    let name = s(m, "name");
    let (d, _, _) = app.doing(m);
    let title = match d {
        Doing::Asks => format!("{name} needs you"),
        Doing::Works => format!("{name} is working"),
        Doing::Paused => format!("{name} is paused"),
        Doing::Done | Doing::Free => format!("{name} is free"),
    };
    let i = id.to_owned();
    let acts = vec![
        button("about", "About", false, l).on_press(|s: &mut App| {
            s.about = !s.about;
            s.form = None;
        }),
        button("pause", if paused(m) { "Resume" } else { "Pause" }, false, l).on_press(move |s: &mut App| s.pause_member(&i)),
    ];
    let mut c = col().w_full().child(row().w_full().gap(18.0).center_y().child(face(m, 62.0)).child(
        col().grow(1.0).min_w(0.0).child(words("line", title, theme::TITLE, l.t.ink)).child(words(
            "sub",
            format!("Starts {}", crate::compose::lower(&starts(m))),
            theme::BODY,
            l.t.mut_,
        )),
    ));
    let jobs = app.jobs(id);
    let (asks, rest): (Vec<_>, Vec<_>) = jobs.into_iter().partition(|(_, t)| matches!(s(t, "state"), "waiting" | "asking" | "error"));
    if !asks.is_empty() {
        c = c.child(col().w_full().mt(24.0).gap(12.0).children(asks.iter().map(|(id, t)| card(app, id, t, l)).collect::<Vec<_>>()));
    }
    if !rest.is_empty() {
        let rows: Vec<El> = rest
            .iter()
            .map(|(id, t)| {
                let under = first_line(if s(t, "state") == "running" { s(t, "live") } else { s(t, "preview") });
                line(app, id, t, s(t, "title"), &under, l)
            })
            .collect();
        c = c.child(super::home::section("Now", rows, l));
    }
    let before: Vec<&Value> = log(m);
    if !before.is_empty() {
        let rows = before
            .iter()
            .take(20)
            .enumerate()
            .map(|(i, x)| {
                let go = s(x, "sessionId").to_owned();
                row()
                    .key(format!("before-{i}"))
                    .role("button")
                    .label(log_line(x))
                    .focusable(true)
                    .h(40.0)
                    .px(12.0)
                    .mx(-12.0)
                    .gap(12.0)
                    .center_y()
                    .radius(10.0)
                    .hover_fill(l.t.up)
                    .child(text(log_line(x)).font(theme::ROW).color(l.t.mut_).grow(1.0).truncate())
                    .child(text(ago(x.get("at").and_then(Value::as_i64).unwrap_or(0))).font(theme::SMALL).color(l.t.mut_))
                    .on_press(move |s: &mut App| {
                        if !go.is_empty() {
                            s.go(Page::Task(go.clone()));
                        }
                    })
            })
            .collect();
        c = c.child(super::home::section("Before", rows, l));
    }
    let mid = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    icon_button("to-crew", &icons::BACK, "Back to the crew", l)
                        .ml(10.0 + l.inset())
                        .on_press(|s: &mut App| s.go(Page::Crew)),
                )
                .child(header(Some(name), Some(role(m)), acts, &l.led()).shrink()),
        )
        .child(column("member", c, l))
        .child(prompt::view(app, None, Vec::new(), l));
    if !app.about && app.form.is_none() {
        return mid.w_full();
    }
    if l.phone {
        return about(app, m, l.width, l);
    }
    row().w_full().h_full().child(mid).child(about(app, m, 380.0, l))
}

fn log(m: &Value) -> Vec<&Value> {
    let mut v: Vec<&Value> = m.get("log").and_then(Value::as_array).into_iter().flatten().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.get("at").and_then(Value::as_i64)));
    v
}

fn about(app: &App, m: &Value, w: f32, l: &Look) -> El {
    let id = s(m, "id").to_owned();
    let bar = row()
        .w_full()
        .h(52.0)
        .pl(20.0)
        .pr(12.0)
        .pt(10.0)
        .center_y()
        .child(text(format!("About {}", s(m, "name"))).font(theme::HEAD).color(l.t.ink).grow(1.0).truncate())
        .child(icon_button("about-close", &icons::X, "Close", l).on_press(|s: &mut App| {
            s.about = false;
            s.form = None;
        }));
    let mut c = col().w_full().px(20.0).pb(28.0);
    if let Some(f) = &app.form {
        c = c.child(form(app, f, l));
    } else {
        let (agent, model) = app.named(s(m, "agent"), s(m, "model"));
        let to: Vec<&str> = app.hands.iter().filter(|h| h.0 == id).filter_map(|h| app.member(&h.1)).map(|m| s(m, "name")).collect();
        let place = if s(m, "machine").is_empty() { "this computer".to_owned() } else { app.place_name(s(m, "machine")) };
        let dir = if s(m, "cwd").is_empty() { "no project".to_owned() } else { app.project(&json!({ "cwd": s(m, "cwd") })) };
        let fact = |k: &str, v: String| {
            row()
                .w_full()
                .gap(12.0)
                .py(5.0)
                .items_start()
                .child(text(k.to_owned()).font(theme::ROW).color(l.t.mut_).w(108.0).shrink_by(0.0))
                .child(text(v).font(theme::ROW).color(l.t.ink).wrap().grow(1.0).min_w(0.0))
        };
        c = c
            .child(fact("Starts", starts(m)))
            .child(fact("Runs on", if model.is_empty() { agent } else { format!("{agent}, {model}") }))
            .child(fact("Works in", format!("{dir}, {place}")))
            .child(fact("Hands work to", if to.is_empty() { "Nobody".to_owned() } else { to.join(", ") }))
            .child(fact("Jobs so far", log(m).len().to_string()));
        let head = |x: &str| text(x.to_owned()).font(theme::SMALL_B).color(l.t.mut_).mt(20.0).mb(5.0);
        let para = |x: &str, none: &str| {
            let (say, c) = if x.trim().is_empty() { (none, l.t.mut_) } else { (x.trim(), l.t.ink) };
            text(say.to_owned()).font(theme::ROW).color(c).wrap().w_full().selectable(true)
        };
        c = c.child(head("Brief")).child(para(s(m, "brief"), "None yet"));
        c = c.child(head("Notebook")).child(para(s(m, "notebook"), "Empty so far. They add to it as they work."));
        c = c.child(head("Skills and instructions"));
        let kit: Vec<&Value> = m.get("kit").and_then(Value::as_array).into_iter().flatten().collect();
        if kit.is_empty() {
            c = c.child(para("", "None yet"));
        }
        for k in kit {
            c = c.child(para(s(k, "name"), ""));
        }
        let (form, share) = (m.clone(), id);
        c = c.child(
            row()
                .mt(20.0)
                .gap(8.0)
                .child(button("member-edit", "Edit", false, l).on_press(move |s: &mut App| s.form = Some(Form::of(&form))))
                .child(button("member-share", "Copy to share", false, l).on_press(move |s: &mut App| {
                    s.link.cmd("crew.export", json!({ "ids": [share] }), For::Copied);
                })),
        );
    }
    row().key("about-panel").w(w).h_full().shrink_by(0.0).child(el().w(1.0).h_full().fill(l.t.line)).child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .child(bar)
            .child(col().key("about-in").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(c)),
    )
}

fn form(app: &App, f: &Form, l: &Look) -> El {
    let field = |k: &'static str, name: &str, e: &rune::TextEdit, tall: bool, hint: &str, of: fn(&mut Form) -> &mut rune::TextEdit| {
        let mut i = text_input(e, theme::ROW)
            .key(k)
            .label(name.to_owned())
            .placeholder(hint.to_owned(), l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .on_edit_opt(move |s: &mut App| s.form.as_mut().map(of));
        if tall {
            i = super::tall(&format!("box-{k}"), 280.0, i.wrap().min_h(96.0));
        } else {
            i = i.on_submit(|s: &mut App, _: &mut rune::Tx| s.save_member());
        }
        col()
            .w_full()
            .gap(5.0)
            .px(14.0)
            .py(10.0)
            .radius(10.0)
            .fill(l.t.up)
            .child(text(name.to_owned()).font(theme::SMALL).color(l.t.mut_))
            .child(i)
    };
    let new = f.id.is_empty();
    let mut c = col()
        .key("member-form")
        .w_full()
        .mt(10.0)
        .gap(10.0)
        .child(field("member-name", "Name", &f.name, false, "Reviewer", |f| &mut f.name))
        .child(field("member-role", "What they do", &f.role, false, "Reviews every pull request", |f| &mut f.role))
        .child(field("member-brief", "Brief", &f.brief, true, "Look for bugs that reach users. Skip style.", |f| &mut f.brief))
        .child(field("member-cron", "When they start by themselves, or empty", &f.cron, false, "every day at 9:00", |f| &mut f.cron));
    if new {
        let (a, m) = app.named(&app.pick.agent, &app.pick.model);
        let on = if m.is_empty() { a } else { format!("{a}, {m}") };
        c = c.child(words(
            "on",
            format!(
                "They run on {on}, in {}: what the box below is set to.",
                if app.pick.project.is_empty() { "no project" } else { &app.pick.project }
            ),
            theme::SMALL,
            l.t.mut_,
        ));
    }
    c.child(
        row()
            .gap(8.0)
            .child(button("member-save", if new { "Add" } else { "Save" }, true, l).on_press(App::save_member))
            .child(button("member-drop", "Cancel", false, l).on_press(|s: &mut App| s.form = None)),
    )
}

/// A place on the map as a number to draw with: a crew is never so big this loses anything.
fn cells(n: usize) -> f32 {
    u16::try_from(n).map_or(0.0, f32::from)
}
