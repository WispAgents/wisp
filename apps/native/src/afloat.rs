//! A call's window on the desktop (ADR-0268): once the call isn't in front of you, it's a small window of the system's own,
//! over whatever app you're in and on every desktop. It shares this app's state, so it's the same call. Closed, the call
//! goes on, and its window is back inside the app. On a Mac ⌥C hides it and brings it back from any app (ADR-0275), and with
//! no call it can start one (ADR-0297).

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
/// For how long it says how to bring back what you hid, in ms.
const HINT: u64 = 4000;
/// That hint's window.
pub const HINTS: (f32, f32) = (272.0, 44.0);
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
    /// ⌥C, while there's a window for it
    #[cfg(target_os = "macos")]
    key: Option<wisp_mac::hotkey::Held>,
    /// another app has it
    #[cfg(target_os = "macos")]
    taken: bool,
    /// when you hid it, while that's still said
    hid: Option<Instant>,
    hint: Option<rune::WindowHandle>,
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

/// Takes a key from every other app, for as long as what it gives is kept.
#[cfg(target_os = "macos")]
pub fn hold(key: wisp_mac::hotkey::Key) -> Option<wisp_mac::hotkey::Held> {
    use wisp_mac::hotkey::{Key, on_key};
    on_key(|key, down| {
        if let Some(app) = handle() {
            app.update_if(move |s: &mut App, tx| match (key, down) {
                (Key::Task, true) => s.key_down(tx),
                (Key::Task, false) => s.key_up(),
                (Key::Call, true) => s.call_key(tx),
                (Key::Call, false) => false,
            });
        }
    });
    wisp_mac::hotkey::hold(key)
}

/// A desktop whose windows can stay over the others. Wayland lets no app ask for that.
pub(crate) fn can() -> bool {
    cfg!(desk) && (!cfg!(target_os = "linux") || std::env::var_os("WAYLAND_DISPLAY").is_none_or(|x| x.is_empty()))
}

impl App {
    /// This call's window is on the desktop: the call goes on, and it isn't in front of you.
    #[must_use]
    pub fn call_afloat(&self) -> bool {
        can() && self.may_float()
    }

    fn may_float(&self) -> bool {
        self.call_away() && self.call.as_ref().is_some_and(|c| self.afloat.put_away != Some(c.n))
    }

    /// The call isn't in front of you, and may have a window on the desktop.
    fn call_away(&self) -> bool {
        let f = &self.afloat;
        let gone = f.left.is_some_and(|t| t.elapsed().as_millis() >= u128::from(LEFT));
        self.call.is_some() && !f.refused && *self.conf(ON) != Value::Bool(false) && (gone || !self.sees_call())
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
        self.hold_call_key();
        let said = self.call_hint(tx);
        let on = self.call_afloat();
        if on == self.afloat.window.is_some() {
            return said;
        }
        if on {
            self.afloat.window = Some(tx.open_shared_window(self.floating()));
        } else if let Some(w) = self.afloat.window.take() {
            self.afloat.low = None;
            w.close();
        }
        true
    }

