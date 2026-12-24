//! The prompt box as a plugin's look has it (`contributes.look.box`, ADR-0237): its shape, its spacing, the letters you
//! type and what it says while it's empty. The kernel checked every value; what isn't one is left as wisp's own here.

use rune::{Color, Family, TextStyle};
use serde_json::Value;

use crate::theme::{self, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Width {
    /// as wide as answers
    #[default]
    Answers,
    Narrow,
    /// as wide as the page
    Full,
}

/// How wide a narrow one is, its words and its padding.
const NARROW: f32 = 512.0;
/// The letters you type in wisp's own box.
const LETTERS: f32 = 15.0;

#[derive(Debug, Clone, PartialEq)]
pub struct BoxShape {
    corners: Option<f32>,
    border: Option<f32>,
    /// the colour of its line, light and dark: `#rrggbb`, or one of the theme's names
    lines_in: [Option<String>; 2],
    /// how deep its shadow is: 0 none, 1 wisp's own, 2 deep
    shadow: u8,
    /// the room around what's in it (8 is wisp's own)
    pub pad: f32,
    pub width: Width,
    /// how many lines tall it is while it's empty
    lines: f32,
    letters: Option<f32>,
    font: Option<Family>,
    /// what it says while it's empty: on New task, on a finished task, while one works, and while a message waits its turn
    hints: [Option<String>; 4],
}

impl Default for BoxShape {
    fn default() -> Self {
        Self {
            corners: None,
            border: None,
            lines_in: [None, None],
            shadow: 1,
            pad: 8.0,
            width: Width::Answers,
            lines: 1.0,
            letters: None,
            font: None,
            hints: [const { None }; 4],
        }
    }
}

/// When an empty box says which hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    New,
    Follow,
    Working,
    Queue,
}

