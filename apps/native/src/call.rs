//! A call with an agent (ADR-0242): this device's microphone and speaker, and the line to the wisp the task is on. The
//! agent on it only talks; the work is its helpers'. It fills the page, or folds to a line over the box.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use rune::{Color, LiveShape};
use serde_json::{Value, json};
use wisp_call_api::{Down, Helper, HelperState, State};
use wisp_sync::sse::SseParser;
use wisp_view::model::s;

use crate::link::{For, Link, News, Then};
use crate::net::{self, Ask, Piece};
use crate::speaker::{At, Speaker};
use crate::state::{App, Page};
use crate::sys::Instant;

/// How often what's heard goes on and the line is drawn, in ms.
const BEAT: u64 = 20;
/// What one request of sound holds: 100 ms, and never more than the wisp takes.
const PART: usize = 1_600;
const MOST: usize = 30_000;
/// How long a lost line is asked for again: the wisp ends a call nobody is on after 20 s.
const LOST: u64 = 18_000;
/// No sound at all for this long: the system gives an app that isn't allowed silence.
const DEAF: u64 = 4_000;
/// A device that went (headphones pulled out) says nothing at all: it's opened again after this.
#[cfg(not(target_arch = "wasm32"))]
const GONE: u64 = 2_000;

const GOES: u8 = 0;
const OVER: u8 = 1;

/// What a call says to the window.
#[derive(Debug)]
pub enum Said {
    Down(Down),
    /// this sentence is heard now
    Began(u32),
    /// the line is lost and asked for again, or it's back
    Lost(bool),
    /// a second went by
    Second,
    /// nothing comes from the microphone
    Deaf,
    /// it's over, and why when that's worth saying
    Bad(String),
}

/// One going on.
pub struct Call {
    pub n: u64,
    /// its line on the wisp, once it answered: a secret, never shown or logged
    id: String,
    /// the task it's about; empty while a call from New task has started none
    pub key: String,
    /// the task it began on: empty from New task
    from: String,
    /// the crew member who was called; else empty
    pub member: String,
    link: Link,
    /// what comes before it's on: how much of the voice's download is here
    pub coming: Option<f64>,
    pub state: State,
    pub muted: bool,
    pub lost: bool,
    /// it fills the page
    pub full: bool,
    pub since: Option<Instant>,
    /// your words, and whether you're still saying them
    pub yours: (String, bool),
    /// the sentences it says to them, by number, and the last one heard
    said: Vec<(u32, String)>,
    heard: u32,
    pub helpers: Vec<Helper>,
    pub wave: Arc<Wave>,
    speaker: Speaker,
    stop: Arc<AtomicU8>,
}

impl Call {
    /// What it said to your last words, as far as it's heard.
    #[must_use]
    pub fn says(&self) -> String {
        let all: Vec<&str> = self.said.iter().filter(|x| x.0 <= self.heard).map(|x| x.1.as_str()).collect();
        // a long answer moves on: what's said now is in sight, not where it began
        all[all.len().saturating_sub(3)..].join(" ")
    }

    /// Where it stands, in a word or two.
    #[must_use]
    pub fn stands(&self) -> String {
        match (&self.coming, self.state) {
            _ if self.lost => "Reconnecting".to_owned(),
            (Some(p), _) if *p > 0.0 && *p < 1.0 => format!("Getting the voice, {:.0}%", p * 100.0),
            (Some(_), _) => "Calling".to_owned(),
            _ if self.muted => "You're muted".to_owned(),
            _ if self.needs().is_some() => "Needs your answer".to_owned(),
            (_, State::Speaking) => "Speaking".to_owned(),
            (_, State::Thinking) => "Thinking".to_owned(),
            _ => "Listening".to_owned(),
        }
    }

    /// The helper that waits for you, with what it asks.
    #[must_use]
    pub fn needs(&self) -> Option<&Helper> {
        self.helpers.iter().find(|h| h.state == HelperState::Needs && h.ask.is_some())
    }

    #[must_use]
    pub fn working(&self) -> usize {
        self.helpers.iter().filter(|h| h.state == HelperState::Working).count()
    }

    /// How long it's been: `1:06`.
    #[must_use]
    pub fn time(&self) -> String {
        let t = self.since.map_or(0, |x| x.elapsed().as_secs());
        if t >= 3_600 { format!("{}:{:02}:{:02}", t / 3_600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) }
    }

