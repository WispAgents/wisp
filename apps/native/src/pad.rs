//! The Pad (ADR-0278): what you'd write in a notes app, whose lines run as tasks. The lines are the wisp's, on its `pad`
//! topic; what you type or move is on the screen at once and sent right after.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use rune::{ClipboardContent, Key, KeyEvent, PopupItem, PopupMenu, TextEdit, Tx};
use serde_json::{Value, json};
use wisp_pad_api::{self as api, By, Done, Goes, Line, Question, Sorted};
use wisp_pad_core::heard;
use wisp_pad_core::outline;
use wisp_pad_core::stand::{self, Stand, Where};
use wisp_pad_core::words::{self, Kind, kind};
use wisp_view::model::s;

use crate::link::{Bytes, For, Then};
use crate::state::{App, Page};
use crate::sys::Instant;

pub const SHOW: &str = api::SETTING_SHOW;
/// The field a line is written in.
pub const EDIT: &str = "pad-edit";
/// How long after the last letter a line is sent.
const REST: std::time::Duration = std::time::Duration::from_millis(600);
/// How long until what couldn't be sent is tried again.
const AGAIN: std::time::Duration = std::time::Duration::from_secs(5);
/// More lines than this are only drawn where they're in sight.
pub const MANY: usize = 200;
/// How many steps can be taken back.
const STEPS: usize = 50;
/// Fewer pasted lines than this are only pasted.
const SORTS: usize = 3;

/// What you changed that the wisp may not have yet.
#[derive(Debug, Clone, Default)]
struct Mine {
    /// as it is here; none: it's gone
    line: Option<Line>,
    /// sent and not answered
    out: u32,
}

/// One change that can be taken back.
#[derive(Debug, Clone)]
struct Step {
    n: u64,
    project: String,
    /// each line it changed, before and after; none: it wasn't there
    sides: Vec<(Option<Line>, Option<Line>)>,
}

/// Words selected on the page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picked {
    /// the lines they're in, and which of each one's typed words
    pub parts: Vec<(String, Range<usize>)>,
    /// where the pointer let go
    pub at: [f32; 2],
}

/// What an agent proposes under a line.
#[derive(Debug, Clone)]
pub struct Prop {
    pub line: String,
    pub what: Question,
    /// the words it's about, all of the line's or the selected ones, and where they were
    pub of: Range<usize>,
    pub was: String,
    pub run: String,
    pub busy: bool,
    pub bad: String,
    pub parts: Vec<(String, bool)>,
    pub text: String,
}

/// A question about selected words, over the page.
#[derive(Debug, Clone)]
pub struct Asked {
    pub line: String,
    pub words: String,
    pub at: [f32; 2],
    pub q: TextEdit,
    pub what: Question,
    pub run: String,
    pub busy: bool,
    pub answer: String,
    pub bad: String,
    /// it's about a whole note, by its line: what was said there goes along
    pub note: Option<String>,
}

/// Pasted lines, and where each would go.
#[derive(Debug, Clone, Default)]
pub struct Sorting {
    pub ids: Vec<String>,
    pub run: String,
    pub busy: bool,
    pub bad: String,
    pub goes: Vec<Sorted>,
}

#[allow(clippy::struct_excessive_bools)] // each is its own yes or no
#[derive(Debug, Default)]
pub struct Pad {
    /// every project's lines, as they're shown
    pub lines: Vec<Line>,
    /// the project's folder; none until one was chosen: the one you last worked in
    pub project: Option<String>,
    pub board: bool,
    pub edit: Option<(String, TextEdit)>,
    /// lines chosen by their circles
    pub chosen: BTreeSet<String>,
    pub picked: Option<Picked>,
    pub prop: Option<Prop>,
    pub asked: Option<Asked>,
    pub sorting: Option<Sorting>,
    /// the line in hand, where it would land (`to`, how deep), and the column it's over
    pub held: Option<String>,
    pub over: Option<(usize, u8)>,
    pub over_col: Option<Stand>,
    /// the card it's over, and whether it would go after it
    pub over_card: Option<(String, bool)>,
    /// the column a phone shows
    pub col: usize,
    /// the note whose page is open, by its line
    pub reading: Option<String>,
    /// what was said in a note, once it was asked for; or why it can't be read
    pub said: Option<(String, Result<Vec<api::Said>, String>)>,
    /// the wisp said which lines there are
    pub heard: bool,
    /// a task opened from here says the way back
    pub back: bool,
    mine: BTreeMap<String, Mine>,
    /// typed and not sent
    unsent: BTreeSet<String>,
    /// when that goes
    due: Option<Instant>,
    /// it couldn't be sent, and you were told
    away: bool,
    /// asked to run and not answered: they say so whatever is heard meanwhile
    starting: BTreeSet<String>,
    /// the line you're in, refused as it is: it goes again once you type in it or leave it
    refused: Option<String>,
    /// a change is on its way: the next goes after it, so the last one always wins
    pub(crate) busy: bool,
    /// what has to find those changes there
    waits: Vec<(&'static str, Value, For)>,
    past: Vec<Step>,
    steps: u64,
}

pub(crate) fn fresh() -> String {
    // a line's id is only ever compared: the clock, and a count for two in one moment
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    format!("{:x}-{:x}-{:x}", crate::state::now_ms(), crate::sys::pid(), N.fetch_add(1, Ordering::Relaxed))
}

fn blank(l: &Line) -> bool {
    kind(l) == Kind::Blank
}

/// The words at `r`, if the line still has them there.
fn at(text: &str, r: &Range<usize>) -> String {
    text.get(r.clone()).unwrap_or(text).trim().to_owned()
}

/// Which typed words these drawn ones are, of a line's `n`th row; all of the line's when marks are among them.
pub(crate) fn picked_in(text: &str, n: usize, r: Range<usize>) -> Range<usize> {
    let start: usize = text.split_inclusive('\n').take(n).map(str::len).sum();
    let own = text[start..].split('\n').next().unwrap_or_default();
    let shown = drawn(own, n == 0);
    let words: String = words::inline(shown).into_iter().map(|p| p.text).collect();
    let found = words.get(r.clone()).and_then(|w| {
        let first = w.chars().next()?.len_utf8();
        let off = start + own.len() - shown.len();
        let a = off + words::typed(shown, &words, r.start + first) - first;
        let b = off + words::typed(shown, &words, r.end);
        (text.get(a..b) == Some(w)).then_some(a..b)
    });
    found.unwrap_or(0..text.len())
}

/// Pasted lines as they'd be: thoughts are notes, what's merged is ticked off, and what you had is dropped.
fn goes_on(all: &mut Vec<Line>, goes: &[Sorted]) {
    let now = crate::state::now_ms();
    for s in goes {
        let Some(l) = outline::at(all, &s.id).map(|i| &mut all[i]) else { continue };
        l.note = s.goes == Goes::Note;
        if s.goes == Goes::Merged {
            l.done = Some(Done { by: By::You, at: now, pr: s.pr });
        }
    }
    // its parts aren't the same line: they stay, one step out
    for s in goes.iter().filter(|s| s.goes == Goes::Same) {
        let Some(i) = outline::at(all, &s.id) else { continue };
        let b = outline::block(all, i);
        all[b].iter_mut().for_each(|l| l.depth = l.depth.saturating_sub(1));
        all.remove(i);
    }
}

/// A step's side of a line that was changed again since isn't taken back over that.
fn back<T: PartialEq + Clone>(now: &mut T, before: &T, after: &T) {
    if now == after {
        now.clone_from(before);
    }
}

impl App {
    #[must_use]
    pub fn pad_on(&self) -> bool {
        self.conf(SHOW) == &Value::Bool(true)
    }

    /// The folder of the project whose lines are shown.
    #[must_use]
    pub fn pad_project(&self) -> String {
        self.pad.project.clone().unwrap_or_else(|| {
            let picked = self.tasks.projects.list.iter().find(|p| p.id == self.pick.project).map(|p| p.path.clone());
            picked.or_else(|| self.pad_projects().into_iter().next().map(|p| p.0)).unwrap_or_default()
        })
    }

    /// The folders of the projects it can show, by name: yours, and any other that has lines.
    fn pad_projects(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = self.tasks.projects.list.iter().map(|p| (p.path.clone(), p.id.clone())).collect();
        for l in &self.pad.lines {
            if !l.project.is_empty() && all.iter().all(|p| p.0 != l.project) {
                all.push((l.project.clone(), self.name_of_place(&l.project)));
            }
        }
        all
    }

    #[must_use]
    pub fn pad_project_name(&self) -> String {
        let at = self.pad_project();
        if at.is_empty() { "No project".to_owned() } else { self.name_of_place(&at) }
    }

    /// The project's lines in their order; what agents suggest is not among them.
    #[must_use]
    pub fn pad_lines(&self) -> Vec<Line> {
        self.pad_lines_of(&self.pad_project())
    }

    fn pad_lines_of(&self, project: &str) -> Vec<Line> {
        let mut all: Vec<Line> = self.pad.lines.iter().filter(|l| l.project == project && l.from.is_none()).cloned().collect();
        outline::sort(&mut all);
        all
    }

    /// What agents noticed, and you haven't kept.
    #[must_use]
    pub fn pad_noticed(&self) -> Vec<Line> {
        let project = self.pad_project();
        self.pad.lines.iter().filter(|l| l.project == project && l.from.is_some()).cloned().collect()
    }

    #[must_use]
    pub fn pad_stand(&self, l: &Line) -> Where {
        stand::of(l, l.task.as_deref().and_then(|t| self.task(t)))
    }

