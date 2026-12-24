//! The last tasks, while Control is held.

use rune::{El, col, el, row, text};
use wisp_view::model::s;

use super::{Look, dot};
use crate::state::App;
use crate::theme;

pub fn view(app: &App, l: &Look) -> Option<El> {
    let f = app.flip.as_ref().filter(|f| f.shown)?;
    let w = (l.width - 32.0).min(460.0);
    let mut c = col()
        .key("flip")
        .role("dialog")
        .label("The last tasks")
        .w(w)
        .padding(6.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(16.0, 60.0, l.t.shade);
    for (i, id) in f.list.iter().enumerate() {
        let Some(t) = app.task(id) else { continue };
        let mut r = row()
            .key(format!("flip-{i}"))
            .role("button")
            .label(s(t, "title").to_owned())
            .w_full()
            .h(36.0)
            .px(12.0)
            .gap(12.0)
            .center_y()
            .radius(theme::round(8.0))
            .my(1.0)
            .hover_fill(l.t.hov)
            .child(el().size(14.0, 14.0).center().child(dot(t, l)))
            .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
            .child(text(app.project(t)).font(theme::small()).color(l.t.mut_).shrink_by(0.0));
        if i == f.at {
            r = r.fill(l.t.hov);
        }
        c = c.child(r.on_press(move |s: &mut App| s.flip_to(i)));
    }
    Some(el().key("flip-over").absolute(0.0, 0.0).w_full().h_full().center().child(c))
}
