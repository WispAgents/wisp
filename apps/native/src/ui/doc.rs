//! A document an answer gives you: its opening in the conversation, and the whole of it over the page once you press it.

use rune::{El, ScrollFade, ScrollSpec, col, row, text};
use rune_kit::markdown::Markdown;
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, blocks, desk, ic};
use crate::icons;
use crate::state::App;
use crate::theme;

/// How much of it the conversation shows.
const TALL: f32 = 184.0;
const FADE: f32 = 56.0;

/// The words that can be in sight: a long one isn't laid out whole to show its first lines.
fn opening(t: &str) -> &str {
    const LINES: usize = 24;
    const MOST: usize = 2_400;
    let end = t.match_indices('\n').nth(LINES).map_or(t.len(), |x| x.0);
    &t[..t.floor_char_boundary(end.min(MOST))]
}

pub fn name_of(b: &Value) -> &str {
    let (title, path) = (s(b, "title"), s(b, "path"));
    if title.is_empty() { path.rsplit('/').next().unwrap_or(path) } else { title }
}

pub fn card(id: &str, b: &Value, c: El, l: &Look) -> El {
    let (name, words) = (name_of(b), s(b, "text"));
    let foot = row()
        .w_full()
        .h(8.0 + l.tall(32.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(ic(&icons::FILE, 16.0, l.t.mut_))
        .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink().min_w(0.0))
        .child(text(s(b, "path").to_owned()).font(theme::small()).color(l.t.mut_).truncate_head().grow(1.0).shrink_by(4.0).min_w(0.0))
        .child(ic(&icons::CHEV, 14.0, l.t.mut_));
    let look = (!words.trim().is_empty()).then(|| {
        let said = Markdown::new(opening(words).to_owned()).key("doc-md").wrap_anywhere(true).style(crate::reading(&l.t));
        // it's only looked at: a press anywhere on it opens the whole
        col()
            .key("doc-look")
            .w_full()
            .max_h(TALL)
            .px(16.0)
            .pt(12.0)
            .inert()
            .scroll(ScrollSpec::default())
            .scroll_fade(ScrollFade::feather(FADE).end_only())
            .child(said.build(&crate::kit(&l.t)).w_full())
    });
    let (id, b) = (id.to_owned(), b.clone());
    c.child(
        col()
            .key("open")
            .role("button")
            .label(format!("Open {name}"))
            .focusable(true)
            .w_full()
            .radius(theme::round(12.0))
            .fill(l.t.up)
            .hover_fill(l.t.hov)
            .children(look)
            .child(foot)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.read_doc(&id, &b, tx)),
    )
}

/// The whole of it. Words picked in it can be spoken about, as in the answer it's from.
pub fn reader(app: &App, l: &Look) -> El {
    let Some(d) = &app.doc else { return rune::el() };
    let (of, words, path) = (d.turn.clone(), d.text.clone(), d.path.clone());
    let body = col()
        .w_full()
        .selection_group(true)
        .on_pointer_move_local(|s: &mut App, p: rune::PointerEvent, tx: &mut rune::Tx| {
            s.at.set([p.window_x, p.window_y]);
            tx.live_only();
        })
        .on_selection_change(move |s: &mut App, x: &rune::SelectionChange, tx: &mut rune::Tx| s.picking(&of, x, tx))
        .child(blocks::md("doc-whole", &d.text, l));
    let foot = row()
        .w_full()
        .gap(4.0)
        .mt(16.0)
        .ml(-8.0)
        .child(desk::act("doc-copy", "Copy its text", l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            s.copied(words.clone(), "the document", tx);
        }))
        .children((!path.is_empty()).then(|| {
            desk::act("doc-file", "Open the file", l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.shut_doc();
                s.follow_url(&path, tx);
            })
        }));
    let body = super::tall("doc-tall", (l.height - 260.0).max(160.0), body);
    desk::card(&d.name, 780.0, col().w_full().child(body).child(foot), App::shut_doc, l)
        // in its own layer: a press outside it is one to put it away
        .children(super::remarks::bar(app, l))
}

#[cfg(test)]
mod tests {
    use super::opening;

    #[test]
    fn only_its_opening_is_laid_out() {
        assert_eq!(opening("# Plan\n\nShort"), "# Plan\n\nShort");
        assert_eq!(opening(&"a line\n".repeat(900)).lines().count(), 25);
        assert!(opening(&"é".repeat(9_000)).len() <= 2_400);
    }
}
