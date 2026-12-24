//! ⌃Tab: a tap goes to the task you were on before, and holding Control shows the last ones to step through, as an
//! operating system's own switcher does.

use crate::sys::Instant;
use std::time::Duration;

use rune::{KeyEvent, Mods, Tx};

use crate::state::{App, Page};

/// How many tasks it steps through.
const MOST: usize = 9;
/// A tap shorter than this shows nothing.
const HELD: Duration = Duration::from_millis(170);

#[derive(Debug)]
pub struct Flip {
    pub list: Vec<String>,
    pub at: usize,
    since: Instant,
    pub shown: bool,
}

/// This one first, the others after it as they were.
pub fn visit(list: &mut Vec<String>, id: &str) {
    list.retain(|x| x != id);
    list.insert(0, id.to_owned());
    list.truncate(MOST * 2);
}

/// Where one more Tab goes, round and round.
#[must_use]
pub fn next(at: usize, n: usize, back: bool) -> usize {
    if n == 0 {
        0
    } else if back {
        (at + n - 1) % n
    } else {
        (at + 1) % n
    }
}

impl App {
    /// The last tasks you were on, the newest first; the one on the screen leads if there is one.
    fn last_ones(&self) -> Vec<String> {
        let here = |id: &&String| self.task(id).is_some_and(|t| !wisp_view::sections::truthy(t, "archived"));
        self.visited.iter().filter(here).take(MOST).cloned().collect()
    }

    /// ⌃Tab, and ⌃⇧Tab the other way.
    pub fn flip_key(&mut self, e: &KeyEvent) {
        if let Some(f) = &mut self.flip {
            f.at = next(f.at, f.list.len(), e.mods.shift);
            f.shown = true;
            return;
        }
        let list = self.last_ones();
        let on = matches!(&self.page, Page::Task(id) if list.first() == Some(id));
        if list.len() < usize::from(on) + 1 {
            return;
        }
        let at = if e.mods.shift { list.len() - 1 } else { usize::from(on) };
        self.flip = Some(Flip { list, at, since: Instant::now(), shown: false });
        self.link.wake_ms(u64::try_from(HELD.as_millis()).unwrap_or(170) + 5);
    }

    /// Held long enough to be shown.
    pub fn flip_waited(&mut self) -> bool {
        let Some(f) = &mut self.flip else { return false };
        let now = !f.shown && f.since.elapsed() >= HELD;
        f.shown |= now;
        now
    }

    pub fn flip_to(&mut self, i: usize) {
        let Some(id) = self.flip.take().and_then(|f| f.list.get(i).cloned()) else { return };
        self.go(Page::Task(id));
    }
}

/// Letting go of Control goes to the one it stands on.
pub fn mods(s: &mut App, m: Mods, _: &mut Tx) {
    if !m.ctrl
        && let Some(f) = &s.flip
    {
        s.flip_to(f.at);
    }
}

#[cfg(test)]
mod tests {
    use super::{next, visit};

    #[test]
    fn the_last_one_leads_and_each_is_there_once() {
        let mut l = Vec::new();
        for x in ["a", "b", "c", "a"] {
            visit(&mut l, x);
        }
        assert_eq!(l, ["a", "c", "b"]);
        assert_eq!([next(1, 3, false), next(2, 3, false), next(0, 3, true)], [2, 0, 2]);
    }
}
