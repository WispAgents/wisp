//! Listening on the Pad (ADR-0299): the microphone, and for a meeting what this computer plays, each cut where nobody
//! speaks. Every piece is a dictation of its own (ADR-0220), so what was said is on the wisp while the call goes on, and
//! who said it is known by the side it came in on.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use wisp_pad_api::{self as api, Hears, Said, Who};

use crate::link::{For, Link, News, Then};
use crate::state::{App, Page};
use crate::sys::Instant;
use crate::voice::{BARS, Heard};

/// How often an ear looks at what it heard, in ms.
const BEAT: u64 = 40;
/// Sound is looked at in parts this long: 40 ms.
const PART: usize = 640;
/// How much of what came before a word begins goes with it.
const LEAD: usize = 8_000;
/// Nobody speaks for this long: what was said is a piece.
const QUIET: i64 = 1_200;
/// A piece this long ends at the first breath, and one that long ends there.
const LONG: i64 = 20_000;
const LONGEST: i64 = 55_000;
/// How often what was said goes to the wisp.
const SEND: Duration = Duration::from_secs(5);
/// How long the last words may take once it's over.
const LAST: Duration = Duration::from_secs(90);
/// How often a piece the voice couldn't take is given to it.
const TRIES: u32 = 5;
/// Not one sound for this long, in ms: the system gives an app that isn't allowed silence. On a call nobody may speak
/// for a while.
const DEAF: i64 = 8_000;
const DEAF_CALL: i64 = 60_000;

const GOES: u8 = 0;
const STOPS: u8 = 1;
const DROPPED: u8 = 2;

type Sound = Arc<Mutex<Vec<i16>>>;

/// What an ear says.
#[derive(Debug)]
pub enum Says {
    Loud(f32),
    /// someone began to speak: the dictation's number, when, and its sound
    Began(u64, i64, Sound),
    /// and ended, then
    Over(u64, i64),
    Bad(String),
    /// it was given silence, and nothing else, since it began
    Deaf,
    /// it heard the last of it
    Done,
}

/// What the app tells the ears.
#[derive(Debug, Default)]
struct Told {
    way: AtomicU8,
    paused: AtomicBool,
    /// someone looks at the wave
    seen: AtomicBool,
}

/// A piece that's being read.
#[derive(Debug)]
struct Piece {
    n: u64,
    who: Who,
    at: i64,
    to: Option<i64>,
    sound: Sound,
    words: String,
    tries: u32,
    /// the voice couldn't take it: when it's given again
    again: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// the voice is coming: how much of its download is here
    Coming(f32),
    On,
    Paused,
    Ending,
}

/// A note that listens now.
pub struct Listen {
    run: u64,
    /// its line
    pub id: String,
    pub project: String,
    pub hears: Hears,
    pub phase: Phase,
    pub loud: VecDeque<f32>,
    /// the last words, and whose
    pub last: Option<(Who, String)>,
    pub bad: String,
    /// the app the call is in, when it was offered for one
    pub call: Option<String>,
    link: Link,
    told: Arc<Told>,
    ears: usize,
    pieces: Vec<Piece>,
    /// read and not sent yet
    pending: Vec<Said>,
    /// on its way
    out: bool,
    sent: Instant,
    /// when it was stopped, and whether the wisp was told
    over: Option<Instant>,
    closing: bool,
    since: Instant,
    before: Duration,
    /// the wisp couldn't be reached: when it's tried again
    wait: Option<Instant>,
}

impl Drop for Listen {
    fn drop(&mut self) {
        let _ = self.told.way.compare_exchange(GOES, DROPPED, Relaxed, Relaxed);
    }
}

impl Listen {
    /// How long it has listened.
    #[must_use]
    pub fn ms(&self) -> i64 {
        let now = if matches!(self.phase, Phase::On | Phase::Coming(_)) { self.since.elapsed() } else { Duration::ZERO };
        i64::try_from((self.before + now).as_millis()).unwrap_or(i64::MAX)
    }