    pub fn open_pad(&mut self) {
        self.pad.back = false;
        if let Some(id) = self.pad.reading.clone() {
            self.note_load(&id);
        }
        self.follow(api::TOPIC, "pad");
        self.pad_heard();
    }

    /// The lines as the wisp has them now, with what you changed and it may not know.
    pub fn pad_heard(&mut self) {
        let mut all: BTreeMap<String, Line> = self
            .rows_of(api::KIND)
            .filter_map(|(id, v)| Some((id.to_owned(), serde_json::from_value(v.get("body")?.clone()).ok()?)))
            .collect();
        let Pad { mine, unsent, refused, .. } = &mut self.pad;
        mine.retain(|id, m| m.out > 0 || unsent.contains(id) || refused.as_ref() == Some(id) || m.line.as_ref().is_some_and(blank));
        for (id, m) in &self.pad.mine {
            match &m.line {
                None => drop(all.remove(id)),
                Some(l) => {
                    let mut l = l.clone();
                    // only the wisp says which task a line runs as
                    if let Some(was) = all.get(id) {
                        l.task.clone_from(&was.task);
                        l.done = l.done.or_else(|| was.done.clone());
                        // and what it made of what was said
                        l.heard = was.heard.as_ref().map(|h| heard::merged(h, l.heard.as_ref()));
                    }
                    all.insert(id.clone(), l);
                }
            }
        }
        for id in &self.pad.starting {
            if let Some(l) = all.get_mut(id).filter(|l| l.task.is_none()) {
                l.task = Some(String::new());
            }
        }
        self.pad.lines = all.into_values().collect();
        let here = |id: &str| self.pad.lines.iter().any(|l| l.id == id);
        // written over by another window while you weren't typing, or removed there
        if self.pad.edit.as_ref().is_some_and(|e| !here(&e.0)) {
            self.pad.edit = None;
        }
        if self.pad.reading.as_ref().is_some_and(|id| !here(id)) {
            self.pad.reading = None;
        }
        if self.pad.prop.as_ref().is_some_and(|p| !here(&p.line)) {
            self.pad.prop = None;
        }
        if let Some(x) = &mut self.pad.sorting {
            x.ids.retain(|id| self.pad.lines.iter().any(|l| l.id == *id));
        }
        self.pad.chosen.retain(|id| self.pad.lines.iter().any(|l| l.id == *id));
        let edited = self.pad.edit.as_ref().and_then(|e| self.pad.lines.iter().find(|l| l.id == e.0));
        if let (Some(l), Some((id, e))) = (edited.cloned(), self.pad.edit.as_mut())
            && !self.pad.mine.contains_key(id)
            && e.text != l.text
        {
            *e = TextEdit::new(&l.text);
        }
    }

    /// Changes the project's lines, shows it, and sends what's different. False: nothing is.
    pub(crate) fn pad_change(&mut self, does: impl FnOnce(&mut Vec<Line>) -> bool) -> bool {
        let was = self.pad_lines();
        let mut now = was.clone();
        if !does(&mut now) {
            return false;
        }
        outline::settle(&mut now);
        let (put, gone) = outline::diff(&was, &now);
        if put.is_empty() && gone.is_empty() {
            return false;
        }
        // a line you're about to write in is no step of its own
        if put.iter().any(|l| !blank(l)) || !gone.is_empty() {
            let of = |all: &[Line], id: &str| all.iter().find(|l| l.id == id).cloned();
            let ids = put.iter().map(|l| &l.id).chain(&gone);
            let sides = ids.map(|id| (of(&was, id), of(&now, id))).collect();
            self.pad.steps += 1;
            self.pad.past.push(Step { n: self.pad.steps, project: self.pad_project(), sides });
            if self.pad.past.len() > STEPS {
                self.pad.past.remove(0);
            }
        }
        self.pad_write(put, gone);
        true
    }

    fn pad_write(&mut self, put: Vec<Line>, gone: Vec<String>) {
        for l in put {
            match self.pad.lines.iter_mut().find(|x| x.id == l.id) {
                Some(x) => *x = l.clone(),
                None => self.pad.lines.push(l.clone()),
            }
            let id = l.id.clone();
            self.pad.unsent.insert(id.clone());
            self.pad.mine.entry(id).or_default().line = Some(l);
        }
        for id in gone {
            self.pad.lines.retain(|l| l.id != id);
            self.pad.unsent.insert(id.clone());
            self.pad.mine.entry(id).or_default().line = None;
        }
        self.pad_send();
    }

    /// Sends what was typed and moved. A line with nothing in it stays here until it has.
    pub fn pad_send(&mut self) {
        self.pad.due = None;
        if self.pad.busy {
            return;
        }
        let ids: Vec<String> = std::mem::take(&mut self.pad.unsent).into_iter().collect();
        let (mut lines, mut remove, mut sent) = (Vec::new(), Vec::new(), Vec::new());
        let mut long = false;
        for id in ids {
            let Some(m) = self.pad.mine.get_mut(&id) else { continue };
            match &m.line {
                Some(l) if blank(l) => {
                    self.pad.unsent.insert(id);
                    continue;
                }
                // the wisp would refuse it, and everything that goes with it
                Some(l) if l.text.chars().count() > api::TEXT_MAX => {
                    self.pad.unsent.insert(id);
                    long = true;
                    continue;
                }
                Some(l) => lines.push(l.clone()),
                None => remove.push(id.clone()),
            }
            m.out += 1;
            sent.push(id);
        }
        if long {
            self.say(format!("A line holds at most {} characters: a longer one isn't kept", api::TEXT_MAX));
        }
        if sent.is_empty() {
            return;
        }
        self.pad.busy = true;
        let came = Then::new(move |a: &mut Self, r| a.pad_sent(sent, r));
        self.link.cmd("pad.put", json!({ "lines": lines, "remove": remove }), For::Then(came));
    }

    /// What was sent is kept, or it isn't.
    pub(crate) fn pad_sent(&mut self, sent: Vec<String>, r: Result<Value, String>) {
        self.pad.busy = false;
        for id in &sent {
            if let Some(m) = self.pad.mine.get_mut(id) {
                m.out = m.out.saturating_sub(1);
            }
        }
        match r {
            Ok(_) => {
                self.pad.away = false;
                self.pad_send();
            }
            // nothing you wrote goes: it's tried again
            Err(e) if e == crate::link::GONE => {
                self.pad.unsent.extend(sent);
                self.pad.due = Some(Instant::now() + AGAIN);
                self.link.wake_ms(u64::try_from(AGAIN.as_millis()).unwrap_or(5_000) + 20);
                if !std::mem::replace(&mut self.pad.away, true) {
                    self.say(format!("Can't reach {}. What you write is kept here and sent when it's back", self.home_said()));
                }
            }
            // refused: it shows as the wisp has it, but for the line you're in and what changed since
            Err(e) => {
                self.pad.refused = self.pad.edit.as_ref().map(|x| x.0.clone()).filter(|id| sent.contains(id));
                let Pad { mine, unsent, refused, .. } = &mut self.pad;
                mine.retain(|id, m| !sent.contains(id) || m.out > 0 || unsent.contains(id) || refused.as_ref() == Some(id));
                self.pad_heard();
                self.say(e);
                self.pad_send();
            }
        }
        if !self.pad.busy {
            for (cmd, args, why) in std::mem::take(&mut self.pad.waits) {
                self.link.cmd(cmd, args, why);
            }
        }
    }

    /// Asks something about lines, once the wisp has them as they are here.
    fn pad_cmd(&mut self, cmd: &'static str, args: Value, why: For) {
        self.pad_send();
        if self.pad.busy { self.pad.waits.push((cmd, args, why)) } else { self.link.cmd(cmd, args, why) }
    }

    /// Between letters: what was typed goes once you rest.
    pub fn pad_due(&mut self) {
        if self.pad.due.is_some_and(|t| Instant::now() >= t) {
            self.pad_send();
        }
    }

    /// The last change to these lines is taken back.
    pub fn pad_undo(&mut self) -> bool {
        let here = self.pad_project();
        let last = self.pad.past.iter().rev().find(|x| x.project == here).map(|x| x.n);
        last.is_some_and(|n| self.pad_undo_step(n))
    }

    /// Takes back what one step did, and nothing that came after it.
    fn pad_undo_step(&mut self, n: u64) -> bool {
        let Some(i) = self.pad.past.iter().position(|x| x.n == n) else { return false };
        let step = self.pad.past.remove(i);
        let was = self.pad_lines_of(&step.project);
        // words changed again since aren't lost to it, and a line that began to run stays
        let kept = step.sides.iter().any(|(before, after)| {
            let now = after.as_ref().and_then(|a| was.iter().find(|l| l.id == a.id));
            match (before, after, now) {
                (Some(b), Some(a), Some(l)) => b.text != a.text && l.text != a.text,
                (None, Some(a), Some(l)) => l.task.is_some() || l.text != a.text,
                _ => false,
            }
        });
        if kept {
            self.say("Those lines changed since, so they stay as they are".to_owned());
            return true;
        }
        self.pad.edit = None;
        let mut now = was.clone();
        for side in step.sides {
            match side {
                (Some(b), Some(a)) => {
                    let Some(l) = now.iter_mut().find(|l| l.id == a.id) else { continue };
                    back(&mut l.text, &b.text, &a.text);
                    back(&mut l.depth, &b.depth, &a.depth);
                    back(&mut l.note, &b.note, &a.note);
                    back(&mut l.done, &b.done, &a.done);
                    back(&mut l.files, &b.files, &a.files);
                    if let (Some(l), Some(b), Some(a)) = (&mut l.heard, &b.heard, &a.heard) {
                        back(&mut l.todo, &b.todo, &a.todo);
                    }
                    if l.ord.total_cmp(&a.ord).is_eq() {
                        l.ord = b.ord;
                    }
                }
                (None, Some(a)) => now.retain(|l| l.id != a.id),
                (Some(mut b), None) if now.iter().all(|l| l.id != b.id) => {
                    b.task = b.task.filter(|t| !t.is_empty());
                    now.push(b);
                }
                _ => {}
            }
        }
        outline::sort(&mut now);
        outline::settle(&mut now);
        let (put, gone) = outline::diff(&was, &now);
        self.pad_write(put, gone);
        true
    }

