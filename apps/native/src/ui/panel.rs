//! The panel beside a task, as it's drawn: a tab bar and the page it's on.

use rune::{Cursor, El, col, el, row, text};

use wisp_view::model::s;

use super::{Look, ic, icon_button};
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
        || app.panel.wide && matches!(app.panel.tab, Some(Tab::Review | Tab::Preview))
        || app.panel.tab.is_some() && room < if app.panel.tab == Some(Tab::Activity) { super::activity::WIDE + 360.0 } else { BOTH }
}

pub fn width(app: &App, room: f32) -> f32 {
    if wide(app, room) {
        return room;
    }
    if app.panel.tab == Some(Tab::Activity) {
        return super::activity::WIDE;
    }
    let most = (room - 360.0).max(LEAST);
    // one width for every tab: going from one to another moves nothing
    app.panel.w.unwrap_or((room * 0.48).min(760.0)).clamp(LEAST, most)
}

/// The apps kept beside every task: a tab each, or one list when they don't fit.
fn app_tabs(app: &App, tab: Tab, w: f32, l: &Look) -> Vec<El> {
    // room for a tab is about seven a letter and the gap: apps that don't fit are in a list at the end
    let apps = if l.phone { Vec::new() } else { app.pinned("task") };
    #[allow(clippy::cast_precision_loss)] // a handful of letters
    let need = apps.iter().map(|it| s(it, "title").chars().count().min(18) as f32 * 7.5 + 18.0).sum::<f32>();
    if need > 0.0 && w < 420.0 + need {
        let on = tab == Tab::App;
        return vec![
            icon_button("tab-apps", &icons::MORE, "Your apps", l)
                .help("Your apps")
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.app_tabs(tx))
                .fill(if on { l.t.up } else { rune::Color::TRANSPARENT }),
        ];
    }
    apps.iter()
        .map(|it| {
            let (id, name) = (s(it, "id").to_owned(), s(it, "title"));
            let on = tab == Tab::App && app.panel.app == id;
            text(name.to_owned())
                .key(format!("tab-app-{id}"))
                .role("tab")
                .checked(on)
                .focusable(true)
                .py(if l.finger { 12.0 } else { 8.0 })
                .font(if on { theme::ROW_B } else { theme::ROW })
                .color(if on { l.t.ink } else { l.t.mut_ })
                .truncate()
                .max_w(140.0)
                .on_press(move |s: &mut App| {
                    s.panel.app.clone_from(&id);
                    s.show(Some(Tab::App));
                })
        })
        .collect()
}

/// What the open tab can do, and the way out.
fn tools(app: &App, tab: Tab, room: f32, l: &Look) -> El {
    let wide = wide(app, room);
    let mut tools = row().gap(if l.phone { 0.0 } else { 4.0 }).center_y().shrink_by(0.0);
    if tab == Tab::App
        && let Some(it) = app.thing(&app.panel.app).filter(|x| super::stuff::waits(x))
    {
        let it = it.clone();
        tools = tools.child(super::button("app-allow", "Allow\u{2026}", false, l).on_press(move |s: &mut App| s.ask_allow(&it, false)));
    }
    if tab == Tab::Review {
        let find = icon_button("find-file", &icons::SEARCH, "Open a file", l).help("Open a file, or find and replace  \u{21e7}\u{2318}F");
        tools = tools.child(find.on_press(|s: &mut App, tx: &mut rune::Tx| s.find_file(tx)));
    }
    if matches!(tab, Tab::Review | Tab::Preview) && !l.phone && room >= BOTH {
        let says = if wide { "Back beside the conversation" } else { "Use the whole page" };
        let i = if wide { &icons::SHRINK } else { &icons::GROW };
        tools = tools.child(icon_button("panel-wide", i, says, l).help(says).on_press(|s: &mut App| s.panel.wide = !s.panel.wide));
    }
    tools.child(icon_button("panel-close", &icons::X, "Close the panel", l).on_press(|s: &mut App| s.show(None)))
}

