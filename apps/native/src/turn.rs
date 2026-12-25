//! The half turn of what's at work (ADR-0240): every mark in sight turns over together, 0.6 s every 2.4 s, and rests in
//! between. Its angle is one number they all read, moved by a timer that runs only while one is in sight: the page isn't
//! made again for it, and nothing at all is drawn while they rest.

use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rune::{Cx, Live};

use crate::state::App;
use crate::sys::Instant;

/// From one turn to the next, how long one takes, and how long each picture of it stays.
const EVERY: Duration = Duration::from_millis(2400);
const TAKES: Duration = Duration::from_millis(600);
const STEP: Duration = Duration::from_millis(16);

#[derive(Default)]
struct Beat {
    on: bool,
    going: bool,
    /// turned over: the other half is the full one
    over: bool,
    next: Option<Instant>,
    began: Option<Instant>,
}

#[derive(Clone)]
struct Turn {
    angle: Live<f32>,
    beat: Arc<Mutex<Beat>>,
}

thread_local! {
    static TURN: RefCell<Turn> = RefCell::new(Turn { angle: Live::new(0.0), beat: Arc::default() });
    static SEEN: Cell<bool> = const { Cell::new(false) };
}

/// Slow, fast, slow.
fn eased(x: f32) -> f32 {
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (2.0 - 2.0 * x).powi(3) / 2.0 }
}

impl Turn {
    fn beat(&self) -> std::sync::MutexGuard<'_, Beat> {
        self.beat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Moves it on, and says how long to wait before the next time. None: it stopped, and never halfway through a turn.
    fn tick(&self, now: Instant) -> Option<Duration> {
        let mut b = self.beat();
        if b.began.is_none() && !b.on {
            (b.going, b.next) = (false, None);
            return None;
        }
        if b.began.is_none() {
            let next = *b.next.get_or_insert(now + EVERY.saturating_sub(TAKES));
            if now < next {
                return Some(next - now);
            }
            (b.began, b.next) = (Some(now), None);
        }
        let gone = b.began.map_or(TAKES, |at| now - at);
        let from = if b.over { PI } else { 0.0 };
        if gone < TAKES {
            self.angle.set(from + PI * eased(gone.as_secs_f32() / TAKES.as_secs_f32()));
            return Some(STEP);
        }
        b.over = !b.over;
        b.began = None;
        self.angle.set(if b.over { PI } else { 0.0 });
        // a computer that slept turns once when it wakes, not once for each it missed
        let rest = EVERY.saturating_sub(gone).max(STEP);
        b.next = Some(now + rest);
        Some(rest)
    }

    fn run(&self, on: bool) {
        let starts = {
            let mut b = self.beat();
            b.on = on;
            let starts = on && !b.going;
            b.going |= starts;
            starts
        };
        if starts {
            go_on(self.clone());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn go_on(t: Turn) {
    std::thread::spawn(move || {
        while let Some(wait) = t.tick(Instant::now()) {
            std::thread::sleep(wait);
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn go_on(t: Turn) {
    if let Some(wait) = t.tick(Instant::now()) {
        crate::net::later(u64::try_from(wait.as_millis()).unwrap_or(16), move || go_on(t));
    }
}

/// The angle a mark is drawn at. Asking for it says one is in sight.
#[must_use]
pub fn angle() -> Live<f32> {
    SEEN.set(true);
    TURN.with_borrow(|t| t.angle.clone())
}

/// The page is about to be made.
pub fn begin() {
    SEEN.set(false);
}

/// It's made: they turn if one is in it, and someone is looking who didn't ask for less motion.
pub fn end(cx: &Cx<App>) {
    let on = SEEN.get() && cx.window_focused() && !cx.system_reduced_motion();
    TURN.with_borrow(|t| t.run(on));
}

/// Whether they turn now.
#[must_use]
pub fn turning() -> bool {
    TURN.with_borrow(|t| t.beat().on)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still() -> Turn {
        Turn { angle: Live::new(0.0), beat: Arc::default() }
    }

    #[test]
    fn it_rests_turns_over_and_rests() {
        let (t, start) = (still(), Instant::now());
        t.beat().on = true;
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(t.tick(start), Some(Duration::from_millis(1800)), "nothing to draw until it turns");
        assert!(t.angle.get().abs() < 1e-6);
        assert_eq!(t.tick(at(1800)), Some(STEP));
        t.tick(at(2100));
        assert!((t.angle.get() - PI / 2.0).abs() < 1e-3, "halfway through");
        assert_eq!(t.tick(at(2400)), Some(Duration::from_millis(1800)));
        assert!((t.angle.get() - PI).abs() < 1e-6, "the other half is full");
        t.tick(at(4200));
        t.tick(at(4800));
        assert!(t.angle.get().abs() < 1e-6, "and back");
    }

    #[test]
    fn it_never_stops_halfway() {
        let (t, start) = (still(), Instant::now());
        t.beat().on = true;
        t.tick(start);
        t.tick(start + Duration::from_millis(1800));
        t.beat().on = false;
        assert_eq!(t.tick(start + Duration::from_millis(2000)), Some(STEP), "it finishes the turn");
        t.tick(start + Duration::from_millis(2400));
        assert_eq!(t.tick(start + Duration::from_millis(4200)), None);
        assert!((t.angle.get() - PI).abs() < 1e-6);
    }
}