    /// Another page: what you wrote is sent, and nothing selected or in hand comes along.
    pub fn pad_left(&mut self) {
        if self.page != Page::Pad {
            return;
        }
        self.pad_rest();
        self.pad_let_go();
        self.pad_drop_ask();
        self.pad.picked = None;
        self.pad.chosen.clear();
    }

    /// Escape puts the smallest thing here away. False: there's nothing.
    pub fn pad_escape(&mut self) -> bool {
        match () {
            () if self.pad.held.is_some() => self.pad_let_go(),
            () if self.pad.asked.is_some() => self.pad_drop_ask(),
            () if self.pad.picked.is_some() => self.pad.picked = None,
            () if !self.pad.chosen.is_empty() => self.pad.chosen.clear(),
            () if self.pad.prop.is_some() => self.pad_discard(),
            () if self.pad.sorting.is_some() => self.pad_just_keep(),
            () if self.pad.reading.is_some() => self.pad.reading = None,
            () => return false,
        }
        true
    }

    // Writing

    /// Writes in a line, the caret at this byte of what was typed, or at its end.
    pub fn pad_edit(&mut self, id: &str, caret: Option<usize>, tx: &mut Tx) {
        if self.pad.edit.as_ref().is_some_and(|e| e.0 == id) {
            return tx.focus(EDIT, false);
        }
        self.pad_rest();
        let Some(l) = self.pad.lines.iter().find(|l| l.id == id) else { return };
        let mut e = TextEdit::new(&l.text);
        e.set_caret(caret.filter(|c| l.text.is_char_boundary(*c)).unwrap_or(l.text.len()));
        self.pad.edit = Some((id.to_owned(), e));
        self.pad.picked = None;
        self.pad.chosen.clear();
        tx.focus_when_shown(EDIT, false);
    }

    /// You're done with the line you were in: sent, or gone when it's empty.
    pub fn pad_rest(&mut self) {
        let Some((id, _)) = self.pad.edit.take() else { return };
        self.pad.unsent.extend(self.pad.refused.take());
        if self.pad.lines.iter().any(|l| l.id == id && blank(l)) {
            self.pad_drop_blank(&id);
        }
        self.pad_send();
    }

    fn pad_drop_blank(&mut self, id: &str) {
        let known = self.rows.contains_key(&(api::TOPIC.to_owned(), api::KIND.to_owned(), id.to_owned()));
        self.pad.lines.retain(|l| l.id != id);
        if known {
            self.pad.unsent.insert(id.to_owned());
            self.pad.mine.entry(id.to_owned()).or_default().line = None;
        } else {
            self.pad.unsent.remove(id);
            self.pad.mine.remove(id);
        }
    }

    pub fn pad_edited(&mut self) -> Option<&mut TextEdit> {
        self.pad.edit.as_mut().map(|e| &mut e.1)
    }

    /// A letter was typed.
    pub fn pad_typed(&mut self) {
        let Some((id, text)) = self.pad.edit.as_ref().map(|(id, e)| (id.clone(), e.text.clone())) else { return };
        let Some(l) = self.pad.lines.iter_mut().find(|l| l.id == id) else { return };
        if l.text == text {
            return;
        }
        l.text = text;
        self.pad.mine.entry(id.clone()).or_default().line = Some(l.clone());
        self.pad.refused = None;
        self.pad.unsent.insert(id);
        self.pad.due = Some(Instant::now() + REST);
        self.link.wake_ms(u64::try_from(REST.as_millis()).unwrap_or(600) + 20);
    }

    pub(crate) fn pad_line(project: String, text: &str, depth: u8) -> Line {
        Line { id: fresh(), project, text: text.to_owned(), depth, at: crate::state::now_ms(), ..Line::default() }
    }

    /// A new line at the end, to write in.
    pub fn pad_add(&mut self, tx: &mut Tx) {
        self.pad_rest();
        let l = Self::pad_line(self.pad_project(), "", 0);
        let id = l.id.clone();
        self.pad_change(|all| {
            all.push(l);
            true
        });
        self.pad_edit(&id, None, tx);
        self.pad_show(&id, tx);
    }

    /// Scrolls to a line. In a long Pad it's drawn only once it's in sight, and its place stands for it.
    fn pad_show(&self, id: &str, tx: &mut Tx) {
        let at = if !self.pad.board && self.pad_lines().len() > MANY { "at" } else { "pad" };
        tx.scroll_into_view(format!("{at}-{id}"));
    }

    /// Letters with nowhere to go: a new line begins with them, or goes on.
    pub fn pad_begin(&mut self, words: &str, tx: &mut Tx) {
        if self.pad.edit.is_none() {
            self.pad_add(tx);
        }
        if let Some(e) = self.pad_edited() {
            e.insert(words);
        }
        self.pad_typed();
    }

    /// Enter: what's after the caret is the next line; in an empty part, one step out.
    fn pad_enter(&mut self, tx: &mut Tx) {
        let Some((id, e)) = &self.pad.edit else { return };
        let (id, (a, b)) = (id.clone(), e.range());
        let (head, tail) = (e.text[..a].trim_end_matches('\n').to_owned(), e.text[b..].trim_start_matches('\n').to_owned());
        let depth = self.pad.lines.iter().find(|l| l.id == id).map_or(0, |l| l.depth);
        if head.trim().is_empty() && tail.trim().is_empty() {
            if depth > 0 {
                self.pad_change(|all| outline::at(all, &id).is_some_and(|i| outline::outdent(all, i)));
            }
            return;
        }
        let mut new = Self::pad_line(self.pad_project(), &tail, depth);
        let next = new.id.clone();
        // at its start: the new one goes above, and this one keeps its task
        let above = head.trim().is_empty();
        if above {
            new.text.clear();
        }
        self.pad_change(|all| {
            let Some(i) = outline::at(all, &id) else { return false };
            if above {
                all.insert(i, new);
                return true;
            }
            all[i].text = head;
            // under a line that has parts, the next one is the first of them
            let has = all.get(i + 1).is_some_and(|l| l.depth > depth);
            if has {
                new.depth = depth + 1;
            }
            all.insert(i + 1, new);
            true
        });
        if above {
            return;
        }
        self.pad.edit = None;
        self.pad_edit(&next, Some(0), tx);
        self.pad_show(&next, tx);
    }

    /// Backspace at a line's start: out one step, then into the line above. An empty first line goes.
    fn pad_join(&mut self, tx: &mut Tx) -> bool {
        let Some((id, e)) = &self.pad.edit else { return false };
        if e.range() != (0, 0) {
            return false;
        }
        let (id, text) = (id.clone(), e.text.clone());
        let all = self.pad_lines();
        let Some(i) = outline::at(&all, &id) else { return false };
        if all[i].depth > 0 && !text.trim().is_empty() {
            return self.pad_change(|all| outline::outdent(all, i));
        }
        let Some(up) = i.checked_sub(1).map(|k| all[k].clone()) else {
            if blank(&all[i]) {
                self.pad_rest();
                if let Some(next) = all.get(1) {
                    self.pad_edit(&next.id, Some(0), tx);
                }
            }
            return true;
        };
        // words never join a line that runs as something else, and a task's own line stays
        let own = |l: &Line| l.task.is_some() || l.heard.is_some();
        if !text.trim().is_empty() && (own(&up) || own(&all[i])) {
            return true;
        }
        let end = up.text.len();
        self.pad.edit = None;
        self.pad_change(|all| {
            all[i - 1].text.push_str(&text);
            let files = std::mem::take(&mut all[i].files);
            all[i - 1].files.extend(files);
            all.remove(i);
            true
        });
        self.pad_edit(&up.id, Some(end), tx);
        true
    }

    /// The line above or below, the caret at the near end.
    fn pad_step(&mut self, down: bool, tx: &mut Tx) -> bool {
        let Some((id, _)) = &self.pad.edit else { return false };
        if tx.input_at_visual_edge(EDIT, !down) != Some(true) {
            return false;
        }
        let all = self.pad_lines();
        let Some(i) = outline::at(&all, id) else { return false };
        let to = if down { all.get(i + 1) } else { i.checked_sub(1).and_then(|k| all.get(k)) };
        let Some(to) = to.map(|l| l.id.clone()) else { return down };
        self.pad_edit(&to, down.then_some(0), tx);
        self.pad_show(&to, tx);
        true
    }

    pub fn pad_indent(&mut self, id: &str, out: bool) {
        self.pad_change(|all| outline::at(all, id).is_some_and(|i| if out { outline::outdent(all, i) } else { outline::indent(all, i) }));
    }

    pub fn pad_shift(&mut self, id: &str, down: bool) {
        self.pad_change(|all| outline::at(all, id).is_some_and(|i| outline::shift(all, i, down)));
    }

