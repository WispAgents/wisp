//! The one sidebar: where to go, then every task you still have, by project, one line each.

use rune::{El, Icon, col, el, row, text};
use wisp_sync::client::State as Conn;
use wisp_view::model::s;

use super::{Look, dot, ic, icon_button, key_hint, when};
use crate::icons;
use crate::scene::On;
use crate::state::{App, Page, Side};
use crate::theme;

const TASK_H: f32 = 32.0;

fn place(key: &str, i: &'static Icon, label: &str, on: bool, tail: Option<El>, l: &Look) -> El {
    let mut r = row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .h(l.line(44.0, 32.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov);
    // where you are is a step over what's only pointed at
    if on {
        r = r.fill(l.t.line).hover_fill(l.t.line);
    }
    r = r.child(ic(i, 16.0, l.t.mut_)).child(text(label.to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).truncate());
    match tail {
        Some(x) => r.child(x),
        None => r,
    }
}

/// What's here is what it last said: worth knowing before you act on it.
fn lost(app: &App, l: &Look) -> Option<El> {
    let lost = match app.conn {
        Conn::Live => None,
        Conn::Incompatible => Some("This app and its wisp are too far apart. Update both."),
        _ => Some("Reconnecting"),
    };
    lost.filter(|_| app.loaded).map(|say| {
        row()
            .key("lost")
            .role("status")
            .px(12.0)
            .py(6.0)
            .gap(8.0)
            .center_y()
            .child(super::ring(12.0, l))
            .child(text(say).font(theme::small()).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
    })
}

/// The apps of My Stuff you keep in the sidebar.
fn kept(app: &App, l: &Look) -> Vec<El> {
    let one = |it: &serde_json::Value| {
        let id = s(it, "id").to_owned();
        let on = app.page == Page::App(id.clone());
        place(&format!("go-app-{id}"), &icons::APP, s(it, "title"), on, None, l).on_press(move |s: &mut App| s.go(Page::App(id.clone())))
    };
    app.pinned("home").into_iter().map(one).collect()
}

pub fn view(app: &App, l: &Look) -> El {
    let need = super::home::needs(app).len();
    let count = (need > 0).then(|| text(need.to_string()).font(theme::small_b()).color(l.t.ask));
    let hint = row().gap(8.0).center_y().children(count).children((!l.finger).then(|| key_hint(crate::keys::NEW, l)));
    let later = super::lists::for_later(app).len();
    let row_h = l.line(46.0, TASK_H);
    let mut top = col()
        .key("places")
        .w_full()
        .child(
            place("go-new", &icons::EDIT, "New task", app.page == Page::New && app.find.is_none(), Some(hint), l)
                // the page also says what needs you, so its count is here
                .label(if need > 0 { format!("New task, {need} for you") } else { "New task".to_owned() })
                .on_press(|s: &mut App, tx: &mut rune::Tx| {
                    s.go(Page::New);
                    tx.focus("prompt", false);
                }),
        )
        .child(
            place("go-find", &icons::SEARCH, "Search", app.find.is_some(), (!l.finger).then(|| key_hint(crate::keys::SEARCH, l)), l)
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_find(tx)),
        );
    for at in crate::change::placed(&["crew", "automations", "stuff", "later"], &app.shape.hide, &app.shape.order) {
        top = match at {
            "crew" => top.child(
                place("go-crew", &icons::CREW, "Crew", matches!(app.page, Page::Crew | Page::Member(_)), faces(app, l), l)
                    .on_press(|s: &mut App| s.go(Page::Crew)),
            ),
            "automations" => top.child(
                place("go-scheduled", &icons::BOLT, "Automations", app.page == Page::Scheduled, None, l)
                    .on_press(|s: &mut App| s.go(Page::Scheduled)),
            ),
            "stuff" => top
                .child(
                    place("go-stuff", &icons::STUFF, "My Stuff", app.page == Page::Stuff, None, l)
                        .on_press(|s: &mut App| s.go(Page::Stuff)),
                )
                .children(kept(app, l)),
            _ if later > 0 => {
                let many = text(later.to_string()).font(theme::small()).color(l.t.mut_);
                top.child(
                    place("go-later", &icons::LATER, "For later", app.page == Page::Later, Some(many), l)
                        .label(format!("For later, {later}"))
                        .on_press(|s: &mut App| s.go(Page::Later)),
                )
            }
            _ => top,
        };
    }
    top = top.children(app.pieces_in("shell.side").map(|u| {
        let id = s(u, "id").to_owned();
        let on = app.page == Page::Piece(id.clone());
        place(&format!("go-piece-{id}"), &icons::PIECE, s(u, "title"), on, None, l)
            .on_press(move |s: &mut App| s.go(Page::Piece(id.clone())))
    }));
    // a phone on its side is too low for all of this over a list: it scrolls with it
    let low = l.finger && l.height < 520.0;
    let mut over = Some(col().w_full().child(top).children(super::boxes::lines(app, row_h, l)).children(only(app, row_h, l)));
    let first = if low { over.take() } else { None };
    // over a scene a heading that stayed would need a ground of its own: it goes up with its tasks
    let under = app.scenes.under(On::Side, l.t.dark, 0.0);
    let stays = under.is_none();
    let list = col().key("tasks").grow(1.0).min_h(0.0).w_full().mt(8.0).scroll(rune::ScrollSpec::default());
    // it opens at the top, not at the tasks that came first: what you see is held in place only once you've scrolled
    let list = if low || !app.nav.down { list.no_scroll_anchor() } else { list };
    let list = list.on_scroll_offset_state(|s: &mut App, at, _| s.nav.down = at.offset[1] > 1.0);
    let list = list.children(first).child(
        col()
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(app.side.len(), row_h, side_key, {
                let l = *l;
                move |s: &App, i| {
                    let r = line(s, i, &l);
                    // whose tasks these are stays in sight as they scroll
                    if stays && matches!(s.side.get(i), Some(Side::Project(_))) { r.fill(l.t.side).sticky_top(0.0) } else { r }
                }
            })
            .virtual_sticky_headers(app.side.iter().enumerate().filter(|x| stays && matches!(x.1, Side::Project(_))).map(|x| x.0)),
    );
    col()
        .key("side")
        .w(if l.phone { (l.width * 0.86).min(330.0) } else { l.side })
        .h_full()
        .fill(l.t.side)
        .children(under)
        .px(8.0)
        .pt(if l.phone { l.top + 12.0 } else { super::BAR + l.clock })
        .pb(8.0 + if l.phone { l.bottom } else { 0.0 })
        .children((!l.phone).then(|| el().key("side-bar").window_drag().absolute(0.0, 0.0).w_full().h(super::BAR + l.clock)))
        .children(over)
        .child(list)
        .children(lost(app, l))
        .children(newer(app, row_h, l))
        .child(foot(app, row_h, l))
        .children((!l.phone).then(|| grip(l)))
}

/// A newer wisp is out.
fn newer(app: &App, row_h: f32, l: &Look) -> Option<El> {
    let u = app.got("update");
    let on = s(u, "status") != "idle" && !s(u, "status").is_empty();
    if !on && u.get("available") != Some(&serde_json::Value::Bool(true)) {
        return None;
    }
    let says = if on { "Updating wisp".to_owned() } else { format!("Update to {}", s(u, "latest")) };
    let r = row().key("newer").w_full().mt(6.0).h(row_h).px(12.0).gap(8.0).center_y().radius(theme::round(8.0));
    Some(if on {
        r.child(el().size(16.0, 16.0).center().child(super::ring(12.0, l))).child(text(says).font(theme::row()).color(l.t.mut_).truncate())
    } else {
        r.role("button")
            .label(says.clone())
            .focusable(true)
            .hover_fill(l.t.hov)
            .child(ic(&icons::DOWN, 16.0, l.t.run))
            .child(text(says).font(theme::row()).color(l.t.ink).truncate())
            .on_press(App::update)
    })
}

/// What sits at the bottom: what's settled, then you, the settings, light or dark.
fn foot(app: &App, row_h: f32, l: &Look) -> El {
    let said = |key: &str, i: &'static Icon, name: String| {
        row()
            .key(key.to_owned())
            .role("button")
            .label(name.clone())
            .focusable(true)
            .h(row_h)
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(theme::round(8.0))
            .hover_fill(l.t.hov)
            .child(ic(i, 16.0, l.t.mut_))
            .child(text(name).font(theme::row()).color(l.t.mut_).truncate().min_w(0.0).shrink())
    };
    let v = app.got("grid");
    let who = if v.get("signedIn") == Some(&serde_json::Value::Bool(true)) {
        wisp_view::model::s(v, "handle")
    } else {
        app.on_cloud().map_or("", |g| g.1)
    };
    let who = if who.is_empty() { "Sign in".to_owned() } else { who.to_owned() };
    let settled = said("go-settled", &icons::SETTLED, "Settled".to_owned());
    // a phone is on one of several computers: which, and the way to another
    let on = crate::pocket::is();
    let you =
        if on { said("go-pocket", &icons::PC, app.home_name()) } else { said("go-account", &icons::PERSON, who) }.grow(1.0).min_w(0.0);
    col()
        .w_full()
        .pt(8.0)
        .child(
            settled
                .w_full()
                .fill(if app.page == Page::Settled { l.t.line } else { rune::Color::TRANSPARENT })
                .on_press(|s: &mut App| s.go(Page::Settled)),
        )
        .child(
            row()
                .w_full()
                // their marks end where the keys and times above them do
                .pr(4.0)
                .center_y()
                .child(you.on_press(move |s: &mut App, tx: &mut rune::Tx| if on { s.show_pocket(true) } else { s.grid_menu(tx) }))
                .child(
                    icon_button("go-settings", &icons::GEAR, "Settings", l)
                        .fill(if matches!(app.page, Page::Settings(_)) { l.t.line } else { rune::Color::TRANSPARENT })
                        .on_press(|s: &mut App| s.go(Page::Settings(crate::settings::Part::General))),
                )
                .child(icon_button("theme", &icons::SUN, "Light or dark", l).on_press({
                    let dark = l.t.dark;
                    move |s: &mut App| {
                        s.dark = Some(!dark);
                        s.keep();
                    }
                })),
        )
}

