//! A new task from any app (ADR-0274): ⌥W opens a small box over what you're in, with a picture of that window in it.
//! Held, it listens, and letting go sends what you said. The box has words and files of its own: what's half written in
//! the app stays as it is. The box, the menu bar and ⌥C call an agent too (ADR-0297).

use rune::{Key, KeyEvent, PopupItem, PopupMenu, SharedWindowSpec, TextEdit, Tx, WindowOptions};
use serde_json::{Value, json};

use crate::link::{Bytes, For, Then};
use crate::state::App;
use crate::sys::Instant;
use crate::ui::home;
use crate::voice::Phase;

/// Whether the key is this app's: off, until switched on.
pub const ON: &str = "runtime.anywhere";
/// What the box's words and files are kept under, beside the tasks' own.
pub const KEY: &str = "~anywhere";
/// The box's field.
pub const FIELD: &str = "anywhere-in";
/// Held for longer than this, the key means "listen".
const HOLD: u128 = 300;
pub const SIZE: (f32, f32) = (620.0, 176.0);
/// The menu bar's window.
pub const TRAY: (f32, f32) = (400.0, 480.0);
/// The line that says what became of what you sent, and for how long.
pub const NOTE: (f32, f32) = (360.0, 64.0);
const NOTED: u64 = 4000;
/// How many finished tasks the menu bar lists: the newest.
pub const DONE: usize = 5;
/// macOS: on every desktop, beside an app that fills the screen, and out of the way of the key that goes through an app's windows.
const EVERYWHERE: usize = 1 | 1 << 6 | 1 << 8;

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // each is a fact of its own
pub struct Anywhere {
    #[cfg(target_os = "macos")]
    key: Option<wisp_mac::hotkey::Held>,
    /// the system lets the app see no other app's window
    blind: bool,
    /// another app has the key: said once
    #[cfg(target_os = "macos")]
    taken: bool,
    /// since when the key is down
    down: Option<Instant>,
    /// it's held, and what you say goes in the box
    talks: bool,
    /// it goes once its files are up and its last word is in
    goes: bool,
    /// it's written down on the Pad, and no task starts
    keeps: bool,
    /// it's a call, and no task starts
    rings: bool,
    window: Option<rune::WindowHandle>,
    #[cfg(target_os = "macos")]
    item: Option<wisp_mac::status::Item>,
    /// what the menu bar says now
    #[cfg(target_os = "macos")]
    said: String,
    /// the menu bar's own window
    tray: Option<rune::WindowHandle>,
    /// what became of what you sent, since when, and its window
    note: Option<(Note, Instant)>,
    noted: Option<rune::WindowHandle>,
    /// something pressed asked for a page of the app
    pub went: bool,
    /// counts the pictures, so a late one of a box you closed is let go
    turn: u64,
}

/// What became of what you sent, for a moment, wherever you are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub says: &'static str,
    /// your words, or why not
    pub under: String,
    pub how: How,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// on its way, or at work
    Goes,
    Done,
    Failed,
}

impl Anywhere {
    #[must_use]
    pub fn note(&self) -> Option<&Note> {
        self.note.as_ref().map(|n| &n.0)
    }

    #[must_use]
    pub fn open(&self) -> bool {
        self.window.is_some()
    }

    /// No picture of the window you're in: the system says no.
    #[must_use]
    pub fn blind(&self) -> bool {
        self.blind
    }

    #[must_use]
    pub fn talks(&self) -> bool {
        self.talks
    }

    #[must_use]
    pub fn keeps(&self) -> bool {
        self.keeps
    }

    #[must_use]
    pub fn rings(&self) -> bool {
        self.rings
    }

    #[must_use]
    pub fn goes(&self) -> bool {
        self.goes
    }
}

/// What the menu bar reads beside the mark with this many tasks waiting for you.
#[must_use]
pub fn bar_says(need: usize) -> String {
    if need == 0 { String::new() } else { need.to_string() }
}

