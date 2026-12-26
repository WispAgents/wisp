//! Settings, Setup file: everything set up here as one file, and what a file would change here.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::{card, part, quiet};
use super::leaves::tick;
use super::{Look, button, ic, words, wrong};
use crate::icons;
use crate::setup::{Planned, called, changes, key};
use crate::state::App;
use crate::theme;

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let mut rows = Vec::new();
    let kinds = app.setup_kinds();
    if let Some((key, say)) = ["setup", "setup-kinds"].iter().find_map(|k| Some((*k, app.unread(k)?))) {
        rows.push(super::desk::unread(app, key, &say, l));
    } else if kinds.is_empty() {
        rows.push(quiet("Nothing is set up yet.", l));
    }
    let picked = kinds.iter().filter(|k| !app.setup.out.contains(&k.0)).count();
    for (kind, n) in kinds {
        let on = !app.setup.out.contains(&kind);
        rows.push(
            row()
                .key(format!("has-{kind}"))
                .role("checkbox")
                .checked(on)
                .label(format!("{}, {n}", called(&kind).1))
                .focusable(true)
                .w_full()
                .h(l.tall(32.0))
                .gap(12.0)
                .center_y()
                .child(tick(on, l))
                .child(text(called(&kind).1.to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).truncate())
                .child(text(n.to_string()).font(theme::small()).color(l.t.mut_))
                .on_press(move |s: &mut App| {
                    if !s.setup.out.remove(&kind) {
                        s.setup.out.insert(kind.clone());
                    }
                }),
        );
    }
    let mut acts = Vec::new();
    if picked > 0 {
        acts.push(button("setup-copy", "Copy", false, l).on_press(|s: &mut App| s.share_setup(false)));
        acts.push(button("setup-save", "Save", false, l).on_press(|s: &mut App| s.share_setup(true)));
    }
    let bring = row()
        .w_full()
        .gap(8.0)
        .mt(8.0)
        .child(button("setup-open", "Open a file", false, l).on_press(|_: &mut App, tx: &mut rune::Tx| App::open_setup(tx)))
        .child(button("setup-paste", "Paste one", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.paste_setup(tx)));
    vec![
        part("Yours", acts, rows, l),
        words("setup-note", "The file never holds a password or a key, only its name.", theme::small(), l.t.mut_).mt(8.0),
        part("Use someone else's", Vec::new(), vec![quiet("You see what it would change before anything does.", l), bring], l),
    ]
}

pub fn plan(app: &App, l: &Look) -> El {
    let Some(p) = &app.setup.plan else { return el() };
    let mut c = col().w_full().gap(16.0);
    if p.ops.is_empty() {
        c = c.child(words("same", "You already have everything in it.", theme::row(), l.t.mut_));
    }
    let say = |id: &str, title: &str, list: &[String], bad: bool| {
        (!list.is_empty()).then(|| {
            col()
                .key(id.to_owned())
                .w_full()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .children(bad.then(|| ic(&icons::ALERT, 16.0, l.t.bad)))
                        .child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).wrap().grow(1.0).min_w(0.0)),
                )
                .children(
                    list.iter()
                        .enumerate()
                        .map(|(i, x)| words("w", crate::settings::capital(x), theme::small(), l.t.mut_).key(format!("{id}-{i}")))
                        .collect::<Vec<_>>(),
                )
        })
    };
    c = c.children(say("wrong", "This file has mistakes, so it can't be used", &p.problems, true));
    for (op, title) in [("create", "Adds"), ("update", "Changes"), ("delete", "Removes")] {
        let list: Vec<El> = p.ops.iter().filter(|o| s(o, "op") == op).map(|o| one(p, o, l)).collect();
        if !list.is_empty() {
            c = c.child(col().w_full().child(text(title).font(theme::small_b()).color(l.t.mut_).mb(4.0)).children(list));
        }
    }
    c = c.children(say("power", "This lets something act that couldn't before", &p.power, false)).children(say(
        "secrets",
        "It needs secrets you don't have here yet",
        &p.secrets,
        false,
    ));
    if !p.bad.is_empty() {
        c = c.child(wrong("bad", p.bad.clone(), l));
    }
    let n = p.count();
    let ready = n > 0 && p.problems.is_empty() && !p.busy;
    let say = if n == 1 { "Use it".to_owned() } else { format!("Use these {n}") };
    let mut foot = row().w_full().gap(8.0).center_y().child(el().grow(1.0));
    if p.busy {
        foot = foot.child(text("Setting it up").font(theme::row()).color(l.t.mut_));
    }
    foot = foot.child(button("plan-no", "Close", false, l).on_press(|s: &mut App| (s.card, s.setup.plan) = (None, None)));
    if n > 0 && p.problems.is_empty() {
        let go = button("plan-go", &say, true, l);
        foot = foot.child(if ready { go.on_press(App::use_setup) } else { go.opacity(0.5) });
    }
    card("What it changes", 540.0, c.child(foot), |s: &mut App| (s.card, s.setup.plan) = (None, None), l)
}

fn one(p: &Planned, o: &Value, l: &Look) -> El {
    let k = key(o);
    let on = !p.off.contains(&k);
    let name = match s(o, "kind") {
        "setting" => crate::settings::title_of(s(o, "name")),
        _ => s(o, "name").to_owned(),
    };
    let mut said = col().grow(1.0).min_w(0.0).child(
        row()
            .gap(8.0)
            .child(text(name).font(theme::row()).color(l.t.ink).truncate())
            .child(text(called(s(o, "kind")).0.to_owned()).font(theme::row()).color(l.t.mut_).nowrap()),
    );
    for (i, x) in changes(o).into_iter().take(6).enumerate() {
        said = said.child(words("c", crate::settings::capital(&x), theme::small(), l.t.mut_).key(format!("c{i}")));
    }
    let of = k.clone();
    row()
        .key(format!("op-{k}"))
        .role("checkbox")
        .checked(on)
        .label(s(o, "name").to_owned())
        .focusable(true)
        .w_full()
        .py(6.0)
        .gap(12.0)
        .items_start()
        .child(el().pt(2.0).child(tick(on, l)))
        .child(said)
        .on_press(move |s: &mut App| {
            if let Some(p) = &mut s.setup.plan
                && !p.off.remove(&of)
            {
                p.off.insert(of.clone());
            }
        })
}
