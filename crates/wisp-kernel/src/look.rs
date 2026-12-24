//! `contributes.look` (ADR-0230): how the app looks while a plugin is on: colours, the letters, how tall rows are, how
//! round corners are, the prompt box ([`crate::look_box`]), what is drawn behind its words ([`crate::scene`]), and which
//! places the sidebar shows and in what order. It is values only, checked here, so it needs no trust (but for a scene's
//! shader): it runs nothing, reads nothing and fetches nothing. What it can't do is make the app unusable: words that
//! can't be read on what's under them are refused, and only places that are also found in Search can be hidden.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde_json::{Map, Value};

/// What a look may set.
pub const KEYS: [&str; 10] = ["light", "dark", "scenes", "title", "font", "rows", "corners", "box", "hide", "order"];
/// The colours it may set, for light and for dark.
pub const COLOURS: [&str; 13] =
    ["background", "sidebar", "raised", "hover", "line", "text", "quiet", "accent", "onAccent", "working", "good", "bad", "waiting"];
/// How tall rows are.
pub const ROWS: [&str; 3] = ["tight", "normal", "roomy"];
/// The sidebar's places it may hide or move. Each stays in Search; New task, Search, your tasks and Settings always show.
pub const PLACES: [&str; 4] = ["crew", "automations", "stuff", "later"];
/// The longest title New task can have: a line of it on a phone.
pub const TITLE: usize = 48;
/// The roundest corners, in points (8 is wisp's own).
pub const ROUNDEST: f64 = 16.0;

const BASE_JSON: &str = include_str!("look-base.json");

pub(crate) type Colours = BTreeMap<String, String>;

/// The app's own colours for `light` or `dark`.
pub fn base(side: &str) -> Colours {
    static BASE: OnceLock<BTreeMap<String, Colours>> = OnceLock::new();
    BASE.get_or_init(|| {
        let v: Map<String, Value> = serde_json::from_str(BASE_JSON).unwrap_or_default();
        v.into_iter().filter_map(|(k, v)| Some((k, serde_json::from_value(v).ok()?))).collect()
    })
    .get(side)
    .cloned()
    .unwrap_or_default()
}

/// `#rrggbb` as three numbers.
pub(crate) fn rgb(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let at = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some([at(0)?, at(2)?, at(4)?])
}

pub(crate) fn light(c: [u8; 3]) -> f64 {
    let l = |x: u8| {
        let x = f64::from(x) / 255.0;
        if x <= 0.040_45 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126f64.mul_add(l(c[0]), 0.7152f64.mul_add(l(c[1]), 0.0722 * l(c[2])))
}

/// How well one colour is read on another: 1 (not at all) to 21 (WCAG 2).
pub fn contrast(a: &str, b: &str) -> Option<f64> {
    let (a, b) = (light(rgb(a)?), light(rgb(b)?));
    Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
}

/// What must be read on what, and how well.
pub(crate) const READ: [(&str, &str, f64); 16] = [
    ("text", "background", 4.5),
    ("text", "sidebar", 4.5),
    ("text", "raised", 4.5),
    ("text", "hover", 4.5),
    ("quiet", "background", 3.5),
    ("quiet", "sidebar", 3.5),
    ("quiet", "raised", 3.5),
    ("quiet", "hover", 3.0),
    ("text", "line", 3.0),
    ("onAccent", "accent", 4.5),
    ("accent", "background", 1.5),
    ("accent", "raised", 1.5),
    ("working", "background", 3.0),
    ("good", "background", 3.0),
    ("bad", "background", 3.0),
    ("waiting", "background", 3.0),
];

fn colours(v: &Value, side: &str, out: &mut Vec<(String, String)>) {
    let Some(m) = v.as_object() else { return out.push((format!(".{side}"), "must be an object of colours".into())) };
    let mut all = base(side);
    let mut fine = true;
    for (k, c) in m {
        if !COLOURS.contains(&k.as_str()) {
            out.push((format!(".{side}.{k}"), format!("isn't a colour of the app (it has {})", COLOURS.join(", "))));
            fine = false;
        } else if let Some(c) = c.as_str().filter(|c| rgb(c).is_some()) {
            all.insert(k.clone(), c.to_owned());
        } else {
            out.push((format!(".{side}.{k}"), "must be a colour as #rrggbb".into()));
            fine = false;
        }
    }
    if !fine {
        return;
    }
    for (words, on, least) in READ {
        let (Some(ink), Some(under)) = (all.get(words), all.get(on)) else { continue };
        let Some(got) = contrast(ink, under).filter(|n| *n < least) else { continue };
        let note = if m.contains_key(words) && m.contains_key(on) { "" } else { " (one of them is wisp's own: set both)" };
        out.push((format!(".{side}.{words}"), format!("{ink} can't be read on {on} {under}: contrast {got:.1}, at least {least}{note}")));
    }
}

fn places(v: &Value, key: &str, out: &mut Vec<(String, String)>) {
    let ok = v
        .as_array()
        .is_some_and(|a| a.iter().enumerate().all(|(i, x)| x.as_str().is_some_and(|s| PLACES.contains(&s)) && !a[..i].contains(x)));
    if !ok {
        out.push((format!(".{key}"), format!("must be a list of the sidebar's places, each once: {}", PLACES.join(", "))));
    }
}

/// The app's colours on `side` with the look's own over them; one that isn't a colour is left as wisp's.
fn mixed(look: &Value, side: &str) -> Colours {
    let mut all = base(side);
    for (k, c) in look.get(side).and_then(Value::as_object).into_iter().flatten() {
        if let Some(c) = c.as_str().filter(|c| rgb(c).is_some() && COLOURS.contains(&k.as_str())) {
            all.insert(k.clone(), c.to_owned());
        }
    }
    all
}

/// One line of words, as the top of a page holds it.
pub(crate) fn line_ok(v: &Value, most: usize) -> bool {
    v.as_str().is_some_and(|t| !t.trim().is_empty() && t.chars().count() <= most && !t.chars().any(|c| c.is_control() || turns(c)))
}

pub(crate) const FONT: &str = "must be \"system\", \"serif\", \"mono\" or the name of a font";

pub(crate) fn font_ok(v: &Value) -> bool {
    v.as_str().is_some_and(|s| (1..=60).contains(&s.len()) && s.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '.')))
}

