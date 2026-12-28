//! The panel beside a task, as it's drawn: a tab bar and the page it's on.

use rune::{Cursor, El, col, el, row, text};

use wisp_view::model::s;

use super::{Look, ic, icon_button};
use crate::halves::{self, Land, Spot};
use crate::icons;
use crate::panel::{Stand, Tab};
use crate::state::App;
use crate::theme;

/// Narrower than this, neither the conversation nor the panel can be read.
const LEAST: f32 = 340.0;

/// Less than this for both, and one at a time is on the page.
const BOTH: f32 = 720.0;

/// It has the page to itself: only what's read there can, or there's no room for two.
#[must_use]
pub fn wide(app: &App, room: f32) -> bool {
    // on a phone it always is
    app.narrow.get() && app.panel.tab.is_some()
        || app.panel.wide && app.panel.tab.is_some_and(|t| grows(app, t))
        || app.panel.tab.is_some() && room < BOTH
}

/// What the panel and Activity take of the task's page: that much isn't there for the conversation.
pub fn taken(app: &App, room: f32, l: &Look) -> f32 {
    if l.phone {
        return 0.0;
    }
    let panel = if app.panel.tab.is_none() || wide(app, room) { 0.0 } else { width(app, room) };
    panel + super::activity::takes(app, room - panel)
}

pub fn width(app: &App, room: f32) -> f32 {
    if wide(app, room) {
        return room;
    }
    // Activity stands in the conversation's part: the panel leaves room for both
    let most = (room - 360.0 - if app.panel.activity { super::activity::LEAST } else { 0.0 }).max(LEAST);
    // one width for every tab: going from one to another moves nothing
    let least = if app.panel.both { SIDE_BY_SIDE.min(most) } else { LEAST };
    app.panel.w.unwrap_or((room * 0.48).min(760.0)).clamp(least, most)
}

/// Something the panel shows.
#[derive(Debug, Clone)]
pub struct Place {
    pub key: String,
    pub name: String,
    pub spot: Spot,
    /// something in it is new
    news: bool,
    /// a file with changes that aren't saved
    unsaved: bool,
    /// it came from the +, so it can go
    closes: bool,
}

/// All it shows for this task, in the order you gave it: what it always has, what you opened, then the apps kept beside
/// every task.
#[must_use]
pub fn places(app: &App, id: &str, phone: bool) -> Vec<Place> {
    let place = |n: &str, spot: Spot| Place {
        key: spot.key(),
        name: n.to_owned(),
        news: spot.tab == Tab::Side && !app.in_sight(Tab::Side) && app.side_news(id),
        unsaved: false,
        closes: false,
        spot,
    };
    let one = |n: &str, tab: Tab| place(n, Spot { tab, nth: 0, app: String::new() });
    let list = app.more_tabs(id);
    let mut v = vec![one("Review", Tab::Review)];
    if !phone {
        v.push(one("Preview", Tab::Preview));
        // its page is a terminal already
        if !app.task(id).is_some_and(crate::term::in_terminal) {
            v.push(one("Shell", Tab::Shell));
        }
    } else if app.panel.tab == Some(Tab::Shell) {
        // on a phone it opens from the task's menu: while it's open, it says where you are
        v.push(one("Shell", Tab::Shell));
    }
    // a tab you put there yourself comes before the ones that are always there
    if crate::web::APPS {
        v.extend(
            app.pieces_in(crate::bits::BESIDE).map(|u| place(s(u, "title"), Spot { tab: Tab::Piece, nth: 0, app: s(u, "id").to_owned() })),
        );
    }
    // a phone has no room to keep them in the +: they stand there from the start
    for (name, tab) in [("Notes", Tab::Notes), ("Resources", Tab::Uses), ("Files", Tab::Files)] {
        let mine = list.iter().any(|m| m.tab == tab);
        if mine || app.panel.tab == Some(tab) || phone && tab != Tab::Files {
            v.push(Place { closes: mine && !phone, ..one(name, tab) });
        }
    }
    if app.watched().is_some() && !phone {
        v.push(one("Watch", Tab::Watch));
    }
    if app.beside.is_some() || app.in_sight(Tab::Side) || !app.sides_of(id).is_empty() {
        v.push(one("Side", Tab::Side));
    }
    let files: Vec<&str> = list.iter().filter(|m| m.tab == Tab::File).map(|m| m.path.as_str()).collect();
    v.extend(list.iter().filter(|m| m.nth > 0).map(|m| {
        let spot = Spot { tab: m.tab, nth: m.nth, app: String::new() };
        let (name, unsaved) = match m.tab {
            Tab::File => (file_name(&m.path, &files), app.opened(&m.path).is_some_and(crate::files::Opened::changed)),
            _ => (crate::more::name(m.tab, m.nth), false),
        };
        Place { unsaved, closes: true, ..place(&name, spot) }
    }));
    // one that stands among the tasks isn't here too, unless it's what you were on with another
    v.retain(|p| app.out(p.spot.tab, p.spot.nth).is_none() || app.shown_spots().any(|x| x == p.spot));
    if !phone {
        v.extend(app.pinned("task").iter().map(|it| place(s(it, "title"), Spot { tab: Tab::App, nth: 0, app: s(it, "id").to_owned() })));
    }
    if let Some(x) = app.layouts.get(id).filter(|x| !x.order.is_empty()) {
        v.sort_by_key(|p| x.order.iter().position(|k| *k == p.key).unwrap_or(usize::MAX));
    }
    v
}

