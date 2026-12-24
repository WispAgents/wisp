//! The crew: who needs you, what each one is at, who hands work to whom, and a member's own page.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::home::{card, first_line, line};
use super::{Look, ago, button, column, dot, header, ic, icon_button, prompt, words};
use crate::crew::{Doing, log_line, map, starts};
use crate::icons;
use crate::state::{App, Page};
use crate::theme;

/// The face at the top of their page: press it to change it.
fn big_face(m: &Value, l: &Look) -> El {
    let id = s(m, "id").to_owned();
    el().key("big-face")
        .role("button")
        .label(format!("Change {}'s face", s(m, "name")))
        .focusable(true)
        .help("Change their face")
        .px(4.0)
        .py(4.0)
        .mx(-4.0)
        .radius(theme::round(16.0))
        .hover_fill(l.t.up)
        .child(face(m, 62.0))
        .on_press(move |app: &mut App| app.open_face(&id))
}

#[must_use]
pub fn face(m: &Value, size: f32) -> El {
    rune::icon(crate::spirit::face(s(m, "avatar"), s(m, "name")), size)
}

/// Who did a task, at the end of its line: the face and the name.
pub fn did(m: &Value, l: &Look) -> El {
    row()
        .gap(6.0)
        .center_y()
        .shrink_by(0.0)
        .child(face(m, 18.0))
        .child(text(s(m, "name").to_owned()).font(theme::small()).color(l.t.mut_).max_w(96.0).truncate())
}

/// The same beside the task's own title: it opens them.
pub fn doer(m: &Value, l: &Look) -> El {
    let (id, name) = (s(m, "id").to_owned(), s(m, "name"));
    row()
        .key("doer")
        .role("button")
        .label(format!("{name} did this. Open {name}"))
        .focusable(true)
        .shrink_by(0.0)
        .h(if l.finger { 44.0 } else { 28.0 })
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.up)
        .child(face(m, 20.0))
        .children((!l.phone).then(|| text(name.to_owned()).font(theme::small()).color(l.t.ink).max_w(140.0).truncate()))
        .on_press(move |s: &mut App| s.go(Page::Member(id.clone())))
}

