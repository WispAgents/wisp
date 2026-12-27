//! The phone's own side: what only the system's language can do (the Keychain, SSH, the camera, push, sharing). The
//! iPhone's is Swift (`mobile/ios`), Android's is Java (`mobile/android`), and both are the ones the app before this
//! had: a call by its name with JSON, an answer, and events. Nothing here knows which phone it is.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::state::App;

/// Hands a call over: its number, its name, its JSON. It answers through [`answer`], from any thread.
pub type Host = fn(u64, &str, &str);
type Then = Box<dyn FnOnce(&mut App, Result<Value, String>) + Send>;
type Said = Result<Value, String>;

enum Wait {
    /// done on the app's own thread, at its next frame
    App(Then),
    /// a thread stands still for it
    Here(Arc<(Mutex<Option<Said>>, Condvar)>),
}

enum Came {
    Answer(Then, Said),
    Event(String, Value),
}

#[derive(Default)]
struct Line {
    waits: BTreeMap<u64, Wait>,
    came: Vec<Came>,
    waker: Option<rune::Waker>,
}

static HOST: OnceLock<Host> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);
static LINE: Mutex<Line> = Mutex::new(Line { waits: BTreeMap::new(), came: Vec::new(), waker: None });

fn line() -> std::sync::MutexGuard<'static, Line> {
    LINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The phone's app says how it's called, once, before the page is made.
pub fn install(host: Host) {
    let _ = HOST.set(host);
}

/// There is such a side: not on a desktop, nor in a browser.
#[must_use]
pub fn here() -> bool {
    HOST.get().is_some()
}

pub fn wake_by(w: Option<rune::Waker>) {
    line().waker = w;
}

static BEHIND: AtomicBool = AtomicBool::new(false);
static TAKE_IN: Mutex<Option<Arc<dyn Fn() + Send + Sync>>> = Mutex::new(None);

/// Another app is in front of this one, or not any more.
pub fn behind(on: bool) {
    BEHIND.store(on, Ordering::Relaxed);
}

/// How news is taken in while nothing is drawn.
pub fn while_behind(f: impl Fn() + Send + Sync + 'static) {
    *TAKE_IN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(f));
}

/// News is taken in as a frame is made, and Android makes none while another app is in front: a task that ends then
/// would be told only once you come back. On a phone, what wakes a frame takes the news in by itself while it's behind.
pub fn seen_or_not(frame: rune::Waker) -> rune::Waker {
    if !cfg!(any(phone, test)) {
        return frame;
    }
    Arc::new(move || {
        let take_in = TAKE_IN.lock().unwrap_or_else(PoisonError::into_inner).clone();
        match take_in.filter(|_| BEHIND.load(Ordering::Relaxed)) {
            Some(f) => f(),
            None => frame(),
        }
    })
}

fn push(c: Came) {
    let w = {
        let mut l = line();
        l.came.push(c);
        l.waker.clone()
    };
    if let Some(w) = w {
        w();
    }
}

/// What came of a call. `body` is its JSON, or the words of what went wrong.
pub fn answer(n: u64, fine: bool, body: &str) {
    let said = if fine { Ok(serde_json::from_str(body).unwrap_or(Value::Null)) } else { Err(body.to_owned()) };
    let wait = line().waits.remove(&n);
    match wait {
        Some(Wait::App(then)) => push(Came::Answer(then, said)),
        Some(Wait::Here(w)) => {
            *w.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(said);
            w.1.notify_all();
        }
        None => {}
    }
}

/// Something happened there: a line dropped, a note was pressed, something was shared in.
pub fn event(name: &str, body: &str) {
    push(Came::Event(name.to_owned(), serde_json::from_str(body).unwrap_or(Value::Null)));
}

fn begin(name: &str, args: &Value, wait: Wait) -> bool {
    let Some(host) = HOST.get() else { return false };
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    line().waits.insert(n, wait);
    host(n, name, &args.to_string());
    true
}

/// Asks and waits: only for what answers at once (the Keychain, the saved list).
pub fn ask(name: &str, args: &Value) -> Said {
    ask_within(name, args, 3)
}

fn ask_within(name: &str, args: &Value, secs: u64) -> Said {
    let w = Arc::new((Mutex::new(None), Condvar::new()));
    if !begin(name, args, Wait::Here(w.clone())) {
        return Err("only a phone can".to_owned());
    }
    let got = w.0.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut got, _) = w.1.wait_timeout_while(got, Duration::from_secs(secs), |x| x.is_none()).unwrap_or_else(PoisonError::into_inner);
    got.take().unwrap_or_else(|| Err("the phone didn't answer".to_owned()))
}

type Hears = (Sender<Vec<i16>>, crate::mic::Down, u32);