/// A file's name, with its folder when another open one has the same.
fn file_name(path: &str, all: &[&str]) -> String {
    let last = |p: &str| p.rsplit('/').next().unwrap_or_default().to_owned();
    let name = last(path);
    if !all.iter().any(|p| *p != path && last(p) == name) {
        return name;
    }
    path.rsplit_once('/').map_or(name.clone(), |(dir, _)| format!("{}/{name}", last(dir)))
}

/// Which of them have room: the first ones, with the open one always there. The rest go in a list at the end.
fn fits(wide: &[f32], on: usize, room: f32, more: f32) -> Vec<usize> {
    if wide.iter().sum::<f32>() <= room {
        return (0..wide.len()).collect();
    }
    let mut left = room - more - wide.get(on).copied().unwrap_or(0.0);
    let mut open = true;
    (0..wide.len())
        .filter(|i| {
            if *i == on {
                return true;
            }
            open &= wide[*i] <= left;
            if open {
                left -= wide[*i];
            }
            open
        })
        .collect()
}

/// A tab, picked up to put it elsewhere (ADR-0284).
fn place(p: &Place, on: bool, second: bool, marked: bool, l: &Look) -> El {
    let (spot, key) = (p.spot.clone(), p.key.clone());
    let dot = |c| el().size(6.0, 6.0).radius(3.0).shrink_by(0.0).fill(c);
    let news = p.news.then(|| dot(l.t.fin)).or_else(|| p.unsaved.then(|| dot(l.t.mut_)));
    let label = match () {
        () if p.news => format!("{}, something new", p.name),
        () if p.unsaved => format!("{}, not saved", p.name),
        () => p.name.clone(),
    };
    let name = text(p.name.clone())
        .font(if on { theme::row_b() } else { theme::row() })
        .color(if on { l.t.ink } else { l.t.mut_ })
        .truncate()
        .max_w(140.0);
    let of = p.clone();
    let mut t = row()
        .key(key.clone())
        .role("tab")
        .label(label)
        .checked(on)
        .focusable(true)
        .min_w(l.tall(0.0))
        .py(if l.finger { 12.0 } else { 8.0 })
        .gap(6.0)
        .center_y()
        .child(name)
        .children(news)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.show_place(&of, tx));
    if !l.phone {
        t = held(t, p, marked, l);
    }
    if !on || !p.closes {
        return t;
    }
    // one you added goes by its own ×, while it's open
    let says = format!("Close {}", p.name);
    let x =
        icon_button(if second { "tab-close-2" } else { "tab-close" }, &icons::X, &says, l).size(l.tall(CLOSE), l.tall(CLOSE)).help(says);
    row().gap(2.0).center_y().child(t).child(x.on_press(move |s: &mut App| s.close_more(spot.tab, spot.nth)))
}