    /// ⌥C is this app's only while there's a window to hide or bring back, or a call to start: elsewhere it types a letter.
    #[cfg(target_os = "macos")]
    pub fn hold_call_key(&mut self) {
        if !(can() && (self.call_away() || self.may_ring())) {
            self.afloat.key = None;
            self.afloat.taken = false;
        } else if self.afloat.key.is_none() && !self.afloat.taken {
            self.afloat.key = hold(wisp_mac::hotkey::Key::Call);
            self.afloat.taken = self.afloat.key.is_none();
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn hold_call_key(&mut self) {}

    /// The key: hides the call's window, or brings it back. With no call it starts one.
    pub fn call_key(&mut self, tx: &mut Tx) -> bool {
        if self.call.is_none() {
            return self.may_ring() && self.anywhere_call(tx);
        }
        if self.can_lift() {
            self.lift_call();
        } else {
            self.sink_call_now();
        }
        self.float_call(tx)
    }

    /// Whether the key would bring it back: another app may have it.
    #[must_use]
    pub fn has_call_key(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.afloat.key.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// A call began behind another app: its window comes, or the app does when calls stay in it.
    pub(crate) fn show_new_call(&mut self) {
        if self.afloat.refused || !can() || *self.conf(ON) == Value::Bool(false) {
            return self.surface_call();
        }
        // the app may draw nothing meanwhile, and it may have been left only just now
        for ms in [0, LEFT + 20] {
            net::later(ms, || {
                if let Some(app) = HANDLE.get() {
                    app.update_if(App::float_call);
                }
            });
        }
    }

    /// Says for a moment where the window you hid went.
    fn call_hint(&mut self, tx: &mut Tx) -> bool {
        let on = self.can_lift() && self.afloat.hid.is_some_and(|t| t.elapsed().as_millis() < u128::from(HINT));
        if on == self.afloat.hint.is_some() {
            return false;
        }
        if on {
            self.afloat.hint = Some(tx.open_shared_window(self.hinting()));
        } else if let Some(w) = self.afloat.hint.take() {
            w.close();
        }
        true
    }

    fn hinting(&self) -> SharedWindowSpec<Self> {
        let k = self.drawn_at();
        let options = WindowOptions::default()
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .click_through(true)
            .min_size((HINTS.0 * k, HINTS.1 * k))
            .macos(|m| m.nonactivating_panel(true).shadow(true).corner_radius(12.0 * k).collection_behavior(EVERYWHERE))
            .windows(|w| w.no_activate(true).tool_window(true).undecorated_shadow(true))
            .linux(|l| l.skip_taskbar(true));
        SharedWindowSpec::new("call-hint", "Call hidden", (HINTS.0 * k, HINTS.1 * k), crate::ui::call::hint)
            .options(options)
            .open_inactive()
            .poll(|s, _, tx| {
                if std::env::var_os("WISP_NATIVE_QA_HIDDEN").is_some() {
                    tx.set_window_opacity(0.01);
                }
                s.float_call(tx)
            })
            .on_close(|s, _| s.afloat.hint = None)
            .on_open_failed(|s, _, _| (s.afloat.hint, s.afloat.hid) = (None, None))
            .on_created(|w| {
                // over a Mac's Dock
                let low =
                    rune::OverlayPlacement::Edge { edge: rune::ScreenEdge::Bottom, margin: 110.0, align: rune::Align::Center, inset: 0.0 };
                w.place(rune::DisplayTarget::UnderPointer, low);
            })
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
            self.afloat.hid = Some(Instant::now());
            // the app may draw nothing meanwhile
            for ms in [0, HINT + 20] {
                net::later(ms, || {
                    if let Some(app) = HANDLE.get() {
                        app.update_if(App::float_call);
                    }
                });
            }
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
        self.afloat.hid = None;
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

    /// ⌥C starts a call with *Start a task from any app* on and no call yet; in front of the call the letter is yours again.
    #[test]
    fn the_key_is_wanted_for_a_new_call_too() {
        let mut a = App::with(Link::offline());
        a.conf.insert("call.on".to_owned(), json!({ "value": true }));
        assert!(!a.may_ring(), "off, as it comes");
        a.conf.insert(crate::anywhere::ON.to_owned(), json!({ "value": true }));
        assert!(a.may_ring() && !a.call_away());
        a.go(Page::New);
        a.pretend_call(1, "");
        assert!(!a.may_ring() && !a.call_away(), "you're looking at it");
        a.call = None;
        a.conf.insert("call.on".to_owned(), json!({ "value": false }));
        assert!(!a.may_ring(), "no calls at all");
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

    /// Hidden, it says so, for a moment and not once it's back; the key is only wanted while there's a window to hide or bring back.
    #[test]
    fn hidden_it_says_how_to_bring_it_back() {
        let mut a = on_a_call();
        assert!(!a.call_away(), "you're looking at it: the letter is yours");
        a.go(Page::Crew);
        assert!(a.call_away());
        a.afloat.window = Some(rune::WindowHandle::new("call"));
        a.sink_call_now();
        assert!(a.call_away() && a.can_lift() && a.afloat.hid.is_some());
        a.lift_call();
        assert!(a.may_float() && a.afloat.hid.is_none());
        a.conf.insert(ON.to_owned(), json!({ "value": false }));
        assert!(!a.call_away(), "calls stay in the app");
    }

    /// It never came on, and wisp is behind your app: why is said there.
    #[test]
    fn a_call_that_fails_behind_another_app_says_so() {
        let mut a = on_a_call();
        a.go(Page::Crew);
        a.called(1, crate::call::Said::Bad("No microphone".to_owned()));
        assert!(a.call.is_none());
        let n = a.anywhere.note().map(|n| (n.says, n.under.as_str(), n.how));
        assert_eq!(n, Some(("The call didn't start", "No microphone", crate::anywhere::How::Failed)));
    }

    /// All of the hint is in its window, in both of its wordings.
    #[test]
    fn the_hint_fits() {
        let with: fn(&App, &mut rune::Cx<App>) -> rune::El = |a, cx| crate::ui::call::hinted(a, true, cx);
        let without: fn(&App, &mut rune::Cx<App>) -> rune::El = |a, cx| crate::ui::call::hinted(a, false, cx);
        for view in [with, without] {
            let mut rt = Runtime::new(on_a_call(), view, HINTS, Env::new(true, 2.0));
            rt.frame(1.0 / 60.0);
            let [x, _, w, _] = find(&rt, "hint-words");
            assert!(x >= 12.0 && x + w <= HINTS.0 - 12.0, "{x} {w}");
        }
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
    fn mute_hold_end_back_and_hide_are_all_in_it() {
        for size in [(264.0, 90.0), (296.0, 90.0), (296.0, 216.0), (640.0, 900.0)] {
            let rt = open(size, true);
            let all = ["back-to-call", "sink-call", "mute", "hold", "end-window"].map(|k| find(&rt, k));
            for [x, y, w, h] in all {
                assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 && y + h <= size.1, "{all:?} in {size:?}");
            }
            assert!(all[0][0] + all[0][2] <= all[1][0] && all[2..].is_sorted_by(|a, b| a[0] + a[2] <= b[0]), "{all:?} in {size:?}");
        }
    }
}
