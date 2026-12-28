//! Dictating into the prompt box (ADR-0220): this computer's microphone, the voice on the wisp the window shows, and
//! the words typed where the caret is as they're said. An agent can clean them after, when you picked one.

use crate::sys::Instant;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use serde_json::{Value, json};
use wisp_sync::sse::SseParser;
use wisp_view::model::s;

use crate::link::{For, Link, News, Then};
use crate::net::{self, Ask, Piece};
use crate::state::App;

/// How many of the last loudnesses the wave shows.
pub const BARS: usize = 180;
/// How long an agent has to clean what was said: a cold start is most of it.
const CLEANING: u64 = 25_000;
/// No sound at all for this many parts of a listening (50 ms each): the system gives an app that isn't allowed silence.
const DEAF: u32 = 60;

const GOES: u8 = 0;
const STOPS: u8 = 1;
const DROPPED: u8 = 2;

/// What a dictation says.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// the voice is coming: how much of its download is here
    Getting(f32),
    Ready,
    Loud(f32),
    /// all the words so far, and how many of them are settled
    Words(String, usize),
    /// the last of them
    Last(String),
    /// something to know, while it goes on
    Note(String),
    Bad(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Coming(f32),
    Listening,
    /// stopped: the last words are on their way
    Ending,
    /// who cleans them
    Cleaning(String),
}

/// A stretch of the box that was dictated, spaces around it too, and what was selected there before.
#[derive(Debug, Clone, PartialEq)]
struct Said {
    at: Range<usize>,
    over: String,
}

/// The words in the box: each new reading of the whole dictation takes the last one's place.
#[derive(Debug, Default)]
pub struct Typed {
    around: Option<(String, String)>,
    shown: Option<String>,
    /// words the box held before you typed over it: never typed again
    skipped: Vec<String>,
    words: Vec<String>,
    /// the stretch that grows, and those before it that you wrote after
    now: Option<Said>,
    earlier: Vec<Said>,
    /// the words in it that may still change
    open: Range<usize>,
}

impl Typed {
    /// The box's text and its caret with `words` (all so far, the first `settled` of them for good) in it, given what the
    /// box holds now and what's selected.
    pub fn say(&mut self, now: &str, sel: Range<usize>, words: &str, settled: usize) -> (String, usize) {
        if self.shown.as_deref().is_some_and(|s| s != now) {
            // you wrote in it: what's there stays, and only what comes after goes in, where the caret is
            self.earlier = self.said(now);
            self.skipped.clone_from(&self.words);
            self.around = None;
        }
        let all: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
        let skip = after(&self.skipped, &all);
        let new = all[skip..].join(" ");
        if self.around.is_none() {
            let from = if sel.is_empty() { out_of_word(now, sel.start) } else { sel.start };
            let to = sel.end.max(from);
            let over = self.say_over(now, from..to);
            self.around = Some((now[..from].to_owned(), now[to..].to_owned()));
            self.now = Some(Said { at: from..to, over });
        }
        let Some((before, rest)) = &self.around else { return (now.to_owned(), sel.end) };
        let (text, caret) = between(before, rest, &new);
        if let Some(said) = &mut self.now {
            let end = text.len() - rest.len();
            for s in self.earlier.iter_mut().filter(|s| s.at.start >= said.at.end) {
                s.at = s.at.start + end - said.at.end..s.at.end + end - said.at.end;
            }
            said.at.end = end;
        }
        let firm: usize = all[skip..].iter().take(settled.saturating_sub(skip)).map(|w| w.len() + 1).sum();
        self.open = (caret - new.len() + firm).min(caret)..caret;
        self.words = all;
        self.shown = Some(text.clone());
        (text, caret)
    }

    /// What you wrote of what's selected: the rest was dictated too, and doesn't come back.
    fn say_over(&mut self, now: &str, sel: Range<usize>) -> String {
        let mut over = now[sel.clone()].to_owned();
        for s in std::mem::take(&mut self.earlier).into_iter().rev() {
            let (a, b) = (s.at.start.max(sel.start), s.at.end.min(sel.end));
            if a >= b {
                self.earlier.push(s);
                continue;
            }
            over.replace_range(a - sel.start..b - sel.start, "");
            for at in [s.at.start..a, b..s.at.end].into_iter().filter(|r| !r.is_empty()) {
                self.earlier.push(Said { at, over: String::new() });
            }
        }
        self.earlier.sort_by_key(|s| s.at.start);
        over
    }

