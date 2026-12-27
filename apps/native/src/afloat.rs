//! A call's window on the desktop (ADR-0268): once the call isn't in front of you, it's a small window of the system's own,
//! over whatever app you're in and on every desktop. It shares this app's state, so it's the same call. Closed, the call
//! goes on, and its window is back inside the app.

use std::sync::OnceLock;

use rune::{SharedWindowSpec, Tx, WindowOptions, WindowPlacement};
use serde_json::Value;

use crate::call::Place;
use crate::net;
use crate::state::App;
use crate::sys::Instant;

/// Whether calls leave the app at all: on, unless switched off.
const ON: &str = "call.desktop";
/// The app is left for longer than this before the window comes: a menu, Spotlight or a quick look elsewhere isn't leaving.
const LEFT: u64 = 400;
/// How far from the display's corner it first is, clear of a Mac's menu bar.
const EDGE: f32 = 40.0;
/// How tall the low one gets while a helper waits for an answer.
pub const ASKS: f32 = 216.0;
/// macOS: on every desktop, beside an app that fills the screen, and out of the way of the key that goes through an app's windows.
const EVERYWHERE: usize = 1 | 1 << 6 | 1 << 8;

static HANDLE: OnceLock<rune::AppHandle<App>> = OnceLock::new();

/// The window, and what decides whether there is one.
#[derive(Default)]
pub struct Afloat {
    /// since when the app's own window isn't the one you're in
    left: Option<Instant>,
    /// the call whose window you closed
    put_away: Option<u64>,
    /// the system made none: calls stay in the app
    refused: bool,
    window: Option<rune::WindowHandle>,
    /// where you left it, for the next time
    at: Option<WindowPlacement>,
    /// how tall it was before a question made it taller
    low: Option<f32>,
    /// how large it's drawn, in the app's own points
    pub size: std::cell::Cell<[f32; 2]>,
}

/// Kept for what has to happen while the app's own window draws nothing.
pub fn install(app: rune::AppHandle<App>) {
    let _ = HANDLE.set(app);
}

/// The app, for what reaches it from outside its windows.
pub fn handle() -> Option<&'static rune::AppHandle<App>> {
    HANDLE.get()
}

/// A desktop whose windows can stay over the others. Wayland lets no app ask for that.
fn can() -> bool {
    cfg!(desk) && (!cfg!(target_os = "linux") || std::env::var_os("WAYLAND_DISPLAY").is_none_or(|x| x.is_empty()))
}

impl App {
    /// This call's window is on the desktop: the call goes on, and it isn't in front of you.
    #[must_use]
    pub fn call_afloat(&self) -> bool {
        can() && self.may_float()
    }

    fn may_float(&self) -> bool {
        let Some(c) = &self.call else { return false };
        let f = &self.afloat;
        let gone = f.left.is_some_and(|t| t.elapsed().as_millis() >= u128::from(LEFT));
        !f.refused && f.put_away != Some(c.n) && *self.conf(ON) != Value::Bool(false) && (gone || !self.at_call())
    }

    /// The app's own window is the one you're in, or not any more.
    pub fn in_front(&mut self, on: bool) {
        self.afloat.left = (!on).then(Instant::now);
        if !on && self.call.is_some() {
            net::later(LEFT + 20, || {
                if let Some(app) = HANDLE.get() {
                    app.update_if(App::float_call);
                }
            });
        }
    }

    /// Opens the window or closes it, as it should be now. True when that changed.
    pub fn float_call(&mut self, tx: &mut Tx) -> bool {
        let on = self.call_afloat();
        if on == self.afloat.window.is_some() {
            return false;
        }
        if on {
            self.afloat.window = Some(tx.open_shared_window(self.floating()));
        } else if let Some(w) = self.afloat.window.take() {
            self.afloat.low = None;
            w.close();
        }
        true
    }