/// Beside a face in the sidebar: who they are, what they're at, and their jobs, what asks you first.
pub fn beside(app: &App, l: &Look) -> Option<El> {
    let id = app.nav.card.as_deref().filter(|_| l.side > 0.0 && !l.phone)?;
    let m = app.member(id)?;
    let (over, go, only) = (id.to_owned(), id.to_owned(), id.to_owned());
    let role = first_line(s(m, "role"));
    let mut names = col().grow(1.0).min_w(0.0).child(text(s(m, "name").to_owned()).font(theme::strong()).color(l.t.ink).truncate());
    if !role.is_empty() {
        names = names.child(text(role.clone()).font(theme::small()).color(l.t.mut_).truncate());
    }
    let head = row()
        .key("card-open")
        .role("button")
        .label(format!("{} {role}", s(m, "name")).trim_end().to_owned())
        .help("Open their page")
        .focusable(true)
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(face(m, 34.0))
        .child(names)
        .on_press(move |s: &mut App| {
            (s.nav.card, s.nav.want) = (None, None);
            s.go(Page::Member(go.clone()));
        });
    let (doing, _, says) = app.doing(m);
    let tone = if doing == Doing::Asks { l.t.ask } else { l.t.mut_ };
    let jobs = app.jobs(id);
    let mut c = super::menu("crew-card", 320.0, l).child(head);
    if jobs.is_empty() {
        c = c.child(text(says).font(theme::row()).color(tone).px(12.0).pb(8.0).wrap().max_lines(3));
    }
    c = c.children(jobs.iter().take(6).map(|(id, t)| {
        let to = (*id).clone();
        row()
            .key(format!("job-{id}"))
            .role("button")
            .label(super::aloud(t, s(t, "title")))
            .focusable(true)
            .w_full()
            .h(l.tall(32.0))
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(theme::round(8.0))
            .my(1.0)
            .hover_fill(l.t.hov)
            .child(dot(t, l))
            .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
            .child(text(ago(wisp_view::model::updated(t))).font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0))
            .on_press(move |s: &mut App| {
                (s.nav.card, s.nav.want) = (None, None);
                s.go(Page::Task(to.clone()));
            })
    }));
    let on = app.nav.only.as_deref() == Some(id);
    c = c.child(
        super::prompt::option("card-only", if on { "Show everyone's tasks" } else { "Only their tasks in the list" }, None, false, l)
            .on_press(move |s: &mut App| s.only_member(&only)),
    );
    Some(
        c.hit()
            .on_hover_change(move |s: &mut App, inside: bool, _: &mut rune::Tx| s.point_at(inside.then_some(over.as_str())))
            .anchored("go-crew", rune::Side::Right, rune::Align::Start, 8.0)
            .anchored_margin(12.0),
    )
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
        _ if app.crew.is_empty() && !app.crew_bad.is_empty() => "The crew couldn\u{2019}t be read".to_owned(),
        _ if app.crew.is_empty() => "Nobody works for you yet".to_owned(),
        (1, _) => format!("{} needs you", asks[0]),
        (n, _) if n > 1 => format!("{} need you", join(&asks)),
        (_, 1) => format!("{} is working", works[0]),
        (_, n) if n > 1 => format!("{} are working", join(&works)),
        _ => "Everyone is free".to_owned(),
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let tab = |k: &'static str, name: &str, to: usize| {
        let on = app.crew_tab == to;
        text(name.to_owned())
            .key(k)
            .role("tab")
            .checked(on)
            .focusable(true)
            .min_w(if l.finger { 44.0 } else { 0.0 })
            .px(4.0)
            .mx(-4.0)
            .py(if l.finger { 12.0 } else { 8.0 })
            .font(if on { theme::row_b() } else { theme::row() })
            .color(if on { l.t.ink } else { l.t.mut_ })
            .on_press(move |s: &mut App| {
                s.crew_tab = to;
                if to == 2 {
                    s.read_record();
                }
            })
    };
    let n = app.crew.len();
    let lost = n == 0 && !app.crew_bad.is_empty();
    let sub = match n {
        0 if lost => app.crew_bad.clone(),
        0 => "A member has a name, one kind of work and a memory.".to_owned(),
        1 => "One member, with one kind of work".to_owned(),
        n => format!("{n} members, each with one kind of work"),
    };
    let mut bar = row().w_full().h(32.0).mt(20.0).mb(8.0).gap(16.0).center_y();
    if n > 0 {
        bar = bar
            .child(tab("crew-list", "List", 0))
            .child(tab("crew-map", if l.phone { "Map" } else { "Who hands work to whom" }, 1))
            .child(tab("crew-record", "How they did", 2));
    }
    let add = button("crew-add", "Add", true, l).label("Add a member").on_press(|s: &mut App, tx: &mut rune::Tx| {
        s.add_member("crew-add", tx);
    });
    let mut c = col().w_full().child(super::titled(sentence(app), sub, add, l)).children((n > 0).then_some(bar));
    if lost {
        c = c.child(super::desk::act("try-crew", "Try again", l).ml(-8.0).mt(12.0).self_start().on_press(App::ask_crew));
    }
    if app.crew_tab == 2 && n > 0 {
        c = c.child(super::member::record(app, l));
    } else if app.crew_tab == 1 && n > 0 {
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
                .h(l.tall(36.0))
                .px(12.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.hov)
                .child(face(x, 22.0))
                .child(text(name.clone()).font(theme::row()).color(l.t.ink))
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
        _ => task.and_then(|id| app.task(id)).filter(|t| s(t, "state") != "done").map(|t| dot(t, l)),
    };
    let now = row()
        .w(if l.phone { l.width - 100.0 } else { ((l.width - l.side - 48.0).min(l.col) * 0.47).min(330.0) })
        .shrink_by(if l.phone { 1.0 } else { 0.0 })
        .gap(8.0)
        .center_y()
        // beside them its room is there with nothing to mark, so the words line up; under their name nothing stands before it
        .children((mark.is_some() || !l.phone).then(|| el().size(16.0, 16.0).center().shrink_by(0.0).children(mark)))
        .child(text(first_line(&says)).font(theme::row()).color(l.t.mut_).truncate());
    let of = id.clone();
    let heard = [s(m, "name").to_owned(), role(m), first_line(&says)];
    let heard = heard.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". ");
    row()
        .key(format!("m-{id}"))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.member_menu(&of, at, tx))
        .role("button")
        .label(heard)
        .focusable(true)
        .px(12.0)
        .py(8.0)
        .mx(-12.0)
        .gap(16.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(face(m, 36.0).opacity(if off { 0.45 } else { 1.0 }))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(s(m, "name").to_owned()).font(theme::row_b()).color(if off { l.t.mut_ } else { l.t.ink }).truncate())
                .child(text(role(m)).font(theme::row()).color(l.t.mut_).truncate())
                // a phone has no room for it beside them
                .children(l.phone.then(|| now.clone())),
        )
        .children((!l.phone).then_some(now))
        .on_press(move |s: &mut App| s.go(Page::Member(id.clone())))
}

