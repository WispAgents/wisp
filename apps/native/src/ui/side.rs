//! The one sidebar: where to go, then every task you still have, by project, one line each.

use rune::{El, Icon, col, el, row, text};
use wisp_view::model::s;

use super::{Look, ic, icon_button, key_hint, when};
use crate::icons;
use crate::scene::On;
use crate::state::{App, Page, Side};
use crate::theme::{self, Ground};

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
        .my(1.0)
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

fn pad(app: &App, l: &Look) -> El {
    let hears = app.listen.as_ref().map(|x| if x.phase == crate::listen::Phase::Paused { "Paused" } else { "Listening" });
    let hint = match hears {
        Some(says) => Some(text(says).font(theme::small()).color(l.t.run).nowrap().shrink_by(0.0)),
        None => (!l.finger).then(|| key_hint(crate::keys::PAD, l)),
    };
    place("go-pad", &icons::LIST, "Pad", app.page == Page::Pad, hint, l).on_press(|s: &mut App| s.go(Page::Pad))
}

/// Your calls, or whom to call; it says when one waits for your answer.
fn calls(app: &App, l: &Look) -> El {
    let need = app.calls_on().filter(|c| c.needs().is_some()).count();
    let says = if need == 1 { "1 needs you".to_owned() } else { format!("{need} need you") };
    let tail = if need > 0 {
        Some(text(says.clone()).font(theme::small()).color(l.t.ask).nowrap().shrink_by(0.0))
    } else {
        (!l.finger).then(|| key_hint(crate::keys::CALLS, l))
    };
    place("go-calls", &icons::CALL, "Calls", app.in_calls(), tail, l)
        .label(if need > 0 { format!("Calls, {says}") } else { "Calls".to_owned() })
        .on_press(App::open_calls)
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
    // with a project in hand nothing here is about to be pressed
    let mut calm = *l;
    if app.lifted().is_some() {
        calm.t.hov = l.t.side;
    }
    let l = &calm;
    let need = super::home::needs(app).len();
    let count = (need > 0).then(|| text(need.to_string()).font(theme::small_b()).color(l.t.ask));
    let hint = row().gap(8.0).center_y().children(count).children((!l.finger).then(|| key_hint(crate::keys::NEW, l)));
    let later = super::lists::for_later(app).len();
    let row_h = l.line(46.0, TASK_H);
    let new = place("go-new", &icons::EDIT, "New task", app.page == Page::New && app.find.is_none(), Some(hint), l)
        // the page also says what needs you, so its count is here
        .label(if need > 0 { format!("New task, {need} for you") } else { "New task".to_owned() })
        .on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.go(Page::New);
            tx.focus("prompt", false);
        });
    // a phone has no bar over it for Search to stand in
    let new = if l.phone { row().w_full().center_y().child(col().grow(1.0).min_w(0.0).child(new)).child(find(app, l)) } else { new };
    let mut top = col().key("places").w_full().child(new).children(app.calls().then(|| calls(app, l)));
    top = top.children(app.pad_on().then(|| pad(app, l)));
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
    let ground = match l.t.ground {
        // a phone's lies over the page
        _ if l.phone => l.t.side,
        Ground::Glass { side, .. } if app.clear => side,
        Ground::Sky { veil, .. } => veil,
        _ => l.t.side,
    };
    let stays = under.is_none() && ground == l.t.side;
    let list = col().key("tasks").grow(1.0).min_h(0.0).w_full().mt(8.0).scroll(rune::ScrollSpec::default());
    // it opens at the top, not at the tasks that came first: what you see is held in place only once you've scrolled
    let list = if low || !app.nav.down || app.lifted().is_some() { list.no_scroll_anchor() } else { list };
    let list = list.on_scroll_offset_state(|s: &mut App, at, _| s.nav.down = at.offset[1] > 1.0);
    let list = list.children(first).child(super::lift::onto(
        app,
        col()
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(app.side.len(), row_h, side_key, {
                let l = *l;
                move |s: &App, i| {
                    let r = line(s, i, &l);
                    // whose tasks these are stays in sight as they scroll
                    let head = stays && s.lifted().is_none() && matches!(s.side.get(i), Some(Side::Project(_)));
                    if head { r.fill(l.t.side).sticky_top(0.0) } else { r }
                }
            })
            .virtual_sticky_headers(app.side.iter().enumerate().filter(|x| stays && matches!(x.1, Side::Project(_))).map(|x| x.0)),
    ));
    let side = col()
        .key("side")
        .w(if l.phone { over_w(l) } else { l.side })
        .h_full()
        .fill(ground)
        .children(under)
        .px(8.0)
        .pt(if l.phone { l.top + 12.0 } else { super::BAR + l.clock })
        .pb(8.0 + if l.phone { l.bottom } else { 0.0 })
        .children((!l.phone).then(|| el().key("side-bar").window_drag().absolute(0.0, 0.0).w_full().h(super::BAR + l.clock)))
        .children(over)
        .child(list)
        .children(super::pocket::lost(app, l))
        .children(newer(app, row_h, l))
        .child(foot(app, row_h, l))
        .child(told(app))
        .children((!l.phone).then(|| grip(l)));
    super::lift::around(side)
}

