//! What a file's own words mean, in the panel's editor: what's wrong in it, what fits at the caret, where a name is
//! used, and a name or some words changed everywhere. A language's server on that computer answers where there is one;
//! without it the file's own words are offered, and names are looked for as words.

use crate::sys::Instant;
use std::collections::BTreeSet;
use std::ops::Range;
use std::time::Duration;

use rune::{Key, KeyEvent, TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::files::name_at;
use crate::review::n;
use crate::state::App;
use crate::ui::Card;

/// How long after a key the file is looked through.
const REST: Duration = Duration::from_millis(400);
/// As many as the list shows.
pub const SHOWN: usize = 8;
/// Files changed at once, at most.
const MOST: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub at: Range<usize>,
    pub line: usize,
    pub bad: bool,
    pub say: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub label: String,
    pub detail: String,
    insert: String,
}

#[derive(Debug, Default)]
pub struct Lens {
    /// the file these are about
    path: String,
    pub problems: Vec<Problem>,
    /// when it's looked through again
    due: Option<Instant>,
    /// everything that can stand where the word at the caret starts
    all: Vec<Offer>,
    from: usize,
    pub offers: Vec<Offer>,
    pub at: usize,
    /// the name whose uses the finder shows
    pub uses: Option<String>,
    /// what the found words become, once you asked to change them
    pub swap: Option<TextEdit>,
}

/// Where a line and column are in a text, both from 1, the column as editors count it.
fn byte_at(text: &str, line: usize, col: usize) -> usize {
    let from = if line <= 1 { 0 } else { text.match_indices('\n').nth(line - 2).map_or(text.len(), |x| x.0 + 1) };
    let row = text[from..].split('\n').next().unwrap_or_default();
    let mut left = col.saturating_sub(1);
    for (i, c) in row.char_indices() {
        if left == 0 {
            return from + i;
        }
        left = left.saturating_sub(c.len_utf16());
    }
    from + row.len()
}

fn problems(text: &str, v: &Value) -> Vec<Problem> {
    let num = |x: &Value, k: &str| usize::try_from(n(x, k)).unwrap_or(1).max(1);
    let each = v.get("diagnostics").and_then(Value::as_array).into_iter().flatten().filter(|x| s(x, "severity") != "info");
    let mut out: Vec<Problem> = each
        .map(|x| {
            let line = num(x, "line");
            let from = byte_at(text, line, num(x, "col"));
            let word = name_at(text, from).len();
            let one = text[from..].chars().next().filter(|c| *c != '\n').map_or(0, char::len_utf8);
            let to = if word > 0 && text[from..].starts_with(name_at(text, from)) { from + word } else { from + one };
            Problem { at: from..to, line, bad: s(x, "severity") == "error", say: s(x, "message").trim().to_owned() }
        })
        .collect();
    out.sort_by_key(|p| p.at.start);
    out
}

/// Where the word that ends at the caret starts.
fn word_start(text: &str, at: usize) -> usize {
    let word = text.get(..at).map_or("", |t| t.rsplit(|c: char| !c.is_alphanumeric() && c != '_' && c != '$').next().unwrap_or_default());
    at - word.len()
}

/// The file's own words, for a language nothing on that computer knows.
fn own_words(text: &str, from: usize, word: &str) -> Vec<Offer> {
    if word.chars().count() < 2 {
        return Vec::new();
    }
    let mut seen = BTreeSet::new();
    let words = text.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$');
    words
        .filter(|w| w.len() > 3 && !w.starts_with(|c: char| c.is_ascii_digit()) && w.as_ptr() as usize != text.as_ptr() as usize + from)
        .filter(|w| *w != word && seen.insert(*w))
        .map(|w| Offer { label: w.to_owned(), detail: String::new(), insert: w.to_owned() })
        .collect()
}

/// The ones that fit what's typed: those that begin so, in their own order, then those that have it inside.
fn fitting(all: &[Offer], word: &str) -> Vec<Offer> {
    let word = word.to_lowercase();
    let label = |o: &Offer| o.label.trim_start_matches(['.', '\u{2022}', ' ']).to_lowercase();
    let begins = all.iter().filter(|o| label(o).starts_with(&word));
    let inside = all.iter().filter(|o| word.len() > 1 && !label(o).starts_with(&word) && label(o).contains(&word));
    let mut out: Vec<Offer> = begins.chain(inside).take(60).cloned().collect();
    out.dedup_by(|a, b| a.label == b.label && a.insert == b.insert);
    // nothing to choose: it's what's there
    if let [one] = &out[..]
        && one.insert.to_lowercase() == word
    {
        out.clear();
    }
    out
}

