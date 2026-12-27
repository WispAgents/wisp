//! The card in the corner that names the tasks a restart cut off, with one button for all of them.

use rune::{El, col, el, row, text};
use wisp_view::model::s;

use super::{Look, at_work, button, dot, words};
use crate::state::{App, Page};
use crate::theme;

const NAMED: usize = 3;

pub fn view(app: &App, l: &Look) -> Option<El> {
    // the box and the keyboard leave it no room
    let (ids, going) = app.cut_card().filter(|_| !l.cramped())?;
    let n = crate::member::count(ids.len(), "task");
    let title = if going { format!("Carrying on with {n}") } else { format!("{n} stopped when wisp restarted") };
    let shown = if app.cut.all { ids.len() } else { NAMED };
    let mut list = col().key("cut-list").children(ids.iter().take(shown).filter_map(|id| named(app, id, going, l)));
    if ids.len() > shown {
        let more = text(format!("{} more", ids.len() - shown)).font(theme::row()).color(l.t.mut_);
        list = list.child(line("cut-more", l).pl(36.0).child(more).on_press(|s: &mut App| s.cut.all = true));
    }
    if app.cut.all {
        // as wide as its rows light up, which a scrolled list would cut
        list = list.mx(-12.0).px(12.0).max_h((l.free() * 0.5).max(120.0)).scroll(rune::ScrollSpec::default());
    }
    let w = if l.phone { l.width - 16.0 } else { 344.0 };
    let mut c = col()
        .key("cut")
        .role("status")
        .w(w)
        .padding(16.0)
        .gap(12.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .hit()
        .child(col().w_full().gap(4.0).child(words("cut-title", title, theme::strong(), l.t.ink)).child(list));
    if !going {
        let all = if ids.len() == 1 { "Carry on".to_owned() } else { format!("Carry on with all {}", ids.len()) };
        let wide = |b: El| if l.phone { b.grow(1.0) } else { b };
        c = c.child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(wide(button("cut-on", &all, true, l)).on_press(App::carry_all_on))
                .child(wide(button("cut-no", "Not now", false, l)).on_press(App::not_now)),
        );
    }
    if l.phone {
        let place = col().key("cut-place").absolute(0.0, 0.0).w(l.width).h(l.height - l.bottom - 8.0).justify_end().items_center();
        return Some(place.child(c));
    }
    Some(c.absolute(l.width - w - 16.0, l.top + super::BAR + 4.0))
}

fn line(key: &str, l: &Look) -> El {
    row()
        .key(key.to_owned())
        .role("button")
        .focusable(true)
        .h(if l.finger { 44.0 } else { 32.0 })
        .px(12.0)
        .mx(-12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
}

fn named(app: &App, id: &str, going: bool, l: &Look) -> Option<El> {
    let t = app.task(id)?;
    let mark = if going && app.is_trying(id) { el().size(16.0, 16.0).center().shrink_by(0.0).child(at_work(12.0, l)) } else { dot(t, l) };
    let go = id.to_owned();
    Some(
        line(&format!("cut-{id}"), l)
            .label(super::aloud(t, s(t, "title")))
            .child(mark)
            .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
            .child(text(app.project(t)).font(theme::small()).color(l.t.mut_).nowrap())
            .on_press(move |s: &mut App| s.go(Page::Task(go.clone()))),
    )
}
