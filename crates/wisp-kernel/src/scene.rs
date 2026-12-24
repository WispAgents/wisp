//! `contributes.look.scenes` (ADR-0234): what a look draws under the words of a part of the app: a gradient, a picture of
//! the plugin's own, or a shader. A gradient and a picture are values, checked here, and need no trust. A shader is code
//! on the graphics card: it's held back until the plugin is trusted ([`without_shaders`]).
//!
//! Words stay readable. Every colour a gradient passes, mixed with what's under it at its strength, keeps the contrast the
//! look's own colours must have: more is refused here, with how much holds. A picture's and a shader's colours aren't known
//! before they're drawn, so the app holds each of their pixels to the same contrast as it draws it, at any strength. With
//! no strength given a gradient gets the most that holds, and a picture what would hold if it were pure black and white.

use serde_json::{Map, Value};

use crate::look::{Colours, READ, light, rgb};

/// Where a scene can be: New task, every page, the sidebar, the prompt box and its Send button. New task's own is drawn
/// there in place of the one every page has.
pub const SURFACES: [&str; 5] = ["home", "page", "sidebar", "box", "send"];
/// The shapes of a gradient.
pub const SHAPES: [&str; 3] = ["linear", "radial", "conic"];
/// How a gradient or a picture moves. A shader has the time and moves by itself.
pub const MOTIONS: [&str; 4] = ["still", "drift", "breathe", "turn"];
/// A gradient's colours, at least and at most.
pub const STOPS: (usize, usize) = (2, 8);
/// How long one round of a motion takes, in seconds. Under four it would flicker.
pub const PERIOD: (f64, f64) = (4.0, 600.0);
/// How wide one tile of a picture is, in points.
pub const TILE: (f64, f64) = (16.0, 1200.0);
/// The pictures the app reads.
pub const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

const GRADIENT: [&str; 7] = ["gradient", "stops", "angle", "center", "motion", "period", "strength"];
const IMAGE: [&str; 6] = ["image", "fit", "size", "motion", "period", "strength"];
const SHADER: [&str; 3] = ["shader", "image", "strength"];
const SIDES: [&str; 2] = ["light", "dark"];

type Out = Vec<(String, String)>;

/// The colour of the app a scene lies on.
fn under(surface: &str) -> &'static str {
    match surface {
        "sidebar" => "sidebar",
        "box" => "raised",
        "send" => "accent",
        _ => "background",
    }
}

/// Whether what's read on this surface still is, with these colours over it at `strength`.
fn holds(surface: &str, own: &Colours, over: &[[u8; 3]], strength: f64) -> bool {
    let on = under(surface);
    let Some(ground) = own.get(on).and_then(|c| rgb(c)) else { return false };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // held to a byte
    let mix = |c: [u8; 3]| {
        let one =
            |i: usize| (f64::from(c[i]) - f64::from(ground[i])).mul_add(strength, f64::from(ground[i])).round().clamp(0.0, 255.0) as u8;
        light([one(0), one(1), one(2)])
    };
    let all: Vec<f64> = std::iter::once(ground).chain(over.iter().copied()).map(mix).collect();
    READ.iter().filter(|r| r.1 == on).all(|(words, _, least)| {
        let Some(ink) = own.get(*words).and_then(|c| rgb(c)).map(light) else { return true };
        // between a colour darker than the words and one lighter there's one that hides them: all stay on one side
        let side = light(ground) > ink;
        all.iter().all(|l| (l.max(ink) + 0.05) / (l.min(ink) + 0.05) >= *least && (*l > ink) == side)
    })
}

/// The most of these colours, from 0 to 1 in hundredths, that leaves the words readable.
pub fn most(surface: &str, own: &Colours, over: &[[u8; 3]]) -> f64 {
    (1..=100u8).map(|n| f64::from(n) / 100.0).take_while(|s| holds(surface, own, over, *s)).last().unwrap_or(0.0)
}

/// A file in the plugin's own folder, by a plain way to it.
fn file_ok(v: Option<&Value>, ends: &[&str]) -> bool {
    let Some(p) = v.and_then(Value::as_str) else { return false };
    let path = std::path::Path::new(p);
    p.len() <= 200
        && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'))
        && path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
        && path.extension().and_then(|e| e.to_str()).is_some_and(|e| ends.contains(&e.to_ascii_lowercase().as_str()))
}