/// A text with these words for those, and how many there were.
fn swapped(text: &str, what: &str, with: &str) -> Option<(String, usize)> {
    let many = text.matches(what).count();
    (many > 0).then(|| (text.replace(what, with), many))
}

/// Words changed in many files: those still to do, and what each held.
#[derive(Debug, Default)]
struct Swap {
    task: String,
    what: String,
    with: String,
    left: Vec<String>,
    /// path, what it held, what it's known by now
    was: Vec<(String, String, String)>,
    many: usize,
    bad: String,
}

impl App {
    /// The file that's open, asked about at a place.
    pub(crate) fn ask_server(&mut self, op: &str, at: usize, f: impl FnOnce(&mut Self, Value) + Send + 'static) {
        let Some(x) = &self.panel.file else { return };
        let (line, col) = crate::ui::hint::place(&x.text.text, at);
        let id = self.draft_key().to_owned();
        let args = json!({ "id": id, "op": op, "path": x.path, "text": x.text.text, "line": line, "col": col });
        self.then(&id, "lsp.ask", args, move |s, r| f(s, r.unwrap_or(Value::Null)));
    }

    /// The file changed under your keys, or was read just now.
    pub fn file_typed(&mut self) {
        let Some(f) = &self.panel.file else { return };
        if self.lens.path != f.path {
            self.lens = Lens { path: f.path.clone(), ..Lens::default() };
        }
        self.lens.due = Some(Instant::now() + REST);
        self.link.wake_ms(REST.as_millis().try_into().unwrap_or(400) + 5);
        let Some(f) = self.panel.file.as_ref().filter(|f| f.changed()) else { return };
        let (at, (a, b)) = (f.text.range().1, f.text.range());
        let from = word_start(&f.text.text, at);
        let word = f.text.text[from..at].to_owned();
        let after_dot = f.text.text[..from].ends_with('.') || f.text.text[..from].ends_with("::");
        if a != b || (word.is_empty() && !after_dot) || word.starts_with(|c: char| c.is_ascii_digit()) {
            return self.no_offers();
        }
        if self.lens.from == from && !self.lens.all.is_empty() {
            self.lens.offers = fitting(&self.lens.all, &word);
            self.lens.at = 0;
            if !self.lens.offers.is_empty() {
                return;
            }
        }
        self.offer_here();
    }

    /// What can stand at the caret, asked for.
    pub fn offer_here(&mut self) {
        let Some(f) = &self.panel.file else { return };
        let (path, at) = (f.path.clone(), f.text.range().1);
        let from = word_start(&f.text.text, at);
        self.ask_server("completion", at, move |s, v| {
            // you may have typed on: it's still right for the word it was asked for
            let Some(f) = s.panel.file.as_ref().filter(|f| f.path == path) else { return };
            let now = f.text.range().1;
            if now < from || word_start(&f.text.text, now) != from {
                return;
            }
            let word = f.text.text[from..now].to_owned();
            let items = v.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
            let get = |x: &Value, k: &str| wisp_view::model::s(x, k).to_owned();
            let mut all: Vec<Offer> =
                items.iter().map(|x| Offer { label: get(x, "label"), detail: get(x, "detail"), insert: get(x, "insert") }).collect();
            if all.is_empty() {
                all = own_words(&f.text.text, from, &word);
            }
            s.lens.offers = fitting(&all, &word);
            (s.lens.from, s.lens.at, s.lens.all) = (from, 0, all);
        });
    }

    pub fn no_offers(&mut self) {
        self.lens.offers.clear();
        self.lens.all.clear();
    }

    pub fn take_fit(&mut self, i: usize) {
        let Some(o) = self.lens.offers.get(i).cloned() else { return };
        let from = self.lens.from;
        self.no_offers();
        if let Some(f) = self.panel.file.as_mut().filter(|f| f.text.text.is_char_boundary(from)) {
            let at = f.text.range().1;
            f.text.set_selection(from, at);
            f.text.insert(&o.insert);
        }
        self.focus = Some(self.editor_now());
        self.lens.due = Some(Instant::now() + REST);
        self.link.wake_ms(REST.as_millis().try_into().unwrap_or(400) + 5);
    }