    /// The same line goes on in a new row.
    pub fn pad_break(&mut self) {
        if let Some(x) = self.pad_edited() {
            x.insert("\n");
        }
        self.pad_typed();
    }

    /// The keys of a line you write in. False: the field does with it what it does.
    pub fn pad_key(&mut self, e: &KeyEvent, tx: &mut Tx) -> bool {
        let Some((id, _)) = self.pad.edit.clone() else { return false };
        if e.is_command('j') {
            self.pad_pick_typed();
            self.pad_ask(Question::Ask, tx);
            return true;
        }
        if let Some(mark) = [('b', "**"), ('i', "*"), ('e', "`")].iter().find(|m| e.is_command(m.0)).map(|m| m.1) {
            self.pad_pick_typed();
            self.pad_mark(mark);
            return true;
        }
        match &e.key {
            Key::Enter if e.mods.cmd => self.pad_go(&id, tx),
            Key::Enter if e.mods.shift => self.pad_break(),
            Key::Enter => self.pad_enter(tx),
            Key::Tab => self.pad_indent(&id, e.mods.shift),
            Key::Up | Key::Down if e.mods.alt => self.pad_shift(&id, e.key == Key::Down),
            Key::Up | Key::Down if !e.mods.shift && !e.mods.cmd => return self.pad_step(e.key == Key::Down, tx),
            Key::Backspace if !e.mods.cmd && !e.mods.alt => return self.pad_join(tx),
            Key::Escape if self.pad.asked.is_some() => self.pad_drop_ask(),
            Key::Escape => self.pad_rest(),
            _ => return false,
        }
        true
    }

    /// A picture goes with the line; several lines are a line each.
    pub fn pad_pasted(&mut self, c: &ClipboardContent, tx: &mut Tx) -> bool {
        #[cfg(target_arch = "wasm32")]
        if !c.web_files().is_empty() {
            for f in c.web_files() {
                self.pad_attach(f.name().to_owned(), Bytes::Pasted(f.clone()));
            }
            return true;
        }
        if !c.files().is_empty() {
            for f in c.files() {
                let name = f.file_name().map_or_else(|| "File".to_owned(), |n| n.to_string_lossy().into_owned());
                self.pad_attach(name, Bytes::File(f.clone()));
            }
            return true;
        }
        if c.text().trim().is_empty() {
            let Some(png) = c.image() else { return false };
            self.pad_attach("Pasted picture.png".to_owned(), Bytes::Here(png.png().to_vec()));
            return true;
        }
        let new = words::pasted(c.text());
        // a few words, or into the middle of a line's own code
        let fenced = self.pad.edit.as_ref().is_some_and(|(_, e)| e.text[..e.range().0].matches("```").count() % 2 == 1);
        if new.len() < 2 || fenced {
            return false;
        }
        self.pad_paste(new, tx);
        true
    }

    fn pad_paste(&mut self, new: Vec<words::Pasted>, tx: &mut Tx) {
        let Some((id, _)) = self.pad.edit.take() else { return };
        let (project, now) = (self.pad_project(), crate::state::now_ms());
        let base = self.pad.lines.iter().find(|l| l.id == id).map_or(0, |l| l.depth);
        let all: Vec<Line> = new
            .into_iter()
            .map(|p| Line {
                done: p.done.then_some(Done { by: By::You, at: now, pr: None }),
                ..Self::pad_line(project.clone(), &p.text, (base + p.depth).min(api::DEPTH))
            })
            .collect();
        let ids: Vec<String> = all.iter().map(|l| l.id.clone()).collect();
        let last = ids.last().cloned().unwrap_or_default();
        self.pad_change(|lines| {
            let Some(i) = outline::at(lines, &id) else { return false };
            let end = outline::block(lines, i).end;
            lines.splice(end..end, all);
            // the empty line you pasted into was only the place for them
            if blank(&lines[i]) {
                lines.remove(i);
            }
            true
        });
        if self.pad_lines().iter().any(|l| l.id == id && blank(l)) {
            self.pad_drop_blank(&id);
        }
        self.pad_show(&last, tx);
        let todo: Vec<String> = self
            .pad_lines()
            .iter()
            .filter(|l| ids.contains(&l.id) && l.done.is_none() && kind(l) == Kind::Do)
            .map(|l| l.id.clone())
            .collect();
        if todo.len() >= SORTS {
            self.pad_sort(todo);
        } else {
            self.pad_edit(&last, None, tx);
        }
    }

