//! Search, over whatever page you're on.

use rune::{El, col, el, row, text, text_input};

use super::{Look, dot, ic};
use crate::find::To;
use crate::icons;
use crate::state::{App, Page};
use crate::theme;

pub fn view(app: &App, l: &Look) -> El {
    let Some(f) = &app.find else { return el() };
    let w = (l.width - 32.0).min(620.0);
    let mut c = col()
        .key("find")
        .w(w)
        .max_h((l.height * 0.7).min(l.height - l.bottom - find_top(l) - 12.0))
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(16.0, 60.0, l.t.shade)
        .child(
            row()
                .w_full()
                .h(52.0)
                .px(16.0)
                .gap(12.0)
                .center_y()
                .child(el().w(18.0).center().child(ic(&icons::SEARCH, 16.0, l.t.mut_)))
                .child(
                    text_input(&f.q, theme::body())
                        .key("find-in")
                        .py(1.0)
                        .label("Search")
                        .placeholder(if f.projects { "Start in which project?" } else { "Search, or say what to do" }, l.t.mut_)
                        .color(l.t.ink)
                        .grow(1.0)
                        .on_edit_opt(|s: &mut App| s.find.as_mut().map(|f| &mut f.q))
                        .on_input_change(|s: &mut App, _: &mut rune::Tx| s.typed()),
                ),
        );
    let typed = !f.q.text.trim().is_empty();
    if typed || !f.hits.is_empty() {
        let mut list = col().key("hits").w_full().min_h(0.0).shrink().padding(6.0).scroll(rune::ScrollSpec::default());
        if f.hits.is_empty() {
            list = list.child(text("Nothing by those words").font(theme::row()).color(l.t.mut_).px(12.0).py(8.0));
        }
        for (i, h) in f.hits.iter().enumerate() {
            let mark = match &h.to {
                To::Page(Page::Task(id)) => app.task(id).map_or_else(
                    || super::mark(l.t.line),
                    |t| {
                        // a settled one has no state to tell
                        if wisp_view::model::s(t, "state") == "done" { ic(&icons::SETTLED, 14.0, l.t.mut_) } else { dot(t, l) }
                    },
                ),
                To::Page(Page::Member(id)) => app.member(id).map_or_else(el, |m| super::crew::face(m, 18.0)),
                To::Page(Page::Settings(_)) => ic(&icons::GEAR, 16.0, l.t.mut_),
                To::Page(Page::New) => ic(&icons::EDIT, 16.0, l.t.mut_),
                To::Page(Page::Calls) => ic(&icons::CALL, 16.0, l.t.mut_),
                To::Page(Page::Crew) => ic(&icons::CREW, 16.0, l.t.mut_),
                To::Page(Page::Scheduled) => ic(&icons::CLOCK, 16.0, l.t.mut_),
                To::Page(Page::Later) => ic(&icons::LATER, 16.0, l.t.mut_),
                To::Page(Page::Settled) => ic(&icons::SETTLED, 16.0, l.t.mut_),
                To::Page(Page::Stuff) | To::Thing(_) => ic(&icons::STUFF, 16.0, l.t.mut_),
                To::Recipe(_) | To::Flow(_) | To::Trigger(_) | To::Factory(_) | To::Act(_) => ic(&icons::PLAY, 16.0, l.t.mut_),
                To::Project(_) => ic(&icons::FOLDER, 16.0, l.t.mut_),
                _ => ic(&icons::CHEV, 14.0, l.t.mut_),
            };
            let mut r = row()
                .key(format!("hit-{i}"))
                .role("button")
                .label(if h.under.is_empty() { h.title.clone() } else { format!("{}, {}", h.title, h.under) })
                .w_full()
                .h(if l.finger { 44.0 } else { 36.0 })
                .px(12.0)
                .gap(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.hov)
                .child(el().size(18.0, 18.0).center().child(mark))
                .child(text(h.title.clone()).font(theme::row()).color(l.t.ink).max_w(w * 0.6).truncate())
                .child(text(h.under.clone()).font(theme::small()).color(l.t.mut_).grow(1.0).truncate());
            if i == f.at {
                r = r.fill(l.t.hov);
            }
            list = list.child(r.on_press(move |s: &mut App, tx: &mut rune::Tx| s.pick_find(i, tx)));
        }
        c = c.child(el().w_full().h(1.0).fill(l.t.line)).child(list);
    }
    // while it's open the page behind it is out of reach, for who listens to it too
    super::holds(el().key("find-over"))
        .role("dialog")
        .label("Search")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().key("find-veil")
                .label("Close the search")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(rune::Color::BLACK.alpha(0.3))
                .on_press(|s: &mut App| s.find = None),
        )
        .child(row().absolute(0.0, find_top(l)).w_full().justify_center().child(c))
}

/// How far down it stands: with a keyboard up there's none to give away.
fn find_top(l: &Look) -> f32 {
    if l.phone { l.top + 12.0 } else { (l.height * 0.14).max(l.top + 12.0) }
}