fn number(o: &Map<String, Value>, k: &str, (from, to): (f64, f64), at: &str, out: &mut Out) {
    if o.get(k).is_some_and(|v| v.as_f64().is_none_or(|n| !(from..=to).contains(&n))) {
        out.push((format!("{at}.{k}"), format!("must be a number from {from} to {to}")));
    }
}

fn one_of(o: &Map<String, Value>, k: &str, all: &[&str], at: &str, out: &mut Out) {
    if o.get(k).is_some_and(|v| v.as_str().is_none_or(|s| !all.contains(&s))) {
        out.push((format!("{at}.{k}"), format!("must be one of {}", all.join(", "))));
    }
}

/// A gradient's colours, or None with why in `out`.
fn stops(o: &Map<String, Value>, at: &str, out: &mut Out) -> Option<Vec<[u8; 3]>> {
    let list = o.get("stops").and_then(Value::as_array).filter(|l| (STOPS.0..=STOPS.1).contains(&l.len()));
    let mut last = 0.0;
    let read = list.and_then(|l| {
        l.iter()
            .map(|s| {
                let [c, n] = s.as_array()?.as_slice() else { return None };
                let n = n.as_f64().filter(|n| (last..=1.0).contains(n))?;
                last = n;
                rgb(c.as_str()?)
            })
            .collect::<Option<Vec<_>>>()
    });
    if read.is_none() {
        let why = format!(
            "must be {} to {} of [\"#rrggbb\", place], each place from 0 to 1 and none before the one it follows",
            STOPS.0, STOPS.1
        );
        out.push((format!("{at}.stops"), why));
    }
    read
}

/// Every colour a gradient passes: halfway between two that can be read there may be one that can't, so the way from each
/// to the next is looked at in eighths. The app does the same (`apps/native/src/scene.rs`).
pub fn passed(stops: &[[u8; 3]]) -> Vec<[u8; 3]> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // between two bytes
    let one = |a: u8, b: u8, k: f64| (f64::from(b) - f64::from(a)).mul_add(k, f64::from(a)).round() as u8;
    let mut out: Vec<[u8; 3]> =
        stops.windows(2).flat_map(|w| (0..8u8).map(|n| [0, 1, 2].map(|i| one(w[0][i], w[1][i], f64::from(n) / 8.0)))).collect();
    out.extend(stops.last());
    out
}

/// The scene itself: what's wrong with its values, and for a gradient the colours it can put under words.
fn values(o: &Map<String, Value>, at: &str, out: &mut Out) -> Option<Vec<[u8; 3]>> {
    let had = out.len();
    let (keys, what): (&[&str], _) = match (o.contains_key("gradient"), o.contains_key("shader"), o.contains_key("image")) {
        (true, false, false) => (&GRADIENT, "a gradient"),
        (false, true, _) => (&SHADER, "a shader"),
        (false, false, true) => (&IMAGE, "a picture"),
        _ => {
            out.push((at.to_owned(), "must have one of gradient, image or shader (a shader may have an image too)".into()));
            return None;
        }
    };
    for k in o.keys().filter(|k| !keys.contains(&k.as_str())) {
        out.push((format!("{at}.{k}"), format!("isn't part of {what} (it has {})", keys.join(", "))));
    }
    number(o, "angle", (-360.0, 360.0), at, out);
    number(o, "period", PERIOD, at, out);
    number(o, "size", TILE, at, out);
    number(o, "strength", (0.0, 1.0), at, out);
    one_of(o, "gradient", &SHAPES, at, out);
    one_of(o, "motion", &MOTIONS, at, out);
    one_of(o, "fit", &["fill", "tile"], at, out);
    if o.contains_key("image") && !file_ok(o.get("image"), &PICTURES) {
        out.push((
            format!("{at}.image"),
            format!("must be a picture in the plugin's own folder ({}), like \"art/sky.png\"", PICTURES.join(", ")),
        ));
    }
    if o.contains_key("shader") && !file_ok(o.get("shader"), &["wgsl"]) {
        out.push((format!("{at}.shader"), "must be a .wgsl file in the plugin's own folder, like \"sky.wgsl\"".into()));
    }
    let middle =
        |v: &Value| v.as_array().is_some_and(|a| a.len() == 2 && a.iter().all(|n| n.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n))));
    if o.get("center").is_some_and(|v| !middle(v)) {
        out.push((format!("{at}.center"), "must be [x, y], each from 0 to 1".into()));
    }
    let over = if o.contains_key("gradient") { passed(&stops(o, at, out)?) } else { return None };
    (out.len() == had).then_some(over)
}

