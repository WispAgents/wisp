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

/// It has the page to itself: only what's read there can.
#[must_use]
pub fn wide(app: &App) -> bool {
    app.panel.wide && app.panel.tab == Some(Tab::Review)
}

pub fn width(app: &App, room: f32) -> f32 {
    if wide(app) {
        return room;
    }
    let most = (room - 360.0).max(LEAST);
    app.panel
        .w
        .unwrap_or(if app.panel.tab == Some(Tab::Preview) { (room * 0.58).min(1100.0) } else { (room * 0.46).min(680.0) })
        .clamp(LEAST, most)
}

pub fn view(app: &App, id: &str, room: f32, l: &Look) -> El {
    let w = width(app, room);
    let tab = app.panel.tab.unwrap_or(Tab::Review);
    let one = |k: &'static str, name: &'static str, t: Tab| {
        let on = t == tab;
        text(name)
            .key(k)
            .role("tab")
            .focusable(true)
            .font(if on { theme::ROW_B } else { theme::ROW })
            .color(if on { l.t.ink } else { l.t.mut_ })
            .on_press(move |s: &mut App| s.show(Some(t)))
    };
    let wide = wide(app);
    let edge = if wide { 20.0 + l.inset() } else { 20.0 };
    let mut bar = row().key("tabs").w_full().h(52.0).pl(edge).pr(12.0 + l.trail).gap(18.0).center_y();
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
    bar = bar.child(one("tab-notes", "Notes", Tab::Notes));
    if app.watched().is_some() && !l.phone {
        bar = bar.child(one("tab-watch", "Watch", Tab::Watch));
    }
    if app.beside.is_some() {
        bar = bar.child(one("tab-side", "Side", Tab::Side));
    }
    if !l.phone {
        for it in app.pinned("task") {
            let (id, name) = (s(it, "id").to_owned(), s(it, "title"));
            let on = tab == Tab::App && app.panel.app == id;
            bar = bar.child(
                text(name.to_owned())
                    .key(format!("tab-app-{id}"))
                    .role("tab")
                    .font(if on { theme::ROW_B } else { theme::ROW })
                    .color(if on { l.t.ink } else { l.t.mut_ })
                    .truncate()
                    .max_w(140.0)
                    .on_press(move |s: &mut App| {
                        s.panel.app.clone_from(&id);
                        s.show(Some(Tab::App));
                    }),
            );
        }
    }
    bar = bar.child(el().grow(1.0));
    let mut tools = row().gap(4.0).center_y();
    if tab == Tab::App
        && let Some(it) = app.thing(&app.panel.app).filter(|x| super::stuff::waits(x))
    {
        let it = it.clone();
        tools = tools.child(super::button("app-allow", "Allow\u{2026}", false, l).on_press(move |s: &mut App| s.ask_allow(&it, false)));
    }
    if tab == Tab::Review {
        let find = icon_button("find-file", &icons::SEARCH, "Open a file", l).help("Open a file");
        tools = tools.child(find.on_press(|s: &mut App, tx: &mut rune::Tx| s.find_file(tx)));
        if !l.phone {
            let says = if wide { "Back beside the conversation" } else { "Use the whole page" };
            let i = if wide { &icons::SHRINK } else { &icons::GROW };
            tools = tools.child(icon_button("panel-wide", i, says, l).help(says).on_press(|s: &mut App| s.panel.wide = !s.panel.wide));
        }
    }
    tools = tools.child(icon_button("panel-close", &icons::X, "Close the panel", l).on_press(|s: &mut App| s.show(None)));
    bar = bar.child(tools);
    let body = match tab {
        Tab::Review if app.panel.file.is_some() => app.panel.file.as_ref().map_or_else(el, |f| super::file::view(app, f, l)),
        Tab::Review => super::review::view(app, id, l),
        Tab::Preview => super::preview::view(app, l),
        Tab::Shell => super::shell::view(app, id, l),
        Tab::Side => super::task::beside(app, l),
        Tab::Notes => super::notes::view(app, id, l),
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
        Stand::Conflict | Stand::Failed => ic(&icons::X, 15.0, l.t.bad),
        Stand::Running => super::ring(13.0, l),
        Stand::Ready => ic(&icons::CHECK, 15.0, l.t.fin),
        Stand::Open => el().size(13.0, 13.0).radius(6.5).border(1.6, l.t.mut_),
        Stand::Ran | Stand::Merged | Stand::Closed => ic(&icons::CHECK, 15.0, l.t.mut_),
    }
}