    /// Lets go of the microphone and the speaker, at once.
    fn drop_line(&self) {
        self.stop.store(OVER, Relaxed);
        self.speaker.hush();
    }
}

impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Call").field("state", &self.state).finish_non_exhaustive()
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.drop_line();
    }
}

/// Tells one call from the next: what a call that's over still says is nobody's.
static N: AtomicU64 = AtomicU64::new(1);

impl App {
    /// The wisp has calls, and they're on.
    #[must_use]
    pub fn calls(&self) -> bool {
        *self.conf("call.on") == Value::Bool(true)
    }

    /// The call, when it's what this page is about.
    #[must_use]
    pub fn on_call(&self) -> Option<&Call> {
        self.call.as_ref().filter(|c| self.its_page(c))
    }

    fn its_page(&self, c: &Call) -> bool {
        match &self.page {
            _ if !c.member.is_empty() => matches!(&self.page, Page::Member(id) if *id == c.member),
            Page::Task(id) => *id == c.key,
            Page::New => c.key.is_empty() || c.from.is_empty(),
            _ => false,
        }
    }

    /// Whom this page calls: the crew member, the task, and what `call.start` is asked.
    fn whom(&mut self) -> (String, String, Value) {
        // the crew's own box begins a task as New task's does: that's where a call from it is
        if self.page == Page::Crew {
            self.go(Page::New);
        }
        if let Page::Member(id) = &self.page {
            return (id.clone(), String::new(), json!({ "member": id }));
        }
        let key = self.draft_key().to_owned();
        if !key.is_empty() {
            let args = json!({ "task": key });
            return (String::new(), key, args);
        }
        let mut a = json!({ "agent": self.pick.agent });
        if let Some(p) = self.projects().list.iter().find(|p| p.id == self.pick.project).filter(|p| !p.path.is_empty()) {
            a["cwd"] = json!(p.path);
        }
        (String::new(), key, a)
    }

