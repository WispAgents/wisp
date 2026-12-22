//! Finding words in the open task (⌘F): what you and the agent wrote, read here, and what its steps ran and printed,
//! which the wisp looks through.

use std::cell::RefCell;
use std::ops::Range;

use rune::TextHighlight;
use rune::{TextEdit, Tx};
use rune_kit::markdown::{Case, Highlight, Markdown};
use serde_json::{Value, json};
use wisp_runtime_api::feed::ItemKind;
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::{App, Page, Turn};

/// Shorter than this, everything matches.
const LEAST: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    turn: String,
    /// the line it's in, when it's in a step: that isn't in sight by itself
    pub line: String,
    /// its mark in the text it's in, when it has one of its own
    mark: String,
    /// the step it's in
    step: u64,
}

#[derive(Default)]
pub struct Seek {
    pub q: TextEdit,
    pub hits: Vec<Match>,
    pub at: usize,
    /// the first ones came after you typed: go there on the next frame
    late: bool,
    task: String,
}

thread_local! {
    /// The words looked for now: every text of the conversation marks them as it's drawn.
    static WORDS: RefCell<String> = const { RefCell::new(String::new()) };
    /// The mark you're on.
    static NOW: RefCell<String> = const { RefCell::new(String::new()) };
}

/// A mark's name: which text it's in, and which one there.
fn named(src: &str, n: usize) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    src.hash(&mut h);
    format!("hit-{:x}-{n}", h.finish())
}

fn on(name: &str) -> bool {
    NOW.with_borrow(|x| x == name)
}

/// Where the words looked for are in `src`, for a text drawn from markdown.
#[must_use]
pub fn marks(src: &str) -> Vec<(Range<usize>, Highlight)> {
    WORDS.with_borrow(|w| {
        if w.is_empty() {
            return Vec::new();
        }
        let found = Markdown::find(src, w, Case::Insensitive).into_iter().flatten().enumerate();
        found
            .map(|(n, r)| {
                let name = named(src, n);
                (r, Highlight::new().current_match(on(&name)).key(name))
            })
            .collect()
    })
}

/// The same for a plain text.
#[must_use]
pub fn plain(src: &str, dark: bool) -> Vec<TextHighlight> {
    let found = WORDS.with_borrow(|w| if w.is_empty() { Vec::new() } else { ranges(src, w) });
    let mark = |(n, r)| {
        let name = named(src, n);
        crate::kit(&crate::theme::Theme::of(dark)).find_highlight(r, on(&name)).key(name)
    };
    found.into_iter().enumerate().map(mark).collect()
}

fn ranges(src: &str, w: &str) -> Vec<Range<usize>> {
    let (low, w) = (src.to_lowercase(), w.to_lowercase());
    // a letter whose small form is longer would put every mark after it off
    if w.is_empty() || low.len() != src.len() {
        return Vec::new();
    }
    low.match_indices(&w).map(|(i, m)| i..i + m.len()).filter(|r| src.is_char_boundary(r.start) && src.is_char_boundary(r.end)).collect()
}

/// Whether a block that isn't prose says it: a table, a list, a test's name.
fn holds(b: &Value, w: &str) -> bool {
    match b {
        Value::String(x) => x.to_lowercase().contains(w),
        Value::Array(a) => a.iter().any(|x| holds(x, w)),
        Value::Object(o) => o.iter().any(|(k, x)| !matches!(k.as_str(), "type" | "html" | "tone" | "status") && holds(x, w)),
        _ => false,
    }
}

/// Every place the words are in what a turn shows by itself, from its top.
fn shown(app: &App, t: &Turn, w: &str) -> Vec<Match> {
    let hit = |mark: String| Match { turn: t.id.clone(), line: String::new(), mark, step: 0 };
    let asked = crate::ui::task::asked_words(t);
    let mut out: Vec<Match> = ranges(&asked, w).iter().enumerate().map(|(n, _)| hit(named(&asked, n))).collect();
    let prose = |src: &str| Markdown::find(src, w, Case::Insensitive).into_iter().flatten().count();
    for src in crate::ui::task::told(app, t) {
        out.extend((0..prose(&src)).map(|n| hit(named(&src, n))));
    }
    for (i, b) in t.blocks.iter().enumerate() {
        let src = s(b, "text");
        if s(b, "type") == "markdown" {
            out.extend((0..prose(src)).map(|n| hit(named(src, n))));
        } else if holds(b, w) {
            out.push(hit(format!("block-{i}")));
        }
    }
    out
}

/// In the order of the conversation: what a turn shows, then what's in its steps.
fn in_order(turns: &[Turn], mut out: Vec<Match>, steps: Vec<Match>) -> Vec<Match> {
    out.extend(steps);
    out.sort_by_key(|m| turns.iter().position(|t| t.id == m.turn));
    out
}

impl App {
    pub fn open_seek(&mut self, tx: &mut Tx) {
        let Page::Task(id) = &self.page else { return };
        if self.seek.as_ref().is_none_or(|x| x.task != *id) {
            self.seek = Some(Seek { task: id.clone(), ..Seek::default() });
        }
        tx.focus_when_shown("seek-in", true);
    }

    pub fn end_seek(&mut self) {
        self.seek = None;
        WORDS.set(String::new());
        NOW.set(String::new());
    }

    fn own_hits(&self, w: &str) -> Vec<Match> {
        self.turns.iter().flat_map(|t| shown(self, t, w)).collect()
    }

