//! The Files tab: the task's folder, a line for each folder and file, with what the task changed.

use std::borrow::Cow;

use rune::{El, col, el, row, text};

use super::{Look, ic};
use crate::icons;
use crate::state::App;
use crate::theme;

const ROW_H: f32 = 28.0;

pub fn view(app: &App, l: &Look) -> El {
    let look = *l;
    let tall = l.tall(ROW_H);
    let find = row()
        .key("tree-find")
        .role("button")
        .label("Find a file")
        .focusable(true)
        .h(l.tall(32.0))
        .mx(12.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .hover_fill(l.t.hov)
        .child(ic(&icons::SEARCH, 16.0, l.t.mut_))
        .child(text("A file's name, or words in it").font(theme::row()).color(l.t.mut_).truncate())
        .on_press(|s: &mut App, tx: &mut rune::Tx| s.find_file(tx));
    let page = col().key("tree-page").grow(1.0).min_h(0.0).w_full().gap(8.0).child(find);
    if app.panel.tree.rows.is_empty() {
        let read = app.names.contains_key(app.draft_key());
        let say = if read { "This folder has no files yet" } else { "Reading its files" };
        return page.child(text(say).font(theme::row()).color(l.t.mut_).px(20.0).py(8.0));
    }
    page.child(col().key("tree").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(
        col().w_full().px(12.0).pb(16.0).growth(rune::GrowthSpec::default()).virtual_rows(
            app.panel.tree.rows.len(),
            tall,
            key,
            move |s: &App, i| one(s, i, &look),
        ),
    ))
}

fn key(s: &App, i: usize) -> Cow<'_, str> {
    s.panel.tree.rows.get(i).map_or(Cow::Borrowed(""), |x| Cow::Borrowed(x.path.as_str()))
}

#[allow(clippy::cast_precision_loss)] // a few folders deep
fn one(app: &App, i: usize, l: &Look) -> El {
    let Some(x) = app.panel.tree.rows.get(i) else { return el() };
    let name = x.path.rsplit('/').next().unwrap_or(&x.path).to_owned();
    let on = x.folder.is_none() && app.file_in(false).into_iter().chain(app.file_in(true)).any(|f| f.path == x.path);
    let mark = match x.folder {
        Some(open) => ic(&icons::CHEV, 16.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }),
        None => ic(&icons::FILE, 16.0, l.t.mut_),
    };
    // its agent is in it now: the live line may say the name alone
    let live = x.folder.is_none()
        && app.being_written().is_some_and(|w| x.path == w || x.path.ends_with(&format!("/{w}")) || w.ends_with(&format!("/{}", x.path)));
    let label = match x.folder {
        Some(true) => format!("{name}, a folder, open"),
        Some(false) => format!("{name}, a folder"),
        None => x.path.clone(),
    };
    let mut r = row()
        .key(format!("leaf-{}", x.path))
        .role("treeitem")
        .label(label)
        .focusable(true)
        .w_full()
        .h(l.tall(ROW_H))
        .pl(8.0 + x.deep as f32 * 16.0)
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(if on { l.t.up } else { rune::Color::TRANSPARENT })
        .hover_fill(l.t.hov)
        .child(mark)
        .child(text(name).font(theme::row()).color(l.t.ink).truncate().shrink())
        .children(live.then(|| el().size(6.0, 6.0).radius(3.0).shrink_by(0.0).fill(l.t.run)))
        .child(el().grow(1.0));
    if let Some((add, del, new)) = x.changed {
        r = r.child(if new { text("new").font(theme::small()).color(l.t.mut_).nowrap() } else { super::counts(add, del, l) });
    }
    let path = x.path.clone();
    if x.folder.is_some() {
        return r.on_press(move |s: &mut App| s.fold_dir(&path));
    }
    let of = path.clone();
    r.on_press(move |s: &mut App| s.edit_file(&path, 0))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.file_menu(&of, at, tx))
}