    /// Calls the agent of the task on screen, the crew member whose page it is, or from New task an agent of its own.
    pub fn ring(&mut self) {
        if self.call.is_some() {
            return self.unfold_call();
        }
        // one microphone: what was being dictated stays as it is
        self.voice = None;
        let (member, key, args) = self.whom();
        let link = match () {
            () if !member.is_empty() => &self.link,
            () if key.is_empty() => self.there(),
            () => self.on(&key),
        }
        .clone();
        let n = N.fetch_add(1, Relaxed);
        let (tell, at) = channel();
        let (hears, mic) = channel();
        let (speaker, wave, stop) = (Speaker::new(tell), Arc::new(Wave::default()), Arc::new(AtomicU8::new(GOES)));
        self.call = Some(Call {
            n,
            id: String::new(),
            from: key.clone(),
            member,
            key,
            link: link.clone(),
            coming: Some(0.0),
            state: State::Listening,
            muted: false,
            lost: false,
            full: true,
            since: None,
            yours: (String::new(), false),
            said: Vec::new(),
            heard: 0,
            helpers: Vec::new(),
            wave: wave.clone(),
            speaker: speaker.clone(),
            stop: stop.clone(),
        });
        let line = Arc::new(Line {
            n,
            link: link.clone(),
            url: OnceLock::new(),
            ready: OnceLock::new(),
            stop,
            speaker: speaker.clone(),
            played: AtomicU32::new(0),
        });
        let runs = Runs {
            line: line.clone(),
            mic,
            at,
            wave,
            posts: Posts::default(),
            wait: Vec::new(),
            loud: 0.0,
            quiet: Some(Instant::now()),
            last: Instant::now(),
            told: 0,
            began: Instant::now(),
        };
        // the microphone at once, in the press itself: a browser gives sound to nothing else, and the system may ask
        #[cfg(not(target_arch = "wasm32"))]
        net::apart(move || runs.run(&hears));
        #[cfg(target_arch = "wasm32")]
        crate::mic::talk(hears, speaker, move |held| match held {
            Ok(held) => runs.run(held),
            Err(e) => runs.line.tell(Said::Bad(e)),
        });
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| a.answered_call(n, &line, r));
        link.cmd("call.start", args, For::Then(then));
    }

    fn answered_call(&mut self, n: u64, line: &Arc<Line>, r: Result<Value, String>) {
        let ours = self.call.as_mut().filter(|c| c.n == n);
        match (ours, r) {
            (Some(c), Ok(v)) => {
                s(&v, "line").clone_into(&mut c.id);
                let _ = line.url.set(line.link.address(&format!("/api/call/{}", c.id)));
                listen(line.clone(), 0);
            }
            (Some(_), Err(e)) => {
                self.call = None;
                self.say(e);
            }
            // hung up before it answered
            (None, Ok(v)) => line.link.cmd("call.end", json!({ "line": s(&v, "line") }), For::Then(Then::new(|_: &mut Self, _| ()))),
            (None, Err(_)) => {}
        }
    }

    pub fn hang_up(&mut self) {
        let Some(c) = self.call.take() else { return };
        if !c.id.is_empty() {
            c.link.cmd("call.end", json!({ "line": c.id }), For::Then(Then::new(|_: &mut Self, _| ())));
        }
        self.after_call(&c);
    }

    /// A call from New task leaves you on the task it began, not on an empty New task.
    fn after_call(&mut self, c: &Call) {
        if c.full && self.page == Page::New && !c.key.is_empty() {
            self.go(Page::Task(c.key.clone()));
        }
    }

    pub fn mute_call(&mut self) {
        let Some(c) = self.call.as_mut() else { return };
        c.muted = !c.muted;
        if c.muted {
            c.yours.1 = false;
        }
        c.wave.mute(c.muted);
        if !c.id.is_empty() {
            c.link.cmd("call.mute", json!({ "line": c.id, "on": c.muted }), For::Then(Then::new(|_: &mut Self, _| ())));
        }
    }

    /// Back to the task, with the call on a line over its box.
    pub fn fold_call(&mut self) {
        let Some(c) = self.call.as_mut() else { return };
        c.full = false;
        let key = c.key.clone();
        // a call from New task whose first job began one: that's the task
        if self.page == Page::New && !key.is_empty() {
            self.go(Page::Task(key));
        }
    }

    pub fn unfold_call(&mut self) {
        let Some(c) = self.call.as_mut() else { return };
        c.full = true;
        let to = match () {
            () if !c.member.is_empty() => Page::Member(c.member.clone()),
            () if c.key.is_empty() => Page::New,
            () => Page::Task(c.key.clone()),
        };
        self.focus = None;
        self.go(to);
    }

    /// Answers what a helper asks, on the page of the call.
    pub fn answer_helper(&mut self, id: &str, text: &str) {
        let Some(c) = self.call.as_mut() else { return };
        let Some(h) = c.helpers.iter_mut().find(|h| h.id == id) else { return };
        let Some(q) = h.ask.take() else { return };
        // at work again, until it says otherwise
        h.state = HelperState::Working;
        let (n, of, ask) = (c.n, id.to_owned(), q.id.clone());
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let Err(e) = r else { return };
            if let Some(h) = a.call.as_mut().filter(|c| c.n == n).and_then(|c| c.helpers.iter_mut().find(|h| h.id == of)) {
                (h.state, h.ask) = (HelperState::Needs, Some(q));
            }
            a.say(e);
        });
        c.link.cmd("runtime.answer", json!({ "id": id, "text": text, "askId": ask }), For::Then(then));
    }

    pub fn called(&mut self, n: u64, said: Said) {
        let Some(c) = self.call.as_mut().filter(|c| c.n == n) else { return };
        match said {
            Said::Down(d) => self.call_says(d),
            Said::Began(i) => c.heard = c.heard.max(i),
            Said::Lost(on) => c.lost = on,
            Said::Second => {}
            Said::Deaf => {
                let mac = "No sound comes from the microphone. Allow wisp in System Settings, Privacy, Microphone";
                self.say(if cfg!(target_os = "macos") { mac } else { "No sound comes from the microphone" }.to_owned());
            }
            Said::Bad(why) => {
                self.hang_up();
                self.say(why);
            }
        }
    }

    fn call_says(&mut self, d: Down) {
        let Some(c) = self.call.as_mut() else { return };
        match d {
            Down::Loading { progress } => c.coming = Some(progress),
            Down::Ready { .. } => {
                c.coming = None;
                c.since.get_or_insert_with(Instant::now);
            }
            Down::State { state } => {
                c.coming = None;
                c.state = state;
            }
            Down::Words { text, sent } => {
                // new words of yours: what it said to the ones before goes
                if !text.trim().is_empty() || sent {
                    c.yours = (text, !sent);
                }
                if sent {
                    c.said.clear();
                }
            }
            // said again on a new line, as the one before broke in the middle of it: already on screen
            Down::Say { n, .. } if c.said.iter().any(|x| x.0 == n) => {}
            Down::Say { n, text } => {
                // news of a helper comes to nobody's words: it takes the place of what was said and heard
                if c.said.last().is_some_and(|x| x.0 <= c.heard) && c.state != State::Speaking {
                    c.said.clear();
                }
                c.said.push((n, text));
            }
            Down::Helpers { helpers } => {
                c.helpers = helpers;
                // the first job of a call from New task is the task
                if c.key.is_empty()
                    && c.member.is_empty()
                    && let Some(h) = c.helpers.first()
                {
                    c.key.clone_from(&h.id);
                }
            }
            Down::Ended { why } => {
                if let Some(c) = self.call.take() {
                    self.after_call(&c);
                }
                self.say(why);
            }
            // the line's own business
            Down::Audio { .. } | Down::Pause | Down::Resume | Down::Hush => {}
        }
    }
}

