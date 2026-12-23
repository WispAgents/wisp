//! The phone's own side: what only the system's language can do (the Keychain, SSH, the camera, push, sharing). The
//! iPhone's is Swift (`mobile/ios`), Android's is Java (`mobile/android`), and both are the ones the app before this
//! had: a call by its name with JSON, an answer, and events. Nothing here knows which phone it is.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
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
            "computers" => self.pocket.again(),
            "tunnel" => self.tunnel_said(s(v, "id"), s(v, "state"), s(v, "line")),
            _ => {}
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
}
