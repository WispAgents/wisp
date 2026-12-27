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
use wisp_call_api::{Down, Given, Helper, HelperState, State};
use wisp_sync::sse::SseParser;
use wisp_view::model::s;
use wisp_view::sections::{Project, project_of_row};

use crate::link::{Bytes, For, Link, News, Then};
use crate::net::{self, Ask, Piece};
use crate::speaker::{At, Speaker};
use crate::state::{App, Page};
use crate::sys::Instant;

/// How often what's heard goes on and the line is drawn, in ms.
const BEAT: u64 = 20;
/// What one request of sound holds: 100 ms, and never more than the wisp takes.
const PART: usize = 1_600;
const MOST: usize = 30_000;
/// What's said while the call is still being picked up, kept until the wisp listens: its last 10 s.
const EARLY: usize = 160_000;
/// How long a lost line is asked for again: the wisp ends a call nobody is on after 20 s.
const LOST: u64 = 18_000;
/// No sound at all for this long: the system gives an app that isn't allowed silence.
const DEAF: u64 = 4_000;
/// A device that went (headphones pulled out) says nothing at all: it's opened again after this.
#[cfg(not(target_arch = "wasm32"))]
const GONE: u64 = 2_000;

/// What the place of a page on a call starts with, among those of answers.
pub const ON_CALL: &str = "call:";

/// The voice falls silent within this once a call is on hold (`speaker::FADE`, and what the device holds).
const FADED: u64 = 60;

const GOES: u8 = 0;
const OVER: u8 = 1;
/// on hold: the line stays, the microphone and the speaker are another call's
const AWAY: u8 = 2;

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
    /// a browser didn't give the microphone back: it stays on hold
    #[cfg(target_arch = "wasm32")]
    NoMic(String),
    /// it's over, and why when that's worth saying
    Bad(String),
}

/// Where the window of a call is, kept for the next one: from the page's right edge and its top, and how large. No height
/// is as low as it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub right: f32,
    pub top: f32,
    pub w: f32,
    pub h: Option<f32>,
}

impl Default for Place {
    fn default() -> Self {
        Self { right: 0.0, top: 0.0, w: 296.0, h: None }
    }
}

impl Place {
    pub const LOW: f32 = 90.0;
    pub const THIN: f32 = 264.0;

    /// What a hand on it makes of `was`: its whole, or the sides it holds. The other sides stay where they are.
    #[must_use]
    pub fn pulled(was: Self, held: [i8; 2], [dx, dy]: [f32; 2]) -> Self {
        let mut p = was;
        match held[0] {
            -1 => p.w = (was.w - dx).max(Self::THIN),
            1 => {
                p.w = (was.w + dx).max(Self::THIN);
                p.right = was.right - (p.w - was.w);
            }
            _ if held[1] == 0 => p.right = was.right - dx,
            _ => {}
        }
        if held[1] == 1 {
            let h = was.h.unwrap_or(Self::LOW) + dy;
            // low enough, it's the small one again
            p.h = (h > Self::LOW + 24.0).then_some(h);
        } else if held == [0, 0] {
            p.top = was.top + dy;
        }
        p
    }

    /// Inside a window of `w` by `h`, whatever was dragged past its edge or left there by a larger one. `end`: where the
    /// page ends.
    #[must_use]
    pub fn within(self, end: f32, over: f32, [w, h]: [f32; 2]) -> Self {
        let wide = self.w.min(w - 16.0);
        let left = (end - self.right - wide).clamp(8.0, (w - wide - 8.0).max(8.0));
        let tall = self.h.map(|x| x.min(h - over - 8.0));
        let top = self.top.clamp(0.0, (h - over - tall.unwrap_or(Self::LOW) - 8.0).max(0.0));
        Self { right: end - left - wide, top, w: wide, h: tall }
    }
}

/// A file on its way onto the call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coming {
    pub n: u64,
    pub name: String,
    /// its upload, once it's up
    id: String,
    /// the call was given it
    told: bool,
}

/// One going on.
#[allow(clippy::struct_excessive_bools)] // each says a thing of its own
pub struct Call {
    pub n: u64,
    /// its line on the wisp, once it answered: a secret, never shown or logged
    id: String,
    /// the task whose conversation it is in: the one you called from, else its own once that's in the list
    pub key: String,
    /// the task its agent runs as, once it answered
    pub task: String,
    /// where you called from
    at: Page,
    /// the crew member who was called; else empty
    pub member: String,
    pub(crate) link: Link,
    /// what its agent speaks with, once it answered
    pub voice: String,
    /// what comes before it's on: how much of the voice's download is here
    pub coming: Option<f64>,
    pub state: State,
    pub muted: bool,
    /// you're on another: it hears and says nothing until you're back, and its helpers go on
    pub held: bool,
    pub lost: bool,
    /// it fills the page
    pub full: bool,
    /// the list of who is at work for it is open
    pub jobs: bool,
    pub since: Option<Instant>,
    /// your words, and whether you're still saying them
    pub yours: (String, bool),
    /// the sentences it says to them, by number, and the last one heard
    said: Vec<(u32, String)>,
    heard: u32,
    pub helpers: Vec<Helper>,
    /// what the agent put on the screen, and whether you had it before you
    pub screen: Vec<Value>,
    /// what you put on the call, and what's on its way there
    pub files: Vec<Given>,
    pub adding: Vec<Coming>,
    /// what became of a file let go over its small window, and when: there's no more room there
    pub put: Option<(String, i64)>,
    pub seen: bool,
    /// which screen this is, of all the call had: a page or a choice on it is that one's
    pub nth: u64,
    /// its page opens by itself once: put away, it stays so
    opens: bool,
    /// the choice you pressed
    pub picked: Option<String>,
    pub wave: Arc<Wave>,
    speaker: Speaker,
    stop: Arc<AtomicU8>,
    /// where the microphone goes, for when it's asked for again
    #[cfg(target_arch = "wasm32")]
    hears: std::sync::mpsc::Sender<Vec<i16>>,
}

impl Call {
    fn is_at(&self, page: &Page) -> bool {
        match page {
            Page::Task(id) if !self.key.is_empty() => *id == self.key,
            page => self.key.is_empty() && *page == self.at,
        }
    }

    /// On hold, or taken up again: at once here, then on its wisp.
    fn wait(&mut self, on: bool) {
        self.held = on;
        if on {
            (self.full, self.jobs, self.yours.1) = (false, false, false);
        }
        let (was, now) = if on { (GOES, AWAY) } else { (AWAY, GOES) };
        // one that's over stays over
        let _ = self.stop.compare_exchange(was, now, Relaxed, Relaxed);
        self.speaker.hold(on);
        self.tell_wait();
    }

    fn tell_wait(&self) {
        // not answered yet: told as it does
        if self.id.is_empty() {
            return;
        }
        let (n, on) = (self.n, self.held);
        let then = Then::new(move |a: &mut App, r: Result<Value, String>| {
            let Some(c) = a.call_of(n) else { return };
            if c.held != on {
                // two of these may land in either order: the last word is what you did last
                c.tell_wait();
            } else if r.is_err() {
                // a wisp from before calls could be on hold: it hears nothing at least
                c.link.cmd("call.mute", json!({ "line": c.id, "on": on || c.muted }), For::Then(Then::new(|_: &mut App, _| ())));
            }
        });
        self.link.cmd("call.hold", json!({ "line": self.id, "on": on }), For::Then(then));
    }

    /// The wisp it's on, its line there, and the crew member whose voice it is; else empty.
    #[must_use]
    pub fn keeps_voice(&self) -> (Link, String, String) {
        (self.link.clone(), self.id.clone(), self.member.clone())
    }

