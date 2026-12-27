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
pub const BARS: usize = 28;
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
    /// all the words so far
    Words(String),
    /// the last of them
    Last(String),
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

/// The words in the box: each new reading of the whole dictation takes the last one's place.
#[derive(Debug, Default)]
pub struct Typed {
    around: Option<(String, String)>,
    shown: Option<String>,
    /// words the box held before you typed over it: never typed again
    skipped: Vec<String>,
    words: Vec<String>,
}

impl Typed {
    /// The box's text and its caret with `words` (all so far) in it, given what the box holds now and what's selected.
    pub fn say(&mut self, now: &str, sel: Range<usize>, words: &str) -> (String, usize) {
        if self.shown.as_deref().is_some_and(|s| s != now) {
            // you wrote in it: what's there stays, and only what comes after goes in, where the caret is
            self.skipped.clone_from(&self.words);
            self.around = None;
        }
        let all: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
        let new = all[after(&self.skipped, &all)..].join(" ");
        let (before, rest) = self.around.get_or_insert_with(|| {
            let from = if sel.is_empty() { out_of_word(now, sel.start) } else { sel.start };
            (now[..from].to_owned(), now[sel.end.max(from)..].to_owned())
        });
        let (text, caret) = between(before, rest, &new);
        self.words = all;
        self.shown = Some(text.clone());
        (text, caret)
    }

    /// The same words, cleaned, in their place: none when the box was changed since.
    fn cleaned(&self, now: &str, words: &str) -> Option<(String, usize)> {
        let (a, b) = self.around.as_ref()?;
        (self.shown.as_deref() == Some(now)).then(|| between(a, b, words))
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
    /// The microphone: listens, stops listening, or keeps the words as they were said.
    pub fn dictate(&mut self) {
        let key = self.draft_key().to_owned();
        let starts = self.voice.is_none();
        self.dictate_in(&key);
        if starts {
            self.focus = Some("prompt");
        }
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
                static N: AtomicU8 = AtomicU8::new(0);
                let n = u64::from(N.fetch_add(1, Relaxed)) | (u64::try_from(crate::state::now_ms()).unwrap_or(0) << 8);
                let stop = Arc::new(AtomicU8::new(GOES));
                self.voice = Some(Voice {
                    n,
                    key: key.to_owned(),
                    phase: Phase::Coming(0.0),
                    since: Instant::now(),
                    loud: VecDeque::new(),
                    silent: 0,
                    typed: Typed::default(),
                    heard: String::new(),
                    stop: stop.clone(),
                });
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
        self.voice.as_ref().filter(|v| v.key == self.draft_key())
    }

    pub fn dictated(&mut self, n: u64, h: Heard) {
        let here = self.draft_key().to_owned();
        let Some(v) = self.voice.as_mut().filter(|v| v.n == n) else { return };
        // you went somewhere else: nobody is dictating there
        if v.key != here && v.key != crate::anywhere::KEY && matches!(v.phase, Phase::Coming(_) | Phase::Listening) {
            v.phase = Phase::Ending;
            v.stop.store(STOPS, Relaxed);
        }
        match h {
            Heard::Getting(p) => v.phase = Phase::Coming(p),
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
            Heard::Words(w) => self.type_heard(&w),
            Heard::Last(w) => {
                self.type_heard(&w);
                self.clean();
            }
            Heard::Bad(why) => {
                self.voice = None;
                self.say(why);
            }
        }
    }

    fn type_heard(&mut self, words: &str) {
        let Some(v) = self.voice.as_mut().filter(|_| !words.trim().is_empty()) else { return };
        words.trim().clone_into(&mut v.heard);
        let d = self.drafts.entry(v.key.clone()).or_default();
        let (a, b) = d.range();
        let (follows, len) = (a == b && v.typed.shown.as_deref() == Some(d.text.as_str()), d.text.len());
        let was = v.typed.around.as_ref().map(|x| x.1.len());
        let (text, caret) = v.typed.say(&d.text, a..b, words);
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

/// The words as they come, and the sound as it goes: each at its own pace.
fn listen(link: &Link, n: u64, cwd: &str, stop: Arc<AtomicU8>) {
    let url = link.address(&format!("/api/voice/native-{n}"));
    let ready = Arc::new(OnceLock::new());
    words(&format!("{url}?cwd={}", crate::pics::encoded(cwd)), n, link.clone(), ready.clone(), stop.clone());
    let (tx, rx) = channel();
    let g = Goes { n, url, link: link.clone(), rx, ready, stop, wait: Vec::new(), shown: Vec::new() };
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
        Ok(mic) => g.on(mic),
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
                        "partial" => Heard::Words(text()),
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
    fn on(mut self, mic: crate::mic::Open) {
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

    #[test]
    fn words_go_where_the_caret_is_and_each_reading_takes_the_last_ones_place() {
        let mut t = Typed::default();
        let (x, at) = t.say("Fix  now", 4..4, "the login");
        assert_eq!((x.as_str(), at), ("Fix the login now", 13));
        let (x, _) = t.say(&x, at..at, "The login page.");
        assert_eq!(x, "Fix The login page. now");
        // you type at its end: that stays, and only the new words go in
        let y = format!("{x}, please");
        let (z, _) = t.say(&y, y.len()..y.len(), "The login page. And the footer");
        assert_eq!(z, "Fix The login page. now, please And the footer");
        assert_eq!(t.cleaned(&z, "and the footer").map(|c| c.0).as_deref(), Some("Fix The login page. now, please and the footer"));
        assert_eq!(t.cleaned("other", "x"), None);
    }

    #[test]
    fn a_selection_is_replaced_and_a_caret_in_a_word_goes_past_it() {
        assert_eq!(Typed::default().say("one two three", 4..7, "2").0, "one 2 three");
        assert_eq!(Typed::default().say("onetwo é", 3..3, "x").0, "onetwo x é");
        assert_eq!(Typed::default().say("", 0..0, "Hi").0, "Hi");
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
}