fn scene(v: &Value, at: &str, surface: &str, sides: &[&str], own: &dyn Fn(&str) -> Colours, out: &mut Out) {
    let Some(o) = v.as_object() else { return out.push((at.to_owned(), "must be an object".into())) };
    let Some(over) = values(o, at, out) else { return };
    let Some(strength) = o.get("strength").and_then(Value::as_f64) else { return };
    // the same for both sides is said once, with the lower of the two
    let worst = sides.iter().map(|s| (*s, most(surface, &own(s), &over))).min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((side, most)) = worst.filter(|w| strength > w.1) else { return };
    out.push((
        format!("{at}.strength"),
        format!("{strength} hides the words on it when it's {side}: its colours go up to {most} there. Leave strength out for the most that can be read"),
    ));
}

/// Every problem with the scenes, as (where, why). `own`: the app's colours on a side, with the look's over them.
pub fn check(v: &Value, own: &dyn Fn(&str) -> Colours, out: &mut Out) {
    let Some(all) = v.as_object() else {
        return out.push((".scenes".into(), format!("must map a part of the app ({}) to what's drawn on it", SURFACES.join(", "))));
    };
    for (surface, v) in all {
        let at = format!(".scenes.{surface}");
        if !SURFACES.contains(&surface.as_str()) {
            out.push((at, format!("isn't a part a scene can be on (only {})", SURFACES.join(", "))));
            continue;
        }
        match v.as_object().filter(|o| SIDES.iter().any(|s| o.contains_key(*s))) {
            Some(o) => {
                for (k, v) in o {
                    match SIDES.iter().find(|s| *s == k) {
                        Some(side) => scene(v, &format!("{at}.{side}"), surface, &[side], own, out),
                        None => out.push((format!("{at}.{k}"), "stands beside light or dark: put it in both".into())),
                    }
                }
            }
            None => scene(v, &at, surface, &SIDES, own, out),
        }
    }
}

/// Each scene there is: the part it's on, the side it's for (None: both), and itself.
fn each(scenes: &Value) -> Vec<(&'static str, Option<&'static str>, &Value)> {
    let mut out = Vec::new();
    for surface in SURFACES {
        let Some(v) = scenes.get(surface) else { continue };
        let sides: Vec<_> = SIDES.into_iter().filter_map(|s| Some((surface, Some(s), v.get(s)?))).collect();
        if sides.is_empty() { out.push((surface, None, v)) } else { out.extend(sides) }
    }
    out
}

/// The files of its own a look's scenes are drawn from, each once.
pub fn files(look: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, _, v) in look.get("scenes").map(each).unwrap_or_default() {
        for (k, ends) in [("shader", &["wgsl"][..]), ("image", &PICTURES[..])] {
            if file_ok(v.get(k), ends)
                && let Some(p) = v.get(k).and_then(Value::as_str).filter(|p| !out.iter().any(|o| o == p))
            {
                out.push(p.to_owned());
            }
        }
    }
    out
}

/// Whether one of those files is a shader, not a picture.
pub fn is_shader(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("wgsl"))
}

/// The look as one nobody trusted gives it: without its shaders.
pub fn without_shaders(look: &Value) -> Value {
    let mut look = look.clone();
    if let Some(all) = look.get_mut("scenes").and_then(Value::as_object_mut) {
        for v in all.values_mut().filter_map(Value::as_object_mut) {
            v.retain(|k, x| !SIDES.contains(&k.as_str()) || x.get("shader").is_none());
        }
        all.retain(|_, v| v.get("shader").is_none() && v.as_object().is_none_or(|o| !o.is_empty()));
    }
    look
}