    fn floating(&self) -> SharedWindowSpec<Self> {
        let k = self.drawn_at();
        let size = (Place::default().w * k, Place::LOW * k);
        let unseen = std::env::var_os("WISP_NATIVE_QA_HIDDEN").is_some();
        let options = WindowOptions::default()
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .click_through(unseen)
            .min_size((Place::THIN * k, Place::LOW * k))
            .max_size((640.0 * k, 900.0 * k))
            .macos(|m| m.nonactivating_panel(true).shadow(true).corner_radius(12.0 * k).collection_behavior(EVERYWHERE))
            .windows(|w| w.no_activate(true).tool_window(true).undecorated_shadow(true))
            .linux(|l| l.skip_taskbar(true));
        let spec = SharedWindowSpec::new("call", "Call", size, crate::ui::call::afloat)
            .options(options)
            .open_inactive()
            .poll(|s, _, tx| s.float_beat(tx))
            // ⌘W, or the system's own way to close a window
            .on_close(|s, _| s.sink_call())
            .on_open_failed(|s, _, _| {
                s.afloat.refused = true;
                s.afloat.window = None;
            });
        #[cfg(not(target_arch = "wasm32"))]
        let spec = spec.on_placement(|s, p, _| {
            s.afloat.at = Some(p);
            false
        });
        match self.afloat.at {
            Some(p) => spec.window_placement(p),
            None => spec.on_created(|w| {
                let corner =
                    rune::OverlayPlacement::Edge { edge: rune::ScreenEdge::Top, margin: EDGE, align: rune::Align::End, inset: 16.0 };
                w.place(rune::DisplayTarget::UnderPointer, corner);
            }),
        }
    }

    /// Closed by you: the call goes on, in the app. A window this app closed itself is let go of already.
    pub fn sink_call(&mut self) {
        if self.afloat.window.take().is_some() {
            self.afloat.put_away = self.call.as_ref().map(|c| c.n);
            self.afloat.low = None;
        }
    }

    /// Its own ✕.
    pub fn sink_call_now(&mut self) {
        let w = self.afloat.window.clone();
        self.sink_call();
        if let Some(w) = w {
            w.close();
        }
    }

    /// Put away for call `n`, it stays away for the one that took its place.
    pub(crate) fn keep_put_away(&mut self, n: u64) {
        if self.afloat.put_away == Some(n) {
            self.afloat.put_away = self.call.as_ref().map(|c| c.n);
        }
    }

    /// Back on the desktop, from the window in the app.
    pub fn lift_call(&mut self) {
        self.afloat.put_away = None;
    }

    /// It was put away and could be back.
    #[must_use]
    pub fn can_lift(&self) -> bool {
        can() && !self.afloat.refused && self.call.as_ref().is_some_and(|c| self.afloat.put_away == Some(c.n))
    }

    /// From the desktop back to the call: the app comes to the front with it.
    pub fn surface_call(&mut self) {
        self.back_to_call();
        if let Some(app) = HANDLE.get() {
            app.open();
        }
    }

