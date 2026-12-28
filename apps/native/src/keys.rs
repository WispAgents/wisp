//! The single keys and what each does. Yours to change in Settings; a key means one thing.

use crate::sys::Instant;
use std::collections::BTreeMap;
use std::time::Duration;

use rune::Tx;

use crate::menus::Ask;
use crate::panel::Tab;
use crate::state::{App, Page};

/// How long a letter waits for a second one.
const SECOND: Duration = Duration::from_millis(170);
/// What can be taken back: the screen answers a press within a tenth of a second.
const SOON: Duration = Duration::from_millis(80);
/// As long as a slow writer takes over one.
const SLOW: Duration = Duration::from_millis(400);
/// How long what's typed after them is still sent on to the box.
const WRITES: Duration = Duration::from_millis(400);

/// A letter pressed outside any field.
#[derive(Debug)]
pub struct Held {
    key: String,
    at: Instant,
    then: Then,
}

/// Where a loose letter is.
#[derive(Debug, Clone, PartialEq)]
enum Then {
    /// to be seen whether another follows
    Waits,
    /// the same, and what it's about to do is on the screen
    Told,
    /// a message was begun: what comes before the box has the keyboard goes to it
    Writes,
    /// it did what it does, from this page: another right after it says it was a slow writer's first letter
    Did(Page, Option<Tab>),
}