    /// The same words, cleaned, in their place: none when the box was changed since.
    fn cleaned(&self, now: &str, words: &str) -> Option<(String, usize)> {
        let (a, b) = self.around.as_ref()?;
        (self.shown.as_deref() == Some(now)).then(|| between(a, b, words))
    }

    /// Every stretch that was dictated, as the box is `now`: what you wrote in one isn't of it.
    fn said(&self, now: &str) -> Vec<Said> {
        let all = self.earlier.iter().chain(&self.now);
        match self.shown.as_deref() {
            Some(was) if was != now => all.flat_map(|s| past_edit(s, was, now)).collect(),
            _ => all.cloned().collect(),
        }
    }

    /// The box without what was dictated, and its caret: none when nothing was.
    fn without(&self, now: &str) -> Option<(String, usize)> {
        let mut all = self.said(now);
        all.sort_by_key(|s| s.at.start);
        let (mut text, mut caret) = (now.to_owned(), None);
        for s in all.iter().rev().filter(|s| !s.at.is_empty()) {
            text.replace_range(s.at.clone(), &s.over);
            let end = s.at.start + s.over.len();
            caret = Some(caret.map_or(end, |c: usize| c - s.at.len() + s.over.len()));
        }
        caret.map(|c| (text, c))
    }
}

/// Where a stretch of `was` is once you wrote in it once: in two pieces when that was inside it.
fn past_edit(s: &Said, was: &str, now: &str) -> Vec<Said> {
    let head = was.char_indices().zip(now.chars()).take_while(|((_, a), b)| a == b).map(|((_, a), _)| a.len_utf8()).sum::<usize>();
    let tail = was[head..].chars().rev().zip(now[head..].chars().rev()).take_while(|(a, b)| a == b).map(|x| x.0.len_utf8()).sum::<usize>();
    let end = was.len() - tail;
    let moved = |at: usize| at + now.len() - was.len();
    let first = s.at.start..s.at.end.min(head);
    let last = s.at.start.max(end)..s.at.end;
    let mut pieces: Vec<Said> = [first, moved(last.start)..moved(last.end.max(last.start))]
        .into_iter()
        .filter(|at| !at.is_empty())
        .map(|at| Said { at, over: String::new() })
        .collect();
    if let Some(p) = pieces.first_mut() {
        p.over.clone_from(&s.over);
    }
    pieces
}

/// What a dictation you cancelled took out of a box: said over it for a moment, and ⌘Z brings it back until you write there.
#[derive(Debug)]
pub struct Took {
    pub key: String,
    was: String,
    now: String,
    /// none once it's no longer said
    until: Option<Instant>,
}

impl Took {
    /// Whether it stops being said now.
    pub(crate) fn gone(&mut self, now: Instant) -> bool {
        self.until.take_if(|t| *t <= now).is_some()
    }
}

/// `words` between two texts, a space from the words beside them.
fn between(before: &str, rest: &str, words: &str) -> (String, usize) {
    let words = words.trim();
    let lead = if !words.is_empty() && before.chars().next_back().is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
    let tail = if !words.is_empty() && rest.chars().next().is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
    let head = format!("{before}{lead}{words}");
    (format!("{head}{tail}{rest}"), head.len())
}

/// A caret inside a word goes to that word's end.
fn out_of_word(t: &str, at: usize) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    if t[..at].chars().next_back().is_some_and(word) { at + t[at..].find(|c| !word(c)).unwrap_or(t.len() - at) } else { at }
}

/// Where the new words start when `skipped` are there already: past the last of them, which a later reading may have
/// moved by a word or two.
fn after(skipped: &[String], all: &[String]) -> usize {
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let Some(last) = skipped.last().map(|w| bare(w)) else { return 0 };
    let near = skipped.len() - 1;
    [Some(near), near.checked_sub(1), Some(near + 1), near.checked_sub(2), Some(near + 2)]
        .into_iter()
        .flatten()
        .find(|i| all.get(*i).is_some_and(|w| bare(w) == last))
        .map_or(skipped.len().min(all.len()), |i| i + 1)
}

