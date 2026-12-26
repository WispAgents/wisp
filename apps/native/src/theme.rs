//! The calm look's colours and type (design/mockups/app-calm): wisp's own neutrals, and colour only for state.

use std::cell::Cell;

use rune::{Color, Family, TextStyle, hex};

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub side: Color,
    pub up: Color,
    pub hov: Color,
    pub line: Color,
    pub ink: Color,
    pub mut_: Color,
    pub ask: Color,
    pub run: Color,
    pub fin: Color,
    pub bad: Color,
    pub shade: Color,
    /// the one thing to do, and the words on it
    pub main: Color,
    pub on_main: Color,
    /// the send button's own, when a theme gives it one
    pub send: Option<(Color, Color)>,
}

impl Theme {
    #[must_use]
    pub fn of(dark: bool) -> Self {
        let c = |s: &str| hex(s).unwrap_or(Color::BLACK);
        if dark {
            Self {
                dark,
                bg: c("#111111"),
                side: c("#0c0c0c"),
                up: c("#1b1b1b"),
                hov: c("#1e1e1e"),
                line: c("#262626"),
                ink: c("#ededed"),
                mut_: c("#a0a0a0"),
                ask: c("#f0b35a"),
                run: c("#7d9bff"),
                fin: c("#5fc99a"),
                bad: c("#f08a80"),
                shade: Color::BLACK.alpha(0.4),
                main: c("#ededed"),
                on_main: c("#111111"),
                send: None,
            }
        } else {
            Self {
                dark,
                bg: c("#ffffff"),
                side: c("#f7f7f6"),
                up: c("#f3f3f2"),
                hov: c("#ececea"),
                line: c("#e6e6e4"),
                ink: c("#1b1b1b"),
                mut_: c("#666666"),
                ask: c("#8f5400"),
                run: c("#2f5bea"),
                fin: c("#147a4e"),
                bad: c("#bd3a2c"),
                shade: Color::BLACK.alpha(0.08),
                main: c("#1b1b1b"),
                on_main: c("#ffffff"),
                send: None,
            }
        }
    }
}

impl Theme {
    /// The theme of this name (`settings.theme`), light or dark; wisp's own when there's none of that name here.
    #[must_use]
    pub fn named(id: &str, dark: bool) -> Self {
        let Some(p) = wisp_view::themes::named(id).map(|t| t.side(dark)) else { return Self::of(dark) };
        let c = |s: &str| hex(s).unwrap_or(Color::BLACK);
        Self {
            bg: c(p.bg),
            side: c(p.side),
            up: c(p.up),
            hov: c(p.hov),
            line: c(p.line),
            ink: c(p.ink),
            mut_: c(p.mut_),
            ask: c(p.ask),
            run: c(p.run),
            fin: c(p.fin),
            bad: c(p.bad),
            main: c(p.main),
            on_main: c(p.on_main),
            ..Self::of(dark)
        }
    }

    /// What an alert stands on. The light look's own amber is dark enough to read, so a wash of it is only mud.
    #[must_use]
    pub fn warm(&self) -> Color {
        if self.dark { self.ask.alpha(0.14) } else { hex("#f0b35a").unwrap_or(self.ask).alpha(0.22) }
    }
}

thread_local! {
    /// The letters words are in and how round corners are, as the look of the plugins that are on says. One window draws
    /// at a time, and each says its own before it does.
    static SHAPE: Cell<(Family, f32)> = const { Cell::new((Family::Sans, 1.0)) };
}

/// What everything after this is drawn with.
pub fn shaped(letters: Family, corners: f32) {
    SHAPE.set((letters, corners));
}

fn worded(t: TextStyle) -> TextStyle {
    t.family(SHAPE.get().0)
}

/// A corner that's `n` round in wisp's own look.
#[must_use]
pub fn round(n: f32) -> f32 {
    (n * SHAPE.get().1).min(24.0)
}

#[must_use]
pub fn title() -> TextStyle {
    worded(TextStyle::new(28.0, 620.0).lh(35.0).tracking(-0.5))
}