/// What the threads of a call share.
struct Line {
    n: u64,
    link: Link,
    /// where the call is, once it's known
    url: OnceLock<String>,
    ready: OnceLock<()>,
    stop: Arc<AtomicU8>,
    speaker: Speaker,
    /// the last sentence played: a new line is told, as word of it may have been lost with the old one
    played: AtomicU32,
}

impl Line {
    fn tell(&self, s: Said) {
        self.link.tell(News::Call(self.n, Box::new(s)));
    }

    fn over(&self) -> bool {
        self.stop.load(Relaxed) == OVER
    }

    /// One event of the stream. True when it was the last.
    fn takes(&self, d: Down) -> bool {
        match &d {
            Down::Ready { rate } => {
                self.speaker.rate(*rate);
                let _ = self.ready.set(());
            }
            // it ended as the line was opened again: heard, and word of it is on its way
            Down::Audio { n, .. } if *n <= self.played.load(Relaxed) => return false,
            Down::Audio { n, pcm, last } => {
                self.speaker.say(*n, samples(pcm), *last);
                return false;
            }
            Down::Pause => self.speaker.hold(true),
            Down::Resume => self.speaker.hold(false),
            Down::Hush => self.speaker.hush(),
            _ => {}
        }
        let end = matches!(d, Down::Ended { .. });
        if end {
            self.stop.store(OVER, Relaxed);
        }
        if !matches!(d, Down::Pause | Down::Resume | Down::Hush) {
            self.tell(Said::Down(d));
        }
        end
    }
}

/// Base64 of signed 16-bit little endian, as samples.
fn samples(b64: &str) -> Vec<f32> {
    let bytes = crate::pins::from_base64(b64).unwrap_or_default();
    bytes.as_chunks::<2>().0.iter().map(|x| f32::from(i16::from_le_bytes(*x)) / 32_768.0).collect()
}

/// Reads what the call says, and asks again when the line is lost; `lost` is for how long it has been, in ms.
fn listen(line: Arc<Line>, lost: u64) {
    let Some(mut url) = line.url.get().cloned() else { return };
    let played = line.played.load(Relaxed);
    if played > 0 {
        url = format!("{url}?played={played}");
    }
    let (mut parser, mut over, mut began) = (SseParser::new(), false, false);
    net::stream(Ask::get(url).with("accept", "text/event-stream"), net::Stop::default(), move |p| {
        if over || line.over() {
            return false;
        }
        match p {
            Piece::Began(200..300) => {
                began = true;
                if lost > 0 {
                    // what was in line was for the line that's gone: the wisp forgot it too
                    line.speaker.hush();
                    line.tell(Said::Lost(false));
                }
            }
            Piece::Began(at) => {
                over = true;
                line.tell(Said::Bad(if at == 404 { "The call is over" } else { "The call didn't start" }.to_owned()));
            }
            Piece::Bytes(b) => {
                for e in parser.push(b) {
                    if let Ok(d) = serde_json::from_str::<Down>(&e.data)
                        && line.takes(d)
                    {
                        over = true;
                        break;
                    }
                }
            }
            Piece::Ended => {
                over = true;
                let lost = if began { 0 } else { lost };
                if lost >= LOST {
                    line.tell(Said::Bad("The call was lost".to_owned()));
                } else {
                    line.tell(Said::Lost(true));
                    let wait = (lost / 2).clamp(300, 3_000);
                    let l = line.clone();
                    net::later(wait, move || listen(l, lost + wait));
                }
            }
        }
        !over
    });
}