    /// What the wisp found in a step. The agent's words are steps too: those are read here already.
    fn step_hit(&self, h: &Value, w: &str) -> Option<Match> {
        let (turn, seq) = (s(h, "turnId"), h.get("seq").and_then(Value::as_u64)?);
        let t = self.turns.iter().find(|t| t.id == turn)?;
        let (reducer, _) = t.feed(self.open.as_ref()?, &self.feed_prefs());
        let i = reducer.items().find(|i| i.id == seq || i.out.as_ref().is_some_and(|o| o.seq == seq));
        if i.is_some_and(|i| matches!(i.kind, ItemKind::Text)) {
            return None;
        }
        let mark = i.and_then(|i| {
            let texts = [i.detail.clone(), i.out.as_ref().map(|o| crate::ui::task::end_of(&o.text))];
            texts.into_iter().flatten().find(|x| !ranges(x, w).is_empty()).map(|x| named(&x, 0))
        });
        let line = s(h, "snippet").trim().to_owned();
        Some(Match { turn: turn.to_owned(), line, mark: mark.unwrap_or_default(), step: i.map_or(0, |i| i.id) })
    }

    pub fn seek_typed(&mut self, tx: &mut Tx) {
        let Some(x) = &self.seek else { return };
        let (w, id) = (x.q.text.trim().to_lowercase(), x.task.clone());
        let w = if w.chars().count() < LEAST { String::new() } else { w };
        WORDS.set(w.clone());
        let own = if w.is_empty() { Vec::new() } else { self.own_hits(&w) };
        let hits = in_order(&self.turns, own, Vec::new());
        if let Some(x) = &mut self.seek {
            // the newest is what you most likely mean
            (x.at, x.hits) = (hits.len().saturating_sub(1), hits);
        }
        self.show_hit(tx);
        if w.is_empty() {
            return;
        }
        let came = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let Ok(v) = r else { return };
            if me.seek.as_ref().is_none_or(|x| x.q.text.trim().to_lowercase() != w) {
                return;
            }
            let steps = v.get("hits").and_then(Value::as_array).into_iter().flatten();
            let steps = steps.filter_map(|h| me.step_hit(h, &w)).collect();
            let hits = in_order(&me.turns, me.own_hits(&w), steps);
            if let Some(x) = &mut me.seek {
                let was = x.hits.get(x.at).cloned();
                x.at = was.and_then(|w| hits.iter().position(|h| *h == w)).unwrap_or(hits.len().saturating_sub(1));
                x.late = x.hits.is_empty();
                x.hits = hits;
            }
        });
        let q = self.seek.as_ref().map_or_else(String::new, |x| x.q.text.trim().to_owned());
        // all of them: left out, the wisp looks only through the turns it hasn't sent whole
        let turns: Vec<&str> = self.turns.iter().map(|t| t.id.as_str()).collect();
        let turns = json!(turns);
        self.on(&id).cmd("runtime.searchTask", json!({ "id": id, "query": q, "turnIds": turns }), For::Then(came));
    }

    /// The next one down (or up), around the ends.
    pub fn seek_on(&mut self, back: bool, tx: &mut Tx) {
        let Some(x) = &mut self.seek else { return };
        let n = x.hits.len();
        if n == 0 {
            return;
        }
        x.at = if back { (x.at + n - 1) % n } else { (x.at + 1) % n };
        self.show_hit(tx);
    }

    /// What a step held came back, and nothing before it was found.
    pub fn seek_late(&mut self, tx: &mut Tx) -> bool {
        let late = self.seek.as_mut().is_some_and(|x| std::mem::take(&mut x.late));
        if late {
            self.show_hit(tx);
        }
        late
    }

    fn show_hit(&mut self, tx: &mut Tx) {
        let Some(m) = self.seek.as_ref().and_then(|x| x.hits.get(x.at)).cloned() else { return };
        NOW.set(m.mark.clone());
        self.spot.still = true;
        self.unfold(&m);
        // a step whose words are cut out of what it shows: the step itself
        let mark = if m.mark.is_empty() { format!("row-{}", m.step) } else { m.mark };
        tx.scroll_key_to(format!("{}/{mark}", m.turn), 160.0);
    }

    /// Opens the step a match is in, and what it's folded into.
    fn unfold(&mut self, m: &Match) {
        if m.step == 0 {
            return;
        }
        let Some((t, o)) = self.turns.iter().find(|t| t.id == m.turn).zip(self.open.as_ref()) else { return };
        let (_, rows) = t.feed(o, &self.feed_prefs());
        let keys: Vec<u64> = rows.iter().flat_map(|r| crate::ui::task::way_to(r, m.step)).collect();
        self.opened.extend(keys.into_iter().map(|k| (m.turn.clone(), k)));
    }
}

#[cfg(test)]
mod tests {
    use super::ranges;

    #[test]
    fn words_are_found_whatever_their_case() {
        assert_eq!(ranges("Limit the limit", "LIMIT"), vec![0..5, 10..15]);
        assert_eq!(ranges("été Été", "été"), vec![0..5, 6..11]);
        assert_eq!(ranges("abc", ""), [] as [std::ops::Range<usize>; 0]);
        assert!(ranges("İ limit", "limit").is_empty(), "a letter that grows is left unmarked, never marked wrong");
    }
}