    fn pad_attach(&mut self, name: String, from: Bytes) {
        let Some((id, _)) = &self.pad.edit else { return };
        let id = id.clone();
        let ty = crate::compose::mime(&name).to_owned();
        self.say(format!("Keeping {name} with this line"));
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => {
                let f = api::File {
                    id: s(&v, "id").to_owned(),
                    name: s(&v, "name").to_owned(),
                    mime: s(&v, "mime").to_owned(),
                    size: v.get("size").and_then(Value::as_u64).unwrap_or(0),
                };
                a.pad_change(|all| outline::at(all, &id).map(|i| all[i].files.push(f)).is_some());
            }
            Err(e) => a.say(e),
        });
        self.link.upload(name, ty, from, For::Then(came));
    }

    pub fn pad_detach(&mut self, id: &str, file: &str) {
        self.pad_change(|all| outline::at(all, id).map(|i| all[i].files.retain(|f| f.id != file)).is_some());
    }

    // Tasks

    /// ⌘↵ on a line: opens the task it runs as, or runs it.
    pub fn pad_go(&mut self, id: &str, tx: &mut Tx) {
        let task = self.pad.lines.iter().find(|l| l.id == id).and_then(|l| l.task.clone());
        match task {
            Some(t) => self.pad_open(&t),
            None => self.pad_run(&[id.to_owned()], false, tx),
        }
    }

    pub fn pad_open(&mut self, task: &str) {
        self.pad_rest();
        self.go(Page::Task(task.to_owned()));
        self.pad.back = true;
    }

    pub(crate) fn pad_pick(&self) -> Value {
        let p = &self.pick;
        let some = |x: &str| (!x.is_empty()).then(|| x.to_owned());
        json!({ "agent": some(&p.agent), "model": some(&p.model), "effort": some(&p.effort), "mode": some(&p.mode) })
    }

    /// Runs lines as tasks. They say so at once.
    pub fn pad_run(&mut self, ids: &[String], together: bool, _: &mut Tx) {
        let all = self.pad_lines();
        let mut todo: Vec<usize> = ids.iter().filter_map(|id| outline::at(&all, id)).flat_map(|i| outline::leaves(&all, i)).collect();
        todo.retain(|i| all[*i].task.is_none() && all[*i].done.is_none());
        if todo.is_empty() {
            return;
        }
        self.pad_rest();
        self.pad.chosen.clear();
        self.pad.picked = None;
        let ids: Vec<String> = todo.iter().map(|i| all[*i].id.clone()).collect();
        self.pad_send();
        for l in self.pad.lines.iter_mut().filter(|l| ids.contains(&l.id)) {
            l.task = Some(String::new());
        }
        self.pad.starting.extend(ids.iter().cloned());
        let mine = ids.clone();
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let ran = |l: &Line| {
                let list = r.as_ref().ok().and_then(Value::as_array);
                list.into_iter().flatten().find(|x| s(x, "line") == l.id).map(|x| s(x, "task").to_owned())
            };
            let mut left = 0;
            a.pad.starting.retain(|id| !mine.contains(id));
            for l in a.pad.lines.iter_mut().filter(|l| mine.contains(&l.id) && l.task.as_deref().is_none_or(str::is_empty)) {
                l.task = ran(l);
                left += usize::from(l.task.is_none());
            }
            match &r {
                Err(e) => a.say(e.clone()),
                Ok(_) if left > 0 => {
                    a.say(if left == 1 { "One line didn't start".to_owned() } else { format!("{left} lines didn't start") });
                }
                Ok(_) => {}
            }
        });
        let args = json!({ "ids": ids, "together": together, "pick": self.pad_pick() });
        self.pad_cmd("pad.run", args, For::Then(came));
    }

    // Notes that were spoken (ADR-0299)

    fn pad_note_of(&self, id: &str) -> Option<(Line, api::Heard)> {
        let l = self.pad.lines.iter().find(|l| l.id == id)?.clone();
        let h = l.heard.clone()?;
        Some((l, h))
    }

    /// The note's own page: what it came to, and what was said.
    pub fn note_open(&mut self, id: &str) {
        self.pad_rest();
        self.pad_drop_ask();
        self.pad.picked = None;
        self.pad.reading = Some(id.to_owned());
        self.note_load(id);
    }

    fn note_load(&mut self, id: &str) {
        if self.pad.said.as_ref().is_some_and(|x| x.0 != id) {
            self.pad.said = None;
        }
        let of = id.to_owned();
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let said = r.and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
            a.pad.said = Some((of, said));
        });
        self.link.cmd("pad.said", json!({ "id": id }), For::Then(came));
    }

    /// What's to do of it becomes lines of yours under it, and runs when you said so. None of `which`: all that's left.
    pub fn note_take(&mut self, id: &str, which: Option<usize>, runs: bool, tx: &mut Tx) {
        let Some((l, h)) = self.pad_note_of(id) else { return };
        let todo: Vec<usize> = heard::open(&h).map(|x| x.0).filter(|i| which.is_none_or(|w| w == *i)).collect();
        let depth = (l.depth + 1).min(api::DEPTH);
        let new: Vec<Line> = todo.iter().map(|i| Self::pad_line(l.project.clone(), &h.todo[*i].text, depth)).collect();
        let mut ids: Vec<String> = new.iter().map(|l| l.id.clone()).collect();
        self.pad_rest();
        self.pad_change(|all| {
            let Some(i) = outline::at(all, id) else { return false };
            let end = outline::block(all, i).end;
            all.splice(end..end, new);
            if let Some(h) = &mut all[i].heard {
                for t in &todo {
                    h.todo[*t].taken = true;
                }
            }
            true
        });
        if runs {
            // the lines it had already too: they're what's to do from it as well
            if which.is_none() {
                ids = vec![id.to_owned()];
            }
            self.pad_run(&ids, false, tx);
        }
    }

    /// One of them isn't worth a line.
    pub fn note_drop(&mut self, id: &str, which: usize) {
        self.pad_change(|all| {
            let i = outline::at(all, id);
            i.and_then(|i| all[i].heard.as_mut()?.todo.get_mut(which)).map(|t| t.taken = true).is_some()
        });
    }

    /// An agent reads it again: it couldn't, or not well.
    pub fn note_reread(&mut self, id: &str) {
        let args = json!({ "id": id, "pick": self.pad_pick() });
        self.say("Reading it again".to_owned());
        self.pad_cmd(
            "pad.heard",
            args,
            For::Then(Then::new(|a: &mut Self, r| {
                if let Err(e) = r {
                    a.say(e);
                }
            })),
        );
    }

    /// A question about all of it, or the message to who was there.
    pub fn note_ask(&mut self, id: &str, what: Question, tx: &mut Tx) {
        let Some((l, _)) = self.pad_note_of(id) else { return };
        self.pad_rest();
        self.pad_drop_ask();
        self.pad.asked = Some(Asked {
            line: id.to_owned(),
            words: words::title(&l.text),
            at: self.at.get(),
            q: TextEdit::new(""),
            what,
            run: fresh(),
            busy: false,
            answer: String::new(),
            bad: String::new(),
            note: Some(id.to_owned()),
        });
        if what == Question::Ask { tx.focus_when_shown("pad-q", false) } else { self.pad_ask_now() }
    }

    /// One task that has all that was said, and only plans.
    fn note_plan(&mut self, id: &str) {
        let mut pick = self.pad_pick();
        pick["mode"] = json!("plan");
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => a.pad_open(v.pointer("/0/task").and_then(Value::as_str).unwrap_or_default()),
            Err(e) => a.say(e),
        });
        self.say("Starting a plan from it".to_owned());
        self.pad_cmd("pad.run", json!({ "ids": [id], "whole": true, "pick": pick }), For::Then(came));
    }

    /// It goes along to a task you have, and stays as it is.
    fn note_send(&mut self, id: &str, task: &str) {
        let name = self.task(task).map_or_else(String::new, |t| s(t, "title").to_owned());
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| a.say(r.map_or_else(|e| e, |_| format!("Sent to {name}"))));
        self.say("Sending it".to_owned());
        self.pad_cmd("pad.send", json!({ "id": id, "to": task }), For::Then(came));
    }

    pub fn note_copy(&mut self, id: &str, tx: &mut Tx) {
        let Some((l, h)) = self.pad_note_of(id) else { return };
        let said = self.pad.said.as_ref().filter(|x| x.0 == id).and_then(|x| x.1.as_ref().ok());
        let all = heard::markdown(&l.text, &h, said.map_or(&[], Vec::as_slice));
        self.copied(all, "the note", tx);
    }

    /// Everything a note can do.
    fn note_menu(&mut self, l: &Line, on: rune::PopupAnchor, tx: &mut Tx) {
        let Some(h) = l.heard.clone() else { return };
        // what was said is there by the time it's copied
        self.note_load(&l.id);
        let all = self.pad_lines();
        let runs = |i: &usize| all[*i].task.is_none() && all[*i].done.is_none();
        let had = outline::at(&all, &l.id).map_or(0, |i| outline::leaves(&all, i).iter().filter(|k| runs(k)).count());
        let (open, whole) = (heard::open(&h).count(), !matches!(h.stage, api::Stage::Listening));
        let mut m = PopupMenu::new();
        if let Some(t) = l.task.as_deref().filter(|t| !t.is_empty()) {
            m = m.item(PopupItem::new(format!("o:{t}"), "Open its task"));
        }
        if open + had > 0 {
            m = m.item(PopupItem::new("run", format!("Run what's to do ({})", open + had)));
        }
        if open > 0 {
            m = m.item(PopupItem::new("keep", "Keep them as lines"));
        }
        m = m
            .item(PopupItem::new("plan", "Make a plan from it").enabled(whole && l.task.is_none()))
            .item(PopupItem::new("ask", "Ask about it").enabled(whole));
        if h.hears == api::Hears::Meeting {
            m = m.item(PopupItem::new("message", "Write the follow-up message").enabled(whole));
        }
        let tasks = self.pad_tasks();
        if whole && !tasks.is_empty() {
            let sub = tasks.iter().fold(PopupMenu::new(), |m, (t, name)| m.item(PopupItem::new(format!("t:{t}"), name.clone())));
            m = m.submenu("Send to a task", sub);
        }
        m = m.separator();
        if self.pad.reading.as_deref() != Some(l.id.as_str()) {
            m = m.item(PopupItem::new("read", "Read what was said"));
        }
        m = m
            .item(PopupItem::new("copy", "Copy as markdown"))
            .item(PopupItem::new("name", "Rename"))
            .item(PopupItem::new("again", "Read it again").enabled(matches!(h.stage, api::Stage::Ready | api::Stage::Unread)))
            .separator()
            .item(PopupItem::new("del", "Delete").destructive(true));
        let id = l.id.clone();
        tx.popup_menu(m, on, move |a: &mut Self, picked, tx| match picked {
            Some("run") => a.note_take(&id, None, true, tx),
            Some("keep") => a.note_take(&id, None, false, tx),
            Some("plan") => a.note_plan(&id),
            Some("ask") => a.note_ask(&id, Question::Ask, tx),
            Some("message") => a.note_ask(&id, Question::Message, tx),
            Some("read") => a.note_open(&id),
            Some("copy") => a.note_copy(&id, tx),
            Some("name") => a.pad_edit(&id, None, tx),
            Some("again") => a.note_reread(&id),
            Some("del") => {
                a.pad.reading = None;
                a.pad_remove(std::slice::from_ref(&id));
            }
            Some(x) => match x.split_once(':') {
                Some(("t", t)) => a.note_send(&id, t),
                Some((_, t)) => a.pad_open(t),
                None => {}
            },
            None => {}
        });
    }

    /// What to listen to, where it can be more than your voice.
    pub fn listen_menu(&mut self, on: &str, tx: &mut Tx) {
        if !Self::listens_to_calls() {
            return self.listen_start(api::Hears::Voice, None);
        }
        let m = PopupMenu::new()
            .item(PopupItem::new("voice", "Voice note, from your microphone"))
            .item(PopupItem::new("meeting", "Meeting note, you and the call"));
        tx.popup_menu(m, on, |a: &mut Self, picked, _| match picked {
            Some("voice") => a.listen_start(api::Hears::Voice, None),
            Some("meeting") => a.listen_start(api::Hears::Meeting, None),
            _ => {}
        });
    }

    pub fn pad_send_to(&mut self, id: &str, task: &str) {
        self.pad_rest();
        self.pad.picked = None;
        self.pad_send();
        let name = self.task(task).map_or_else(String::new, |t| s(t, "title").to_owned());
        let args = json!({ "id": id, "to": task });
        if let Some(l) = self.pad.lines.iter_mut().find(|l| l.id == id) {
            l.task = Some(String::new());
        }
        self.pad.starting.insert(id.to_owned());
        let (id, task) = (id.to_owned(), task.to_owned());
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            a.pad.starting.remove(&id);
            if let Some(l) = a.pad.lines.iter_mut().find(|l| l.id == id && l.task.as_deref().is_none_or(str::is_empty)) {
                l.task = r.is_ok().then_some(task);
            }
            a.say(r.map_or_else(|e| e, |_| format!("Sent to {name}")));
        });
        self.pad_cmd("pad.send", args, For::Then(came));
    }

    /// The tasks a line may go to: the project's own that aren't over, the newest first.
    #[must_use]
    pub fn pad_tasks(&self) -> Vec<(String, String)> {
        let at = self.pad_project();
        let mut all: Vec<&Value> =
            self.tasks.rows.values().filter(|t| s(t, "parentId").is_empty() && t.get("archived") != Some(&Value::Bool(true))).collect();
        all.retain(|t| wisp_view::sections::project_of_row(t, &self.tasks.projects.list).is_some_and(|p| p.path == at));
        all.retain(|t| stand::merged(t).is_none());
        all.sort_by_key(|t| -wisp_view::model::updated(t));
        all.iter().take(8).map(|t| (s(t, "id").to_owned(), s(t, "title").to_owned())).collect()
    }

    pub fn pad_done(&mut self, id: &str, done: bool) {
        let now = crate::state::now_ms();
        self.pad_change(|all| {
            let Some(i) = outline::at(all, id) else { return false };
            // a line's parts are done with it
            for k in std::iter::once(i).chain(if done { outline::leaves(all, i) } else { Vec::new() }) {
                all[k].done = done.then(|| all[k].done.clone().unwrap_or(Done { by: By::You, at: now, pr: None }));
            }
            true
        });
    }

    pub fn pad_note(&mut self, id: &str, note: bool) {
        self.pad_change(|all| outline::at(all, id).map(|i| all[i].note = note).is_some());
    }

    pub fn pad_remove(&mut self, ids: &[String]) {
        self.pad.edit = self.pad.edit.take().filter(|e| !ids.contains(&e.0));
        let gone = self.pad_change(|all| {
            for id in ids {
                if let Some(i) = outline::at(all, id) {
                    let b = outline::block(all, i);
                    all.drain(b);
                }
            }
            true
        });
        if gone {
            let n = self.pad.steps;
            self.undoable(if ids.len() == 1 { "Line deleted" } else { "Lines deleted" }, move |a| {
                a.pad_undo_step(n);
            });
        }
    }

    pub fn pad_choose(&mut self, id: &str) {
        self.pad_rest();
        if !self.pad.chosen.remove(id) {
            self.pad.chosen.insert(id.to_owned());
        }
    }

    /// What an agent noticed is yours, at the end of your lines.
    pub fn pad_keep(&mut self, id: &str) {
        let mut all = self.pad_lines();
        let Some(mut l) = self.pad.lines.iter().find(|l| l.id == id).cloned() else { return };
        l.from = None;
        all.push(l);
        outline::settle(&mut all);
        let put = all.into_iter().filter(|l| l.id == id).collect();
        self.pad_write(put, Vec::new());
    }

    pub fn pad_dismiss(&mut self, id: &str) {
        self.pad_write(Vec::new(), vec![id.to_owned()]);
    }

    // Dragging

    /// Where the line in hand would land: before or after this one, as deep as the pointer is far in.
    pub fn pad_over(&mut self, on: &str, after: bool, into: Option<f32>) {
        let all = self.pad_lines();
        let Some((held, i)) = self.pad.held.as_deref().and_then(|h| outline::at(&all, h)).zip(outline::at(&all, on)) else { return };
        let mut to = i + usize::from(after);
        // over itself or its parts it stays where it is
        let b = outline::block(&all, held);
        if b.contains(&i) {
            to = b.end;
        }
        let Some(into) = into else {
            // beside a card, never into it: past what's under it, as deep as it is
            if after && !b.contains(&i) {
                to = outline::block(&all, i).end;
            }
            self.pad.over = Some((to, all[if b.contains(&i) { held } else { i }].depth));
            self.pad.over_card = Some((on.to_owned(), after));
            return;
        };
        let (low, high) = outline::may_be(&all, held, to);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 to 3
        let deep = (into / STEP_W).round().clamp(0.0, f32::from(api::DEPTH)) as u8;
        self.pad.over = Some((to, deep.clamp(low, high)));
    }

    pub fn pad_land(&mut self) {
        let (held, over) = (self.pad.held.take(), self.pad.over.take());
        (self.pad.over_col, self.pad.over_card) = (None, None);
        if let (Some(id), Some((to, depth))) = (held, over) {
            self.pad_change(|all| outline::at(all, &id).is_some_and(|i| outline::put(all, i, to, depth)));
        }
    }

    pub fn pad_let_go(&mut self) {
        (self.pad.held, self.pad.over, self.pad.over_col, self.pad.over_card) = (None, None, None, None);
    }

    /// Whether the card in hand may go to this column.
    #[must_use]
    pub fn pad_may(&self, col: Stand) -> bool {
        let Some(l) = self.pad.held.as_deref().and_then(|h| self.pad.lines.iter().find(|l| l.id == h)) else { return false };
        let from = self.pad_stand(l).stand;
        match col {
            c if c == from => true,
            Stand::Working => from == Stand::Open && !l.note,
            Stand::Done => matches!(from, Stand::Open | Stand::Needs),
            // only what you ticked yourself
            Stand::Open => l.task.is_none() && l.done.is_some(),
            Stand::Needs => false,
        }
    }

    /// The card in hand is let go in a column, over one of its cards or under them all.
    pub fn pad_drop(&mut self, col: Stand, tx: &mut Tx) {
        let Some(id) = self.pad.held.clone().filter(|_| self.pad_may(col)) else { return self.pad_let_go() };
        let from = self.pad.lines.iter().find(|l| l.id == id).map(|l| self.pad_stand(l).stand);
        self.pad_land();
        match col {
            c if Some(c) == from => {}
            Stand::Working => self.pad_run(&[id], false, tx),
            Stand::Done => self.pad_done(&id, true),
            Stand::Open => self.pad_done(&id, false),
            Stand::Needs => {}
        }
    }

    // What you selected

    /// The words selected in the line you write in.
    fn pad_pick_typed(&mut self) {
        let Some((id, e)) = &self.pad.edit else { return };
        let (a, b) = e.range();
        let r = if a == b { 0..e.text.len() } else { a..b };
        self.pad.picked = Some(Picked { parts: vec![(id.clone(), r)], at: self.at.get() });
    }

    /// What's selected now, wherever.
    #[must_use]
    pub fn pad_picked(&self) -> Option<Picked> {
        if let Some((id, e)) = &self.pad.edit {
            let (a, b) = e.range();
            return (a != b).then(|| Picked { parts: vec![(id.clone(), a..b)], at: self.at.get() });
        }
        self.pad.picked.clone()
    }

    /// Words selected in lines you only read: each text says which line it's of by its key.
    pub fn pad_picking(&mut self, c: &rune::SelectionChange, tx: &mut Tx) {
        let mut parts: Vec<(String, Range<usize>)> = Vec::new();
        for t in c.selection().filter(|_| !c.dragging()).into_iter().flat_map(rune::TextSelection::texts).filter(|t| t.is_selected()) {
            let Some(id) = t.key().and_then(|k| k.strip_prefix("pt-")).and_then(|k| k.rsplit_once('/')) else { continue };
            let (id, n) = (id.0, id.1.parse().unwrap_or(0));
            let Some(l) = self.pad.lines.iter().find(|l| l.id == id) else { continue };
            let r = picked_in(&l.text, n, t.range());
            match parts.last_mut().filter(|p| p.0 == id) {
                Some(p) => p.1 = p.1.start.min(r.start)..p.1.end.max(r.end),
                None => parts.push((id.to_owned(), r)),
            }
        }
        let now = (!parts.is_empty()).then(|| Picked { parts, at: self.at.get() });
        if now == self.pad.picked {
            return tx.live_only();
        }
        if now.is_some() {
            self.pad_rest();
        }
        self.pad.picked = now;
    }

    /// Sets the selected words so, or no longer.
    pub fn pad_mark(&mut self, m: &'static str) {
        let Some(p) = self.pad_picked().or_else(|| self.pad.picked.clone()) else { return };
        let mut now = None;
        self.pad_change(|all| {
            for (id, r) in &p.parts {
                let Some(l) = outline::at(all, id).map(|i| &mut all[i]) else { continue };
                let Some(w) = l.text.get(r.clone()) else { continue };
                let (a, b) = (r.start, r.end);
                let around = a >= m.len() && l.text[..a].ends_with(m) && l.text[b..].starts_with(m);
                let r = if around {
                    let w = w.to_owned();
                    l.text.replace_range(a - m.len()..b + m.len(), &w);
                    a - m.len()..b - m.len()
                } else {
                    let w = format!("{m}{w}{m}");
                    l.text.replace_range(r.clone(), &w);
                    a + m.len()..b + m.len()
                };
                now = Some((id.clone(), l.text.clone(), r));
            }
            true
        });
        if let (Some((id, text, r)), Some((on, e))) = (now, self.pad.edit.as_mut())
            && *on == id
        {
            *e = TextEdit::new(&text);
            e.set_selection(r.start, r.end);
        }
        if self.pad.edit.is_none() {
            self.pad.picked = None;
        }
    }

    /// The selected words as a task: all of a line runs that line; some of it becomes a line of its own below.
    pub fn pad_run_picked(&mut self, together: bool, tx: &mut Tx) {
        let Some(p) = self.pad_picked() else { return };
        let ids = if p.parts.len() > 1 {
            p.parts.into_iter().map(|x| x.0).collect()
        } else {
            self.pad_own_line(&p).into_iter().collect::<Vec<_>>()
        };
        self.pad_clear(tx);
        self.pad_run(&ids, together, tx);
    }

    /// The line the selected words are, or a new one for them right below it.
    fn pad_own_line(&mut self, p: &Picked) -> Option<String> {
        let (id, r) = p.parts.first()?.clone();
        let l = self.pad.lines.iter().find(|l| l.id == id)?.clone();
        let words = at(&l.text, &r);
        if words == l.text.trim() && l.task.is_none() && l.done.is_none() {
            return Some(id);
        }
        let new = Self::pad_line(l.project.clone(), &words, l.depth);
        let own = new.id.clone();
        self.pad_change(|all| {
            let Some(i) = outline::at(all, &id) else { return false };
            let end = outline::block(all, i).end;
            all.insert(end, new);
            true
        });
        Some(own)
    }

    pub fn pad_to_line(&mut self, tx: &mut Tx) {
        let Some(p) = self.pad_picked() else { return };
        let Some((id, r)) = p.parts.first().cloned() else { return };
        self.pad.edit = None;
        // all of it: it is its own line already
        if self.pad_own_line(&p).is_none_or(|own| own == id) {
            return self.pad_clear(tx);
        }
        // moved, not copied; a task's own line keeps what it was asked
        self.pad_change(|all| {
            let Some(l) = outline::at(all, &id).map(|i| &mut all[i]).filter(|l| l.task.is_none()) else { return false };
            if l.text.get(r.clone()).is_none_or(|w| w.trim() == l.text.trim()) {
                return false;
            }
            l.text.replace_range(r.clone(), "");
            // one space where they were, not two
            if l.text[r.start..].starts_with(' ') && (r.start == 0 || l.text[..r.start].ends_with([' ', '\n'])) {
                l.text.remove(r.start);
            }
            l.text.truncate(l.text.trim_end().len());
            true
        });
        self.pad_clear(tx);
    }

    pub fn pad_copy(&mut self, tx: &mut Tx) {
        let Some(p) = self.pad_picked() else { return };
        let text = |x: &(String, Range<usize>)| self.pad.lines.iter().find(|l| l.id == x.0).map(|l| at(&l.text, &x.1));
        let words = p.parts.iter().filter_map(text).collect::<Vec<_>>().join("\n");
        self.copied(words, "the words", tx);
        self.pad_clear(tx);
    }

    pub fn pad_clear(&mut self, tx: &mut Tx) {
        self.pad.picked = None;
        if let Some(e) = self.pad_edited() {
            let end = e.range().1;
            e.set_caret(end);
        }
        tx.clear_text_selection();
    }

    // Agents

    fn pad_stop_run(&self, run: &str) {
        self.link.cmd("runtime.quickCancel", json!({ "runId": run }), For::Quiet);
    }

    /// Asks an agent about the selected words: an answer over the page, or a proposal under the line.
    pub fn pad_ask(&mut self, what: Question, tx: &mut Tx) {
        let Some(p) = self.pad_picked().or_else(|| self.pad.picked.clone()) else { return };
        let Some((line, of)) = p.parts.first().cloned() else { return };
        let text = |x: &(String, Range<usize>)| self.pad.lines.iter().find(|l| l.id == x.0).map(|l| at(&l.text, &x.1));
        let words = p.parts.iter().filter_map(text).collect::<Vec<_>>().join("\n");
        if words.is_empty() {
            return;
        }
        self.pad_clear(tx);
        if matches!(what, Question::Split | Question::Clear) {
            self.pad_rest();
            return self.pad_propose(line, of, what, &words);
        }
        self.pad_drop_ask();
        let asked = Asked {
            line,
            words,
            at: p.at,
            q: TextEdit::new(""),
            what,
            run: fresh(),
            busy: false,
            answer: String::new(),
            bad: String::new(),
            note: None,
        };
        self.pad.asked = Some(asked);
        if what == Question::Ask { tx.focus_when_shown("pad-q", false) } else { self.pad_ask_now() }
    }

    pub fn pad_ask_now(&mut self) {
        let project = self.pad_project();
        let pick = self.pad_pick();
        let Some(a) = self.pad.asked.as_mut().filter(|a| !a.busy) else { return };
        if a.what == Question::Ask && a.q.text.trim().is_empty() {
            return;
        }
        a.run = fresh();
        (a.busy, a.answer, a.bad) = (true, String::new(), String::new());
        let run = a.run.clone();
        let args =
            json!({ "project": project, "text": a.words, "note": a.note, "what": a.what, "q": a.q.text, "pick": pick, "runId": run });
        let came = Then::new(move |app: &mut Self, r: Result<Value, String>| {
            // closed, or asked something else since
            let Some(a) = app.pad.asked.as_mut().filter(|a| a.run == run) else { return };
            a.busy = false;
            match r {
                Ok(v) => s(&v, "text").clone_into(&mut a.answer),
                Err(e) => a.bad = e,
            }
        });
        self.link.cmd("pad.ask", args, For::Then(came));
    }

    /// What's in the card's field, asked: from then on it's your own question.
    pub fn pad_ask_more(&mut self) {
        if let Some(a) = self.pad.asked.as_mut().filter(|a| !a.busy && !a.q.text.trim().is_empty()) {
            a.what = Question::Ask;
        } else {
            return;
        }
        self.pad_ask_now();
    }

    pub fn pad_drop_ask(&mut self) {
        if let Some(a) = self.pad.asked.take().filter(|a| a.busy) {
            self.pad_stop_run(&a.run);
        }
    }

    /// The answer is a note under the line it was about.
    pub fn pad_keep_answer(&mut self) {
        let Some(a) = self.pad.asked.take() else { return };
        self.pad_under(&a.line, &[a.answer], true);
    }

    /// The question and its answer, as a task.
    pub fn pad_run_answer(&mut self, tx: &mut Tx) {
        let Some(a) = self.pad.asked.take() else { return };
        let q = a.q.text.trim();
        let text = if q.is_empty() { a.words } else { format!("{}\n{q}", a.words) };
        let ids = self.pad_under(&a.line, &[text], false);
        self.pad_run(&ids, false, tx);
    }

    /// New lines as the last parts of one.
    fn pad_under(&mut self, line: &str, texts: &[String], note: bool) -> Vec<String> {
        let Some(l) = self.pad.lines.iter().find(|l| l.id == line).cloned() else { return Vec::new() };
        let depth = (l.depth + 1).min(api::DEPTH);
        let new: Vec<Line> = texts.iter().map(|t| Line { note, ..Self::pad_line(l.project.clone(), t, depth) }).collect();
        let ids = new.iter().map(|l| l.id.clone()).collect();
        self.pad_change(|all| {
            let Some(i) = outline::at(all, line) else { return false };
            let end = outline::block(all, i).end;
            all.splice(end..end, new);
            true
        });
        ids
    }

    fn pad_propose(&mut self, line: String, of: Range<usize>, what: Question, words: &str) {
        self.pad_discard();
        let text = self.pad.lines.iter().find(|l| l.id == line).map_or("", |l| l.text.as_str());
        let was = text.get(of.clone()).unwrap_or(text).to_owned();
        let run = fresh();
        let args = json!({ "project": self.pad_project(), "text": words, "what": what, "pick": self.pad_pick(), "runId": run });
        self.pad.prop =
            Some(Prop { line, what, of, was, run: run.clone(), busy: true, bad: String::new(), parts: Vec::new(), text: String::new() });
        let came = Then::new(move |app: &mut Self, r: Result<Value, String>| {
            let Some(p) = app.pad.prop.as_mut().filter(|p| p.run == run) else { return };
            p.busy = false;
            match r {
                Ok(v) => {
                    let parts = v.get("parts").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
                    p.parts = parts.map(|x| (x.to_owned(), true)).collect();
                    s(&v, "text").clone_into(&mut p.text);
                }
                Err(e) => p.bad = e,
            }
        });
        self.link.cmd("pad.ask", args, For::Then(came));
    }

    pub fn pad_discard(&mut self) {
        if let Some(p) = self.pad.prop.take().filter(|p| p.busy) {
            self.pad_stop_run(&p.run);
        }
    }

    /// Takes what was proposed: the ticked parts under the line, or the new words in place of the old.
    pub fn pad_accept(&mut self, runs: bool, tx: &mut Tx) {
        let Some(p) = self.pad.prop.take().filter(|p| !p.busy) else { return };
        if p.what == Question::Clear {
            // the line you're in is written over too
            self.pad_rest();
            let text = self.pad.lines.iter().find(|l| l.id == p.line).map_or_else(String::new, |l| l.text.clone());
            // the line may have changed since it was asked: only those very words are written over
            let only = || text.match_indices(&p.was).map(|m| m.0).fold((0, 0), |(n, _), i| (n + 1, i));
            let r = if text.get(p.of.clone()) == Some(p.was.as_str()) {
                p.of.clone()
            } else if let (1, i) = only() {
                i..i + p.was.len()
            } else {
                self.pad.prop = Some(p);
                return self.say("Those words changed since. Ask again, or keep yours".to_owned());
            };
            self.pad_change(|all| outline::at(all, &p.line).map(|i| all[i].text.replace_range(r, &p.text)).is_some());
            return;
        }
        let texts: Vec<String> = p.parts.into_iter().filter(|x| x.1).map(|x| x.0).collect();
        let ids = self.pad_under(&p.line, &texts, false);
        if runs {
            self.pad_run(&ids, false, tx);
        }
    }

    fn pad_sort(&mut self, ids: Vec<String>) {
        let run = fresh();
        let args = json!({ "ids": ids, "pick": self.pad_pick(), "runId": run });
        self.pad.sorting = Some(Sorting { ids, run: run.clone(), busy: true, ..Sorting::default() });
        let came = Then::new(move |app: &mut Self, r: Result<Value, String>| {
            let Some(x) = app.pad.sorting.as_mut().filter(|x| x.run == run) else { return };
            x.busy = false;
            match r.and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string())) {
                Ok(goes) => x.goes = goes,
                Err(e) => x.bad = e,
            }
        });
        self.pad_cmd("pad.sort", args, For::Then(came));
    }

    /// The pasted lines are only lines.
    pub fn pad_just_keep(&mut self) {
        if let Some(x) = self.pad.sorting.take().filter(|x| x.busy) {
            self.pad_stop_run(&x.run);
        }
    }

    /// Changes where a pasted line goes.
    pub fn pad_goes_menu(&mut self, id: &str, tx: &mut Tx) {
        let mut m = PopupMenu::new().item(PopupItem::new("new", "New task")).item(PopupItem::new("note", "Stays a note"));
        let tasks = self.pad_tasks();
        if !tasks.is_empty() {
            m = m.separator();
            for (t, name) in &tasks {
                m = m.item(PopupItem::new(format!("t:{t}"), format!("Follow-up to {name}")));
            }
        }
        let id = id.to_owned();
        tx.popup_menu(m, format!("goes-{id}"), move |a: &mut Self, picked, _| {
            let (Some(what), Some(x)) = (picked, a.pad.sorting.as_mut()) else { return };
            let Some(g) = x.goes.iter_mut().find(|g| g.id == id) else { return };
            let to = |goes| Sorted { id: id.clone(), goes, ..Sorted::default() };
            *g = match what.strip_prefix("t:") {
                Some(t) => Sorted {
                    task: Some(t.to_owned()),
                    name: tasks.iter().find(|x| x.0 == t).map_or_else(String::new, |x| x.1.clone()),
                    ..to(Goes::Task)
                },
                None => to(if what == "note" { Goes::Note } else { Goes::New }),
            };
        });
    }

    /// How many would start, and how many be sent.
    #[must_use]
    pub fn pad_counts(&self) -> (usize, usize) {
        let Some(x) = &self.pad.sorting else { return (0, 0) };
        let of = |g: Goes| x.goes.iter().filter(move |s| s.goes == g).map(|s| s.id.as_str());
        let sent: BTreeSet<&str> = of(Goes::Task).collect();
        let mut all = self.pad_lines();
        goes_on(&mut all, &x.goes);
        // one with parts starts as its parts
        let new: BTreeSet<usize> = of(Goes::New).filter_map(|id| outline::at(&all, id)).flat_map(|i| outline::leaves(&all, i)).collect();
        let starts = |i: &&usize| all[**i].task.is_none() && all[**i].done.is_none() && !sent.contains(all[**i].id.as_str());
        (new.iter().filter(starts).count(), sent.len())
    }

    /// Does what the list says: starts, sends, ticks off what's done, and drops what you had.
    pub fn pad_sorted(&mut self, tx: &mut Tx) {
        let Some(x) = self.pad.sorting.take() else { return };
        let of = |g: Goes| x.goes.iter().filter(move |s| s.goes == g);
        self.pad_change(|all| {
            goes_on(all, &x.goes);
            true
        });
        for s in of(Goes::Task) {
            if let Some(t) = s.task.clone() {
                self.pad_send_to(&s.id, &t);
            }
        }
        let new: Vec<String> = of(Goes::New).map(|s| s.id.clone()).collect();
        self.pad_run(&new, false, tx);
    }

    // Menus

    /// What else the selected words can do.
    pub fn pad_more(&mut self, tx: &mut Tx) {
        let Some(p) = self.pad_picked() else { return };
        let one = p.parts.len() == 1;
        let mut m =
            PopupMenu::new().item(PopupItem::new("done", "Is this already done?")).item(PopupItem::new("touch", "What would it touch?"));
        let tasks = self.pad_tasks();
        if one && !tasks.is_empty() {
            let sub = tasks.iter().fold(PopupMenu::new(), |m, (t, name)| m.item(PopupItem::new(format!("t:{t}"), name.clone())));
            m = m.submenu("Send to", sub);
        }
        m = m.separator();
        if one {
            m = m.item(PopupItem::new("line", "Move to its own line"));
        }
        m = m.item(PopupItem::new("copy", "Copy"));
        tx.popup_menu(m, "pad-more", move |a: &mut Self, picked, tx| {
            // the menu took the keyboard, and the words are still the ones meant
            if a.pad_picked().is_none() {
                a.pad.picked = Some(p);
            }
            match picked {
                Some("done") => a.pad_ask(Question::Done, tx),
                Some("touch") => a.pad_ask(Question::Touch, tx),
                Some("line") => a.pad_to_line(tx),
                Some("copy") => a.pad_copy(tx),
                Some(x) => {
                    if let Some((t, id)) = x.strip_prefix("t:").and_then(|t| Some((t, a.pad_picked().and_then(|p| a.pad_own_line(&p))?))) {
                        a.pad_send_to(&id, t);
                    }
                }
                None => {}
            }
        });
    }

    /// A press on a line's drawn words: a link opens, elsewhere you write from there on.
    pub fn pad_pressed(&mut self, id: &str, n: usize, tx: &mut Tx) {
        let Some(at) = tx.press_point().map(|p| [p.window_x, p.window_y]) else { return self.pad_edit(id, None, tx) };
        self.at.set(at);
        let line = id.to_owned();
        tx.text_offset_at(format!("pt-{id}/{n}"), at[0], at[1], move |a: &mut Self, to, tx| {
            let Some(l) = a.pad.lines.iter().find(|l| l.id == line).cloned() else { return };
            let start: usize = l.text.split_inclusive('\n').take(n).map(str::len).sum();
            let own = l.text[start..].split('\n').next().unwrap_or_default();
            let shown = drawn(own, n == 0);
            let (mut left, mut link) = (to.unwrap_or(0), None);
            for p in words::inline(shown) {
                if left < p.text.len() {
                    link = p.link;
                    break;
                }
                left -= p.text.len();
            }
            if let Some(url) = link.filter(|_| to.is_some()) {
                return a.follow_url(&url, tx);
            }
            let words: String = words::inline(shown).into_iter().map(|p| p.text).collect();
            let caret = to.map_or(l.text.len(), |to| start + (own.len() - shown.len()) + words::typed(shown, &words, to));
            a.pad_edit(&line, Some(caret), tx);
        });
    }

    pub fn pad_projects_menu(&mut self, tx: &mut Tx) {
        let now = self.pad_project();
        let mut m = PopupMenu::new();
        let all = self.pad_projects();
        for (i, (path, name)) in all.iter().enumerate() {
            m = m.item(PopupItem::new(i.to_string(), name.clone()).checked(*path == now));
        }
        m = m.item(PopupItem::new("none", "No project").checked(now.is_empty()));
        tx.popup_menu(m, "pad-project", move |a: &mut Self, picked, _| {
            let Some(p) = picked else { return };
            let to = p.parse::<usize>().ok().and_then(|i| all.get(i).map(|p| p.0.clone())).unwrap_or_default();
            a.pad_look_at(to);
        });
    }

    pub fn pad_look_at(&mut self, project: String) {
        self.pad_rest();
        self.pad_discard();
        self.pad_just_keep();
        self.pad_drop_ask();
        self.pad.chosen.clear();
        self.pad.picked = None;
        self.pad.reading = None;
        self.pad.project = Some(project);
        self.keep();
    }

    /// Everything a line can do, where you asked for it.
    pub fn pad_menu(&mut self, id: &str, on: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
        let all = self.pad_lines();
        let Some(i) = outline::at(&all, id) else { return };
        let l = &all[i];
        if l.heard.is_some() {
            return self.note_menu(l, on.into(), tx);
        }
        let todo = kind(l) == Kind::Do;
        let mut m = PopupMenu::new();
        if l.task.is_some() {
            m = m.item(PopupItem::new("open", "Open its task"));
        } else if todo && l.done.is_none() {
            let n = outline::leaves(&all, i).len();
            m = m.item(PopupItem::new("run", if n > 1 { format!("Run its {n} parts") } else { "Run as a task".to_owned() }));
            m = m.item(PopupItem::new("split", "Break into tasks")).item(PopupItem::new("clear", "Make it clearer"));
            let tasks = self.pad_tasks();
            if !tasks.is_empty() {
                let sub = tasks.iter().fold(PopupMenu::new(), |m, (t, name)| m.item(PopupItem::new(format!("t:{t}"), name.clone())));
                m = m.submenu("Send to", sub);
            }
        }
        if todo {
            m = m.separator().item(if l.done.is_some() {
                PopupItem::new("undo", "Not done")
            } else {
                PopupItem::new("done", "Mark it done")
            });
        }
        if l.task.is_none() && l.done.is_none() && matches!(kind(l), Kind::Do | Kind::Note) {
            m = m.item(PopupItem::new("note", "Just a thought").checked(l.note));
        }
        m = m
            .separator()
            .item(PopupItem::new("in", "Make it a part of the line above").enabled(i > 0 && l.depth <= all[i - 1].depth))
            .item(PopupItem::new("out", "One step out").enabled(l.depth > 0))
            .item(PopupItem::new("up", "Move up").enabled(i > 0))
            .item(PopupItem::new("down", "Move down").enabled(outline::block(&all, i).end < all.len()))
            .separator()
            .item(PopupItem::new("del", "Delete").destructive(true));
        let (id, task, note, text) = (id.to_owned(), l.task.clone(), l.note, l.text.clone());
        tx.popup_menu(m, on, move |a: &mut Self, picked, tx| {
            let whole = 0..text.len();
            match picked {
                Some("open") => a.pad_open(task.as_deref().unwrap_or_default()),
                Some("run") => a.pad_run(std::slice::from_ref(&id), false, tx),
                Some("split") => a.pad_propose(id.clone(), whole, Question::Split, &text),
                Some("clear") => a.pad_propose(id.clone(), whole, Question::Clear, &text),
                Some("done") => a.pad_done(&id, true),
                Some("undo") => a.pad_done(&id, false),
                Some("note") => a.pad_note(&id, !note),
                Some("in") => a.pad_indent(&id, false),
                Some("out") => a.pad_indent(&id, true),
                Some(way @ ("up" | "down")) => a.pad_shift(&id, way == "down"),
                Some("del") => a.pad_remove(std::slice::from_ref(&id)),
                Some(x) => {
                    if let Some(t) = x.strip_prefix("t:") {
                        a.pad_send_to(&id, t);
                    }
                }
                None => {}
            }
        });
    }
}

/// How far in one step of depth is.
pub const STEP_W: f32 = 28.0;

/// The words of one written line as they're drawn: a heading's and a bullet's sign is drawn another way.
#[must_use]
pub fn drawn(own: &str, first: bool) -> &str {
    if first {
        return words::heading(own).unwrap_or(own);
    }
    let own = own.trim_start();
    own.strip_prefix("- ").or_else(|| own.strip_prefix("* ")).unwrap_or(own)
}