/// What goes up, one after another: sound that waits for its turn goes together.
#[derive(Clone, Default)]
struct Posts(Arc<Mutex<Waits>>);

#[derive(Default)]
struct Waits {
    line: VecDeque<Up>,
    busy: bool,
    /// how often word of a sentence was lost in a row
    lost: u8,
}

enum Up {
    Sound(Vec<u8>),
    Played(u32),
}

impl Posts {
    fn at(&self) -> std::sync::MutexGuard<'_, Waits> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, url: &str, up: Up) {
        {
            let mut w = self.at();
            match (w.line.back_mut(), up) {
                (Some(Up::Sound(had)), Up::Sound(more)) if had.len() + more.len() <= MOST * 2 => had.extend(more),
                (_, up) => w.line.push_back(up),
            }
            // a line that's lost for long: the oldest sound isn't worth hearing any more
            if w.line.len() > 40 {
                w.line.pop_front();
            }
        }
        self.next(url.to_owned());
    }

    fn next(&self, url: String) {
        let up = {
            let mut w = self.at();
            if w.busy {
                return;
            }
            let Some(up) = w.line.pop_front() else { return };
            w.busy = true;
            up
        };
        let said = if let Up::Played(n) = up { Some(n) } else { None };
        let a = match up {
            Up::Sound(b) => Ask::post(format!("{url}/audio"), "application/octet-stream", b),
            Up::Played(n) => Ask::post(format!("{url}/played/{n}"), "application/json", b"{}".to_vec()),
        };
        let me = self.clone();
        net::ask(a.within(5), move |got| {
            // word of the last sentence, lost, would leave the call at "Speaking": told again
            let lost = {
                let mut w = me.at();
                w.lost = if got.is_none() { w.lost.saturating_add(1) } else { 0 };
                (1..20).contains(&w.lost)
            };
            if let (true, Some(n)) = (lost, said) {
                me.at().line.push_front(Up::Played(n));
                net::later(500, move || {
                    me.at().busy = false;
                    me.next(url);
                });
                return;
            }
            me.at().busy = false;
            me.next(url);
        });
    }
}

/// What goes on for as long as the call does: the microphone's sound up, word of what was heard, the line that moves.
struct Runs {
    line: Arc<Line>,
    mic: Receiver<Vec<i16>>,
    at: Receiver<At>,
    wave: Arc<Wave>,
    posts: Posts,
    wait: Vec<i16>,
    loud: f32,
    /// since when the microphone has given nothing but silence; None once it gave something
    quiet: Option<Instant>,
    /// when it gave anything
    last: Instant,
    told: u64,
    began: Instant,
}

fn ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

impl Runs {
    /// One beat. False once the call is over.
    fn turn(&mut self) -> bool {
        if self.line.over() {
            return false;
        }
        let muted = self.wave.muted.load(Relaxed) == 1;
        let mut heard = 0.0_f32;
        while let Ok(x) = self.mic.try_recv() {
            self.last = Instant::now();
            heard = heard.max(crate::mic::loud(&x));
            if x.iter().any(|v| *v != 0) {
                self.quiet = None;
            }
            if !muted {
                self.wait.extend(x);
            }
        }
        if self.quiet.is_some_and(|q| ms(q) > DEAF) && ms(self.last) < 1_000 {
            self.quiet = None;
            self.line.tell(Said::Deaf);
        }
        self.loud = if muted { 0.0 } else { heard.max(self.loud * 0.85) };
        while let Ok(at) = self.at.try_recv() {
            match at {
                At::Began(n) => self.line.tell(Said::Began(n)),
                At::Played(n) => {
                    self.line.played.store(n, Relaxed);
                    if let Some(url) = self.line.url.get() {
                        self.posts.push(url, Up::Played(n));
                    }
                }
            }
        }
        match self.line.url.get().filter(|_| self.line.ready.get().is_some()) {
            Some(url) if self.wait.len() >= PART => {
                for part in self.wait.chunks(MOST) {
                    self.posts.push(url, Up::Sound(part.iter().flat_map(|x| x.to_le_bytes()).collect()));
                }
                self.wait.clear();
            }
            Some(_) => {}
            // nobody listens yet: what's said before isn't on the call
            None => self.wait.clear(),
        }
        self.wave.draw(self.loud, self.line.speaker.loud(), self.began.elapsed().as_secs_f32());
        let secs = ms(self.began) / 1_000;
        if secs != self.told {
            self.told = secs;
            self.line.tell(Said::Second);
        }
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run(mut self, hears: &std::sync::mpsc::Sender<Vec<i16>>) {
        let open = |r: &Self| crate::duplex::open(hears.clone(), r.line.speaker.clone());
        let mut held = match open(&self) {
            Ok(h) => Some(h),
            Err(e) => return self.line.tell(Said::Bad(e)),
        };
        self.last = Instant::now();
        while self.turn() {
            if ms(self.last) > GONE {
                // the one before goes first: two can't have the device
                drop(held.take());
                held = open(&self).ok();
                self.last = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(BEAT));
        }
        drop(held);
    }

    #[cfg(target_arch = "wasm32")]
    fn run(mut self, held: crate::mic::Open) {
        if self.turn() {
            net::later(BEAT, move || self.run(held));
        }
    }
}

/// The line that moves with whoever speaks: drawn by itself, without the page being made again.
#[derive(Default)]
pub struct Wave {
    pub shape: LiveShape,
    muted: AtomicU8,
    /// nobody speaks, you, the agent
    worn: Mutex<Option<[Color; 3]>>,
    /// which way it leans, 0 quiet to 1, and whose voice it last was
    now: Mutex<(f32, bool)>,
}

impl std::fmt::Debug for Wave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wave")
    }
}

