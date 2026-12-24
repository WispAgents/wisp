//! Over words selected in an answer: Comment and Copy; then the card the comment is written in.

use rune::{Align, El, Side, col, row, text, text_input};

use super::{Look, button, icons};
use crate::state::App;
use crate::theme;

/// The two things to do with selected words, right over where the pointer let go.
pub fn bar(app: &App, l: &Look) -> Option<El> {
    let p = app.lit.as_ref().filter(|_| app.noting.is_none() && app.pop.is_none() && app.ask.is_none())?;
    let words = p.words.clone();
    let act = |key: &'static str, i: &'static rune::Icon, name: &'static str| {
        row()
            .key(key)
            .role("button")
            .label(name)
            .focusable(true)
            .h(l.tall(28.0))
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(theme::round(8.0))
            .hover_fill(l.t.hov)
            .child(super::ic(i, 14.0, l.t.mut_))
            .child(text(name).font(theme::row()).color(l.t.ink).nowrap())
    };
    Some(
        row()
            .key("picked")
            .role("toolbar")
            .padding(4.0)
            .radius(theme::round(8.0))
            .fill(l.t.bg)
            .border(1.0, l.t.line)
            .shadow(8.0, 24.0, l.t.shade)
            .hit()
            .keeps_text_selection()
            .child(act("remark-on", &icons::PEN, "Comment").on_press(App::note_picked))
            .child(act("remark-copy", &icons::COPY, "Copy").on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.copied(words.clone(), "the words", tx);
                s.lit = None;
            }))
            .anchored_rect([p.at[0], p.at[1] - 8.0, 1.0, 16.0], Side::Top, Align::Center, 8.0),
    )
}

pub fn writer(app: &App, l: &Look) -> Option<El> {
    let w = app.noting.as_ref()?;
    let ready = !w.text.text.trim().is_empty();
    let about = if w.quote.is_empty() { w.label.clone() } else { w.quote.clone() };
    let card = col()
        .key("remark-card")
        .role("dialog")
        .label("A comment on the answer")
        .w(440.0_f32.min(l.width - 24.0))
        .padding(12.0)
        .gap(8.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .hit()
        .on_escape(|s: &mut App, _: &mut rune::Tx| s.drop_note())
        .child(text(about).key("about").font(theme::row()).color(l.t.mut_).wrap().max_lines(3).w_full())
        .child(super::tall(
            "remark-in",
            200.0,
            text_input(&w.text, theme::body())
                .key("remark")
                .label("Your comment")
                .placeholder("What about it?", l.t.mut_)
                .color(l.t.ink)
                .w_full()
                .wrap()
                .min_h(44.0)
                .on_edit_opt(|s: &mut App| s.noting.as_mut().map(|w| &mut w.text))
                .on_submit(|s: &mut App, tx: &mut rune::Tx| s.keep_note(tx)),
        ))
        // a phone has no room for it beside the buttons
        .children(l.phone.then(|| text("It goes with your next message").font(theme::small()).color(l.t.mut_)))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(if l.phone { "" } else { "It goes with your next message" })
                        .font(theme::small())
                        .color(l.t.mut_)
                        .grow(1.0)
                        .truncate(),
                )
                .child(button("remark-no", "Cancel", false, l).on_press(App::drop_note))
                .child(button("remark-go", "Comment", ready, l).on_press(App::keep_note)),
        );
    Some(match w.at {
        Some([x, y]) => card.anchored_rect([x, y - 8.0, 1.0, 16.0], Side::Bottom, Align::Center, 8.0),
        None => card.anchored("box", Side::Top, Align::Start, 6.0),
    })
}