/// A dictation, from the press on the microphone to its last word.
#[derive(Debug)]
pub struct Voice {
    n: u64,
    /// whose box it types in
    pub key: String,
    pub phase: Phase,
    pub since: Instant,
    pub loud: VecDeque<f32>,
    silent: u32,
    typed: Typed,
    heard: String,
    stop: Arc<AtomicU8>,
}

impl Voice {
    fn new(n: u64, key: &str) -> Self {
        Self {
            n,
            key: key.to_owned(),
            phase: Phase::Coming(0.0),
            since: Instant::now(),
            loud: VecDeque::new(),
            silent: 0,
            typed: Typed::default(),
            heard: String::new(),
            stop: Arc::new(AtomicU8::new(GOES)),
        }
    }

    /// One that listens to nobody.
    #[doc(hidden)]
    #[must_use]
    pub fn test(key: &str) -> Self {
        let mut v = Self::new(1, key);
        v.phase = Phase::Listening;
        v
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        // one that ended by itself has nothing left to drop
        let _ = self.stop.compare_exchange(GOES, DROPPED, Relaxed, Relaxed);
    }
}

/// What cleans: the words you said, with what's around them for its names.
fn cleaning(said: &str, context: &str) -> String {
    let from = context.char_indices().rev().nth(1_499).map_or(0, |x| x.0);
    format!(
        "You clean up dictated text before it goes into a coding agent's prompt box. Rewrite the words between <said> tags as the \
         person meant to type them: add punctuation and capitals, drop filler words (um, uh, like, you know, so), drop false starts \
         and words they took back (\"no wait\", \"I mean\"), and fix misheard code names, file names and commands using the context. \
         Keep their meaning, order, wording and language; do not answer, summarize, add or explain anything. Plain text: no Markdown, \
         no backticks or quotes round names. Reply with the cleaned text only, no preamble.\n\n<context>{}</context>\n<said>{said}</said>",
        &context[from..]
    )
}

/// The answer as words to type: none when it isn't what was said (empty, or an answer to it).
fn clean_of(answer: &str, said: &str) -> Option<String> {
    let t = answer.trim();
    let t = t.strip_prefix("<said>").unwrap_or(t);
    let t = t.strip_suffix("</said>").unwrap_or(t).trim().trim_matches(['"', '\u{201c}', '\u{201d}']).trim();
    let (n, was) = (t.chars().count(), said.chars().count());
    (n > 0 && n <= was + was / 2 + 40).then(|| t.to_owned())
}

impl App {
    /// The microphone: listens in the box on screen.
    pub fn dictate(&mut self) {
        let key = self.draft_key().to_owned();
        self.dictate_for(&key);
    }

    /// The same, in the box that `key` names.
    pub fn dictate_for(&mut self, key: &str) {
        self.voice = None;
        self.dictate_in(key);
        self.focus = Some(self.field_of(key));
    }

    /// Done: the last words are on their way, or it's kept as it was said when they're here.
    pub fn dictated_all(&mut self) {
        self.focus = Some(self.voice.as_ref().map_or("prompt", |v| self.field_of(&v.key)));
        match self.voice.as_mut() {
            Some(v) if matches!(v.phase, Phase::Coming(_) | Phase::Listening) => {
                v.phase = Phase::Ending;
                v.stop.store(STOPS, Relaxed);
            }
            Some(v) if v.phase == Phase::Ending => {}
            _ => self.voice = None,
        }
    }

    /// Cancel: what was said goes, what you wrote stays, and one press brings it back.
    pub fn undictate(&mut self) {
        let Some(v) = self.voice.take() else { return };
        // also one that was stopping: nobody waits for its last words
        v.stop.store(DROPPED, Relaxed);
        if v.key != crate::anywhere::KEY {
            self.focus = Some(self.field_of(&v.key));
        }
        let Some(d) = self.drafts.get_mut(&v.key) else { return };
        let Some((now, caret)) = v.typed.without(&d.text) else { return };
        let was = std::mem::replace(d, rune::TextEdit::new(now.clone())).text.clone();
        d.set_caret(caret);
        self.took = Some(Took { key: v.key.clone(), was, now, until: Some(Instant::now() + crate::state::TOAST) });
        self.link.wake_in(crate::state::TOAST.as_secs());
    }

