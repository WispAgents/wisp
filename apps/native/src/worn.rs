//! What a trusted plugin of yours makes the app look like (`contributes.partStyles`, ADR-0007). Its names are those of
//! wisp's first interface: the colours that have a twin here are taken, light and dark; anything else is left out, as a
//! browser leaves out what it doesn't know.

use rune::Color;
use serde_json::{Map, Value, json};

use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::App;
use crate::theme::{Ground, Theme};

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

/// The colours a look sets (`contributes.look`), for the side `t` is.
pub fn look(t: &mut Theme, look: &Value) {
    let Some(own) = look.get(if t.dark { "dark" } else { "light" }) else { return };
    let put = |k: &str, to: &mut Color| {
        if let Some(c) = own.get(k).and_then(color) {
            *to = c;
        }
    };
    put("background", &mut t.bg);
    put("sidebar", &mut t.side);
    put("raised", &mut t.up);
    put("hover", &mut t.hov);
    put("line", &mut t.line);
    put("text", &mut t.ink);
    put("quiet", &mut t.mut_);
    put("accent", &mut t.main);
    put("onAccent", &mut t.on_main);
    put("working", &mut t.run);
    put("good", &mut t.fin);
    put("bad", &mut t.bad);
    put("waiting", &mut t.ask);
}

/// What a look says besides its colours.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub font: String,
    /// how much taller a row is than wisp's own
    pub rows: f32,
    /// how round a corner of 8 is
    pub corners: f32,
    pub hide: Vec<String>,
    pub order: Vec<String>,
    /// the line at the top of New task
    pub title: String,
    /// the prompt box
    pub prompt: crate::box_shape::BoxShape,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            font: String::new(),
            rows: 0.0,
            corners: 8.0,
            hide: Vec::new(),
            order: Vec::new(),
            title: String::new(),
            prompt: crate::box_shape::BoxShape::default(),
        }
    }
}

impl Shape {
    /// This one with what `look` says over it.
    #[must_use]
    pub fn with(&self, look: &Value) -> Self {
        let mut s = self.clone();
        if let Some(f) = look.get("font").and_then(Value::as_str) {
            f.clone_into(&mut s.font);
        }
        if let Some(t) = look.get("title").and_then(Value::as_str) {
            t.trim().clone_into(&mut s.title);
        }
        if let Some(r) = look.get("rows").and_then(Value::as_str) {
            s.rows = match r {
                "tight" => -4.0,
                "roomy" => 8.0,
                _ => 0.0,
            };
        }
        #[allow(clippy::cast_possible_truncation)] // 0 to 16
        if let Some(c) = look.get("corners").and_then(Value::as_f64) {
            s.corners = c.clamp(0.0, 16.0) as f32;
        }
        if let Some(b) = look.get("box") {
            s.prompt.wear(b);
        }
        let list = |k: &str| {
            let v = look.get(k)?.as_array()?;
            Some(v.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect::<Vec<_>>())
        };
        if let Some(h) = list("hide") {
            s.hide = h;
        }
        if let Some(o) = list("order") {
            s.order = o;
        }
        s
    }

    #[must_use]
    pub fn letters(&self) -> rune::Family {
        family(&self.font)
    }
}

/// The letters a look names.
#[must_use]
pub fn family(font: &str) -> rune::Family {
    match font {
        "" | "system" => rune::Family::Sans,
        "serif" => rune::Family::Named("New York, Iowan Old Style, Georgia, Cambria, Noto Serif, serif"),
        "mono" => rune::Family::Mono,
        own => rune::Family::intern(own),
    }
}

/// One of the app's colours by the name a look has for it, or one of its own.
#[must_use]
pub fn named(t: &Theme, name: &str) -> Option<Color> {
    Some(match name {
        "background" => t.bg,
        "sidebar" => t.side,
        "raised" => t.up,
        "hover" => t.hov,
        "line" => t.line,
        "text" => t.ink,
        "quiet" => t.mut_,
        "accent" => t.main,
        "onAccent" => t.on_main,
        "working" => t.run,
        "good" => t.fin,
        "bad" => t.bad,
        "waiting" => t.ask,
        own => return rune::hex(own).filter(|_| own.starts_with('#')),
    })
}