/// How wide it is on a desktop, until it's dragged.
const WIDE: i64 = 272;

#[allow(clippy::cast_precision_loss)] // a width in points
pub fn wide(app: &App) -> f32 {
    app.nav.w.unwrap_or(WIDE).clamp(210, 440) as f32
}

/// Puts the sidebar away and brings it back, in the window's top bar.
pub fn fold(l: &Look) -> El {
    let x = if l.side > 0.0 { l.side - 44.0 } else { l.lead };
    let name = if l.side > 0.0 { "Hide the sidebar" } else { "Show the sidebar" };
    icon_button("fold", &icons::NAV, name, l)
        .help(format!("{name} ([)"))
        .absolute(x, l.clock + (super::BAR - if l.finger { 44.0 } else { 32.0 }) / 2.0)
        .on_press(App::toggle_side)
}

/// The sidebar's edge, to drag.
fn grip(l: &Look) -> El {
    el().key("side-grip").w(9.0).h_full().absolute(l.side - 5.0, 0.0).cursor(rune::Cursor::ResizeColumn).on_drag(
        |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
            if d.phase == rune::Phase::Down {
                d.data = wide(s);
            }
            #[allow(clippy::cast_possible_truncation)] // the window is far narrower than that
            let w = (d.data + d.dx).round() as i64;
            s.nav.w = Some(w.clamp(210, 440));
            if d.phase == rune::Phase::Up {
                s.keep();
            }
        },
    )
}