    /// Whether something was just taken out of this box.
    #[must_use]
    pub fn took_from(&self, key: &str) -> bool {
        self.can_untake(key) && self.took.as_ref().is_some_and(|t| t.until.is_some())
    }

    fn can_untake(&self, key: &str) -> bool {
        let here = |t: &Took| t.key == key && self.drafts.get(key).is_some_and(|d| d.text == t.now);
        self.voice.is_none() && self.took.as_ref().is_some_and(here)
    }

    /// The same in the box on screen, for its key.
    pub fn untake_here(&mut self) -> bool {
        let key = self.draft_key().to_owned();
        self.untake(&key)
    }

    /// Whether it's back.
    pub fn untake(&mut self, key: &str) -> bool {
        if !self.can_untake(key) {
            return false;
        }
        let Some(t) = self.took.take() else { return false };
        let mut d = rune::TextEdit::new(t.was);
        d.set_caret(d.text.len());
        self.drafts.insert(t.key, d);
        true
    }

    /// The words in a box that may still change.
    #[must_use]
    pub fn unsettled(&self, key: &str) -> Option<Range<usize>> {
        let v = self.voice.as_ref().filter(|v| v.key == key && matches!(v.phase, Phase::Listening | Phase::Ending))?;
        let here = self.drafts.get(key).is_some_and(|d| v.typed.shown.as_deref() == Some(d.text.as_str()));
        Some(v.typed.open.clone()).filter(|r| here && !r.is_empty())
    }

    /// The same, in the box that `key` names.
    pub(crate) fn dictate_in(&mut self, key: &str) {
        match self.voice.as_mut() {
            Some(v) if v.phase == Phase::Listening => {
                v.phase = Phase::Ending;
                v.stop.store(STOPS, Relaxed);
            }
            Some(_) => self.voice = None,
            None => {
                let n = number();
                let v = Voice::new(n, key);
                let stop = v.stop.clone();
                self.voice = Some(v);
                listen(self.there(), n, &self.said_about(key), stop);
            }
        }
    }

    /// The folder of the project that what's said in a box is about: its files are written by their names.
    fn said_about(&self, key: &str) -> String {
        if let Some(t) = self.task(key) {
            return s(t, "cwd").to_owned();
        }
        self.projects().list.iter().find(|p| p.id == self.pick.project).map_or_else(String::new, |p| p.path.clone())
    }

    /// The one that types in the box on screen.
    #[must_use]
    pub fn listening(&self) -> Option<&Voice> {
        self.voice.as_ref().filter(|v| v.key == self.draft_key() || self.side_box().as_ref() == Some(&v.key))
    }

    pub fn dictated(&mut self, n: u64, h: Heard) {
        let (here, beside) = (self.draft_key().to_owned(), self.side_box());
        let Some(v) = self.voice.as_mut().filter(|v| v.n == n) else { return };
        // you went somewhere else: nobody is dictating there
        if v.key != here
            && beside.as_ref() != Some(&v.key)
            && v.key != crate::anywhere::KEY
            && matches!(v.phase, Phase::Coming(_) | Phase::Listening)
        {
            v.phase = Phase::Ending;
            v.stop.store(STOPS, Relaxed);
        }
        match h {
            Heard::Note(says) => self.say(says),
            Heard::Getting(p) => {
                if matches!(v.phase, Phase::Coming(_)) {
                    v.phase = Phase::Coming(p);
                }
            }
            Heard::Ready => {
                if matches!(v.phase, Phase::Coming(_)) {
                    v.phase = Phase::Listening;
                    v.since = Instant::now();
                }
            }
            Heard::Loud(x) => {
                v.loud.push_back(x);
                if v.loud.len() > BARS {
                    v.loud.pop_front();
                }
                v.silent = if x > 0.0 { 0 } else { v.silent + 1 };
                if v.silent == DEAF && v.heard.is_empty() && cfg!(target_os = "macos") {
                    self.say("No sound comes from the microphone. Allow wisp in System Settings, Privacy, Microphone".to_owned());
                }
            }
            Heard::Words(w, settled) => self.type_heard(&w, settled),
            Heard::Last(w) => {
                self.type_heard(&w, usize::MAX);
                self.clean();
            }
            Heard::Bad(why) => {
                self.voice = None;
                self.say(why);
            }
        }
    }