    fn rests(&mut self) {
        self.before = Duration::from_millis(u64::try_from(self.ms()).unwrap_or(0));
    }

    /// One that hears nobody.
    #[doc(hidden)]
    #[must_use]
    pub fn test(id: &str, project: &str, hears: Hears) -> Self {
        Self::new(1, id.to_owned(), project.to_owned(), hears, Link::offline())
    }

    fn new(run: u64, id: String, project: String, hears: Hears, link: Link) -> Self {
        Self {
            run,
            id,
            project,
            hears,
            phase: Phase::On,
            loud: VecDeque::new(),
            last: None,
            bad: String::new(),
            call: None,
            link,
            told: Arc::default(),
            ears: 0,
            pieces: Vec::new(),
            pending: Vec::new(),
            out: false,
            sent: Instant::now(),
            over: None,
            closing: false,
            since: Instant::now(),
            before: Duration::ZERO,
            wait: None,
        }
    }
}

/// Where someone begins and stops speaking, by how loud it is against how loud the room is.
#[derive(Debug)]
struct Cut {
    floor: f32,
    loud: i64,
    quiet: i64,
    /// how long the piece is
    open: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Begins,
    Ends,
}

impl Default for Cut {
    fn default() -> Self {
        Self { floor: 0.2, loud: 0, quiet: 0, open: None }
    }
}

impl Cut {
    /// The next [`PART`], this loud.
    fn part(&mut self, loud: f32) -> Option<Edge> {
        const MS: i64 = 40;
        // down at once, up over half a minute: a fan becomes the room, a voice has gaps
        self.floor = if loud < self.floor { loud } else { self.floor + (loud - self.floor) * 0.001 };
        let speaks = loud > (self.floor * 1.5 + 0.03).max(0.1);
        (self.loud, self.quiet) = if speaks { (self.loud + MS, 0) } else { (0, self.quiet + MS) };
        let Some(open) = &mut self.open else {
            if self.loud < 2 * MS {
                return None;
            }
            self.open = Some(0);
            return Some(Edge::Begins);
        };
        *open += MS;
        let ends = self.quiet >= QUIET || *open >= LONG && self.quiet >= 320 || *open >= LONGEST;
        ends.then(|| {
            (self.open, self.loud) = (None, 0);
            Edge::Ends
        })
    }
}

/// One side of it: hears, and cuts.
struct Ear {
    run: u64,
    who: Who,
    link: Link,
    cwd: String,
    told: Arc<Told>,
    rx: Receiver<Vec<i16>>,
    wait: Vec<i16>,
    lead: VecDeque<i16>,
    cut: Cut,
    piece: Option<(u64, Sender<Vec<i16>>, Sound)>,
    /// how long it has listened, and how much of that was looked at, in ms
    ms: i64,
    fed: i64,
    looked: Instant,
    shown: Vec<i16>,
    /// how long it was silent since it began; none once there was a sound
    silent: Option<i64>,
}

impl Ear {
    fn new(l: &Listen, who: Who, rx: Receiver<Vec<i16>>) -> Self {
        Self {
            run: l.run,
            who,
            link: l.link.clone(),
            cwd: l.project.clone(),
            told: l.told.clone(),
            rx,
            wait: Vec::new(),
            lead: VecDeque::new(),
            cut: Cut::default(),
            piece: None,
            ms: 0,
            fed: 0,
            looked: Instant::now(),
            shown: Vec::new(),
            silent: Some(0),
        }
    }

    fn say(&self, says: Says) {
        self.link.tell(News::Ear(self.run, self.who, says));
    }

    fn end(&mut self) {
        if let Some((n, ..)) = self.piece.take() {
            self.say(Says::Over(n, self.fed));
        }
        self.cut.open = None;
    }