    /// The window's own turn: it closes once it has no more to say, and a question gets the room it needs.
    fn float_beat(&mut self, tx: &mut Tx) -> bool {
        if std::env::var_os("WISP_NATIVE_QA_HIDDEN").is_some() {
            tx.set_window_opacity(0.01);
        }
        let k = self.drawn_at();
        let asks = self.call.as_ref().is_some_and(|c| c.needs().is_some());
        let [w, h] = self.afloat.size.get();
        if asks && self.afloat.low.is_none() && h > 0.0 && h < ASKS {
            self.afloat.low = Some(h);
            tx.resize_window((w * k, ASKS * k));
        } else if !asks && let Some(low) = self.afloat.low.take() {
            tx.resize_window((w * k, low * k));
        }
        self.float_call(tx)
    }
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};
    use serde_json::json;
    use wisp_protocol::Row;

    use super::*;
    use crate::link::{Link, News};
    use crate::state::Page;

    fn on_a_call() -> App {
        let mut a = App::with(Link::offline());
        a.go(Page::New);
        a.pretend_call(1, "");
        a
    }

    fn long_ago() -> Option<Instant> {
        Instant::now().checked_sub(std::time::Duration::from_secs(1))
    }

    /// In front of you it needs no window; on another page of the app, or in another app, it has one.
    #[test]
    fn a_call_out_of_sight_is_on_the_desktop() {
        let mut a = on_a_call();
        assert!(!a.may_float(), "you're looking at it");
        a.in_front(false);
        assert!(!a.may_float(), "a menu or a glance elsewhere isn't leaving");
        a.afloat.left = long_ago();
        assert!(a.may_float(), "another app is in front");
        a.in_front(true);
        assert!(!a.may_float());
        a.go(Page::Crew);
        assert!(a.may_float(), "another page");
        a.call = None;
        a.afloat.left = long_ago();
        assert!(!a.may_float(), "no call, no window");
    }

    /// Closed, it stays closed for this call, which goes on; the next one has its window again.
    #[test]
    fn closing_it_keeps_the_call() {
        let mut a = on_a_call();
        a.go(Page::Crew);
        a.afloat.window = Some(rune::WindowHandle::new("call"));
        a.sink_call_now();
        assert!(a.call.is_some() && !a.may_float());
        a.afloat.left = long_ago();
        assert!(!a.may_float(), "another app doesn't bring it back");
        a.lift_call();
        assert!(a.may_float(), "you do");
        a.afloat.put_away = Some(1);
        a.pretend_call(2, "");
        assert!(a.may_float(), "another call");
    }

    /// The app closing the window itself puts nothing away; switched off or refused, there's none.
    #[test]
    fn only_you_put_it_away() {
        let mut a = on_a_call();
        a.go(Page::Crew);
        a.sink_call();
        assert!(a.may_float());
        a.conf.insert(ON.to_owned(), json!({ "value": false }));
        assert!(!a.may_float());
        a.conf.remove(ON);
        a.afloat.refused = true;
        assert!(!a.may_float());
    }

    fn open(size: (f32, f32), dark: bool) -> Runtime<App> {
        let mut a = App::with(Link::offline());
        let row = json!({ "id": "t", "agent": "claude", "state": "running", "title": "Fix the login page on small screens before Friday", "createdAt": 1, "updatedAt": 2 });
        a.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])]);
        a.go(Page::Task("t".to_owned()));
        a.pretend_call(1, "t");
        a.dark = Some(dark);
        let mut rt = Runtime::new(a, crate::ui::call::afloat, size, Env::new(dark, 2.0));
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        rt
    }

    fn find(rt: &Runtime<App>, key: &str) -> [f32; 4] {
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).map_or_else(|| unreachable!("no {key}"), |e| e.rect)
    }

    /// A file let go over it is on the call, and it says so: the app may be behind yours.
    #[test]
    fn a_file_let_go_over_it_is_on_the_call() {
        let mut rt = open((Place::THIN, Place::LOW), true);
        rt.update(|s, _| {
            s.call.iter_mut().for_each(|c| c.full = false);
            s.give_picked(vec![rune::FileHandle::from_bytes("crash.log", "x")]);
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.call.as_ref().map(|c| c.adding.len()), Some(1));
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("stands") && e.text.as_deref().is_some_and(|x| x.starts_with("crash.log")))
        );
    }

    /// A question has its answers in sight at the size it opens to, with nothing else said there.
    #[test]
    fn a_question_shows_its_answers() {
        let says = json!([{ "type": "ready", "rate": 24_000 }, { "type": "say", "n": 1, "text": "The layout is fixed and the tests pass. I'm checking it now." },
            { "type": "helpers", "helpers": [{ "id": "h", "name": "Fix", "state": "needs",
                "ask": { "id": "q", "question": "The fix also changes the page where people sign up, and its two emails. Shall I include them?", "options": ["Include them", "Only login"] } }] }]);
        let mut a = App::with(Link::offline());
        a.pretend_says(&json!({ "title": "T", "says": says }).to_string());
        let mut rt = Runtime::new(a, crate::ui::call::afloat, (Place::THIN, ASKS), Env::new(true, 2.0));
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let (b, end) = (find(&rt, "say-1"), find(&rt, "end-window"));
        assert!(b[1] + b[3] <= end[1], "its answers {b:?} are over End {end:?}");
    }

    /// Everything in it has its place, however narrow or tall it's pulled.
    #[test]
    fn mute_end_back_and_hide_are_all_in_it() {
        for size in [(264.0, 90.0), (296.0, 90.0), (296.0, 216.0), (640.0, 900.0)] {
            let rt = open(size, true);
            let all = ["back-to-call", "sink-call", "mute", "end-window"].map(|k| find(&rt, k));
            for [x, y, w, h] in all {
                assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 && y + h <= size.1, "{all:?} in {size:?}");
            }
            assert!(all[0][0] + all[0][2] <= all[1][0] && all[2][0] + all[2][2] <= all[3][0], "{all:?} in {size:?}");
        }
    }
}