/// It can be dragged, others go beside it, and a right click says the same in words.
fn held(t: El, p: &Place, marked: bool, l: &Look) -> El {
    let (up, look, says, menu) = (p.spot.clone(), *l, p.name.clone(), p.clone());
    let t = t
        .draggable(|_: &App| Some(rune::DragPayload::new(Held)))
        .drag_preview(move |_: &App| {
            let l = &look;
            row()
                .px(12.0)
                .py(8.0)
                .radius(theme::round(8.0))
                .fill(l.t.bg)
                .border(1.0, l.t.line)
                .shadow(4.0, 16.0, l.t.shade)
                .child(text(says.clone()).font(theme::row_b()).color(l.t.ink).nowrap())
        })
        .on_payload_drag_start(move |s: &mut App, _: &rune::DragPayload, _: &mut rune::Tx| s.panel.held = Some(up.clone()))
        .on_payload_drag_end(|s: &mut App, _: rune::PayloadDragOutcome, _: &mut rune::Tx| (s.panel.held, s.panel.over) = (None, None))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| tab_menu(s, &menu, at, tx));
    let key = p.key.clone();
    let t = lands(t, move |at| Some(Land::By { key: key.clone(), after: at.x > at.w / 2.0 }));
    if marked { t.child(mark(l)) } else { t }
}

/// Where the tab in hand would go, in the room before this one.
fn mark(l: &Look) -> El {
    el().key("tab-lands").absolute(-9.0, 8.0).w(2.0).h(20.0).radius(1.0).fill(l.t.ink)
}

/// A tab in hand, whichever it is.
pub(crate) struct Held;

/// Somewhere a tab can be let go: over it, `of` says where that would put it.
fn lands(e: El, of: impl Fn(&rune::PointerEvent) -> Option<Land> + Clone + 'static) -> El {
    let on = of.clone();
    // one that stands among the tasks comes back here by its title
    let back = |p: &rune::DragPayload| p.downcast_ref::<super::tiles::Carried>().map(|x| x.0.clone());
    e.accepts_payload(move |s: &App, p: &rune::DragPayload| {
        p.downcast_ref::<Held>().is_some() || s.panel.held.is_some() && back(p).is_some_and(|id| id.contains('#'))
    })
    .on_payload_hover(move |s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| s.panel.over = p.point().and_then(|at| of(&at)))
    .on_payload_drop(move |s: &mut App, p: &rune::DragPayload, at: rune::PointerEvent, _: &mut rune::Tx| {
        s.panel.over = None;
        if let (Some(held), Some(to)) = (s.panel.held.take(), on(&at)) {
            if let Some(id) = back(p) {
                s.back_beside(&id);
            }
            s.land_tab(&held, &to);
        }
    })
}

/// What a tab can do, without dragging it.
fn tab_menu(app: &App, p: &Place, at: rune::PointerPress, tx: &mut rune::Tx) {
    let item = |k: &str, n: &str| rune::PopupItem::new(k.to_owned(), n.to_owned());
    let mut m = rune::PopupMenu::new();
    m = match app.split() {
        Some(x) => m
            .item(item("over", "Move to the other half"))
            .item(item("turn", if x.across { "One above the other" } else { "Side by side" }))
            .item(item("join", "One view again")),
        None => m.item(item("below", "Split below")).item(item("beside", "Split to the right")),
    };
    if app.tiles_on() && crate::tiles::stands(p.spot.tab) {
        m = m.item(item("tile", "Put it among the tasks"));
    }
    if p.closes {
        m = m.separator().item(item("close", "Close"));
    }
    let of = p.spot.clone();
    tx.popup_menu(m, at, move |s: &mut App, picked, _| match picked {
        Some("over") => {
            let second = s.split().is_some_and(|x| !x.keys.contains(&of.key()));
            s.land_tab(&of, &Land::Into(second));
        }
        Some("turn") => s.turn_across(),
        Some("join") => s.join_halves(),
        Some("below") => s.land_tab(&of, &Land::Edge { second: true, across: false }),
        Some("beside") => s.land_tab(&of, &Land::Edge { second: true, across: true }),
        Some("tile") => s.stand_tab(&of),
        Some("close") => s.close_more(of.tab, of.nth),
        _ => {}
    });
}

/// The × of a tab you added.
const CLOSE: f32 = 24.0;

