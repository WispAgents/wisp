//! What the app does with a theme written for wisp's older web interface (`contributes.partStyles`): it reads a few flat
//! colours of it, and the check says of everything else that it changes nothing there, and what to write instead.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde_json::Value;

pub const READ_JSON: &str = include_str!("../data/read-styles.json");
static READ: LazyLock<BTreeMap<String, Vec<String>>> = LazyLock::new(|| serde_json::from_str(READ_JSON).unwrap_or_default());

/// The part names the app reads, each with what it reads of it.
pub fn read() -> &'static BTreeMap<String, Vec<String>> {
    &READ
}

/// Whether the app can read this as one colour: `#rgb` to `#rrggbbaa`, `rgb()`, `rgba()`, black, white.
fn flat(v: &Value) -> bool {
    let t = v.as_str().unwrap_or_default().trim().to_lowercase();
    let hex = t.strip_prefix('#').is_some_and(|h| matches!(h.len(), 3 | 4 | 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()));
    hex || t == "white" || t == "black" || (t.starts_with("rgb") && t.ends_with(')') && !t.contains("var("))
}

/// What to write in a look instead of this.
fn instead(part: &str, key: &str, v: &str) -> &'static str {
    if v.contains("gradient") || v.contains("url(") || key.contains("animation") || key.contains("image") {
        return match part {
            "composer.send" => "look.scenes.send",
            p if p.starts_with("composer") => "look.scenes.box",
            p if p.starts_with("sidebar") || p.starts_with("shell.side") => "look.scenes.sidebar",
            _ => "look.scenes (home, page, sidebar, box, send)",
        };
    }
    match key {
        "font-family" | "--font" | "--sans" => "look.font",
        "border-radius" | "--r" | "--radius" => "look.corners",
        "padding" | "height" | "min-height" => "look.rows",
        "display" => "look.hide",
        _ => "look.light and look.dark",
    }
}

fn one(part: &str, props: &Value, at: &str, out: &mut Vec<String>) {
    let known = read().get(part);
    for (k, v) in props.as_object().into_iter().flatten() {
        let text = v.as_str().unwrap_or_default();
        let why = match known {
            Some(all) if all.contains(k) && flat(v) => continue,
            Some(all) if all.contains(k) => "is not one flat colour",
            _ => "is not something it reads",
        };
        out.push(format!("{at}.{part}.{k}: the app ignores this, it {why}. Use {} instead", instead(part, k, text)));
    }
}

/// Everything in a theme the app wouldn't draw, one line each.
pub fn ignored(styles: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for (part, props) in styles.as_object().into_iter().flatten() {
        if part.starts_with('@') {
            for (p, x) in props.as_object().into_iter().flatten() {
                one(p, x, &format!("partStyles.{part}"), &mut out);
            }
        } else {
            one(part, props, "partStyles", &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn nothing_the_app_ignores_goes_unsaid_and_what_it_reads_isnt_named() {
        let got = ignored(&json!({
            ":root": { "--accent": "#d6336c", "--shadow": "0 0 3px red" },
            "composer.send": { "background": "linear-gradient(red, blue)", "color": "#fff" },
            "home": { "background": "#ffffff" },
            "@dark": { "composer.box": { "border-radius": "2px" }, ":root": { "--ink": "rgb(1, 2, 3)" } }
        }));
        assert_eq!(got.len(), 4, "{got:?}");
        assert!(got.iter().any(|l| l.contains("composer.send.background") && l.contains("look.scenes.send")), "{got:?}");
        assert!(got.iter().any(|l| l.starts_with("partStyles.@dark.composer.box.border-radius") && l.contains("look.corners")), "{got:?}");
        assert_eq!(ignored(&json!(null)), Vec::<String>::new());
        assert_eq!(read().len(), 2, "read-styles.json reads");
    }
}
