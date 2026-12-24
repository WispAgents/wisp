//! Looking closer at a picture: two fingers, the wheel, the keys, its buttons or a double tap, then dragged or scrolled
//! about. Not looked closer at, a swipe goes to the next one and one down puts it away.

use crate::state::App;

/// The closest any goes at least: four times what fits.
const MOST: f32 = 4.0;
/// What a double tap does at least.
const TWICE: f32 = 2.5;
/// One press of a button or a key, and one notch of a wheel.
const STEP: f32 = 1.5;
const NOTCH: f32 = 1.2;
/// How far a finger goes before it's a swipe.
const SWIPE: f32 = 60.0;

/// How close the open picture is, and how far it was dragged from the middle.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Near {
    /// the picture this is about: another one begins whole
    of: String,
    /// over what fits: 0 is one time that
    more: f32,
    pub at: [f32; 2],
    from: [f32; 2],
}

/// The open picture as it's laid out: its size when all of it is seen, the room it has, and how much of its real size
/// that is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Frame {
    pub whole: [f32; 2],
    pub room: [f32; 2],
    pub fit: f32,
}

impl Frame {
    /// The closest it goes: twice its real size at least, so the words of a long page can be read.
    fn most(&self) -> f32 {
        if self.fit > 0.0 { MOST.max(2.0 / self.fit) } else { MOST }
    }

    /// Where a double tap goes: a long page fills the width, never past its real size for it.
    fn twice(&self) -> f32 {
        if self.fit <= 0.0 || self.whole[0] <= 0.0 {
            return TWICE;
        }
        TWICE.max((self.room[0] / self.whole[0]).min(1.0 / self.fit))
    }
}

impl Near {
    #[must_use]
    pub fn k(&self) -> f32 {
        1.0 + self.more
    }

    /// Closer or further by `by`, with what's under `p` (from the middle) staying there.
    fn by(&mut self, by: f32, p: [f32; 2], most: f32) {
        let was = self.k();
        self.more = (was * by).clamp(1.0, most) - 1.0;
        let k = self.k() / was;
        self.at = [p[0] - (p[0] - self.at[0]) * k, p[1] - (p[1] - self.at[1]) * k];
    }

    /// Never past its own edges, nor closer than it goes.
    fn hold(&mut self, f: &Frame) {
        let (whole, room) = (f.whole, f.room);
        self.more = self.more.min(f.most() - 1.0);
        for i in 0..2 {
            let over = ((whole[i] * self.k() - room[i]) / 2.0).max(0.0);
            self.at[i] = self.at[i].clamp(-over, over);
        }
    }
}

impl App {
    /// How the open picture is looked at now.
    #[must_use]
    pub fn near(&self) -> Near {
        let of = self.zoom.clone().unwrap_or_default();
        if self.near.of == of { self.near.clone() } else { Near { of, ..Near::default() } }
    }

    /// The same, in the room there is now: the phone may have been turned since.
    #[must_use]
    pub fn near_in(&self, f: &Frame) -> Near {
        let mut n = self.near();
        n.hold(f);
        n
    }

    pub fn closer(&mut self, by: f32, p: [f32; 2], f: &Frame) {
        let mut n = self.near_in(f);
        n.by(by, p, f.most());
        n.hold(f);
        self.near = n;
    }

    /// Twice pressed: closer where it was, or whole again.
    pub fn twice(&mut self, p: [f32; 2], f: &Frame) {
        let k = self.near_in(f).k();
        self.closer(if k > 1.0 { 1.0 / k } else { f.twice() }, p, f);
    }

    /// A step closer or further from its middle, by a button or a key; none is all of it again.
    pub fn step_pic(&mut self, by: i32) {
        let f = self.framed.get();
        let k = self.near_in(&f).k();
        self.closer(if by == 0 { 1.0 / k } else { STEP.powi(by) }, [0.0, 0.0], &f);
    }

    /// The size keys: the open picture's, else everything's.
    pub fn size_key(&mut self, by: i32) {
        if self.zoom.is_some() { self.step_pic(by) } else { self.larger(by) }
    }

    /// A mouse's wheel goes closer where the pointer is; two fingers, on a trackpad or the screen, move it about.
    pub fn wheel_pic(&mut self, e: &rune::WheelEvent, p: [f32; 2], f: &Frame) {
        if e.precise || e.touch || e.dy == 0.0 {
            let mut n = self.near_in(f);
            n.at = [n.at[0] + e.dx, n.at[1] + e.dy];
            n.hold(f);
            self.near = n;
        } else {
            let notches = e.ticks.unwrap_or(e.dy.signum()).clamp(-4.0, 4.0);
            self.closer(NOTCH.powf(notches), p, f);
        }
    }

    pub fn hold_pic(&mut self) {
        let mut n = self.near();
        n.from = n.at;
        self.near = n;
    }

    pub fn drag_pic(&mut self, d: [f32; 2], f: &Frame) {
        let mut n = self.near();
        n.at = [n.from[0] + d[0], n.from[1] + d[1]];
        n.hold(f);
        self.near = n;
    }

    /// Let go after a swipe over a whole one: the next, the one before, or away with it.
    pub fn swiped_pic(&mut self, [dx, dy]: [f32; 2]) {
        if self.near().k() > 1.0 {
            return;
        }
        if dx.abs() > SWIPE && dx.abs() > dy.abs() {
            self.next_pic(if dx < 0.0 { 1 } else { -1 });
        } else if dy > SWIPE {
            self.zoom = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Near};

    #[test]
    fn what_is_under_the_fingers_stays_under_them() {
        let mut n = Near::default();
        n.by(2.0, [50.0, -20.0], 4.0);
        assert_eq!((n.k(), n.at), (2.0, [-50.0, 20.0]));
        n.by(0.5, [50.0, -20.0], 4.0);
        assert_eq!((n.k(), n.at), (1.0, [0.0, 0.0]));
        n.by(100.0, [0.0, 0.0], 4.0);
        assert!((n.k() - 4.0).abs() < 0.001);
    }

    #[test]
    fn it_is_never_dragged_off_the_screen() {
        let mut n = Near { more: 1.0, at: [900.0, 900.0], ..Near::default() };
        // 300 by 100 in 390 by 700: at two times it's wider than the room, not taller
        n.hold(&Frame { whole: [300.0, 100.0], room: [390.0, 700.0], fit: 1.0 });
        assert_eq!(n.at, [105.0, 0.0]);
    }

    #[test]
    fn a_long_page_goes_close_enough_to_be_read() {
        // 1,000 by 14,000 in a laptop's window: all of it is 50 wide
        let f = Frame { whole: [50.0, 700.0], room: [1200.0, 700.0], fit: 0.05 };
        assert!((f.twice() - 20.0).abs() < 0.01, "a double click is its real size: {}", f.twice());
        assert!((f.most() - 40.0).abs() < 0.01, "{}", f.most());
        // on a phone it fills the width, and an everyday picture is as it was
        let f = Frame { room: [366.0, 700.0], ..f };
        assert!((f.twice() - 7.32).abs() < 0.01, "{}", f.twice());
        let f = Frame { whole: [1200.0, 675.0], room: [1200.0, 700.0], fit: 0.8 };
        assert!((f.twice() - 2.5).abs() < 0.01 && (f.most() - 4.0).abs() < 0.01);
    }
}