    /// What it said to your last words, as far as it's heard.
    #[must_use]
    pub fn says(&self) -> String {
        let all: Vec<&str> = self.said.iter().filter(|x| x.0 <= self.heard).map(|x| x.1.as_str()).collect();
        // a long answer moves on: what's said now is in sight, not where it began
        all[all.len().saturating_sub(3)..].join(" ")
    }

    /// The sentence that's heard now, or was last.
    #[must_use]
    pub fn saying(&self) -> Option<&str> {
        self.said.iter().rev().find(|x| x.0 <= self.heard).map(|x| x.1.as_str())
    }

    /// Where it stands, in a word or two.
    #[must_use]
    pub fn stands(&self) -> String {
        match (&self.coming, self.state) {
            _ if self.lost => "Reconnecting".to_owned(),
            _ if self.held && self.needs().is_none() => "On hold".to_owned(),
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

    /// The one you're on and those on hold.
    pub fn calls_on(&self) -> impl Iterator<Item = &Call> {
        self.call.iter().chain(&self.on_hold)
    }

    /// The same in the order they began: each keeps its place as you go from one to another.
    #[must_use]
    pub fn calls_in_turn(&self) -> Vec<&Call> {
        let mut all: Vec<&Call> = self.calls_on().collect();
        all.sort_by_key(|c| c.n);
        all
    }

    fn call_of(&mut self, n: u64) -> Option<&mut Call> {
        self.call.iter_mut().chain(&mut self.on_hold).find(|c| c.n == n)
    }

    /// The call this page is about, on hold or not.
    #[must_use]
    pub fn on_call(&self) -> Option<&Call> {
        self.calls_on().find(|c| c.is_at(&self.page))
    }

    /// The one you're on is what this page is about.
    #[must_use]
    pub fn at_call(&self) -> bool {
        self.call.as_ref().is_some_and(|c| c.is_at(&self.page))
    }

    /// The call you're on is before you: its page, or its tab beside whom to call.
    #[must_use]
    pub fn sees_call(&self) -> bool {
        self.page == Page::Calls || self.at_call()
    }

    /// You're in Calls: on a call's own page, or picking whom to call.
    #[must_use]
    pub fn in_calls(&self) -> bool {
        self.page == Page::Calls || self.on_call().is_some_and(|c| c.full)
    }

    /// You're picking whom to call.
    #[must_use]
    pub fn picks_call(&self) -> bool {
        self.page == Page::Calls && self.on_call().is_none_or(|c| !c.full)
    }

    /// Calls in the sidebar: the call you're on, else whom to call. One on hold is yours to take up.
    pub fn open_calls(&mut self) {
        match self.call.as_ref().filter(|c| !c.held).map(|c| c.n) {
            Some(n) => self.switch_call(n),
            None => self.go(Page::Calls),
        }
    }

    /// Whom to call next, while the one you're on goes on.
    pub fn new_call(&mut self) {
        // one that has no task yet is on this very page
        if self.page == Page::Calls {
            self.fold_call();
        }
        self.go(Page::Calls);
    }

    /// A task by its row: its conversation, when its call has the page.
    pub fn read_task(&mut self, id: &str) {
        if self.page == Page::Task(id.to_owned()) && self.at_call() {
            self.fold_call();
        }
        self.go(Page::Task(id.to_owned()));
    }

    /// What Calls calls in a project: the one you picked there, else New task's, else the first that's signed in.
    #[must_use]
    pub fn calls_agent(&self) -> Option<&crate::state::Agent> {
        let of = |id: &str| self.agents.iter().find(|a| a.id == id && !a.out);
        of(&self.call_agent).or_else(|| of(&self.pick.agent)).or_else(|| self.agents.iter().find(|a| !a.out))
    }

    /// Where an agent can be called, the one worked in last first: how many are at work there, and when it was.
    #[must_use]
    pub fn call_projects(&self) -> Vec<(&Project, usize, i64)> {
        let list = &self.projects().list;
        let mut all: Vec<_> = list.iter().filter(|p| !p.path.is_empty()).map(|p| (p, 0, 0)).collect();
        for t in self.tasks.rows.values() {
            let Some(p) = project_of_row(t, list) else { continue };
            if let Some(x) = all.iter_mut().find(|x| std::ptr::eq(x.0, p)) {
                x.1 += usize::from(s(t, "state") == "running");
                x.2 = x.2.max(wisp_view::model::updated(t));
            }
        }
        all.sort_by_key(|x| std::cmp::Reverse(x.2));
        all
    }

    /// Calls a crew member from Calls, or goes to the call you have with them.
    pub fn call_member(&mut self, id: &str) {
        let on = self.calls_on().find(|c| c.member == id).map(|c| c.n);
        match on {
            Some(n) => self.switch_call(n),
            None => self.ring_to(id.to_owned(), String::new(), json!({ "member": id })),
        }
    }

    /// Calls an agent of its own in a project.
    pub fn call_in(&mut self, path: &str) {
        let agent = self.calls_agent().map_or("", |a| a.id.as_str());
        let args = json!({ "agent": agent, "cwd": path });
        self.ring_to(String::new(), String::new(), args);
    }

    /// A call is in this task's conversation, or this is its agent.
    #[must_use]
    pub fn calling(&self, id: &str) -> bool {
        self.call_with(id).is_some()
    }

    #[must_use]
    pub fn call_with(&self, id: &str) -> Option<&Call> {
        self.calls_on().find(|c| c.key == id || c.task == id)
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
        (String::new(), key, self.picked_call())
    }

    /// An agent of its own, as New task has it picked.
    fn picked_call(&self) -> Value {
        let mut a = json!({ "agent": self.pick.agent });
        if let Some(p) = self.projects().list.iter().find(|p| p.id == self.pick.project).filter(|p| !p.path.is_empty()) {
            a["cwd"] = json!(p.path);
        }
        a
    }

    /// Calls it from another app (ADR-0297), with files that are up already: your page of the app stays, and Calls has it.
    pub(crate) fn ring_from_afar(&mut self, files: &[Value]) {
        let args = self.picked_call();
        self.ring_to(String::new(), String::new(), args);
        let Some(c) = self.call.as_mut() else { return };
        c.at = Page::Calls;
        for f in files {
            self.files_made += 1;
            c.adding.push(Coming { n: self.files_made, name: s(f, "name").to_owned(), id: s(f, "id").to_owned(), told: false });
        }
    }

    /// Calls the agent of the task on screen, the crew member whose page it is, or from New task an agent of its own.
    pub fn ring(&mut self) {
        if self.on_call().is_some() {
            return self.unfold_call();
        }
        let (member, key, args) = self.whom();
        self.ring_to(member, key, args);
    }

    fn ring_to(&mut self, member: String, key: String, args: Value) {
        // one microphone: the call you were on waits
        self.set_call_aside();
        // one microphone: what was being dictated stays as it is
        self.voice = None;
        self.hush_voice();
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
            at: self.page.clone(),
            member,
            key,
            task: String::new(),
            link: link.clone(),
            voice: String::new(),
            coming: Some(0.0),
            state: State::Listening,
            muted: false,
            held: false,
            lost: false,
            full: true,
            jobs: false,
            since: None,
            yours: (String::new(), false),
            said: Vec::new(),
            heard: 0,
            helpers: Vec::new(),
            screen: Vec::new(),
            files: Vec::new(),
            adding: Vec::new(),
            put: None,
            seen: true,
            nth: 0,
            opens: false,
            picked: None,
            wave: wave.clone(),
            speaker: speaker.clone(),
            stop: stop.clone(),
            #[cfg(target_arch = "wasm32")]
            hears: hears.clone(),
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
            left: None,
        };
        // the microphone at once, in the press itself: a browser gives sound to nothing else, and the system may ask
        #[cfg(not(target_arch = "wasm32"))]
        net::apart(move || runs.run(&hears));
        #[cfg(target_arch = "wasm32")]
        crate::mic::talk(hears, speaker, move |held| match held {
            Ok(held) => runs.run(Some(held)),
            Err(e) => runs.line.tell(Said::Bad(e)),
        });
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| a.answered_call(n, &line, r));
        link.cmd("call.start", args, For::Then(then));
    }

