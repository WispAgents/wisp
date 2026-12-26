//! The theme you picked (`settings.theme`, ADR-0250) in a terminal: the palettes the app has, spread over what the TUI
//! draws with. wisp's own look, and high contrast whatever the theme, stay the TUI's.

use ratatui::style::Color;
use wisp_tui_api::theme::{Depth, Mode, Theme, depth, from_env};
use wisp_view::themes::{Palette, named};

fn rgb(s: &str) -> [u8; 3] {
    let [_, r, g, b] = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0).to_be_bytes();
    [r, g, b]
}

/// So many hundredths of one colour on another.
fn on(c: &str, under: &str, part: u16) -> Color {
    let (top, below) = (rgb(c), rgb(under));
    let [r, g, b] = [0, 1, 2].map(|i| {
        let mixed = (u16::from(top[i]) * part + u16::from(below[i]) * (100 - part)) / 100;
        u8::try_from(mixed).unwrap_or(u8::MAX)
    });
    Color::Rgb(r, g, b)
}

fn drawn(mode: Mode, p: &Palette) -> Theme {
    let c = |s: &str| {
        let [r, g, b] = rgb(s);
        Color::Rgb(r, g, b)
    };
    Theme {
        bg: c(p.bg),
        rail: c(p.side),
        bg2: c(p.up),
        panel: c(p.up),
        surface: c(p.up),
        sel: c(p.hov),
        line: c(p.line),
        line2: on(p.line, p.ink, 85),
        ink: c(p.ink),
        ink2: on(p.ink, p.mut_, 60),
        muted: c(p.mut_),
        faint: on(p.mut_, p.bg, 85),
        // as in wisp's own look, what you act on is the ink: a colour is a state
        accent: c(p.ink),
        accent_ink: c(p.ink),
        accent_soft: on(p.ask, p.bg, 22),
        on_accent: c(p.bg),
        good: c(p.fin),
        warn: c(p.ask),
        bad: c(p.bad),
        info: c(p.run),
        add: c(p.fin),
        del: c(p.bad),
        add_bg: on(p.fin, p.bg, 14),
        del_bg: on(p.bad, p.bg, 14),
        term_bg: c(p.side),
        term_ink: c(p.ink),
        tk: [c(p.run), c(p.fin), c(p.mut_), c(p.ask), c(p.run)],
        ..Theme::of(mode)
    }
}

/// Where the nearest of 256 made two surfaces one, the later takes a grey a step on: a card and the selected row show.
fn apart(mut t: Theme) -> Theme {
    let greys = if t.mode == Mode::Light { [255, 254, 253, 252] } else { [234, 236, 238, 240] }.map(Color::Indexed);
    let free = |c: Color, taken: &[Color]| {
        if taken.contains(&c) { greys.into_iter().find(|g| !taken.contains(g)).unwrap_or(c) } else { c }
    };
    t.surface = free(t.surface, &[t.bg]);
    (t.bg2, t.panel) = (t.surface, t.surface);
    t.sel = free(t.sel, &[t.bg, t.rail, t.surface]);
    t
}

/// What to draw with: the theme of this name, light or dark and in as many colours as this terminal has.
pub fn themed(name: &str, get: &dyn Fn(&str) -> Option<String>) -> Theme {
    let own = from_env(get);
    let Some(t) = named(name).filter(|_| own.mode != Mode::Contrast) else { return own };
    let t = drawn(own.mode, t.side(own.mode == Mode::Dark));
    match depth(get) {
        Depth::True => t,
        Depth::C256 => apart(t.nearest()),
        Depth::C16 => own,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_owned())
    }

    #[test]
    fn a_theme_is_drawn_light_or_dark_as_the_terminal_is() {
        let t = themed("dracula", &env(&[("COLORTERM", "truecolor")]));
        assert_eq!((t.mode, t.bg, t.info), (Mode::Dark, Color::Rgb(0x28, 0x2a, 0x36), Color::Rgb(0x8b, 0xe9, 0xfd)));
        let t = themed("dracula", &env(&[("COLORTERM", "truecolor"), ("WISP_THEME", "light")]));
        assert_eq!((t.mode, t.bg), (Mode::Light, Color::Rgb(0xff, 0xfb, 0xeb)));
    }

    #[test]
    fn wisps_own_look_high_contrast_and_sixteen_colours_stay_as_they_were() {
        for e in [env(&[("COLORTERM", "truecolor")]), env(&[]), env(&[("WISP_TUI_COLOR", "16")])] {
            assert_eq!(themed("wisp", &e), from_env(&e));
            assert_eq!(themed("one-a-newer-wisp-has", &e), from_env(&e));
        }
        for e in [env(&[("COLORTERM", "truecolor"), ("WISP_THEME", "contrast")]), env(&[("WISP_TUI_COLOR", "16")])] {
            assert_eq!(themed("dracula", &e), from_env(&e));
        }
    }

    /// 256 colours are few for shades this near: the page, what's on it and the selected row still differ.
    #[test]
    fn a_selected_row_shows_in_256_colours() {
        for t in &wisp_view::themes::THEMES {
            for e in [env(&[]), env(&[("WISP_THEME", "light")])] {
                let d = themed(t.id, &e);
                assert!(
                    d.sel != d.bg && d.sel != d.rail && d.sel != d.surface,
                    "{} {:?}: {:?}",
                    t.id,
                    d.mode,
                    (d.bg, d.rail, d.surface, d.sel)
                );
                assert_ne!(d.surface, d.bg, "{} {:?}", t.id, d.mode);
            }
        }
    }
}
