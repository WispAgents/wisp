//! Settings, Memory: what wisp learned from your tasks. Yours to change: every agent reads it before it starts.

use rune::{El, col, el, row, text, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, part, quiet};
use super::{Look, button, ic, icon_button};
use crate::icons;
use crate::state::App;
use crate::theme;

/// The scope its words are for, and the kind of list.
type List = (String, &'static str);

const KINDS: [(&str, &str, &str); 2] = [
    ("preferences", "How you like it", "Add how you want agents to work"),
    ("lessons", "What went wrong before", "Add a mistake and the way that worked"),
];

fn words(v: &Value, kind: &str) -> Vec<String> {
    v.get(kind).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

impl App {
    fn learned(&self, scope: &str) -> &Value {
        let v = self.got("learn");
        if scope == "global" { &v["global"] } else { &v["projects"][scope] }
    }

    fn keep_learned(&mut self, (scope, kind): &List, items: &[String]) {
        // shown at once; the wisp's own list comes right after
        if let Some(v) = self.reads.get_mut("learn").and_then(|r| r.v.as_mut()) {
            let at = if scope == "global" { &mut v["global"] } else { &mut v["projects"][scope.as_str()] };
            at[*kind] = json!(items);
        }
        self.act("learn.set", json!({ "scope": scope, "kind": kind, "items": items }), "", &["learn"]);
    }

    /// Saves what was typed for a line; empty takes the line away.
    fn learned_typed(&mut self, list: &List, at: Option<usize>) {
        let key = typed(list, at);
        let Some(t) = self.typing.remove(&key).map(|e| e.text.trim().to_owned()) else { return };
        let mut items = words(self.learned(&list.0), list.1);
        match (at, t.is_empty()) {
            (None, false) => items.push(t),
            (Some(i), true) if i < items.len() => {
                items.remove(i);
            }
            (Some(i), false) if i < items.len() => items[i] = t,
            _ => return,
        }
        self.keep_learned(list, &items);
    }
}

fn typed((scope, kind): &List, at: Option<usize>) -> String {
    at.map_or_else(|| format!("learn {scope} {kind} new"), |i| format!("learn {scope} {kind} {i}"))
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    if let Some(say) = app.unread("learn") {
        return vec![super::desk::unread(app, "learn", &say, l)];
    }
    let v = app.got("learn");
    let mut scopes: Vec<(String, String)> = vec![("global".to_owned(), "Everywhere".to_owned())];
    let has = |x: &Value| KINDS.iter().any(|k| !words(x, k.0).is_empty());
    let mut rest: Vec<(String, String)> = v
        .get("projects")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(p, x)| has(x) && !p.contains("/.wisp/scratch/"))
        .map(|(p, _)| (p.clone(), app.name_of_place(p)))
        .collect();
    rest.sort_by_key(|x| x.1.to_lowercase());
    // the project you picked last can have words of its own before it learned any
    let mine = app.pick.project.clone();
    if !mine.is_empty() && !rest.iter().any(|x| x.0 == mine) {
        rest.insert(0, (mine.clone(), app.name_of_place(&mine)));
    }
    scopes.extend(rest);
    let now = if scopes.iter().any(|x| x.0 == app.scope) { app.scope.as_str() } else { "global" };
    let pick = super::settings::chooses("scope", scopes.clone(), now, l, |s: &mut App, v: &str| v.clone_into(&mut s.scope));
    let mut out = vec![
        row()
            .key("scope-row")
            .w_full()
            .mt(12.0)
            .gap(16.0)
            .center_y()
            .child(
                text("Every agent reads these before it starts. What you ask always wins.")
                    .font(theme::row())
                    .color(l.t.mut_)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(pick.shrink_by(0.0)),
    ];
    let of = app.learned(now);
    for (kind, title, hint) in KINDS {
        let list: List = (now.to_owned(), kind);
        let items = words(of, kind);
        let mut rows: Vec<El> = items.iter().enumerate().map(|(i, x)| one(app, &list, i, x, l)).collect();
        rows.push(add(app, &list, hint, l));
        out.push(part(title, Vec::new(), rows, l));
    }
    let hist: Vec<&Value> = v.get("history").and_then(Value::as_array).into_iter().flatten().collect();
    let (hist, missed): (Vec<&Value>, Vec<&Value>) = hist.into_iter().partition(|r| s(r, "status") != "failed");
    let missed = (!missed.is_empty()).then(|| {
        let n = crate::member::count(missed.len(), "task");
        quiet(&format!("It couldn't look back at {n}: the agent that does it gave nothing it could read."), l)
    });
    let mut rows = if hist.is_empty() && missed.is_some() {
        Vec::new()
    } else if hist.is_empty() {
        vec![quiet("Nothing yet. It looks back after each task.", l)]
    } else {
        super::desk::few(app, "hist", hist.into_iter().map(|r| retro(r, l)).collect(), 6, l)
    };
    rows.extend(missed);
    out.extend(super::settings::group_of(app, "Learning", l));
    out.push(part("Looked back at", Vec::new(), rows, l));
    out
}

fn input(app: &App, key: &str, hint: &str, l: &Look, done: impl Fn(&mut App) + Clone + 'static) -> El {
    let none = rune::TextEdit::new("");
    let e = app.typing.get(key).unwrap_or(&none);
    let k = key.to_owned();
    el().grow(1.0).min_w(0.0).px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).child(super::tall(
        &format!("box-{key}"),
        160.0,
        text_input(e, theme::row())
            .wrap()
            .key(format!("in-{key}"))
            .label(hint.to_owned())
            .placeholder(hint.to_owned(), l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .on_edit(move |s: &mut App| s.typing.entry(k.clone()).or_insert_with(|| rune::TextEdit::new("")))
            .on_submit(move |s: &mut App, _: &mut rune::Tx| done(s)),
    ))
}

fn one(app: &App, list: &List, i: usize, x: &str, l: &Look) -> El {
    let key = typed(list, Some(i));
    if app.typing.contains_key(&key) {
        let (a, b, k) = (list.clone(), list.clone(), key.clone());
        return row()
            .key(format!("w-{i}"))
            .w_full()
            .py(4.0)
            .gap(6.0)
            .items_start()
            .child(input(app, &key, "Change it", l, move |s| s.learned_typed(&a, Some(i))))
            .child(act("no", "Cancel", l).on_press(move |s: &mut App| {
                s.typing.remove(&k);
            }))
            .child(button("save", "Save", true, l).on_press(move |s: &mut App| s.learned_typed(&b, Some(i))));
    }
    let (words, off, a) = (x.to_owned(), x.to_owned(), list.clone());
    let k = key.clone();
    row()
        .key(format!("w-{i}"))
        .hover_group()
        .px(12.0)
        .mx(-12.0)
        .py(8.0)
        .gap(12.0)
        .items_start()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(
            text(x.to_owned())
                .key("words")
                .role("button")
                .label(format!("Change it: {x}"))
                .py(2.0)
                .focusable(true)
                .cursor(rune::Cursor::Text)
                .font(theme::row())
                .color(l.t.ink)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    s.typing.insert(k.clone(), rune::TextEdit::new(words.clone()));
                    tx.focus_when_shown(format!("in-{k}"), false);
                }),
        )
        .child(icon_button("off", &icons::X, "Forget it", l).my(-4.0).group_opacity(l.kept(), 1.0).on_press(move |s: &mut App| {
            let mut items = words_of(s, &a);
            let Some(at) = items.iter().position(|x| *x == off) else { return };
            let was = items.clone();
            items.remove(at);
            s.keep_learned(&a, &items);
            let list = a.clone();
            s.undoable("Forgotten", move |s| s.keep_learned(&list, &was));
        }))
}

