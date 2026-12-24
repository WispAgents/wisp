//! The prompt box as a plugin has it (ADR-0237). `contributes.look.box`: its shape, its spacing and what it says while
//! it's empty, values only. And what a `contributes.ui` entry at `shell.box` says of its button: an icon, a name, and
//! whether a card opens over the box. The app keeps the rest: what a finger presses stays 44 points, and the box never
//! takes more room than its page has.

use std::sync::OnceLock;

use serde_json::{Map, Value};

use crate::look::{COLOURS, line_ok};
use crate::manifest_check::Problems;

/// What a look may set of the box.
pub const KEYS: [&str; 8] = ["corners", "border", "shadow", "padding", "width", "lines", "letters", "hints"];
/// The roundest its corners go, in points (16 is wisp's own).
pub const ROUNDEST: f64 = 24.0;
/// The thickest line around it, in points (1 is wisp's own).
pub const THICKEST: f64 = 3.0;
pub const SHADOWS: [&str; 3] = ["none", "soft", "deep"];
pub const PADDINGS: [&str; 3] = ["tight", "normal", "roomy"];
/// The room around what's in it, in points (8 is wisp's own).
pub const PADDING: (f64, f64) = (4.0, 24.0);
/// As wide as answers, narrower, or as wide as the page.
pub const WIDTHS: [&str; 3] = ["answers", "narrow", "full"];
/// How many lines tall it is while it's empty.
pub const LINES: (u64, u64) = (1, 6);
/// How large what you type is, in points (15 is wisp's own).
pub const LETTERS: (f64, f64) = (12.0, 22.0);
/// When the box says what: on New task, on a finished task, and on one that works, where a message goes in now or after.
pub const HINTS: [&str; 4] = ["new", "follow", "working", "queue"];
/// The longest one: a line on a phone, or most of it.
pub const HINT: usize = 60;
/// The place of a button in the box.
pub const PLACE: &str = "shell.box";
/// How many buttons one plugin has in it.
pub const BUTTONS: usize = 2;
/// The longest path an icon of its own is.
pub const PATH: usize = 600;

/// The app's own icons a button may have, by name.
pub fn icons() -> &'static [String] {
    static ICONS: OnceLock<Vec<String>> = OnceLock::new();
    ICONS.get_or_init(|| serde_json::from_str(include_str!("box-icons.json")).unwrap_or_default())
}

fn number(v: &Value, (lo, hi): (f64, f64)) -> bool {
    v.as_f64().is_some_and(|n| (lo..=hi).contains(&n))
}

fn one_of(v: &Value, all: &[&str]) -> bool {
    v.as_str().is_some_and(|s| all.contains(&s))
}

fn border(v: &Value, out: &mut Vec<(String, String)>) {
    let Some(o) = v.as_object() else {
        return out.push((".box.border".into(), "must be { \"width\", \"light\", \"dark\" }".into()));
    };
    for (k, v) in o {
        let at = format!(".box.border.{k}");
        match k.as_str() {
            "width" if !number(v, (0.0, THICKEST)) => out.push((at, format!("must be a number from 0 (none) to {THICKEST}"))),
            "light" | "dark" if !(one_of(v, &COLOURS) || v.as_str().is_some_and(|c| crate::look::rgb(c).is_some())) => {
                out.push((at, format!("must be a colour as #rrggbb, or one of the app's by name: {}", COLOURS.join(", "))));
            }
            "width" | "light" | "dark" => {}
            _ => out.push((at, "isn't part of a border (it has width, light, dark)".into())),
        }
    }
}

fn letters(v: &Value, out: &mut Vec<(String, String)>) {
    let Some(o) = v.as_object() else { return out.push((".box.letters".into(), "must be { \"size\", \"font\" }".into())) };
    for (k, v) in o {
        let at = format!(".box.letters.{k}");
        match k.as_str() {
            "size" if !number(v, LETTERS) => {
                out.push((at, format!("must be a number from {} to {}; wisp's own is 15", LETTERS.0, LETTERS.1)));
            }
            "font" if !crate::look::font_ok(v) => out.push((at, crate::look::FONT.into())),
            "size" | "font" => {}
            _ => out.push((at, "isn't part of the letters (they have size, font)".into())),
        }
    }
}

fn hints(v: &Value, out: &mut Vec<(String, String)>) {
    let Some(o) = v.as_object() else {
        return out.push((".box.hints".into(), format!("must be an object with any of {}", HINTS.join(", "))));
    };
    for (k, v) in o {
        let at = format!(".box.hints.{k}");
        if !HINTS.contains(&k.as_str()) {
            out.push((
                at,
                format!("isn't one of the box's hints (it has {}; what it says under an agent's question stays wisp's)", HINTS.join(", ")),
            ));
        } else if !line_ok(v, HINT) {
            out.push((at, format!("must be one line of 1 to {HINT} letters")));
        }
    }
}

