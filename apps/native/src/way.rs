//! The way back on a phone: Android's Back, and a swipe from an iPhone's left edge. What's open goes first, then you're on
//! the page you came from, as in every app there. A browser has its own Back (`route.rs`).

use rune::{Key, KeyEvent, Mods, Tx};

use crate::state::{App, Page};

/// How far back it goes.
const FAR: usize = 30;

impl App {
    /// The page you leave is one to come back to.
    pub(crate) fn left_page(&mut self) {
        if matches!(self.page, Page::Launch(_)) {
            return; // it's gone once its sandbox is up
        }
        self.way.push(self.page.clone());
        if self.way.len() > FAR {
            self.way.remove(0);
        }
    }

    /// Something is over the page, or beside it: what Escape would put away.
    pub(crate) fn covered(&self) -> bool {
        self.watching.is_some()
            || self.zoom.is_some()
            || self.pop.is_some()
            || self.change.open.is_some()
            || !self.lens.offers.is_empty()
            || self.listening().is_some()
            || self.back.is_some()
            || self.seek.is_some()
            || self.designing()
            || self.panel.writing.is_some()
            || self.panel.commit.is_some()
            || self.panel.file.is_some()
            || self.panel.wide
            || self.panel.tab.is_some()
            || self.panel.activity && self.narrow.get()
            || self.drawer
            || self.flip.is_some()
            || self.suggest.is_some()
            || self.find.is_some()
            || self.ask.is_some()
            || self.sheet.is_some()
            || self.login.is_some()
            || self.keys_of.is_some()
            || self.card.is_some()
    }

    /// Whether Back does something here. Where it doesn't it's the system's, which shows what's behind the app.
    #[must_use]
    pub fn goes_back(&self) -> bool {
        self.menu.is_some() || self.covered() || self.page != Page::New || (self.pocket.open && !self.pocket.list.is_empty())
    }

    pub fn step_back(&mut self, tx: &mut Tx) -> bool {
        if self.menu.is_some() {
            if self.menu_in.pop().is_none() {
                self.menu_does(None, tx);
            }
            return true;
        }
        if self.pocket.open && !self.pocket.list.is_empty() {
            self.pocket.open = false;
            return true;
        }
        if self.covered() {
            return crate::on_key(self, &KeyEvent { key: Key::Escape, mods: Mods::default() }, tx);
        }
        // one that was settled or deleted since has no page to show
        while let Some(p) = self.way.pop() {
            let there = !matches!(&p, Page::Task(id) if self.task(id).is_none());
            if there && p != self.page {
                self.go(p);
                self.way.pop();
                return true;
            }
        }
        let away = self.page != Page::New;
        if away {
            self.go(Page::New);
            self.way.clear();
        }
        away
    }

    /// An iPhone has no Back of its own: on the first page the swipe brings the list in.
    pub fn swiped_back(&mut self, tx: &mut Tx) {
        if !self.step_back(tx) {
            self.drawer = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use rune::{BackGestureEvent, Env, Runtime};
    use serde_json::json;

    use crate::state::{App, Page};

    fn at_work() -> Runtime<App> {
        let mut a = App::at("http://127.0.0.1:9");
        a.loaded = true;
        for id in ["a", "b"] {
            a.tasks.rows.insert(id.to_owned(), json!({ "id": id, "title": id, "state": "review" }));
        }
        let mut rt = Runtime::new(a, crate::ui::view, (390.0, 844.0), Env::default());
        rt.frame(0.0);
        rt
    }

    fn back(rt: &mut Runtime<App>, at: f64) -> bool {
        rt.frame(at);
        rt.back_gesture(BackGestureEvent::Committed)
    }

    #[test]
    fn back_closes_what_is_open_then_goes_where_you_came_from() {
        let mut rt = at_work();
        rt.update(|s, _| s.go(Page::Crew));
        rt.update(|s, _| s.go(Page::Task("a".to_owned())));
        rt.update(|s, _| s.drawer = true);
        assert!(back(&mut rt, 0.1));
        assert!(!rt.state.drawer && rt.state.page == Page::Task("a".to_owned()), "the list first");
        assert!(back(&mut rt, 0.2));
        assert_eq!(rt.state.page, Page::Crew);
        assert!(back(&mut rt, 0.3));
        assert_eq!(rt.state.page, Page::New);
        rt.frame(0.4);
        assert!(!rt.state.goes_back(), "and then it's the system's");
    }

    #[test]
    fn back_closes_whatever_is_over_the_page() {
        type Case = (&'static str, fn(&mut App, &mut rune::Tx), fn(&App) -> bool);
        let open: [Case; 5] = [
            ("a box over the page", |s, _| s.card = Some(crate::ui::Card::Phone), |s| s.card.is_some()),
            ("a list over the box", |s, tx| s.open_pop(crate::state::Pop::Plus, tx), |s| s.pop.is_some()),
            ("search", |s, tx| s.open_find(tx), |s| s.find.is_some()),
            ("a question", |s, _| s.ask = Some(crate::menus::Ask::Delete("a".to_owned())), |s| s.ask.is_some()),
            ("the computers", |s, _| s.pocket.open = true, |s| s.pocket.open),
        ];
        for (what, does, is) in open {
            let mut rt = at_work();
            rt.update(|s, _| {
                s.pocket.list.push(json!({ "id": "x" }));
                s.go(Page::Crew);
            });
            rt.update(does);
            assert!(is(&rt.state), "{what}");
            assert!(back(&mut rt, 0.1), "{what}");
            assert!(!is(&rt.state) && rt.state.page == Page::Crew, "{what} closes, the page stays");
        }
    }

    #[test]
    fn escape_clears_the_settings_search_before_it_leaves() {
        let mut rt = at_work();
        let escape = |s: &mut App, tx: &mut rune::Tx| {
            crate::on_key(s, &rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() }, tx);
        };
        rt.update(|s, _| {
            s.go(Page::Settings(crate::settings::Part::General));
            s.setting_q = rune::TextEdit::new("zoom");
        });
        rt.update(escape);
        assert!(in_settings(&rt.state) && rt.state.setting_q.text.is_empty());
        rt.update(escape);
        assert_eq!(rt.state.page, Page::New);
    }

    fn in_settings(s: &App) -> bool {
        matches!(s.page, Page::Settings(_))
    }

    #[test]
    fn a_letter_for_the_box_closes_the_list_over_it() {
        let mut rt = at_work();
        rt.update(|s, tx| s.open_pop(crate::state::Pop::Plus, tx));
        for w in ["q", "z"] {
            rt.update(|s, tx| {
                crate::on_key(s, &rune::KeyEvent { key: rune::Key::Text(w.to_owned()), mods: rune::Mods::default() }, tx);
            });
        }
        assert!(rt.state.pop.is_none());
    }

    #[test]
    fn back_skips_a_task_that_is_gone() {
        let mut rt = at_work();
        rt.update(|s, _| s.go(Page::Task("a".to_owned())));
        rt.update(|s, _| s.go(Page::Task("b".to_owned())));
        rt.update(|s, _| drop(s.tasks.rows.remove("a")));
        assert!(back(&mut rt, 0.1));
        assert_eq!(rt.state.page, Page::New);
    }
}
