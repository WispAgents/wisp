//! The single keys and what each does. Yours to change in Settings; a key means one thing.

use std::collections::BTreeMap;

use rune::Tx;

use crate::menus::Ask;
use crate::panel::Tab;
use crate::state::{App, Page};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    New,
    Home,
    Down,
    Up,
    Side,
    Write,
    Keys,
    Settle,
    Later,
    Rename,
    Menu,
    Panel,
    Changes,
    Preview,
}

pub struct Known {
    pub what: Do,
    pub id: &'static str,
    pub name: &'static str,
    pub key: &'static str,
    /// only with a task open
    pub task: bool,
}

const fn k(what: Do, id: &'static str, name: &'static str, key: &'static str, task: bool) -> Known {
    Known { what, id, name, key, task }
}

pub const KNOWN: [Known; 14] = [
    k(Do::New, "new", "New task", "n", false),
    k(Do::Home, "home", "Home", "h", false),
    k(Do::Down, "down", "Next task", "j", false),
    k(Do::Up, "up", "Previous task", "k", false),
    k(Do::Side, "side", "Show or hide the sidebar", "[", false),
    k(Do::Write, "write", "Write", "/", false),
    k(Do::Keys, "keys", "All the keys", "?", false),
    k(Do::Settle, "settle", "Settle", "e", true),
    k(Do::Later, "later", "Save for later", "l", true),
    k(Do::Rename, "rename", "Rename", "r", true),
    k(Do::Menu, "menu", "Everything it can do", "m", true),
    k(Do::Panel, "panel", "Show or hide the panel", "]", true),
    k(Do::Changes, "changes", "Changes", "d", true),
    k(Do::Preview, "preview", "Preview", "v", true),
];

/// The ones that are always the same.
pub const FIXED: [(&str, &str); 9] = [
    ("Search everything", "\u{2318}K"),
    ("Home", "\u{2318}1"),
    ("New task, while you type too", "\u{2318}N"),
    ("Show or hide the sidebar, while you type too", "\u{2318}B"),
    ("The shell, there and back", "\u{2303}`"),
    ("The task you were on before", "\u{2303}\u{21e5}"),
    ("What you sent before", "\u{2191}"),
    ("A new line", "\u{21e7}\u{21a9}"),
    ("Close what's open", "esc"),
];

/// The key an action has now: yours, or its own.
pub fn key_of<'a>(yours: &'a BTreeMap<String, String>, k: &Known) -> &'a str {
    yours.get(k.id).map_or(k.key, String::as_str)
}

/// What a typed character does.
#[must_use]
pub fn does(yours: &BTreeMap<String, String>, typed: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| key_of(yours, k) == typed)
}

/// As it's shown on a key.
#[must_use]
pub fn shown(key: &str) -> String {
    if key.is_empty() { "None".to_owned() } else { key.to_uppercase() }
}

impl App {
    pub fn key(&self, d: Do) -> String {
        KNOWN.iter().find(|k| k.what == d).map_or_else(String::new, |k| key_of(&self.keys, k).to_uppercase())
    }

    /// Gives an action this key. Another one that had it is left with none, and says so.
    pub fn bind(&mut self, id: &str, key: &str) {
        let had = does(&self.keys, key).filter(|k| k.id != id);
        if let Some(k) = had {
            self.keys.insert(k.id.to_owned(), String::new());
            self.say(format!("{} has no key now", k.name));
        }
        match KNOWN.iter().find(|k| k.id == id) {
            Some(k) if k.key == key => self.keys.remove(id),
            _ => self.keys.insert(id.to_owned(), key.to_owned()),
        };
        self.taking = None;
        self.keep();
    }

    /// Runs what a key means. False: nothing here.
    pub fn press_key(&mut self, typed: &str, tx: &mut Tx) -> bool {
        let Some(k) = does(&self.keys, typed) else { return false };
        let open = match &self.page {
            Page::Task(id) => Some(id.clone()),
            _ => None,
        };
        match (k.what, open) {
            (Do::New, _) => {
                self.go(Page::New);
                tx.focus("prompt", false);
            }
            (Do::Home, _) => self.go(Page::Home),
            (Do::Down, _) => self.step(1),
            (Do::Up, _) => self.step(-1),
            (Do::Side, _) => self.toggle_side(),
            (Do::Write, _) => tx.focus("prompt", false),
            (Do::Keys, _) => self.ask = Some(Ask::Keys),
            (Do::Settle, Some(id)) => self.settle(&id),
            (Do::Later, Some(id)) => self.back = if self.back.is_some() { None } else { Some(id) },
            (Do::Rename, Some(id)) => self.ask_rename(&id, tx),
            (Do::Menu, Some(id)) => self.open_task_menu(&id, "more", tx),
            (Do::Panel, Some(_)) => self.toggle_panel(),
            (Do::Changes, Some(id)) => {
                if self.panel.tab == Some(Tab::Changes) {
                    self.show(None);
                } else {
                    self.task_do(&id, "changes", tx);
                }
            }
            (Do::Preview, Some(id)) => self.task_do(&id, "preview", tx),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{Do, KNOWN, does};

    #[test]
    fn each_key_means_one_thing() {
        let keys: BTreeSet<_> = KNOWN.iter().map(|k| k.key).collect();
        assert_eq!(keys.len(), KNOWN.len());
    }

    #[test]
    fn a_key_you_gave_is_the_one_that_works() {
        let mut mine = BTreeMap::from([("settle".to_owned(), "x".to_owned())]);
        assert_eq!(does(&mine, "x").map(|k| k.what), Some(Do::Settle));
        assert!(does(&mine, "e").is_none());
        mine.insert("home".to_owned(), String::new());
        assert!(does(&mine, "h").is_none());
    }
}