    fn answered_call(&mut self, n: u64, line: &Arc<Line>, r: Result<Value, String>) {
        let ours = self.call_of(n);
        match (ours, r) {
            (Some(c), Ok(v)) => {
                s(&v, "line").clone_into(&mut c.id);
                s(&v, "id").clone_into(&mut c.task);
                s(&v, "voice").clone_into(&mut c.voice);
                let _ = line.url.set(line.link.address(&format!("/api/call/{}", c.id)));
                listen(line.clone(), 0);
                if c.held {
                    c.tell_wait();
                }
                self.give_due(n);
            }
            (Some(_), Err(e)) => {
                self.never_rang(n, &e);
                self.take_call(n);
                self.say(e);
            }
            // hung up before it answered
            (None, Ok(v)) => line.link.cmd("call.end", json!({ "line": s(&v, "line") }), For::Then(Then::new(|_: &mut Self, _| ()))),
            (None, Err(_)) => {}
        }
    }

    /// The one you're on. What was on hold stays so until you take it up: the microphone never opens by itself.
    pub fn hang_up(&mut self) {
        if let Some(n) = self.call.as_ref().map(|c| c.n) {
            self.hang_up_on(n);
        }
    }

    /// Takes a call out. With none left that you're on, one on hold takes its place on screen, one that waits for you first.
    fn take_call(&mut self, n: u64) -> Option<Call> {
        if let Some(i) = self.on_hold.iter().position(|c| c.n == n) {
            return Some(self.on_hold.remove(i));
        }
        let c = self.call.take_if(|c| c.n == n)?;
        self.call_page_ends();
        let next = self.on_hold.iter().position(|c| c.needs().is_some()).or(self.on_hold.len().checked_sub(1));
        self.call = next.map(|i| self.on_hold.remove(i));
        self.keep_put_away(n);
        self.hold_call_key();
        Some(c)
    }

    /// The one you're on waits, with its line and its helpers, and none takes its place: you're on no call until you take
    /// one up.
    pub fn hold_call(&mut self) {
        let Some(c) = self.call.as_mut() else { return };
        if !c.held {
            c.wait(true);
        }
        // its page is there again once you are
        c.opens = true;
        self.call_page_ends();
    }

    /// The same, and it makes room for another.
    fn set_call_aside(&mut self) {
        self.hold_call();
        self.on_hold.extend(self.call.take());
    }

    /// Takes up a call that's on hold, wherever you are; the one you were on waits.
    pub fn pick_call(&mut self, n: u64) {
        if self.call.as_ref().is_some_and(|c| c.n == n && !c.held) {
            return;
        }
        if let Some(i) = self.on_hold.iter().position(|c| c.n == n) {
            let c = self.on_hold.remove(i);
            let was = self.call.as_ref().map(|c| c.n);
            self.set_call_aside();
            self.call = Some(c);
            if let Some(was) = was {
                self.keep_put_away(was);
            }
        }
        let Some(c) = self.call.as_mut().filter(|c| c.n == n) else { return };
        self.voice = None;
        self.sampling = None;
        c.wait(false);
        #[cfg(target_arch = "wasm32")]
        c.hear_again();
    }

    /// The same, and shows it whole.
    pub fn switch_call(&mut self, n: u64) {
        self.pick_call(n);
        if let Some(c) = self.call.as_mut().filter(|c| c.n == n) {
            c.full = true;
            self.back_to_call();
        }
    }

    /// The one on hold that's a press away where there's no room for all: one that waits for you, else the next as they began.
    #[must_use]
    pub fn next_call(&self) -> Option<&Call> {
        let at = self.call.as_ref().map_or(0, |c| c.n);
        self.on_hold.iter().min_by_key(|c| (c.needs().is_none(), c.n < at, c.n))
    }

    pub fn hang_up_on(&mut self, n: u64) {
        let Some(c) = self.take_call(n) else { return };
        if !c.id.is_empty() {
            c.link.cmd("call.end", json!({ "line": c.id }), For::Then(Then::new(|_: &mut Self, _| ())));
        }
        self.after_call(&c);
    }

    /// Back where the call is, as you left it.
    pub fn back_to_call(&mut self) {
        let Some(c) = self.call.as_mut() else { return };
        // its page went as you left
        c.opens = true;
        let to = if c.key.is_empty() { c.at.clone() } else { Page::Task(c.key.clone()) };
        self.ask = None;
        self.focus = None;
        self.go(to);
    }

    /// You stay in its conversation; one that was never picked up has none.
    fn after_call(&mut self, c: &Call) {
        if c.since.is_none() && self.page == Page::Task(c.task.clone()) {
            self.go(c.at.clone());
        }
        self.arrange();
    }

    /// A call that isn't about a task is one of its own: once that's in the list you're on it, unless you went elsewhere.
    /// True when it just came to be.
    pub(crate) fn call_home(&mut self) -> bool {
        // behind another app, what it puts there isn't before you yet
        let (afloat, mut came, mut to) = (self.call_afloat(), false, None);
        for c in self.call.iter_mut().chain(&mut self.on_hold) {
            let shows = c.is_at(&self.page);
            c.seen |= shows && !afloat;
            if !c.key.is_empty() || c.task.is_empty() || !self.tasks.rows.contains_key(&c.task) {
                continue;
            }
            c.key.clone_from(&c.task);
            came = true;
            // you're on another by now, or picking one
            if shows && (c.full || self.page != Page::Calls) {
                to = Some(Page::Task(c.key.clone()));
            }
        }
        if let Some(to) = to {
            self.go(to);
        }
        came
    }

