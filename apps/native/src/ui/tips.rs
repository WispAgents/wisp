//! New task with nothing on it: what else you can make of wisp, each a press from where it's done. Hide puts them away
//! for good, and one that's done isn't said again.

use rune::{El, Icon, col, row, text};

use super::desk::{act, line};
use super::{Look, ic};
use crate::icons;
use crate::settings::Part;
use crate::state::{App, Page};
use crate::theme;

/// Which agents are ready, as a sentence.
#[must_use]
pub fn ready(names: &[&str]) -> String {
    match names {
        [] => "Install one, or sign in to one you have".to_owned(),
        [one] => format!("{one} is ready. Sign in to others, or add a key"),
        [a, b] => format!("{a} and {b} are ready. Sign in to others, or add a key"),
        [a, rest @ ..] => format!("{a} and {} others are ready. Pick models, or let wisp choose", rest.len()),
    }
}

pub fn view(app: &App, l: &Look) -> Option<El> {
    if app.no_tips {
        return None;
    }
    let names: Vec<&str> = app.agents.iter().filter(|a| !a.out).map(|a| a.name.as_str()).collect();
    let mut rows = vec![
        tip("tip-agents", &icons::SPARK, "Set up your agents", &ready(&names), l)
            .on_press(|s: &mut App| s.go(Page::Settings(Part::Agents))),
        tip(
            "tip-change",
            &icons::EDIT,
            "Change wisp itself",
            "Say how it should look or what it should do, and an agent makes the change",
            l,
        )
        .on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.ask_change();
            tx.focus("prompt", false);
        }),
    ];
    if let Some(says) = super::olds::tip(app) {
        rows.insert(0, tip("tip-olds", &icons::CLOCK, "Bring in your past sessions", &says, l).on_press(App::open_olds));
    }
    if !app.machines.iter().any(|m| !crate::boxes::is_box(m)) {
        rows.push(
            tip("tip-computers", &icons::PC, "Connect your computers", "Run tasks on another one, and reach them all from anywhere", l)
                .on_press(|s: &mut App| s.go(Page::Settings(Part::Computers))),
        );
    }
    let hide = act("tips-hide", "Hide", l).mr(-8.0).label("Hide these tips").on_press(App::hide_tips);
    Some(super::desk::part("Make it yours", vec![hide], rows, l))
}

fn tip(key: &'static str, i: &'static Icon, name: &'static str, says: &str, l: &Look) -> El {
    row()
        .key(key)
        .role("button")
        .label(format!("{name}. {says}"))
        .focusable(true)
        .w_full()
        .min_h(l.tall(48.0))
        .px(12.0)
        .mx(-12.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(ic(i, 20.0, l.t.mut_))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(name).font(theme::row_b()).color(l.t.ink))
                .child(text(says.to_owned()).font(theme::row()).color(l.t.mut_).wrap().w_full()),
        )
}

/// Computers: the way that needs no SSH, for one that isn't on your network.
pub fn anywhere(l: &Look) -> El {
    let says = "No SSH and no open ports. Sign in on each computer and turn it on, and they reach each other";
    let open = super::button("open-grid", "Open wisp Grid", false, l).on_press(|s: &mut App| s.go(Page::Settings(Part::Grid)));
    line("anywhere", Some(ic(&icons::CLOUD, 20.0, l.t.mut_)), "Through wisp Grid", says, vec![open], l)
}

impl App {
    pub fn hide_tips(&mut self) {
        self.no_tips = true;
        self.keep();
    }
}