    fn part(&mut self, x: Vec<i16>) {
        self.fed += 40;
        let edge = self.cut.part(crate::mic::loud(&x));
        if edge == Some(Edge::Begins) {
            let (tx, rx) = channel();
            let lead: Vec<i16> = self.lead.drain(..).collect();
            let at = (self.fed - 40 - i64::try_from(lead.len() / 16).unwrap_or(0)).max(0);
            let _ = tx.send(lead.clone());
            let sound = Arc::new(Mutex::new(lead));
            let n = crate::voice::hears(&self.link, &self.cwd, rx);
            self.say(Says::Began(n, at, sound.clone()));
            self.piece = Some((n, tx, sound));
        }
        if let Some((_, tx, sound)) = &self.piece {
            sound.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(&x);
            let _ = tx.send(x);
        } else {
            self.lead.extend(x);
            let over = self.lead.len().saturating_sub(LEAD);
            self.lead.drain(..over);
        }
        if edge == Some(Edge::Ends) {
            self.end();
        }
    }

    /// What came since the last time. False: it's over.
    fn beat(&mut self) -> bool {
        let gone = i64::try_from(self.looked.elapsed().as_millis()).unwrap_or(0);
        let way = self.told.way.load(Relaxed);
        let came: Vec<i16> = self.rx.try_iter().flatten().collect();
        // whole milliseconds only: the rest is of the next time
        self.looked += Duration::from_millis(u64::try_from(gone).unwrap_or(0));
        if self.told.paused.load(Relaxed) && way == GOES {
            self.end();
            self.wait.clear();
            self.lead.clear();
            self.fed = self.ms;
            return true;
        }
        self.ms += gone;
        if self.told.seen.load(Relaxed) {
            self.shown.extend_from_slice(&came);
        }
        self.silent = self.silent.filter(|_| came.iter().all(|x| *x == 0)).map(|x| x + gone);
        if self.silent.is_some_and(|x| x > if self.who == Who::Them { DEAF_CALL } else { DEAF }) {
            self.silent = None;
            self.say(Says::Deaf);
        }
        self.wait.extend(came);
        // a computer that plays nothing gives nothing: that's silence too
        let missing = self.ms - self.fed - i64::try_from(self.wait.len() / 16).unwrap_or(0);
        if self.wait.len() < PART && missing > 400 {
            self.wait.resize(self.wait.len() + usize::try_from(missing - 200).unwrap_or(0) * 16, 0);
        }
        let whole = self.wait.len() / PART * PART;
        let parts: Vec<i16> = self.wait.drain(..whole).collect();
        for x in parts.chunks(PART) {
            self.part(x.to_vec());
        }
        if self.shown.len() >= 1_600 {
            let loud = crate::mic::loud(&self.shown);
            self.shown.clear();
            self.say(Says::Loud(loud));
        }
        match way {
            GOES => true,
            STOPS => {
                self.end();
                self.say(Says::Done);
                false
            }
            _ => false,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn on(mut self, tx: &Sender<Vec<i16>>) {
        let call = self.who == Who::Them;
        #[cfg(not(phone))]
        let open = || if call { crate::mic::open_call(tx.clone()) } else { crate::mic::open(tx.clone()) };
        #[cfg(phone)]
        let open = || crate::mic::open(tx.clone());
        let (mut mic, mut from, mut beats) = (None, None, 0_u32);
        loop {
            let paused = self.told.paused.load(Relaxed);
            // every two seconds: another device may be the usual one, or one may be there now
            let look = beats % 50 == 0;
            beats += 1;
            if paused {
                (mic, beats) = (None, 0);
            } else if look {
                let now = crate::mic::which(call);
                if mic.is_none() || now != from {
                    drop(mic.take());
                    from = now;
                    match open() {
                        Ok(m) => mic = Some(m),
                        Err(e) => self.say(Says::Bad(e)),
                    }
                }
            }
            if !self.beat() {
                return;
            }
            std::thread::sleep(Duration::from_millis(BEAT));
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn on(mut self, mic: crate::mic::Open) {
        if self.beat() {
            crate::net::later(BEAT, move || self.on(mic));
        }
    }
}

/// The ears of a note, begun.
fn ears(l: &mut Listen) {
    let sides: &[Who] = if l.hears == Hears::Meeting { &[Who::You, Who::Them] } else { &[Who::You] };
    for who in sides {
        let (tx, rx) = channel();
        let ear = Ear::new(l, *who, rx);
        l.ears += 1;
        #[cfg(not(target_arch = "wasm32"))]
        crate::net::apart(move || ear.on(&tx));
        #[cfg(target_arch = "wasm32")]
        crate::mic::open(tx, move |mic| match mic {
            Ok(mic) => ear.on(mic),
            Err(e) => {
                ear.say(Says::Bad(e));
                ear.say(Says::Done);
            }
        });
    }
}

impl App {
    #[must_use]
    pub fn listen_on(&self) -> bool {
        self.pad_on() && self.conf(api::SETTING_LISTEN) == &Value::Bool(true)
    }

    /// Whether this app can hear a call: a phone's system and a page give no app another one's sound.
    #[must_use]
    pub const fn listens_to_calls() -> bool {
        cfg!(not(any(phone, target_arch = "wasm32")))
    }

    /// The note that listens, where the project's lines are shown.
    #[must_use]
    pub fn listen_here(&self) -> Option<&Listen> {
        self.listen.as_ref().filter(|x| x.project == self.pad_project())
    }

    pub fn listen_start(&mut self, hears: Hears, call: Option<String>) {
        if self.listen.is_some() {
            return self.say("A note listens already".to_owned());
        }
        let run = u64::try_from(crate::state::now_ms()).unwrap_or(0);
        let mut l = Listen::new(run, crate::pad::fresh(), self.pad_project(), hears, self.link.clone());
        // a meeting begun by hand ends with its call too
        l.call = call.or_else(|| self.oncall.app.filter(|_| hears == Hears::Meeting).map(str::to_owned));
        let args = json!({ "id": l.id, "project": l.project, "hears": hears });
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            if let Err(e) = r
                && a.listen.take_if(|l| l.run == run).is_some()
            {
                a.say(e);
            }
        });
        self.link.cmd("pad.listen", args, For::Then(came));
        ears(&mut l);
        self.listen = Some(l);
        self.link.wake_in(SEND.as_secs());
    }

    pub fn listen_pause(&mut self) {
        let Some(l) = self.listen.as_mut() else { return };
        match l.phase {
            Phase::Paused => (l.phase, l.since) = (Phase::On, Instant::now()),
            Phase::Ending => return,
            _ => {
                l.rests();
                l.phase = Phase::Paused;
                l.loud.clear();
            }
        }
        l.told.paused.store(l.phase == Phase::Paused, Relaxed);
    }

    /// That's all: the last words are read, then an agent reads the whole.
    pub fn listen_stop(&mut self) {
        let Some(l) = self.listen.as_mut().filter(|l| l.phase != Phase::Ending) else { return };
        l.rests();
        (l.phase, l.over) = (Phase::Ending, Some(Instant::now()));
        l.told.way.store(STOPS, Relaxed);
        self.link.wake_in(LAST.as_secs());
        self.listen_due();
    }

    /// Nothing of it is kept.
    pub fn listen_cancel(&mut self) {
        let Some(l) = self.listen.take() else { return };
        self.link.cmd("pad.put", json!({ "remove": [l.id] }), For::Quiet);
    }

    pub fn listen_says(&mut self, run: u64, who: Who, says: Says) {
        let Some(l) = self.listen.as_mut().filter(|l| l.run == run) else { return };
        match says {
            Says::Loud(x) => {
                // both sides are one wave: the louder of the two
                if who == Who::You || l.ears < 2 {
                    l.loud.push_back(x);
                } else if let Some(last) = l.loud.back_mut() {
                    *last = last.max(x);
                }
                if l.loud.len() > BARS {
                    l.loud.pop_front();
                }
            }
            Says::Began(n, at, sound) => {
                l.pieces.push(Piece { n, who, at, to: None, sound, words: String::new(), tries: 0, again: None });
            }
            Says::Over(n, to) => {
                if let Some(p) = l.pieces.iter_mut().find(|p| p.n == n) {
                    p.to = Some(to);
                }
                self.listen_due();
            }
            Says::Bad(e) => l.bad = e,
            // other systems give no silence in its place
            Says::Deaf if cfg!(target_os = "macos") => {
                let (what, place) = match who {
                    Who::Them => ("the call", "Screen & System Audio Recording"),
                    Who::You => ("the microphone", "Microphone"),
                };
                l.bad = format!("No sound comes from {what}. Allow wisp in System Settings, Privacy & Security, {place}");
            }
            Says::Deaf => {}
            Says::Done => {
                l.ears = l.ears.saturating_sub(1);
                self.listen_due();
            }
        }
    }

    /// What the voice says of one of the note's pieces. Given back: it's of something else.
    pub fn listen_heard(&mut self, n: u64, h: Heard) -> Option<Heard> {
        let Some((l, i)) = self.listen.as_mut().and_then(|l| {
            let i = l.pieces.iter().position(|p| p.n == n)?;
            Some((l, i))
        }) else {
            return Some(h);
        };
        let p = &mut l.pieces[i];
        match h {
            Heard::Getting(x) => {
                if matches!(l.phase, Phase::On | Phase::Coming(_)) {
                    l.phase = Phase::Coming(x);
                }
            }
            Heard::Ready => {
                if matches!(l.phase, Phase::Coming(_)) {
                    l.phase = Phase::On;
                }
            }
            Heard::Words(w, _) => {
                if !w.trim().is_empty() {
                    l.last = Some((p.who, w.trim().to_owned()));
                }
                p.words = w;
            }
            Heard::Last(w) => {
                let p = l.pieces.remove(i);
                l.bad.clear();
                l.read(p, &w);
                self.listen_due();
            }
            Heard::Bad(why) => {
                p.tries += 1;
                if p.tries >= TRIES {
                    // what it did get of it is better than nothing
                    let p = l.pieces.remove(i);
                    let w = p.words.clone();
                    l.read(p, &w);
                } else {
                    p.again = Some(Instant::now() + Duration::from_secs(u64::from(p.tries) * 2));
                    self.link.wake_in(u64::from(p.tries) * 2 + 1);
                }
                l.bad = why;
                self.listen_due();
            }
            Heard::Loud(_) | Heard::Note(_) => {}
        }
        None
    }

    /// What's to do for it now: a piece given again, words sent, the end.
    pub fn listen_due(&mut self) {
        let seen = self.page == Page::Pad && self.listen_here().is_some();
        let Some(l) = self.listen.as_mut() else { return };
        l.told.seen.store(seen, Relaxed);
        let now = Instant::now();
        for p in l.pieces.iter_mut().filter(|p| p.to.is_some() && p.again.is_some_and(|t| now >= t)) {
            let (tx, rx) = channel();
            let _ = tx.send(p.sound.lock().unwrap_or_else(PoisonError::into_inner).clone());
            (p.n, p.again) = (crate::voice::hears(&l.link, &l.project, rx), None);
        }
        if l.ms() >= api::LISTEN_MAX_MS && l.phase != Phase::Ending {
            return self.listen_stop();
        }
        // nobody waits longer than this for the last words
        if l.over.is_some_and(|t| now >= t + LAST) {
            l.ears = 0;
            for p in std::mem::take(&mut l.pieces) {
                let w = p.words.clone();
                l.read(p, &w);
            }
        }
        if l.out || l.closing || l.wait.is_some_and(|t| now < t) {
            return;
        }
        l.wait = None;
        let ended = l.over.is_some() && l.ears == 0 && l.pieces.is_empty();
        if ended && l.pending.is_empty() {
            return self.listen_close();
        }
        if ended || now >= l.sent + SEND {
            self.listen_send();
        }
    }

    fn listen_send(&mut self) {
        let ms = self.listen.as_ref().map_or(0, Listen::ms);
        let Some(l) = self.listen.as_mut() else { return };
        let most = l.pending.len().min(api::HEAR_MAX);
        let said: Vec<Said> = l.pending.drain(..most).collect();
        (l.out, l.sent) = (true, Instant::now());
        let (run, args) = (l.run, json!({ "id": l.id, "said": said, "ms": ms }));
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let Some(l) = a.listen.as_mut().filter(|l| l.run == run) else { return };
            l.out = false;
            match r {
                Ok(_) => a.listen_due(),
                // it's kept, and goes when the wisp is back
                Err(e) if e == crate::link::GONE => {
                    l.pending.splice(0..0, said);
                    l.wait = Some(Instant::now() + SEND);
                }
                // deleted from somewhere else
                Err(e) => {
                    a.listen = None;
                    a.say(e);
                }
            }
        });
        l.link.cmd("pad.hear", args, For::Then(came));
        self.link.wake_ms(u64::try_from(SEND.as_millis()).unwrap_or(5_000) + 20);
    }

