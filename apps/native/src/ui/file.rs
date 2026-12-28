//! A file of the task's folder in the panel, and the finder that opens one.

use rune::{El, col, el, row, text, text_input};
use rune_kit::CodeEditor;

use super::desk::{act, card};
use super::{Look, button, ic};
use crate::files::{Hit, Opened, Shows, editor_in};
use crate::icons;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, id: &str, f: &Opened, second: bool, w: f32, l: &Look) -> El {
    let shows = app.shown_as(f);
    let head = head(app, f, shows, second, l);
    match shows {
        Shows::Diff if app.panel.files.is_none() => {
            let say = text("Reading its changes").font(theme::row()).color(l.t.mut_);
            return col().grow(1.0).min_h(0.0).w_full().child(head).child(col().px(20.0).py(12.0).child(say));
        }
        Shows::Diff => return col().grow(1.0).min_h(0.0).w_full().child(head).child(super::review::file(app, id, &f.path, w, l)),
        Shows::Read if f.bad.is_empty() || f.said.is_some() => {
            return col().grow(1.0).min_h(0.0).w_full().child(head).child(read(f, second, l));
        }
        _ => {}
    }
    if !f.bad.is_empty() {
        return col().grow(1.0).min_h(0.0).w_full().child(head).child(col().px(20.0).py(12.0).child(super::warned(
            "bad",
            f.bad.clone(),
            l,
        )));
    }
    let here = app.is_here(app.draft_key());
    let edit = super::lens::marked(CodeEditor::new(&f.text), app, f, l)
        .key(editor_in(second))
        .label(f.path.clone())
        .language_opt(rune_kit::syntax::lang_for_path(&f.path).map(str::to_owned))
        .style(theme::CODE)
        .wrap(false)
        .plain()
        .internal_scroll(true)
        .highlight_active_line(true)
        .on_edit_opt(move |s: &mut App| s.typed_in(second))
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
            move |s: &mut App, id, at, tx| {
                s.face(second);
                match id {
                    "go" => s.go_to_name(at.hit_offset().unwrap_or(at.caret())),
                    "uses" => s.uses_of(at.hit_offset().unwrap_or(at.caret())),
                    "rename" => s.rename_name(at.hit_offset().unwrap_or(at.caret()), tx),
                    "what" => s.what_is(at.hit_offset().unwrap_or(at.caret())),
                    "ask" => s.ask_about_file(tx),
                    "editor" => s.edit_file_out(at.hit_offset().unwrap_or(at.caret()), tx),
                    _ => {}
                }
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
            col()
                .key(if second { "file-in-2" } else { "file-in" })
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(rune::ScrollSpec::default())
                .child(edit.w_full()),
        )
        .children(super::lens::wrong(app, f, l))
        .children(writer(f, l))
}

/// Where it is, what can be done with it, and how it's shown.
fn head(app: &App, f: &Opened, shows: Shows, second: bool, l: &Look) -> El {
    let say = match (f.busy, f.changed()) {
        (true, true) => "Saving",
        (true, false) => "Opening",
        (_, true) => "Not saved",
        _ => "",
    };
    row()
        .key("file-head")
        .w_full()
        .h(44.0)
        .pl(20.0)
        .pr(12.0)
        .gap(6.0)
        .center_y()
        .child(text(f.path.clone()).font(theme::small()).color(l.t.mut_).truncate_head().shrink().min_w(0.0))
        .child(el().grow(1.0))
        .child(text(say).font(theme::small()).color(l.t.mut_).nowrap())
        // one that isn't here has nothing to save or ask about; a changed line is asked about where it is
        .children((f.bad.is_empty() && shows != Shows::Diff).then(|| {
            act("file-ask", "Ask about it", l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.face(second);
                s.ask_about_file(tx);
            })
        }))
        .children((f.bad.is_empty() && shows == Shows::Words || f.changed()).then(|| {
            button("file-save", "Save", f.changed() && !f.busy, l).on_press(move |s: &mut App| {
                s.face(second);
                s.save_file();
            })
        }))
        .children(ways(app, f, shows, l))
}

/// The ways it can be shown, when there's more than one.
fn ways(app: &App, f: &Opened, shows: Shows, l: &Look) -> Option<El> {
    let id_of = |x: Shows| match x {
        Shows::Read => "read",
        Shows::Words => "file",
        Shows::Diff => "diff",
    };
    let all = app.ways_of(f);
    let list: Vec<(String, String)> = all.iter().map(|x| (id_of(*x).to_owned(), crate::settings::capital(id_of(*x)))).collect();
    let path = f.path.clone();
    (all.len() > 1).then(|| {
        super::settings::segments("file-as", &list, id_of(shows), l, move |s: &mut App, v: &str| {
            let to = match v {
                "read" => Shows::Read,
                "diff" => Shows::Diff,
                _ => Shows::Words,
            };
            s.show_as(&path, to);
        })
    })
}