    fn type_heard(&mut self, words: &str, settled: usize) {
        let Some(v) = self.voice.as_mut().filter(|_| !words.trim().is_empty()) else { return };
        words.trim().clone_into(&mut v.heard);
        let d = self.drafts.entry(v.key.clone()).or_default();
        let (a, b) = d.range();
        let (follows, len) = (a == b && v.typed.shown.as_deref() == Some(d.text.as_str()), d.text.len());
        let was = v.typed.around.as_ref().map(|x| x.1.len());
        let (text, caret) = v.typed.say(&d.text, a..b, words, settled);
        if text == d.text {
            return;
        }
        // a caret you moved past the words moves along with them; one before them stays
        let at = match was {
            Some(rest) if follows && a > len - rest => (a + text.len()).saturating_sub(len),
            Some(rest) if follows && a < len - rest => a.min(text.len()),
            _ => caret,
        };
        *d = rune::TextEdit::new(text);
        d.set_caret(at);
    }

    /// What was said goes by an agent, when you picked one for it.
    fn clean(&mut self) {
        let Some(v) = self.voice.as_mut() else { return };
        if v.heard.is_empty() {
            self.voice = None;
            return self.say("Didn't hear anything".to_owned());
        }
        if self.cleans.is_empty() {
            self.voice = None;
            return;
        }
        let (agent, model) = self.cleans.split_once(':').unwrap_or((&self.cleans, ""));
        let (agent, model) = (agent.to_owned(), model.to_owned());
        let name = self.agents.iter().find(|a| a.id == agent).map_or_else(|| agent.clone(), |a| a.name.clone());
        v.phase = Phase::Cleaning(name);
        let (n, said) = (v.n, v.heard.clone());
        let before = v.typed.around.as_ref().map_or("", |x| x.0.as_str());
        let around = format!("{before}\n{}", self.tasks.rows.get(&v.key).map_or("", |t| s(t, "title")));
        let mut pick = json!({ "agent": agent });
        if !model.is_empty() {
            pick["model"] = json!(model);
        }
        let args = json!({ "prompt": cleaning(&said, &around), "cwd": "", "timeoutMs": CLEANING, "pick": pick });
        let then = Then::new(move |me: &mut Self, r: Result<Value, String>| me.cleaned(n, &said, r));
        self.there().cmd("runtime.quick", args, For::Then(then));
    }

    fn cleaned(&mut self, n: u64, said: &str, r: Result<Value, String>) {
        let Some(v) = self.voice.take_if(|v| v.n == n) else { return };
        let words = match r {
            Err(e) => return self.say(format!("Couldn't clean it, so it's as you said it. {e}")),
            Ok(a) => clean_of(s(&a, "text"), said),
        };
        let Some(d) = self.drafts.get_mut(&v.key) else { return };
        let was = d.text.clone();
        let Some(words) = words else { return self.say("It didn't come back cleaned, so it's as you said it".to_owned()) };
        // you wrote on meanwhile: it's yours now
        let Some((text, caret)) = v.typed.cleaned(&was, &words) else { return };
        if text == was {
            return;
        }
        *d = rune::TextEdit::new(text.clone());
        d.set_caret(caret);
        let key = v.key.clone();
        self.undoable("Cleaned up", move |me| {
            if let Some(d) = me.drafts.get_mut(&key).filter(|d| d.text == text) {
                *d = rune::TextEdit::new(was.clone());
            }
        });
    }
}

fn number() -> u64 {
    static N: AtomicU8 = AtomicU8::new(0);
    u64::from(N.fetch_add(1, Relaxed)) | (u64::try_from(crate::state::now_ms()).unwrap_or(0) << 8)
}

/// The words of a sound that comes in `rx`, by the number it gives back. It's over once nobody sends more of it.
pub(crate) fn hears(link: &Link, cwd: &str, rx: Receiver<Vec<i16>>) -> u64 {
    let n = number();
    let g = goes(link, n, cwd, Arc::new(AtomicU8::new(GOES)), rx);
    #[cfg(not(target_arch = "wasm32"))]
    crate::net::apart(move || g.on());
    #[cfg(target_arch = "wasm32")]
    g.on(Box::new(()));
    n
}

