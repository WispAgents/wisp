//! The crew's faces: each is a small spirit drawn from a short code (`flame.teal.dots.smile.none`), the same shapes as
//! the web app's (packages/ui/src/home/spirit-shape.ts). A member without a code gets the one their name rolls.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;

use rune::Icon;

const SHAPES: [(&str, i32, &str); 6] = [
    (
        "flame",
        6,
        "M31 4c2.5 8.5 9.5 11.5 13.5 18 1.8-2.8 2.2-6 1.6-9.5C52 18 55 25.5 55 33.5 55 47 44.5 57 32 57S9 47 9 33.5c0-7 3-12.5 7.5-16.5-.2 4.2.9 7.3 3 9.6C20.7 17 25 10 31 4z",
    ),
    ("blob", 12, "M32 12c13.5 0 21.5 9 21.5 22.5S44.5 57 32 57 10.5 48 10.5 34.5 18.5 12 32 12z"),
    ("ghost", 13, "M13.5 34C13.5 21 22 13 32 13s18.5 8 18.5 21v22l-4.6-4-4.6 4-4.6-4-4.7 4-4.6-4-4.6 4-4.6-4-4.7 4z"),
    ("drop", 8, "M32 8c8.5 12.5 19.5 22 19.5 33.5a19.5 19.5 0 0 1-39 0C12.5 30 23.5 20.5 32 8z"),
    ("star", 10, "M32 11L40.2 24.7L55.8 28.3L45.3 40.3L46.7 56.2L32 50L17.3 56.2L18.7 40.3L8.2 28.3L23.8 24.7Z"),
    ("bean", 12, "M21 14.5c9.5-4.5 23 0 27 10.5 5 12.5-1 28-14.5 31.5C21 59.5 11 51 11 38.5c0-10.5 2-20 10-24z"),
];
const COLORS: [(&str, &str, &str); 8] = [
    ("violet", "#8d7ce6", "#d1cbf5"),
    ("teal", "#2fb39f", "#ace1d9"),
    ("amber", "#e0a52f", "#f3dbac"),
    ("rose", "#dd6a82", "#f1c3cd"),
    ("sky", "#4a9fe6", "#b7d9f5"),
    ("lime", "#74b548", "#c7e1b6"),
    ("orange", "#e6843f", "#f5ceb2"),
    ("indigo", "#6474dd", "#c1c7f1"),
];
const EYES: [&str; 7] = ["dots", "happy", "wide", "sleepy", "visor", "wink", "spark"];
const MOUTHS: [&str; 6] = ["smile", "grin", "o", "flat", "cat", "none"];
const EXTRAS: [&str; 9] = ["none", "halo", "antenna", "crown", "headphones", "leaf", "horns", "beanie", "bolt"];
const INK: &str = "#15131c";
const LINE: &str = r##"fill="none" stroke="#15131c" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round""##;
// seen on a white page and on a dark one
const TRIM: &str = "#5d566d";
const GOLD: &str = "#f3c64f";

/// FNV-1a over the name's characters: the same name always rolls the same spirit, here and in the web app.
fn hash(s: &str) -> u32 {
    s.chars().fold(2_166_136_261, |h, c| (h ^ u32::from(c)).wrapping_mul(16_777_619))
}

/// The code a name rolls.
#[must_use]
pub fn roll(seed: &str) -> String {
    let mut h = hash(seed);
    let mut pick = |list: &[&'static str]| -> (&'static str, u32) {
        let v = list[h as usize % list.len()];
        h = (h ^ (h >> 15)).wrapping_mul(2_246_822_507);
        (v, h)
    };
    let shape = pick(&SHAPES.map(|x| x.0)).0;
    let color = pick(&COLORS.map(|x| x.0)).0;
    let awake: Vec<&'static str> = EYES.into_iter().filter(|e| *e != "sleepy").collect();
    let eyes = pick(&awake).0;
    let (mouth, h) = pick(&MOUTHS);
    let extra = if h.is_multiple_of(3) { "none" } else { pick(&EXTRAS).0 };
    format!("{shape}.{color}.{eyes}.{mouth}.{extra}")
}

/// What a face is made of, each with what it can be, in the code's order.
#[must_use]
pub fn parts() -> [(&'static str, Vec<&'static str>); 5] {
    [
        ("Body", SHAPES.iter().map(|x| x.0).collect()),
        ("Colour", COLORS.iter().map(|x| x.0).collect()),
        ("Eyes", EYES.to_vec()),
        ("Mouth", MOUTHS.to_vec()),
        ("Wears", EXTRAS.to_vec()),
    ]
}

/// The code of the face shown: its own, or the one the name rolls.
#[must_use]
pub fn code(code: &str, name: &str) -> String {
    if is_code(code) { code.to_owned() } else { roll(name) }
}