    /// Looks through the file once your hands rest.
    pub fn lens_due(&mut self) {
        if self.lens.due.is_none_or(|x| x > Instant::now()) {
            return;
        }
        self.lens.due = None;
        let Some(f) = &self.panel.file else { return };
        let (path, text) = (f.path.clone(), f.text.text.clone());
        self.ask_server("diagnostics", 0, move |s, v| {
            if s.panel.file.as_ref().is_some_and(|f| f.path == path && f.text.text == text) {
                s.lens.problems = problems(&text, &v);
            }
        });
    }

    /// The next thing wrong after the caret, round to the first.
    pub fn next_problem(&mut self) {
        let Some(f) = &mut self.panel.file else { return };
        let at = f.text.range().1;
        let all = &self.lens.problems;
        let Some(p) = all.iter().find(|p| p.at.start > at).or_else(|| all.first()).cloned() else {
            return self.say("Nothing wrong was found in it".to_owned());
        };
        f.text.set_caret(p.at.start);
        self.go_to_line(p.line);
    }

    /// The editor's own keys. True: it was one.
    pub fn editor_key(&mut self, e: &KeyEvent, tx: &mut Tx) -> bool {
        let caret = self.panel.file.as_ref().map_or(0, |f| f.text.range().1);
        if !self.lens.offers.is_empty() && !e.mods.cmd && !e.mods.alt {
            let many = self.lens.offers.len();
            match &e.key {
                Key::Down if !e.mods.shift => self.lens.at = (self.lens.at + 1) % many,
                Key::Up if !e.mods.shift => self.lens.at = (self.lens.at + many - 1) % many,
                Key::Enter | Key::Tab if !e.mods.shift => self.take_fit(self.lens.at),
                Key::Escape => self.no_offers(),
                Key::Left | Key::Right | Key::Home | Key::End => {
                    self.no_offers();
                    return false;
                }
                _ => return self.editor_call(e, caret, tx),
            }
            return true;
        }
        self.editor_call(e, caret, tx)
    }

    fn editor_call(&mut self, e: &KeyEvent, caret: usize, tx: &mut Tx) -> bool {
        match &e.key {
            _ if e.is_command('s') => self.save_file(),
            Key::Text(t) if t == " " && e.mods.ctrl => self.offer_here(),
            Key::Function(8) => self.next_problem(),
            Key::Function(12) if e.mods.shift => self.uses_of(caret),
            Key::Function(12) => self.go_to_name(caret),
            Key::Function(2) => self.rename_name(caret, tx),
            _ => return false,
        }
        true
    }

    /// Where the name at that place is used.
    pub fn uses_of(&mut self, at: usize) {
        let Some(f) = &self.panel.file else { return };
        let name = name_at(&f.text.text, at).to_owned();
        if name.is_empty() {
            return self.say("Put the caret on a name first".to_owned());
        }
        self.ask_server("references", at, move |s, v| {
            let hits = v.get("hits").and_then(Value::as_array).cloned().unwrap_or_default();
            if !hits.is_empty() {
                return s.show_uses(name, hits);
            }
            let id = s.draft_key().to_owned();
            s.then(&id.clone(), "worktrees.grep", json!({ "id": id, "q": name }), move |s, r| {
                let hits = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
                // as a word of its own
                let whole = |h: &&Value| {
                    let t = wisp_view::model::s(h, "text");
                    t.match_indices(name.as_str()).any(|(i, _)| name_at(t, i) == name)
                };
                let hits: Vec<Value> = hits.iter().filter(whole).cloned().collect();
                s.show_uses(name, hits);
            });
        });
    }

    fn show_uses(&mut self, name: String, hits: Vec<Value>) {
        if hits.is_empty() {
            return self.say(format!("{name} isn't used anywhere else"));
        }
        self.pop_q = TextEdit::new("");
        self.hits = hits;
        // twice on one line is one line
        self.hits.dedup_by(|a, b| (s(a, "path"), n(a, "line")) == (s(b, "path"), n(b, "line")));
        self.hit = 0;
        self.lens.uses = Some(name);
        self.lens.swap = None;
        self.card = Some(Card::Files);
        self.focus = Some("files-q");
    }