impl Held {
    /// How long it waits. What leaves the window waits out a slow writer, a form a quick one; the rest answers at once
    /// and is taken back.
    fn waits(&self, mine: &BTreeMap<String, String>) -> Duration {
        match does(mine, &self.key).map(|k| k.what) {
            Some(Do::Pr | Do::Terminal | Do::First | Do::Unmoved) => SLOW,
            Some(Do::Rename | Do::Menu | Do::Ship | Do::Again | Do::Fork) => SECOND,
            _ => SOON,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    New,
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
    Activity,
    Changes,
    Preview,
    Ship,
    Pr,
    Terminal,
    Again,
    Fork,
    Top,
    Fold,
    First,
    Unmoved,
    Pad,
    Calls,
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

pub const KNOWN: [Known; 25] = [
    k(Do::New, "new", "New task", "n", false),
    k(Do::Down, "down", "Next task", "j", false),
    k(Do::Up, "up", "Previous task", "k", false),
    k(Do::Side, "side", "Show or hide the sidebar", "[", false),
    k(Do::Write, "write", "Write", "/", false),
    k(Do::Keys, "keys", "All the keys", "?", false),
    k(Do::Pad, "pad", "Pad", "P", false),
    k(Do::Calls, "calls", "Calls", "C", false),
    k(Do::Settle, "settle", "Settle", "e", true),
    k(Do::Later, "later", "Save for later", "l", true),
    k(Do::Rename, "rename", "Rename", "r", true),
    k(Do::Menu, "menu", "Everything it can do", "m", true),
    k(Do::Activity, "activity", "Show or hide Activity", "a", true),
    k(Do::Panel, "panel", "Show or hide the panel", "]", true),
    k(Do::Changes, "changes", "Review", "d", true),
    k(Do::Preview, "preview", "Preview", "v", true),
    k(Do::Ship, "ship", "Open or push its pull request", "s", true),
    k(Do::Pr, "pr", "Open its pull request", "p", true),
    k(Do::Terminal, "terminal", "Take it over in a terminal", "t", true),
    k(Do::Again, "again", "Run it again", "R", true),
    k(Do::Fork, "fork", "Fork", "F", true),
    k(Do::Top, "top", "To the start of the conversation", "u", true),
    k(Do::First, "first", "First in its list", "T", true),
    k(Do::Unmoved, "unmoved", "Back to its own place in the list", "U", true),
    k(Do::Fold, "fold", "Fold what's open in it", "c", true),
];

/// The ones the sidebar shows, one way: they work while you type too, and a letter of your own still does.
/// A browser keeps ⌘N to itself: there it's the letter alone.
pub const NEW: &str = if cfg!(target_arch = "wasm32") { "N" } else { "\u{2318}N" };
pub const SEARCH: &str = "\u{2318}K";
pub const PAD: &str = "\u{21e7}\u{2318}P";
pub const CALLS: &str = "\u{21e7}\u{2318}C";

/// The ones that are always the same.
pub const FIXED: [(&str, &str); 25] = [
    ("Search everything", SEARCH),
    ("Find in a task", "\u{2318}F"),
    ("Find or replace in its files", "\u{21e7}\u{2318}F"),
    ("Start in another project", "\u{2318}P"),
    ("A task, by its place in the sidebar", "\u{2318}1 to \u{2318}9"),
    ("Settings", "\u{2318},"),
    ("Pick an answer it offers", "1 to 9"),
    ("Move a task up or down", "\u{2325}\u{2191} \u{2325}\u{2193}"),
    ("Move a project, on its heading", "\u{2325}\u{2191} \u{2325}\u{2193}"),
    ("Side by side: one, by its place", "\u{2325}\u{2318}1 to \u{2325}\u{2318}9"),
    ("The one on that side", "\u{2325}\u{2318}\u{2190}\u{2192}\u{2191}\u{2193}"),
    ("It alone, or all of them", "\u{2325}\u{2318}\u{21a9}"),
    ("Put it away", "\u{2325}\u{2318}X"),
    ("Delete a task", "\u{232b}"),
    (if cfg!(target_arch = "wasm32") { "New task" } else { "New task, while you type too" }, NEW),
    ("The sidebar, while you type too", "\u{2318}B"),
    ("Pad, while you type too", PAD),
    ("Calls, while you type too", CALLS),
    ("Larger, smaller", "\u{2318}+ \u{2318}\u{2212}"),
    ("The size it came with", "\u{2318}0"),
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
    match key {
        "" => "None".to_owned(),
        k if k.chars().any(char::is_uppercase) => format!("\u{21e7}{k}"),
        k => k.to_uppercase(),
    }
}

/// The sizes everything can be drawn at, in percent.
pub const SIZES: [i64; 9] = [80, 90, 100, 110, 125, 140, 150, 175, 200];

/// The narrowest a page still has room at, in its own points: 140% on a phone, everything on a desktop.
const LEAST: f32 = 278.0;

/// The lowest one: a phone on its side keeps room for an answer between its header and its box.
const LOWEST: f32 = 300.0;

/// How much larger everything may get in a window of `w` by `h`, and how large it is: your size on top of the system's.
fn fit(w: f32, h: f32, system: f32, size: f32) -> (f32, f32) {
    let most = (w / LEAST).min(h / LOWEST).max(1.0);
    (most, (size * system).clamp(0.8, most))
}

/// The size after this one, or before it; `0` is the one it came with.
fn size_by(now: i64, by: i32) -> i64 {
    match by {
        0 => 100,
        1.. => SIZES.into_iter().find(|x| *x > now).unwrap_or(200),
        _ => SIZES.into_iter().rev().find(|x| *x < now).unwrap_or(80),
    }
}

impl App {
    /// Everything a size larger or smaller, words and all.
    pub fn larger(&mut self, by: i32) {
        // from the size it's drawn at: one kept from a wider screen is more than this one shows
        let all = self.sizes();
        let most = all.last().copied().unwrap_or(100);
        self.size = size_by(self.size.min(most), by).min(most);
        self.say(format!("Text size {}%", self.size));
        self.keep();
    }

    /// The same, as what everything is multiplied by.
    #[must_use]
    pub fn drawn_at(&self) -> f32 {
        self.most.get().1
    }

    /// The window is this big as it's drawn now: how much larger everything may get before a page has no room.
    pub fn room_for(&self, (width, height): (f32, f32), system: f32) {
        let k = self.most.get().1;
        let (w, mut h) = (width * k, height * k);
        // a phone's keyboard can take its height from the window, and the words must not shrink as you start to type
        if crate::sys::finger() {
            let was = self.tallest.get();
            if (was.0 - w).abs() < 1.0 {
                h = h.max(was.1);
            }
            self.tallest.set((w, h));
        }
        self.system.set(system);
        self.most.set(fit(w, h, system, self.size_k()));
    }

    #[allow(clippy::cast_precision_loss)] // 80 to 200
    fn size_k(&self) -> f32 {
        self.size as f32 / 100.0
    }

    /// The sizes this window has room for.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // 80 to 200
    pub fn sizes(&self) -> Vec<i64> {
        let (most, system) = (self.most.get().0, self.system.get());
        SIZES.into_iter().filter(|n| *n == SIZES[0] || *n as f32 / 100.0 * system <= most + 0.005).collect()
    }

    /// The key as it's bound: `e`, or `R` for Shift and R.
    pub fn raw_key(&self, d: Do) -> String {
        KNOWN.iter().find(|k| k.what == d).map_or_else(String::new, |k| key_of(&self.keys, k).to_owned())
    }

    pub fn key(&self, d: Do) -> String {
        KNOWN.iter().find(|k| k.what == d).map_or_else(String::new, |k| match key_of(&self.keys, k) {
            "" => String::new(),
            x => shown(x),
        })
    }

    /// Gives an action this key. Another one that had it is left with none, and says so.
    pub fn bind(&mut self, id: &str, key: &str) {
        let had = does(&self.keys, key).filter(|k| k.id != id);
        if let Some(k) = had {
            self.keys.insert(k.id.to_owned(), String::new());
            self.say(format!("{} has no key now", k.name));
        }
        let acts = self.acts();
        for a in acts.iter().filter(|a| !key.is_empty() && a.id != id && a.key == key) {
            self.keys.insert(a.id.clone(), String::new());
            self.say(format!("{} has no key now", a.title));
        }
        match KNOWN.iter().map(|k| (k.id, k.key)).chain(acts.iter().map(|a| (a.id.as_str(), a.own.as_str()))).find(|k| k.0 == id) {
            Some(k) if k.1 == key => self.keys.remove(id),
            _ => self.keys.insert(id.to_owned(), key.to_owned()),
        };
        self.taking = None;
        self.keep();
    }

    fn open_pr(&mut self, id: &str, tx: &mut Tx) {
        let all = self.task(id).map_or_default(crate::panel::ship_items);
        match all.iter().find(|i| i.number > 0 && !i.url.is_empty()) {
            Some(i) => {
                let _ = tx.open_url(&i.url);
            }
            None => self.say("It has no pull request yet".to_owned()),
        }
    }

    /// 1 to 9: that answer, while a task offers some.
    fn nth_answer(&mut self, typed: &str, tx: &mut Tx) -> bool {
        let (Page::Task(id), Ok(n @ 1..=9)) = (self.page.clone(), typed.parse::<usize>()) else { return false };
        let ask = self.open_of(&id).and_then(wisp_view::model::Transcript::ask);
        if let Some((ask, say)) = ask.and_then(|a| Some((a.id.clone(), a.options.get(n - 1)?.clone()))) {
            self.answer(&id, Some(&ask), &say, tx);
            return true;
        }
        // the newest question an answer ends with, still open
        let done = self.turns.iter().rev().filter(|t| t.status == "done");
        let asks = done.flat_map(|t| t.blocks.iter().rev().map(move |b| (t, b)));
        let asks = asks.filter(|(_, b)| wisp_view::model::s(b, "type") == "question").find(|(t, b)| t.waits(b, &self.turns)).map(|x| x.1);
        let Some(o) = asks.and_then(|b| b.get("options")?.get(n - 1).cloned()) else { return false };
        self.answer(&id, None, crate::ui::blocks::reply_of(&o), tx);
        true
    }

    /// A key with no field to go to, where there's a box to write in. One letter is what it does; two in a row are a
    /// message, begun without pressing the box first, so a letter waits a moment to see whether another follows.
    pub fn loose_letter(&mut self, typed: &str, tx: &mut Tx) -> bool {
        let letter = typed.chars().all(char::is_alphabetic) && !typed.is_empty();
        // the ones pressed again and again to walk the list answer at once
        let walks = matches!(does(&self.keys, typed).map(|k| k.what), Some(Do::Up | Do::Down));
        match self.held.take() {
            // the box has the keyboard from the next frame on: what comes before that is the message's too
            Some(h) if h.then == Then::Writes && h.at.elapsed() < WRITES => {
                self.begin(typed, tx);
                return true;
            }
            Some(h) if matches!(h.then, Then::Waits | Then::Told) => {
                if h.then == Then::Told {
                    self.toasts.pop();
                }
                if letter && h.at.elapsed() < self.waits_for(&h) {
                    self.begin(&format!("{}{typed}", h.key), tx);
                    return true;
                }
                if !self.press_key(&h.key, tx) {
                    // it does nothing here, so it began a message, however late the app saw this one (`letter_due`)
                    self.begin(&format!("{}{typed}", h.key), tx);
                    return true;
                }
                // what it opened has the keyboard now
                if self.sheet.is_some() || self.ask.is_some() {
                    return true;
                }
            }
            Some(h) if letter && !walks && h.key != typed && h.at.elapsed() < SLOW => {
                if let Then::Did(from, tab) = h.then {
                    self.take_back(&h.key, from, tab);
                    self.begin(&format!("{}{typed}", h.key), tx);
                    return true;
                }
            }
            _ => {}
        }
        if matches!(does(&self.keys, typed).map(|k| k.what), Some(Do::New)) {
            // its page is all for writing: what comes next is the message
            self.press_key(typed, tx);
            self.held = Some(Held { key: String::new(), at: Instant::now(), then: Then::Writes });
            return true;
        }
        if !letter || walks || !self.writes_here() {
            return self.press_key(typed, tx);
        }
        self.held = Some(Held { key: typed.to_owned(), at: Instant::now(), then: Then::Waits });
        self.link.wake_ms(SOON.as_millis().try_into().unwrap_or(80) + 5);
        true
    }

    /// How long a held letter waits: what a plugin's action does can't be taken back.
    fn waits_for(&self, h: &Held) -> Duration {
        if does(&self.keys, &h.key).is_none() && self.act_on(&h.key).is_some() { SLOW } else { h.waits(&self.keys) }
    }

    /// A press is answered within a tenth of a second, also when what it does waits out a second letter.
    fn tell(&mut self) -> bool {
        let Some(h) = self.held.as_ref().filter(|h| h.then == Then::Waits && h.at.elapsed() >= SOON) else { return false };
        let left = self.waits_for(h).saturating_sub(h.at.elapsed());
        let act = || self.act_on(&h.key).map(|a| a.title);
        let Some(name) = does(&self.keys, &h.key).map(|k| k.name.to_owned()).or_else(act) else { return false };
        if left.is_zero() {
            return false;
        }
        self.held.as_mut().into_iter().for_each(|h| h.then = Then::Told);
        self.say(format!("{name}\u{2026}"));
        self.link.wake_ms(left.as_millis().try_into().unwrap_or(200) + 5);
        true
    }

    /// The letter nothing followed: what it does, or the first of a message when it does nothing.
    pub fn letter_due(&mut self, tx: &mut Tx) -> bool {
        if self.tell() {
            return true;
        }
        if !self.held.as_ref().is_some_and(|h| matches!(h.then, Then::Waits | Then::Told) && h.at.elapsed() >= self.waits_for(h)) {
            return false;
        }
        let Some(h) = self.held.take() else { return false };
        if h.then == Then::Told {
            self.toasts.pop();
        }
        let (from, tab) = (self.page.clone(), self.panel.tab);
        if self.press_key(&h.key, tx) {
            self.held = Some(Held { key: h.key, at: Instant::now(), then: Then::Did(from, tab) });
        } else {
            self.begin(&h.key, tx);
        }
        true
    }

    /// It was a word's first letter: back to the page it was written on, its task as it was.
    fn take_back(&mut self, key: &str, from: Page, tab: Option<Tab>) {
        if does(&self.keys, key).is_some_and(|k| k.what == Do::Settle) {
            self.undo();
        }
        // the call it opened may be on this very page
        if does(&self.keys, key).is_some_and(|k| k.what == Do::Calls) {
            self.fold_call();
        }
        self.back = None;
        if self.page != from {
            self.go(from);
        }
        if self.panel.tab != tab {
            self.show(tab);
        }
    }

    fn begin(&mut self, words: &str, tx: &mut Tx) {
        if self.page == Page::Pad {
            self.held = Some(Held { key: String::new(), at: Instant::now(), then: Then::Writes });
            return self.pad_begin(words, tx);
        }
        // you write on: the list over the box is done with
        if self.pop.is_some() {
            self.close_pop();
        }
        let all = format!("{}{words}", self.draft().map_or("", |d| d.text.as_str()));
        self.write(&all);
        self.held = Some(Held { key: String::new(), at: Instant::now(), then: Then::Writes });
        tx.focus("prompt", false);
    }

    /// Runs what a key means. False: nothing here.
    pub fn press_key(&mut self, typed: &str, tx: &mut Tx) -> bool {
        let Some(k) = does(&self.keys, typed) else {
            if let Some(a) = self.act_on(typed) {
                self.start_act(&a.id, None);
                return true;
            }
            return self.nth_answer(typed, tx);
        };
        let open = match &self.page {
            Page::Task(id) => Some(id.clone()),
            _ => None,
        };
        match (k.what, open) {
            (Do::New, _) => {
                self.go(Page::New);
                tx.focus("prompt", false);
            }
            (Do::Pad, _) if self.pad_on() => self.go(Page::Pad),
            (Do::Calls, _) if self.calls() => self.open_calls(),
            (Do::Down, _) => self.step(1),
            (Do::Up, _) => self.step(-1),
            (Do::Side, _) => self.toggle_side(),
            (Do::Write, _) => tx.focus("prompt", false),
            (Do::Keys, _) => self.ask = Some(Ask::Keys),
            (Do::Settle, Some(id)) => self.settle(&id),
            (Do::Later, Some(id)) => self.back = if self.back.is_some() { None } else { Some(id) },
            (Do::Rename, Some(id)) => self.ask_rename(&id, tx),
            (Do::Menu, Some(id)) => self.open_task_menu(&id, "more", tx),
            (Do::Activity, Some(_)) => self.toggle_activity(),
            (Do::Panel, Some(_)) => self.toggle_panel(),
            (Do::Changes, Some(id)) => {
                if self.panel.tab == Some(Tab::Review) {
                    self.show(None);
                } else {
                    self.task_do(&id, "changes", tx);
                }
            }
            (Do::Preview, Some(id)) => self.task_do(&id, "preview", tx),
            (Do::Terminal, Some(id)) => self.task_do(&id, "terminal", tx),
            (Do::Again, Some(id)) => self.task_do(&id, "again", tx),
            (Do::Fork, Some(id)) => self.task_do(&id, "fork", tx),
            (Do::Ship, Some(id)) => {
                self.task_do(&id, "changes", tx);
                self.ship_sheet(tx);
            }
            (Do::Pr, Some(id)) => self.open_pr(&id, tx),
            (Do::First, Some(id)) => self.lead(&id),
            (Do::Unmoved, Some(id)) => self.unmoved(&id),
            (Do::Top, Some(id)) => {
                self.spot.still = true;
                tx.scroll_to_instant(crate::spot::feed(&id), 0.0, 0.0);
            }
            (Do::Fold, Some(_)) => self.opened.clear(),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use std::time::{Duration, Instant};

    use super::{Do, KNOWN, Then, does, fit, size_by};
    use crate::state::{App, Page};

    /// The app stood still between the two: the second is seen before the first one's wait was found over.
    #[test]
    fn the_first_letter_of_a_message_is_kept_however_late_the_second_is_seen() {
        let mut a = App::at("http://127.0.0.1:9");
        a.loaded = true;
        let mut rt = rune::Runtime::new(a, crate::ui::view, (390.0, 844.0), rune::Env::default());
        rt.frame(0.0);
        rt.update(|s, tx| {
            s.open_pop(crate::state::Pop::Plus, tx);
            assert!(s.loose_letter("q", tx));
            let h = s.held.as_mut().unwrap();
            assert_eq!(h.then, Then::Waits);
            h.at = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
            assert!(s.loose_letter("z", tx));
        });
        assert_eq!(rt.state.draft().map(|d| d.text.clone()).as_deref(), Some("qz"));
        assert!(rt.state.pop.is_none(), "the list over the box is done with");
    }

    #[test]
    fn words_grow_with_the_system_and_never_take_the_answers_room() {
        // a phone on its side at 200%: held where an answer still shows
        assert!((fit(844.0, 390.0, 1.0, 2.0).1 - 1.3).abs() < 0.01);
        // upright its width holds it, a desktop has room for all
        assert!((fit(390.0, 844.0, 1.0, 2.0).1 - 1.4).abs() < 0.01);
        assert!((fit(1280.0, 800.0, 1.0, 2.0).1 - 2.0).abs() < 0.01);
        // the system's larger words count, on top of yours
        assert!((fit(1280.0, 800.0, 1.5, 1.0).1 - 1.5).abs() < 0.01);
        assert!((fit(320.0, 568.0, 3.0, 1.0).1 - 1.15).abs() < 0.01);
        assert!((fit(390.0, 844.0, 1.0, 1.0).1 - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_size_goes_up_and_down_and_back() {
        assert_eq!((size_by(100, 1), size_by(110, -1), size_by(200, 1), size_by(80, -1), size_by(175, 0)), (110, 100, 200, 80, 100));
    }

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
        mine.insert("side".to_owned(), String::new());
        assert!(does(&mine, "[").is_none());
    }

    #[test]
    fn calls_open_while_you_write_when_they_are_on() {
        for on in [true, false] {
            let mut rt =
                rune::Runtime::new(App::with(crate::link::Link::offline()), crate::ui::view, (1280.0, 800.0), rune::Env::new(true, 2.0));
            rt.update(|s, tx| {
                s.hear(vec![crate::link::News::Snapshot("list".to_owned(), Vec::new())]);
                s.conf.insert("call.on".to_owned(), serde_json::json!(on));
                s.go(Page::New);
                tx.focus("prompt", false);
            });
            for _ in 0..10 {
                rt.frame(0.02);
            }
            let mods = rune::Mods { cmd: true, shift: true, ..rune::Mods::default() };
            rt.update(move |s, tx| {
                assert!(tx.text_focused());
                assert_eq!(crate::on_key(s, &rune::KeyEvent { key: rune::Key::Command('c'), mods }, tx), on);
            });
            assert_eq!(rt.state.page == Page::Calls, on);
            rt.update(|s, tx| {
                s.go(Page::New);
                assert_eq!(s.press_key("C", tx), on);
            });
            assert_eq!(rt.state.page == Page::Calls, on);
        }
    }

    #[test]
    fn a_message_that_begins_with_a_c_leaves_the_call_it_opened() {
        let mut rt =
            rune::Runtime::new(App::with(crate::link::Link::offline()), crate::ui::view, (1280.0, 800.0), rune::Env::new(true, 2.0));
        rt.update(|s, tx| {
            s.conf.insert("call.on".to_owned(), serde_json::json!(true));
            s.go(Page::Task("t".to_owned()));
            s.pretend_call(1, "t");
            s.fold_call();
            assert!(s.loose_letter("C", tx));
            std::thread::sleep(super::SOON);
            assert!(s.letter_due(tx) && s.in_calls());
            assert!(s.loose_letter("a", tx));
        });
        assert!(!rt.state.in_calls());
        assert_eq!(rt.state.draft().map(|d| d.text.clone()).as_deref(), Some("Ca"));
    }

    #[test]
    fn the_pad_opens_while_you_write_and_the_projects_keep_their_key() {
        let mut rt =
            rune::Runtime::new(App::with(crate::link::Link::offline()), crate::ui::view, (1280.0, 800.0), rune::Env::new(true, 2.0));
        rt.update(|s, _| {
            s.hear(vec![crate::link::News::Snapshot("list".to_owned(), Vec::new())]);
        });
        let press = |rt: &mut rune::Runtime<App>, shift: bool| {
            rt.update(|s, tx| {
                s.find = None;
                s.go(Page::New);
                tx.focus("prompt", false);
            });
            for _ in 0..10 {
                rt.frame(0.02);
            }
            let mods = rune::Mods { cmd: true, shift, ..rune::Mods::default() };
            rt.update(move |s, tx| {
                assert!(tx.text_focused());
                assert!(crate::on_key(s, &rune::KeyEvent { key: rune::Key::Command('p'), mods }, tx));
            });
            (rt.state.page == Page::Pad, rt.state.find.as_ref().is_some_and(|f| f.projects))
        };
        assert_eq!(press(&mut rt, true), (false, true), "with no Pad it's the projects' too");
        rt.update(|s, _| {
            s.conf.insert(crate::pad::SHOW.to_owned(), serde_json::json!(true));
        });
        assert_eq!(press(&mut rt, true), (true, false));
        assert_eq!(press(&mut rt, false), (false, true));
    }
}