/// What the + adds on a phone, in the system's own list.
fn add_menu(app: &App, tx: &mut rune::Tx) {
    let own = app.task(app.draft_key()).is_some_and(crate::term::in_terminal);
    let mut m = rune::PopupMenu::new().item(rune::PopupItem::new("find", "Open a file")).item(rune::PopupItem::new("files", "Files"));
    m = m.item(rune::PopupItem::new("side", "Side discussion"));
    if !own {
        m = m.item(rune::PopupItem::new("shell", "Shell"));
    }
    if crate::web::APPS {
        m = m.item(rune::PopupItem::new("preview", "Preview"));
    }
    tx.popup_menu(m, "tab-add", |s: &mut App, picked, tx| {
        if let Some(what) = picked {
            s.add_thing(what, tx);
        }
    });
}

/// One of the panel's halves, or all of it.
#[derive(Clone, Copy)]
struct Half {
    second: bool,
    w: f32,
    /// it's under the window's own top edge, and at its right one
    top: bool,
    right: bool,
}

/// The tabs of a half there's room for, and a list of the others.
fn tabs(app: &App, id: &str, h: Half, on: &Spot, room: f32, l: &Look) -> Vec<El> {
    let mut all = places(app, id, l.phone);
    if let Some(x) = app.split() {
        all.retain(|p| x.keys.contains(&p.key) == h.second);
    }
    let on = all.iter().position(|p| p.spot == *on);
    // about eight a letter, and the gap
    #[allow(clippy::cast_precision_loss)] // a handful of letters
    let wide: Vec<f32> = all
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let dot = if p.news || p.unsaved { 12.0 } else { 0.0 };
            let extra = if p.closes && Some(i) == on { l.tall(CLOSE) + 2.0 } else { 0.0 } + dot;
            (p.name.chars().count() as f32 * 8.0).min(140.0) + extra + gap(l)
        })
        .collect();
    let shown = fits(&wide, on.unwrap_or(usize::MAX), room, l.tall(32.0) + gap(l));
    // the line stands before a tab: after one is before the next
    let mark = app.panel.over.as_ref().and_then(|x| match x {
        Land::By { key, after } => all.iter().position(|p| p.key == *key).map(|i| i + usize::from(*after)),
        _ => None,
    });
    let rest: Vec<Place> = all.iter().enumerate().filter(|(i, _)| !shown.contains(i)).map(|x| x.1.clone()).collect();
    let n = all.len();
    let of = all.into_iter().enumerate().filter(|(i, _)| shown.contains(i));
    let mut v: Vec<El> = of.map(|(i, p)| place(&p, Some(i) == on, h.second, mark == Some(i), l)).collect();
    if !rest.is_empty() {
        let key = if h.second { "tab-more-2" } else { "tab-more" };
        v.push(
            icon_button(key, &icons::MORE, "More beside the task", l)
                .help("More beside the task")
                .on_press(move |_: &mut App, tx: &mut rune::Tx| App::more_places(&rest, key, tx)),
        );
    }
    let second = h.second;
    let add = icon_button(if second { "tab-add-2" } else { "tab-add" }, &icons::PLUS, "Add a tab", l)
        .help("Open a file, a shell, a preview or a side discussion")
        .on_press(move |s: &mut App, tx: &mut rune::Tx| if s.narrow.get() { add_menu(s, tx) } else { s.add_tab(second, tx) });
    v.push(if mark == Some(n) { add.child(self::mark(l)) } else { add });
    v
}

fn gap(l: &Look) -> f32 {
    if l.phone { 10.0 } else { 16.0 }
}

/// It's worth the whole page: something that's read or worked in there.
fn grows(app: &App, tab: Tab) -> bool {
    matches!(tab, Tab::Review | Tab::Preview | Tab::File | Tab::Files) || app.split().is_some()
}

