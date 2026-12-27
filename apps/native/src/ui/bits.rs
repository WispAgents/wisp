//! What plugins put in the app by themselves (ADR-0285), drawn: words on a row, a line, a drawing, a tab.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_runtime_api::feed::{Item, ItemStatus};

use super::Look;
use crate::bits::{Bit, Part, parts};
use crate::panel::Tab;
use crate::state::App;
use crate::theme;

/// About what a letter takes at this size.
const LETTER: f32 = 7.5;

fn words(b: &Bit, l: &Look) -> El {
    let c = if b.tone.is_empty() { l.t.mut_ } else { super::piece::tone(&b.tone, l) };
    text(b.text.clone()).font(theme::small()).color(c).nowrap().shrink_by(0.0)
}

/// On a task's row.
pub fn marks(app: &App, id: &str, l: &Look) -> Vec<El> {
    app.bits.marks(id).into_iter().take(2).enumerate().map(|(i, b)| words(b, l).key(format!("mark-{i}"))).collect()
}

/// A line of them: the ones there's no room for aren't drawn.
fn line(key: &'static str, bits: &[&Bit], task: Option<&str>, room: f32, l: &Look) -> Option<El> {
    let mut left = room;
    let fit = bits.iter().take_while(|b| {
        #[allow(clippy::cast_precision_loss)] // a few letters
        let w = b.text.chars().count() as f32 * LETTER + 16.0;
        left -= w;
        left >= 0.0
    });
    let all: Vec<El> = fit
        .enumerate()
        .map(|(i, b)| {
            let e = words(b, l).key(format!("{key}-{i}"));
            let Some(act) = b.act.clone() else { return e };
            let of = task.map(str::to_owned);
            row()
                .key(format!("{key}-do-{i}"))
                .role("button")
                .label(b.text.clone())
                .focusable(true)
                .h(l.tall(24.0))
                .center_y()
                .shrink_by(0.0)
                .px(8.0)
                .mx(-8.0)
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov)
                .child(e)
                .on_press(move |s: &mut App| s.start_act(&act, of.as_deref()))
        })
        .collect();
    (!all.is_empty()).then(|| row().key(key).w_full().min_w(0.0).gap(16.0).center_y().children(all))
}

/// Under a task's last answer.
pub fn under(app: &App, id: &str, last: bool, l: &Look) -> Option<El> {
    line("under-bits", &app.bits.unders(id), Some(id), l.col, l).filter(|_| last).map(|e| e.mt(12.0))
}

/// Under the prompt box.
pub fn foot(app: &App, room: f32, l: &Look) -> Option<El> {
    line("foot-bits", &app.bits.foot(), None, room, l).map(|e| e.px(12.0).pt(8.0))
}

/// A code block as a plugin draws it.
pub fn code(app: &App, id: &str, lang: &str, body: &str, l: &Look) -> Option<El> {
    let (p, n) = app.drawing(false, lang, &json!({ "text": body, "lang": lang, "task": about(app, id) }))?;
    Some(col().w_full().mt(12.0).child(super::piece::drawn(app, p, &n, l)))
}

/// What a step did, as a plugin draws it. One whose words hold secrets stays the app's.
pub fn step(app: &App, id: &str, i: &Item, l: &Look) -> Option<El> {
    if i.status == ItemStatus::Running || i.out.as_ref().is_some_and(|o| o.env) {
        return None;
    }
    let name = serde_json::to_value(i.tool?).ok()?;
    let out = i.out.as_ref().map_or("", |o| o.text.as_str());
    let v = json!({ "text": i.detail, "out": out, "task": about(app, id) });
    let (p, n) = app.drawing(true, name.as_str()?, &v)?;
    Some(col().key("ran").w_full().mt(2.0).mb(8.0).child(super::piece::drawn(app, p, &n, l)))
}

fn about(app: &App, id: &str) -> Value {
    app.task(id).map_or(Value::Null, crate::change::about)
}

/// Prose, with the code blocks plugins draw in their place. `prose` draws a run of words by its number.
pub fn prose(app: &App, id: &str, said: &str, l: &Look, prose: impl Fn(usize, &str) -> El) -> El {
    let langs = app.drawn_langs();
    if langs.is_empty() {
        return prose(0, said);
    }
    let all = parts(said, &langs);
    let own: Vec<Option<El>> = all
        .iter()
        .map(|p| match p {
            Part::Code { lang, text } => code(app, id, lang, text, l),
            Part::Words(_) => None,
        })
        .collect();
    if own.iter().all(Option::is_none) {
        return prose(0, said);
    }
    let of = |(i, (p, own)): (usize, (&Part, Option<El>))| match (p, own) {
        (_, Some(e)) => e.key(format!("own-{i}")).mb(12.0),
        (Part::Words(t), None) => prose(i, t),
        (Part::Code { lang, text }, None) => prose(i, &format!("````{lang}\n{text}\n````")),
    };
    col().key("with-own").w_full().children(all.iter().zip(own).enumerate().map(of).collect::<Vec<_>>())
}

/// A plugin's tab beside the task.
pub fn tab(app: &App, l: &Look) -> El {
    debug_assert_eq!(app.panel.tab, Some(Tab::Piece));
    let Some(p) = app.ran.iter().find(|p| p.place == crate::bits::BESIDE) else { return el() };
    if p.html.is_some() {
        return super::piece::own(p, None, l);
    }
    let body = col().w_full().px(20.0).pb(20.0).child(super::piece::view(app, p, l));
    col().key("piece-tab").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(body)
}