/// As tall as what's in it, up to [`TRAY`]; past that it scrolls.
#[must_use]
#[allow(clippy::cast_precision_loss)] // a few tasks
pub fn tray_high(need: usize, lines: usize) -> f32 {
    let list = if need == 0 { 28.0 } else { need as f32 * 156.0 } + lines as f32 * 48.0;
    (88.0 + list).min(TRAY.1)
}

/// Which picture to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    /// the window you're in, by its number
    Window(i64),
    Screen,
    /// what you drag over
    Area,
}

/// What `screencapture` is told: quietly, and a window without its shadow.
fn told(shot: Shot, to: &str) -> Vec<String> {
    let mut a = vec!["-x".to_owned()];
    match shot {
        Shot::Window(n) => a.extend(["-o".to_owned(), format!("-l{n}")]),
        Shot::Screen => {}
        Shot::Area => a.push("-i".to_owned()),
    }
    a.push(to.to_owned());
    a
}

fn name(shot: Shot) -> &'static str {
    match shot {
        Shot::Window(_) => "This window.png",
        Shot::Screen => "Whole screen.png",
        Shot::Area => "Part of the screen.png",
    }
}

/// The app's own check runs on a computer someone is using.
fn unseen() -> bool {
    std::env::var_os("WISP_NATIVE_QA_HIDDEN").is_some()
}