/// Where the sound goes while something listens.
static HEARS: Mutex<Option<Hears>> = Mutex::new(None);

/// The microphone as the phone gives it, one channel. None of it: it was taken away (a call came in).
pub fn sound(rate: u32, part: &[f32]) {
    let mut h = HEARS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((to, down, was)) = h.as_mut() else { return };
    if part.is_empty() {
        *h = None;
        return;
    }
    if *was != rate {
        (*down, *was) = (crate::mic::Down::new(rate, 1), rate);
    }
    let mut out = Vec::new();
    down.push(part.iter().copied(), &mut out);
    let _ = to.send(out);
}

/// What a call's agent says, while one goes on.
static SPEAKS: Mutex<Option<crate::speaker::Speaker>> = Mutex::new(None);

/// What the phone plays next, one channel. False: there's no call, and nothing was written.
pub fn speak(rate: u32, out: &mut [f32]) -> bool {
    // taken out of the lock: the phone's sound thread waits for nothing longer than that
    let s = SPEAKS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(s) = s else { return false };
    #[allow(clippy::cast_precision_loss)]
    s.fill(rate as f32, out);
    true
}

/// Hears and speaks at once, until what it gives back is dropped. The phone takes what it plays out of what it hears.
pub fn talk(to: Sender<Vec<i16>>, from: crate::speaker::Speaker) -> Result<Box<dyn std::any::Any>, String> {
    struct Off;
    impl Drop for Off {
        fn drop(&mut self) {
            *SPEAKS.lock().unwrap_or_else(PoisonError::into_inner) = None;
            *HEARS.lock().unwrap_or_else(PoisonError::into_inner) = None;
            tell("talk", &json!({ "on": false }));
        }
    }
    *SPEAKS.lock().unwrap_or_else(PoisonError::into_inner) = Some(from);
    *HEARS.lock().unwrap_or_else(PoisonError::into_inner) = Some((to, crate::mic::Down::new(crate::mic::RATE, 1), crate::mic::RATE));
    let off = Off;
    let v = ask_within("talk", &json!({ "on": true }), 120)?;
    if v.get("denied").is_some() {
        return Err("Allow the microphone for wisp in the phone's settings".to_owned());
    }
    Ok(Box::new(off))
}

/// Plays until what it gives back is dropped: a voice heard before it's picked. The microphone isn't asked for.
pub fn play(from: crate::speaker::Speaker) -> Result<Box<dyn std::any::Any>, String> {
    struct Off(crate::speaker::Speaker);
    impl Drop for Off {
        fn drop(&mut self) {
            // a call that began meanwhile has its own there
            let mut s = SPEAKS.lock().unwrap_or_else(PoisonError::into_inner);
            let ours = s.as_ref().is_some_and(|s| s.same(&self.0));
            if ours {
                *s = None;
            }
            drop(s);
            // nor is the next voice's sound this one's to end
            if ours {
                tell("say", &json!({ "on": false }));
            }
        }
    }
    *SPEAKS.lock().unwrap_or_else(PoisonError::into_inner) = Some(from.clone());
    let off = Off(from);
    ask("say", &json!({ "on": true }))?;
    Ok(Box::new(off))
}

/// Listens until what it gives back is dropped. Waits while the phone asks whether it may.
pub fn hear(to: Sender<Vec<i16>>) -> Result<Box<dyn std::any::Any>, String> {
    struct Off;
    impl Drop for Off {
        fn drop(&mut self) {
            *HEARS.lock().unwrap_or_else(PoisonError::into_inner) = None;
            tell("listen", &json!({ "on": false }));
        }
    }
    *HEARS.lock().unwrap_or_else(PoisonError::into_inner) = Some((to, crate::mic::Down::new(crate::mic::RATE, 1), crate::mic::RATE));
    let off = Off;
    let v = ask_within("listen", &json!({ "on": true }), 120)?;
    if v.get("denied").is_some() {
        return Err("Allow the microphone for wisp in the phone's settings".to_owned());
    }
    Ok(Box::new(off))
}

/// Tells it, whatever comes of it.
pub fn tell(name: &str, args: &Value) {
    begin(name, args, Wait::App(Box::new(|_, _| ())));
}

impl App {
    /// Asks, and goes on when it has answered.
    pub fn phone(&mut self, name: &str, args: &Value, then: impl FnOnce(&mut Self, Said) + Send + 'static) {
        if !begin(name, args, Wait::App(Box::new(then))) {
            self.say("Only the phone app can do that".to_owned());
        }
    }

    pub fn poll_native(&mut self) -> bool {
        let all = std::mem::take(&mut line().came);
        let some = !all.is_empty();
        for c in all {
            match c {
                Came::Answer(then, said) => then(self, said),
                Came::Event(name, v) => self.phone_said(&name, &v),
            }
        }
        some
    }

