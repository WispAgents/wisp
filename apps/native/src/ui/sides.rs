//! What each run of a job changed, file by file: the same file opens in every run's column, so they read across.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::review::{code, diff_row};
use super::{Look, ic, words};
use crate::icons;
use crate::panel::File;
use crate::state::App;
use crate::theme;

/// A file longer than this is read in its own task.
const MOST: usize = 600;

/// The files any of them changed, by name.
fn all(of: &[Option<&Vec<File>>]) -> Vec<String> {
    let mut out: Vec<String> = of.iter().flatten().flat_map(|l| l.iter().map(|f| f.d.path.clone())).collect();
    out.sort();
    out.dedup();
    out
}

/// Whether every run left the file the same.
fn same(of: &[Option<&File>]) -> bool {
    let rows = |f: &File| f.d.rows.iter().map(|r| (r.op, r.text().to_owned())).collect::<Vec<_>>();
    let mut each = of.iter().map(|f| f.map(rows));
    let first = each.next().flatten();
    first.is_some() && each.all(|x| x == first)
}

pub fn view(app: &App, runs: &[&Value], stacked: bool, l: &Look) -> Option<El> {
    if runs.len() < 2 {
        return None;
    }
    let got: Vec<_> = runs.iter().map(|t| app.past.changed.get(s(t, "id"))).collect();
    let lists: Vec<Option<&Vec<File>>> = got.iter().map(|x| x.and_then(|x| x.as_ref().ok())).collect();
    let mut c = col().key("sides").w_full().mt(40.0).child(text("What they changed").font(theme::head()).color(l.t.ink).mb(6.0));
    for (i, x) in got.iter().enumerate() {
        if let Some(Err(why)) = x {
            c = c.child(words("why", format!("{}: {why}.", crate::versus::letter(i)), theme::row(), l.t.mut_).py(4.0));
        }
    }
    let paths = all(&lists);
    if paths.is_empty() {
        let say = if got.iter().any(Option::is_none) { "Reading them" } else { "No file, in any of them." };
        return Some(if got.iter().any(|x| matches!(x, Some(Err(_)))) {
            c
        } else {
            c.child(words("no", say, theme::row(), l.t.mut_).py(4.0))
        });
    }
    Some(c.children(paths.into_iter().map(|p| file(app, &p, &lists, stacked, l))))
}

fn file(app: &App, path: &str, lists: &[Option<&Vec<File>>], stacked: bool, l: &Look) -> El {
    let of: Vec<Option<&File>> = lists.iter().map(|x| x.and_then(|x| x.iter().find(|f| f.d.path == path))).collect();
    let open = app.opened.contains(&(format!("side:{path}"), 0));
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let alike = same(&of);
    let mut head = row()
        .key("head")
        .role("button")
        .label(aloud(path, name, &of, alike))
        .expanded(open)
        .focusable(true)
        .min_h(if l.finger { 44.0 } else { 32.0 })
        .px(12.0)
        .mx(-12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
        .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).shrink().min_w(0.0).truncate())
        .child(text(dir.to_owned()).font(theme::small()).color(l.t.mut_).grow(1.0).min_w(0.0).truncate());
    if alike {
        head = head.child(text("The same in each").font(theme::small()).color(l.t.mut_).nowrap());
    } else {
        head = head.children(of.iter().enumerate().map(|(i, f)| {
            let mark = row().key(format!("n{i}")).gap(6.0).ml(8.0).center_y().shrink_by(0.0);
            let mark = mark.child(text(crate::versus::letter(i).to_string()).font(theme::small_b()).color(l.t.mut_));
            match f {
                Some(f) => mark
                    .children((f.d.add > 0).then(|| text(format!("+{}", f.d.add)).font(theme::small()).color(l.t.fin)))
                    .children((f.d.del > 0).then(|| text(format!("\u{2212}{}", f.d.del)).font(theme::small()).color(l.t.bad))),
                None => mark.child(text("left it").font(theme::small()).color(l.t.mut_)),
            }
        }));
    }
    let p = path.to_owned();
    let mut c = col().key(format!("side-{path}")).w_full().child(head.on_press(move |s: &mut App| s.open_side(&p)));
    if open {
        // one of them is enough when they're all the same
        let shown: Vec<Option<&File>> = if alike { vec![of[0]] } else { of };
        let one = |(i, f): (usize, Option<&File>)| {
            let lines = col().key(format!("col{i}")).grow(1.0).flex_basis(0.0).min_w(0.0).py(6.0).radius(theme::round(8.0)).fill(l.t.up);
            lines.children(f.map_or_else(|| vec![says("It left this file as it was", l)], |f| rows(f, l)))
        };
        let cols = shown.into_iter().enumerate().map(one);
        c = c.child(if stacked { col().gap(8.0) } else { row().gap(12.0).items_start() }.w_full().mt(4.0).mb(12.0).children(cols));
    }
    c
}

/// The line read aloud: the file, then what each of them did to it.
fn aloud(path: &str, name: &str, of: &[Option<&File>], alike: bool) -> String {
    if alike {
        return format!("{name}, {path}. The same in each");
    }
    let each = of.iter().enumerate().map(|(i, f)| {
        let who = crate::versus::letter(i);
        match f {
            Some(f) => {
                let some = |mark: &str, n: String| if n == "0" { String::new() } else { format!(" {mark}{n}") };
                format!("{who}{}{}", some("+", f.d.add.to_string()), some("\u{2212}", f.d.del.to_string()))
            }
            None => format!("{who} left it"),
        }
    });
    format!("{name}, {path}. {}", each.collect::<Vec<_>>().join(", "))
}

fn rows(f: &File, l: &Look) -> Vec<El> {
    if f.d.held {
        return vec![says("Reading it", l)];
    }
    if f.d.rows.is_empty() {
        return vec![says(if f.d.binary { "Not text, so there's nothing to show" } else { "Renamed or emptied, no lines to show" }, l)];
    }
    let mut out: Vec<El> =
        f.d.rows
            .iter()
            .take(MOST)
            .enumerate()
            .map(|(i, r)| {
                if let Some(n) = r.count {
                    return says(&format!("{n} lines the same"), l).key(format!("r{i}"));
                }
                let at = if r.op == '-' { r.a } else { r.b };
                diff_row(r.op, at, code(&f.d.path, &r.text().replace('\t', "    "), l), l).key(format!("r{i}"))
            })
            .collect();
    let left = f.d.rows.len().saturating_sub(MOST);
    if left > 0 {
        out.push(says(&format!("{left} more lines, in its task"), l));
    }
    out
}

fn says(what: &str, l: &Look) -> El {
    el().w_full().px(12.0).py(4.0).child(text(what.to_owned()).font(theme::small()).color(l.t.mut_))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{all, same};

    #[test]
    fn a_file_every_run_left_alike_is_said_once() {
        let of = |files: serde_json::Value| crate::panel::diffs(&json!({ "body": { "files": files } }));
        let file = |path: &str, words: &str| json!({ "path": path, "status": "A", "add": 1, "del": 0, "binary": false, "more": 0, "rows": [{ "op": "+", "text": words, "b": 1 }] });
        let (a, b) = (of(json!([file("x", "1"), file("y", "1")])), of(json!([file("x", "1"), file("y", "2"), file("z", "3")])));
        assert_eq!(all(&[Some(&a), Some(&b), None]), ["x", "y", "z"]);
        assert!(same(&[a.first(), b.first()]));
        assert!(!same(&[a.get(1), b.get(1)]));
        assert!(!same(&[a.get(2), b.get(2)]) && !same(&[b.get(2), a.get(2)]));
    }
}
