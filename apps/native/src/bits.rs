//! What a plugin's own code puts in the app by itself (ADR-0286): a few words on a task's row, a line under its last
//! answer, a line under the prompt box, and its own drawing of a code block or of a step. All of it comes from the one
//! page its code runs in, as words and names of controls, never one page a row. Its tab beside a task is a page.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::acts::RUN;
use crate::panel::Tab;
use crate::piece::{Node, Piece, clean};
use crate::state::{App, Page};

/// Where a tab beside a task is attached.
pub const BESIDE: &str = "shell.beside";
/// The letters of a mark and of any other bit, and how many bits a line has.
const MARK: usize = 16;
const BIT: usize = 40;
const LINE: usize = 6;
/// The most it's given to draw at once, and the drawings kept.
const WORDS: usize = 100_000;
const KEPT: usize = 500;

/// A few words of a plugin's, and what a press on them starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bit {
    pub text: String,
    pub tone: String,
    pub act: Option<String>,
}

#[derive(Default)]
struct Drawing {
    from: String,
    node: Option<Rc<Node>>,
    /// what to ask, until it's asked
    ask: Option<Value>,
}

#[derive(Default)]
pub struct Bits {
    marks: BTreeMap<(String, String), Vec<Bit>>,
    unders: BTreeMap<(String, String), Vec<Bit>>,
    foot: BTreeMap<String, Vec<Bit>>,
    draws: RefCell<BTreeMap<String, Drawing>>,
    /// the actions code added as it ran (ADR-0287), by its entry
    added: BTreeMap<String, Vec<Value>>,
}

/// The most actions one entry adds.
const ADDED: usize = 30;

impl Bits {
    /// Only what those that run put there stays.
    pub fn only(&mut self, on: &[String]) {
        self.marks.retain(|k, _| on.contains(&k.0));
        self.unders.retain(|k, _| on.contains(&k.0));
        self.foot.retain(|k, _| on.contains(k));
        self.added.retain(|k, _| on.contains(k));
        self.draws.borrow_mut().retain(|_, d| on.contains(&d.from));
    }

    /// What this one added.
    pub fn added(&self, entry: &str) -> &[Value] {
        self.added.get(entry).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn add(&mut self, entry: &str, one: Value) -> Result<(), &'static str> {
        let all = self.added.entry(entry.to_owned()).or_default();
        match all.iter().position(|a| s(a, "id") == s(&one, "id")) {
            Some(at) => all[at] = one,
            None if all.len() >= ADDED => return Err("30 actions at most"),
            None => all.push(one),
        }
        Ok(())
    }

    fn of<'a>(all: &'a BTreeMap<(String, String), Vec<Bit>>, task: &str) -> Vec<&'a Bit> {
        all.iter().filter(|(k, _)| k.1 == task).flat_map(|(_, b)| b).collect()
    }

    /// On a task's row: one from each plugin.
    #[must_use]
    pub fn marks(&self, task: &str) -> Vec<&Bit> {
        Self::of(&self.marks, task)
    }

    #[must_use]
    pub fn unders(&self, task: &str) -> Vec<&Bit> {
        Self::of(&self.unders, task)
    }

    #[must_use]
    pub fn foot(&self) -> Vec<&Bit> {
        self.foot.values().flatten().collect()
    }
}

/// Prose, and the code blocks in it that a plugin draws.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Words(&'a str),
    Code { lang: &'a str, text: &'a str },
}