/// What the open tab can do, and the way out. How wide that is, too.
fn tools(app: &App, h: Half, tab: Tab, room: f32, l: &Look) -> (El, f32) {
    let wide = wide(app, room);
    let least = if l.finger { 44.0 } else { 36.0 };
    let mut kept = least;
    let mut tools = row().gap(if l.phone { 2.0 } else { 4.0 }).center_y().shrink_by(0.0);
    if tab == Tab::App
        && let Some(it) = app.thing(&app.panel.app).filter(|x| super::stuff::waits(x))
    {
        let it = it.clone();
        tools = tools.child(super::button("app-allow", "Allow\u{2026}", false, l).on_press(move |s: &mut App| s.ask_allow(&it, false)));
        kept += 90.0;
    }
    if tab == Tab::Review && l.phone {
        let find = icon_button("find-file", &icons::SEARCH, "Open a file", l);
        tools = tools.child(find.on_press(|s: &mut App, tx: &mut rune::Tx| s.find_file(tx)));
        kept += least;
    }
    // the one in the corner has the buttons of the whole panel
    if !(h.top && h.right) {
        let shut = icon_button("half-close", &icons::X, "One view again", l).help("One view again");
        return (tools.child(shut.on_press(App::join_halves)), kept);
    }
    if grows(app, tab) && !l.phone && room >= BOTH {
        let says = if wide { "Back beside the conversation" } else { "Use the whole page" };
        let i = if wide { &icons::SHRINK } else { &icons::GROW };
        tools = tools.child(icon_button("panel-wide", i, says, l).help(says).on_press(|s: &mut App| s.panel.wide = !s.panel.wide));
        kept += least;
    }
    (tools.child(icon_button("panel-close", &icons::X, "Close the panel", l).on_press(|s: &mut App| s.show(None))), kept)
}

fn half(app: &App, id: &str, h: Half, room: f32, l: &Look) -> El {
    let Half { second, w, .. } = h;
    let on = app.in_half(second).unwrap_or(Spot { tab: Tab::Review, nth: 0, app: String::new() });
    let tab = on.tab;
    let edge = if wide(app, room) && w > room - 1.0 { 20.0 + l.inset() } else { 20.0 };
    let top = if h.top { l.over() } else { 0.0 };
    let trail = if h.top && h.right && !l.phone { l.trail } else { 0.0 };
    let (tools, kept) = tools(app, h, tab, room, l);
    // the + stands after the tabs
    let has = w - edge - 12.0 - trail - kept - if l.finger { 44.0 } else { 36.0 } - gap(l) * 2.0;
    let mut bar = row()
        .key(if second { "tabs-2" } else { "tabs" })
        .w_full()
        .h(52.0 + top)
        .shrink_by(0.0)
        .pt(top)
        .pl(edge)
        .pr(if l.phone { 4.0 } else { 12.0 + trail })
        .gap(gap(l))
        .center_y()
        .children(tabs(app, id, h, &on, has, l))
        .child(el().grow(1.0))
        .child(tools);
    if h.top {
        bar = bar.window_drag();
    }
    // what's read in here is as wide as the panel, not as the conversation
    let l = &Look { col: l.col.min(w - 40.0), ..*l };
    let body = match tab {
        _ if app.out(tab, on.nth).is_some() => out(&on, l),
        Tab::Preview if !app.page_free(id, on.nth) => waits(move |s: &mut App| s.show_nth(Tab::Preview, on.nth), l),
        // a page of its own is over everything the app draws: it makes way for where the tab would go
        Tab::Preview | Tab::App | Tab::Piece if app.panel.held.is_some() => el().grow(1.0),
        Tab::Review => super::review::view(app, id, w, l),
        Tab::Preview => super::preview::view(app, l),
        Tab::Shell => super::shell::view(app, id, on.nth, &crate::term::Place::Half(second), l),
        Tab::Side => super::talks::view(app, id, l),
        Tab::Notes => super::notes::view(app, id, l),
        Tab::Uses => super::uses::view(app, id, l),
        Tab::Watch => super::watch::view(app, l),
        Tab::Piece => super::bits::tab(app, l),
        Tab::App => app.pane.as_ref().map_or_else(el, |p| super::stuff::run(p, l).mx(1.0)),
        Tab::File => app.file_in(second).map_or_else(el, |f| super::file::view(app, id, f, second, w, l)),
        Tab::Files => super::tree::view(app, l),
    };
    let c = col().key(if second { "half-2" } else { "half" }).min_w(0.0).min_h(0.0);
    if l.phone {
        return c.grow(1.0).h_full().child(bar).child(body);
    }
    // what's there makes room for a tab about to land
    let (tall, mut pad) = ((l.height - 52.0 - top) / 2.0, [0.0; 4]);
    if app.panel.held.is_some()
        && let Some(Land::Edge { second, across }) = app.panel.over
    {
        pad[usize::from(across) * 2 + usize::from(second)] = if across { w / 2.0 } else { tall };
    }
    let page = col()
        .key("half-page")
        .pt(pad[0])
        .pb(pad[1])
        .pl(pad[2])
        .pr(pad[3])
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(body)
        .children(app.panel.held.as_ref().map(|x| target(app, x, second, room, l)));
    let c = c.child(bar).child(page);
    if app.split().is_some() {
        c.on_focus_within_change(move |s: &mut App, on: bool, _: &mut rune::Tx| {
            if on {
                s.face(second);
            }
        })
    } else {
        c
    }
}

