//! What a trusted plugin of yours makes the app look like (`contributes.partStyles`, ADR-0007). Its names are those of
//! wisp's first interface: the colours that have a twin here are taken, light and dark; anything else is left out, as a
//! browser leaves out what it doesn't know.

use rune::Color;
use serde_json::{Map, Value, json};

use crate::link::{For, Then};
use crate::state::App;
use crate::theme::Theme;

/// A colour as a stylesheet writes it: `#rgb` to `#rrggbbaa`, `rgb()`, `rgba()`, black and white. None: not one.
fn color(v: &Value) -> Option<Color> {
    let t = v.as_str()?.trim().to_lowercase();
    match t.as_str() {
        "white" => return rune::hex("#ffffff"),
        "black" => return Some(Color::BLACK),
        _ => {}
    }
    if t.starts_with('#') {
        return rune::hex(&t);
    }
    let inside = t.strip_prefix("rgba(").or_else(|| t.strip_prefix("rgb("))?.strip_suffix(')')?;
    let n: Vec<f32> = inside.split([',', ' ', '/']).filter(|x| !x.is_empty()).map(str::parse).collect::<Result<_, _>>().ok()?;
    let [r, g, b, rest @ ..] = &n[..] else { return None };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // held to a byte
    let two = |x: &f32| format!("{:02x}", x.clamp(0.0, 255.0).round() as u8);
    let c = rune::hex(&format!("#{}{}{}", two(r), two(g), two(b)))?;
    Some(rest.first().map_or(c, |a| c.alpha(a.clamp(0.0, 1.0))))
}

/// White or black words, whichever can be read on this.
fn on(c: Color) -> Color {
    let l = |x: f32| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
    let light = 0.2126f32.mul_add(l(c.r), 0.7152f32.mul_add(l(c.g), 0.0722 * l(c.b)));
    if light > 0.179 { Color::BLACK } else { Color::WHITE }
}

fn wear(t: &mut Theme, map: &Map<String, Value>) {
    let root = map.get(":root").and_then(Value::as_object);
    let get = |k: &str| root.and_then(|r| r.get(k)).and_then(color);
    let put = |to: &mut Color, names: &[&str]| {
        if let Some(c) = names.iter().find_map(|k| get(k)) {
            *to = c;
        }
    };
    put(&mut t.bg, &["--bg"]);
    put(&mut t.side, &["--rail", "--panel"]);
    put(&mut t.up, &["--bg-2", "--surface"]);
    put(&mut t.hov, &["--surface-2", "--fill"]);
    put(&mut t.line, &["--line"]);
    put(&mut t.mut_, &["--muted"]);
    put(&mut t.run, &["--accent-ink", "--accent"]);
    put(&mut t.fin, &["--good", "--add"]);
    put(&mut t.bad, &["--bad", "--del"]);
    put(&mut t.ask, &["--warn"]);
    if let Some(c) = get("--ink") {
        (t.ink, t.main) = (c, c);
        t.on_main = t.bg;
    }
    if let Some(c) = get("--accent") {
        t.main = c;
        t.on_main = get("--on-accent").unwrap_or_else(|| on(c));
    }
    let send = map.get("composer.send").and_then(Value::as_object);
    let of = |k: &str| send.and_then(|x| x.get(k)).and_then(color);
    if let Some(c) = of("background").or_else(|| of("background-color")) {
        t.send = Some((c, of("color").unwrap_or_else(|| on(c))));
    }
}

/// The app's colours with what these plugins set, one after the other.
#[must_use]
pub fn worn(dark: bool, styles: &Value) -> Theme {
    let mut t = Theme::of(dark);
    for p in styles.as_array().into_iter().flatten() {
        let Some(all) = p.get("partStyles").and_then(Value::as_object) else { continue };
        wear(&mut t, all);
        if let Some(own) = all.get(if dark { "@dark" } else { "@light" }).and_then(Value::as_object) {
            wear(&mut t, own);
        }
    }
    t
}

impl App {
    /// One was switched, trusted, put in or taken out, here or from another window.
    pub fn plugins_changed(&mut self) {
        self.read_worn();
        if self.page == crate::state::Page::Settings(crate::settings::Part::Plugins) {
            self.ask_plugins();
        }
    }

    /// The look the trusted plugins that are on give it. A wisp that can't say leaves it as it is.
    pub fn read_worn(&mut self) {
        let then = Then::new(|a: &mut Self, r: Result<Value, String>| {
            if let Ok(v) = r {
                a.worn = [worn(false, &v), worn(true, &v)];
            }
        });
        self.link.cmd("plugins.styles", json!({}), For::Then(then));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{color, on, worn};
    use crate::theme::Theme;
    use rune::Color;
    use serde_json::json;

    fn pink() -> serde_json::Value {
        json!([{ "plugin": "user.pink", "partStyles": {
            ":root": { "--accent": "#d6336c" }, "composer.send": { "background": "#d6336c", "color": "#ffffff", "border-radius": "9px" },
            "@dark": { ":root": { "--accent": "#ff7aa8" }, "composer.send": { "background": "#ff7aa8", "color": "#1a1a1a" } } } }])
    }

    #[test]
    fn a_theme_colours_what_has_a_twin_here_light_and_dark() {
        let (l, d) = (worn(false, &pink()), worn(true, &pink()));
        assert_eq!(l.main, rune::hex("#d6336c").unwrap());
        assert_eq!(l.send, Some((l.main, Color::WHITE)));
        assert_eq!((d.main, d.on_main), (rune::hex("#ff7aa8").unwrap(), Color::BLACK));
        assert_eq!(d.send.unwrap().1, rune::hex("#1a1a1a").unwrap());
        // the rest is as it was
        assert_eq!((l.bg, l.ink), (Theme::of(false).bg, Theme::of(false).ink));
    }

    #[test]
    fn what_isnt_a_colour_is_left_out() {
        for bad in ["linear-gradient(red, blue)", "var(--x)", "rgb(1, 2)", "rgb(a, b, c)", "", "#12"] {
            assert_eq!(color(&json!(bad)), None, "{bad}");
        }
        assert_eq!(color(&json!("rgb(255 0 0)")), rune::hex("#ff0000"));
        assert_eq!(color(&json!("rgba(0, 0, 0, 0.5)")), Some(Color::BLACK.alpha(0.5)));
        for none in [json!(null), json!([]), json!([{ "plugin": "user.x" }]), json!([{ "partStyles": { ":root": 3 } }])] {
            assert_eq!(worn(true, &none).main, Theme::of(true).main);
        }
    }

    #[test]
    fn words_on_a_colour_can_be_read() {
        assert_eq!(on(rune::hex("#ffe066").unwrap()), Color::BLACK);
        assert_eq!(on(rune::hex("#4b1d80").unwrap()), Color::WHITE);
    }
}