/// What the line is drawn in; it stretches to the room it has.
pub const WAVE: [f32; 2] = [240.0, 40.0];

impl Wave {
    fn mute(&self, on: bool) {
        self.muted.store(u8::from(on), Relaxed);
    }

    /// The colours of the look that's worn.
    pub fn wear(&self, c: [Color; 3]) {
        *self.worn.lock().unwrap_or_else(PoisonError::into_inner) = Some(c);
    }

    fn draw(&self, yours: f32, its: f32, t: f32) {
        // a room is never quite silent: it stays still for that
        let over = |x: f32| ((x - 0.12) / 0.6).clamp(0.0, 1.0);
        // a made voice is evener than yours, and shows as much
        let (yours, its) = (over(yours), over(its * 1.6));
        let (level, agent) = {
            let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
            if its > 0.02 {
                now.1 = true;
            } else if yours > 0.02 {
                now.1 = false;
            }
            let to = its.max(yours);
            now.0 += (to - now.0) * if to > now.0 { 0.5 } else { 0.08 };
            if now.0 < 0.01 {
                now.0 = 0.0;
            }
            *now
        };
        let Some([still, you, it]) = *self.worn.lock().unwrap_or_else(PoisonError::into_inner) else { return };
        let c = if level == 0.0 {
            still
        } else if agent {
            it
        } else {
            you
        };
        let points = points(level, t);
        self.shape.update(|s| s.view_box(WAVE[0], WAVE[1]).stroke(points, 1.5, c));
    }
}

/// The line itself at a loudness: still at its ends, so it meets nothing halfway.
fn points(level: f32, t: f32) -> Vec<[f32; 2]> {
    let mid = WAVE[1] / 2.0;
    if level <= 0.0 {
        return vec![[1.0, mid], [WAVE[0] - 1.0, mid]];
    }
    (0..=96_u8)
        .map(|i| {
            let x = f32::from(i) / 96.0;
            let y = (x * 21.0 - t * 7.0).sin() * 0.5 + (x * 37.0 + t * 9.0).sin() * 0.3 + (x * 9.0 - t * 4.0).sin() * 0.2;
            [1.0 + x * (WAVE[0] - 2.0), mid + y * (x * std::f32::consts::PI).sin() * level * (mid - 2.0)]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A member's page calls them, never a task of that id; the crew's own page calls from New task, where it's seen.
    #[test]
    fn each_box_calls_the_one_it_writes_to() {
        let mut a = App::with(Link::offline());
        a.page = Page::Member("ada".to_owned());
        assert_eq!(a.whom(), ("ada".to_owned(), String::new(), json!({ "member": "ada" })));
        a.page = Page::Task("t".to_owned());
        assert_eq!(a.whom(), (String::new(), "t".to_owned(), json!({ "task": "t" })));
        a.page = Page::Crew;
        let (member, key, args) = a.whom();
        assert!(member.is_empty() && key.is_empty() && args.get("agent").is_some() && args.get("task").is_none());
        assert_eq!(a.page, Page::New);
    }
}