impl App {
    /// The key is this app's while the switch is on.
    pub fn anywhere_beat(&mut self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.hold_key();
            self.menu_bar();
        }
        let a = &self.anywhere;
        if a.down.is_some_and(|t| t.elapsed().as_millis() >= HOLD) && !a.talks && a.open() {
            self.anywhere.talks = true;
            if self.voice.is_none() {
                self.dictate_in(KEY);
            }
        }
        // let go before the voice was ready: what you said so far is kept, and it stops once it can
        if self.anywhere.talks && self.anywhere.down.is_none() {
            match self.voice.as_ref().filter(|v| v.key == KEY).map(|v| &v.phase) {
                Some(Phase::Listening) => self.dictate_in(KEY),
                Some(_) => {}
                None => {
                    self.anywhere.talks = false;
                    self.anywhere.goes = !self.anywhere_words().is_empty();
                }
            }
        }
        if self.anywhere.goes && !self.anywhere.talks {
            return self.anywhere_go();
        }
        false
    }

    #[cfg(target_os = "macos")]
    fn hold_key(&mut self) {
        let on = *self.conf(ON) == Value::Bool(true) && !self.solo;
        if !on {
            self.anywhere.key = None;
            self.anywhere.item = None;
            self.anywhere.said.clear();
            self.anywhere.taken = false;
        } else if self.anywhere.key.is_none() && !self.anywhere.taken {
            self.anywhere.key = crate::afloat::hold(wisp_mac::hotkey::Key::Task);
            if self.anywhere.key.is_none() {
                self.anywhere.taken = true;
                self.say("Another app has \u{2325}W, so it can't start a task from here".to_owned());
            }
        }
    }

    /// The menu bar: wisp's name, and how many tasks need you.
    #[cfg(target_os = "macos")]
    fn menu_bar(&mut self) {
        if *self.conf(ON) != Value::Bool(true) || self.solo || unseen() {
            return;
        }
        if self.anywhere.item.is_none() {
            self.anywhere.item = wisp_mac::status::Item::new(include_bytes!("../assets/mark.svg"), |_, _| {
                if let Some(app) = crate::afloat::handle() {
                    app.update_if(Self::tray_pressed);
                }
            });
        }
        let says = bar_says(self.need.len());
        if let Some(i) = self.anywhere.item.as_ref().filter(|_| says != self.anywhere.said) {
            i.say(&says);
            self.anywhere.said = says;
        }
    }

    /// Pressed again, it closes.
    pub fn tray_pressed(&mut self, tx: &mut Tx) -> bool {
        if let Some(w) = self.anywhere.tray.take() {
            w.close();
            return true;
        }
        self.anywhere.went = false;
        let k = self.drawn_at();
        let high = tray_high(self.need.len(), home::working(self).len() + home::finished(self).len().min(DONE));
        let options = WindowOptions::default()
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .click_through(unseen())
            .min_size((TRAY.0 * k, high * k))
            .macos(|m| m.nonactivating_panel(true).shadow(true).corner_radius(16.0 * k).collection_behavior(EVERYWHERE));
        let spec = SharedWindowSpec::new("tray", "wisp", (TRAY.0 * k, high * k), crate::ui::anywhere::tray)
            .options(options)
            .on_key_capture(tray_key)
            .poll(|s, _, tx| {
                if unseen() {
                    tx.set_window_opacity(0.01);
                }
                // a task's card was pressed: the app comes to the front with it
                let went = std::mem::take(&mut s.anywhere.went);
                if went {
                    s.tray_to_app();
                }
                went
            })
            .on_close(|s, _| s.anywhere.tray = None)
            .on_open_failed(|s, _, _| s.anywhere.tray = None)
            .on_created(|w| {
                let under =
                    rune::OverlayPlacement::Edge { edge: rune::ScreenEdge::Top, margin: 32.0, align: rune::Align::End, inset: 16.0 };
                w.place(rune::DisplayTarget::UnderPointer, under);
            });
        self.anywhere.tray = Some(tx.open_shared_window(spec));
        true
    }

    /// From the menu bar's window to the box.
    pub fn tray_to_box(&mut self, tx: &mut Tx) {
        if let Some(w) = self.anywhere.tray.take() {
            w.close();
        }
        if !self.anywhere.open() {
            self.key_down(tx);
            self.anywhere.down = None;
        }
    }

    /// From the menu bar's window to a task, in the app.
    fn tray_to_app(&mut self) {
        if let Some(w) = self.anywhere.tray.take() {
            w.close();
        }
        if let Some(app) = crate::afloat::handle() {
            app.open();
        }
    }

    pub fn key_down(&mut self, tx: &mut Tx) -> bool {
        if self.anywhere.open() {
            self.anywhere_shut();
            return true;
        }
        self.anywhere.down = Some(Instant::now());
        self.drafts.entry(KEY.to_owned()).or_insert_with(|| TextEdit::new(""));
        #[cfg(target_os = "macos")]
        self.see_window();
        self.anywhere.window = Some(tx.open_shared_window(self.anywhere_window()));
        #[cfg(not(target_arch = "wasm32"))]
        crate::net::later(u64::try_from(HOLD).unwrap_or(300) + 20, || {
            if let Some(app) = crate::afloat::handle() {
                app.update_if(|s: &mut Self, _| {
                    s.anywhere_beat();
                    true
                });
            }
        });
        true
    }

    pub fn key_up(&mut self) -> bool {
        self.anywhere.down.take().is_some()
    }

    /// The window you're in goes with it by itself, unless the system doesn't let the app see it.
    #[cfg(target_os = "macos")]
    fn see_window(&mut self) {
        self.anywhere.blind = !wisp_mac::front::may_see();
        if self.anywhere.blind {
            wisp_mac::front::ask_to_see();
            return;
        }
        if let Some(n) = wisp_mac::front::window() {
            self.take_shot(Shot::Window(n));
        }
    }

    /// Takes a picture where nothing waits for it, and puts it in the box.
    pub fn take_shot(&mut self, shot: Shot) {
        let turn = self.anywhere.turn;
        #[cfg(target_arch = "wasm32")]
        let _ = (turn, told(shot, name(shot)));
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let at = std::env::temp_dir().join(format!("wisp-{}-{}.png", std::process::id(), crate::state::now_ms()));
            let _ = std::process::Command::new("/usr/sbin/screencapture").args(told(shot, &at.to_string_lossy())).status();
            let png = std::fs::read(&at).unwrap_or_default();
            let _ = std::fs::remove_file(&at);
            // Esc over an area takes none
            if let Some(app) = crate::afloat::handle().filter(|_| !png.is_empty()) {
                app.update_if(move |s: &mut Self, _| s.shot_came(turn, name(shot), png));
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn shot_came(&mut self, turn: u64, name: &str, png: Vec<u8>) -> bool {
        let fits = turn == self.anywhere.turn;
        if fits {
            self.attach_in(KEY, name.to_owned(), Bytes::Here(png));
        }
        fits
    }

    /// Where macOS lets an app see the others' windows.
    pub fn allow_seeing(&mut self, tx: &mut Tx) {
        let _ = tx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture");
    }

    fn anywhere_window(&self) -> SharedWindowSpec<Self> {
        let k = self.drawn_at();
        let options = WindowOptions::default()
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .click_through(unseen())
            .min_size((SIZE.0 * k, SIZE.1 * k))
            .macos(|m| m.nonactivating_panel(true).shadow(true).corner_radius(16.0 * k).collection_behavior(EVERYWHERE));
        SharedWindowSpec::new("anywhere", "New task", (SIZE.0 * k, SIZE.1 * k), crate::ui::anywhere::view)
            .options(options)
            .on_key_capture(box_key)
            .poll(|s, _, tx| {
                if unseen() {
                    tx.set_window_opacity(0.01);
                }
                if tx.focused().is_none() {
                    tx.focus_when_shown(FIELD, false);
                }
                s.anywhere_beat()
            })
            .on_close(|s, _| s.anywhere_closed())
            .on_open_failed(|s, _, _| s.anywhere_closed())
            .on_created(|w| {
                let high =
                    rune::OverlayPlacement::Edge { edge: rune::ScreenEdge::Top, margin: 180.0, align: rune::Align::Center, inset: 0.0 };
                w.place(rune::DisplayTarget::UnderPointer, high);
            })
    }

    /// The box went, whoever closed it. Its words stay for the next time; its pictures were of then.
    fn anywhere_closed(&mut self) {
        let a = &mut self.anywhere;
        (a.window, a.down, a.talks, a.goes, a.keeps, a.rings) = (None, None, false, false, false, false);
        a.turn += 1;
        self.files.remove(KEY);
        if self.voice.as_ref().is_some_and(|v| v.key == KEY) {
            self.voice = None;
        }
    }

    /// Esc while it listens: what you said goes, nothing starts, and the box stays. Whether it listened.
    pub fn anywhere_unsays(&mut self) -> bool {
        let on = self.voice.as_ref().is_some_and(|v| v.key == KEY);
        if on {
            // the key may still be down: it's done for this time
            (self.anywhere.down, self.anywhere.talks) = (None, false);
            self.undictate();
        }
        on
    }

    pub fn anywhere_shut(&mut self) {
        let w = self.anywhere.window.take();
        self.anywhere_closed();
        if let Some(w) = w {
            w.close();
        }
    }

    #[must_use]
    pub fn anywhere_words(&self) -> String {
        self.drafts.get(KEY).map_or_else(String::new, |d| d.text.trim().to_owned())
    }

    /// Enter: it goes now, or as soon as its files are up.
    pub fn anywhere_send(&mut self) {
        (self.anywhere.keeps, self.anywhere.rings) = (false, false);
        self.anywhere_sends();
    }

    /// A call can start from any app: that's switched on, and you're on none.
    #[must_use]
    pub fn may_ring(&self) -> bool {
        self.calls() && self.call.is_none() && *self.conf(ON) == Value::Bool(true) && !self.solo
    }

    /// Calls the agent New task has picked, from the box, the menu bar's window or the key. What's in the box's pictures goes
    /// on the call once it's up; its words stay for the next time.
    pub fn anywhere_call(&mut self, _: &mut Tx) -> bool {
        if let Some(w) = self.anywhere.tray.take() {
            w.close();
        }
        let a = &mut self.anywhere;
        (a.down, a.talks, a.keeps) = (None, false, false);
        (a.goes, a.rings) = (true, true);
        if self.voice.as_ref().is_some_and(|v| v.key == KEY) {
            self.voice = None;
        }
        self.anywhere_go();
        true
    }

    fn anywhere_sends(&mut self) {
        if self.anywhere_words().is_empty() {
            return;
        }
        self.anywhere.goes = true;
        self.anywhere_go();
    }

    /// ⌥↵: a line of the project's Pad, its picture with it, and nothing starts.
    pub fn anywhere_keep(&mut self) {
        self.anywhere.rings = false;
        self.anywhere.keeps = self.pad_on() && !self.anywhere_words().is_empty();
        self.anywhere_sends();
    }

    fn anywhere_go(&mut self) -> bool {
        let files = self.files.get(KEY).cloned().unwrap_or_default();
        if files.iter().any(|f| f.sent.is_none()) {
            return false;
        }
        let words = self.anywhere_words();
        let files: Vec<Value> = files.into_iter().filter_map(|f| f.sent).collect();
        if self.anywhere.rings {
            self.anywhere_shut();
            self.ring_from_afar(&files);
            self.show_new_call();
            return true;
        }
        if self.anywhere.keeps {
            self.anywhere_to_pad(words, &files);
            return true;
        }
        let mut a = self.new_args(&words);
        if !files.is_empty() {
            a["attachments"] = json!(files);
        }
        let back = words.clone();
        let then = Then::new(move |s: &mut Self, r: Result<Value, String>| match r {
            Ok(_) => s.anywhere_notes("Your task has started", back, How::Goes),
            Err(e) => {
                // nothing you wrote is lost: it's in the box the next time
                s.anywhere_again(back);
                s.say(format!("Your task didn't start. {e}"));
                s.anywhere_notes("Your task didn't start", e, How::Failed);
            }
        });
        self.there().cmd("runtime.create", a, For::Then(then));
        self.anywhere_notes("Starting your task", words, How::Goes);
        self.drafts.insert(KEY.to_owned(), TextEdit::new(""));
        self.anywhere_shut();
        true
    }

    /// Says it over the app you're in: the box is gone, and wisp's own window may be behind everything.
    pub(crate) fn anywhere_notes(&mut self, says: &'static str, under: String, how: How) {
        self.anywhere.note = Some((Note { says, under, how }, Instant::now()));
        #[cfg(not(target_arch = "wasm32"))]
        for ms in [0, NOTED + 20] {
            crate::net::later(ms, || {
                if let Some(app) = crate::afloat::handle() {
                    app.update_if(Self::note_beat);
                }
            });
        }
    }

    /// Opens the line's window or closes it, as it should be now.
    pub fn note_beat(&mut self, tx: &mut Tx) -> bool {
        if self.anywhere.note.as_ref().is_some_and(|n| n.1.elapsed().as_millis() >= u128::from(NOTED)) {
            self.anywhere.note = None;
        }
        if self.anywhere.note.is_none() {
            if let Some(w) = self.anywhere.noted.take() {
                w.close();
            }
        } else if self.anywhere.noted.is_none() {
            self.anywhere.noted = Some(tx.open_shared_window(self.noting()));
        }
        true
    }

    fn noting(&self) -> SharedWindowSpec<Self> {
        let k = self.drawn_at();
        let options = WindowOptions::default()
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .click_through(true)
            .min_size((NOTE.0 * k, NOTE.1 * k))
            .macos(|m| m.nonactivating_panel(true).shadow(true).corner_radius(12.0 * k).collection_behavior(EVERYWHERE));
        SharedWindowSpec::new("anywhere-note", "wisp", (NOTE.0 * k, NOTE.1 * k), crate::ui::anywhere::note)
            .options(options)
            .open_inactive()
            .poll(|_, _, tx| {
                if unseen() {
                    tx.set_window_opacity(0.01);
                }
                false
            })
            .on_close(|s, _| s.anywhere.noted = None)
            .on_open_failed(|s, _, _| s.anywhere.noted = None)
            .on_created(|w| {
                // over a Mac's Dock
                let low =
                    rune::OverlayPlacement::Edge { edge: rune::ScreenEdge::Bottom, margin: 110.0, align: rune::Align::Center, inset: 0.0 };
                w.place(rune::DisplayTarget::UnderPointer, low);
            })
    }

    /// Words that didn't go are in the box again, before what was written there since.
    fn anywhere_again(&mut self, mut words: String) {
        let since = self.anywhere_words();
        if !since.is_empty() {
            words = format!("{words}\n{since}");
        }
        self.drafts.insert(KEY.to_owned(), TextEdit::new(words));
    }

    fn anywhere_to_pad(&mut self, words: String, files: &[Value]) {
        let project = self.tasks.projects.list.iter().find(|p| p.id == self.pick.project).map_or_else(String::new, |p| p.path.clone());
        let name = if project.is_empty() { "your".to_owned() } else { format!("{}'s", self.pick.project) };
        let line = json!({ "project": project, "text": words, "files": files });
        let then = Then::new(move |s: &mut Self, r: Result<Value, String>| match r {
            Ok(_) => s.anywhere_notes("Kept", format!("On {name} Pad"), How::Done),
            Err(e) => {
                s.anywhere_again(words);
                s.say(format!("Not kept. {e}"));
                s.anywhere_notes("Not kept", e, How::Failed);
            }
        });
        self.link.cmd("pad.put", json!({ "lines": [line] }), For::Then(then));
        self.drafts.insert(KEY.to_owned(), TextEdit::new(""));
        self.anywhere_shut();
    }

    /// What else can go with it.
    pub fn anywhere_add(&mut self, tx: &mut Tx) {
        let m = PopupMenu::new().item(PopupItem::new("area", "Part of the screen")).item(PopupItem::new("screen", "Whole screen"));
        tx.popup_menu(m, "anywhere-add", |s: &mut Self, picked, _| match picked {
            Some("area") => s.take_shot(Shot::Area),
            Some("screen") => s.take_shot(Shot::Screen),
            _ => {}
        });
    }

    /// Which project it's for.
    pub fn anywhere_project(&mut self, tx: &mut Tx) {
        let mut m = PopupMenu::new();
        for p in &self.projects().list {
            m = m.item(PopupItem::new(p.id.clone(), p.id.clone()));
        }
        tx.popup_menu(m, "anywhere-project", |s: &mut Self, picked, _| {
            if let Some(id) = picked {
                id.clone_into(&mut s.pick.project);
            }
        });
    }
}

/// The box's own keys: it's a window of its own, and none of the page's reach it.
fn box_key(s: &mut App, e: &KeyEvent, _: &mut Tx) -> bool {
    if e.key == Key::Escape && !s.anywhere_unsays() {
        s.anywhere_shut();
    }
    e.key == Key::Escape
}

fn tray_key(s: &mut App, e: &KeyEvent, _: &mut Tx) -> bool {
    if e.key == Key::Escape
        && let Some(w) = s.anywhere.tray.take()
    {
        w.close();
    }
    e.key == Key::Escape
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::at("http://127.0.0.1:9")
    }

    #[test]
    fn the_menu_bar_says_how_many_need_you() {
        assert_eq!((bar_says(0).as_str(), bar_says(3).as_str()), ("", "3"));
    }

    #[test]
    fn its_window_is_as_tall_as_what_is_in_it() {
        assert!(tray_high(0, 0) < tray_high(0, 1) && tray_high(0, 1) < tray_high(1, 1));
        assert!((tray_high(9, 9) - TRAY.1).abs() < f32::EPSILON);
    }

    #[test]
    fn a_picture_is_taken_quietly_of_what_was_asked() {
        assert_eq!(told(Shot::Window(42), "/t/a.png"), ["-x", "-o", "-l42", "/t/a.png"]);
        assert_eq!(told(Shot::Screen, "/t/a.png"), ["-x", "/t/a.png"]);
        assert_eq!(told(Shot::Area, "/t/a.png"), ["-x", "-i", "/t/a.png"]);
    }

    #[test]
    fn its_files_and_words_are_its_own() {
        let mut a = app();
        a.draft().unwrap().insert("half written");
        assert!(a.shot_came(0, "This window.png", vec![1]));
        assert_eq!(a.files.get(KEY).map(Vec::len), Some(1));
        assert!(!a.files.contains_key(""), "not in the app's own box");
        let n = a.files[KEY][0].n;
        a.detach_in(KEY, n);
        assert!(a.files[KEY].is_empty(), "yours to take off");
        assert_eq!(a.draft().unwrap().text, "half written");
    }

    #[test]
    fn esc_while_it_listens_takes_the_words_out_and_starts_nothing() {
        let mut rt = rune::Runtime::new(app(), crate::ui::anywhere::view, SIZE, rune::Env::new(true, 2.0));
        rt.update(|a, _| {
            a.drafts.insert(KEY.to_owned(), TextEdit::new("Hi."));
            a.voice = Some(crate::voice::Voice::test(KEY));
            (a.anywhere.down, a.anywhere.talks) = (Some(Instant::now()), true);
            a.dictated(1, crate::voice::Heard::Words("fix the login".to_owned(), 0));
        });
        let find =
            |rt: &rune::Runtime<App>, k: &str| rt.elements().iter().find(|e| e.key.as_deref() == Some(k) && !e.exiting).map(|e| e.rect);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let (bar, wave) = (find(&rt, "dictating").unwrap(), find(&rt, "dictating-wave").unwrap());
        assert!(wave[2] > 40.0 && bar[0] + bar[2] <= SIZE.0 - 15.0, "{bar:?} {wave:?}");
        assert!(find(&rt, "dictated").is_none(), "letting the key go is Done");
        rt.update(|a, _| {
            assert_eq!(a.anywhere_words(), "Hi. fix the login");
            assert!(a.anywhere_unsays() && !a.anywhere_unsays(), "the next one closes the box");
            a.anywhere_beat();
            assert!(!a.anywhere.goes() && !a.anywhere.talks() && a.voice.is_none());
            assert_eq!(a.anywhere_words(), "Hi.");
        });
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        assert!(find(&rt, "untake").is_some());
        rt.update(|a, _| assert!(a.untake(KEY) && a.anywhere_words() == "Hi. fix the login"));
    }

    #[test]
    fn esc_closes_the_box_and_keeps_its_words() {
        let mut rt = rune::Runtime::new(app(), crate::ui::anywhere::view, SIZE, rune::Env::new(true, 2.0));
        rt.update(|a, tx| {
            assert!(a.anywhere_window().on_key_capture.is_some(), "the main window's keys don't reach this one");
            a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it"));
            a.anywhere.window = Some(tx.open_shared_window(a.anywhere_window()));
            let key = |key| KeyEvent { key, mods: rune::Mods::default() };
            assert!(!box_key(a, &key(Key::Enter), tx) && a.anywhere.open());
            assert!(box_key(a, &key(Key::Escape), tx) && !a.anywhere.open());
            assert_eq!(a.anywhere_words(), "fix it");
        });
    }

    #[test]
    fn what_became_of_it_is_said_over_the_app_youre_in() {
        let mut a = app();
        a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it"));
        assert!(a.anywhere.note().is_none() && a.anywhere_go());
        assert_eq!(a.anywhere.note(), Some(&Note { says: "Starting your task", under: "fix it".to_owned(), how: How::Goes }));
    }

    #[test]
    fn enter_waits_for_the_picture_to_be_up() {
        let mut a = app();
        a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it"));
        a.shot_came(0, "This window.png", vec![1]);
        a.anywhere.goes = true;
        assert!(!a.anywhere_go(), "still on its way");
        assert_eq!(a.anywhere_words(), "fix it");
        let n = a.files[KEY][0].n;
        a.attached(KEY, n, Ok(json!({ "id": "f", "name": "This window.png", "mime": "image/png", "size": 1 })));
        assert!(a.anywhere_go());
        assert_eq!(a.anywhere_words(), "", "it went");
        assert!(!a.files.contains_key(KEY) && !a.anywhere.goes());
    }

    #[test]
    fn a_call_takes_the_picture_and_leaves_the_words() {
        let mut rt = rune::Runtime::new(app(), crate::ui::anywhere::view, SIZE, rune::Env::new(true, 2.0));
        rt.update(|a, tx| {
            a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it"));
            a.shot_came(0, "This window.png", vec![1]);
            assert!(a.anywhere_call(tx) && a.call.is_none() && a.anywhere.rings(), "its picture is on its way");
            let n = a.files[KEY][0].n;
            a.attached(KEY, n, Ok(json!({ "id": "f", "name": "This window.png", "mime": "image/png", "size": 1 })));
            assert!(a.anywhere_beat());
            let c = a.call.as_ref().unwrap();
            assert_eq!(c.adding.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["This window.png"]);
            assert!(!a.anywhere.rings() && !a.files.contains_key(KEY));
            assert_eq!(a.anywhere_words(), "fix it");
            assert!(a.page != crate::state::Page::Calls, "the app stays where it was");
            a.hang_up();
        });
    }

    /// All that can be under your words fits the box, with the longest of the usual names.
    #[test]
    fn call_fits_beside_keep_on_pad() {
        let mut a = app();
        for k in ["call.on", ON, crate::pad::SHOW] {
            a.conf.insert(k.to_owned(), json!({ "value": true }));
        }
        a.pick.project = "wisp-header-activity".to_owned();
        a.pick.agent = "antigravity".to_owned();
        a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it"));
        let mut rt = rune::Runtime::new(a, crate::ui::anywhere::view, SIZE, rune::Env::new(true, 2.0));
        rt.frame(1.0 / 60.0);
        let at = |k: &str| rt.elements().iter().find(|e| e.key.as_deref() == Some(k)).unwrap().rect;
        let (keep, call, send) = (at("anywhere-keep"), at("anywhere-call"), at("anywhere-send"));
        assert!(keep[0] + keep[2] <= call[0] && call[0] + call[2] <= send[0], "{keep:?} {call:?} {send:?}");
        assert!(send[0] + send[2] <= SIZE.0 - 15.0, "{send:?}");
    }

    #[test]
    fn kept_on_the_pad_no_task_starts_and_the_picture_goes_along() {
        let mut a = app();
        a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it later"));
        a.anywhere_keep();
        assert!(!a.anywhere.keeps(), "only while there's a Pad");
        a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it later"));
        a.conf.insert(crate::pad::SHOW.to_owned(), json!(true));
        assert!(a.shot_came(a.anywhere.turn, "This window.png", vec![1]));
        a.anywhere_keep();
        assert!(a.anywhere.keeps() && a.anywhere.goes(), "its picture is on its way");
        let n = a.files[KEY][0].n;
        a.attached(KEY, n, Ok(json!({ "id": "f", "name": "This window.png", "mime": "image/png", "size": 1 })));
        assert!(a.anywhere_go());
        assert!(a.anywhere_words().is_empty() && !a.anywhere.keeps());
        a.anywhere_keep();
        assert!(!a.anywhere.keeps(), "nothing to keep: the next Enter starts a task");
    }

    #[test]
    fn a_picture_of_a_box_you_closed_is_let_go() {
        let mut a = app();
        a.anywhere_closed();
        assert!(!a.shot_came(0, "This window.png", vec![1]));
        assert!(!a.files.contains_key(KEY));
    }

    #[test]
    fn closing_keeps_the_words_and_not_the_pictures() {
        let mut a = app();
        a.drafts.insert(KEY.to_owned(), TextEdit::new("fix it"));
        a.shot_came(0, "This window.png", vec![1]);
        a.anywhere_closed();
        assert_eq!(a.anywhere_words(), "fix it");
        assert!(!a.files.contains_key(KEY));
    }

    #[test]
    fn words_that_didnt_go_never_take_the_place_of_newer_ones() {
        let mut a = app();
        a.anywhere_again("first".to_owned());
        assert_eq!(a.anywhere_words(), "first");
        a.anywhere_again("before".to_owned());
        assert_eq!(a.anywhere_words(), "before\nfirst");
    }
}
