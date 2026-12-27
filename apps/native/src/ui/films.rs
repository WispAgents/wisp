//! A video in the conversation: it plays in its place, with its time and its sound under it.

use rune::{Color, El, SurfaceFit, col, el, row, text};

use super::{Look, ic, icon_button, icons};
use crate::films::{time, wrong};
use crate::state::App;
use crate::theme;

/// The shape most have, until this one's is known.
const GUESS: (u32, u32) = (16, 9);
/// The tallest one: a phone's screen doesn't push the words off.
const TALL: f32 = 460.0;

/// `whole` opens it in a card of its own, or in the browser where the window can't.
pub fn view(app: &App, url: &str, name: &str, wide: f32, l: &Look, whole: impl Fn(&mut App) + Clone + 'static) -> El {
    let larger = whole.clone();
    let open = icon_button("film-whole", &icons::OPEN, "Open it larger", l)
        .size(l.tall(28.0), l.tall(28.0))
        .on_press(move |s: &mut App| larger(s));
    fit(app, url, name, (wide, l.most.map_or(TALL, |m| m - 32.0)), Some(open), l, whole)
}

/// One over the page, as large as the window lets it be. A press beside it puts it away.
pub fn large(app: &App, l: &Look) -> Option<El> {
    let (url, name) = app.watching.as_ref()?;
    // it's dark around a film, whatever the app's own light
    let dark = Look { t: theme::Theme::of(true), ..*l };
    let edge = if l.phone { 12.0 } else { 40.0 };
    let (away, out) = (|s: &mut App| s.end_watching(), url.clone());
    let (wide, tall) = (l.width - edge * 2.0, (l.height - l.top - super::BAR - edge - 72.0).max(120.0));
    let film = fit(app, url, name, (wide, tall), None, &dark, move |s: &mut App| {
        s.visit = Some(out.clone());
    });
    let title = text(name.to_owned()).font(theme::row_b()).color(dark.t.ink).truncate();
    let c = el()
        .key("watching")
        .role("dialog")
        .label(name.to_owned())
        .modal(false, away)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        // under the window's own buttons, not behind them
        .pt(l.top + super::BAR)
        .pb(edge)
        .fill(Color::BLACK.alpha(0.88))
        .on_press(away)
        // what's pressed on the film is the film's
        .child(col().key("watched").gap(8.0).child(title).child(film).on_press(|_: &mut App| {}))
        .child(
            row()
                .absolute(0.0, 0.0)
                .w_full()
                .px(12.0)
                .pt(l.top + 12.0)
                .justify_end()
                .child(icon_button("watched-away", &icons::X, "Close", &dark).on_press(away)),
        )
        .children(super::pics::steps(app, l.top + super::BAR, l));
    Some(c)
}

fn fit(app: &App, url: &str, name: &str, (wide, tall): (f32, f32), open: Option<El>, l: &Look, whole: impl Fn(&mut App) + 'static) -> El {
    let p = app.films.get(url);
    if p.is_some_and(wrong) {
        return super::desk::act("film", "This one can't play here. Open it by itself", l)
            .ml(-8.0)
            .self_start()
            .on_press(move |s: &mut App| whole(s));
    }
    #[allow(clippy::cast_precision_loss)] // a video's sides
    let (w, h) =
        p.and_then(rune::Player::natural_size).map_or((GUESS.0 as f32, GUESS.1 as f32), |(w, h)| (w.max(1) as f32, h.max(1) as f32));
    // a small one isn't blown up; before its size is known it takes the whole width
    let known = p.is_some_and(|p| p.natural_size().is_some());
    let k = (wide / w).min(tall / h).min(if known { 1.0 } else { f32::MAX });
    let (w, h) = ((w * k).max(240.0_f32.min(wide)), h * k);
    let on = p.is_some_and(rune::Player::is_playing);
    let (press, want) = (url.to_owned(), url.to_owned());
    let mut face = el()
        .key("film")
        .role("button")
        .label(format!("{} {name}", if on { "Pause" } else { "Play" }))
        .focusable(true)
        .size(w, h)
        .center()
        .clip_rounded(10.0)
        .fill(l.t.up);
    if let Some(p) = p {
        face = face.video(p, SurfaceFit::Fit);
    }
    if !on {
        face = face.child(el().size(56.0, 56.0).radius(28.0).center().fill(Color::BLACK.alpha(0.6)).child(ic(
            &icons::PLAY,
            26.0,
            Color::WHITE,
        )));
    }
    let face = face
        .on_visible(move |s: &mut App, seen: bool, _: &mut rune::Tx| {
            if seen {
                s.want_film(&want);
            }
        })
        .on_press(move |s: &mut App| s.play_film(&press));
    col().key("film-all").w(w).max_w(wide).child(face).child(foot(url, p, w, open, l))
}

fn foot(url: &str, p: Option<&rune::Player>, w: f32, open: Option<El>, l: &Look) -> El {
    let (now, all) = p.map_or((0.0, 0.0), |p| (p.time(), p.duration().unwrap_or(0.0)));
    #[allow(clippy::cast_possible_truncation)] // a part of a line
    let part = if all > 0.0 { (now / all).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let (go, mute) = (url.to_owned(), url.to_owned());
    let track = el()
        .key("film-at")
        .role("slider")
        .label("Where it is")
        .grow(1.0)
        .min_w(0.0)
        .h(24.0)
        .child(el().absolute(0.0, 11.5).w_full().h(3.0).radius(1.5).fill(l.t.line))
        .child(
            row().absolute(0.0, 11.5).w_full().h(3.0).child(el().grow(part).h(3.0).radius(1.5).fill(l.t.ink)).child(el().grow(1.0 - part)),
        )
        .on_drag(move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| s.seek_film(&go, d.x / d.w.max(1.0)));
    let clock = if all > 0.0 { format!("{} of {}", time(now), time(all)) } else { String::new() };
    let quiet = p.is_some_and(rune::Player::muted);
    let sound = p.is_some_and(|p| p.has_sound() == Some(true)).then(|| {
        icon_button("film-sound", if quiet { &icons::MUTED } else { &icons::SOUND }, if quiet { "Sound on" } else { "Sound off" }, l)
            .size(l.tall(28.0), l.tall(28.0))
            .on_press(move |s: &mut App| {
                if let Some(p) = s.films.get(&mute) {
                    p.set_muted(!p.muted());
                }
            })
    });
    row()
        .key("film-foot")
        .w(w)
        .h(32.0)
        .gap(8.0)
        .center_y()
        .child(track)
        .child(text(clock).font(theme::small().features("'tnum' 1")).color(l.t.mut_).nowrap().shrink_by(0.0))
        .children(sound)
        .children(open)
}