/// Every problem with a look's `box`, as (where, why).
pub(crate) fn check(v: &Value, out: &mut Vec<(String, String)>) {
    let Some(o) = v.as_object() else { return out.push((".box".into(), "must be an object".into())) };
    for (k, v) in o {
        let at = || format!(".box.{k}");
        match k.as_str() {
            "border" => border(v, out),
            "letters" => letters(v, out),
            "hints" => hints(v, out),
            "corners" if !number(v, (0.0, ROUNDEST)) => {
                out.push((at(), format!("must be a number from 0 (square) to {ROUNDEST}; wisp's own is 16")));
            }
            "shadow" if !one_of(v, &SHADOWS) => out.push((at(), format!("must be one of {}", SHADOWS.join(", ")))),
            "padding" if !one_of(v, &PADDINGS) && !number(v, PADDING) => {
                out.push((at(), format!("must be one of {}, or a number from {} to {}", PADDINGS.join(", "), PADDING.0, PADDING.1)));
            }
            "width" if !one_of(v, &WIDTHS) => out.push((at(), format!("must be one of {}", WIDTHS.join(", ")))),
            "lines" if v.as_u64().is_none_or(|n| !(LINES.0..=LINES.1).contains(&n)) => {
                out.push((at(), format!("must be a whole number from {} to {}: it still grows with what you type", LINES.0, LINES.1)));
            }
            "corners" | "shadow" | "padding" | "width" | "lines" => {}
            _ => out.push((at(), format!("isn't part of the box (it has {})", KEYS.join(", ")))),
        }
    }
}

fn shape(b: &Value) -> Vec<String> {
    let word = |k: &str| b.get(k).and_then(Value::as_str);
    let mut out = Vec::new();
    match b.get("corners").and_then(Value::as_f64) {
        Some(n) if n < 1.0 => out.push("square corners".to_owned()),
        Some(n) if n < 16.0 => out.push("sharper corners".to_owned()),
        Some(n) if n > 16.0 => out.push("rounder corners".to_owned()),
        _ => {}
    }
    if let Some(l) = b.get("border") {
        out.push(
            if l.get("width").and_then(Value::as_f64) == Some(0.0) { "no line around it" } else { "its own line around it" }.to_owned(),
        );
    }
    match word("shadow") {
        Some("none") => out.push("no shadow".to_owned()),
        Some("deep") => out.push("a deeper shadow".to_owned()),
        _ => {}
    }
    let room = match b.get("padding") {
        Some(Value::String(p)) => ["tight", "roomy"].iter().position(|x| x == p).map(|i| i == 0),
        Some(n) => n.as_f64().filter(|n| (n - 8.0).abs() > 0.5).map(|n| n < 8.0),
        None => None,
    };
    out.extend(room.map(|less| if less { "less room in it" } else { "more room in it" }.to_owned()));
    match word("width") {
        Some("narrow") => out.push("narrower".to_owned()),
        Some("full") => out.push("as wide as the page".to_owned()),
        _ => {}
    }
    if let Some(n) = b.get("lines").and_then(Value::as_u64) {
        out.push(format!("{n} line{} tall", if n == 1 { "" } else { "s" }));
    }
    let l = b.get("letters");
    match l.and_then(|l| l.get("size")).and_then(Value::as_f64) {
        Some(n) if n < 15.0 => out.push("smaller letters".to_owned()),
        Some(n) if n > 15.0 => out.push("larger letters".to_owned()),
        _ => {}
    }
    match l.and_then(|l| l.get("font")).and_then(Value::as_str) {
        None => {}
        Some("system") => out.push("wisp's own letters".to_owned()),
        Some("serif") => out.push("letters with serifs".to_owned()),
        Some("mono") => out.push("letters all one width".to_owned()),
        Some(f) => out.push(format!("words in {f}")),
    }
    out
}

/// What it does to the box, in plain words: its shape in one line, and each hint as it will be read.
pub(crate) fn words(b: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let shape = shape(b);
    if !shape.is_empty() {
        out.push(format!("A prompt box with its own shape: {}", shape.join(", ")));
    }
    let when = ["on New task", "on a finished task", "while a task works", "while a task works, for what waits its turn"];
    for (k, when) in HINTS.iter().zip(when) {
        if let Some(t) = b.pointer(&format!("/hints/{k}")).and_then(Value::as_str) {
            out.push(format!("The empty prompt box says \u{201c}{}\u{201d} {when}", t.trim()));
        }
    }
    out
}

