//! What a box looks like while you dictate in it (ADR-0282): its bar is Cancel, the wave and Done, the words that may
//! still change are muted, and what a cancel took out is one press away.

use rune::{El, Span, col, el, row, text};

use super::{Look, ic, icon_button, key_hint};
use crate::icons;
use crate::state::App;
use crate::theme;
use crate::voice::{BARS, Phase, Voice};

/// A bar of the wave and the gap after it.
const BAR: f32 = 4.0;
/// Less of the wave than this says nothing.
const WAVE: f32 = 40.0;
/// Cancel, or Done, with its word.
const WORDED: f32 = 88.0;
/// A bar this wide says Cancel's key too.
const KEYED: f32 = 420.0;

/// The microphone, on a wisp and a device that have one.
pub fn mic(app: &App, l: &Look) -> Option<El> {
    app.mic.then(|| icon_button("mic", &icons::MIC, "Dictate", l).shrink_by(0.0).on_press(App::dictate))
}

/// `field` with the words that may still change muted.
pub fn heard(field: El, app: &App, key: &str, l: &Look) -> El {
    let Some(r) = app.unsettled(key) else { return field };
    let at = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
    field.spans(vec![Span { start: at(r.start), end: at(r.end), color: Some(l.t.mut_), ..Span::default() }])
}

/// The bar of the box that's dictated in, `has` wide. `held`: a key is held to talk, and letting it go is Done.
pub fn bar(app: &App, key: &str, has: f32, held: bool, l: &Look) -> Option<El> {
    let v = app.voice.as_ref().filter(|v| v.key == key)?;
    let t = &l.t;
    let (says, waves) = match &v.phase {
        Phase::Coming(p) if *p > 0.0 => (format!("Getting the voice, {}%", (p * 100.0).round()), false),
        Phase::Coming(_) => ("Starting".to_owned(), true),
        Phase::Listening => (clock(v), true),
        Phase::Ending => ("Finishing".to_owned(), true),
        Phase::Cleaning(_) => ("Cleaning up".to_owned(), false),
    };
    // nothing to be done with yet, or done already
    let done = !held && !matches!(v.phase, Phase::Coming(p) if p > 0.0);
    let small = l.tall(32.0).min(has / 2.0);
    let said = super::prompt::letters(&says);
    let needs = |cancel: bool, word: bool| {
        let done = if done { if word { WORDED } else { small } } else { 0.0 };
        (if cancel { WORDED } else { small }) + done + said + 16.0 + if waves { WAVE } else { 0.0 }
    };
    let cancels = needs(true, true) <= has;
    let words = needs(false, true) <= has;
    let told = !waves || needs(false, words) <= has;
    let mut r = row().key("dictating").w_full().h(32.0).gap(if words { 8.0 } else { 0.0 }).center_y().child(cancel(cancels, small, has, l));
    if waves {
        r = r.child(wave(v, has, l));
    }
    if told {
        let says = text(says).key("dictating-says").font(theme::small()).color(t.mut_).nowrap();
        r = r.child(if waves { says.shrink_by(0.0) } else { says.truncate().shrink().min_w(0.0) });
    }
    if !waves {
        r = r.child(el().grow(1.0));
    }
    if held && v.phase == Phase::Listening {
        r = r.child(text("Let go to start").font(theme::small_b()).color(t.ink).nowrap().shrink_by(0.0));
    }
    Some(r.children(done.then(|| finish(v, words, small, l))))
}

fn clock(v: &Voice) -> String {
    let secs = v.since.elapsed().as_secs();
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// How loud it was, the newest at the end: a quiet room is a row of dots.
fn wave(v: &Voice, has: f32, l: &Look) -> El {
    bars(&v.loud, !matches!(v.phase, Phase::Ending), has, l).key("dictating-wave").grow(1.0).min_w(0.0)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a bar's width
pub fn bars(loud: &std::collections::VecDeque<f32>, on: bool, has: f32, l: &Look) -> El {
    let t = &l.t;
    let most = ((has / BAR).ceil().max(1.0) as usize).min(BARS);
    let heard = loud.len().min(most);
    let bars = std::iter::repeat_n(0.0, most - heard).chain(loud.iter().skip(loud.len() - heard).copied()).map(|x| {
        let ink = if x < 0.08 {
            t.mut_.alpha(0.5)
        } else if on {
            t.ink
        } else {
            t.mut_
        };
        el().w(BAR / 2.0).h(2.0 + 18.0 * x).radius(1.0).shrink_by(0.0).fill(ink)
    });
    let r = row().h(20.0).gap(BAR / 2.0).center_y().justify_end();
    r.clip_x().a11y_hidden().children(bars)
}

fn cancel(word: bool, small: f32, has: f32, l: &Look) -> El {
    let t = &l.t;
    let high = l.tall(32.0);
    let r = row()
        .key("undictate")
        .role("button")
        .label("Cancel dictating")
        .focusable(true)
        .h(high)
        .my((32.0 - high) / 2.0)
        .center()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(t.hov)
        .on_press(App::undictate);
    if !word {
        return r.w(small).child(ic(&icons::X, 16.0, t.ink));
    }
    let r = r.px(8.0).gap(8.0).child(ic(&icons::X, 16.0, t.ink)).child(text("Cancel").font(theme::row()).color(t.ink).nowrap());
    r.children((!l.finger && has >= KEYED).then(|| cap("esc", l)))
}

fn finish(v: &Voice, word: bool, small: f32, l: &Look) -> El {
    let t = &l.t;
    let ends = v.phase == Phase::Ending;
    let (fill, ink) = if ends { (t.line, t.mut_) } else { (t.main, t.on_main) };
    let high = if l.finger { 40.0 } else { 32.0 };
    let r = row()
        .key("dictated")
        .role("button")
        .label("Done")
        .focusable(!ends)
        .h(high)
        .my((32.0 - high) / 2.0)
        .center()
        .shrink_by(0.0)
        .radius(if l.finger { high / 2.0 } else { theme::round(8.0) })
        .fill(fill)
        .child(ic(&icons::CHECK, 16.0, ink));
    let r = if word { r.px(12.0).gap(8.0).child(text("Done").font(theme::row_b()).color(ink).nowrap()) } else { r.w(small) };
    if ends { r } else { r.on_press(App::dictated_all) }
}

/// A key, drawn as the key it is.
pub fn cap(key: &str, l: &Look) -> El {
    let c = row().h(20.0).px(6.0).center().shrink_by(0.0).radius(theme::round(5.0)).border(1.0, l.t.line);
    c.child(key_hint(key, l).nowrap())
}

/// Over a box you cancelled a dictation in: what went, and its way back.
pub fn took(app: &App, key: &str, l: &Look) -> Option<El> {
    if !app.took_from(key) {
        return None;
    }
    let t = &l.t;
    let high = l.tall(28.0);
    let of = key.to_owned();
    let undo = row()
        .key("untake")
        .role("button")
        .label("Undo")
        .focusable(true)
        .h(high)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(t.hov)
        .child(text("Undo").font(theme::small_b()).color(t.ink).nowrap())
        .children((!l.finger).then(|| cap("\u{2318}Z", l)))
        .on_press(move |s: &mut App| {
            s.untake(&of);
        });
    let says = text("Took out what you said").font(theme::small()).color(t.mut_).truncate().shrink().min_w(0.0);
    let line =
        row().key("took").role("status").w_full().h(high).px(16.0).gap(8.0).center_y().child(ic(&icons::MIC, 14.0, t.mut_)).child(says);
    Some(col().w_full().pb(4.0).child(line.child(undo)))
}