/// The tab you were on with another task: this one's stands among the tasks.
fn out(on: &Spot, l: &Look) -> El {
    let (name, spot) = (crate::tiles::name(on), on.clone());
    let back = super::button("back-here", "Put it back here", false, l).on_press(move |s: &mut App| {
        if let Some(id) = s.out(spot.tab, spot.nth) {
            s.back_beside(&id);
        }
    });
    says(format!("{name} stands among the tasks."), back, l)
}

/// One page is live at a time, and it's another one.
pub fn waits(show: impl Fn(&mut App) + 'static, l: &Look) -> El {
    says("Another page is open. One is live at a time.".to_owned(), super::button("page-here", "Show it here", false, l).on_press(show), l)
}

fn says(words: String, then: El, l: &Look) -> El {
    let say = super::words("says", words, theme::row(), l.t.mut_).align(rune::Align::Center);
    col().key("says").grow(1.0).w_full().px(20.0).center().gap(12.0).child(say).child(then)
}

/// While a tab is in hand: this half takes it, and shows where it would go.
fn target(app: &App, held: &Spot, second: bool, room: f32, l: &Look) -> El {
    let split = app.split();
    let across = room - 360.0 >= SIDE_BY_SIDE;
    // it's here already
    let own = split.is_some_and(|x| x.keys.contains(&held.key()) == second);
    let divided = split.is_some();
    let part = |on: bool| {
        let fill = if on { l.t.hov } else { rune::Color::TRANSPARENT };
        el().grow(1.0).w_full().h_full().padding(6.0).child(el().w_full().h_full().radius(theme::round(12.0)).fill(fill))
    };
    let shade = match &app.panel.over {
        Some(Land::Into(s)) if *s == second => Some(row().child(part(true))),
        Some(Land::Edge { second: s, across: true }) => Some(row().child(part(!s)).child(part(*s))),
        Some(Land::Edge { second: s, across: false }) => Some(col().child(part(!s)).child(part(*s))),
        _ => None,
    };
    let whole = el().key("land").absolute(0.0, 0.0).w_full().h_full().hit().children(shade.map(|s| s.absolute(0.0, 0.0).w_full().h_full()));
    lands(whole, move |at| match (divided, own) {
        (true, true) => None,
        (true, false) => Some(Land::Into(second)),
        (false, _) => halves::edge(at.x / at.w.max(1.0), at.y / at.h.max(1.0), across),
    })
}

/// The least the panel takes with its halves side by side.
const SIDE_BY_SIDE: f32 = halves::LEAST * 2.0;

/// The halves stand side by side: asked for, and there's room.
fn across(app: &App, w: f32) -> bool {
    app.split().is_some_and(|x| x.across) && w >= SIDE_BY_SIDE
}

fn first_w(share: f32, w: f32) -> f32 {
    (w * share).clamp(halves::LEAST, w - halves::LEAST)
}

fn first_h(share: f32, l: &Look) -> f32 {
    (l.height * share).clamp(140.0, (l.height - 140.0).max(140.0))
}

/// Where the +'s list goes: how far from the window's right edge, and from its top.
pub fn plus_at(app: &App, l: &Look) -> (f32, f32) {
    let w = width(app, l.width - l.side);
    let top = l.over() + 48.0;
    match app.split() {
        Some(x) if across(app, w) && !x.second => (w - first_w(x.share, w) + 12.0, top),
        Some(x) if !across(app, w) && x.second => (12.0, first_h(x.share, l) + 48.0),
        _ => (12.0, top),
    }
}