#[must_use]
pub fn head() -> TextStyle {
    worded(TextStyle::new(15.0, 600.0).lh(22.0))
}

#[must_use]
pub fn body() -> TextStyle {
    worded(TextStyle::new(15.0, 400.0).lh(23.0))
}

#[must_use]
pub fn strong() -> TextStyle {
    worded(TextStyle::new(15.0, 560.0).lh(23.0))
}

#[must_use]
pub fn row() -> TextStyle {
    worded(TextStyle::new(14.0, 400.0).lh(20.0))
}

#[must_use]
pub fn row_b() -> TextStyle {
    worded(TextStyle::new(14.0, 560.0).lh(20.0))
}

#[must_use]
pub fn small() -> TextStyle {
    worded(TextStyle::new(13.0, 400.0).lh(18.0))
}

#[must_use]
pub fn small_b() -> TextStyle {
    worded(TextStyle::new(13.0, 500.0).lh(18.0))
}

pub const CODE: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0).mono();

/// The steps everything stands apart by. A number of its own is how a page starts to look uneven.
#[cfg(test)]
mod tests {
    const APART: [f32; 16] = [0.0, 1.0, 2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 36.0, 40.0, 44.0, 48.0, 60.0];
    const HIGH: [f32; 8] = [20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 52.0];
    const ROUND: [f32; 5] = [6.0, 8.0, 12.0, 16.0, 20.0];

    /// The number in `.name(8.0)`, for each time it's there; what's worked out isn't a step.
    fn each(line: &str, name: &str) -> Vec<f32> {
        let of = format!(".{name}(");
        line.match_indices(&of).filter_map(|(i, _)| line[i + of.len()..].split(')').next()?.parse().ok()).collect()
    }

    /// Whether `.name(6.0 + 12.0)` is there: two numbers put together.
    fn sum(line: &str, name: &str) -> bool {
        let of = format!(".{name}(");
        line.match_indices(&of).any(|(i, _)| {
            let of = line[i + of.len()..].split(')').next().unwrap_or_default();
            of.contains(" + ") && of.split(" + ").all(|n| n.parse::<f32>().is_ok())
        })
    }

    /// `theme::round(8.0)`: the steps a look scales.
    fn rounded(line: &str) -> Vec<f32> {
        line.match_indices("theme::round(").filter_map(|(i, w)| line[i + w.len()..].split(')').next()?.parse().ok()).collect()
    }

    /// `.size(18.0, 18.0)`: half of it makes a circle.
    fn circle(line: &str, r: f32) -> bool {
        line.contains(&format!(".size({:.1}, {:.1})", r * 2.0, r * 2.0))
    }

    #[test]
    fn spacing_heights_and_corners_keep_to_their_steps() {
        let mut off = Vec::new();
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui")).unwrap() {
            let path = f.unwrap().path();
            let all = std::fs::read_to_string(&path).unwrap();
            let drawn = all.split("#[cfg(test)]").next().unwrap_or_default();
            for (i, line) in drawn.lines().enumerate() {
                let apart = ["gap", "px", "py", "pt", "pb", "pl", "pr", "mt", "mb", "ml", "mr", "mx", "my", "padding"]
                    .iter()
                    .flat_map(|n| each(line, n));
                // `.px(6.0 + 12.0)`: a sum of steps is no step
                let summed = ["px", "py", "pt", "pb", "pl", "pr"].iter().filter(|n| sum(line, n)).count();
                let bad = summed
                    + apart.filter(|v| !APART.contains(&v.abs())).count()
                    + ["h", "min_h"].iter().flat_map(|n| each(line, n)).filter(|v| (20.0..=52.0).contains(v) && !HIGH.contains(v)).count()
                    + each(line, "radius")
                        .into_iter()
                        .chain(rounded(line))
                        .filter(|r| *r > 6.0 && !ROUND.contains(r) && !circle(line, *r))
                        .count();
                if bad > 0 {
                    off.push(format!("{}:{} {}", path.file_name().unwrap().to_string_lossy(), i + 1, line.trim()));
                }
            }
        }
        assert!(off.is_empty(), "off the scale:\n{}", off.join("\n"));
    }
}
