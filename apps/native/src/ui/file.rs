//! A file of the task's folder in the panel, and the finder that opens one.

use rune::{El, col, el, row, text, text_input};
use rune_kit::CodeEditor;

use super::desk::{act, card};
use super::{Look, button, ic, icon_button, words};
use crate::files::Opened;
use crate::icons;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, f: &Opened, l: &Look) -> El {
    let (dir, name) = f.path.rsplit_once('/').unwrap_or(("", &f.path));
    let say = match (f.busy, f.changed()) {
        (true, true) => "Saving",
        (true, false) => "Opening",
        (_, true) => "Not saved",
        _ => "",
    };
    let writer = f.why.iter().rev().find(|w| w.0 <= f.lines().0).filter(|_| !f.busy);
    let head = row()
        .key("file-head")
        .w_full()
        .h(44.0)
        .pl(12.0)
        .pr(12.0)
        .gap(6.0)
        .center_y()
        .child(icon_button("file-back", &icons::BACK, "Back to the changes", l).on_press(App::close_file))
        .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink())
        .child(text(dir.to_owned()).font(theme::small()).color(l.t.mut_).truncate_head().shrink_by(4.0).min_w(0.0))
        .child(el().grow(1.0))
        .child(text(say).font(theme::small()).color(l.t.mut_).nowrap())
        // one that isn't here has nothing to save or ask about
        .children(f.bad.is_empty().then(|| act("file-ask", "Ask about it", l).on_press(App::ask_about_file)))
        .children(f.bad.is_empty().then(|| button("file-save", "Save", f.changed() && !f.busy, l).on_press(App::save_file)));
    if !f.bad.is_empty() {
        return col().grow(1.0).min_h(0.0).w_full().child(head).child(col().px(20.0).py(12.0).child(words(
            "bad",
            f.bad.clone(),
            theme::row(),
            l.t.mut_,
        )));
    }
    let foot = writer.map(|(_, task, title)| {
        let (a, b) = (task.clone(), title.clone());
        row()
            .key("file-why")
            .role("button")
            .label(format!("Written in {title}"))
            .focusable(true)
            .w_full()
            .h(l.tall(32.0))
            .px(20.0)
            .gap(6.0)
            .center_y()
            .hover_fill(l.t.hov)
            .child(text("This line came from").font(theme::small()).color(l.t.mut_).nowrap())
            .child(text(title.clone()).font(theme::small_b()).color(l.t.ink).truncate())
            .on_press(move |s: &mut App| s.open_writer(&a, &b))
    });
    let here = app.is_here(app.draft_key());
    let edit = super::lens::marked(CodeEditor::new(&f.text), app, f, l)
        .key("editor")
        .label(f.path.clone())
        .language_opt(rune_kit::syntax::lang_for_path(&f.path).map(str::to_owned))
        .style(theme::CODE)
        .wrap(false)
        .plain()
        .internal_scroll(true)
        .highlight_active_line(true)
        .on_edit_opt(|s: &mut App| s.panel.file.as_mut().map(|f| &mut f.text))
        .on_key(|s: &mut App, e, tx| s.editor_key(e, tx))
        .on_change(|s: &mut App, _| s.file_typed())
        .field_menu(
            move |_: &mut App, _, m| {
                let m = if here { m.separator().item(rune::PopupItem::new("editor", "Open in your editor")) } else { m };
                m.separator()
                    .item(rune::PopupItem::new("go", "Go to where it's declared"))
                    .item(rune::PopupItem::new("uses", "Where it's used"))
                    .item(rune::PopupItem::new("rename", "Rename it\u{2026}"))
                    .item(rune::PopupItem::new("what", "What is it?"))
                    .item(rune::PopupItem::new("ask", "Ask about these lines"))
            },
            |s: &mut App, id, at, tx| match id {
                "go" => s.go_to_name(at.hit_offset().unwrap_or(at.caret())),
                "uses" => s.uses_of(at.hit_offset().unwrap_or(at.caret())),
                "rename" => s.rename_name(at.hit_offset().unwrap_or(at.caret()), tx),
                "what" => s.what_is(at.hit_offset().unwrap_or(at.caret())),
                "ask" => s.ask_about_file(tx),
                "editor" => s.edit_file_out(at.hit_offset().unwrap_or(at.caret()), tx),
                _ => {}
            },
        )
        .build(&crate::kit(&l.t));
    col()
        .key("file")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(head)
        .child(
            // the editor is as tall as its lines: this is what scrolls, and follows the caret
            col().key("file-in").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(edit.w_full()),
        )
        .children(super::lens::wrong(app, f, l))
        .children(foot)
}

#[allow(clippy::cast_precision_loss)] // a few hundred rows
/// The finder: a name or a few words, and what has them.
pub fn finder(app: &App, l: &Look) -> El {
    let q = &app.pop_q;
    let hits = app.found_files();
    let mut c = col().key("files-found").w_full();
    let uses = app.lens.uses.as_ref();
    if hits.is_empty() {
        let known = app.names.get(app.draft_key()).is_some_and(|n| !n.is_empty());
        let say = if app.lens.swap.is_some() {
            "Nothing has just these words"
        } else if !known && uses.is_none() {
            "Reading its files"
        } else if q.text.trim().is_empty() {
            "This folder has no files yet"
        } else {
            "Nothing by that name"
        };
        c = c.child(text(say).font(theme::row()).color(l.t.mut_).px(12.0).py(8.0));
    }
    for (i, (path, line, say)) in hits.iter().enumerate() {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let name = if *line > 0 { format!("{name}:{line}") } else { name.to_owned() };
        let also = if say.is_empty() { text(dir.to_owned()).truncate_head() } else { text(say.trim().to_owned()).truncate() };
        c = c.child(
            row()
                .key(format!("hit-{i}"))
                .role("option")
                .label(path.clone())
                .w_full()
                .h(l.tall(32.0))
                .shrink_by(0.0)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .fill(if i == app.hit { l.t.up } else { rune::Color::TRANSPARENT })
                .my(1.0)
                .hover_fill(l.t.hov)
                .child(text(name).font(theme::row()).color(l.t.ink).nowrap())
                .child(also.font(theme::small()).color(l.t.mut_).grow(1.0).min_w(0.0))
                .on_press(move |s: &mut App| s.pick_hit(i)),
        );
    }
    let find = row()
        .w_full()
        .h(l.tall(36.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .child(ic(&icons::SEARCH, 16.0, l.t.mut_))
        .child(
            text_input(q, theme::row())
                .single_line()
                .key("files-q")
                .label("Find a file")
                .placeholder(if uses.is_some() { "Narrow it down" } else { "A file's name, or words in it" }, l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .on_edit(|s: &mut App| &mut s.pop_q)
                .on_input_change(|s: &mut App, _: &mut rune::Tx| s.files_typed()),
        );
    // as you type it keeps its height; the uses of a name are all there from the start
    let mut tall = (l.height - 280.0).clamp(160.0, 440.0);
    if uses.is_some() {
        tall = tall.min(app.hits.len() as f32 * 34.0);
    }
    let list = col().key("files-list").w_full().h(tall).scroll(rune::ScrollSpec::default()).child(c);
    let title = uses.map_or_else(|| "Open a file".to_owned(), |x| format!("Where {x} is used"));
    let inner = col().w_full().gap(8.0).child(find).children(super::lens::swap(app, l)).child(list);
    card(&title, 580.0, inner, |s| s.card = None, l)
}