/// The words as they come, and the sound as it goes: each at its own pace.
fn goes(link: &Link, n: u64, cwd: &str, stop: Arc<AtomicU8>, rx: Receiver<Vec<i16>>) -> Goes {
    let url = link.address(&format!("/api/voice/native-{n}"));
    let ready = Arc::new(OnceLock::new());
    words(&format!("{url}?cwd={}", crate::pics::encoded(cwd)), n, link.clone(), ready.clone(), stop.clone());
    Goes { n, url, link: link.clone(), rx, ready, stop, wait: Vec::new(), shown: Vec::new() }
}

fn listen(link: &Link, n: u64, cwd: &str, stop: Arc<AtomicU8>) {
    let (tx, rx) = channel();
    let g = goes(link, n, cwd, stop, rx);
    // held while it goes on: dropping it lets the microphone go
    #[cfg(not(target_arch = "wasm32"))]
    crate::net::apart(move || match crate::mic::open(tx) {
        Ok(mic) => {
            g.on();
            drop(mic);
        }
        Err(e) => g.deaf(e),
    });
    #[cfg(target_arch = "wasm32")]
    crate::mic::open(tx, move |mic| match mic {
        Ok(mic) => g.on(Box::new(mic)),
        Err(e) => g.deaf(e),
    });
}

/// Reads the words.
fn words(url: &str, n: u64, link: Link, ready: Arc<OnceLock<()>>, stop: Arc<AtomicU8>) {
    let (mut parser, mut over) = (SseParser::new(), false);
    let bad = move |link: &Link, e: &str| {
        stop.store(DROPPED, Relaxed);
        link.tell(News::Heard(n, Heard::Bad(e.to_owned())));
    };
    let mut began = false;
    net::stream(Ask::get(url).with("accept", "text/event-stream"), net::Stop::default(), move |p| {
        match p {
            _ if over => return false,
            Piece::Began(200..300) => began = true,
            Piece::Began(at) => {
                over = true;
                bad(&link, if at == 404 { "This wisp can't listen yet. Update it to dictate" } else { "Dictating didn't start" });
            }
            Piece::Bytes(b) => {
                for e in parser.push(b) {
                    let v: Value = serde_json::from_str(&e.data).unwrap_or_default();
                    let text = || s(&v, "text").to_owned();
                    #[allow(clippy::cast_possible_truncation)]
                    let h = match e.event.as_str() {
                        "loading" => Heard::Getting(v.get("progress").and_then(Value::as_f64).unwrap_or(0.0) as f32),
                        "ready" => {
                            let _ = ready.set(());
                            Heard::Ready
                        }
                        // a wisp from before ADR-0282 doesn't say
                        "partial" => {
                            let n = v.get("settled").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
                            Heard::Words(text(), n.unwrap_or(usize::MAX))
                        }
                        "note" => Heard::Note(text()),
                        "final" => {
                            over = true;
                            Heard::Last(text())
                        }
                        "error" => {
                            over = true;
                            bad(&link, s(&v, "message"));
                            break;
                        }
                        _ => continue,
                    };
                    link.tell(News::Heard(n, h));
                }
            }
            Piece::Ended => {
                over = true;
                bad(&link, if began { "Dictating stopped. Try again" } else { crate::link::GONE });
            }
        }
        !over
    });
}

/// The sound on its way: one part after another, and what's said before the voice is ready waits for it.
struct Goes {
    n: u64,
    url: String,
    link: Link,
    rx: Receiver<Vec<i16>>,
    ready: Arc<OnceLock<()>>,
    stop: Arc<AtomicU8>,
    wait: Vec<i16>,
    shown: Vec<i16>,
}

/// How often what's heard goes, in ms.
const BEAT: u64 = 40;

impl Goes {
    fn deaf(&self, e: String) {
        net::ask(self.gone(), |_| ());
        self.link.tell(News::Heard(self.n, Heard::Bad(e)));
    }

    fn gone(&self) -> Ask {
        Ask { method: "DELETE", ..Ask::get(self.url.clone()) }.within(10)
    }