pub fn view(app: &App, id: &str, room: f32, l: &Look) -> El {
    let w = width(app, room);
    let tab = app.panel.tab.unwrap_or(Tab::Review);
    let one = |k: &'static str, name: &'static str, t: Tab| {
        let on = t == tab;
        text(name)
            .key(k)
            .role("tab")
            .checked(on)
            .focusable(true)
            .py(if l.finger { 12.0 } else { 8.0 })
            .font(if on { theme::ROW_B } else { theme::ROW })
            .color(if on { l.t.ink } else { l.t.mut_ })
            .on_press(move |s: &mut App| s.show(Some(t)))
    };
    let wide = wide(app, room);
    let edge = if wide { 20.0 + l.inset() } else { 20.0 };
    let top = l.over();
    let mut bar = row()
        .key("tabs")
        .window_drag()
        .w_full()
        .h(52.0 + top)
        .pt(top)
        .pl(edge)
        .pr(if l.phone { 4.0 } else { 12.0 + l.trail })
        .gap(if l.phone { 10.0 } else { 16.0 })
        .center_y();
    if tab == Tab::Activity {
        // a list of its own: what's in it opens the others
        let bar = bar.child(text("Activity").font(theme::ROW_B).color(l.t.ink).grow(1.0));
        let bar = bar.child(icon_button("panel-close", &icons::X, "Close Activity", l).on_press(|s: &mut App| s.show(None)));
        let page = row().key("panel").w(w).h_full().shrink_by(0.0);
        let page = if wide { page } else { page.child(el().w(1.0).h_full().fill(l.t.line)) };
        return page.child(col().grow(1.0).min_w(0.0).h_full().child(bar).child(super::activity::view(app, id, w, l)));
    }
    bar = bar.child(one("tab-review", "Review", Tab::Review));
    if !l.phone {
        bar = bar.child(one("tab-preview", "Preview", Tab::Preview));
        // its page is a terminal already
        let own = app.task(id).is_some_and(crate::term::in_terminal);
        bar = bar.children((!own).then(|| {
            one("tab-shell", "Shell", Tab::Shell).on_press(|s: &mut App, tx: &mut rune::Tx| {
                s.show(Some(Tab::Shell));
                tx.focus_when_shown("screen", false);
            })
        }));
    }
    bar = bar.child(one("tab-notes", "Notes", Tab::Notes)).child(one("tab-uses", "Resources", Tab::Uses));
    if app.watched().is_some() && !l.phone {
        bar = bar.child(one("tab-watch", "Watch", Tab::Watch));
    }
    if app.beside.is_some() {
        bar = bar.child(one("tab-side", "Side", Tab::Side));
    }
    bar = bar.children(app_tabs(app, tab, w, l)).child(el().grow(1.0)).child(tools(app, tab, room, l));
    let body = match tab {
        Tab::Activity => el(),
        Tab::Review if app.panel.file.is_some() => app.panel.file.as_ref().map_or_else(el, |f| super::file::view(app, f, l)),
        Tab::Review => super::review::view(app, id, l),
        Tab::Preview => super::preview::view(app, l),
        Tab::Shell => super::shell::view(app, id, l),
        Tab::Side => super::task::beside(app, l),
        Tab::Notes => super::notes::view(app, id, l),
        Tab::Uses => super::uses::view(app, id, l),
        Tab::Watch => super::watch::view(app, l),
        Tab::App => app.pane.as_ref().map_or_else(el, |p| super::stuff::run(p, l).mx(1.0)),
    };
    let page = row().key("panel").w(w).h_full().shrink_by(0.0);
    let inner = col().grow(1.0).min_w(0.0).h_full().child(bar).child(body);
    if wide {
        return page.child(inner);
    }
    let grip = el().key("grip").w(9.0).h_full().absolute(-4.0, 0.0).cursor(Cursor::ResizeColumn).on_drag(
        move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
            if d.phase == rune::Phase::Down {
                d.data = w;
            }
            s.panel.w = Some(d.data - d.dx);
        },
    );
    page.child(el().w(1.0).h_full().fill(l.t.line)).child(inner).child(grip)
}

#[must_use]
pub fn stand_mark(st: Stand, l: &Look) -> El {
    match st {
        Stand::Conflict | Stand::Failed => ic(&icons::X, 16.0, l.t.bad),
        Stand::Running => super::ring(13.0, l),
        Stand::Ready => ic(&icons::CHECK, 16.0, l.t.fin),
        Stand::Open => el().size(13.0, 13.0).radius(6.5).border(1.6, l.t.mut_),
        Stand::Ran | Stand::Merged | Stand::Closed => ic(&icons::CHECK, 16.0, l.t.mut_),
    }
}
