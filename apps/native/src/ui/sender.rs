//! A message you didn't write: a quiet line on the left that says who sent it, its words under it when you want them.
//! Check-ins that follow each other are a line each, but the last.

use rune::{El, Icon, col, el, row, text};

use super::{Look, ic};
use crate::icons;
use crate::sender::{Who, first};
use crate::state::{App, Turn};
use crate::theme;

/// What marks its words, and a whole folded check-in, as opened: no step has these numbers.
const WORDS: u64 = u64::MAX;
const WHOLE: u64 = u64::MAX - 1;

/// Its mark, its line and the words under it.
fn says(app: &App, id: &str, turn: &Turn) -> (&'static Icon, String, String) {
    let words = turn.prompt.trim().to_owned();
    let named = |i: &'static Icon, lead: &str| {
        let (name, rest) = first(&words);
        (i, if lead.is_empty() { name } else { format!("{lead}: {name}") }, rest.to_owned())
    };
    match &turn.who {
        Who::You | Who::By(_) => (&icons::PEN, String::new(), words),
        Who::Check(on) if on.is_empty() => named(&icons::CLOCK, "It checked back"),
        Who::Check(on) => (&icons::CLOCK, format!("It checked on {on}"), words),
        Who::Shorter => (&icons::ANSWER, "Its conversation was made shorter".to_owned(), String::new()),
        Who::Wisp => named(&icons::SPARK, ""),
        Who::Crew => {
            let who = app.task(id).and_then(|t| app.member(crate::crew::of(t))).map_or("", |m| wisp_view::model::s(m, "name"));
            named(&icons::CREW, who)
        }
        Who::Lead => {
            (&icons::HAND, if turn.idx == 0 { "What it was asked to do" } else { "More from the task it helps" }.to_owned(), words)
        }
        Who::Agent => (&icons::HAND, "An agent asked for this".to_owned(), words),
        Who::Task(from) => {
            let from = app.task(from).map_or("Another task", |t| wisp_view::model::s(t, "title"));
            (&icons::HAND, format!("From {from}"), words)
        }
    }
}

fn line(key: &str, i: &'static Icon, says: String, aside: String, folds: Option<bool>, l: &Look) -> El {
    let turned = folds.map(|open| el().rotate(if open { 90.0 } else { 0.0 }).child(ic(&icons::CHEV, 12.0, l.t.mut_)));
    let r = row()
        .key(key.to_owned())
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .center_y()
        .child(ic(i, 16.0, l.t.mut_))
        .child(text(says).font(theme::row()).color(l.t.ink).truncate().shrink().min_w(0.0))
        .children((!aside.is_empty()).then(|| text(aside).font(theme::small()).color(l.t.mut_).nowrap()))
        .children(turned);
    if folds.is_some() { r.role("button").focusable(true) } else { r }
}

fn when(turn: &Turn) -> String {
    if turn.by.at > 0 { crate::clock::said(turn.by.at, crate::state::now_ms()) } else { String::new() }
}

/// The message, when it isn't yours.
pub fn view(app: &App, id: &str, turn: &Turn, l: &Look) -> Option<El> {
    if matches!(turn.who, Who::You | Who::By(_)) {
        return None;
    }
    let (i, name, words) = says(app, id, turn);
    let key = (turn.id.clone(), WORDS);
    // a search looks in the words too, so they're in sight while you do
    let open = app.opened.contains(&key) || app.seek.is_some();
    let head = line("from", i, name, when(turn), (!words.is_empty()).then_some(open), l);
    let head = if words.is_empty() { head } else { head.on_press(move |s: &mut App| s.toggle_open(&key)) };
    // a task somebody else began: what it's for is in sight
    let begins = turn.idx == 0 && !open;
    let under = (open || begins).then_some(()).filter(|()| !words.is_empty()).map(|()| {
        let said = text(words.clone()).key("words").font(theme::row()).color(l.t.mut_).wrap().selectable(true).w_full();
        let said = if begins { said.max_lines(3) } else { said };
        el().w_full().pl(24.0).pb(4.0).child(crate::seek::plain(&words, l.t.dark).into_iter().fold(said, El::text_highlight))
    });
    Some(col().key("asked").w_full().child(head).children(under))
}

/// A check-in with another after it, as one line: when, and what came of it.
pub fn folded(app: &App, id: &str, turn: &Turn, l: &Look) -> Option<El> {
    let check = |t: &Turn| matches!(t.who, Who::Check(_));
    let all = app.turns_of(id);
    let next = all.binary_search_by_key(&turn.idx, |t| t.idx).ok().and_then(|i| all.get(i + 1));
    if !check(turn) || turn.status != "done" || !next.is_some_and(check) || app.seek.is_some() {
        return None;
    }
    let key = (turn.id.clone(), WHOLE);
    if app.opened.contains(&key) {
        return None;
    }
    let hero = turn.blocks.iter().find_map(|b| Some(wisp_view::model::s(b, "title")).filter(|x| !x.is_empty()));
    let came = super::home::first_line(&turn.answer);
    let came = if came.is_empty() { hero.unwrap_or("Nothing to say").to_owned() } else { came };
    let r = line("folded", &icons::CLOCK, came, when(turn), Some(false), l);
    Some(col().key(format!("turn-{}", turn.id)).w_full().child(r.on_press(move |s: &mut App| s.toggle_open(&key))))
}
