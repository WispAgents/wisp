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
    app.panel.w.unwrap_or((room * 0.48).min(760.0)).clamp(LEAST, most)
}

/// Something the panel shows.
#[derive(Debug, Clone)]
pub struct Place {
    pub key: String,
    pub name: String,
    pub tab: Tab,
    /// which shell or preview, after the first
    pub nth: u32,
    /// which app
    pub app: String,
    /// something in it is new
    news: bool,
}

/// All it shows for this task, in order: what it always has, then the apps kept beside every task.
fn places(app: &App, id: &str, l: &Look) -> Vec<Place> {
    let one = |k: &str, n: &str, tab: Tab| Place {
        key: format!("tab-{k}"),
        name: n.to_owned(),
        tab,
        nth: 0,
        app: String::new(),
        news: tab == Tab::Side && app.panel.tab != Some(Tab::Side) && app.side_news(id),
    };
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
    // a tab you put there yourself comes before the ones that are always there
    if crate::web::APPS {
        v.extend(
            app.pieces_in(crate::bits::BESIDE)
                .map(|u| Place { app: s(u, "id").to_owned(), ..one(&format!("piece-{}", s(u, "id")), s(u, "title"), Tab::Piece) }),
        );
    }
    v.push(one("notes", "Notes", Tab::Notes));
    v.push(one("uses", "Resources", Tab::Uses));
    if app.watched().is_some() && !l.phone {
        v.push(one("watch", "Watch", Tab::Watch));
    }
    if app.beside.is_some() || app.panel.tab == Some(Tab::Side) || !app.sides_of(id).is_empty() {
        v.push(one("side", "Side", Tab::Side));
    }
    v.extend(app.more_tabs(id).iter().map(|m| {
        let name = crate::more::name(m.tab, m.nth);
        Place { nth: m.nth, ..one(&name.to_lowercase().replace(' ', "-"), &name, m.tab) }
    }));
    if !l.phone {
        v.extend(
            app.pinned("task")
                .iter()
                .map(|it| Place { app: s(it, "id").to_owned(), ..one(&format!("app-{}", s(it, "id")), s(it, "title"), Tab::App) }),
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
    let (tab, nth, key) = (p.tab, p.nth, p.key.clone());
    let news = p.news.then(|| el().size(6.0, 6.0).radius(3.0).shrink_by(0.0).fill(l.t.fin));
    let label = if p.news { format!("{}, something new", p.name) } else { p.name.clone() };
    let name = text(p.name.clone())
        .font(if on { theme::row_b() } else { theme::row() })
        .color(if on { l.t.ink } else { l.t.mut_ })
        .truncate()
        .max_w(140.0);
    let t = row()
        .key(key)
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
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.show_place(&p, tx));
    if !on || nth == 0 {
        return t;
    }
    // one you added goes by its own ×, while it's open
    let says = format!("Close {}", crate::more::name(tab, nth));
    let x = icon_button("tab-close", &icons::X, &says, l).size(l.tall(CLOSE), l.tall(CLOSE)).help(says.clone());
    row().gap(2.0).center_y().child(t).child(x.on_press(move |s: &mut App| s.close_more(tab, nth)))
}

/// The × of a tab you added.
const CLOSE: f32 = 24.0;

/// What the + adds.
fn add_menu(app: &App, tx: &mut rune::Tx) {
    let own = app.task(app.draft_key()).is_some_and(crate::term::in_terminal);
    let mut m = rune::PopupMenu::new().item(rune::PopupItem::new("side", "Side discussion"));
    if !own {
        m = m.item(rune::PopupItem::new("shell", "Shell"));
    }
    if crate::web::APPS {
        m = m.item(rune::PopupItem::new("preview", "Preview"));
    }
    tx.popup_menu(m, "tab-add", |s: &mut App, picked, tx| match picked {
        Some("side") => s.new_side(tx),
        Some("shell") => {
            s.open_more(Tab::Shell);
            tx.focus_when_shown("screen", false);
        }
        Some("preview") => s.open_more(Tab::Preview),
        _ => {}
    });
}

/// The tabs there's room for, and a list of the others.
fn tabs(app: &App, id: &str, tab: Tab, room: f32, l: &Look) -> Vec<El> {
    let all = places(app, id, l);
    let on = all
        .iter()
        .position(|p| p.tab == tab && p.nth == app.panel.nth && (!matches!(tab, Tab::App | Tab::Piece) || p.app == app.panel.app));
    // about eight a letter, and the gap
    #[allow(clippy::cast_precision_loss)] // a handful of letters
    let wide: Vec<f32> = all
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let extra = if p.nth > 0 && Some(i) == on { l.tall(CLOSE) + 2.0 } else { 0.0 } + if p.news { 12.0 } else { 0.0 };
            (p.name.chars().count() as f32 * 8.0).min(140.0) + extra + gap(l)
        })
        .collect();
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
    let mut tools = row().gap(if l.phone { 2.0 } else { 4.0 }).center_y().shrink_by(0.0);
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
    let least = if l.finger { 44.0 } else { 36.0 };
    // the way out, a file to open, the whole page; an app that waits for your word has a button for it
    let mut kept = least * 2.0 + gap(l);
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
    bar = bar
        .children(tabs(app, id, tab, has, l))
        .child(
            icon_button("tab-add", &icons::PLUS, "Add a tab", l)
                .help("Add a side discussion, a shell or a preview")
                .on_press(|s: &mut App, tx: &mut rune::Tx| add_menu(s, tx)),
        )
        .child(el().grow(1.0))
        .child(tools(app, tab, room, l));
    let body = match tab {
        Tab::Review if app.panel.file.is_some() => app.panel.file.as_ref().map_or_else(el, |f| super::file::view(app, f, l)),
        Tab::Review => super::review::view(app, id, l),
        Tab::Preview => super::preview::view(app, l),
        Tab::Shell => super::shell::view(app, id, l),
        Tab::Side => super::talks::view(app, id, l),
        Tab::Notes => super::notes::view(app, id, l),
        Tab::Uses => super::uses::view(app, id, l),
        Tab::Watch => super::watch::view(app, l),
        Tab::Piece => super::bits::tab(app, l),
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
