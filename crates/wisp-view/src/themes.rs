//! The themes you can pick besides wisp's own look (Settings, Look; ADR-0250), as every frontend draws them. The app and
//! `wisp tui` read these; wisp for Chrome has a copy its test holds to this file.
//!
//! Each starts from the theme's published colours. Where one was too faint for words this small it was moved until it read
//! at 4.5:1 on everything it's drawn on, which a test holds.

/// The setting that says which: one of [`THEMES`]' ids, or `wisp`.
pub const THEME: &str = "settings.theme";
/// wisp's own look, which each frontend has by itself.
pub const OWN: &str = "wisp";

/// A look's colours, `#rrggbb`, by the names `apps/native/src/theme.rs` gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: &'static str,
    pub side: &'static str,
    pub up: &'static str,
    pub hov: &'static str,
    pub line: &'static str,
    pub ink: &'static str,
    pub mut_: &'static str,
    pub ask: &'static str,
    pub run: &'static str,
    pub fin: &'static str,
    pub bad: &'static str,
    pub main: &'static str,
    pub on_main: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named {
    pub id: &'static str,
    pub name: &'static str,
    pub light: Palette,
    pub dark: Palette,
}

impl Named {
    #[must_use]
    pub const fn side(&self, dark: bool) -> &Palette {
        if dark { &self.dark } else { &self.light }
    }
}

const fn p([bg, side, up, hov, line, ink, mut_, ask, run, fin, bad, main, on_main]: [&'static str; 13]) -> Palette {
    Palette { bg, side, up, hov, line, ink, mut_, ask, run, fin, bad, main, on_main }
}

/// In the order they are offered, after wisp's own.
pub const THEMES: [Named; 5] = [
    Named {
        id: "github",
        name: "GitHub",
        light: p([
            "#ffffff", "#f6f8fa", "#f3f5f8", "#eaeef2", "#d8dee4", "#1f2328", "#59636e", "#8a5c00", "#0861c6", "#187533", "#cf222e",
            "#1f7f3a", "#ffffff",
        ]),
        dark: p([
            "#0d1117", "#010409", "#161b22", "#21262d", "#30363d", "#e6edf3", "#9198a1", "#d29922", "#58a6ff", "#3fb950", "#ff7b72",
            "#238636", "#ffffff",
        ]),
    },
    Named {
        id: "dracula",
        name: "Dracula",
        light: p([
            "#fffbeb", "#f5f1df", "#f1edda", "#e8e4d0", "#dedccf", "#1f1f1f", "#645f46", "#984611", "#036a96", "#14710a", "#b63022",
            "#644ac9", "#ffffff",
        ]),
        dark: p([
            "#282a36", "#21222c", "#343746", "#3a3d4f", "#44475a", "#f8f8f2", "#abb3d1", "#ffb86c", "#8be9fd", "#50fa7b", "#ff8c8c",
            "#bd93f9", "#21222c",
        ]),
    },
    Named {
        id: "tokyo-night",
        name: "Tokyo Night",
        light: p([
            "#e6e7ed", "#dcdee6", "#dadce5", "#cfd2df", "#c8cbd9", "#343b58", "#4e5473", "#7d4a00", "#2455aa", "#3b5c22", "#a52440",
            "#2959aa", "#ffffff",
        ]),
        dark: p([
            "#1a1b26", "#16161e", "#222433", "#292e42", "#2f344d", "#c0caf5", "#98a1c9", "#e0af68", "#7aa2f7", "#9ece6a", "#f7768e",
            "#7aa2f7", "#16161e",
        ]),
    },
    Named {
        id: "catppuccin",
        name: "Catppuccin",
        light: p([
            "#eff1f5", "#e6e9ef", "#e3e6ed", "#dce0e8", "#ccd0da", "#4c4f69", "#5a5d74", "#964900", "#1957d2", "#2a701c", "#c20e35",
            "#8839ef", "#ffffff",
        ]),
        dark: p([
            "#1e1e2e", "#181825", "#28283a", "#313244", "#3a3b50", "#cdd6f4", "#a6adc8", "#fab387", "#89b4fa", "#a6e3a1", "#f38ba8",
            "#cba6f7", "#11111b",
        ]),
    },
    Named {
        id: "gruvbox",
        name: "Gruvbox",
        light: p([
            "#fbf1c7", "#f2e5bc", "#f0e2b6", "#e9d8a9", "#dfcfa5", "#3c3836", "#5f564e", "#8a4a00", "#076678", "#5a5600", "#9d0006",
            "#af3a03", "#ffffff",
        ]),
        dark: p([
            "#282828", "#1d2021", "#32302f", "#3c3836", "#45403d", "#ebdbb2", "#b5a68d", "#fabd2f", "#8ec0b0", "#b8bb26", "#ff7a66",
            "#fe8019", "#1d2021",
        ]),
    },
];

/// The theme of this name. None: wisp's own, or one this version doesn't have.
#[must_use]
pub fn named(id: &str) -> Option<&'static Named> {
    THEMES.iter().find(|t| t.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(c: &str) -> f64 {
        let one = |i: usize| {
            let x = f64::from(u8::from_str_radix(&c[i..i + 2], 16).unwrap()) / 255.0;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        assert!(c.len() == 7 && c.starts_with('#'), "{c}");
        0.2126 * one(1) + 0.7152 * one(3) + 0.0722 * one(5)
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_word_reads_on_all_its_drawn_on() {
        for t in &THEMES {
            for (side, c) in [("light", &t.light), ("dark", &t.dark)] {
                assert_eq!(light(c.bg) > light(c.ink), side == "light", "{} {side} is the other one", t.name);
                for on in [c.bg, c.side, c.up, c.hov] {
                    for w in [c.ink, c.mut_, c.ask, c.run, c.fin, c.bad] {
                        assert!(contrast(w, on) >= 4.5, "{} {side}: {w} on {on} is {:.2}:1", t.name, contrast(w, on));
                    }
                }
                assert!(contrast(c.on_main, c.main) >= 4.5, "{} {side}: {} on {}", t.name, c.on_main, c.main);
            }
        }
    }

    /// The setting takes these and no others.
    #[test]
    fn the_setting_has_them_all() {
        let m: serde_json::Value = serde_json::from_str(include_str!("../../../plugins/settings/host/wisp-plugin.json")).unwrap();
        let all = m["contributes"]["settings"].as_array().unwrap();
        let mine = all.iter().find(|s| s["key"] == THEME).unwrap();
        let ids: Vec<&str> = std::iter::once(OWN).chain(THEMES.iter().map(|t| t.id)).collect();
        assert_eq!(mine["values"], serde_json::json!(ids));
        assert_eq!(mine["default"], OWN);
    }
}