/// `words` at its code blocks in one of these languages. One nobody closed stays words.
#[must_use]
pub fn parts<'a>(words: &'a str, langs: &[&str]) -> Vec<Part<'a>> {
    let mut out = Vec::new();
    let (mut from, mut at) = (0, 0);
    // the fence we're in: its letter, how long, its language when it's one of them, where it began and where its code does
    let mut open: Option<(char, usize, Option<&str>, usize, usize)> = None;
    for line in words.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let t = line.trim_end();
        let bare = t.trim_start_matches(' ');
        let c = bare.chars().next().filter(|c| "`~".contains(*c) && t.len() - bare.len() < 4);
        let n = c.map_or(0, |c| bare.chars().take_while(|x| *x == c).count());
        match open {
            None if n >= 3 => {
                let lang = bare[n..].split_whitespace().next().unwrap_or_default();
                open = c.map(|c| (c, n, langs.contains(&lang).then_some(lang), start, at));
            }
            Some((c0, n0, lang, began, code)) if c == Some(c0) && n >= n0 && bare.len() == n => {
                if let Some(lang) = lang {
                    if !words[from..began].trim().is_empty() {
                        out.push(Part::Words(&words[from..began]));
                    }
                    out.push(Part::Code { lang, text: words[code..start].trim_end_matches('\n') });
                    from = at;
                }
                open = None;
            }
            _ => {}
        }
    }
    if out.is_empty() || !words[from..].trim().is_empty() {
        out.push(Part::Words(&words[from..]));
    }
    out
}