/// A theme's colours with what these plugins set, one after the other.
#[must_use]
pub fn worn(theme: Theme, styles: &Value) -> Theme {
    let dark = theme.dark;
    let mut t = theme;
    for p in styles.as_array().into_iter().flatten() {
        if let Some(l) = p.get("look") {
            // one look's colours were read together: two looks', or a look's
            // over a theme's, would mix into words nobody checked, so the last one's stand on wisp's own
            if l.get(if dark { "dark" } else { "light" }).is_some() {
                t = Theme::of(dark);
            }
            look(&mut t, l);
        }
        let Some(all) = p.get("partStyles").and_then(Value::as_object) else { continue };
        wear(&mut t, all);
        if let Some(own) = all.get(if dark { "@dark" } else { "@light" }).and_then(Value::as_object) {
            wear(&mut t, own);
        }
    }
    // a page or a sidebar of a plugin's own colour is that colour
    if (t.bg, t.side) != (theme.bg, theme.side) {
        t.ground = Ground::Flat;
    }
    t
}

impl App {
    /// It's on, as far as what it shows says: its folder can't be read.
    #[must_use]
    pub fn wears(&self, plugin: &str) -> bool {
        self.change.styles.as_array().into_iter().flatten().chain(&self.change.drawn).any(|p| s(p, "plugin") == plugin)
    }

    /// One was switched, trusted, put in or taken out, here or from another window.
    pub fn plugins_changed(&mut self) {
        self.read_worn();
        // a card in sight says how it is now
        for o in self.change.offers.values_mut() {
            o.0.clear();
        }
        if let crate::state::Page::Task(id) = self.page.clone() {
            let its = self.turns_of(&id).iter().flat_map(|t| &t.blocks).filter(|b| s(b, "type") == "change");
            let its: std::collections::BTreeSet<String> = its.map(|b| s(b, "plugin").to_owned()).collect();
            for plugin in its {
                self.need_offer(&id, &plugin);
            }
        }
        if self.page == crate::state::Page::Settings(crate::settings::Part::Plugins) {
            self.ask_plugins();
        }
    }

    /// The look the trusted plugins that are on give it. A wisp that can't say leaves it as it is.
    pub fn read_worn(&mut self) {
        let then = Then::new(|a: &mut Self, r: Result<Value, String>| {
            if let Ok(v) = r {
                a.change.styles = v;
                a.scenes_again();
                a.dress();
            }
        });
        self.link.cmd("plugins.styles", json!({}), For::Then(then));
        let then = Then::new(|a: &mut Self, r: Result<Value, String>| {
            if let Ok(Value::Array(v)) = r {
                a.change.drawn = v;
                // what was turned off stops: its page then says so
                let on: Vec<String> = ["shell.side", "shell.toolbar", "shell.box"]
                    .iter()
                    .flat_map(|p| a.pieces_in(p))
                    .map(|u| s(u, "id").to_owned())
                    .collect();
                let places = [crate::state::Page::Settings(crate::settings::Part::Plugins), crate::state::Page::New];
                if !places.contains(&a.page) && a.pieces.iter().any(|p| !on.contains(&p.id)) {
                    a.pieces.clear();
                    a.change.open = None;
                }
                a.run_acts();
                a.pieces_kept();
                a.home_pieces();
                // a page opened by its address comes before what it draws
                if let crate::state::Page::Piece(id) = &a.page
                    && a.pieces.is_empty()
                {
                    let id = id.clone();
                    a.start_piece(&id, None);
                }
            }
        });
        self.link.cmd("plugins.ui", json!({}), For::Then(then));
    }

    /// The theme you picked, as this wisp has it, or as it's shown before it has said (`settings.theme`).
    pub fn themed(&mut self) {
        let name = self.conf(wisp_view::themes::THEME).as_str().unwrap_or(wisp_view::themes::OWN).to_owned();
        if name != self.theme {
            self.theme = name;
            self.dress();
            // the next window opens in it, before it has reached its wisp
            self.keep();
        }
    }

    /// The colours on the screen.
    #[must_use]
    pub fn now(&self) -> &Theme {
        &self.worn[usize::from(self.dark_now.get())]
    }

    /// Whether the window lets what's behind it through, as the theme on the screen asks.
    pub fn clear_window(&mut self, tx: &mut rune::Tx) {
        let clear = matches!(self.now().ground, Ground::Glass { .. });
        if clear != self.clear {
            tx.set_window_transparent(clear);
        }
        // what's laid behind it is light or dark as the window is said to be, not as the page is drawn
        let says = self.dark.filter(|_| clear);
        if (clear, says) != (self.clear, self.clear_dark)
            && let Some(app) = crate::afloat::handle()
        {
            // the whole app: its windows over other apps have glass of their own
            app.set_color_scheme(match says {
                None => rune::ColorScheme::System,
                Some(true) => rune::ColorScheme::Dark,
                Some(false) => rune::ColorScheme::Light,
            });
        }
        (self.clear, self.clear_dark) = (clear, says);
    }