fn role(m: &Value) -> String {
    if s(m, "role").is_empty() { first_line(s(m, "brief")) } else { s(m, "role").to_owned() }
}

/// Everyone in a hand-over as a box, an arrow to whoever they give work to.
fn who_hands(app: &App, l: &Look) -> El {
    const W: f32 = 158.0;
    const H: f32 = 72.0;
    const DX: f32 = 212.0;
    const DY: f32 = 106.0;
    let hands = app.hand_overs();
    let at = map(&hands);
    if at.is_empty() {
        return words(
            "nobody",
            "Nobody hands work on yet. Add someone under Hand work to on a member's page, or start one when another reports.",
            theme::row(),
            l.t.mut_,
        )
        .mt(12.0);
    }
    let xy = |id: &str| at.iter().find(|x| x.0 == id).map_or((0.0, 0.0), |(_, c, r)| (cells(*c) * DX, cells(*r) * DY));
    let (cols, rows) = at.iter().fold((0, 0), |m, x| (m.0.max(x.1), m.1.max(x.2)));
    // the way back runs under the boxes
    let turns = hands.iter().any(|(a, b)| xy(b).0 <= xy(a).0);
    let foot = if turns { DY - H } else { 0.0 };
    let mut c = el().key("map").w(cells(cols).mul_add(DX, W)).h(cells(rows).mul_add(DY, H) + foot).mt(12.0).shrink_by(0.0);
    for (i, (a, b)) in hands.iter().enumerate() {
        let ((ax, ay), (bx, by)) = (xy(a), xy(b));
        // out of a box's side, along the gap before the next, then into the other's side
        let (from, to, mid) = (ax + W + 8.0, bx - 8.0, bx - (DX - W) / 2.0);
        let (y1, y2) = (ay + H / 2.0, by + H / 2.0);
        let mut arrow = el().key(format!("arrow-{i}")).absolute(0.0, 0.0);
        if (y1 - y2).abs() < 1.0 && to > from {
            arrow = arrow.child(el().absolute(from, y1 - 0.8).w(to - from).h(1.6).fill(l.t.mut_));
        } else if to <= from {
            // back to someone before them: out of the foot of one, into the foot of the other
            let (out, back) = (ax + W / 2.0 + 14.0, bx + W / 2.0 - 14.0);
            let (low, end) = (ay + H + 6.0, by + H + 8.0);
            let under = (ay.max(by) + H + (DY - H) / 2.0).max(end + 6.0);
            c = c.child(
                arrow
                    .child(el().absolute(out - 0.8, low).w(1.6).h(under - low).fill(l.t.mut_))
                    .child(el().absolute(back.min(out) - 0.8, under - 0.8).w((out - back).abs() + 1.6).h(1.6).fill(l.t.mut_))
                    .child(el().absolute(back - 0.8, end).w(1.6).h(under - end).fill(l.t.mut_))
                    .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(-std::f32::consts::FRAC_PI_2).absolute(back - 6.5, end - 4.0)),
            );
            continue;
        } else {
            arrow = arrow
                .child(el().absolute(from, y1 - 0.8).w((mid - from).max(0.0)).h(1.6).fill(l.t.mut_))
                .child(el().absolute(mid - 0.8, y1.min(y2)).w(1.6).h((y1 - y2).abs()).fill(l.t.mut_))
                .child(el().absolute(mid, y2 - 0.8).w(to - mid).h(1.6).fill(l.t.mut_));
        }
        c = c.child(arrow.child(ic(&icons::CHEV, 14.0, l.t.mut_).absolute(to - 9.0, y2 - 6.5)));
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
                .gap(12.0)
                .center_y()
                .radius(theme::round(12.0))
                .fill(l.t.up)
                .hover_fill(l.t.hov)
                .child(face(m, 32.0))
                .child(text(s(m, "name").to_owned()).font(theme::row_b()).color(l.t.ink).truncate())
                .on_press(move |s: &mut App| s.go(Page::Member(go.clone()))),
        );
    }
    let rest: Vec<&str> = app.crew.iter().filter(|m| !at.iter().any(|x| x.0 == s(m, "id"))).map(|m| s(m, "name")).collect();
    let says = match rest.as_slice() {
        [] => None,
        [one] => Some(format!("{one} works alone")),
        [head @ .., last] => Some(format!("{} and {last} work alone", head.join(", "))),
    };
    let alone = says.map(|x| words("alone", x, theme::row(), l.t.mut_).mt(16.0));
    col().w_full().child(el().w_full().scroll_x().child(c)).children(alone)
}