    fn phone_said(&mut self, name: &str, v: &Value) {
        match name {
            // a note was pressed: the task it's about
            "open" => self.note_pressed(v),
            "url" => {
                self.opened_by(s(v, "url"));
            }
            "back" => self.swiped = true,
            "computers" => self.pocket.again(),
            "tunnel" => self.tunnel_said(s(v, "id"), s(v, "state"), s(v, "line")),
            "shared" => {
                self.shared = Some(v.clone());
                self.take_shared();
            }
            _ => {}
        }
    }

    /// What another app shared (`{text, files: [{path, name}], left}`) goes in a new task's box, after what's there.
    /// Its files are sent as soon as there's a computer to send them to.
    pub fn take_shared(&mut self) {
        if !self.loaded {
            if self.shared.is_some() {
                self.say("What you shared goes in a new task once a computer is connected".to_owned());
            }
            return;
        }
        let Some(v) = self.shared.take() else { return };
        self.pocket.open = false;
        self.go(crate::state::Page::New);
        let words = s(&v, "text").trim();
        if !words.is_empty()
            && let Some(d) = self.draft()
        {
            let was = d.text.trim_end();
            // the box opens one share link: a new one takes the last one's place
            let old = crate::share::link_in(words).and_then(|_| crate::share::link_in(was));
            let was = old.map_or_else(|| was.to_owned(), |l| crate::share::without(was, l));
            *d = rune::TextEdit::new(if was.is_empty() { words.to_owned() } else { format!("{was}\n{words}") });
        }
        self.look_for_link();
        for f in v.get("files").and_then(Value::as_array).into_iter().flatten() {
            self.attach(s(f, "name").to_owned(), crate::link::Bytes::File(s(f, "path").into()));
        }
        match v.get("left").and_then(Value::as_u64) {
            None | Some(0) => {}
            Some(1) => self.say("One file was left out: too big, or not a kind wisp takes".to_owned()),
            Some(n) => self.say(format!("{n} files were left out: too big, or not a kind wisp takes")),
        }
    }

    /// `{target: '{"to":"session","id":…}'}`, as the notes of the app before this were made too.
    fn note_pressed(&mut self, v: &Value) {
        let t = v
            .get("target")
            .map_or(Value::Null, |t| t.as_str().map_or_else(|| t.clone(), |x| serde_json::from_str(x).unwrap_or(Value::Null)));
        let id = [s(&t, "id"), s(&t, "session")].into_iter().find(|x| !x.is_empty()).unwrap_or_default().to_owned();
        if !id.is_empty() {
            self.go(crate::state::Page::Task(id));
        }
    }

    /// Hands words or a link to the phone's share sheet.
    pub fn share_out(&mut self, title: &str, text: &str, url: &str) {
        self.phone("share", &json!({ "title": title, "text": text, "url": url }), |a, r| {
            if let Err(e) = r {
                a.say(e);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_answered_once_and_by_its_own_number() {
        install(|n, name, args| match name {
            "echo" => answer(n, true, args),
            "late" => {
                std::thread::spawn(move || answer(n, false, "no camera"));
            }
            _ => {}
        });
        assert!(here());
        assert_eq!(ask("echo", &json!({ "a": 1 })), Ok(json!({ "a": 1 })));
        assert_eq!(ask("late", &Value::Null), Err("no camera".to_owned()));
        // an answer nobody waits for is let go
        answer(9_999_999, true, "{}");
    }

    #[test]
    fn what_is_shared_waits_for_a_computer_and_keeps_your_words() {
        let mut a = App::at("http://127.0.0.1:9");
        a.draft().unwrap().insert("look at this");
        a.phone_said("shared", &json!({ "text": "https://example.com", "files": [{ "name": "a.txt", "path": "/tmp/a.txt" }], "left": 2 }));
        assert_eq!(a.draft().unwrap().text, "look at this", "nowhere to send its files yet");
        a.loaded = true;
        a.take_shared();
        assert_eq!(a.draft().unwrap().text, "look at this\nhttps://example.com");
        assert_eq!(a.files.get("").map(Vec::len), Some(1));
        assert!(a.shared.is_none(), "only once");
    }

    #[test]
    fn behind_another_app_news_is_taken_in_without_a_frame() {
        let (frames, taken) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let (f, t) = (frames.clone(), taken.clone());
        while_behind(move || {
            t.fetch_add(1, Ordering::Relaxed);
        });
        let wake = seen_or_not(Arc::new(move || {
            f.fetch_add(1, Ordering::Relaxed);
        }));
        wake();
        behind(true);
        wake();
        wake();
        behind(false);
        wake();
        assert_eq!((frames.load(Ordering::Relaxed), taken.load(Ordering::Relaxed)), (2, 2));
    }
}
