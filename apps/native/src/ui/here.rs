//! No wisp to show yet: what's going on, why, and the two ways on.

use rune::{El, col, el, row, text, text_input};

use super::{Look, button, words};
use crate::here::{Stage, short};
use crate::state::App;
use crate::theme;

/// Said only once it's worth saying: a wisp that answers does it before this could be read.
pub fn view(app: &App, l: &Look) -> El {
    let (line, sub) = match &app.here.stage {
        Stage::Looking | Stage::Up => ("Connecting to wisp".to_owned(), short(&app.here.url).to_owned()),
        Stage::Starting => {
            ("Starting wisp".to_owned(), "It wasn't running on this computer. The first time takes a little longer.".to_owned())
        }
        Stage::Gone(why) => ("No wisp to show".to_owned(), why.clone()),
    };
    let mut c = col()
        .key("here")
        .w_full()
        .max_w(460.0)
        .px(24.0)
        .child(super::hand(64.0).mb(16.0))
        .child(words("line", line, theme::title(), l.t.ink))
        .child(words("sub", sub, theme::body(), l.t.mut_).mt(6.0));
    if let Stage::Gone(why) = &app.here.stage {
        if why.contains("isn't installed") {
            c = c.child(
                col().mt(16.0).gap(8.0).child(words("how", "Install it from a terminal, then try again:", theme::row(), l.t.mut_)).child(
                    el().px(12.0)
                        .py(8.0)
                        .radius(theme::round(8.0))
                        .fill(l.t.up)
                        .child(text("npm install -g wisp-agents").font(theme::CODE).color(l.t.ink).selectable(true)),
                ),
            );
        }
        c = c
            .child(row().mt(20.0).child(button("again", "Try again", true, l).on_press(|s: &mut App| s.look_here())))
            .child(words("else", "Or a wisp on another computer", theme::small_b(), l.t.mut_).mt(32.0))
            .child(field(app, l).mt(8.0));
    }
    col().w_full().h_full().center().child(c)
}

/// Where the wisp is, to type and connect.
pub fn field(app: &App, l: &Look) -> El {
    row()
        .key("address-row")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            el().grow(1.0).min_w(0.0).px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).child(
                text_input(&app.here.at, theme::row())
                    .single_line()
                    .select_all_on_focus(true)
                    .key("wisp-at")
                    .py(2.0)
                    .label("The wisp's address")
                    .placeholder("192.168.1.20:4477", l.t.mut_)
                    .color(l.t.ink)
                    .w_full()
                    .on_edit(|s: &mut App| &mut s.here.at)
                    .on_submit(|s: &mut App, _: &mut rune::Tx| s.connect_typed()),
            ),
        )
        .child(button("connect", "Connect", false, l).on_press(|s: &mut App| s.connect_typed()))
}
