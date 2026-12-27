//! A new task from any app (ADR-0271): ⌥W opens a small box over what you're in, with a picture of that window in it.
//! Held, it listens, and letting go sends what you said. The box has words and files of its own: what's half written in
//! the app stays as it is.

use rune::{PopupItem, PopupMenu, SharedWindowSpec, TextEdit, Tx, WindowOptions};
use serde_json::{Value, json};

use crate::link::{Bytes, For, Then};
use crate::state::App;
use crate::sys::Instant;
use crate::voice::Phase;

/// Whether the key is this app's: off, until switched on.
pub const ON: &str = "runtime.anywhere";
/// What the box's words and files are kept under, beside the tasks' own.
pub const KEY: &str = "~anywhere";
/// The box's field.
pub const FIELD: &str = "anywhere-in";
/// Held for longer than this, the key means "listen".
const HOLD: u128 = 300;
const SIZE: (f32, f32) = (620.0, 176.0);
/// macOS: on every desktop, beside an app that fills the screen, and out of the way of the key that goes through an app's windows.
const EVERYWHERE: usize = 1 | 1 << 6 | 1 << 8;

#[derive(Default)]
pub struct Anywhere {
    #[cfg(target_os = "macos")]
    key: Option<wisp_mac::hotkey::Held>,
    /// another app has the key: said once
    taken: bool,
    /// since when the key is down
    down: Option<Instant>,
    /// it's held, and what you say goes in the box
    talks: bool,
    /// it goes once its files are up and its last word is in
    goes: bool,
    window: Option<rune::WindowHandle>,
    /// counts the pictures, so a late one of a box you closed is let go
    turn: u64,
}

impl Anywhere {
    #[must_use]
    pub fn open(&self) -> bool {
        self.window.is_some()
    }

    #[must_use]
    pub fn talks(&self) -> bool {
        self.talks
    }

    #[must_use]
    pub fn goes(&self) -> bool {
        self.goes
    }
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
    pub fn anywhere_beat(&mut self, tx: &mut Tx) -> bool {
        self.hold_key();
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
            return self.anywhere_go(tx);
        }
        false
    }

    #[cfg(target_os = "macos")]
    fn hold_key(&mut self) {
        let on = *self.conf(ON) == Value::Bool(true) && !self.solo;
        if !on {
            self.anywhere.key = None;
            self.anywhere.taken = false;
        } else if self.anywhere.key.is_none() && !self.anywhere.taken {
            wisp_mac::hotkey::on_key(|down| {
                if let Some(app) = crate::afloat::handle() {
                    app.update_if(move |s: &mut Self, tx| if down { s.key_down(tx) } else { s.key_up() });
                }
            });
            self.anywhere.key = wisp_mac::hotkey::hold();
            if self.anywhere.key.is_none() {
                self.anywhere.taken = true;
                self.say("Another app has \u{2325}W, so it can't start a task from here".to_owned());
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn hold_key(&mut self) {}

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
                app.update_if(|s: &mut Self, tx| {
                    s.anywhere_beat(tx);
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
        if !wisp_mac::front::may_see() {
            wisp_mac::front::ask_to_see();
            return;
        }
        if let Some(n) = wisp_mac::front::window() {
            self.take_shot(Shot::Window(n));
        }
    }

    /// Takes a picture where nothing waits for it, and puts it in the box.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_shot(&mut self, shot: Shot) {
        let turn = self.anywhere.turn;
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

    fn shot_came(&mut self, turn: u64, name: &str, png: Vec<u8>) -> bool {
        let fits = turn == self.anywhere.turn;
        if fits {
            self.attach_in(KEY, name.to_owned(), Bytes::Here(png));
        }
        fits
    }

    fn anywhere_window(&self) -> SharedWindowSpec<Self> {
        let k = self.drawn_at();
        let options = WindowOptions::default()
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .click_through(unseen())
            .macos(|m| m.nonactivating_panel(true).shadow(true).corner_radius(16.0 * k).collection_behavior(EVERYWHERE));
        SharedWindowSpec::new("anywhere", "New task", (SIZE.0 * k, SIZE.1 * k), crate::ui::anywhere::view)
            .options(options)
            .poll(|s, _, tx| {
                if unseen() {
                    tx.set_window_opacity(0.01);
                }
                if tx.focused().is_none() {
                    tx.focus_when_shown(FIELD, false);
                }
                s.anywhere_beat(tx)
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
        (a.window, a.down, a.talks, a.goes) = (None, None, false, false);
        a.turn += 1;
        self.files.remove(KEY);
        if self.voice.as_ref().is_some_and(|v| v.key == KEY) {
            self.voice = None;
        }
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
    pub fn anywhere_send(&mut self, tx: &mut Tx) {
        if self.anywhere_words().is_empty() {
            return;
        }
        self.anywhere.goes = true;
        self.anywhere_go(tx);
    }

    fn anywhere_go(&mut self, _: &mut Tx) -> bool {
        let files = self.files.get(KEY).cloned().unwrap_or_default();
        if files.iter().any(|f| f.sent.is_none()) {
            return false;
        }
        let words = self.anywhere_words();
        let files: Vec<Value> = files.into_iter().filter_map(|f| f.sent).collect();
        let mut a = self.new_args(&words);
        if !files.is_empty() {
            a["attachments"] = json!(files);
        }
        let back = words.clone();
        let then = Then::new(move |s: &mut Self, r: Result<Value, String>| match r {
            Ok(_) => s.say("Your task has started".to_owned()),
            Err(e) => {
                // nothing you wrote is lost: it's in the box the next time
                s.drafts.insert(KEY.to_owned(), TextEdit::new(back));
                s.say(format!("Your task didn't start. {e}"));
            }
        });
        self.there().cmd("runtime.create", a, For::Then(then));
        self.drafts.insert(KEY.to_owned(), TextEdit::new(""));
        self.anywhere_shut();
        true
    }

    /// What else can go with it.
    pub fn anywhere_add(&mut self, tx: &mut Tx) {
        let m = PopupMenu::new().item(PopupItem::new("area", "Part of the screen")).item(PopupItem::new("screen", "Whole screen"));
        tx.popup_menu(m, "anywhere-add", |s: &mut Self, picked, _| {
            #[cfg(not(target_arch = "wasm32"))]
            match picked {
                Some("area") => s.take_shot(Shot::Area),
                Some("screen") => s.take_shot(Shot::Screen),
                _ => {}
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::at("http://127.0.0.1:9")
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
}
