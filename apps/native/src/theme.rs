//! The calm look's colours and type (design/mockups/app-calm): wisp's own neutrals, and colour only for state.

use rune::{Color, TextStyle, hex};

#[derive(Clone, Copy)]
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

pub const TITLE: TextStyle = TextStyle::new(28.0, 620.0).lh(35.0).tracking(-0.5);
pub const HEAD: TextStyle = TextStyle::new(15.0, 600.0).lh(22.0);
pub const BODY: TextStyle = TextStyle::new(15.0, 400.0).lh(23.0);
pub const STRONG: TextStyle = TextStyle::new(15.0, 560.0).lh(23.0);
pub const ROW: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
pub const ROW_B: TextStyle = TextStyle::new(14.0, 560.0).lh(20.0);
pub const SMALL: TextStyle = TextStyle::new(13.0, 400.0).lh(18.0);
pub const SMALL_B: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0);
pub const CODE: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0).mono();
