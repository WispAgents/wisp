//! Settings, Look: light or dark, the theme (ADR-0250), how large words are.

use rune::{Color, El, col, el, row, text};
use serde_json::json;
use wisp_view::themes::{OWN, THEME, THEMES};

use super::settings::{chooses, segments, setting};
use super::{Look, desk, ic};
use crate::settings::Part;
use crate::state::{App, Page};
use crate::theme::Ground;
use crate::{icons, theme};

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let look = match app.dark {
        None => "",
        Some(true) => "dark",
        Some(false) => "light",
    };
    let looks = [("", "System"), ("light", "Light"), ("dark", "Dark")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let side = segments("look", &looks, look, l, |s: &mut App, v: &str| {
        s.dark = match v {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        };
        s.keep();
    });
    let sizes = app.sizes().iter().map(|n| (n.to_string(), format!("{n}%"))).collect();
    let size = chooses("size", sizes, &app.size.min(app.sizes().last().copied().unwrap_or(100)).to_string(), l, |s: &mut App, v: &str| {
        s.size = v.parse().unwrap_or(100);
        s.keep();
    });
    vec![
        setting("look", "Light or dark", "On this device", side, l).mt(8.0),
        desk::part("Theme", Vec::new(), themes(app, l), l).mt(16.0),
        desk::part(
            "Words",
            Vec::new(),
            vec![setting("size", "Text size", if l.finger { "" } else { "\u{2318}+ and \u{2318}\u{2212} change it anywhere" }, size, l)],
            l,
        ),
    ]
}

fn themes(app: &App, l: &Look) -> Vec<El> {
    // a wisp from before themes, reached from a newer app
    if !app.settings.is_empty() && !app.settings.iter().any(|x| wisp_view::model::s(x, "key") == THEME) {
        return vec![desk::quiet("This computer's wisp has no themes yet. Update it to pick one.", l)];
    }
    let mut all: Vec<(&str, &str)> = vec![(OWN, OWN)];
    all.extend(THEMES.iter().map(|t| (t.id, t.name)));
    let across = if l.phone { 2 } else { 3 };
    let mut rows: Vec<El> = all
        .chunks(across)
        .enumerate()
        .map(|(i, some)| {
            row()
                .key(format!("themes-{i}"))
                .w_full()
                .gap(16.0)
                .pt(if i == 0 { 4.0 } else { 12.0 })
                .children(some.iter().map(|(id, name)| one(id, name, *id == app.theme, l)))
        })
        .collect();
    if app.painted_by().is_some() {
        rows.push(
            setting(
                "painted",
                "A plugin's colours show instead",
                "One that's on brings its own. Your theme shows once it's off",
                desk::act("painted-go", "Plugins", l).on_press(|s: &mut App| s.go(Page::Settings(Part::Plugins))),
                l,
            )
            .mt(8.0),
        );
    }
    rows
}

/// A theme as a small window of it, and its name.
fn one(id: &'static str, name: &str, on: bool, l: &Look) -> El {
    let mut says = row().w_full().min_h(l.tall(28.0)).gap(6.0).center_y().child(
        text(name.to_owned()).font(if on { theme::row_b() } else { theme::row() }).color(if on { l.t.ink } else { l.t.mut_ }).truncate(),
    );
    if on {
        says = says.child(ic(&icons::CHECK, 16.0, l.t.ink));
    }
    col()
        .key(format!("theme-{id}"))
        .role("radio")
        .checked(on)
        .label(name.to_owned())
        .focusable(true)
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .gap(4.0)
        .radius(theme::round(12.0))
        .child(small(&theme::Theme::named(id, l.t.dark), l))
        .child(says)
        .on_press(move |s: &mut App| s.set(THEME, &json!(id)))
}

/// The list, an answer and the prompt box, in a theme's own colours.
fn small(t: &theme::Theme, l: &Look) -> El {
    let bar = |c: Color, part: f32| {
        row().w_full().h(5.0).child(el().grow(part).flex_basis(0.0).h(5.0).radius(2.0).fill(c)).child(el().grow(1.0 - part).flex_basis(0.0))
    };
    let task = |state: Color, part: f32| {
        row()
            .w_full()
            .gap(4.0)
            .center_y()
            .child(el().size(6.0, 6.0).radius(3.0).fill(state).shrink_by(0.0))
            .child(bar(t.mut_.alpha(0.55), part).grow(1.0).min_w(0.0))
    };
    let side = col()
        .grow(0.34)
        .flex_basis(0.0)
        .min_w(0.0)
        .h_full()
        .px(8.0)
        .py(12.0)
        .gap(8.0)
        .fill(match t.ground {
            Ground::Flat => t.side,
            Ground::Glass { side, .. } => side,
            Ground::Sky { veil, .. } => veil,
        })
        .child(task(t.ask, 0.95))
        .child(task(t.run, 0.7))
        .child(task(t.fin, 0.85));
    let prompt = row()
        .w_full()
        .h(24.0)
        .px(4.0)
        .center_y()
        .radius(6.0)
        .fill(t.up)
        .border(1.0, t.line)
        .child(el().grow(1.0))
        .child(el().size(12.0, 12.0).radius(6.0).fill(t.main));
    let page = col()
        .grow(0.66)
        .flex_basis(0.0)
        .min_w(0.0)
        .h_full()
        .px(8.0)
        .pt(12.0)
        .pb(8.0)
        .gap(6.0)
        .child(bar(t.ink, 0.7))
        .child(bar(t.mut_, 0.9))
        .child(bar(t.mut_, 0.5))
        .child(el().grow(1.0))
        .child(prompt);
    let all = match t.ground {
        // some desktop, as it would be seen through it
        Ground::Glass { .. } => row().linear_gradient(
            115_f32.to_radians(),
            ["#e08a62", "#2f9b98", "#4668d8"]
                .iter()
                .zip([0.0, 0.35, 1.0])
                .map(|(c, at)| (at, rune::hex(c).unwrap_or(t.bg)))
                .collect::<Vec<_>>(),
        ),
        _ => t.sky(row()),
    };
    let page = if let Ground::Glass { bg, .. } = t.ground { page.fill(bg) } else { page };
    all.w_full()
        .h(108.0)
        .radius(theme::round(12.0))
        .clip_rounded(theme::round(12.0))
        .fill(t.bg)
        .border(1.0, l.t.line)
        .child(side)
        .child(page)
        .inert()
}
