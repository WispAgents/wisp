//! The small questions over a page: a new name, a last word before something goes for good, and the keys there are.

use rune::{El, col, el, row, text, text_input};
use wisp_view::model::s;

use super::{Look, button, words};
use crate::menus::Ask;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, ask: &Ask, l: &Look) -> El {
    let title = |id: &str| app.task(id).map_or_else(String::new, |t| s(t, "title").to_owned());
    let c = match ask {
        Ask::Rename(_, e) => card("Rename", 420.0, l)
            .child(
                el().w_full().px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).child(
                    text_input(e, theme::body())
                        .single_line()
                        .select_all_on_focus(true)
                        .key("ask-name")
                        .label("The task's name")
                        .color(l.t.ink)
                        .w_full()
                        .on_edit_opt(|s: &mut App| if let Some(Ask::Rename(_, e)) = &mut s.ask { Some(e) } else { None })
                        .on_submit(|s: &mut App, _: &mut rune::Tx| s.asked_yes()),
                ),
            )
            .child(answers("Rename", false, l)),
        Ask::Delete(id) => card(&format!("Delete “{}”?", title(id)), 420.0, l)
            .child(words(
                "why",
                "Its conversation and its worktree go for good. To only put it out of sight, settle it.",
                theme::row(),
                l.t.mut_,
            ))
            .child(answers("Delete", true, l)),
        Ask::Restore(..) => card("Undo its changes?", 420.0, l)
            .child(words(
                "why",
                "The task's folder goes back to how it was before this message: every change made in it since goes.",
                theme::row(),
                l.t.mut_,
            ))
            .child(answers("Undo them", true, l)),
        Ask::Rewind(w) => super::rewind::ask(card("Edit from here?", 460.0, l), w, l),
        Ask::Remove(id) => {
            let name = app.member(id).map_or_else(String::new, |m| s(m, "name").to_owned());
            card(&format!("Remove {name} from the crew?"), 420.0, l)
                .child(words("why", "Their brief, hours and memory go for good. The tasks they did stay.", theme::row(), l.t.mut_))
                .child(answers("Remove", true, l))
        }
        Ask::Keys => keys(app, l),
    };
    super::holds(el().key("ask-over"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .child(
            el().key("ask-veil")
                .label("Close")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(rune::Color::BLACK.alpha(0.3))
                .cursor(rune::Cursor::Default)
                .on_press(|s: &mut App| s.ask = None),
        )
        .child(c.max_w(l.width - 32.0))
}

fn card(title: &str, w: f32, l: &Look) -> El {
    col()
        .key("ask")
        .role("dialog")
        .label(title.to_owned())
        .w(w)
        .padding(24.0)
        .gap(12.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(16.0, 60.0, l.t.shade)
        // a press on the card isn't one on what's under it
        .hit()
        .child(text(title.to_owned()).font(theme::head()).color(l.t.ink).wrap().w_full())
}

pub(super) fn answers(yes: &str, gone: bool, l: &Look) -> El {
    let go = if gone {
        super::pressable("ask-yes", yes, true, l).fill(l.t.bad).child(text(yes.to_owned()).font(theme::row_b()).color(l.t.bg))
    } else {
        button("ask-yes", yes, true, l)
    };
    row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(button("ask-no", "Cancel", false, l).on_press(|s: &mut App| s.ask = None))
        .child(go.on_press(|s: &mut App| s.asked_yes()))
}

/// Every key and what it does, in two columns.
fn keys(app: &App, l: &Look) -> El {
    use crate::keys::{FIXED, KNOWN, key_of, shown};
    let line = |what: &str, key: &str| {
        row()
            .key(what.to_owned())
            .w_full()
            .h(28.0)
            .gap(8.0)
            .center_y()
            .child(text(what.to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
            .child(text(key.to_owned()).font(theme::row()).color(l.t.mut_).nowrap())
    };
    let part = |name: &str, rows: Vec<El>| {
        col()
            .key(name.to_owned())
            .w(if l.phone { l.width - 76.0 } else { 270.0 })
            .child(text(name.to_owned()).font(theme::small_b()).color(l.t.mut_).mb(4.0))
            .children(rows)
    };
    let of =
        |task: bool| -> Vec<El> { KNOWN.iter().filter(|k| k.task == task).map(|k| line(k.name, &shown(key_of(&app.keys, k)))).collect() };
    // the two sides are about as long
    let (fixed, writes) = FIXED.split_at(FIXED.len() - 7);
    let (anywhere, open) = (part("Anywhere", of(false)), part("With a task open", of(true)));
    let theirs: Vec<El> = app.acts().iter().filter(|a| !a.key.is_empty()).map(|a| line(&a.title, &shown(&a.key))).collect();
    let open = if theirs.is_empty() { open } else { col().gap(16.0).child(open).child(part("From your plugins", theirs)) };
    let always = part("Always the same", fixed.iter().map(|(a, b)| line(a, b)).collect());
    let writing = part("While you write", writes.iter().map(|(a, b)| line(a, b)).collect());
    // in a wide window nothing is under the edge
    let three = l.width >= 1000.0;
    let sides = if three {
        vec![col().child(anywhere), col().child(open), col().gap(16.0).child(always).child(writing)]
    } else {
        vec![col().gap(16.0).child(anywhere).child(always), col().gap(16.0).child(open).child(writing)]
    };
    card("Keys", if three { 910.0 } else { 620.0 }, l)
        .child(
            row()
                .key("keys")
                .w_full()
                .max_h(l.height - 190.0)
                .flex_wrap()
                .items_start()
                .gap(24.0)
                .scroll(rune::ScrollSpec::default())
                .scroll_edge_fade(24.0)
                .children(sides),
        )
        .child(row().w_full().child(super::desk::act("change", "Change them", l).ml(-8.0).on_press(|s: &mut App| {
            s.go(crate::state::Page::Settings(crate::settings::Part::Keys));
        })))
}
