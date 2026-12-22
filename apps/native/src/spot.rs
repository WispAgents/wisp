//! Where you are in a task's conversation: kept when you leave it, held while you open what a step printed, and one
//! press from its end when you've scrolled away.

use std::collections::BTreeMap;

use rune::{ScrollAnchor, ScrollPos, ScrollSource, Tx};

use crate::state::{App, Page};

/// How near the end still counts as being at it.
const NEAR: f32 = 48.0;

#[derive(Default)]
pub struct Spot {
    /// where you were in each task you left before its end
    kept: BTreeMap<String, ScrollAnchor>,
    /// the task just opened, to put back where it was
    back: Option<String>,
    /// you opened something: what follows it may not push it out of sight
    pub still: bool,
    /// far enough from the end to be offered the way back
    pub away: bool,
}

/// The conversation's own scroll box, and the list in it.
#[must_use]
pub fn feed(id: &str) -> String {
    format!("feed-{id}")
}

impl Spot {
    /// Another page: the task it shows, if any, comes back where you left it.
    pub fn open(&mut self, page: &Page) {
        (self.still, self.away) = (false, false);
        self.back = match page {
            Page::Task(id) if self.kept.contains_key(id) => Some(id.clone()),
            _ => None,
        };
    }
}

impl App {
    /// The conversation moved, or was drawn for the first time. Runs on every frame of a scroll: it draws nothing
    /// unless the way back to the end comes or goes.
    pub fn scrolled(&mut self, id: &str, at: ScrollPos, tx: &mut Tx) {
        if let Some(back) = self.spot.back.take_if(|b| b == id) {
            if let Some(a) = self.spot.kept.get(&back) {
                self.spot.still = true;
                tx.scroll_to_anchor(a.clone());
            }
            return;
        }
        let left = at.max[1] - at.offset[1];
        let by_hand = matches!(at.source, ScrollSource::Direct | ScrollSource::Momentum | ScrollSource::EdgeReturn);
        if by_hand {
            self.lit = None;
        }
        let away = left > at.viewport[1] * 0.5;
        if left <= NEAR {
            self.spot.kept.remove(id);
        } else {
            let of = id.to_owned();
            tx.read_anchor(format!("{}/turns", feed(id)), move |s: &mut Self, a, tx| {
                tx.live_only();
                if let Some((key, off)) = a {
                    s.spot.kept.insert(of, ScrollAnchor::new(key, f64::from(off)));
                }
            });
        }
        let still = self.spot.still && !(by_hand && left <= NEAR);
        if (self.spot.away, self.spot.still) == (away, still) {
            tx.live_only();
        }
        (self.spot.away, self.spot.still) = (away, still);
    }

    /// Back to the end, and along with what comes next.
    pub fn latest(&mut self, id: &str, tx: &mut Tx) {
        (self.spot.still, self.spot.away) = (false, false);
        self.spot.kept.remove(id);
        tx.scroll_to_bottom(feed(id));
    }
}