    /// The name of the plugin whose look has colours of its own for what's on the screen, over any theme.
    #[must_use]
    pub fn painted_by(&self) -> Option<String> {
        let side = if self.dark_now.get() { "dark" } else { "light" };
        let p = self.change.styles.as_array()?.iter().rev().find(|p| p.pointer(&format!("/look/{side}")).is_some())?;
        Some(s(p, "plugin").to_owned())
    }

    /// Its looks made again: those of the plugins that are on, then the one being tried here.
    pub fn dress(&mut self) {
        let mut all = self.change.styles.as_array().cloned().unwrap_or_default();
        if let Some(t) = self.change.tried.as_ref() {
            all.retain(|p| s(p, "plugin") != s(t, "id"));
            all.push(json!({ "plugin": s(t, "id"), "look": t.get("look"), "mark": t.get("mark"), "trying": true }));
        }
        self.shape = all.iter().filter_map(|p| p.get("look")).fold(Shape::default(), |s, l| s.with(l));
        let all = Value::Array(all);
        self.worn = [false, true].map(|dark| worn(Theme::named(&self.theme, dark), &all));
        self.set_scenes(&all);
        self.home_pieces();
        self.stop_box();
        self.run_acts();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{color, on, worn};
    use crate::theme::{Ground, Theme};
    use rune::Color;
    use serde_json::json;

    #[test]
    fn a_page_of_a_plugins_colour_is_only_that_colour() {
        for id in ["glass", "horizon"] {
            let t = Theme::named(id, true);
            assert_eq!(t.ground == Ground::Flat, id == "glass" && !crate::theme::SEES_THROUGH);
            assert_eq!(worn(t, &json!([])).ground, t.ground);
            assert_eq!(worn(t, &json!([{ "look": { "corners": 4 } }])).ground, t.ground);
            assert_eq!(worn(t, &json!([{ "look": { "dark": { "background": "#102030" } } }])).ground, Ground::Flat);
            assert_eq!(worn(t, &json!([{ "partStyles": { ":root": { "--rail": "#102030" } } }])).ground, Ground::Flat);
        }
    }

    #[test]
    fn two_looks_never_mix_their_colours() {
        let two = json!([
            { "plugin": "user.a", "look": { "dark": { "text": "#ffffff" } } },
            { "plugin": "user.b", "look": { "dark": { "background": "#f4f4f4", "text": "#111111" } } },
            { "plugin": "user.c", "look": { "dark": { "background": "#101820" } } },
        ]);
        let t = worn(Theme::of(true), &two);
        assert_eq!((t.bg, t.ink), (rune::hex("#101820").unwrap(), Theme::of(true).ink));
    }

    fn pink() -> serde_json::Value {
        json!([{ "plugin": "user.pink", "partStyles": {
            ":root": { "--accent": "#d6336c" }, "composer.send": { "background": "#d6336c", "color": "#ffffff", "border-radius": "9px" },
            "@dark": { ":root": { "--accent": "#ff7aa8" }, "composer.send": { "background": "#ff7aa8", "color": "#1a1a1a" } } } }])
    }

    #[test]
    fn a_theme_colours_what_has_a_twin_here_light_and_dark() {
        let (l, d) = (worn(Theme::of(false), &pink()), worn(Theme::of(true), &pink()));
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
            assert_eq!(worn(Theme::of(true), &none).main, Theme::of(true).main);
        }
    }

