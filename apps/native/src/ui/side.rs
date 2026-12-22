//! The one sidebar: where to go, then every task you still have, by project, one line each.

use rune::{El, Icon, col, el, row, text};
use wisp_sync::client::State as Conn;
use wisp_view::model::s;
use wisp_view::sections::Section;

use super::{Look, dot, ic, icon_button, key_hint, when};
use crate::icons;
use crate::state::{App, Page, Side};
use crate::theme;

const TASK_H: f32 = 34.0;

fn place(key: &'static str, i: &'static Icon, label: &str, on: bool, tail: Option<El>, l: &Look) -> El {
    let mut r = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .h(if l.phone { 46.0 } else { 34.0 })
        .px(10.0)
        .gap(11.0)
        .center_y()
        .radius(8.0)
        .hover_fill(l.t.hov);
    if on {
        r = r.fill(l.t.hov);
    }
    r = r.child(ic(i, 17.0, l.t.mut_)).child(text(label.to_owned()).font(theme::BODY).color(l.t.ink).grow(1.0).truncate());
    match tail {
        Some(x) => r.child(x),
        None => r,
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let need = super::home::needs(app).len();
    let count = (need > 0).then(|| text(need.to_string()).font(theme::SMALL_B).color(l.t.ask));
    let later = app.list(Section::Later).len();
    let row_h = if l.phone { 46.0 } else { TASK_H };
    let mut top = col()
        .key("places")
        .w_full()
        .child(place("go-new", &icons::EDIT, "New task", app.page == Page::New, (!l.phone).then(|| key_hint("N", l)), l).on_press(
            |s: &mut App, tx: &mut rune::Tx| {
                s.go(Page::New);
                tx.focus("prompt", false);
            },
        ))
        .child(
            place("go-find", &icons::SEARCH, "Search", app.find.is_some(), (!l.phone).then(|| key_hint("\u{2318}K", l)), l)
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_find(tx)),
        )
        .child(place("go-home", &icons::HOME, "Home", app.page == Page::Home, count, l).on_press(|s: &mut App| s.go(Page::Home)))
        .child(
            place("go-crew", &icons::CREW, "Crew", matches!(app.page, Page::Crew | Page::Member(_)), faces(app), l)
                .on_press(|s: &mut App| s.go(Page::Crew)),
        )
        .child(
            place("go-scheduled", &icons::CLOCK, "Scheduled", app.page == Page::Scheduled, None, l)
                .on_press(|s: &mut App| s.go(Page::Scheduled)),
        );
    if later > 0 {
        top = top.child(
            place("go-later", &icons::LATER, "For later", app.page == Page::Later, Some(key_hint(&later.to_string(), l)), l)
                .on_press(|s: &mut App| s.go(Page::Later)),
        );
    }
    let list = col().key("tasks").grow(1.0).min_h(0.0).w_full().mt(8.0).scroll(rune::ScrollSpec::default()).child(
        col().w_full().growth(rune::GrowthSpec::default()).virtual_rows(app.side.len(), row_h, side_key, {
            let l = *l;
            move |s: &App, i| line(s, i, &l)
        }),
    );
    // what's here is what it last said: worth knowing before you act on it
    let lost = match app.conn {
        Conn::Live => None,
        Conn::Incompatible => Some("This app and its wisp are too far apart. Update both."),
        _ => Some("Reconnecting"),
    };
    let lost = lost.filter(|_| app.loaded).map(|say| {
        row()
            .key("lost")
            .role("status")
            .px(10.0)
            .py(6.0)
            .gap(9.0)
            .center_y()
            .child(super::ring(12.0, l))
            .child(text(say).font(theme::SMALL).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
    });
    let foot = row()
        .w_full()
        .center_y()
        .pt(8.0)
        .child(
            row()
                .key("go-settled")
                .role("button")
                .label("Settled")
                .focusable(true)
                .h(row_h)
                .px(10.0)
                .gap(9.0)
                .center_y()
                .radius(8.0)
                .hover_fill(l.t.hov)
                .child(ic(&icons::CHECK, 16.0, l.t.mut_))
                .child(text("Settled").font(theme::ROW).color(l.t.mut_))
                .on_press(|s: &mut App| s.go(Page::Settled)),
        )
        .child(el().grow(1.0))
        .child(icon_button("go-settings", &icons::GEAR, "Settings", l).on_press(|s: &mut App| s.go(Page::Settings)))
        .child(icon_button("theme", &icons::SUN, "Light or dark", l).on_press({
            let dark = l.t.dark;
            move |s: &mut App| {
                s.dark = Some(!dark);
                s.keep();
            }
        }));
    col()
        .key("side")
        .w(if l.phone { (l.width * 0.86).min(330.0) } else { WIDE })
        .h_full()
        .fill(l.t.side)
        .px(10.0)
        .pt(l.top + 14.0)
        .pb(10.0 + if l.phone { l.bottom } else { 0.0 })
        .child(top)
        .child(list)
        .children(lost)
        .child(foot)
}

/// How wide it is on a desktop.
pub const WIDE: f32 = 272.0;

/// The members at work or asking, three at most.
fn faces(app: &App) -> Option<El> {
    let busy = app.crew.iter().filter(|m| app.doing(m).0 < crate::crew::Doing::Free).take(3);
    let all: Vec<El> = busy.map(|m| super::crew::face(m, 18.0)).collect();
    (!all.is_empty()).then(|| row().gap(5.0).center_y().children(all))
}

fn side_key(s: &App, i: usize) -> std::borrow::Cow<'_, str> {
    match s.side.get(i) {
        Some(Side::Project(p)) => format!("p:{p}").into(),
        Some(Side::Task(id)) => id.as_str().into(),
        None => format!("gone-{i}").into(),
    }
}

fn line(app: &App, i: usize, l: &Look) -> El {
    let h = if l.phone { 46.0 } else { TASK_H };
    match app.side.get(i) {
        Some(Side::Project(p)) => {
            row().h(h).px(10.0).pb(5.0).items_end().child(text(p.clone()).font(theme::SMALL_B).color(l.t.mut_).truncate())
        }
        Some(Side::Task(id)) => {
            let Some(t) = app.task(id) else { return el().h(h) };
            let go = id.clone();
            let mut r = row()
                .role("button")
                .label(s(t, "title").to_owned())
                .focusable(true)
                .w_full()
                .h(h)
                .px(10.0)
                .gap(11.0)
                .center_y()
                .radius(8.0)
                .hover_fill(l.t.hov)
                .child(if super::home::to_merge(t).is_some() { super::mark(l.t.ask) } else { dot(t, l) })
                .child(text(s(t, "title").to_owned()).font(theme::ROW).color(l.t.ink).grow(1.0).truncate())
                .child(when(t, l));
            if app.page == Page::Task(id.clone()) {
                r = r.fill(l.t.hov);
            }
            r.on_press(move |s: &mut App| s.go(Page::Task(go.clone())))
        }
        None => el().h(h),
    }
}