/// A document as it reads. Until the file's here, and once it's gone, the words are the answer's.
fn read(f: &Opened, second: bool, l: &Look) -> El {
    let said = f.said.as_ref().filter(|_| f.busy && f.text.text.is_empty() || !f.bad.is_empty());
    let words = said.map_or(&f.text.text, |d| &d.text);
    let md = super::blocks::md(if second { "file-md-2" } else { "file-md" }, words, l);
    let mut body = col().w_full().selection_group(true);
    if let Some((turn, name)) = f.said.as_ref().map(|d| (d.turn.clone(), d.name.clone())) {
        body = body
            .on_pointer_move_local(|s: &mut App, p: rune::PointerEvent, tx: &mut rune::Tx| {
                s.at.set([p.window_x, p.window_y]);
                tx.live_only();
            })
            .on_selection_change(move |s: &mut App, x: &rune::SelectionChange, tx: &mut rune::Tx| s.picking(&turn, &name, x, tx));
    }
    let gone = (!f.bad.is_empty())
        .then(|| text("The file isn't there any more. This is how the answer had it.").font(theme::small()).color(l.t.mut_).mb(12.0));
    let page = col().w_full().px(20.0).pt(4.0).pb(24.0).children(gone).child(body.child(md));
    col()
        .key(if second { "file-read-2" } else { "file-read" })
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(rune::ScrollSpec::default())
        .child(page)
}

/// Which task wrote the line you're on.
fn writer(f: &Opened, l: &Look) -> Option<El> {
    let of = f.why.iter().rev().find(|w| w.0 <= f.lines().0).filter(|_| !f.busy);
    of.map(|(_, task, title)| {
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
    })
}

#[allow(clippy::cast_precision_loss)] // a few hundred rows
/// The finder: a name or a few words, and what has them.
pub fn finder(app: &App, l: &Look) -> El {
    let q = &app.pop_q;
    let hits = app.hits();
    let mut c = col().key("files-found").w_full();
    let uses = app.lens.uses.as_ref();
    let adding = app.panel.adding;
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
    for (i, hit) in hits.iter().enumerate() {
        let (path, line, say) = match hit {
            Hit::At(path, line, say) => (path, line, say),
            Hit::Thing(what, name) => {
                c = c.child(hit_row(app, i, name, l).child(ic(thing_icon(what), 16.0, l.t.mut_)).child(name_of((*name).to_owned(), l)));
                continue;
            }
        };
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let name = if *line > 0 { format!("{name}:{line}") } else { name.to_owned() };
        let also = if say.is_empty() { text(dir.to_owned()).truncate_head() } else { text(say.trim().to_owned()).truncate() };
        c = c.child(
            hit_row(app, i, path, l)
                .children(adding.then(|| ic(&icons::FILE, 16.0, l.t.mut_)))
                .child(name_of(name, l))
                .child(also.font(theme::small()).color(l.t.mut_).grow(1.0).min_w(0.0)),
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
                .placeholder(
                    match () {
                        () if adding => "A file, or something to open",
                        () if uses.is_some() => "Narrow it down",
                        () => "A file's name, or words in it",
                    },
                    l.t.mut_,
                )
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
    if adding && q.text.trim().is_empty() {
        tall = tall.min(hits.len() as f32 * (l.tall(32.0) + 2.0));
    }
    let list = col().key("files-list").w_full().h(tall).scroll(rune::ScrollSpec::default()).child(c);
    let title = uses.map_or_else(|| "Open a file".to_owned(), |x| format!("Where {x} is used"));
    let inner = col().w_full().gap(8.0).child(find).children(super::lens::swap(app, l)).child(list);
    if adding {
        return added(app, inner, l);
    }
    card(&title, 580.0, inner, |s| s.card = None, l)
}

fn hit_row(app: &App, i: usize, label: &str, l: &Look) -> El {
    row()
        .key(format!("hit-{i}"))
        .role("option")
        .label(label.to_owned())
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
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.pick_hit(i, tx))
}

fn name_of(name: String, l: &Look) -> El {
    text(name).font(theme::row()).color(l.t.ink).nowrap()
}

fn thing_icon(what: &str) -> &'static rune::Icon {
    match what {
        "files" => &icons::FOLDER,
        "shell" => &icons::SHELL,
        "preview" => &icons::GLOBE,
        "side" => &icons::ANSWER,
        "notes" => &icons::LINES,
        _ => &icons::GAUGE,
    }
}

/// The +'s own list, under the tabs of the half it was pressed in.
fn added(app: &App, inner: El, l: &Look) -> El {
    let (right, top) = super::panel::plus_at(app, l);
    super::holds(el().key("card-over")).absolute(0.0, 0.0).w_full().h_full().child(super::scrim(|s| s.card = None)).child(
        el().key("card")
            .role("dialog")
            .label("Add a tab")
            .absolute(l.width - right - ADD_W, top)
            .w(ADD_W)
            .px(8.0)
            .py(8.0)
            .radius(theme::round(12.0))
            .fill(l.t.bg)
            .border(1.0, l.t.line)
            .shadow(8.0, 32.0, l.t.shade)
            .hit()
            .child(inner),
    )
}

const ADD_W: f32 = 340.0;
