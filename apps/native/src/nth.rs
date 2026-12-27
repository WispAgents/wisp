//! ⌘1 to ⌘9: the first tasks of the sidebar, top to bottom. Holding ⌘ writes each one's number on it. With ⌥ the same goes
//! for those side by side.

use crate::sys::Instant;
use std::time::Duration;

use rune::Mods;

use crate::state::{App, Page, Side};
use crate::tiles::ids;

/// How many have a key.
const MOST: usize = 9;
/// ⌘ held shorter than this is another key's: nothing is shown.
const HELD: Duration = Duration::from_millis(250);

impl App {
    /// The tasks of the sidebar as they're listed: what's folded away isn't among them.
    pub fn listed(&self) -> impl Iterator<Item = &String> {
        self.side.iter().filter_map(|x| if let Side::Task(id) = x { Some(id) } else { None })
    }

    /// Opens the task that many places down, the first at 0. With fewer tasks, nothing.
    pub fn go_nth(&mut self, n: usize) {
        let id = self.listed().nth(n).cloned();
        if let Some(id) = id {
            self.go(Page::Task(id));
        }
    }

    /// The keys held changed.
    pub fn hold(&mut self, m: Mods) {
        // where ⌘ is Control both are said; on a Mac they're two keys
        let ours = m.cmd && !m.shift && !(m.ctrl && m.logo) && (!m.alt || self.tiled());
        if !ours {
            (self.nav.held, self.nav.numbers) = (None, false);
        } else if self.nav.held.is_none_or(|h| h.1 != m.alt) {
            (self.nav.held, self.nav.numbers) = (Some((Instant::now(), m.alt)), false);
            self.link.wake_ms(u64::try_from(HELD.as_millis()).unwrap_or(250) + 5);
        }
    }

    /// Held long enough for the numbers to show.
    pub fn numbers_waited(&mut self) -> bool {
        let now = !self.nav.numbers && self.nav.held.is_some_and(|h| h.0.elapsed() >= HELD);
        self.nav.numbers |= now;
        now
    }

    /// The number that row of the sidebar shows now, if any.
    #[must_use]
    pub fn number_of(&self, row: usize) -> Option<usize> {
        if !self.nav.numbers || self.nav.held.is_some_and(|h| h.1) || !matches!(self.side.get(row), Some(Side::Task(_))) {
            return None;
        }
        let n = self.side[..=row].iter().filter(|x| matches!(x, Side::Task(_))).count();
        (n <= MOST).then_some(n)
    }

    /// The number one of those side by side shows now, if any.
    #[must_use]
    pub fn number_in(&self, tile: &str) -> Option<usize> {
        let shows = self.nav.numbers && self.nav.held.is_some_and(|h| h.1);
        shows.then(|| ids(&self.tiles.cols).iter().position(|x| *x == tile))?.map(|i| i + 1)
    }
}

#[cfg(test)]
mod tests {
    use rune::Mods;
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::state::{App, Page, Side};

    fn app(n: usize) -> App {
        let mut a = App::with(Link::offline());
        let rows = (0..n)
            .map(|i| {
                let id = format!("t{i}");
                let project = if i % 2 == 0 { "web" } else { "api" };
                let v = json!({ "id": id, "title": id, "state": "review", "project": project, "updated_at": 100 - i });
                Row { e: "session".to_owned(), id, v }
            })
            .collect();
        a.hear(vec![News::Snapshot("list".to_owned(), rows)]);
        a
    }

    #[test]
    fn a_number_opens_the_task_at_that_place_whatever_its_project() {
        let mut a = app(12);
        let ids: Vec<String> = a.listed().cloned().collect();
        assert_eq!(ids.len(), 12);
        a.go_nth(0);
        assert_eq!(a.page, Page::Task(ids[0].clone()));
        a.go_nth(8);
        assert_eq!(a.page, Page::Task(ids[8].clone()));
        // no such place: you stay
        a.go_nth(40);
        assert_eq!(a.page, Page::Task(ids[8].clone()));
    }

    #[test]
    fn what_is_folded_away_has_no_number() {
        let mut a = app(4);
        let Some(Side::Project(first)) = a.side.first().cloned() else { panic!("no project leads") };
        let next = a.listed().nth(2).cloned();
        a.fold_project(&first);
        assert_eq!(a.listed().next().cloned(), next);
        a.go_nth(0);
        assert_eq!(Some(a.page.clone()), next.map(Page::Task));
    }

    #[test]
    fn the_numbers_show_while_command_is_held_and_count_tasks_alone() {
        let mut a = app(12);
        let cmd = Mods { cmd: true, ..Mods::default() };
        a.hold(cmd);
        assert!(!a.numbers_waited(), "a quick key shows nothing");
        std::thread::sleep(super::HELD);
        assert!(a.numbers_waited());
        let shown: Vec<usize> = (0..a.side.len()).filter_map(|i| a.number_of(i)).collect();
        assert_eq!(shown, (1..=9).collect::<Vec<_>>());
        // the row that says 3 is the one ⌘3 opens
        let row = (0..a.side.len()).find(|i| a.number_of(*i) == Some(3)).expect("a third");
        let Side::Task(id) = a.side[row].clone() else { panic!("a heading has a number") };
        a.go_nth(2);
        assert_eq!(a.page, Page::Task(id));
        a.hold(Mods { shift: true, ..cmd });
        assert_eq!(a.number_of(row), None, "with another key it's another shortcut");
        a.hold(cmd);
        a.hold(Mods::default());
        assert!(!a.numbers_waited());
    }
}