pub fn view(app: &App, id: &str, room: f32, l: &Look) -> El {
    let w = width(app, room);
    let whole = Half { second: false, w, top: true, right: true };
    let inner = match app.split() {
        Some(x) if across(app, w) => {
            let one = first_w(x.share, w);
            let share = x.share;
            let grip = el().key("half-grip").w(9.0).h_full().absolute(-4.0, 0.0).cursor(Cursor::ResizeColumn).on_drag(
                move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
                    if d.phase == rune::Phase::Down {
                        d.data = share;
                    }
                    s.share_halves(d.data + d.dx / w);
                    if d.phase == rune::Phase::Up && d.clicks == 2 {
                        s.share_halves(0.5);
                    }
                },
            );
            row()
                .child(half(app, id, Half { w: one, right: false, ..whole }, room, l).w(one).shrink_by(0.0).h_full())
                .child(half(app, id, Half { second: true, w: w - one, ..whole }, room, l).grow(1.0).h_full())
                .child(el().absolute(one, 0.0).w(1.0).h_full().child(el().w(1.0).h_full().fill(l.t.line)).child(grip))
        }
        Some(x) => {
            let (one, tall, share) = (first_h(x.share, l), l.height, x.share);
            let grip = el().key("half-grip").h(9.0).w_full().absolute(0.0, -4.0).cursor(Cursor::ResizeRow).on_drag(
                move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
                    if d.phase == rune::Phase::Down {
                        d.data = share;
                    }
                    s.share_halves(d.data + d.dy / tall.max(1.0));
                    if d.phase == rune::Phase::Up && d.clicks == 2 {
                        s.share_halves(0.5);
                    }
                },
            );
            col()
                .child(half(app, id, whole, room, l).w_full().h(one).shrink_by(0.0))
                .child(half(app, id, Half { second: true, top: false, ..whole }, room, l).w_full().grow(1.0))
                .child(el().absolute(0.0, one).h(1.0).w_full().child(el().h(1.0).w_full().fill(l.t.line)).child(grip))
        }
        None => half(app, id, whole, room, l),
    };
    let page = row().key("panel").w(w).h_full().shrink_by(0.0);
    let inner = inner.grow(1.0).min_w(0.0).h_full();
    if wide(app, room) {
        return page.child(inner);
    }
    let grip = el().key("grip").w(9.0).h_full().absolute(-4.0, 0.0).cursor(Cursor::ResizeColumn).on_drag(
        move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
            if d.phase == rune::Phase::Down {
                d.data = w;
            }
            s.panel.both = false;
            s.panel.w = Some(d.data - d.dx);
        },
    );
    page.child(el().w(1.0).h_full().fill(l.t.line)).child(inner).child(grip)
}

#[must_use]
pub fn stand_mark(st: Stand, l: &Look) -> El {
    match st {
        Stand::Conflict | Stand::Failed => ic(&icons::X, 16.0, l.t.bad),
        Stand::Running => super::at_work(13.0, l),
        Stand::Ready => ic(&icons::CHECK, 16.0, l.t.fin),
        Stand::Open => el().size(13.0, 13.0).radius(6.5).border(1.6, l.t.mut_),
        Stand::Ran | Stand::Merged | Stand::Closed => ic(&icons::CHECK, 16.0, l.t.mut_),
    }
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn tabs_that_do_not_fit_go_in_a_list_but_never_the_open_one() {
        let w = [64.0, 72.0, 56.0, 56.0, 88.0];
        assert_eq!(fits(&w, 0, 340.0, 60.0), [0, 1, 2, 3, 4]);
        assert_eq!(fits(&w, 0, 335.0, 60.0), [0, 1, 2, 3]);
        assert_eq!(fits(&w, 4, 300.0, 60.0), [0, 1, 4]);
        assert_eq!(fits(&w, 4, 40.0, 60.0), [4]);
        // none of them is open: a list still holds what doesn't fit
        assert_eq!(fits(&w, usize::MAX, 200.0, 60.0), [0, 1]);
    }
}