    /// The check says which names of the older interface's themes this app reads: it does read each, and those only.
    #[test]
    fn it_reads_the_names_the_check_says() {
        let read: serde_json::Value = serde_json::from_str(include_str!("../../../plugins/plugins/core/data/read-styles.json")).unwrap();
        let all = |t: &Theme| {
            let send = t.send.map(|s| (s.0.hex(), s.1.hex()));
            let own = [t.bg, t.side, t.up, t.hov, t.line, t.ink, t.mut_, t.ask, t.run, t.fin, t.bad, t.main, t.on_main];
            format!("{send:?} {:?}", own.map(Color::hex))
        };
        for (part, names) in read.as_object().unwrap() {
            for n in names.as_array().unwrap() {
                // the words on a colour are read with the colour
                let base = [("--on-accent", "--accent"), ("color", "background")].into_iter().find(|b| n == b.0);
                let with = |more: &str| {
                    let mut own = json!({ (part.as_str()): { (n.as_str().unwrap()): more } });
                    if let Some((_, base)) = base {
                        own[part][base] = json!("#777777");
                    }
                    all(&worn(Theme::of(true), &json!([{ "plugin": "user.x", "partStyles": own }])))
                };
                assert_ne!(with("#123456"), with("#654321"), "{part} {n}");
            }
        }
        for (part, n) in [(":root", "--space-3"), (":root", "--side"), ("composer.send", "border-radius"), ("row", "background")] {
            let t = worn(Theme::of(true), &json!([{ "plugin": "user.x", "partStyles": { (part): { (n): "#123456" } } }]));
            assert_eq!(all(&t), all(&Theme::of(true)), "{part} {n}");
        }
    }

    /// What a look is checked against (the kernel's look-base.json) is what the app really has.
    #[test]
    fn the_looks_own_colours_are_the_apps() {
        let base: serde_json::Value = serde_json::from_str(include_str!("../../../crates/wisp-kernel/src/look-base.json")).unwrap();
        for dark in [false, true] {
            let own = Theme::of(dark);
            let mut t = Theme { dark, ..Theme::of(!dark) };
            super::look(&mut t, &base);
            assert_eq!(
                (t.bg, t.side, t.up, t.hov, t.line, t.ink, t.mut_),
                (own.bg, own.side, own.up, own.hov, own.line, own.ink, own.mut_)
            );
            assert_eq!((t.main, t.on_main, t.run, t.fin, t.bad, t.ask), (own.main, own.on_main, own.run, own.fin, own.bad, own.ask));
        }
    }

    #[test]
    fn a_later_look_goes_over_an_earlier_one_and_keeps_what_it_doesnt_say() {
        let a = json!({ "rows": "roomy", "corners": 2, "hide": ["crew"] });
        let s = super::Shape::default().with(&a).with(&json!({ "corners": 99, "font": "mono" }));
        assert_eq!((s.rows, s.corners, s.hide.as_slice(), s.letters()), (8.0, 16.0, &["crew".to_owned()][..], rune::Family::Mono));
        let t = worn(
            Theme::of(true),
            &json!([{ "plugin": "user.a", "look": { "dark": { "background": "#0d1420" }, "light": { "background": "#ffffff" } } }]),
        );
        assert_eq!((t.bg, t.ink), (rune::hex("#0d1420").unwrap(), Theme::of(true).ink));
    }

    #[test]
    fn words_on_a_colour_can_be_read() {
        assert_eq!(on(rune::hex("#ffe066").unwrap()), Color::BLACK);
        assert_eq!(on(rune::hex("#4b1d80").unwrap()), Color::WHITE);
    }

    #[test]
    fn the_theme_you_pick_is_worn_and_goes_back_when_its_refused() {
        let mut a = crate::state::App::with(crate::link::Link::offline());
        let bg = |id: &str| [false, true].map(|d| Theme::named(id, d).bg);
        assert_eq!(a.worn.map(|t| t.bg), bg("wisp"));
        a.set(wisp_view::themes::THEME, &json!("dracula"));
        assert_eq!((a.theme.as_str(), a.worn.map(|t| t.bg)), ("dracula", bg("dracula")));
        // as `set` does when the wisp says no
        a.conf.remove(wisp_view::themes::THEME);
        a.redraws(wisp_view::themes::THEME);
        assert_eq!((a.theme.as_str(), a.worn.map(|t| t.bg)), ("wisp", bg("wisp")));
    }

    /// A look's colours were read together on wisp's own; what it doesn't colour keeps the theme.
    #[test]
    fn a_plugins_colours_go_over_a_theme_only_on_the_side_they_say() {
        let look = json!([{ "plugin": "user.a", "look": { "dark": { "background": "#0d1420" }, "rows": "roomy" } }]);
        let [light, dark] = [false, true].map(|d| worn(Theme::named("gruvbox", d), &look));
        assert!(light == Theme::named("gruvbox", false));
        assert_eq!((dark.bg, dark.ink), (rune::hex("#0d1420").unwrap(), Theme::of(true).ink));
    }
}
