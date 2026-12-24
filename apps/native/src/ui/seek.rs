//! The line over a conversation while you look for words in it.

use rune::{El, col, row, text, text_input};

use super::{Look, ic, icon_button};
use crate::icons;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, l: &Look) -> Option<El> {
    let x = app.seek.as_ref()?;
    let n = x.hits.len();
    let typed = x.q.text.trim().chars().count() > 1;
    let count = match n {
        0 if !typed => String::new(),
        0 => "Not found".to_owned(),
        _ => format!("{} of {n}", x.at + 1),
    };
    let step = |key: &'static str, i, name: &'static str, back: bool| {
        icon_button(key, i, name, l)
            .help(name)
            .opacity(if n == 0 { 0.4 } else { 1.0 })
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.seek_on(back, tx))
    };
    let line = x.hits.get(x.at).map(|h| h.line.as_str()).filter(|t| !t.is_empty());
    let bar = row()
        .w_full()
        .h(44.0)
        .gap(4.0)
        .center_y()
        .child(ic(&icons::SEARCH, 16.0, l.t.mut_))
        .child(
            text_input(&x.q, theme::row())
                .key("seek-in")
                .label("Find in this task")
                .placeholder("Find in this task", l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .min_w(0.0)
                .ml(8.0)
                .on_edit_opt(|s: &mut App| s.seek.as_mut().map(|x| &mut x.q))
                .on_input_change(|s: &mut App, tx: &mut rune::Tx| s.seek_typed(tx)),
        )
        .child(text(count).font(theme::small()).color(l.t.mut_).nowrap().mr(6.0))
        .child(step("seek-up", &icons::UP, "The one before", true))
        .child(step("seek-down", &icons::DOWN, "The one after", false))
        .child(icon_button("seek-end", &icons::X, "Close", l).help("Close").on_press(App::end_seek));
    let c = col().key("seek").w_full().max_w(l.col).child(bar).children(line.map(|t| {
        // it's in what a step ran or printed, which is folded away: the line itself says where
        row().w_full().pl(24.0).pb(8.0).child(text(t.to_owned()).key("seek-line").font(theme::CODE).color(l.t.mut_).truncate())
    }));
    Some(
        col()
            .w_full()
            .shrink_by(0.0)
            .child(row().w_full().justify_center().px(24.0).child(c))
            .child(rune::el().w_full().h(1.0).fill(l.t.line)),
    )
}