    /// Where a voice tried on the call is heard, once the call is on.
    #[must_use]
    pub fn call_speaks(&self) -> Option<(Link, Speaker)> {
        // on hold it plays nothing
        self.call.as_ref().filter(|c| !c.held).map(|c| (c.link.clone(), c.speaker.clone()))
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

    /// The conversation it's in, with the call on a line over the box.
    pub fn fold_call(&mut self) {
        if let Some(c) = self.call.as_mut() {
            c.full = false;
            // back on it, its page is there again
            c.opens = true;
        }
        self.call_page_ends();
    }

    pub fn unfold_call(&mut self) {
        if let Some(n) = self.on_call().or(self.call.as_ref()).map(|c| c.n) {
            self.switch_call(n);
        }
    }

    /// Picks a way to go that its agent put on the screen, as if you had said it.
    pub fn pick_on_call(&mut self, option: &str) {
        let Some(c) = self.call.as_mut().filter(|c| c.picked.is_none() && !c.id.is_empty()) else { return };
        c.picked = Some(option.to_owned());
        let (n, nth) = (c.n, c.nth);
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let Err(e) = r else { return };
            if let Some(c) = a.call_of(n).filter(|c| c.nth == nth) {
                c.picked = None;
            }
            a.say(e);
        });
        c.link.cmd("call.pick", json!({ "line": c.id, "option": option }), For::Then(then));
    }

    /// True once for each screen: its page may open by itself now.
    pub(crate) fn call_opens(&mut self) -> bool {
        self.call.as_mut().is_some_and(|c| std::mem::take(&mut c.opens))
    }

    /// The page that's live on the call goes: nobody is there to see it.
    fn call_page_ends(&mut self) {
        if self.covers.live.as_ref().is_some_and(|x| x.at.starts_with(ON_CALL)) {
            self.covers.end();
        }
    }

    /// The page is the call's, whole: what's dropped, pasted or picked goes on it, not in the box behind it.
    #[must_use]
    pub fn takes_files(&self) -> bool {
        self.on_call().is_some_and(|c| c.full)
    }

    /// Puts a file on the call, where its agent and the helpers read it: the wisp the call is on.
    pub fn put_on_call(&mut self, name: String, from: Bytes) {
        self.files_made += 1;
        let n = self.files_made;
        let Some(c) = self.call.as_mut() else { return };
        let (of, link, ty) = (c.n, c.link.clone(), crate::compose::mime(&name).to_owned());
        c.adding.push(Coming { n, name: name.clone(), id: String::new(), told: false });
        let up = move |a: &mut Self, r: Result<Value, String>| a.gone_up(of, n, r);
        link.upload(name, ty, from, For::Then(Then::new(up)));
    }

    pub fn give_picked(&mut self, l: Vec<rune::FileHandle>) {
        // over the page of another task nothing shows them: said instead
        if (!self.takes_files() || self.call_afloat()) && self.call.is_some() {
            let what = if let [one] = &l[..] { one.name().to_owned() } else { format!("{} files", l.len()) };
            let put = Some((format!("{what} on the call"), crate::state::now_ms()));
            self.call.iter_mut().for_each(|c| c.put.clone_from(&put));
            if !self.call_afloat() {
                self.say(format!("{what} on the call"));
            }
        }
        for f in l {
            self.put_on_call(f.name().to_owned(), Bytes::Picked(f));
        }
    }

    fn gone_up(&mut self, of: u64, n: u64, r: Result<Value, String>) {
        let Some(c) = self.call_of(of) else { return };
        match r {
            Ok(v) => {
                if let Some(f) = c.adding.iter_mut().find(|f| f.n == n) {
                    s(&v, "id").clone_into(&mut f.id);
                }
                self.give_due(of);
            }
            Err(e) => {
                c.adding.retain(|f| f.n != n);
                c.put = Some((e.clone(), crate::state::now_ms()));
                self.say(e);
            }
        }
    }

    /// Gives the call what's up. One dropped before the call answered waits for its line.
    fn give_due(&mut self, n: u64) {
        let Some(c) = self.call_of(n).filter(|c| !c.id.is_empty()) else { return };
        let mut ids = Vec::new();
        for f in c.adding.iter_mut().filter(|f| !f.told && !f.id.is_empty()) {
            f.told = true;
            ids.push(f.id.clone());
        }
        if ids.is_empty() {
            return;
        }
        let (of, gone) = (c.n, ids.clone());
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let (Err(e), Some(c)) = (r, a.call_of(of)) else { return };
            c.adding.retain(|f| !gone.contains(&f.id));
            a.say(e);
        });
        c.link.cmd("call.give", json!({ "line": c.id, "files": ids }), For::Then(then));
    }

    /// Opens the list of who is at work for the call, or shuts it.
    pub fn list_jobs(&mut self) {
        if let Some(c) = self.call.as_mut() {
            c.jobs = !c.jobs;
        }
    }

    /// Goes to a job's task; the one the call is in is under it.
    pub fn open_job(&mut self, id: &str) {
        if self.call.as_ref().is_some_and(|c| c.key == id) { self.fold_call() } else { self.go(Page::Task(id.to_owned())) }
    }

    /// Answers what a helper asks, on the page of the call.
    pub fn answer_helper(&mut self, id: &str, text: &str) {
        let asks = |c: &&mut Call| c.helpers.iter().any(|h| h.id == id && h.ask.is_some());
        let Some(c) = self.call.iter_mut().chain(&mut self.on_hold).find(asks) else { return };
        let Some(h) = c.helpers.iter_mut().find(|h| h.id == id) else { return };
        let Some(q) = h.ask.take() else { return };
        // at work again, until it says otherwise
        h.state = HelperState::Working;
        let (n, of, ask) = (c.n, id.to_owned(), q.id.clone());
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let Err(e) = r else { return };
            if let Some(h) = a.call_of(n).and_then(|c| c.helpers.iter_mut().find(|h| h.id == of)) {
                (h.state, h.ask) = (HelperState::Needs, Some(q));
            }
            a.say(e);
        });
        c.link.cmd("runtime.answer", json!({ "id": id, "text": text, "askId": ask }), For::Then(then));
    }

    pub fn called(&mut self, n: u64, said: Said) {
        let Some(c) = self.call_of(n) else { return };
        match said {
            Said::Down(d) => self.call_says(n, d),
            Said::Began(i) => {
                c.heard = c.heard.max(i);
                let words = c.said.iter().find(|x| x.0 == i).map(|x| x.1.clone());
                let (task, on, full) = (c.task.clone(), c.screen.clone(), c.full);
                if words.is_some_and(|w| self.slid.heard(&task, &on, &w)) && full {
                    self.reveal = Some(crate::shown::LIT.to_owned());
                }
            }
            Said::Lost(on) => c.lost = on,
            Said::Second => {}
            Said::Deaf => {
                let mac = "No sound comes from the microphone. Allow wisp in System Settings, Privacy, Microphone";
                self.say(if cfg!(target_os = "macos") { mac } else { "No sound comes from the microphone" }.to_owned());
            }
            #[cfg(target_arch = "wasm32")]
            Said::NoMic(why) => {
                c.wait(true);
                self.say(why);
            }
            Said::Bad(why) => {
                let why = self.of_which(n, why);
                self.never_rang(n, &why);
                self.hang_up_on(n);
                self.say(why);
            }
        }
    }

    /// One that failed before it was on, with wisp behind the app you're in: said there too.
    fn never_rang(&mut self, n: u64, why: &str) {
        if self.call_afloat() && self.call.as_ref().is_some_and(|c| c.n == n && c.since.is_none()) {
            self.anywhere_notes("The call didn't start", why.to_owned(), crate::anywhere::How::Failed);
        }
    }

    /// Why a call ended, with its name when it isn't the one you're on.
    fn of_which(&self, n: u64, why: String) -> String {
        match self.on_hold.iter().find(|c| c.n == n) {
            Some(c) if !why.is_empty() => format!("{}: {why}", crate::ui::call::name(self, c)),
            _ => why,
        }
    }

    fn call_says(&mut self, n: u64, d: Down) {
        let Some(c) = self.call_of(n) else { return };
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
            Down::Helpers { helpers } => c.helpers = helpers,
            Down::Screen { blocks } => {
                // said again on a new line: you've seen it, or not, as before
                if c.screen != blocks {
                    (c.screen, c.seen, c.opens, c.picked) = (blocks, false, true, None);
                    c.nth += 1;
                    if self.call.as_ref().is_some_and(|c| c.n == n) {
                        self.call_page_ends();
                    }
                }
            }
            Down::Files { files } => {
                c.adding.retain(|x| !files.iter().any(|f| f.id == x.id));
                c.files = files;
            }
            Down::Ended { why } => {
                let why = self.of_which(n, why);
                if let Some(c) = self.take_call(n) {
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

    fn away(&self) -> bool {
        self.stop.load(Relaxed) == AWAY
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
pub(crate) fn samples(b64: &str) -> Vec<f32> {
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
    /// since when it's on hold
    left: Option<Instant>,
}

/// The microphone and the speaker are one call's at a time: the one left lets go of them before the next has them.
#[cfg(not(target_arch = "wasm32"))]
static DEVICE: Mutex<()> = Mutex::new(());

// The microphone a browser gave a call that was taken up again, on its way to it.
#[cfg(target_arch = "wasm32")]
thread_local! {
    static AGAIN: std::cell::RefCell<Vec<(u64, crate::mic::Open)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(target_arch = "wasm32")]
impl Call {
    /// In the press itself: a browser gives sound to nothing else.
    fn hear_again(&self) {
        let (n, stop, link) = (self.n, self.stop.clone(), self.link.clone());
        crate::mic::talk(self.hears.clone(), self.speaker.clone(), move |r| match r {
            Ok(o) if stop.load(Relaxed) == GOES => AGAIN.with_borrow_mut(|v| v.push((n, o))),
            Ok(_) => {}
            Err(e) => link.tell(News::Call(n, Box::new(Said::NoMic(e)))),
        });
    }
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
        let away = self.line.away();
        let muted = away || self.wave.muted.load(Relaxed) == 1;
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
            None if muted => self.wait.clear(),
            None => {
                let old = self.wait.len().saturating_sub(EARLY);
                self.wait.drain(..old);
            }
        }
        self.wave.draw(self.loud, self.line.speaker.loud(), self.began.elapsed().as_secs_f32());
        let secs = ms(self.began) / 1_000;
        if secs != self.told && !away {
            self.told = secs;
            self.line.tell(Said::Second);
        }
        true
    }

    /// On hold for long enough that the word being said has faded out: the device goes.
    fn gone(&mut self) -> bool {
        if !self.line.away() {
            self.left = None;
            return false;
        }
        ms(*self.left.get_or_insert_with(Instant::now)) > FADED
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run(mut self, hears: &std::sync::mpsc::Sender<Vec<i16>>) {
        let (mut held, mut tried, mut had) = (None, None, false);
        while self.turn() {
            if self.gone() {
                (held, tried) = (None, None);
            } else if held.is_some() && ms(self.last) > GONE {
                // the one before goes first: two can't have the device
                held = None;
            } else if held.is_none()
                && !self.line.away()
                && tried.is_none_or(|t| ms(t) > GONE)
                && let Some(only) = free()
            {
                match crate::duplex::open(hears.clone(), self.line.speaker.clone()) {
                    Ok(h) => held = Some((h, only)),
                    Err(e) if !had => return self.line.tell(Said::Bad(e)),
                    Err(_) => tried = Some(Instant::now()),
                }
                had = true;
                self.last = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(BEAT));
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn run(mut self, mut held: Option<crate::mic::Open>) {
        let n = self.line.n;
        let again = AGAIN.with_borrow_mut(|v| v.iter().position(|x| x.0 == n).map(|i| v.swap_remove(i).1));
        if !self.turn() {
            return;
        }
        if again.is_some() {
            held = again;
        }
        if self.gone() {
            held = None;
        }
        net::later(BEAT, move || self.run(held));
    }
}

/// The device, unless another call still has it.
#[cfg(not(target_arch = "wasm32"))]
fn free() -> Option<std::sync::MutexGuard<'static, ()>> {
    match DEVICE.try_lock() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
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

#[cfg(any(test, debug_assertions))]
impl App {
    /// Such calls, each in a task of its title, once its wisp said all this: `{ "title": …, "says": [Down, …] }`, or a list of
    /// them with an `id` each. You're on the last. `project` is its task's, and `loud` (0 to 1) moves its line as a voice would,
    /// for a picture (`design/mockups/site-calls/take.mjs`).
    pub fn pretend_says(&mut self, what: &str) {
        let v: Value = serde_json::from_str(what).unwrap_or_default();
        let all = if let Value::Array(all) = v { all } else { vec![v] };
        let id = |v: &Value| if s(v, "id").is_empty() { "c".to_owned() } else { s(v, "id").to_owned() };
        let row = |v: &Value| {
            let is = json!({ "id": id(v), "agent": "claude", "state": "running", "title": s(v, "title"), "project": s(v, "project"),
                "createdAt": 1, "updatedAt": 2 });
            wisp_protocol::Row { e: "session".to_owned(), id: id(v), v: is }
        };
        self.hear(vec![News::Snapshot("list".to_owned(), all.iter().map(row).collect())]);
        for v in &all {
            self.go(Page::Task(id(v)));
            let n = N.fetch_add(1, Relaxed);
            self.pretend_call(n, &id(v));
            for d in v.get("says").and_then(Value::as_array).into_iter().flatten() {
                let Ok(d) = serde_json::from_value::<Down>(d.clone()) else { continue };
                let began = if let Down::Say { n, .. } = &d { Some(*n) } else { None };
                self.called(n, Said::Down(d));
                if let Some(i) = began {
                    self.called(n, Said::Began(i));
                }
            }
            if let (Some(loud), Some(c)) = (v.get("loud").and_then(|x| serde_json::from_value::<f32>(x.clone()).ok()), &self.call) {
                let wave = c.wave.clone();
                std::thread::spawn(move || {
                    for i in 0..600_u16 {
                        wave.draw(0.0, loud, f32::from(i) / 60.0);
                        std::thread::sleep(std::time::Duration::from_millis(16));
                    }
                });
            }
        }
    }

    /// A call with no voice and no microphone, for a test and the app's own check (`bar::obey`): it's on, and says nothing.
    pub fn pretend_call(&mut self, n: u64, task: &str) {
        self.set_call_aside();
        let (tell, _) = channel();
        let (member, key, _) = self.whom();
        self.call = Some(Call {
            n,
            id: "line".to_owned(),
            at: self.page.clone(),
            member,
            key,
            task: task.to_owned(),
            link: self.link.clone(),
            voice: String::new(),
            coming: Some(0.0),
            state: State::Listening,
            muted: false,
            held: false,
            lost: false,
            full: true,
            jobs: false,
            since: None,
            yours: (String::new(), false),
            said: Vec::new(),
            heard: 0,
            helpers: Vec::new(),
            screen: Vec::new(),
            nth: 0,
            opens: false,
            picked: None,
            files: Vec::new(),
            adding: Vec::new(),
            put: None,
            seen: true,
            wave: Arc::new(Wave::default()),
            speaker: Speaker::new(tell),
            stop: Arc::new(AtomicU8::new(GOES)),
            #[cfg(target_arch = "wasm32")]
            hears: channel().0,
        });
    }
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

    fn calling(a: &mut App, task: &str) {
        a.pretend_call(1, task);
    }

    fn list(rows: Vec<Value>) -> News {
        let row = |v: Value| wisp_protocol::Row { e: "session".to_owned(), id: s(&v, "id").to_owned(), v };
        News::Snapshot("list".to_owned(), rows.into_iter().map(row).collect())
    }

    fn said(d: Down) -> News {
        News::Call(1, Box::new(Said::Down(d)))
    }

    fn listed(a: &App) -> bool {
        a.side.iter().any(|x| matches!(x, crate::state::Side::Task(id) if id == "c"))
    }

    /// From New task a call is a task of its own: in the list at once, and you're on it, large or as its conversation.
    #[test]
    fn a_call_from_new_task_is_a_task_you_land_on() {
        let mut a = App::with(Link::offline());
        let here = Page::Task("c".to_owned());
        a.go(Page::New);
        calling(&mut a, "c");
        a.hear(vec![said(Down::Loading { progress: 0.0 })]);
        assert!(a.page == Page::New && a.on_call().is_some(), "it fills the page before its task is there");
        let row =
            |state: &str, call: Value| json!({ "id": "c", "state": state, "title": "Call", "createdAt": 5, "updatedAt": 5, "call": call });
        a.hear(vec![list(vec![row("done", json!({}))])]);
        assert!(a.page == here && listed(&a), "on it, and in the list, though its agent is done answering");
        assert!(a.calling("c") && !a.calling("t"), "so it isn't one to bring back or to settle yet");
        a.hear(vec![said(Down::Ready { rate: 24_000 })]);
        a.fold_call();
        assert!(a.page == here && a.on_call().is_some_and(|c| !c.full), "its conversation, at once");
        a.go(Page::New);
        a.unfold_call();
        assert!(a.page == here && a.on_call().is_some_and(|c| c.full));
        a.hang_up();
        a.hear(vec![list(vec![row("review", json!({ "seconds": 9 }))])]);
        assert!(a.page == here && listed(&a), "it stays until you settle it");
        assert!(!a.calling("c"));
    }

    /// Never picked up: there's nothing to read, and you're back where you were.
    #[test]
    fn a_call_nobody_picked_up_leaves_you_where_you_were() {
        let mut a = App::with(Link::offline());
        a.go(Page::New);
        calling(&mut a, "c");
        a.hear(vec![list(vec![json!({ "id": "c", "state": "running", "title": "Call", "createdAt": 5, "call": {} })])]);
        assert_eq!(a.page, Page::Task("c".to_owned()));
        a.hang_up();
        assert_eq!(a.page, Page::New);
    }

    /// From a task the call is in that task: no line of its own, and what's put on the screen waits for you elsewhere.
    #[test]
    fn a_call_from_a_task_stays_in_it() {
        let mut a = App::with(Link::offline());
        let t = json!({ "id": "t", "state": "review", "title": "T", "createdAt": 1, "updatedAt": 1 });
        let c = json!({ "id": "c", "state": "running", "title": "Call", "createdAt": 5, "call": {}, "parentId": "t",
            "sideOf": { "id": "t", "title": "T" } });
        a.hear(vec![list(vec![t.clone()])]);
        a.go(Page::Task("t".to_owned()));
        calling(&mut a, "c");
        a.hear(vec![list(vec![t, c])]);
        assert!(a.page == Page::Task("t".to_owned()) && !listed(&a));
        assert!(a.talks.contains_key("c"), "what's said is read there as it goes");
        let seen = |a: &App| a.call.as_ref().is_some_and(|c| c.seen);
        let link = || vec![json!({ "type": "link", "url": "https://a.io", "title": "A" })];
        a.hear(vec![said(Down::Screen { blocks: link() })]);
        assert!(seen(&a));
        a.go(Page::New);
        a.hear(vec![said(Down::Screen { blocks: link() })]);
        assert!(seen(&a), "the same again, on a new line, is no news");
        a.hear(vec![said(Down::Screen { blocks: vec![json!({ "type": "task", "id": "t" })] })]);
        assert!(!seen(&a));
        a.unfold_call();
        a.hear(vec![said(Down::Loading { progress: 1.0 })]);
        assert!(seen(&a));
    }

    /// Two calls, `t`'s on hold and `u`'s that you're on, whole.
    fn two(a: &mut App) {
        let t = |id: &str| json!({ "id": id, "state": "review", "title": format!("Task {id}"), "createdAt": 1, "updatedAt": 1 });
        a.conf.insert("call.on".to_owned(), json!({ "value": true }));
        a.hear(vec![list(vec![t("t"), t("u"), t("v")])]);
        for (n, id) in [(1, "t"), (2, "u")] {
            a.go(Page::Task(id.to_owned()));
            a.pretend_call(n, id);
            a.hear(vec![News::Call(n, Box::new(Said::Down(Down::Ready { rate: 24_000 })))]);
        }
    }

    fn on(a: &App) -> (Option<(u64, bool)>, Vec<u64>) {
        (a.call.as_ref().map(|c| (c.n, c.held)), a.on_hold.iter().map(|c| c.n).collect())
    }

    /// Calls is the call you're on, else whom to call. + picks the next one while the first goes on, and only calling holds it.
    #[test]
    fn calls_goes_to_your_call_or_to_whom_to_call() {
        let mut a = App::with(Link::offline());
        a.open_calls();
        assert!(a.page == Page::Calls && a.picks_call() && a.call.is_none());
        a.call_member("ada");
        let ada = a.call.as_ref().map(|c| (c.n, c.member.clone(), c.full)).unwrap();
        assert!((ada.1.as_str(), ada.2) == ("ada", true) && !a.picks_call(), "at once, before its task is there");
        a.new_call();
        assert!(a.picks_call() && a.call.as_ref().is_some_and(|c| !c.held && !c.full), "it goes on");
        assert!(a.sees_call(), "its tab is there: no window of its own");
        a.call.as_mut().unwrap().task = "t".to_owned();
        let t = |id: &str| json!({ "id": id, "state": "running", "title": id, "createdAt": 1, "updatedAt": 2 });
        a.hear(vec![list(vec![t("t")])]);
        assert!(a.page == Page::Calls && a.picks_call(), "its task came, and you're still picking");
        a.call_member("ada");
        assert!(a.page == Page::Task("t".to_owned()) && a.on_hold.is_empty() && a.in_calls(), "no second call with her");
        a.new_call();
        a.call_in("/code/web");
        assert_eq!((a.on_hold.len(), a.on_hold[0].n), (1, ada.0));
        a.hold_call();
        a.go(Page::New);
        a.open_calls();
        assert!(a.picks_call() && a.calls_on().all(|c| c.held), "nothing opens the microphone by itself");
        a.switch_call(ada.0);
        assert_eq!(a.page, Page::Task("t".to_owned()));
        a.read_task("t");
        assert!(!a.in_calls() && a.at_call(), "its row is its conversation");
    }

    /// The agent you picked for calls, else New task's; never one nobody is signed in to.
    #[test]
    fn calls_have_an_agent_that_is_signed_in() {
        let mut a = App::with(Link::offline());
        let one = |id: &str, out: bool| crate::state::Agent { id: id.to_owned(), out, ..Default::default() };
        a.agents = vec![one("codex", true), one("claude", false), one("opencode", false)];
        let now = |a: &App| a.calls_agent().map(|x| x.id.clone()).unwrap();
        assert_eq!(now(&a), "claude");
        a.pick.agent = "opencode".to_owned();
        assert_eq!(now(&a), "opencode");
        a.call_agent = "claude".to_owned();
        assert_eq!(now(&a), "claude");
        a.call_agent = "codex".to_owned();
        assert_eq!(now(&a), "opencode");
    }

    /// Hold with no other call to go to: none has the microphone, all keep their lines, and any is taken up again.
    #[test]
    fn all_of_them_can_be_on_hold() {
        let mut a = App::with(Link::offline());
        two(&mut a);
        a.hold_call();
        a.hold_call();
        assert_eq!(on(&a), (Some((2, true)), vec![1]));
        assert!(a.calls_on().all(|c| c.stop.load(Relaxed) == AWAY && !c.full), "nobody hears you");
        a.go(Page::Task("v".to_owned()));
        a.ring();
        assert_eq!(on(&a).1, [1, 2], "a call elsewhere is one more");
        a.hang_up();
        a.pick_call(1);
        assert_eq!(on(&a), (Some((1, false)), vec![2]));
        a.hold_call();
        a.pick_call(1);
        assert_eq!(on(&a), (Some((1, false)), vec![2]), "and back again");
    }

    /// Calling elsewhere puts the one you're on on hold: its line stays, it lets go of the microphone, and you go back and
    /// forth. Hang up ends the one you're on, and the other waits for you to take it up.
    #[test]
    fn you_go_from_one_call_to_another_and_lose_none() {
        let mut a = App::with(Link::offline());
        two(&mut a);
        assert_eq!(on(&a), (Some((2, false)), vec![1]));
        let stop = |a: &App, n: u64| a.calls_on().find(|c| c.n == n).map(|c| c.stop.load(Relaxed));
        assert_eq!((stop(&a, 1), stop(&a, 2)), (Some(AWAY), Some(GOES)), "one has the microphone");
        assert!(a.calling("t") && a.calling("u"), "neither is one to settle");
        a.go(Page::Task("t".to_owned()));
        assert!(a.on_call().is_some_and(|c| c.n == 1 && !c.full) && !a.at_call(), "its conversation, and you're still on the other");
        a.ring();
        assert_eq!(on(&a), (Some((1, false)), vec![2]), "Call there takes it up, and makes no third");
        assert!(a.on_call().is_some_and(|c| c.full) && stop(&a, 2) == Some(AWAY));
        a.switch_call(2);
        assert!(a.page == Page::Task("u".to_owned()) && on(&a) == (Some((2, false)), vec![1]));
        a.go(Page::Task("v".to_owned()));
        a.pick_call(1);
        assert!(a.page == Page::Task("v".to_owned()) && on(&a) == (Some((1, false)), vec![2]), "from its window you stay where you are");
        a.hang_up();
        assert_eq!(on(&a), (Some((2, true)), vec![]), "the other is still on hold");
        assert_eq!(stop(&a, 2), Some(AWAY), "nothing opens the microphone by itself");
        a.pick_call(2);
        assert_eq!((on(&a), stop(&a, 2)), ((Some((2, false)), vec![]), Some(GOES)));
        a.hang_up();
        assert_eq!(on(&a), (None, vec![]));
    }

    /// What happens on a call that's on hold is its own, and one that ends there leaves the one you're on alone.
    #[test]
    fn a_call_on_hold_is_heard_of_and_ends_by_itself() {
        let mut a = App::with(Link::offline());
        two(&mut a);
        let ask = json!({ "type": "helpers", "helpers": [{ "id": "h", "name": "h", "state": "needs",
            "ask": { "id": "q", "question": "Which?", "options": ["a"] } }] });
        a.hear(vec![said(serde_json::from_value(ask).unwrap())]);
        assert_eq!(a.on_hold[0].stands(), "Needs your answer");
        assert!(a.call.as_ref().is_some_and(|c| c.helpers.is_empty()));
        a.answer_helper("h", "a");
        assert_eq!((a.on_hold[0].stands(), a.on_hold[0].working()), ("On hold".to_owned(), 1));
        a.hear(vec![said(Down::Ended { why: "The connection was lost".to_owned() })]);
        assert_eq!(on(&a), (Some((2, false)), vec![]));
    }

    /// Every call is a press away from the page of the one you're on, inside its edges, whatever the room.
    #[test]
    fn each_call_is_a_tab_and_fits() {
        for (size, scale) in
            [((1440.0, 900.0), 1.0), ((900.0, 700.0), 1.0), ((390.0, 844.0), 1.0), ((320.0, 640.0), 1.0), ((390.0, 844.0), 2.0)]
        {
            for many in [2, 3, 5] {
                let mut rt = rune::Runtime::new(App::with(Link::offline()), crate::ui::view, size, rune::Env::new(true, 2.0));
                rt.set_system_text_scale(scale);
                rt.update(move |a, _| {
                    two(a);
                    for n in 3..=many {
                        a.pretend_call(n, "v");
                    }
                    let helpers = json!({ "type": "helpers", "helpers": [{ "id": "h", "name": "h", "state": "working" }] });
                    a.called(many, Said::Down(serde_json::from_value(helpers).unwrap()));
                });
                for _ in 0..60 {
                    rt.frame(1.0 / 60.0);
                }
                let wide = size.0 / rt.state.drawn_at();
                let all = rt.elements();
                let seen: Vec<_> = all
                    .iter()
                    .filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("tab-") || k == "held-calls"))
                    .collect();
                let at = format!("{many} at {size:?} ×{scale}");
                let more = seen.iter().any(|e| e.key.as_deref() == Some("held-calls"));
                let tabs = u64::try_from(seen.len()).unwrap() - u64::from(more);
                assert!(tabs == many || more && tabs < many, "{at}: {seen:?}");
                let mut end = 0.0;
                for r in seen.iter().map(|e| e.rect).chain(
                    all.iter()
                        .filter(|e| matches!(e.key.as_deref(), Some("call-new" | "call-jobs" | "call-voice" | "fold-call")))
                        .map(|e| e.rect),
                ) {
                    assert!(r[0] >= end - 0.5 && r[2] >= 24.0 && r[0] + r[2] <= wide + 0.5, "{at}: {r:?} after {end}");
                    end = r[0] + r[2];
                }
            }
        }
    }

    /// What you drop goes on the call when its page is the one you see, once it's up and the call has answered; the box
    /// behind it gets nothing. Folded, the box is there again and gets it.
    #[test]
    fn a_file_dropped_on_a_call_goes_on_it() {
        let mut a = App::with(Link::offline());
        let t = json!({ "id": "t", "state": "review", "title": "T", "createdAt": 1, "updatedAt": 1 });
        a.hear(vec![list(vec![t])]);
        a.go(Page::Task("t".to_owned()));
        calling(&mut a, "c");
        let line = std::mem::take(&mut a.call.as_mut().unwrap().id);
        let here = || Bytes::Here(vec![1]);
        a.attach("shot.png".to_owned(), here());
        assert!(a.files.is_empty());
        let adding = |a: &App| a.call.as_ref().unwrap().adding.iter().map(|f| (f.name.clone(), f.told)).collect::<Vec<_>>();
        let n = a.call.as_ref().unwrap().adding[0].n;
        a.gone_up(1, n, Ok(json!({ "id": "up" })));
        assert_eq!(adding(&a), [("shot.png".to_owned(), false)], "the call hasn't answered yet");
        a.call.as_mut().unwrap().id = line;
        a.give_due(1);
        assert_eq!(adding(&a), [("shot.png".to_owned(), true)]);
        let given = Given { id: "up".to_owned(), name: "shot.png".to_owned(), mime: "image/png".to_owned() };
        a.hear(vec![said(Down::Files { files: vec![given.clone()] })]);
        assert!(adding(&a).is_empty() && a.call.as_ref().unwrap().files == [given]);
        a.attach("big.mov".to_owned(), here());
        let n = a.call.as_ref().unwrap().adding[0].n;
        a.gone_up(1, n, Err("file too large".to_owned()));
        assert!(adding(&a).is_empty(), "it didn't go up: it isn't on the call");
        a.fold_call();
        a.attach("a.txt".to_owned(), here());
        assert!(adding(&a).is_empty() && a.files["t"].len() == 1);
    }

    /// Its window goes where it's dragged, grows from the side that's pulled, and never leaves the app's.
    #[test]
    fn its_window_moves_and_grows_inside_the_app() {
        let at = |p: Place| (p.right.round(), p.top.round(), p.w.round(), p.h.map(f32::round));
        let p = Place::default();
        assert_eq!(at(Place::pulled(p, [0, 0], [-100.0, 40.0])), (100.0, 40.0, 296.0, None));
        assert_eq!(at(Place::pulled(p, [-1, 1], [-104.0, 200.0])), (0.0, 0.0, 400.0, Some(290.0)));
        assert_eq!(at(Place::pulled(p, [1, 0], [50.0, 9.0])), (-50.0, 0.0, 346.0, None), "its left side stays");
        assert_eq!(at(Place::pulled(p, [0, 1], [70.0, 10.0])), (0.0, 0.0, 296.0, None), "too little to show more");
        assert_eq!(at(Place::pulled(p, [-1, 0], [900.0, 0.0])).2, 264.0);
        let far = Place { right: 5_000.0, top: 5_000.0, w: 2_000.0, h: Some(3_000.0) };
        assert_eq!(at(far.within(984.0, 52.0, [1_000.0, 700.0])), (-8.0, 0.0, 984.0, Some(640.0)));
    }

    /// Hang up is whole, and nothing is under it nor under Hold, wherever the call shows and however little room there is.
    #[test]
    fn hang_up_fits_wherever_a_call_shows() {
        let mut bad = Vec::new();
        for (size, scale) in
            [((1280.0, 800.0), 1.0), ((390.0, 844.0), 1.0), ((320.0, 640.0), 1.0), ((390.0, 844.0), 2.0), ((760.0, 500.0), 1.0)]
        {
            for (page, full, key) in [("t", true, "end-call"), ("t", false, "end-line"), ("u", false, "end-window")] {
                for (muted, coming, more) in
                    [(false, None, 0), (true, None, 0), (false, Some(0.45), 0), (false, None, 1), (true, None, 2), (false, None, 3)]
                {
                    let mut rt = rune::Runtime::new(App::with(Link::offline()), crate::ui::view, size, rune::Env::new(true, 2.0));
                    rt.set_system_text_scale(scale);
                    rt.update(move |a, _| {
                        let t = |id: &str| json!({ "id": id, "state": "review", "title": "Fix the login", "createdAt": 1, "updatedAt": 2 });
                        a.hear(vec![list(vec![t("t"), t("u")])]);
                        a.conf.insert("call.on".to_owned(), json!({ "value": true }));
                        a.go(Page::Task("t".to_owned()));
                        // the window inside the app, not the desktop's
                        a.conf.insert("call.desktop".to_owned(), json!({ "value": false }));
                        // others on hold, or it's on hold itself
                        if more == 1 || more == 2 {
                            a.pretend_call(7, "v");
                        }
                        calling(a, "c");
                        if let Some(c) = &mut a.call {
                            (c.full, c.muted, c.coming) = (full, muted, coming);
                            c.since = Instant::now().checked_sub(std::time::Duration::from_secs(4_000));
                        }
                        if more == 3 && !full {
                            a.call.as_mut().unwrap().wait(true);
                        }
                        a.go(Page::Task(page.to_owned()));
                    });
                    for _ in 0..60 {
                        rt.frame(1.0 / 60.0);
                    }
                    let wide = size.0 / rt.state.drawn_at();
                    let all = rt.elements();
                    let of = |k: &str| all.iter().find(|e| e.key.as_deref() == Some(k) && !e.exiting).map(|e| e.rect);
                    let (end, mute, words) = (of(key), of("mute").or_else(|| of("resume")), of("stands"));
                    let fits = end.zip(mute).zip(words).is_some_and(|((e, m), w)| {
                        w[0] >= 0.0
                            && w[2] >= 40.0
                            && (w[0] + w[2] <= m[0] || w[1] + w[3] <= m[1])
                            && m[0] + m[2] <= e[0]
                            && match of("hold") {
                                Some(h) => m[0] + m[2] <= h[0] && h[0] + h[2] <= e[0],
                                // its page always has it
                                None => !full && (wide < 390.0 || more == 3),
                            }
                            && e[0] + e[2] <= wide
                    });
                    if !fits {
                        bad.push(format!("{key} at {size:?} ×{scale}, muted {muted}, {coming:?}, {more}: {words:?} {mute:?} {end:?}"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// A wisp from before still says how the screen stands to the words: it's read, and stands as they all do.
    #[test]
    fn an_older_wisps_screen_is_read() {
        let v = json!({ "type": "screen", "blocks": [{ "type": "markdown", "text": "hi" }], "layout": "full" });
        assert!(matches!(serde_json::from_value(v), Ok(Down::Screen { blocks }) if blocks.len() == 1));
    }

    /// A call that rings: what its microphone hears goes in the sender.
    fn rings() -> (std::sync::mpsc::Sender<Vec<i16>>, Runs) {
        let (hears, mic) = channel();
        let (tell, at) = channel();
        let line = Arc::new(Line {
            n: 1,
            link: Link::offline(),
            url: OnceLock::new(),
            ready: OnceLock::new(),
            stop: Arc::new(AtomicU8::new(GOES)),
            speaker: Speaker::new(tell),
            played: AtomicU32::new(0),
        });
        let runs = Runs {
            line,
            mic,
            at,
            wave: Arc::new(Wave::default()),
            posts: Posts::default(),
            wait: Vec::new(),
            loud: 0.0,
            quiet: None,
            last: Instant::now(),
            told: 0,
            began: Instant::now(),
            left: None,
        };
        (hears, runs)
    }

    /// Said while it still rings, it's on the call: the wisp gets it, from its first word, the moment it listens.
    #[test]
    fn what_you_say_while_it_rings_is_heard() {
        use std::io::{Read, Write};
        let at_wisp = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let (hears, mut runs) = rings();
        let line = runs.line.clone();
        let mut says = |x: Vec<i16>| {
            hears.send(x).expect("it hears");
            assert!(runs.turn());
            runs.wait.len()
        };
        assert_eq!(says(vec![7; 2_000]), 2_000);
        let _ = line.url.set(format!("http://{}", at_wisp.local_addr().expect("its address")));
        assert_eq!(says(vec![8; 400]), 2_400, "its address is known, but nobody listens yet");
        let _ = line.ready.set(());
        assert_eq!(says(vec![9; 100]), 0);

        let (mut from, _) = at_wisp.accept().expect("the sound comes");
        let (mut got, mut buf) = (Vec::new(), [0; 8_192]);
        let sound = loop {
            let n = from.read(&mut buf).expect("the request");
            got.extend_from_slice(&buf[..n]);
            let head = got.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4);
            if let Some(h) = head.filter(|h| got.len() - h >= 5_000 || n == 0) {
                break got.split_off(h);
            }
        };
        let _ = from.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}");
        let said: Vec<i16> = [vec![7; 2_000], vec![8; 400], vec![9; 100]].concat();
        assert!(sound == said.iter().flat_map(|x: &i16| x.to_le_bytes()).collect::<Vec<u8>>(), "{} bytes", sound.len());
    }

    /// Muted while it rings, nothing said goes on it; and it never keeps more than the last seconds.
    #[test]
    fn what_is_kept_while_it_rings_has_an_end() {
        let (hears, mut runs) = rings();
        let wave = runs.wave.clone();
        hears.send(vec![1; EARLY]).expect("it hears");
        hears.send(vec![2; 500]).expect("it hears");
        assert!(runs.turn());
        assert!(runs.wait.len() == EARLY && runs.wait.ends_with(&[2; 500]));
        wave.mute(true);
        assert!(runs.turn() && runs.wait.is_empty());
    }

    /// The lines light up as their words are heard; a choice is pressed once, and a new screen begins again.
    #[test]
    fn a_walk_goes_with_the_voice_and_a_choice_is_pressed_once() {
        let mut a = App::with(Link::offline());
        calling(&mut a, "c");
        let walk = json!({ "type": "walk", "title": "W", "stops": [
            { "say": "First.", "file": "a.rs", "lines": [1, 1] }, { "say": "Then.", "file": "a.rs", "lines": [2, 2] } ] });
        let key = crate::shown::key("c", &walk);
        a.hear(vec![said(Down::Screen { blocks: vec![walk] }), said(Down::Say { n: 1, text: "First.".into() })]);
        a.hear(vec![said(Down::Say { n: 2, text: "Then.".into() }), News::Call(1, Box::new(Said::Began(1)))]);
        assert_eq!(a.slid.stop(&key), 0, "it's written before it's heard");
        a.hear(vec![News::Call(1, Box::new(Said::Began(2)))]);
        assert_eq!(a.slid.stop(&key), 1);
        let ways = |q: &str| Down::Screen {
            blocks: vec![json!({ "type": "question", "question": q, "options": [{ "label": "A" }, { "label": "B" }] })],
        };
        a.hear(vec![said(ways("one"))]);
        a.pick_on_call("B");
        a.pick_on_call("A");
        assert_eq!(a.call.as_ref().and_then(|c| c.picked.as_deref()), Some("B"));
        a.hear(vec![said(ways("two"))]);
        assert!(a.call.as_ref().is_some_and(|c| c.picked.is_none()));
        assert!(a.call_opens() && !a.call_opens(), "a page opens by itself once");
        a.set_call_aside();
        assert!(a.call.is_none());
        let n = a.on_hold[0].n;
        a.pick_call(n);
        assert!(a.call_opens(), "and again as you come back from another call");
    }
}
