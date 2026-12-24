//! Looking closer at a picture: two fingers, the wheel with Ctrl or a double tap, then dragged about. Not looked closer
//! at, a swipe goes to the next one and one down puts it away.

use crate::state::App;

/// The closest it goes: four times what fits.
const MOST: f32 = 4.0;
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

impl Near {
    #[must_use]
    pub fn k(&self) -> f32 {
        1.0 + self.more
    }

    /// Closer or further by `by`, with what's under `p` (from the middle) staying there.
    fn by(&mut self, by: f32, p: [f32; 2]) {
        let was = self.k();
        self.more = (was * by).clamp(1.0, MOST) - 1.0;
        let k = self.k() / was;
        self.at = [p[0] - (p[0] - self.at[0]) * k, p[1] - (p[1] - self.at[1]) * k];
    }

    /// Never past its own edges: `whole` is its size at one time, in this `room`.
    fn hold(&mut self, whole: [f32; 2], room: [f32; 2]) {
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
    pub fn near_in(&self, whole: [f32; 2], room: [f32; 2]) -> Near {
        let mut n = self.near();
        n.hold(whole, room);
        n
    }

    pub fn closer(&mut self, by: f32, p: [f32; 2], whole: [f32; 2], room: [f32; 2]) {
        let mut n = self.near();
        n.by(by, p);
        n.hold(whole, room);
        self.near = n;
    }

    /// Twice pressed: closer where it was, or whole again.
    pub fn twice(&mut self, p: [f32; 2], whole: [f32; 2], room: [f32; 2]) {
        let k = self.near().k();
        self.closer(if k > 1.0 { 1.0 / k } else { 2.5 }, p, whole, room);
    }

    pub fn hold_pic(&mut self) {
        let mut n = self.near();
        n.from = n.at;
        self.near = n;
    }

    pub fn drag_pic(&mut self, d: [f32; 2], whole: [f32; 2], room: [f32; 2]) {
        let mut n = self.near();
        n.at = [n.from[0] + d[0], n.from[1] + d[1]];
        n.hold(whole, room);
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
    use super::Near;

    #[test]
    fn what_is_under_the_fingers_stays_under_them() {
        let mut n = Near::default();
        n.by(2.0, [50.0, -20.0]);
        assert_eq!((n.k(), n.at), (2.0, [-50.0, 20.0]));
        n.by(0.5, [50.0, -20.0]);
        assert_eq!((n.k(), n.at), (1.0, [0.0, 0.0]));
        n.by(100.0, [0.0, 0.0]);
        assert!((n.k() - super::MOST).abs() < 0.001);
    }

    #[test]
    fn it_is_never_dragged_off_the_screen() {
        let mut n = Near { more: 1.0, at: [900.0, 900.0], ..Near::default() };
        // 300 by 100 in 390 by 700: at two times it's wider than the room, not taller
        n.hold([300.0, 100.0], [390.0, 700.0]);
        assert_eq!(n.at, [105.0, 0.0]);
    }
}