    /// What to send now, in this order, and whether it's the last of it.
    fn turn(&mut self) -> (Vec<Ask>, bool) {
        /// the most one request takes, in samples
        const MOST: usize = 30_000;
        let now = self.stop.load(Relaxed);
        if now == DROPPED {
            return (vec![self.gone()], true);
        }
        loop {
            match self.rx.try_recv() {
                Ok(x) => {
                    self.shown.extend_from_slice(&x);
                    self.wait.extend(x);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = self.stop.compare_exchange(GOES, STOPS, Relaxed, Relaxed);
                    break;
                }
            }
        }
        if self.shown.len() >= 800 {
            self.link.tell(News::Heard(self.n, Heard::Loud(crate::mic::loud(&self.shown))));
            self.shown.clear();
        }
        let ends = now == STOPS;
        let mut out = Vec::new();
        if self.ready.get().is_some() && (self.wait.len() >= 1_600 || ends) {
            for part in self.wait.chunks(MOST) {
                let bytes = part.iter().flat_map(|x| x.to_le_bytes()).collect();
                out.push(Ask::post(format!("{}/audio", self.url), "application/octet-stream", bytes).within(10));
            }
            self.wait.clear();
            if ends {
                out.push(Ask::post(format!("{}/stop", self.url), "application/json", b"{}".to_vec()).within(10));
                return (out, true);
            }
        }
        // a minute at most waits for a voice that's still coming: the last one
        let over = self.wait.len().saturating_sub(60 * 16_000);
        self.wait.drain(..over);
        (out, false)
    }

