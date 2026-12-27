//! The tasks a restart of wisp cut off, asked about once: carry on with them, or not now.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use crate::state::App;
use crate::sys::Instant;
use crate::ui::home;

/// How long the card still says what it set going.
const SAID: Duration = Duration::from_secs(4);

#[derive(Default)]
pub struct Cut {
    /// the tasks you said "Not now" to, each with when the run that was cut off began: another restart asks again
    pub answered: BTreeMap<String, i64>,
    /// the ones you carried on with, and until when that's said
    going: Option<(Vec<String>, Instant)>,
    /// its list shows every one
    pub all: bool,
}

fn began(t: &Value) -> i64 {
    t.get("startedAt").and_then(Value::as_i64).unwrap_or(0)
}

impl App {
    /// The tasks the card names, and whether they were just set going.
    #[must_use]
    pub fn cut_card(&self) -> Option<(Vec<String>, bool)> {
        if self.solo {
            return None;
        }
        let left = self.cut_left();
        if !left.is_empty() {
            return Some((left, false));
        }
        self.cut.going.as_ref().map(|g| (g.0.clone(), true))
    }

    fn cut_left(&self) -> Vec<String> {
        let asks = |id: &&String| {
            self.task(id).is_some_and(|t| home::cut(t) && self.cut.answered.get(*id) != Some(&began(t))) && !self.is_trying(id)
        };
        self.need.iter().filter(asks).cloned().collect()
    }

    /// One that's refused is asked about again.
    pub fn carry_all_on(&mut self) {
        let ids = self.cut_left();
        for id in &ids {
            self.carry_on(id);
        }
        self.cut.all = false;
        self.cut.going = Some((ids, Instant::now() + SAID));
        self.link.wake_in(SAID.as_secs());
    }

    pub fn not_now(&mut self) {
        (self.cut.going, self.cut.all) = (None, false);
        let ids = self.cut_left();
        let rows = &self.tasks.rows;
        let run = |id: &String| rows.get(id).filter(|t| home::cut(t)).map(began);
        self.cut.answered.retain(|id, at| run(id) == Some(*at));
        self.cut.answered.extend(ids.into_iter().filter_map(|id| run(&id).map(|at| (id, at))));
    }

    /// Whether what it set going has now been said long enough.
    pub(crate) fn cut_gone(&mut self) -> bool {
        self.cut.going.take_if(|g| g.1 <= Instant::now()).is_some()
    }
}