/// What the scenes do, in plain words, one line each.
pub fn words(scenes: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let all = each(scenes);
    for (surface, side, v) in &all {
        let place = match *surface {
            "home" => "on New task",
            "page" => "behind every page",
            "sidebar" => "in the sidebar",
            "box" => "in the prompt box",
            _ => "on the Send button",
        };
        let moves = v.get("motion").and_then(Value::as_str).is_some_and(|m| m != "still");
        let what = match (v.get("shader").is_some(), v.get("gradient").is_some(), moves) {
            (true, ..) => "A picture drawn by its own code",
            (_, true, true) => "A moving gradient",
            (_, true, false) => "A gradient",
            (_, _, true) => "A moving picture",
            _ => "A picture",
        };
        let once = if v.get("shader").is_some() { ", once you trust it in Settings, Plugins" } else { "" };
        let when =
            side.filter(|_| all.iter().filter(|a| a.0 == *surface).count() == 1).map_or(String::new(), |s| format!(" when it's {s}"));
        let line = format!("{what} {place}{when}{once}");
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::look;

    fn wrong(scenes: &Value) -> Vec<(String, String)> {
        look::check(&json!({ "scenes": scenes }))
    }

    #[test]
    fn a_scene_is_a_gradient_a_picture_or_a_shader_on_a_part_of_the_app() {
        let stops = json!([["#e8f0ff", 0], ["#ffffff", 0.5], ["#fff0f4", 1]]);
        for fine in [
            json!({ "home": { "light": { "gradient": "linear", "angle": 120, "stops": stops, "motion": "drift", "period": 24, "strength": 0.6 } } }),
            json!({ "page": { "gradient": "radial", "center": [0.5, 0], "stops": stops } }),
            json!({ "sidebar": { "image": "art/paper.webp", "fit": "tile", "size": 200 } }),
            json!({ "box": { "shader": "sky.wgsl", "image": "stars.png" } }),
            json!({ "send": { "gradient": "conic", "stops": stops } }),
        ] {
            assert_eq!(wrong(&fine), [], "{fine}");
        }
    }

    #[test]
    fn what_isnt_one_is_refused_with_where() {
        let g = |more: Value| {
            let mut v = json!({ "gradient": "linear", "stops": [["#ffffff", 0], ["#000000", 1]] });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            json!({ "home": v })
        };
        for (bad, at) in [
            (json!([]), ".scenes"),
            (json!({ "header": { "image": "a.png" } }), ".scenes.header"),
            (json!({ "home": {} }), ".scenes.home"),
            (json!({ "home": 3 }), ".scenes.home"),
            (json!({ "home": { "dark": { "image": "a.png" }, "strength": 1 } }), ".scenes.home.strength"),
            (g(json!({ "image": "a.png" })), ".scenes.home"),
            (g(json!({ "gradient": "mesh" })), ".scenes.home.gradient"),
            (g(json!({ "stops": [["#ffffff", 0]] })), ".scenes.home.stops"),
            (g(json!({ "stops": [["#ffffff", 0.5], ["#000000", 0.2]] })), ".scenes.home.stops"),
            (g(json!({ "stops": [["red", 0], ["#000000", 1]] })), ".scenes.home.stops"),
            (g(json!({ "stops": [["#ffffff", 0], ["#000000", 1.5]] })), ".scenes.home.stops"),
            (g(json!({ "motion": "spin" })), ".scenes.home.motion"),
            (g(json!({ "period": 0.1 })), ".scenes.home.period"),
            (g(json!({ "center": [2, 0] })), ".scenes.home.center"),
            (g(json!({ "blur": 3 })), ".scenes.home.blur"),
            (json!({ "home": { "image": "../secret.png" } }), ".scenes.home.image"),
            (json!({ "home": { "image": "/etc/x.png" } }), ".scenes.home.image"),
            (json!({ "home": { "image": "a/../../x.png" } }), ".scenes.home.image"),
            (json!({ "home": { "image": "logo.svg" } }), ".scenes.home.image"),
            (json!({ "home": { "image": "https://x.dev/a.png" } }), ".scenes.home.image"),
            (json!({ "home": { "shader": "a.js" } }), ".scenes.home.shader"),
            (json!({ "home": { "shader": "a.wgsl", "motion": "drift" } }), ".scenes.home.motion"),
        ] {
            assert!(wrong(&bad).iter().any(|w| w.0 == at), "{bad}: {:?}", wrong(&bad));
        }
    }

    #[test]
    fn words_stay_readable_and_the_most_that_holds_is_said() {
        let full = json!({ "home": { "gradient": "linear", "stops": [["#ff0066", 0], ["#0033ff", 1]], "strength": 1 } });
        let bad = wrong(&full);
        assert!(bad.len() == 1 && bad[0].0 == ".scenes.home.strength", "{bad:?}");
        let n: f64 = bad[0].1.split("up to ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!(n > 0.02 && n < 0.6, "{n}");
        let mut ok = full.clone();
        ok["home"]["strength"] = json!(n);
        assert_eq!(wrong(&ok), []);
        ok["home"]["strength"] = json!(n + 0.01);
        assert_eq!(wrong(&ok).len(), 1);
        // a picture's colours aren't known here: the app holds each of its points as it draws it
        for v in [json!({ "image": "a.png", "strength": 0.9 }), json!({ "shader": "a.wgsl", "strength": 1 })] {
            assert_eq!(wrong(&json!({ "home": v })), []);
        }
    }

    #[test]
    fn colours_on_both_sides_of_the_words_are_refused_though_each_can_be_read() {
        // grey words can be read on white and on black, and on nothing between
        let own: Colours = [("background", "#ffffff"), ("text", "#757575")].map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        assert!(!holds("home", &own, &[[0; 3], [255; 3]], 1.0));
        assert!(holds("home", &own, &[[255; 3]], 1.0));
    }

    #[test]
    fn an_untrusted_look_has_no_shader_and_its_files_are_known() {
        let l = json!({ "rows": "roomy", "scenes": {
            "home": { "light": { "shader": "a.wgsl", "image": "x.png" }, "dark": { "image": "x.png" } },
            "page": { "shader": "a.wgsl" }, "box": { "dark": { "shader": "b.wgsl" } } } });
        assert_eq!(files(&l), ["a.wgsl", "x.png", "b.wgsl"]);
        assert!(files(&l).iter().any(|f| is_shader(f)));
        let safe = without_shaders(&l);
        assert_eq!(safe, json!({ "rows": "roomy", "scenes": { "home": { "dark": { "image": "x.png" } } } }));
        assert!(!files(&safe).iter().any(|f| is_shader(f)));
    }

    #[test]
    fn it_says_what_it_draws_and_where() {
        let g = json!({ "gradient": "linear", "motion": "drift" });
        let w = words(
            &json!({ "home": g, "box": { "dark": { "gradient": "radial" } }, "sidebar": { "light": { "image": "a.png" }, "dark": { "image": "b.png" } }, "page": { "shader": "a.wgsl" } }),
        );
        assert_eq!(
            w,
            [
                "A moving gradient on New task",
                "A picture drawn by its own code behind every page, once you trust it in Settings, Plugins",
                "A picture in the sidebar",
                "A gradient in the prompt box when it's dark",
            ]
        );
    }

    /// The app works out the same strengths for the colours it wears (its own test reads this file).
    #[test]
    fn the_strengths_the_app_must_agree_on() {
        let sets: [(&str, Vec<[u8; 3]>); 4] = [
            ("any", vec![[0; 3], [255; 3]]),
            ("pale", passed(&[[219, 231, 255], [255, 255, 255], [255, 227, 236]])),
            ("deep", passed(&[[27, 35, 80], [13, 13, 16], [58, 23, 52]])),
            ("loud", passed(&[[255, 0, 102], [0, 51, 255]])),
        ];
        let mut got = Map::new();
        for surface in SURFACES {
            for side in SIDES {
                for (name, over) in &sets {
                    got.insert(format!("{surface} {side} {name}"), json!(most(surface, &crate::look::base(side), over)));
                }
            }
        }
        let at = concat!(env!("CARGO_MANIFEST_DIR"), "/src/scene-most.json");
        if std::env::var_os("WISP_UPDATE_GOLDENS").is_some() {
            std::fs::write(at, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        }
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(at).unwrap()).unwrap();
        assert_eq!(kept, Value::Object(got));
    }
}