    fn listen_close(&mut self) {
        let pick = self.pad_pick();
        let Some(l) = self.listen.as_mut() else { return };
        l.closing = true;
        let run = l.run;
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            if let Err(e) = &r
                && e == crate::link::GONE
                && let Some(l) = a.listen.as_mut().filter(|l| l.run == run)
            {
                (l.closing, l.wait) = (false, Some(Instant::now() + SEND));
                return a.link.wake_in(SEND.as_secs());
            }
            let Some(l) = a.listen.take_if(|l| l.run == run) else { return };
            match r {
                Ok(v) if v.get("ok") == Some(&Value::Bool(true)) => {}
                Ok(_) if l.bad.is_empty() => a.say("Didn't hear anything, so there's no note".to_owned()),
                Ok(_) => a.say(l.bad.clone()),
                Err(e) => a.say(e),
            }
        });
        l.link.cmd("pad.heard", json!({ "id": l.id, "pick": pick }), For::Then(came));
    }
}

impl Listen {
    fn read(&mut self, p: Piece, words: &str) {
        let text = if words.trim().is_empty() { p.words.trim() } else { words.trim() };
        if text.is_empty() {
            return;
        }
        self.last = Some((p.who, text.to_owned()));
        let to = p.to.unwrap_or_else(|| self.ms()).max(p.at);
        self.pending.push(Said { at: p.at, to, who: p.who, text: text.to_owned() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a side's cuts are for a loudness a part.
    fn cuts(loud: impl IntoIterator<Item = f32>) -> Vec<(usize, Edge)> {
        let mut c = Cut::default();
        loud.into_iter().enumerate().filter_map(|(i, x)| Some((i, c.part(x)?))).collect()
    }

    fn tone(parts: usize, loud: f32) -> Vec<f32> {
        // a voice has gaps
        (0..parts).map(|i| if i % 8 == 7 { 0.05 } else { loud }).collect()
    }

    #[test]
    fn a_side_is_cut_where_nobody_speaks() {
        let all: Vec<f32> = [vec![0.05; 50], tone(50, 0.5), vec![0.05; 60], tone(20, 0.5), vec![0.05; 60]].concat();
        let c = cuts(all);
        assert_eq!(c.iter().map(|x| x.1).collect::<Vec<_>>(), [Edge::Begins, Edge::Ends, Edge::Begins, Edge::Ends]);
        assert!((50..53).contains(&c[0].0) && (125..132).contains(&c[1].0), "{c:?}");
        assert!(cuts(vec![0.0; 3_000]).is_empty() && cuts(vec![0.09; 3_000]).is_empty(), "a quiet room begins nothing");
        // one knock isn't a word
        assert!(cuts([vec![0.05; 20], vec![0.8], vec![0.05; 60]].concat()).is_empty());
    }

    #[test]
    fn a_long_speech_is_cut_at_a_breath_and_a_loud_room_never_holds_one_open() {
        let c = cuts([tone(600, 0.5), vec![0.05; 10], tone(100, 0.5)].concat());
        assert_eq!((c[1].1, c[2].1), (Edge::Ends, Edge::Begins));
        assert!((600..612).contains(&c[1].0), "{c:?}");
        let c = cuts(vec![0.5; 4_000]);
        assert!(c.windows(2).all(|w| w[1].0 - w[0].0 <= 1_400), "{c:?}");
    }

    fn app(hears: Hears) -> App {
        let mut a = App::with(Link::offline());
        a.pad.project = Some("/p".to_owned());
        let mut l = Listen::test("n", "/p", hears);
        l.ears = if hears == Hears::Meeting { 2 } else { 1 };
        a.listen = Some(l);
        a
    }

    fn began(a: &mut App, n: u64, who: Who, at: i64) {
        a.listen_says(1, who, Says::Began(n, at, Sound::default()));
    }

    #[test]
    fn what_each_side_said_is_kept_with_its_time() {
        let mut a = app(Hears::Meeting);
        began(&mut a, 7, Who::Them, 1_000);
        began(&mut a, 8, Who::You, 2_000);
        assert!(a.listen_heard(9, Heard::Ready).is_some(), "a dictation in a box is that box's");
        a.listen_heard(7, Heard::Words("it fa".to_owned(), 0));
        a.listen_says(1, Who::Them, Says::Over(7, 4_000));
        a.listen_heard(7, Heard::Last("It fails".to_owned()));
        // heard to its end, and no more words came: what was there is
        a.listen_heard(8, Heard::Words("I'll look".to_owned(), 0));
        a.listen_heard(8, Heard::Last(String::new()));
        let l = a.listen.as_ref().unwrap();
        let said: Vec<_> = l.pending.iter().map(|s| (s.at, s.who, s.text.as_str())).collect();
        assert_eq!(said, [(1_000, Who::Them, "It fails"), (2_000, Who::You, "I'll look")]);
        assert_eq!(l.pending[0].to, 4_000);
    }

    #[test]
    fn a_piece_the_voice_lost_is_given_again_and_not_for_ever() {
        let mut a = app(Hears::Voice);
        began(&mut a, 7, Who::You, 0);
        a.listen_heard(7, Heard::Words("half of".to_owned(), 0));
        a.listen_heard(7, Heard::Bad("gone".to_owned()));
        assert_eq!(a.listen.as_ref().unwrap().bad, "gone");
        a.listen.as_mut().unwrap().pieces[0].again = Some(Instant::now());
        a.listen_due();
        assert_eq!(a.listen.as_ref().unwrap().pieces[0].n, 7, "not before all of it was heard");
        a.listen_says(1, Who::You, Says::Over(7, 900));
        let n = a.listen.as_ref().unwrap().pieces[0].n;
        assert_ne!(n, 7);
        let l = a.listen.as_mut().unwrap();
        l.pieces[0].tries = TRIES - 1;
        a.listen_heard(n, Heard::Bad("gone".to_owned()));
        let l = a.listen.as_ref().unwrap();
        assert!(l.pieces.is_empty());
        assert_eq!(l.pending[0].text, "half of");
    }

    #[test]
    fn it_ends_once_the_last_words_are_there() {
        let mut a = app(Hears::Voice);
        began(&mut a, 7, Who::You, 0);
        a.listen_stop();
        assert_eq!(a.listen.as_ref().unwrap().phase, Phase::Ending);
        a.listen_says(1, Who::You, Says::Over(7, 900));
        a.listen_says(1, Who::You, Says::Done);
        assert!(!a.listen.as_ref().unwrap().out && !a.listen.as_ref().unwrap().closing);
        a.listen_heard(7, Heard::Last("Fix it".to_owned()));
        assert!(a.listen.as_ref().is_none_or(|l| l.out), "they go to the wisp first");
    }

    #[test]
    fn a_pause_isnt_counted() {
        let mut a = app(Hears::Voice);
        a.listen.as_mut().unwrap().before = Duration::from_secs(5);
        a.listen_pause();
        let at = a.listen.as_ref().unwrap().ms();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(a.listen.as_ref().unwrap().ms(), at);
        a.listen_pause();
        assert_eq!(a.listen.as_ref().unwrap().phase, Phase::On);
    }
}