fn words_of(app: &App, list: &List) -> Vec<String> {
    words(app.learned(&list.0), list.1)
}

fn add(app: &App, list: &List, hint: &'static str, l: &Look) -> El {
    let key = typed(list, None);
    if !app.typing.contains_key(&key) {
        return row()
            .key("add")
            .role("button")
            .label(hint)
            .focusable(true)
            .h(l.tall(32.0))
            .gap(8.0)
            .center_y()
            .child(ic(&icons::PLUS, 14.0, l.t.mut_))
            .child(text(hint).font(theme::row()).color(l.t.mut_).nowrap())
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.typing.insert(key.clone(), rune::TextEdit::new(""));
                tx.focus_when_shown(format!("in-{key}"), false);
            });
    }
    let (a, b, k) = (list.clone(), list.clone(), key.clone());
    row()
        .key("add-in")
        .w_full()
        .py(4.0)
        .gap(6.0)
        .items_start()
        .child(input(app, &key, hint, l, move |s| s.learned_typed(&a, None)))
        .child(act("no", "Cancel", l).on_press(move |s: &mut App| {
            s.typing.remove(&k);
        }))
        .child(button("save", "Add", true, l).on_press(move |s: &mut App| s.learned_typed(&b, None)))
}

fn retro(r: &Value, l: &Look) -> El {
    let n = |k: &str| r.get(k).and_then(Value::as_array).map_or(0, Vec::len);
    let says = match (s(r, "status"), n("added"), n("removed")) {
        (_, 0, 0) => "Nothing new".to_owned(),
        (_, a, 0) => format!("Learned {a}"),
        (_, 0, b) => format!("Forgot {b}"),
        (_, a, b) => format!("Learned {a}, forgot {b}"),
    };
    let got: Vec<&str> = r.get("added").and_then(Value::as_array).into_iter().flatten().map(|x| s(x, "text")).collect();
    let id = s(r, "sessionId").to_owned();
    row()
        .key(s(r, "id").to_owned())
        .role("button")
        .label(s(r, "title").to_owned())
        .focusable(true)
        .px(12.0)
        .mx(-12.0)
        .py(8.0)
        .gap(16.0)
        .items_start()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(s(r, "title").to_owned()).font(theme::row()).color(l.t.ink).truncate())
                .children(got.into_iter().map(|g| text(g.to_owned()).font(theme::small()).color(l.t.mut_).wrap().max_lines(2).w_full())),
        )
        .child(super::parts::note(&says, l).shrink_by(0.0))
        .child(super::parts::note(&super::ago(r.get("at").and_then(Value::as_i64).unwrap_or(0)), l).shrink_by(0.0))
        .on_press(move |s: &mut App| s.go(crate::state::Page::Task(id.clone())))
}