/// The crew's faces: who's at work or asks first, as many as fit beside the word. Pointing at one says what they're at, and
/// offers their tasks alone; a press is the row's own, so Crew opens wherever you press it.
fn faces(app: &App, l: &Look) -> Option<El> {
    if app.crew.is_empty() {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a handful
    let fit = if l.phone { 4 } else { (((l.side - 150.0) / 26.0) as usize).clamp(2, 6) };
    let more = app.crew.len().saturating_sub(fit);
    let one = |(m, d): &(&serde_json::Value, crate::crew::Doing)| {
        let id = s(m, "id").to_owned();
        let on = app.nav.only.as_deref() == Some(&id);
        let quiet = *d >= crate::crew::Doing::Free && !on;
        let f = el().key(format!("face-{id}")).size(24.0, 24.0).radius(theme::round(8.0)).center().child(super::crew::face(m, 16.0));
        let f = if on { f.fill(l.t.line) } else { f.opacity(if quiet { 0.55 } else { 1.0 }) };
        if l.phone {
            return f;
        }
        f.on_hover_change(move |s: &mut App, inside: bool, _: &mut rune::Tx| s.point_at(inside.then_some(id.as_str())))
    };
    let more = (more > 0).then(|| text(format!("+{more}")).font(theme::small()).color(l.t.mut_).nowrap().pl(4.0));
    Some(row().gap(2.0).center_y().children(app.faces(fit).iter().map(one)).children(more))
}

/// Whose tasks the list is down to, and the way back to all of them.
fn only(app: &App, row_h: f32, l: &Look) -> Option<El> {
    let id = app.nav.only.as_deref()?;
    let m = app.member(id)?;
    let name = s(m, "name");
    let bar = row()
        .key("only")
        .role("button")
        .label(format!("Only {} tasks. Show everyone's", crate::crew::whose(name)))
        .focusable(true)
        .w_full()
        .mt(8.0)
        .h(row_h)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .hover_fill(l.t.hov)
        .child(super::crew::face(m, 16.0))
        .child(text(format!("Only {} tasks", crate::crew::whose(name))).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
        .child(ic(&icons::X, 14.0, l.t.mut_))
        .on_press({
            let id = id.to_owned();
            move |s: &mut App| s.only_member(&id)
        });
    let none = app.side.is_empty().then(|| text(format!("No tasks for {name} yet")).font(theme::row()).color(l.t.mut_).px(12.0).pt(12.0));
    Some(col().w_full().shrink_by(0.0).child(bar).children(none))
}

fn side_key(s: &App, i: usize) -> std::borrow::Cow<'_, str> {
    match s.side.get(i) {
        Some(Side::Project(p)) => format!("p:{p}").into(),
        Some(Side::Task(id)) => id.as_str().into(),
        None => format!("gone-{i}").into(),
    }
}

/// A task in hand, over the list.
struct Held(String);

/// A project in hand.
struct HeldProject(String);

/// Going down the list it lands under the one it's let go on, going up over it.
fn goes_below(s: &App, moved: &str, on: &str) -> bool {
    let at = |x: &str| s.side.iter().position(|y| matches!(y, Side::Project(p) if p == x));
    at(moved) < at(on)
}

/// A project's heading you can drag over another's: it lands above it going up, below it going down.
fn moves_project(app: &App, id: &str, h: f32, r: El, l: &Look) -> El {
    let (me, name, on, over, to) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned());
    let (ink, bg, line, w) = (l.t.ink, l.t.up, l.t.line, l.side - 16.0);
    let mut r = r
        .draggable(move |_: &App| Some(rune::DragPayload::new(HeldProject(me.clone()))))
        .drag_preview(move |_: &App| {
            // short, so where it lands shows beside it
            row()
                .max_w(w * 0.6)
                .h(28.0)
                .px(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .fill(bg)
                .border(1.0, line)
                .child(text(name.clone()).font(theme::small_b()).color(ink).truncate())
        })
        .accepts_payload(move |_: &App, p: &rune::DragPayload| p.downcast_ref::<HeldProject>().is_some_and(|x| x.0 != on))
        .on_payload_hover(move |s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| {
            s.over = p.point().map(|_| (format!("in-{over}"), false));
        })
        .on_payload_drop(move |s: &mut App, p: &rune::DragPayload, _: rune::PointerEvent, _: &mut rune::Tx| {
            s.over = None;
            if let Some(x) = p.downcast_ref::<HeldProject>() {
                let after = goes_below(s, &x.0, &to);
                s.land_project(&x.0, &to, after);
            }
        })
        .on_payload_drag_end(|s: &mut App, _: rune::PayloadDragOutcome, _: &mut rune::Tx| s.over = None);
    if app.over.as_ref().is_some_and(|x| x.0 == format!("in-{id}")) {
        r = r.child(el().key("lands").absolute(0.0, h - 28.0).w(l.side - 16.0).h(28.0).radius(theme::round(8.0)).border(1.5, l.t.run));
    }
    r
}

/// A row you can drag to another place in its list, with a line where it would land.
fn moves(app: &App, id: &str, title: &str, h: f32, r: El, l: &Look) -> El {
    // a project let go over another's tasks lands by that project
    let of = app.task(id).map(|t| app.project(t)).filter(|p| app.projects().list.iter().any(|x| x.id == *p)).unwrap_or_default();
    let (of2, of3) = (of.clone(), of.clone());
    let (me, on, over, to, look, title) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned(), *l, title.to_owned());
    let mut r = r
        .draggable(move |_: &App| Some(rune::DragPayload::new(Held(me.clone()))))
        .drag_preview(move |_: &App| {
            let l = &look;
            row()
                .h(32.0)
                .max_w(240.0)
                .px(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .fill(l.t.bg)
                .border(1.0, l.t.line)
                .shadow(4.0, 16.0, l.t.shade)
                .child(text(title.clone()).font(theme::row()).color(l.t.ink).truncate())
        })
        .accepts_payload(move |s: &App, p: &rune::DragPayload| {
            p.downcast_ref::<Held>().is_some_and(|x| s.may_land(&x.0, &on))
                || p.downcast_ref::<HeldProject>().is_some_and(|x| !of.is_empty() && x.0 != of)
        })
        .on_payload_hover(move |s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| {
            let whole = p.payload().downcast_ref::<HeldProject>().is_some();
            s.over = p.point().map(|at| if whole { (format!("in-{of2}"), false) } else { (over.clone(), at.y > h / 2.0) });
        })
        .on_payload_drop(move |s: &mut App, p: &rune::DragPayload, at: rune::PointerEvent, _: &mut rune::Tx| {
            s.over = None;
            if let Some(x) = p.downcast_ref::<Held>() {
                s.land(&x.0, &to, at.y > h / 2.0);
            } else if let Some(x) = p.downcast_ref::<HeldProject>() {
                let after = goes_below(s, &x.0, &of3);
                s.land_project(&x.0, &of3, after);
            }
        })
        .on_payload_drag_end(|s: &mut App, _: rune::PayloadDragOutcome, _: &mut rune::Tx| s.over = None);
    if let Some((_, after)) = app.over.as_ref().filter(|x| x.0 == id) {
        let y = if *after { h - 1.0 } else { -1.0 };
        r = r.child(el().key("lands").absolute(12.0, y).w(l.side - 40.0).h(2.0).radius(1.0).fill(l.t.run));
    }
    r
}

/// What started it when you didn't: a trigger or a recipe, and which.
#[must_use]
pub fn began(t: &serde_json::Value) -> Option<(&'static Icon, String)> {
    let o = t.pointer("/ext/wisp.automations/origin").or_else(|| t.get("origin"))?;
    let (i, by) = match s(o, "kind") {
        "trigger" => (&icons::AGAIN, "trigger"),
        "recipe" => (&icons::BOLT, "recipe"),
        _ => return None,
    };
    let name = s(o, "name");
    Some((i, if name.is_empty() { format!("Started by a {by}") } else { format!("Started by the {by} {name}") }))
}

/// How many check-ins stand behind this line, to press.
fn others(id: &str, runs: bool, n: usize, open: bool, l: &Look) -> El {
    let (id, says) = (
        id.to_owned(),
        if open { format!("Show one line for all {n}") } else { format!("Show all {n} {}", if runs { "runs" } else { "check-ins" }) },
    );
    row()
        .key("same")
        .role("button")
        .label(says.clone())
        .help(says)
        .expanded(open)
        .focusable(true)
        .h(l.tall(24.0))
        .px(4.0)
        .gap(4.0)
        .center_y()
        .radius(theme::round(6.0))
        .hover_fill(l.t.line)
        .child(text(n.to_string()).font(theme::small()).color(l.t.mut_))
        .child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
        .on_press(move |s: &mut App| s.fold_same(&id))
}

fn line(app: &App, i: usize, l: &Look) -> El {
    let h = l.line(46.0, TASK_H);
    match app.side.get(i) {
        Some(Side::Project(p)) => {
            let shut = app.folded.contains(p);
            let of = p.clone();
            let turn = if shut { 0.0 } else { std::f32::consts::FRAC_PI_2 };
            let chev = el().group_opacity(if shut { 1.0 } else { 0.0 }, 1.0).child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(turn));
            // closed, it says how many it holds, and whether one of them needs you
            let holds = app
                .under
                .get(p)
                .map(|(n, asks)| text(n.to_string()).font(theme::small()).color(if *asks { l.t.ask } else { l.t.mut_ }).shrink_by(0.0));
            let name = row()
                .key("fold")
                .role("button")
                .label(p.clone())
                .expanded(!shut)
                .focusable(true)
                .h(l.tall(24.0))
                .gap(6.0)
                .center_y()
                .pt(if l.finger { 20.0 } else { 0.0 })
                .grow(1.0)
                .min_w(0.0)
                .child(text(p.clone()).font(theme::small_b()).color(l.t.mut_).truncate().shrink().min_w(0.0))
                .children(holds)
                .child(chev)
                .on_press(move |s: &mut App| s.fold_project(&of));
            if !app.projects().list.iter().any(|x| x.id == *p) {
                return row().key(format!("in-{p}")).w_full().h(h).pl(12.0).pr(4.0).items_end().hover_group().child(name);
            }
            let (add, menu) = (p.clone(), p.clone());
            let r = row()
                .key(format!("in-{p}"))
                .w_full()
                .h(h)
                .pl(12.0)
                .pr(4.0)
                .items_end()
                .hover_group()
                .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.project_menu(&menu, at, tx))
                .child(name)
                // a finger can't find it by pointing: it's in the menu a long press opens
                .children((!l.finger).then(|| {
                    super::icon_button("add", &crate::icons::PLUS, "New task in it", l)
                        .size(24.0, 24.0)
                        .group_opacity(0.0, 1.0)
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.new_in(&add, tx))
                }));
            if l.phone { r } else { moves_project(app, p, h, r, l) }
        }
        Some(Side::Task(id)) => {
            let Some(t) = app.task(id) else { return el().h(h) };
            let go = id.clone();
            let mut r = row()
                .role("button")
                .label(match app.same.get(id) {
                    Some((n, ..)) => format!("{}, {n} of them", super::aloud(t, s(t, "title"))),
                    None => match began(t) {
                        Some((_, says)) => format!("{}. {says}", super::aloud(t, s(t, "title"))),
                        None => super::aloud(t, s(t, "title")),
                    },
                })
                .focusable(true)
                .w_full()
                .h(h)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov)
                .child(if super::home::to_merge(t).is_some() { super::asks(l) } else { dot(t, l) })
                .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).truncate())
                // runs of one job have one name: the agent tells them apart
                .children(
                    (!s(t, "groupId").is_empty() && app.same.get(id).is_none_or(|x| x.1))
                        .then(|| crate::logos::of(s(t, "agent"), &l.t))
                        .flatten()
                        .map(|x| super::ic(x.0, 14.0, x.1)),
                )
                .children(app.same.get(id).map(|(n, open, _)| others(id, !s(t, "title").ends_with("Check-in"), *n, *open, l)))
                .children(began(t).map(|(i, says)| ic(i, 14.0, l.t.mut_).key("began").label(says.clone()).help(says)))
                .children(super::work::aims(t).then(|| ic(&icons::GOAL, 14.0, l.t.mut_).key("aims").label("Works until its goal holds")))
                .children(app.doer(t).map(|m| super::crew::face(m, 16.0)))
                .child(when(t, l));
            // why it stopped, and who does it where: more than one line holds
            let whose = app.doer(t).map_or(String::new(), |m| s(m, "name").to_owned());
            let says = [super::home::failure(app, t).unwrap_or_default(), whose, super::home::by(app, id, t)];
            r = r.help(says.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". "));
            if app.page == Page::Task(id.clone()) {
                r = r.fill(l.t.line).hover_fill(l.t.line);
            }
            let r = super::with_menu(r, id).on_press(move |s: &mut App| s.go(Page::Task(go.clone())));
            if l.phone { r } else { moves(app, id, s(t, "title"), h, r, l) }
        }
        None => el().h(h),
    }
}
