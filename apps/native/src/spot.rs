//! Where you are in a task's conversation: kept when you leave it, held while you open what a step printed, and one
//! press from its end when you've scrolled away.

use std::collections::BTreeMap;

use rune::{ScrollAnchor, ScrollPos, ScrollSource, Tx};
use serde_json::{Value, json};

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

/// How many tasks' places outlive the app.
const PLACES: usize = 100;

impl Spot {
    /// The places as they're written down.
    #[must_use]
    pub fn places(&self) -> Value {
        // a task's id starts with when it was made: the newest ones stay
        let all = self.kept.iter().rev().take(PLACES);
        all.map(|(id, a)| (id.clone(), json!([a.key, a.local_offset]))).collect::<serde_json::Map<_, _>>().into()
    }

    /// The same, when the app opens again.
    pub fn take_up(&mut self, v: &Value) {
        let one = |v: &Value| Some(ScrollAnchor::new(v.get(0)?.as_str()?, v.get(1)?.as_f64()?));
        self.kept = v.as_object().into_iter().flatten().filter_map(|(id, v)| Some((id.clone(), one(v)?))).collect();
    }

    /// You've gone up in it: what comes next doesn't take you along.
    #[must_use]
    pub fn stays(&self, id: &str) -> bool {
        self.kept.contains_key(id)
    }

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
        } else if by_hand || self.spot.still || self.spot.kept.contains_key(id) {
            // a keyboard that came up or a picture that arrived is no place you went to

            let of = id.to_owned();
            tx.read_anchor(format!("{}/turns", feed(id)), move |s: &mut Self, a, tx| {
                tx.live_only();
                if let Some((key, off)) = a {
                    s.spot.kept.insert(of, ScrollAnchor::from_viewport_offset(key, f64::from(off)));
                }
            });
        }
        let still = self.spot.still && !(by_hand && left <= NEAR);
        if (self.spot.away, self.spot.still) == (away, still) {
            tx.live_only();
        }
        (self.spot.away, self.spot.still) = (away, still);
    }

    /// The same for a task beside the one you're in: only where you are in it is kept, for when you go to it.
    pub fn scrolled_by(&mut self, id: &str, at: ScrollPos, tx: &mut Tx) {
        tx.live_only();
        if at.max[1] - at.offset[1] <= NEAR {
            self.spot.kept.remove(id);
        } else if matches!(at.source, ScrollSource::Direct | ScrollSource::Momentum | ScrollSource::EdgeReturn) {
            let of = id.to_owned();
            tx.read_anchor(format!("{}/turns", feed(id)), move |s: &mut Self, a, _| {
                if let Some((key, off)) = a {
                    s.spot.kept.insert(of, ScrollAnchor::from_viewport_offset(key, f64::from(off)));
                }
            });
        }
    }

    /// Back to the end, and along with what comes next.
    pub fn latest(&mut self, id: &str, tx: &mut Tx) {
        (self.spot.still, self.spot.away) = (false, false);
        self.spot.kept.remove(id);
        tx.scroll_to_bottom(feed(id));
    }
}

#[cfg(test)]
mod tests {
    use rune::ScrollAnchor;

    use super::Spot;

    #[test]
    fn a_place_in_a_task_outlives_the_app() {
        let mut was = Spot::default();
        was.kept.insert("t1".to_owned(), ScrollAnchor::new("turn-4", 12.5));
        let mut now = Spot::default();
        now.take_up(&was.places());
        assert_eq!(now.kept.get("t1").map(|a| (a.key.as_str(), a.local_offset)), Some(("turn-4", 12.5)));
        now.take_up(&serde_json::json!({ "t2": "no" }));
        assert!(now.kept.is_empty());
    }
}