/// Where a project went, for who can't see it move.
fn told(app: &App) -> El {
    el().key("told").role("status").label(app.moved_to.clone()).absolute(0.0, 0.0).size(1.0, 1.0)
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
        r.child(el().size(16.0, 16.0).center().child(super::at_work(12.0, l)))
            .child(text(says).font(theme::row()).color(l.t.mut_).truncate())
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
            .my(1.0)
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
    let many = super::lists::settled_count(app);
    let count = (many > 0).then(|| text(many.to_string()).font(theme::small()).color(l.t.mut_).nowrap());
    let settled = said("go-settled", &icons::SETTLED, "Settled".to_owned())
        .label(if many > 0 { format!("Settled, {many}") } else { "Settled".to_owned() })
        .child(el().grow(1.0))
        .children(count);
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
                .gap(2.0)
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

/// How wide it is over a phone's page.
pub fn over_w(l: &Look) -> f32 {
    (l.width * 0.86).min(330.0)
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

fn find(app: &App, l: &Look) -> El {
    icon_button("go-find", &icons::SEARCH, "Search", l)
        .help(format!("Search ({})", crate::keys::SEARCH))
        .fill(if app.find.is_some() { l.t.line } else { rune::Color::TRANSPARENT })
        .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_find(tx))
}

/// Search, beside what puts the sidebar away: before it, or after it once the sidebar is.
pub fn search(app: &App, l: &Look) -> El {
    let x = if l.side > 0.0 { l.side - 44.0 - l.next_button() } else { l.lead + l.next_button() };
    find(app, l).absolute(x, l.clock + (super::BAR - if l.finger { 44.0 } else { 32.0 }) / 2.0)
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
pub struct Held(pub String);

/// How it looks while you drag it.
pub fn in_hand(title: &str, l: &Look) -> El {
    row()
        .h(32.0)
        .max_w(240.0)
        .px(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(4.0, 16.0, l.t.shade)
        .child(text(title.to_owned()).font(theme::row()).color(l.t.ink).truncate())
}

/// A row you can drag to another place in its list, with a line where it would land.
fn moves(app: &App, id: &str, title: &str, h: f32, r: El, l: &Look) -> El {
    let (me, on, over, to, look, title) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned(), *l, title.to_owned());
    let mut r = r
        .draggable(move |_: &App| Some(rune::DragPayload::new(Held(me.clone()))))
        .drag_preview(move |_: &App| in_hand(&title, &look))
        .accepts_payload(move |s: &App, p: &rune::DragPayload| p.downcast_ref::<Held>().is_some_and(|x| s.may_land(&x.0, &on)))
        .on_payload_hover(move |s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| {
            s.over = p.point().map(|at| (over.clone(), at.y > h / 2.0));
        })
        .on_payload_drop(move |s: &mut App, p: &rune::DragPayload, at: rune::PointerEvent, _: &mut rune::Tx| {
            s.over = None;
            if let Some(x) = p.downcast_ref::<Held>() {
                s.land(&x.0, &to, at.y > h / 2.0);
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

/// When something last came of it; while ⌘ is held, the key that opens it, in the same room so nothing moves.
fn ends(app: &App, i: usize, t: &serde_json::Value, l: &Look) -> El {
    if let Some(c) = super::call::on_row(app, s(t, "id"), l) {
        return c;
    }
    let Some(n) = app.number_of(i) else { return when(t, l) };
    el().child(when(t, l).opacity(0.0)).child(
        row()
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center_y()
            .justify_end()
            .child(key_hint(&format!("\u{2318}{n}"), l).nowrap().shrink_by(0.0)),
    )
}

#[allow(clippy::too_many_lines)] // one kind of row after another
fn line(app: &App, i: usize, l: &Look) -> El {
    let h = l.line(46.0, TASK_H);
    match app.side.get(i) {
        Some(Side::Project(p)) => {
            let shut = app.folded.contains(p) || app.lifted().is_some();
            let of = p.clone();
            let turn = if shut { 0.0 } else { std::f32::consts::FRAC_PI_2 };
            let chev = el().group_opacity(if shut { 1.0 } else { 0.0 }, 1.0).child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(turn));
            // closed, it says how many it holds, and whether one of them needs you
            let holds = app
                .under
                .get(p)
                .map(|(n, asks)| text(n.to_string()).font(theme::small()).color(if *asks { l.t.ask } else { l.t.mut_ }).shrink_by(0.0));
            let name = row()
                .key(crate::order::heading(p))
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
            let (add, menu) = (p.clone(), p.clone());
            let r = row().key(format!("in-{p}")).w_full().h(h).pl(12.0).pr(4.0).items_end().hover_group();
            // what's pinned and what's in no project stay first
            if crate::order::stays(p) {
                return super::lift::mark(app, p, r.child(name), l);
            }
            let known = app.projects().list.iter().any(|x| x.id == *p);
            let r = r
                .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.project_menu(&menu, at, tx))
                .child(super::lift::grip(name, p, l))
                // a finger can't find it by pointing: it's in the menu a long press opens
                .children((known && !l.finger && app.lifted().is_none()).then(|| {
                    super::icon_button("add", &crate::icons::PLUS, "New task in it", l)
                        .size(24.0, 24.0)
                        .group_opacity(0.0, 1.0)
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.new_in(&add, tx))
                }));
            super::lift::mark(app, p, r, l)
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
                // each stands apart from the next: the one you're on and the one you point at never run together
                .h(h - 2.0)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov)
                .child(if super::home::to_merge(t).is_some() { super::asks(l) } else { super::dot_of(app, id, t, l) })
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
                .children(super::bits::marks(app, id, l))
                .child(ends(app, i, t, l));
            // why it stopped, and who does it where: more than one line holds
            let whose = app.doer(t).map_or(String::new(), |m| s(m, "name").to_owned());
            let says = [super::home::failure(app, t).unwrap_or_default(), whose, super::home::by(app, id, t)];
            r = r.help(says.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". "));
            if app.page == Page::Task(id.clone()) && !app.in_calls() {
                r = r.fill(l.t.line).hover_fill(l.t.line);
            } else if app.tiled() && app.stands(id) {
                r = r.fill(l.t.up);
            }
            let r = super::with_menu(r, id).on_press(move |s: &mut App| s.read_task(&go));
            let beside = id.clone();
            let r = if app.tiles_on() {
                r.on_press_with(rune::Mods { alt: true, ..rune::Mods::default() }, move |s: &mut App| s.open_tile(&beside))
            } else {
                r
            };
            let r = if l.phone {
                super::slide::swiped(app, id, super::slide::acts(app, id), r, 12.0, l)
            } else {
                moves(app, id, s(t, "title"), h - 2.0, r, l)
            };
            // the list counts on every row being as tall: the space around it is inside
            row().w_full().h(h).py(1.0).child(r)
        }
        None => el().h(h),
    }
}
