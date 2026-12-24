//! The buttons plugins put in the prompt box, after what it may do (ADR-0236): by name where there's room, then by their
//! mark, and in the + menu when there's none. And the card one of them opens, over the box it's in.

use rune::{Align, El, IconSource, OwnedIcon, Side, col, el, icon, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::prompt::MARK;
use super::{Look, icon_button};
use crate::box_piece::MOST;
use crate::icons;
use crate::state::App;
use crate::theme;

/// Its icon: one of the app's own, or its path drawn as theirs are.
fn mark(app: &App, u: &Value) -> IconSource {
    if let Some(i) = u.get("icon").and_then(Value::as_str).and_then(icons::named) {
        return i.into();
    }
    let Some(d) = u.pointer("/icon/path").and_then(Value::as_str) else { return (&icons::PIECE).into() };
    let mut all = app.change.icons.borrow_mut();
    let made = all.entry(d.to_owned()).or_insert_with(|| {
        // the kernel let only path letters and numbers through; what's drawn is looked at again
        let fine = d.len() <= 600 && d.chars().all(|c| c.is_ascii_alphanumeric() || " .,-".contains(c));
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{d}" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>"#
        );
        fine.then(|| OwnedIcon::from_restricted_svg(format!("plugin-{d}"), &svg).ok()).flatten()
    });
    made.as_ref().map_or_else(|| (&icons::PIECE).into(), Into::into)
}

#[allow(clippy::cast_precision_loss)] // a word or two
fn named(u: &Value) -> f32 {
    s(u, "title").chars().count() as f32 * 7.2 + 42.0
}

/// What the line has room for, in `left` points: how many, and whether by name.
fn fits(list: &[&Value], left: f32) -> (usize, bool) {
    let first = &list[..list.len().min(MOST)];
    if first.len() == list.len() && first.iter().map(|u| named(u) + 4.0).sum::<f32>() <= left {
        return (first.len(), true);
    }
    let mut room = left;
    let n = first.iter().take_while(|_| {
        room -= MARK;
        room >= 0.0
    });
    (n.count(), false)
}

/// The buttons, in the `left` points the pickers leave.
pub fn buttons(app: &App, left: f32, side: bool, l: &Look) -> Vec<El> {
    let list = app.box_pieces();
    let (n, by_name) = fits(&list, left);
    app.change.in_box[usize::from(side)].set(n);
    list.into_iter().take(n).map(|u| one(app, u, by_name, side, l)).collect()
}

/// Whether some are only in the + menu.
pub fn more(app: &App, side: bool) -> bool {
    app.box_pieces().len() > app.change.in_box[usize::from(side)].get()
}

fn one(app: &App, u: &Value, by_name: bool, side: bool, l: &Look) -> El {
    let (id, title) = (s(u, "id").to_owned(), s(u, "title").to_owned());
    let open = app.pieces.iter().any(|p| p.id == id && !p.silent() && p.into.as_ref().is_some_and(|i| i.side == side));
    let r = row()
        .key(format!("box-{id}{}", if side { "-side" } else { "" }))
        .role("button")
        .label(title.clone())
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .shrink_by(0.0)
        .fill(if open { l.t.hov } else { rune::Color::TRANSPARENT })
        .hover_fill(l.t.hov)
        .child(el().size(16.0, 16.0).center().shrink_by(0.0).child(icon(mark(app, u), 16.0).color(l.t.mut_)))
        .on_press(move |a: &mut App| a.press_box(&id, side));
    if by_name { r.child(text(title).font(theme::row()).color(l.t.mut_).nowrap()) } else { r.w(44.0).justify_center().help(title) }
}

/// The ones the box has no room for, as lines of its + menu.
pub fn rows(app: &App, side: bool, l: &Look) -> Vec<El> {
    let past = app.change.in_box[usize::from(side)].get();
    let list = app.box_pieces().into_iter().skip(past);
    list.map(|u| {
        let id = s(u, "id").to_owned();
        let key = format!("add-{id}");
        let i = icon(mark(app, u), 16.0).color(l.t.mut_);
        super::picker::marked(i, super::prompt::option(&key, s(u, "title"), None, false, l))
            .on_press(move |a: &mut App| a.press_box(&id, side))
    })
    .collect()
}

/// What the pressed button shows, over its box.
pub fn card(app: &App, l: &Look) -> Option<El> {
    let id = app.change.open.as_deref()?;
    let u = app.box_pieces().into_iter().find(|u| s(u, "id") == id)?;
    let p = app.pieces.iter().find(|p| p.id == id && p.into.is_some());
    let side = p.and_then(|p| p.into.as_ref()).is_some_and(|i| i.side);
    let inner = p.map_or_else(|| super::change::elsewhere(l), |p| super::piece::view(app, p, l));
    let shut = icon_button("shut-piece", &icons::X, "Close", l).on_press(|a: &mut App| {
        a.shut_box();
        a.focus = Some("prompt");
    });
    let head = text(s(u, "title").to_owned()).font(theme::row_b()).color(l.t.ink).grow(1.0).min_w(0.0).truncate();
    let c = col()
        .key("box-card")
        .role("group")
        .label(s(u, "title").to_owned())
        .w((l.width - 24.0).min(360.0))
        .px(12.0)
        .py(8.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .hit()
        .child(row().w_full().center_y().child(head).child(shut))
        .child(col().w_full().min_h(0.0).shrink().scroll(rune::ScrollSpec::default()).child(inner));
    let (over, end) = if side { ("side-box", Align::End) } else { ("box", Align::Start) };
    Some(c.anchored_fit(over, Side::Top, end, 6.0).anchored_margin(12.0))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::fits;

    #[test]
    fn names_give_way_to_marks_and_marks_to_the_menu() {
        let all: Vec<Value> = (0..5).map(|n| json!({ "id": n.to_string(), "title": "Checklist" })).collect();
        let two: Vec<&Value> = all.iter().take(2).collect();
        assert_eq!(fits(&two, 400.0), (2, true));
        assert_eq!(fits(&two, 200.0), (2, false));
        assert_eq!(fits(&two, 60.0), (1, false));
        assert_eq!(fits(&two, -30.0), (0, false));
        assert_eq!(fits(&all.iter().collect::<Vec<_>>(), 4_000.0), (4, false), "the fifth is in the menu");
        assert_eq!(fits(&[], 100.0), (0, true));
    }
}