    /// Another name for what's at that place, wherever it's used.
    pub fn rename_name(&mut self, at: usize, tx: &mut Tx) {
        let Some(f) = &self.panel.file else { return };
        let name = name_at(&f.text.text, at).to_owned();
        if name.is_empty() {
            return self.say("Put the caret on a name first".to_owned());
        }
        if f.changed() {
            return self.say("Save the file first: its new name goes into every file that uses it".to_owned());
        }
        let was = name.clone();
        let sheet = Sheet::new(&format!("Rename {name}"), "Rename", move |s, v| {
            let to = wisp_view::model::s(&v, "to").trim().to_owned();
            if to.is_empty() || to == was {
                return;
            }
            let Some(f) = &s.panel.file else { return };
            let (line, col) = crate::ui::hint::place(&f.text.text, at);
            let id = s.draft_key().to_owned();
            let args = json!({ "id": id, "op": "rename", "path": f.path, "line": line, "col": col, "newName": to });
            let was = was.clone();
            s.then(&id.clone(), "lsp.ask", args, move |s, r| match r {
                Ok(v) if n(&v, "count") > 0 => {
                    let files = v.get("files").and_then(Value::as_array).map_or(0, Vec::len);
                    s.say(format!("Renamed {was} to {to} in {}", many(files, "file")));
                    s.read_file_again();
                    s.files_again_of(&id);
                }
                Ok(v) if wisp_view::model::s(&v, "lsp").is_empty() => {
                    s.say(
                        "It takes the language's server to rename safely. \u{201c}What is it?\u{201d} on a name can install it".to_owned(),
                    );
                }
                Ok(_) => s.say(format!("{was} can't be renamed there")),
                Err(e) => s.say(e),
            });
        });
        self.open_sheet(sheet.with(field("to", "New name", Kind::Line).is(&name).must()), tx);
    }

    /// The words found, changed in every file that has them.
    pub fn swap_all(&mut self) {
        let what = self.pop_q.text.trim().to_owned();
        let Some(with) = self.lens.swap.as_ref().map(|x| x.text.clone()) else { return };
        let files = self.swap_files();
        if what.is_empty() || files.is_empty() || what == with {
            return;
        }
        if self.panel.file.iter().chain(&self.panel.by).any(crate::files::Opened::changed) {
            return self.say("Save the files that are open first".to_owned());
        }
        self.card = None;
        let task = self.draft_key().to_owned();
        self.swap_next(Swap { task, what, with, left: files, ..Swap::default() });
    }

    /// The files whose words are just as they're typed.
    pub fn swap_files(&self) -> Vec<String> {
        let q = self.pop_q.text.trim();
        let all: BTreeSet<String> =
            self.hits.iter().filter(|h| !q.is_empty() && s(h, "text").contains(q)).map(|h| s(h, "path").to_owned()).collect();
        all.into_iter().collect()
    }

    fn swap_next(&mut self, mut w: Swap) {
        let Some(path) = w.left.pop() else { return self.swap_more(w) };
        let id = w.task.clone();
        self.then(&id.clone(), "worktrees.source", json!({ "id": id, "path": path }), move |a, r| {
            let v = r.unwrap_or(Value::Null);
            let Some((text, many)) = swapped(s(&v, "text"), &w.what, &w.with) else { return a.swap_next(w) };
            let args = json!({ "id": id, "path": path, "text": text, "hash": s(&v, "hash") });
            let was = s(&v, "text").to_owned();
            a.then(&id, "worktrees.save", args, move |a, r| {
                match r {
                    Ok(v) => {
                        w.was.push((path, was, s(&v, "hash").to_owned()));
                        w.many += many;
                    }
                    Err(e) => {
                        w.bad = e;
                        w.left.clear();
                    }
                }
                a.swap_next(w);
            });
        });
    }

    /// The search stops at so many lines: what's left is looked for again.
    fn swap_more(&mut self, mut w: Swap) {
        // words that hold the old ones would be found for ever
        if !w.bad.is_empty() || w.was.len() >= MOST || w.with.contains(&w.what) && w.was.len() < 40 {
            return self.swap_done(w);
        }
        let id = w.task.clone();
        self.then(&id.clone(), "worktrees.grep", json!({ "id": id, "q": w.what }), move |a, r| {
            let hits = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            let new = hits.iter().filter(|h| s(h, "text").contains(&w.what)).map(|h| s(h, "path").to_owned());
            let new: BTreeSet<String> = new.filter(|p| !w.was.iter().any(|x| x.0 == *p)).collect();
            if new.is_empty() {
                return a.swap_done(w);
            }
            w.left = new.into_iter().collect();
            a.swap_next(w);
        });
    }