    /// The last of it went, or didn't.
    fn ended(&self, fine: bool) {
        if !fine && self.stop.load(Relaxed) != DROPPED {
            self.link.tell(News::Heard(self.n, Heard::Bad("Dictating stopped before its last words".to_owned())));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn on(mut self) {
        loop {
            let (all, last) = self.turn();
            let mut fine = true;
            for a in all {
                fine = net::wait(a).is_some_and(|r| r.fine());
            }
            if last {
                return self.ended(fine);
            }
            std::thread::sleep(Duration::from_millis(BEAT));
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn on(mut self, mic: Box<dyn std::any::Any>) {
        fn send(mut all: VecDeque<Ask>, fine: bool, then: Box<dyn FnOnce(bool)>) {
            match all.pop_front() {
                None => then(fine),
                Some(a) => net::ask(a, move |r| send(all, r.is_some_and(|r| r.fine()), then)),
            }
        }
        let (all, last) = self.turn();
        let then = move |fine| {
            if last {
                self.ended(fine);
                drop(mic);
            } else {
                net::later(BEAT, move || self.on(mic));
            }
        };
        send(all.into(), true, Box::new(then));
    }
}

#[cfg(test)]
mod tests {
    use super::{Typed, after, clean_of};
    use crate::link::Link;
    use crate::state::App;

    #[test]
    fn words_go_where_the_caret_is_and_each_reading_takes_the_last_ones_place() {
        let mut t = Typed::default();
        let (x, at) = t.say("Fix  now", 4..4, "the login", usize::MAX);
        assert_eq!((x.as_str(), at), ("Fix the login now", 13));
        let (x, _) = t.say(&x, at..at, "The login page.", usize::MAX);
        assert_eq!(x, "Fix The login page. now");
        // you type at its end: that stays, and only the new words go in
        let y = format!("{x}, please");
        let (z, _) = t.say(&y, y.len()..y.len(), "The login page. And the footer", usize::MAX);
        assert_eq!(z, "Fix The login page. now, please And the footer");
        assert_eq!(t.cleaned(&z, "and the footer").map(|c| c.0).as_deref(), Some("Fix The login page. now, please and the footer"));
        assert_eq!(t.cleaned("other", "x"), None);
    }

    #[test]
    fn a_selection_is_replaced_and_a_caret_in_a_word_goes_past_it() {
        assert_eq!(Typed::default().say("one two three", 4..7, "2", usize::MAX).0, "one 2 three");
        assert_eq!(Typed::default().say("onetwo é", 3..3, "x", usize::MAX).0, "onetwo x é");
        assert_eq!(Typed::default().say("", 0..0, "Hi", usize::MAX).0, "Hi");
    }

    #[test]
    fn a_later_reading_that_merges_words_goes_on_after_them() {
        let w = |x: &str| x.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(after(&w("log in page"), &w("login page. so")), 2);
        assert_eq!(after(&[], &w("a b")), 0);
        assert_eq!(after(&w("a b c"), &w("x")), 1);
    }

    #[test]
    fn an_answer_to_the_words_is_not_the_words() {
        assert_eq!(clean_of("<said>Fix it.</said>", "um fix it").as_deref(), Some("Fix it."));
        assert_eq!(clean_of("\u{201c}Fix it.\u{201d}", "fix it").as_deref(), Some("Fix it."));
        assert_eq!(clean_of("", "fix"), None);
        assert_eq!(clean_of(&"Sure, here is how. ".repeat(9), "fix it"), None);
    }

    #[test]
    fn the_words_that_may_still_change_are_known() {
        let mut t = Typed::default();
        let (x, at) = t.say("Hi. ", 4..4, "fix the login page", 2);
        assert_eq!(&x[t.open.clone()], "login page");
        let (x, _) = t.say(&x, at..at, "fix the login page", usize::MAX);
        assert_eq!(&x[t.open.clone()], "");
        // the first four are in the box since you wrote after them
        let y = format!("{x}!");
        let (z, _) = t.say(&y, y.len()..y.len(), "fix the login page and the footer", 5);
        assert_eq!((z.as_str(), &z[t.open.clone()]), ("Hi. fix the login page! and the footer", "the footer"));
    }

    #[test]
    fn cancelling_takes_out_what_was_said_and_nothing_else() {
        let mut t = Typed::default();
        assert_eq!(t.without("Fix  now"), None);
        let (x, at) = t.say("Fix  now", 4..4, "the login", 0);
        assert_eq!(t.without(&x), Some(("Fix  now".to_owned(), 4)));
        // written after it, then more said, then written inside what was said
        let y = format!("{}, please{}", &x[..at], &x[at..]);
        let c = at + ", please".len();
        let (z, _) = t.say(&y, c..c, "the login and more", 0);
        assert_eq!(z, "Fix the login, please and more now");
        assert_eq!(t.without(&z).map(|x| x.0).as_deref(), Some("Fix , please now"));
        let w = z.replace("login", "loXgin");
        assert_eq!(t.without(&w).map(|x| x.0).as_deref(), Some("Fix X, please now"));
        assert_eq!(t.without(&format!("Oh. {z}")).map(|x| x.0).as_deref(), Some("Oh. Fix , please now"));
    }

    #[test]
    fn cancelling_brings_back_what_was_said_over() {
        let mut t = Typed::default();
        let (x, _) = t.say("one two three", 4..7, "2 é", 0);
        assert_eq!(t.without(&x), Some(("one two three".to_owned(), 7)));
        // the same words again, and one of yours, are picked and said over
        let mut t = Typed::default();
        let (x, _) = t.say("one", 3..3, "two three", 0);
        let y = format!("{x} four");
        let (z, _) = t.say(&y, 4..y.len(), "two three and five", 0);
        assert_eq!((z.as_str(), t.without(&z).map(|x| x.0).as_deref()), ("one and five", Some("one four")));
    }

    #[test]
    fn what_was_taken_out_comes_back_until_you_write() {
        let mut a = App::with(Link::offline());
        a.drafts.insert(String::new(), rune::TextEdit::new("Hi."));
        let key = a.draft_key().to_owned();
        a.drafts.insert(key.clone(), rune::TextEdit::new("Hi."));
        a.voice = Some(super::Voice::test(&key));
        a.type_heard("fix the login", 1);
        let said = a.drafts[&key].text.clone();
        assert_eq!(a.unsettled(&key).map(|r| said[r].to_owned()).as_deref(), Some("the login"));
        a.undictate();
        assert!(a.voice.is_none() && a.took_from(&key));
        assert!(!a.drafts[&key].text.contains("fix"));
        // the line over the box goes, and the way back stays
        let later = super::Instant::now() + crate::state::TOAST;
        assert!(a.took.as_mut().unwrap().gone(later) && !a.took_from(&key));
        assert!(a.untake(&key) && a.drafts[&key].text == said && !a.took_from(&key));

        a.voice = Some(super::Voice::test(&key));
        a.type_heard("again", 0);
        a.undictate();
        a.drafts.insert(key.clone(), rune::TextEdit::new("Mine"));
        assert!(!a.untake(&key) && a.drafts[&key].text == "Mine");
    }
}