/// An icon drawn as the app's own are: one path of lines on a square of 24, with nothing in it but moves and numbers.
fn path_ok(d: &str) -> bool {
    let mut any = false;
    let mut num = String::new();
    let mut fine = d.len() <= PATH && d.trim_start().starts_with(['M', 'm']);
    let mut close = |num: &mut String, fine: &mut bool| {
        if !num.is_empty() {
            *fine &= num.parse::<f64>().is_ok_and(|n| n.abs() <= 24.0);
            any = true;
            num.clear();
        }
    };
    for c in d.chars() {
        match c {
            '0'..='9' => num.push(c),
            // a second point starts the next number, as an svg writes it
            '.' => {
                if num.contains('.') {
                    close(&mut num, &mut fine);
                }
                num.push(c);
            }
            '-' => {
                close(&mut num, &mut fine);
                num.push(c);
            }
            ' ' | ',' => close(&mut num, &mut fine),
            _ if "MmLlHhVvCcSsQqTtAaZz".contains(c) => close(&mut num, &mut fine),
            _ => return false,
        }
    }
    close(&mut num, &mut fine);
    fine && any
}

/// What an entry at `shell.box` has that no other has, and what it can't.
pub(crate) fn button(x: &Map<String, Value>, at: &str, p: &mut Problems) {
    let place = x.get("attachTo").and_then(|a| a.get("id").or(Some(a)).and_then(Value::as_str)).unwrap_or_default();
    let here = place.split(':').next() == Some(PLACE);
    if !here {
        for k in ["icon", "card"].into_iter().filter(|k| x.contains_key(*k)) {
            p.add(format!("{at}.{k}"), format!("only a button in the prompt box ({PLACE}) has one"));
        }
        return;
    }
    let icon = x.get("icon");
    let ok = match icon {
        Some(Value::String(n)) => icons().contains(n),
        Some(Value::Object(o)) => o.len() == 1 && o.get("path").and_then(Value::as_str).is_some_and(path_ok),
        _ => false,
    };
    if !ok {
        let own = "{ \"path\": \"M4 12h16\" }: lines on a square of 24, only path letters and numbers from -24 to 24";
        p.add(format!("{at}.icon"), format!("must be one of the app's icons ({}) or {own}", icons().join(", ")));
    }
    if !x.get("title").is_some_and(|t| line_ok(t, 32)) {
        p.add(format!("{at}.title"), "a button in the prompt box has a title: one line of 1 to 32 letters");
    }
    match x.get("card") {
        Some(Value::Bool(false)) if x.contains_key("html") => {
            p.add(format!("{at}.card"), "a page in plain HTML needs its card: without one, give a component");
        }
        None | Some(Value::Bool(_)) => {}
        Some(_) => p.add(format!("{at}.card"), "must be true or false: whether a press opens a card over the box"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    fn wrong(b: &Value) -> Vec<(String, String)> {
        crate::look::check(&json!({ "box": b }))
    }

    #[test]
    fn a_box_takes_what_it_has_from_end_to_end_of_each_range() {
        for fine in [
            json!({}),
            json!({ "corners": 0, "border": { "width": 0 }, "shadow": "none", "padding": 4, "width": "narrow", "lines": 1, "letters": { "size": 12 } }),
            json!({ "corners": 24, "border": { "width": 3, "light": "accent", "dark": "#aabbcc" }, "shadow": "deep", "padding": 24, "width": "full", "lines": 6, "letters": { "size": 22, "font": "Iosevka" } }),
            json!({ "padding": "roomy", "width": "answers", "hints": { "new": "¿Qué hacemos hoy?", "follow": "続けて", "working": "a".repeat(HINT), "queue": "Y luego" } }),
        ] {
            assert_eq!(wrong(&fine), [], "{fine}");
        }
    }

    #[test]
    fn what_would_break_the_box_is_refused_where_it_is() {
        for (bad, at) in [
            (json!(3), ".box"),
            (json!({ "corners": 25 }), ".box.corners"),
            (json!({ "corners": -1 }), ".box.corners"),
            (json!({ "corners": "round" }), ".box.corners"),
            (json!({ "border": 2 }), ".box.border"),
            (json!({ "border": { "width": 4 } }), ".box.border.width"),
            (json!({ "border": { "light": "red" } }), ".box.border.light"),
            (json!({ "border": { "dark": "url(x)" } }), ".box.border.dark"),
            (json!({ "border": { "style": "dashed" } }), ".box.border.style"),
            (json!({ "shadow": "huge" }), ".box.shadow"),
            (json!({ "padding": 3 }), ".box.padding"),
            (json!({ "padding": 60 }), ".box.padding"),
            (json!({ "padding": "none" }), ".box.padding"),
            (json!({ "width": 900 }), ".box.width"),
            (json!({ "lines": 0 }), ".box.lines"),
            (json!({ "lines": 7 }), ".box.lines"),
            (json!({ "lines": 1.5 }), ".box.lines"),
            (json!({ "letters": { "size": 40 } }), ".box.letters.size"),
            (json!({ "letters": { "font": "url(x)" } }), ".box.letters.font"),
            (json!({ "letters": 15 }), ".box.letters"),
            (json!({ "letters": { "color": "#000000" } }), ".box.letters.color"),
            (json!({ "send": "left" }), ".box.send"),
            (json!({ "hints": "Hi" }), ".box.hints"),
            (json!({ "hints": { "new": "" } }), ".box.hints.new"),
            (json!({ "hints": { "new": "a".repeat(HINT + 1) } }), ".box.hints.new"),
            (json!({ "hints": { "follow": "two\nlines" } }), ".box.hints.follow"),
            (json!({ "hints": { "working": "turned \u{202e}round" } }), ".box.hints.working"),
            (json!({ "hints": { "asked": "Say yes" } }), ".box.hints.asked"),
        ] {
            let got = wrong(&bad);
            assert!(got.len() == 1 && got[0].0 == at, "{bad}: {got:?}");
        }
    }

    #[test]
    fn it_says_what_it_does_to_the_box_and_what_the_box_will_say() {
        let b = json!({ "corners": 0, "shadow": "none", "padding": "tight", "lines": 1, "border": { "width": 2 },
            "letters": { "font": "mono" }, "hints": { "new": "¿Qué hacemos?", "queue": "Después" } });
        assert_eq!(
            crate::look::words(&json!({ "box": b })),
            [
                "A prompt box with its own shape: square corners, its own line around it, no shadow, less room in it, 1 line tall, letters all one width",
                "The empty prompt box says “¿Qué hacemos?” on New task",
                "The empty prompt box says “Después” while a task works, for what waits its turn",
            ]
        );
        assert_eq!(crate::look::words(&json!({ "box": {} })), Vec::<String>::new());
    }

    fn entry(more: &Value) -> Vec<String> {
        let mut x = json!({ "id": "user.a.b", "attachTo": { "id": PLACE, "input": "pane" }, "component": "./b.js", "icon": "list", "title": "Checklist" });
        for (k, v) in more.as_object().unwrap() {
            if v.is_null() {
                x.as_object_mut().unwrap().remove(k);
            } else {
                x[k] = v.clone();
            }
        }
        let m = json!({ "wispPlugin": 1, "id": "user.a", "name": "A", "version": "1.0.0", "api": "^1", "contributes": { "ui": [x] } });
        crate::Manifest::check(&m).into_iter().map(|e| e.path).collect()
    }

    #[test]
    fn a_button_has_an_icon_and_a_name_and_its_card_or_none() {
        for fine in [
            json!({}),
            json!({ "card": false }),
            json!({ "card": true, "html": "b.html", "component": null, "height": 200 }),
            json!({ "icon": { "path": "M4 12h16M12 4.5.5v-3-2z" } }),
        ] {
            assert_eq!(entry(&fine), Vec::<String>::new(), "{fine}");
        }
        for (bad, at) in [
            (json!({ "icon": null }), "icon"),
            (json!({ "icon": "up" }), "icon"),
            (json!({ "icon": { "path": "M4 12h16", "fill": "red" } }), "icon"),
            (json!({ "icon": { "path": "M4 12\"/><image href=\"x" } }), "icon"),
            (json!({ "icon": { "path": "M4 12h1600" } }), "icon"),
            (json!({ "icon": { "path": "h4" } }), "icon"),
            (json!({ "icon": { "path": "M1 1".repeat(200) } }), "icon"),
            (json!({ "title": null }), "title"),
            (json!({ "title": "a\nb" }), "title"),
            (json!({ "card": "no" }), "card"),
            (json!({ "card": false, "html": "b.html", "component": null }), "card"),
        ] {
            let got = entry(&bad);
            assert!(got.len() == 1 && got[0].ends_with(at), "{bad}: {got:?}");
        }
        // the same two words anywhere else would do nothing: said
        let elsewhere = entry(&json!({ "attachTo": { "id": "shell.toolbar", "input": "pane" }, "card": false }));
        assert_eq!(elsewhere.len(), 2, "{elsewhere:?}");
    }

    #[test]
    fn the_icons_have_no_name_twice() {
        let all: std::collections::BTreeSet<_> = icons().iter().collect();
        assert!(all.len() == icons().len() && all.len() > 40);
    }
}