    fn swap_done(&mut self, w: Swap) {
        self.read_file_again();
        self.files_again();
        if w.was.is_empty() {
            return self.say(if w.bad.is_empty() { "Nothing was changed".to_owned() } else { w.bad });
        }
        let say = format!(
            "Changed {} in {}{}",
            many(w.many, "place"),
            many(w.was.len(), "file"),
            if w.bad.is_empty() { "" } else { ", then it stopped" }
        );
        let (id, was) = (w.task, w.was);
        self.undoable(&say, move |a| {
            for (path, text, hash) in &was {
                let args = json!({ "id": id, "path": path, "text": text, "hash": hash });
                let of = id.clone();
                a.then(&id, "worktrees.save", args, move |a, r| match r {
                    Ok(_) => {
                        a.read_file_again();
                        a.files_again_of(&of);
                    }
                    Err(e) => a.say(e),
                });
            }
        });
    }

    /// The finder's first key: from looking to changing, and back.
    pub fn swap_words(&mut self, tx: &mut Tx) {
        self.lens.swap = if self.lens.swap.is_some() { None } else { Some(TextEdit::new("")) };
        tx.focus_when_shown(if self.lens.swap.is_some() { "files-swap" } else { "files-q" }, false);
    }
}

fn many(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// What a file has wrong, in a few words.
#[must_use]
pub fn count(list: &[Problem]) -> String {
    let bad = list.iter().filter(|p| p.bad).count();
    match (bad, list.len() - bad) {
        (0, w) => many(w, "warning"),
        (b, 0) => many(b, "error"),
        (b, w) => format!("{}, {}", many(b, "error"), many(w, "warning")),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Offer, byte_at, count, fitting, own_words, problems, swapped, word_start};

    fn offers(l: &[&str]) -> Vec<Offer> {
        l.iter().map(|x| Offer { label: (*x).to_owned(), detail: String::new(), insert: (*x).to_owned() }).collect()
    }

    #[test]
    fn a_place_is_counted_as_editors_do() {
        let t = "ab\n\u{1f600}x\nlast";
        assert_eq!([byte_at(t, 1, 1), byte_at(t, 1, 9), byte_at(t, 2, 3), byte_at(t, 3, 2), byte_at(t, 9, 1)], [0, 2, 7, 10, t.len()]);
    }

    #[test]
    fn a_problem_is_under_its_word() {
        let t = "let a = foo;\n;";
        let v = json!({ "diagnostics": [
            { "line": 2, "col": 1, "severity": "warning", "message": "empty" },
            { "line": 1, "col": 9, "severity": "error", "message": " no foo " },
            { "line": 1, "col": 1, "severity": "info", "message": "x" },
            { "line": 9, "col": 9, "severity": "error", "message": "past the end" }] });
        let p = problems(t, &v);
        assert_eq!(p.iter().map(|x| (&t[x.at.clone()], x.bad)).collect::<Vec<_>>(), [("foo", true), (";", false), ("", true)]);
        assert_eq!((p[0].say.as_str(), count(&p)), ("no foo", "2 errors, 1 warning".to_owned()));
    }

    #[test]
    fn what_begins_with_it_comes_first() {
        let all = offers(&["reduce", "map", "forEach", "remap", "match"]);
        let of = |w: &str| fitting(&all, w).iter().map(|o| o.label.clone()).collect::<Vec<_>>();
        assert_eq!((of("ma"), of("MAP")), (vec!["map".to_owned(), "match".into(), "remap".into()], vec!["map".to_owned(), "remap".into()]));
        assert_eq!((of("").len(), of("match").len(), of("zz").len()), (5, 0, 0));
    }

    #[test]
    fn a_files_own_words_are_offered_once_without_the_one_typed() {
        let t = "counter = counted + counter\ncoun";
        let from = word_start(t, t.len());
        assert_eq!(&t[from..], "coun");
        assert_eq!(own_words(t, from, "coun").iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["counter", "counted"]);
        assert_eq!(own_words(t, from, "c"), []);
    }

    #[test]
    fn words_change_only_where_they_are_just_so() {
        assert_eq!(swapped("Foo foo food", "foo", "bar"), Some(("Foo bar bard".to_owned(), 2)));
        assert_eq!(swapped("Foo", "foo", "bar"), None);
    }
}