pub fn member(app: &App, id: &str, l: &Look) -> El {
    let Some(m) = app.member(id) else {
        let c = words("gone", if app.crew.is_empty() { "Opening" } else { "They're not in the crew any more." }, theme::body(), l.t.mut_);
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
        }),
        button("pause", if paused(m) { "Resume" } else { "Pause" }, false, l).on_press(move |s: &mut App| s.pause_member(&i)),
    ];
    let mut c = col().w_full().child(row().w_full().gap(16.0).center_y().child(big_face(m, l)).child(
        col().grow(1.0).min_w(0.0).child(words("line", title, theme::title(), l.t.ink)).child(words(
            "sub",
            format!("Starts {}", crate::compose::lower(&starts(m))),
            theme::body(),
            l.t.mut_,
        )),
    ));
    c = c.children(super::member::offers(app, m, l));
    let jobs = app.jobs(id);
    let (asks, rest): (Vec<_>, Vec<_>) = jobs.into_iter().partition(|(_, t)| matches!(s(t, "state"), "waiting" | "asking" | "error"));
    if !asks.is_empty() {
        c = c.child(col().w_full().mt(24.0).gap(12.0).children(asks.iter().map(|(id, t)| card(app, id, t, l)).collect::<Vec<_>>()));
    }
    let (now, mut over): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(_, t)| s(t, "state") == "running");
    over.sort_by_key(|(_, t)| std::cmp::Reverse(wisp_view::model::updated(t)));
    let lines = |list: &[(&String, &Value)]| -> Vec<El> {
        let under = |t: &Value| first_line(if s(t, "state") == "running" { s(t, "live") } else { s(t, "preview") });
        list.iter().map(|(id, t)| line(app, id, t, s(t, "title"), &under(t), l)).collect()
    };
    if !now.is_empty() {
        c = c.child(super::home::section("Now", lines(&now), l));
    }
    // each run once: as its task while that's still here, as the log's line after
    let before: Vec<&Value> = log(m).into_iter().filter(|x| !over.iter().chain(&now).any(|(id, _)| *id == s(x, "sessionId"))).collect();
    if !before.is_empty() || !over.is_empty() {
        let older = before.iter().take(20).enumerate().map(|(i, x)| {
            let go = s(x, "sessionId").to_owned();
            row()
                .key(format!("before-{i}"))
                .role("button")
                .label(log_line(x))
                .focusable(true)
                .h(l.tall(40.0))
                .px(12.0)
                .mx(-12.0)
                .gap(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.up)
                .child(ic(&icons::CHECK, 14.0, l.t.mut_))
                .child(text(format!("One it did, gone since: {}", log_line(x))).font(theme::row()).color(l.t.mut_).grow(1.0).truncate())
                .child(text(ago(x.get("at").and_then(Value::as_i64).unwrap_or(0))).font(theme::small()).color(l.t.mut_))
                .on_press(move |s: &mut App| {
                    if !go.is_empty() {
                        s.go(Page::Task(go.clone()));
                    }
                })
        });
        let rows = lines(&over).into_iter().chain(older).collect();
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
                        .ml(8.0 + l.inset())
                        // the bar beside it leaves the clock its room by itself
                        .mt(l.over())
                        .on_press(|s: &mut App| s.go(Page::Crew)),
                )
                .child(header(Some(name), Some(role(m)), acts, &l.led()).shrink()),
        )
        .child(column("member", c, l))
        .child(prompt::view(app, None, Vec::new(), l));
    if !app.about {
        return mid.w_full();
    }
    let room = l.width - l.side;
    // beside it the page needs room for its own words and the box
    if l.phone || room < 380.0 + 460.0 {
        return super::member::about(app, m, room, l);
    }
    row().w_full().h_full().child(mid).child(super::member::about(app, m, 380.0, l))
}

fn log(m: &Value) -> Vec<&Value> {
    let mut v: Vec<&Value> = m.get("log").and_then(Value::as_array).into_iter().flatten().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.get("at").and_then(Value::as_i64)));
    v
}

/// A place on the map as a number to draw with: a crew is never so big this loses anything.
fn cells(n: usize) -> f32 {
    u16::try_from(n).map_or(0.0, f32::from)
}