impl App {
    /// It puts its words somewhere, or takes them away.
    pub(crate) fn puts(&mut self, id: &str, what: &str, v: &Value) -> Result<(), &'static str> {
        if what == "redraw" {
            // asked again as each comes in sight, and drawn as it was until then
            for d in self.bits.draws.borrow_mut().values_mut().filter(|d| d.from == id && d.ask.is_none()) {
                d.ask = Some(Value::Null);
            }
            return Ok(());
        }
        let u = self.pieces_in(RUN).find(|u| s(u, "id") == id).ok_or("it's off")?;
        let has = |k: &str, one: &str| u.get(k).and_then(Value::as_array).is_some_and(|l| l.iter().any(|x| x == one));
        if !has("shows", what) {
            return Err("its manifest doesn't say it shows that: add it to shows");
        }
        let acts: Vec<&str> = u.get("actions").and_then(Value::as_array).into_iter().flatten().map(|a| s(a, "id")).collect();
        let (most, long) = if what == "mark" { (1, MARK) } else { (LINE, BIT) };
        let bits: Vec<Bit> = v
            .get("bits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|b| {
                let words = crate::box_piece::seen(b.as_str().unwrap_or_else(|| s(b, "text"))).replace('\n', " ");
                let text: String = words.trim().chars().take(long).collect();
                let act = Some(s(b, "action")).filter(|a| what != "mark" && acts.contains(a)).map(|a| format!("{id}#{a}"));
                (!text.is_empty()).then(|| Bit { text, tone: s(b, "tone").to_owned(), act })
            })
            .take(most)
            .collect();
        if what == "foot" {
            self.bits.foot.insert(id.to_owned(), bits);
            return Ok(());
        }
        let task = s(v, "task");
        let key = (id.to_owned(), task.to_owned());
        let known = self.task(task).is_some();
        let all = if what == "mark" { &mut self.bits.marks } else { &mut self.bits.unders };
        if bits.is_empty() {
            all.remove(&key);
        } else if known {
            all.insert(key, bits);
        } else {
            return Err("there's no such task here");
        }
        Ok(())
    }

    /// The languages of code blocks plugins draw.
    #[must_use]
    pub fn drawn_langs(&self) -> Vec<&str> {
        if !crate::web::APPS {
            return Vec::new();
        }
        self.pieces_in(RUN).flat_map(|u| u.get("draws").and_then(Value::as_array).into_iter().flatten()).filter_map(Value::as_str).collect()
    }

    /// How a plugin draws this, and whose it is. The first time it's asked for, and nothing is drawn yet.
    #[must_use]
    pub fn drawing(&self, step: bool, name: &str, value: &Value) -> Option<(&Piece, Rc<Node>)> {
        if !crate::web::APPS {
            return None;
        }
        let list = if step { "steps" } else { "draws" };
        let u = self.pieces_in(RUN).find(|u| u.get(list).and_then(Value::as_array).is_some_and(|l| l.iter().any(|x| x == name)))?;
        let id = s(u, "id");
        let mut h = DefaultHasher::new();
        (id, step, name, value.to_string()).hash(&mut h);
        let key = format!("{:016x}", h.finish());
        let mut all = self.bits.draws.borrow_mut();
        if let Some(d) = all.get_mut(&key) {
            if d.ask == Some(Value::Null) {
                d.ask = Some(ask(step, name, &key, value));
                self.soon();
            }
            let p = self.ran.iter().find(|p| p.id == id)?;
            return d.node.clone().map(|n| (p, n));
        }
        if s(value, "text").len() + s(value, "out").len() > WORDS {
            return None;
        }
        if all.len() >= KEPT {
            all.clear();
        }
        let d = Drawing { from: id.to_owned(), node: None, ask: Some(ask(step, name, &key, value)) };
        all.insert(key, d);
        self.soon();
        None
    }

    fn soon(&self) {
        if let Some(w) = &self.waker {
            w();
        }
    }

    /// What's in sight and not drawn yet is asked of those whose code is there.
    pub(crate) fn ask_draws(&self) {
        for d in self.bits.draws.borrow_mut().values_mut() {
            let Some(p) = self.ran.iter().find(|p| p.id == d.from && p.is_there()) else { continue };
            if let Some(m) = d.ask.take_if(|m| !m.is_null()) {
                p.post(&m);
            }
        }
    }

    pub(crate) fn took_draw(&self, id: &str, m: &Value) {
        if let Some(d) = self.bits.draws.borrow_mut().get_mut(s(m, "key")).filter(|d| d.from == id) {
            d.node = m.get("tree").and_then(clean).map(Rc::new);
        }
    }

    /// The tab a plugin has beside the open task runs while it's in sight, and starts again on another task.
    pub fn beside_piece(&mut self) {
        let of = match &self.page {
            Page::Task(t) if self.in_sight(Tab::Piece) => Some(t.clone()),
            _ => None,
        };
        let u = of.as_ref().and_then(|_| self.pieces_in(BESIDE).find(|u| s(u, "id") == self.panel.piece)).cloned();
        let trying = self.tried_piece(&self.panel.piece).is_some();
        let is = |p: &Piece| u.as_ref().is_some_and(|u| p.same(u, trying)) && of.as_deref() == Some(p.beside());
        self.ran.retain(|p| p.place != BESIDE || is(p));
        match (of, u) {
            (Some(t), Some(u)) if !self.ran.iter().any(|p| p.place == BESIDE) => {
                let about = self.task(&t).map(crate::change::about);
                // its task may not be here yet: it comes with the next news
                if about.is_some() {
                    self.ran.push(Piece::of(&u, trying, about));
                }
            }
            // it was turned off
            (Some(_), None) if self.loaded && crate::web::APPS => self.tidy_panel(),
            _ => {}
        }
    }
}

fn ask(step: bool, name: &str, key: &str, value: &Value) -> Value {
    let name = if step { format!("step.{name}") } else { name.to_owned() };
    json!({ "t": "draw", "key": key, "name": name, "value": value })
}

#[cfg(test)]
mod tests {
    use super::{Part, parts};

    #[test]
    fn only_a_closed_block_in_its_language_is_taken_out() {
        let t = "Look:\n\n```explain\nScan 4ms\n```\nand\n```rust\n```explain\n```\nend";
        let got = parts(t, &["explain"]);
        assert_eq!(got[..2], [Part::Words("Look:\n\n"), Part::Code { lang: "explain", text: "Scan 4ms" }]);
        assert_eq!(got[2..], [Part::Words("and\n```rust\n```explain\n```\nend")], "what's inside another block is its words");
        assert_eq!(parts("```explain\nhalf", &["explain"]), [Part::Words("```explain\nhalf")]);
        assert_eq!(parts("````explain\n```\nx\n````", &["explain"]), [Part::Code { lang: "explain", text: "```\nx" }]);
        assert_eq!(parts("", &["explain"]), [Part::Words("")]);
    }
}