impl BoxShape {
    /// This one with what a look's `box` says over it.
    pub fn wear(&mut self, b: &Value) {
        #[allow(clippy::cast_possible_truncation)] // held to its range
        let num = |v: Option<&Value>, lo: f32, hi: f32| v.and_then(Value::as_f64).map(|n| (n as f32).clamp(lo, hi));
        let word = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_owned);
        self.corners = num(b.get("corners"), 0.0, 24.0).or(self.corners);
        if let Some(l) = b.get("border") {
            self.border = num(l.get("width"), 0.0, 3.0).or(self.border);
            for (to, k) in self.lines_in.iter_mut().zip(["light", "dark"]) {
                *to = word(l.get(k)).or_else(|| to.take());
            }
        }
        self.shadow = match b.get("shadow").and_then(Value::as_str) {
            Some("none") => 0,
            Some("soft") => 1,
            Some("deep") => 2,
            _ => self.shadow,
        };
        self.pad = match b.get("padding").and_then(Value::as_str) {
            Some("tight") => 4.0,
            Some("normal") => 8.0,
            Some("roomy") => 16.0,
            _ => num(b.get("padding"), 4.0, 24.0).unwrap_or(self.pad),
        };
        self.width = match b.get("width").and_then(Value::as_str) {
            Some("answers") => Width::Answers,
            Some("narrow") => Width::Narrow,
            Some("full") => Width::Full,
            _ => self.width,
        };
        self.lines = num(b.get("lines"), 1.0, 6.0).unwrap_or(self.lines);
        self.letters = num(b.pointer("/letters/size"), 12.0, 22.0).or(self.letters);
        self.font = b.pointer("/letters/font").and_then(Value::as_str).map(crate::worn::family).or(self.font);
        for (to, k) in self.hints.iter_mut().zip(["new", "follow", "working", "queue"]) {
            *to = word(b.pointer(&format!("/hints/{k}"))).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).or_else(|| to.take());
        }
    }

    #[must_use]
    pub fn round(&self) -> f32 {
        self.corners.unwrap_or_else(|| theme::round(16.0))
    }

    /// The line around it: how thick, and in what colour.
    #[must_use]
    pub fn line(&self, t: &Theme) -> (f32, Color) {
        let c = self.lines_in[usize::from(t.dark)].as_deref().and_then(|c| crate::worn::named(t, c));
        (self.border.unwrap_or(1.0), c.unwrap_or(t.line))
    }

    /// Its shadow, down and out.
    #[must_use]
    pub const fn shadow(&self) -> Option<(f32, f32)> {
        match self.shadow {
            0 => None,
            1 => Some((6.0, 24.0)),
            _ => Some((12.0, 36.0)),
        }
    }

    /// The letters you type.
    #[must_use]
    pub fn typed(&self) -> TextStyle {
        let own = theme::body();
        let own = match self.letters {
            Some(n) => TextStyle::new(n, 400.0).lh((n * 23.0 / LETTERS).round()).family(own.family),
            None => own,
        };
        self.font.map_or(own, |f| own.family(f))
    }

    /// How tall the words are while there are none.
    #[must_use]
    pub fn least(&self) -> f32 {
        self.lines * self.typed().line_height + 1.0
    }

    /// How much more room it takes, up and down, than wisp's own with one line in it.
    #[must_use]
    pub fn more(&self) -> f32 {
        2.0 * (self.pad - 8.0)
    }

    /// How wide the column it stands in is, where answers are `col` wide and the page has `page`.
    #[must_use]
    pub fn col(&self, col: f32, page: f32) -> f32 {
        match self.width {
            Width::Answers => col,
            Width::Narrow => col.min(NARROW),
            Width::Full => col.max(page - 48.0),
        }
    }

    /// What it says in place of wisp's own words, on one line that's `room` wide: a longer one ends in dots.
    #[must_use]
    pub fn hint(&self, at: Hint, room: f32) -> Option<String> {
        let t = self.hints[at as usize].as_ref()?;
        let size = self.letters.unwrap_or(LETTERS);
        // about what a letter takes: one from the east of Asia stands on a square
        let one = |c: char| if c >= '\u{1100}' { size } else { size * 0.58 };
        let mut left = room;
        let fits = t.chars().take_while(|c| {
            left -= one(*c);
            left >= 0.0
        });
        let n = fits.count();
        Some(if n == t.chars().count() {
            t.clone()
        } else {
            format!("{}\u{2026}", t.chars().take(n.saturating_sub(2)).collect::<String>().trim_end())
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    fn of(b: &Value) -> BoxShape {
        let mut s = BoxShape::default();
        s.wear(b);
        s
    }

    #[test]
    fn it_wears_what_a_look_says_and_keeps_the_rest_as_wisps() {
        let own = of(&json!({}));
        assert_eq!(own, BoxShape::default());
        let t = Theme::of(true);
        assert_eq!((own.round(), own.line(&t), own.shadow(), own.least()), (16.0, (1.0, t.line), Some((6.0, 24.0)), 24.0));
        let s = of(&json!({ "corners": 0, "border": { "width": 2, "dark": "accent", "light": "#ff0000" }, "shadow": "none", "lines": 3,
            "letters": { "size": 20, "font": "mono" }, "width": "full" }));
        assert_eq!((s.round(), s.line(&t), s.shadow()), (0.0, (2.0, t.main), None));
        assert_eq!(s.line(&Theme::of(false)).1, rune::hex("#ff0000").unwrap());
        assert_eq!((s.typed().size, s.typed().family, s.least()), (20.0, Family::Mono, 94.0));
        assert_eq!((s.col(720.0, 1000.0), s.col(720.0, 390.0)), (952.0, 720.0));
        assert_eq!(of(&json!({ "width": "narrow" })).col(720.0, 1000.0), 512.0);
    }

    #[test]
    fn values_nobody_checked_are_held_to_what_the_box_can_take() {
        let s = of(
            &json!({ "corners": 900, "border": { "width": -4, "light": "url(x)" }, "padding": 500, "lines": 900, "letters": { "size": 900 } }),
        );
        assert_eq!((s.round(), s.pad, s.lines, s.typed().size), (24.0, 24.0, 6.0, 22.0));
        assert_eq!(s.line(&Theme::of(false)), (0.0, Theme::of(false).line));
        assert_eq!(of(&json!({ "corners": "x", "padding": "x", "width": 3, "hints": { "new": "  " } })), BoxShape::default());
    }

    #[test]
    fn a_later_look_goes_over_an_earlier_one() {
        let mut s = of(&json!({ "corners": 2, "padding": "roomy", "hints": { "new": "Uno", "follow": "Dos" } }));
        s.wear(&json!({ "padding": "normal", "hints": { "follow": "Two" } }));
        assert_eq!((s.round(), s.pad), (2.0, 8.0));
        assert_eq!((s.hint(Hint::New, 900.0), s.hint(Hint::Follow, 900.0)), (Some("Uno".into()), Some("Two".into())));
    }

    #[test]
    fn a_hint_is_one_line_wherever_it_stands() {
        let s = of(&json!({ "hints": { "new": "a".repeat(60), "queue": "続けて、終わったら教えてください" } }));
        assert_eq!(s.hint(Hint::New, 700.0).unwrap().len(), 60);
        let cut = s.hint(Hint::New, 260.0).unwrap();
        assert!(cut.ends_with('\u{2026}') && cut.chars().count() < 30, "{cut}");
        assert!(s.hint(Hint::Queue, 120.0).unwrap().chars().count() <= 8);
        assert_eq!(s.hint(Hint::Working, 700.0), None);
    }
}