/// Letters that aren't seen, or turn the line round: a title says what it looks like.
fn turns(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// Every problem with a look, as (where, why).
pub fn check(v: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(o) = v.as_object() else {
        return vec![(String::new(), "must be an object".into())];
    };
    for (k, v) in o {
        match k.as_str() {
            "light" | "dark" => colours(v, k, &mut out),
            "scenes" => crate::scene::check(v, &|side| mixed(&Value::Object(o.clone()), side), &mut out),
            "title" if !line_ok(v, TITLE) => out.push((".title".into(), format!("must be one line of 1 to {TITLE} letters"))),
            "font" if !font_ok(v) => out.push((".font".into(), FONT.into())),
            "box" => crate::look_box::check(v, &mut out),
            "rows" if v.as_str().is_none_or(|s| !ROWS.contains(&s)) => {
                out.push((".rows".into(), format!("must be one of {}", ROWS.join(", "))));
            }
            "corners" if v.as_f64().is_none_or(|n| !(0.0..=ROUNDEST).contains(&n)) => {
                out.push((".corners".into(), format!("must be a number from 0 (square) to {ROUNDEST}; wisp's own is 8")));
            }
            "hide" | "order" => places(v, k, &mut out),
            "rows" | "corners" | "title" | "font" => {}
            _ => out.push((format!(".{k}"), format!("isn't part of a look (it has {})", KEYS.join(", ")))),
        }
    }
    out
}

/// What the sidebar calls a place.
fn called(place: &str) -> &str {
    match place {
        "crew" => "Crew",
        "automations" => "Automations",
        "stuff" => "My Stuff",
        _ => "For later",
    }
}

/// What a look does, in plain words, one line each.
pub fn words(v: &Value) -> Vec<String> {
    let has = |k: &str| v.get(k).and_then(Value::as_object).is_some_and(|m| !m.is_empty());
    let list =
        |k: &str| -> Vec<&str> { v.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(called).collect() };
    let mut out = Vec::new();
    match (has("light"), has("dark")) {
        (true, true) => out.push("New colours, light and dark".to_owned()),
        (true, false) => out.push("New colours when it's light".to_owned()),
        (false, true) => out.push("New colours when it's dark".to_owned()),
        _ => {}
    }
    out.extend(v.get("scenes").map(crate::scene::words).unwrap_or_default());
    if let Some(t) = v.get("title").and_then(Value::as_str) {
        out.push(format!("New task says \u{201c}{t}\u{201d}"));
    }
    match v.get("font").and_then(Value::as_str) {
        Some("system") | None => {}
        Some("serif") => out.push("Letters with serifs".to_owned()),
        Some("mono") => out.push("Letters all one width, as in code".to_owned()),
        Some(f) => out.push(format!("Words in {f}")),
    }
    match v.get("rows").and_then(Value::as_str) {
        Some("tight") => out.push("Rows closer together".to_owned()),
        Some("roomy") => out.push("Rows with more room".to_owned()),
        _ => {}
    }
    match v.get("corners").and_then(Value::as_f64) {
        Some(n) if n < 8.0 => out.push(if n < 1.0 { "Square corners" } else { "Sharper corners" }.to_owned()),
        Some(n) if n > 8.0 => out.push("Rounder corners".to_owned()),
        _ => {}
    }
    out.extend(v.get("box").map(crate::look_box::words).unwrap_or_default());
    let hide = list("hide");
    if !hide.is_empty() {
        out.push(format!("Hides {} from the sidebar", hide.join(" and ")));
    }
    let order = list("order");
    if !order.is_empty() {
        out.push(format!("The sidebar goes {}", order.join(", then ")));
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn new_tasks_title_is_one_line_that_fits_a_phone() {
        assert_eq!(check(&json!({ "title": "What's next, café?" })), []);
        for bad in [json!(""), json!("   "), json!("two\nlines"), json!("a".repeat(TITLE + 1)), json!("turned \u{202e}round"), json!(3)] {
            let got = check(&json!({ "title": bad }));
            assert!(got.len() == 1 && got[0].0 == ".title", "{bad}: {got:?}");
        }
        assert_eq!(words(&json!({ "title": "Go" })), ["New task says \u{201c}Go\u{201d}"]);
    }

    #[test]
    fn the_apps_own_colours_pass_their_own_check() {
        for side in ["light", "dark"] {
            let b = base(side);
            assert_eq!(b.len(), COLOURS.len(), "{side}");
            assert_eq!(check(&json!({ side: b })), []);
        }
    }

    #[test]
    fn words_that_cant_be_read_are_refused() {
        let bad = check(&json!({ "dark": { "text": "#222222" } }));
        assert!(bad.iter().any(|(at, why)| at == ".dark.text" && why.contains("can't be read on background")), "{bad:?}");
        // a colour over one of wisp's own counts too, and says which to set
        let one = check(&json!({ "light": { "background": "#101010" } }));
        assert!(one.iter().any(|(_, why)| why.contains("set both")), "{one:?}");
        let button = check(&json!({ "light": { "accent": "#ffe066", "onAccent": "#ffffff" } }));
        assert!(button.iter().any(|(at, _)| at == ".light.onAccent"), "{button:?}");
    }

    #[test]
    fn only_what_a_look_has_and_only_places_search_still_finds() {
        for bad in [
            json!([]),
            json!({ "script": "x" }),
            json!({ "light": { "text": "red" } }),
            json!({ "light": { "text": "#fff" } }),
            json!({ "light": { "ink": "#111111" } }),
            json!({ "font": "url(x)" }),
            json!({ "rows": "huge" }),
            json!({ "corners": 40 }),
            json!({ "hide": ["settings"] }),
            json!({ "hide": ["crew", "crew"] }),
            json!({ "order": "crew" }),
        ] {
            assert!(!check(&bad).is_empty(), "{bad}");
        }
        let fine = json!({ "font": "Iosevka", "rows": "roomy", "corners": 0, "hide": ["automations"], "order": ["stuff", "crew"] });
        assert_eq!(check(&fine), []);
    }

    #[test]
    fn it_says_what_it_does_in_words() {
        let w = words(
            &json!({ "light": { "text": "#111111" }, "dark": { "text": "#eeeeee" }, "rows": "roomy", "corners": 2, "hide": ["automations"], "order": ["stuff", "crew"] }),
        );
        assert_eq!(
            w,
            [
                "New colours, light and dark",
                "Rows with more room",
                "Sharper corners",
                "Hides Automations from the sidebar",
                "The sidebar goes My Stuff, then Crew"
            ]
        );
        assert_eq!(words(&json!({ "font": "system", "rows": "normal", "corners": 8 })), Vec::<String>::new());
    }
}