/// The code with its `i`th part changed.
#[must_use]
pub fn with(code: &str, i: usize, to: &str) -> String {
    code.split('.').enumerate().map(|(n, w)| if n == i { to } else { w }).collect::<Vec<_>>().join(".")
}

/// A body colour as it's drawn.
#[must_use]
pub fn color(name: &str) -> rune::Color {
    let hex = COLORS.iter().find(|x| x.0 == name).map_or("#8d7ce6", |x| x.1);
    rune::Color::srgb(u32::from_str_radix(&hex[1..], 16).unwrap_or(0))
}

/// `shape.color.eyes.mouth.extra`, five words.
fn is_code(s: &str) -> bool {
    let bits: Vec<&str> = s.split('.').collect();
    bits.len() == 5 && bits.iter().all(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_lowercase()))
}

fn extra(kind: &str, t: i32, pale: &str, body: &str) -> String {
    match kind {
        "halo" => format!(r#"<ellipse cx="32" cy="{}" rx="10.5" ry="3.2" fill="none" stroke="{GOLD}" stroke-width="2.4"/>"#, t - 4),
        "antenna" => format!(
            r#"<path d="M32 {}V{}" stroke="{TRIM}" stroke-width="2" fill="none"/><circle cx="32" cy="{}" r="3" fill="{pale}" stroke="{TRIM}" stroke-width="1.6"/>"#,
            t + 1,
            t - 7,
            t - 9
        ),
        "crown" => format!(
            r#"<path d="M22.5 {}l2-9.5 4.5 5.5 3-8 3 8 4.5-5.5 2 9.5z" fill="{GOLD}" stroke="{TRIM}" stroke-width="1.2" stroke-linejoin="round"/>"#,
            t + 3
        ),
        "headphones" => format!(
            r#"<path d="M14.5 36C14.5 {0} 49.5 {0} 49.5 36" fill="none" stroke="{TRIM}" stroke-width="3" stroke-linecap="round"/><rect x="10" y="30" width="8" height="12" rx="3.5" fill="{TRIM}"/><rect x="46" y="30" width="8" height="12" rx="3.5" fill="{TRIM}"/>"#,
            t - 5
        ),
        "leaf" => format!(
            r##"<path d="M32 {}q0-5 2-8" fill="none" stroke="{TRIM}" stroke-width="2"/><path d="M34 {}c3-6 10-6 12-4-2 5-8 7-12 4z" fill="#7fc65a" stroke="{TRIM}" stroke-width="1.2"/>"##,
            t + 2,
            t - 6
        ),
        "horns" => format!(
            r#"<path d="M22 {0}c-5-3-6-9-3-13 1 4 3 6 7 8zM42 {0}c5-3 6-9 3-13-1 4-3 6-7 8z" fill="{body}" stroke="{TRIM}" stroke-width="1.3" stroke-linejoin="round"/>"#,
            t + 6
        ),
        "beanie" => format!(
            r##"<path d="M16 {0}c0-11 7-15 16-15s16 4 16 15z" fill="{TRIM}"/><path d="M15 {0}h34" stroke="{TRIM}" stroke-width="4" stroke-linecap="round" fill="none"/><circle cx="32" cy="{1}" r="3.6" fill="#fff" stroke="{TRIM}" stroke-width="1.2"/>"##,
            t + 11,
            t - 5
        ),
        "bolt" => format!(r#"<path d="M47 {}l-6 9h4.5l-2.5 7 7-10h-4.5z" fill="{GOLD}" stroke="{TRIM}" stroke-width="1.1"/>"#, t - 6),
        _ => String::new(),
    }
}

fn eyes(kind: &str, pale: &str) -> String {
    match kind {
        "happy" => format!(r#"<path d="M21.5 36q3.5-4.5 7 0M35.5 36q3.5-4.5 7 0" {LINE}/>"#),
        "wide" => format!(
            r##"<circle cx="25" cy="34.5" r="4.6" fill="#fff"/><circle cx="39" cy="34.5" r="4.6" fill="#fff"/><circle cx="25.6" cy="35" r="2.3" fill="{INK}"/><circle cx="39.6" cy="35" r="2.3" fill="{INK}"/>"##
        ),
        "sleepy" => format!(r#"<path d="M21.5 35h7M35.5 35h7" {LINE}/>"#),
        "visor" => format!(
            r#"<rect x="17.5" y="30.5" width="29" height="9" rx="4.5" fill="{INK}"/><rect x="20" y="33.6" width="7" height="2.8" rx="1.4" fill="{pale}"/>"#
        ),
        "wink" => format!(r#"<circle cx="25" cy="35" r="3.1" fill="{INK}"/><path d="M35.5 36q3.5-4 7 0" {LINE}/>"#),
        "spark" => format!(
            r#"<path d="M25 30.5l1.3 3.2 3.2 1.3-3.2 1.3-1.3 3.2-1.3-3.2-3.2-1.3 3.2-1.3zM39 30.5l1.3 3.2 3.2 1.3-3.2 1.3-1.3 3.2-1.3-3.2-3.2-1.3 3.2-1.3z" fill="{INK}"/>"#
        ),
        _ => format!(r#"<circle cx="25" cy="35" r="3.1" fill="{INK}"/><circle cx="39" cy="35" r="3.1" fill="{INK}"/>"#),
    }
}

fn mouth(kind: &str) -> String {
    match kind {
        "smile" => format!(r#"<path d="M28 43q4 4 8 0" {LINE}/>"#),
        "grin" => format!(r#"<path d="M27 42.5h10q-.8 5.5-5 5.5t-5-5.5z" fill="{INK}"/>"#),
        "o" => format!(r#"<circle cx="32" cy="44.5" r="2.3" fill="{INK}"/>"#),
        "cat" => format!(r#"<path d="M27 43q2.5 3 5 0 2.5 3 5 0" {LINE}/>"#),
        "flat" => format!(r#"<path d="M29 44.5h6" {LINE}/>"#),
        _ => String::new(),
    }
}

fn svg(code: &str) -> String {
    let mut bits = code.split('.');
    let mut next = || bits.next().unwrap_or_default();
    let (shape, color, eye, lips, on) = (next(), next(), next(), next(), next());
    let (_, top, path) = SHAPES.iter().find(|x| x.0 == shape).unwrap_or(&SHAPES[0]);
    let (_, body, pale) = COLORS.iter().find(|x| x.0 == color).unwrap_or(&COLORS[0]);
    let worn = extra(on, *top, pale, body);
    let behind = matches!(on, "antenna" | "leaf" | "horns");
    let mut out = format!(
        r#"<svg viewBox="0 -4 64 68"><defs><radialGradient id="g" cx="38%" cy="30%" r="72%"><stop offset="0" stop-color="{pale}"/><stop offset="1" stop-color="{body}"/></radialGradient></defs>"#
    );
    if behind {
        out.push_str(&worn);
    }
    let _ = write!(
        out,
        r##"<path d="{path}" fill="url(#g)"/><ellipse cx="24" cy="24" rx="5" ry="3" transform="rotate(-30 24 24)" fill="#fff" opacity=".5"/><ellipse cx="20" cy="41" rx="3" ry="1.8" fill="#ff8fa3" opacity=".6"/><ellipse cx="44" cy="41" rx="3" ry="1.8" fill="#ff8fa3" opacity=".6"/>{}{}"##,
        eyes(eye, pale),
        mouth(lips)
    );
    if !behind {
        out.push_str(&worn);
    }
    out.push_str("</svg>");
    out
}

thread_local! {
    static MADE: RefCell<HashMap<String, &'static Icon>> = RefCell::new(HashMap::new());
}

/// The face for a code, or for the name when there is none. Made once per code and kept: a crew has a handful, and
/// Rune's icons live as long as the app.
#[must_use]
pub fn face(code: &str, name: &str) -> &'static Icon {
    let code = if is_code(code) { code.to_owned() } else { roll(name) };
    MADE.with(|m| {
        *m.borrow_mut().entry(code).or_insert_with_key(|c| {
            let icon = Icon::svg(Box::leak(format!("spirit-{c}").into_boxed_str()), Box::leak(svg(c).into_boxed_str()));
            Box::leak(Box::new(icon))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{face, is_code, roll};

    #[test]
    fn a_name_always_rolls_the_same_face_and_a_code_is_drawn_as_it_is() {
        assert_eq!(roll("Fixer"), roll("Fixer"));
        assert!(is_code(&roll("Reviewer")));
        assert!(is_code("flame.teal.dots.smile.none") && !is_code("🦊") && !is_code(""));
        assert!(std::ptr::eq(face("flame.teal.dots.smile.none", "x"), face("flame.teal.dots.smile.none", "y")));
        assert!(std::ptr::eq(face("", "Docs"), face("🦊", "Docs")));
    }

    /// Worked out by the web app's own `rollSpirit`.
    #[test]
    fn a_roll_is_the_web_apps_roll() {
        for (name, code) in [
            ("Fixer", "drop.rose.dots.smile.headphones"),
            ("Reviewer", "star.indigo.dots.cat.leaf"),
            ("Zoé", "bean.orange.wink.none.beanie"),
            ("Nightly", "star.rose.wide.o.leaf"),
        ] {
            assert_eq!(roll(name), code);
        }
    }
}
