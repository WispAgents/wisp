//! What a plugin of yours asked to show, drawn with the app's own controls ([`crate::piece`]).

use rune::{El, col, el, row, text, text_input};
use serde_json::{Map, Value, json};

use super::desk::act;
use super::settings::{chooses, setting, switch};
use super::{Look, button, ic, wrong};
use crate::icons;
use crate::piece::{Node, Piece};
use crate::state::App;
use crate::theme;

/// The page it wrote itself, in its place, with what went wrong in it under it. `high`: how tall, or all the room there is.
pub fn own(p: &Piece, high: Option<f32>, l: &Look) -> El {
    let page = el().key("piece-page").w_full().role("group").label(p.title.clone()).native_view(&p.web.slot);
    let page = page.on_layout(|s: &mut App, _: [f32; 4]| {
        if let Some(w) = &s.waker {
            w();
        }
    });
    let (c, page) = match high {
        Some(h) => (col(), page.h(h).shrink_by(0.0)),
        None => (col().grow(1.0).min_h(0.0), page.grow(1.0).min_h(0.0)),
    };
    let c = c.key(format!("piece-{}", p.id)).w_full().gap(8.0).child(page);
    if p.wrong.is_empty() {
        return c;
    }
    c.child(wrong("piece-wrong", format!("Something in it stopped: {}", p.wrong), l))
}

/// Where its code runs, with nothing to see.
pub fn hidden(p: &Piece) -> El {
    el().key("piece-page").absolute(0.0, 0.0).size(1.0, 1.0).native_view(&p.web.slot).on_layout(|s: &mut App, _: [f32; 4]| {
        if let Some(w) = &s.waker {
            w();
        }
    })
}

pub fn view(app: &App, p: &Piece, l: &Look) -> El {
    if p.html.is_some() {
        return own(p, Some(p.tall), l);
    }
    let c = col().key(format!("piece-{}", p.id)).w_full().pt(4.0).pb(12.0).gap(8.0);
    let c = c.child(hidden(p));
    if !p.wrong.is_empty() {
        return c.child(wrong("piece-wrong", format!("What it shows stopped: {}", p.wrong), l));
    }
    match &p.tree {
        Some(n) => c.child(draw(app, Some(p), n, "0", l)),
        // a section of New task comes when it's there, as the page's own do
        None if p.place == "shell.home" => c,
        None => c.child(super::desk::quiet("One moment", l)),
    }
}

fn of<'a>(has: &'a Map<String, Value>, k: &str) -> &'a str {
    has.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn yes(has: &Map<String, Value>, k: &str) -> bool {
    has.get(k) == Some(&Value::Bool(true))
}

/// The kit's steps between things, in points.
fn gap(has: &Map<String, Value>) -> f32 {
    const STEPS: [f32; 10] = [0.0, 4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 40.0, 48.0];
    of(has, "gap").parse::<usize>().ok().and_then(|i| STEPS.get(i)).copied().unwrap_or(8.0)
}

pub fn tone(name: &str, l: &Look) -> rune::Color {
    match name {
        "muted" | "faint" | "neutral" | "ink-2" => l.t.mut_,
        "accent" | "info" => l.t.run,
        "good" => l.t.fin,
        "warn" => l.t.ask,
        "bad" => l.t.bad,
        _ => l.t.ink,
    }
}

/// All the words in it, for something that is only words.
fn said(list: &[Node]) -> String {
    list.iter()
        .map(|n| match n {
            Node::Words(t) => t.clone(),
            Node::Part { inside, .. } => said(inside),
        })
        .collect()
}

/// A row you can press: it says so under the pointer, and its end points on.
fn pressed_row(id: String, on: &str, (title, sub): (&str, &str), at: &str, l: &Look) -> El {
    let ev = on.to_owned();
    // its fill reaches past its words, which stay in line with everything else
    col()
        .key(format!("press-{at}-{on}"))
        .px(8.0)
        .mx(-8.0)
        .child(setting(&format!("p{at}"), title, sub, ic(&icons::CHEV, 14.0, l.t.mut_), l))
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut App| s.piece_event(&id, &ev, None))
}

/// A code block or a step, as its plugin drew it.
pub fn drawn(app: &App, p: &Piece, n: &Node, l: &Look) -> El {
    draw(app, Some(p), n, "d", l)
}

/// What a block of an answer is drawn as: nothing in it can be pressed.
pub fn still(app: &App, n: &Node, l: &Look) -> El {
    draw(app, None, n, "b", l)
}

