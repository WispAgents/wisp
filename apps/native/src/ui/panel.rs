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

/// Something the panel shows: its key, its name, and for an app which one.
type Place = (String, String, Tab, String);

/// All it shows for this task, in order: what it always has, then the apps kept beside every task.
fn places(app: &App, id: &str, l: &Look) -> Vec<Place> {
    let one = |k: &str, n: &str, t: Tab| (format!("tab-{k}"), n.to_owned(), t, String::new());
    let mut v = vec![one("review", "Review", Tab::Review)];
    if !l.phone {
        v.push(one("preview", "Preview", Tab::Preview));
        // its page is a terminal already
        if !app.task(id).is_some_and(crate::term::in_terminal) {
            v.push(one("shell", "Shell", Tab::Shell));
        }
    } else if app.panel.tab == Some(Tab::Shell) {
        // on a phone it opens from the task's menu: while it's open, it says where you are
        v.push(one("shell", "Shell", Tab::Shell));
    } else if app.panel.tab == Some(Tab::Preview) {
        v.push(one("preview", "Preview", Tab::Preview));
    }
    v.push(one("notes", "Notes", Tab::Notes));
    v.push(one("uses", "Resources", Tab::Uses));
    if app.watched().is_some() && !l.phone {
        v.push(one("watch", "Watch", Tab::Watch));
    }
    if app.beside.is_some() {
        v.push(one("side", "Side", Tab::Side));
    }
    if !l.phone {
        v.extend(
            app.pinned("task")
                .iter()
                .map(|it| (format!("tab-app-{}", s(it, "id")), s(it, "title").to_owned(), Tab::App, s(it, "id").to_owned())),
        );
    }
    v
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

fn place(p: Place, on: bool, l: &Look) -> El {
    text(p.1.clone())
        .key(p.0.clone())
        .role("tab")
        .checked(on)
        .focusable(true)
        .min_w(l.tall(0.0))
        .py(if l.finger { 12.0 } else { 8.0 })
        .font(if on { theme::row_b() } else { theme::row() })
        .color(if on { l.t.ink } else { l.t.mut_ })
        .truncate()
        .max_w(140.0)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.show_place(p.2, &p.3, tx))
}

/// The tabs there's room for, and a list of the others.
fn tabs(app: &App, id: &str, tab: Tab, room: f32, l: &Look) -> Vec<El> {
    let all = places(app, id, l);
    let on = all.iter().position(|p| p.2 == tab && (tab != Tab::App || p.3 == app.panel.app));
    // about eight a letter, and the gap
    #[allow(clippy::cast_precision_loss)] // a handful of letters
    let wide: Vec<f32> = all.iter().map(|p| (p.1.chars().count() as f32 * 8.0).min(140.0) + gap(l)).collect();
    let shown = fits(&wide, on.unwrap_or(usize::MAX), room, l.tall(32.0) + gap(l));
    let rest: Vec<Place> = all.iter().enumerate().filter(|(i, _)| !shown.contains(i)).map(|x| x.1.clone()).collect();
    let mut v: Vec<El> = all.into_iter().enumerate().filter(|(i, _)| shown.contains(i)).map(|(i, p)| place(p, Some(i) == on, l)).collect();
    if !rest.is_empty() {
        v.push(
            icon_button("tab-more", &icons::MORE, "More beside the task", l)
                .help("More beside the task")
                .on_press(move |_: &mut App, tx: &mut rune::Tx| App::more_places(&rest, tx)),
        );
    }
    v
}

fn gap(l: &Look) -> f32 {
    if l.phone { 10.0 } else { 16.0 }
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
        .gap(gap(l))
        .center_y();
    if tab == Tab::Activity {
        // a list of its own: what's in it opens the others
        let bar = bar.child(text("Activity").font(theme::row_b()).color(l.t.ink).grow(1.0));
        let bar = bar.child(icon_button("panel-close", &icons::X, "Close Activity", l).on_press(|s: &mut App| s.show(None)));
        let page = row().key("panel").w(w).h_full().shrink_by(0.0);
        let page = if wide { page } else { page.child(el().w(1.0).h_full().fill(l.t.line)) };
        return page.child(col().grow(1.0).min_w(0.0).h_full().child(bar).child(super::activity::view(app, id, w, l)));
    }
    let least = if l.finger { 44.0 } else { 36.0 };
    // the way out, a file to open, the whole page; an app that waits for your word has a button for it
    let mut kept = least;
    if tab == Tab::Review {
        kept += least;
    }
    if matches!(tab, Tab::Review | Tab::Preview) && !l.phone && room >= BOTH {
        kept += least;
    }
    if tab == Tab::App {
        kept += 90.0;
    }
    let has = w - edge - 12.0 - if l.phone { 0.0 } else { l.trail } - kept - gap(l);
    bar = bar.children(tabs(app, id, tab, has, l)).child(el().grow(1.0)).child(tools(app, tab, room, l));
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
