//! What the editor's language says, over and under the code: what fits at the caret, and what's wrong on its line.

use rune::{El, col, el, row, text};
use rune_kit::code_editor::CodeEditor;

use super::{Look, button, icon_button};
use crate::files::Opened;
use crate::icons;
use crate::lens::{SHOWN, count};
use crate::state::App;
use crate::theme;

const ROW_H: f32 = 28.0;

/// The code with a line under what's wrong.
pub fn marked(mut e: CodeEditor, app: &App, f: &Opened, l: &Look) -> CodeEditor {
    let t = &f.text.text;
    // they're about the file you're in: another one beside it has none yet
    if app.panel.file.as_ref().is_none_or(|x| x.path != f.path) {
        return e;
    }
    for p in &app.lens.problems {
        // typed since: a place that's gone is left out until it's looked through again
        if p.at.is_empty() || !t.is_char_boundary(p.at.start) || !t.is_char_boundary(p.at.end) {
            continue;
        }
        e = e.text_decoration(rune::TextDecoration::underline(p.at.clone()).wavy().color(if p.bad { l.t.bad } else { l.t.ask }));
    }
    e
}

/// What's wrong on the caret's line, else how much there is in the file; pressed, it goes to the next.
pub fn wrong(app: &App, f: &Opened, l: &Look) -> Option<El> {
    let all = &app.lens.problems;
    if all.is_empty() || f.busy || app.panel.file.as_ref().is_none_or(|x| x.path != f.path) {
        return None;
    }
    let line = f.lines().0;
    let here = all.iter().filter(|p| p.line == line).max_by_key(|p| p.bad);
    let say = here.map_or_else(|| count(all), |p| p.say.lines().next().unwrap_or_default().to_owned());
    let bad = here.map_or_else(|| all.iter().any(|p| p.bad), |p| p.bad);
    Some(
        row()
            .key("file-wrong")
            .role("button")
            .label(format!("{say}. Go to the next"))
            .help(here.map_or_else(String::new, |p| p.say.clone()))
            .focusable(true)
            .w_full()
            .h(l.tall(32.0))
            .px(20.0)
            .gap(8.0)
            .center_y()
            .hover_fill(l.t.hov)
            .child(el().size(7.0, 7.0).radius(3.5).fill(if bad { l.t.bad } else { l.t.ask }))
            .child(text(say).font(theme::row()).color(l.t.ink).truncate().shrink())
            .child(el().grow(1.0))
            .child(
                text(if here.is_some() { format!("1 of {}", all.len()) } else { "Go to it".to_owned() })
                    .font(theme::small())
                    .color(l.t.mut_)
                    .nowrap(),
            )
            .on_press(App::next_problem),
    )
}

/// The list at the caret, over the page.
#[allow(clippy::cast_precision_loss)] // eight rows
pub fn offers(app: &App, caret: impl FnOnce() -> Option<[f32; 4]>, l: &Look) -> Option<El> {
    let x = &app.lens;
    if x.offers.is_empty() || app.panel.file.is_none() || app.card.is_some() || app.sheet.is_some() {
        return None;
    }
    // asked last: a frame that reads where something is gets laid out twice
    let [left, top, _, tall] = caret()?;
    let shown = x.offers.len().min(SHOWN);
    // the one picked stays in sight
    let from = x.at.saturating_sub(SHOWN - 1);
    let (w, h) = (380.0_f32.min(l.width - 24.0), shown as f32 * ROW_H + 10.0);
    let under = top + tall + 4.0;
    let y = if under + h > l.height - 12.0 { (top - h - 4.0).max(8.0) } else { under };
    let mut c = col()
        .key("offers")
        .role("listbox")
        .label("What fits here")
        .absolute(left.min(l.width - w - 12.0).max(12.0), y)
        .w(w)
        .padding(6.0)
        .radius(theme::round(8.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(10.0, 30.0, l.t.shade)
        .hit();
    for (i, o) in x.offers.iter().enumerate().skip(from).take(SHOWN) {
        c = c.child(
            row()
                .key(format!("fits-{i}"))
                .role("option")
                .label(o.label.clone())
                .w_full()
                .h(ROW_H)
                .px(8.0)
                .gap(12.0)
                .center_y()
                .radius(theme::round(6.0))
                .fill(if i == x.at { l.t.hov } else { rune::Color::TRANSPARENT })
                .hover_fill(l.t.hov)
                .child(text(o.label.clone()).font(theme::CODE).color(l.t.ink).truncate().max_w(w - 26.0).shrink_by(0.0))
                .child(el().grow(1.0))
                .child(text(o.detail.clone()).font(theme::small()).color(l.t.mut_).truncate().shrink().min_w(0.0))
                .on_press(move |s: &mut App| s.take_fit(i)),
        );
    }
    Some(c)
}

/// What the words found become, in the finder.
pub fn swap(app: &App, l: &Look) -> Option<El> {
    if app.lens.uses.is_some() {
        return None;
    }
    let Some(to) = &app.lens.swap else {
        return (app.pop_q.text.trim().chars().count() > 2 && !app.hits.is_empty())
            .then(|| row().w_full().child(super::desk::act("swap-on", "Replace these words", l).on_press(App::swap_words)));
    };
    let files = app.swap_files().len();
    let name = if files == 1 { "Replace in 1 file".to_owned() } else { format!("Replace in {files} files") };
    Some(
        row()
            .key("swap")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                row().grow(1.0).min_w(0.0).h(l.tall(36.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).child(
                    rune::text_input(to, theme::row())
                        .single_line()
                        .key("files-swap")
                        .label("Replace with")
                        .placeholder("Replace with", l.t.mut_)
                        .color(l.t.ink)
                        .grow(1.0)
                        .on_edit_opt(|s: &mut App| s.lens.swap.as_mut()),
                ),
            )
            .child(button("swap-go", &name, files > 0, l).on_press(App::swap_all))
            .child(icon_button("swap-off", &icons::X, "Only look", l).on_press(App::swap_words)),
    )
}