fn draw(app: &App, p: Option<&Piece>, n: &Node, at: &str, l: &Look) -> El {
    let (kind, has, inside, on) = match n {
        Node::Words(t) => return text(t.clone()).font(theme::row()).color(l.t.ink).wrap(),
        Node::Part { kind, has, inside, on } => (*kind, has, inside, on),
    };
    let kids = || inside.iter().enumerate().map(|(i, k)| draw(app, p, k, &format!("{at}-{i}"), l));
    let name = [of(has, "label"), of(has, "placeholder")].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
    // what can be pressed or typed in needs its code
    let id = match (p, kind) {
        (None, "Button" | "Input" | "Switch" | "Select") => return el(),
        _ => p.map_or_else(String::new, |p| p.id.clone()),
    };
    match kind {
        "Stack" | "Inline" => {
            let r = if kind == "Stack" { col() } else { row().wrap() };
            let r = r.key(format!("p{at}")).w_full().gap(gap(has)).children(kids());
            let r = match of(has, "align") {
                "start" | "baseline" => r.items_start(),
                "center" => r.center_y(),
                "end" => r.items_end(),
                _ if kind == "Inline" => r.center_y(),
                _ => r,
            };
            match of(has, "justify") {
                "center" => r.justify_center(),
                "end" => r.justify_end(),
                "between" => r.justify_between(),
                _ => r,
            }
        }
        "Text" => {
            let strong = matches!(of(has, "weight"), "medium" | "semibold");
            let font = match (of(has, "size"), strong) {
                _ if yes(has, "mono") => theme::CODE,
                ("xs" | "sm", false) => theme::small(),
                ("xs" | "sm", true) => theme::small_b(),
                ("lg", _) => theme::head(),
                (_, true) => theme::row_b(),
                _ => theme::row(),
            };
            let t = text(said(inside)).font(font).color(tone(of(has, "tone"), l));
            if yes(has, "truncate") { t.truncate() } else { t.wrap() }
        }
        "Button" => {
            let (id, ev, off) = (id, on.clone(), yes(has, "disabled") || on.is_empty());
            let key = format!("p{at}-{on}");
            let b = match of(has, "variant") {
                "ghost" => act(&key, name, l),
                v => button(&key, name, v == "primary", l),
            };
            let b = b.self_start();
            if off { b.opacity(0.5) } else { b.on_press(move |s: &mut App| s.piece_event(&id, &ev, None)) }
        }
        "Input" => p.map_or_else(el, |p| field(app, p, has, name, on, at, l)),
        "Switch" => {
            let (id, ev, now) = (id, on.clone(), yes(has, "checked"));
            let sw = switch(&format!("p{at}-{on}"), name, now, l);
            let sw = if yes(has, "disabled") {
                sw.opacity(0.5)
            } else {
                sw.on_press(move |s: &mut App| s.piece_event(&id, &ev, Some(&json!(!now))))
            };
            // alone in a row it's named there
            if of(has, "label").is_empty() {
                sw
            } else {
                row().gap(8.0).center_y().child(sw).child(text(name.to_owned()).font(theme::row()).color(l.t.ink))
            }
        }
        "Select" => {
            let list = has.get("items").and_then(Value::as_array).into_iter().flatten().take(200);
            let list = list.filter_map(|i| {
                let v = i.get("value")?.as_str()?;
                Some((v.to_owned(), i.get("label").and_then(Value::as_str).unwrap_or(v).to_owned()))
            });
            let (id, ev) = (id, on.clone());
            chooses(&format!("p{at}-{on}"), list.collect(), of(has, "value"), l, move |s: &mut App, v: &str| {
                s.piece_event(&id, &ev, Some(&json!(v)));
            })
        }
        "SettingsRow" => {
            let c = kids().next().unwrap_or_else(el);
            setting(&format!("p{at}"), of(has, "title"), of(has, "description"), c, l)
        }
        "ListRow" if on.is_empty() => setting(&format!("p{at}"), of(has, "title"), of(has, "sub"), el(), l),
        "ListRow" => pressed_row(id, on, (of(has, "title"), of(has, "sub")), at, l),
        "Callout" => col()
            .w_full()
            .padding(12.0)
            .gap(4.0)
            .radius(theme::round(8.0))
            .fill(l.t.up)
            .child(text(of(has, "title").to_owned()).font(theme::row_b()).color(tone(of(has, "tone"), l)).wrap())
            .children(kids()),
        "Code" => {
            let t = text(of(has, "text").to_owned()).font(theme::CODE).color(l.t.ink).selectable(true).wrap();
            if yes(has, "block") { col().w_full().padding(12.0).radius(theme::round(8.0)).fill(l.t.up).child(t) } else { t }
        }
        _ => super::blocks::md_asks("piece-md", of(has, "source"), l),
    }
}

fn field(app: &App, p: &Piece, has: &Map<String, Value>, name: &str, on: &str, at: &str, l: &Look) -> El {
    let (key, id, ev) = (p.field(on), p.id.clone(), on.to_owned());
    let Some(e) = app.typing.get(&key) else { return el() };
    let (own, read) = (key.clone(), key);
    let mut t = text_input(e, theme::row())
        .single_line()
        .key(format!("p{at}-{on}"))
        .label(name.to_owned())
        .placeholder(of(has, "placeholder").to_owned(), l.t.mut_)
        .color(l.t.ink)
        .w_full()
        .on_edit_opt(move |s: &mut App| s.typing.get_mut(&own))
        .on_input_change(move |s: &mut App, _: &mut rune::Tx| {
            if let Some(t) = s.typing.get(&read).map(|e| e.text.clone()) {
                s.piece_event(&id, &ev, Some(&json!(t)));
            }
        });
    if of(has, "type") == "password" {
        t = t.secure();
    }
    el().w(190.0).h(l.tall(32.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).child(t)
}
