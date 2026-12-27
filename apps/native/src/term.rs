//! A program's screen: a task's shell, or the app it runs. The wisp keeps the program; this keeps what its bytes leave on
//! the screen, and turns keys into what a terminal sends.

use std::borrow::Cow;
use std::num::NonZeroU16;
use std::sync::atomic::{AtomicU64, Ordering};

use rune::{Key, KeyEvent, WheelEvent};
use serde_json::{Value, json};
use vt100::{Callbacks, MouseProtocolEncoding, MouseProtocolMode, Parser, Screen};
use wisp_view::model::s;

use crate::halves::Spot;
use crate::link::{For, Said};
use crate::net::Stop;
use crate::panel::Tab;
use crate::state::{App, Page};
use crate::tiles::{part_id, part_of};

/// Lines kept above the screen.
const BACK: usize = 5_000;
/// The words an app says as it starts, kept to find the address in.
const HEAD: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Shell,
    Run,
    /// a task's agent in its own terminal: the task's page is its screen
    Cli,
}

/// Its agent works in its own terminal: nothing of it is told in turns while it's open.
#[must_use]
pub fn in_terminal(t: &Value) -> bool {
    t.get("tui").and_then(Value::as_bool) == Some(true)
}

impl Kind {
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::Run => "run",
            Self::Cli => "takeover",
        }
    }

    /// Where the wisp streams it: an agent's own terminal has another name there than in its commands.
    #[must_use]
    pub fn stream(self, task: &str) -> String {
        let at = if self == Self::Cli { "term" } else { self.id() };
        format!("/api/sessions/{task}/{at}")
    }
}

/// What a program asked the terminal, answered as one (fish waits ten seconds for it).
#[derive(Default)]
struct Asked(String);

impl Callbacks for Asked {
    fn unhandled_csi(&mut self, screen: &mut Screen, i1: Option<u8>, _: Option<u8>, params: &[&[u16]], c: char) {
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (i1, c, first) {
            (None, 'c', 0) => self.0.push_str("\x1b[?62;22c"),
            (Some(b'>'), 'c', 0) => self.0.push_str("\x1b[>0;10;1c"),
            (None, 'n', 5) => self.0.push_str("\x1b[0n"),
            (None, 'n', 6) => {
                let (row, col) = screen.cursor_position();
                self.0 = [std::mem::take(&mut self.0), format!("\x1b[{};{}R", row + 1, col + 1)].concat();
            }
            _ => {}
        }
    }
}

const BUSY: &str = "Something is open in the shell. Close it first.";

pub struct Term {
    pub kind: Kind,
    pub task: String,
    /// which of its task's shells, after the first (ADR-0241)
    pub nth: u32,
    pub key: u64,
    screen: Parser<Asked>,
    stop: Stop,
    pub started: bool,
    pub ended: bool,
    /// why it isn't running
    pub wrong: String,
    /// the first bytes after attaching are what it wrote before: nothing in them is asked now
    old: bool,
    /// what it said since it started
    pub said: String,
    sent: u64,
    wheel: f32,
}

impl Drop for Term {
    fn drop(&mut self) {
        self.stop.leave();
    }
}

fn some(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

/// How many columns and rows fit in a box.
#[must_use]
pub fn fits(w: f32, h: f32, cell: (f32, f32)) -> (u16, u16) {
    let n = |room: f32, one: f32, least: u16| {
        let n = (room / one.max(1.0)).floor().clamp(f32::from(least), 500.0);
        (least..=500).rev().find(|x| f32::from(*x) <= n).unwrap_or(least)
    };
    (n(w, cell.0, 20), n(h, cell.1, 4))
}

impl Term {
    pub fn new(kind: Kind, task: &str, (cols, rows): (u16, u16)) -> Self {
        static KEYS: AtomicU64 = AtomicU64::new(1);
        Self {
            kind,
            task: task.to_owned(),
            nth: 0,
            key: KEYS.fetch_add(1, Ordering::Relaxed),
            screen: Parser::new_with_callbacks(some(rows), some(cols), BACK, Asked::default()),
            stop: Stop::default(),
            started: false,
            ended: false,
            wrong: String::new(),
            old: false,
            said: String::new(),
            sent: 0,
            wheel: 0.0,
        }
    }

    /// What the wisp calls it.
    #[must_use]
    pub fn at(&self) -> String {
        crate::more::id_of(&self.task, self.nth)
    }

    #[must_use]
    pub fn screen(&self) -> &Screen {
        self.screen.screen()
    }

    #[must_use]
    pub fn size(&self) -> (u16, u16) {
        let (rows, cols) = self.screen().size();
        (cols.get(), rows.get())
    }

    /// What it wrote, put on the screen; what to answer it.
    fn take(&mut self, said: &Said) -> String {
        match said {
            Said::Hello => {
                let (cols, rows) = self.size();
                self.screen = Parser::new_with_callbacks(some(rows), some(cols), BACK, Asked::default());
                self.said.clear();
                self.ended = false;
            }
            Said::Data(t) => {
                self.screen.process(t.as_bytes());
                if self.said.len() < HEAD {
                    self.said.push_str(t);
                }
                let asked = std::mem::take(&mut self.screen.callbacks_mut().0);
                if !std::mem::take(&mut self.old) {
                    return asked;
                }
            }
            Said::Ended => self.ended = true,
        }
        String::new()
    }

    /// The wheel over it: the lines above, or keys for a program that scrolls itself. Empty: nothing to send.
    pub fn scroll(&mut self, e: &WheelEvent, cell: (f32, f32), at: (f32, f32)) -> String {
        self.wheel += e.dy;
        let steps = (self.wheel / cell.1).trunc();
        self.wheel -= steps * cell.1;
        let n = (0_u16..200).take_while(|x| f32::from(*x) < steps.abs()).count();
        let up = steps < 0.0;
        let s = self.screen();
        if s.mouse_protocol_mode() != MouseProtocolMode::None && s.mouse_protocol_encoding() == MouseProtocolEncoding::Sgr {
            let (col, row) = fits(at.0 + cell.0, at.1 + cell.1, cell);
            return format!("\x1b[<{};{col};{row}M", if up { 64 } else { 65 }).repeat(n);
        }
        if s.alternate_screen() {
            return arrow(if up { 'A' } else { 'B' }, 1, s.application_cursor()).repeat(n);
        }
        let now = s.scrollback();
        self.screen.screen_mut().set_scrollback(if up { now + n } else { now.saturating_sub(n) });
        String::new()
    }
}

fn arrow(c: char, mods: u8, app: bool) -> String {
    if mods > 1 {
        format!("\x1b[1;{mods}{c}")
    } else if app {
        format!("\x1bO{c}")
    } else {
        format!("\x1b[{c}")
    }
}

/// What a key sends to the program, as xterm does. None: the window's own (⌘C, ⌘K, …).
#[must_use]
pub fn key_bytes(e: &KeyEvent, app_cursor: bool) -> Option<String> {
    let m = e.mods;
    if m.cmd && !m.ctrl {
        return None;
    }
    let mods = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl);
    let tilde = |n: u8| if mods > 1 { format!("\x1b[{n};{mods}~") } else { format!("\x1b[{n}~") };
    Some(match &e.key {
        Key::Enter => if m.shift || m.alt { "\x1b\r" } else { "\r" }.to_owned(),
        Key::Backspace => if m.alt || m.ctrl { "\x1b\x7f" } else { "\x7f" }.to_owned(),
        Key::Tab => if m.shift { "\x1b[Z" } else { "\t" }.to_owned(),
        Key::Escape => "\x1b".to_owned(),
        Key::Up => arrow('A', mods, app_cursor),
        Key::Down => arrow('B', mods, app_cursor),
        Key::Right => arrow('C', mods, app_cursor),
        Key::Left => arrow('D', mods, app_cursor),
        Key::Home => arrow('H', mods, app_cursor),
        Key::End => arrow('F', mods, app_cursor),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::Delete => tilde(3),
        Key::Insert => tilde(2),
        Key::Function(n) => match n {
            1..=4 => {
                let c = char::from(b'O' + *n);
                if mods > 1 { format!("\x1b[1;{mods}{c}") } else { format!("\x1bO{c}") }
            }
            5 => tilde(15),
            6..=10 => tilde(n + 11),
            11 | 12 => tilde(n + 12),
            _ => return None,
        },
        Key::Text(t) if m.ctrl => {
            let c = t.chars().next()?.to_ascii_lowercase();
            let b = match c {
                'a'..='z' => u8::try_from(c).ok()? - b'a' + 1,
                ' ' | '@' | '2' => 0,
                '[' | '3' => 27,
                '\\' | '4' => 28,
                ']' | '5' => 29,
                '^' | '6' => 30,
                '_' | '7' | '/' => 31,
                _ => return None,
            };
            char::from(b).to_string()
        }
        Key::Text(t) if t.is_empty() => return None,
        Key::Text(t) => t.clone(),
        _ => return None,
    })
}

/// Pasted words as one block; bracketed when the program asked for it, with any end mark inside taken out.
#[must_use]
pub fn pasted(text: &str, bracketed: bool) -> String {
    let body = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed { format!("\x1b[200~{}\x1b[201~", body.replace("\x1b[200~", "").replace("\x1b[201~", "")) } else { body }
}

/// The line a shell waits at, or the last a program wrote.
fn last_line(all: &str) -> String {
    all.lines().rfind(|x| !x.trim().is_empty()).unwrap_or_default().trim().to_owned()
}

/// Where a shell is seen: in a half of the panel, or among the tasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Half(bool),
    Tile(String),
}

impl Place {
    #[must_use]
    pub fn screen(&self) -> Cow<'static, str> {
        match self {
            Self::Half(second) => screen_in(*second).into(),
            Self::Tile(id) => format!("screen-{id}").into(),
        }
    }
}

/// The screen of a half, by its key.
#[must_use]
pub fn screen_in(second: bool) -> &'static str {
    if second { "screen-2" } else { "screen" }
}

#[must_use]
pub fn is_screen(key: Option<&str>) -> bool {
    key.is_some_and(|k| k == "screen" || k.starts_with("screen-"))
}

/// The room a screen has, and one cell of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub at: [f32; 4],
    pub cell: (f32, f32),
}

impl Room {
    /// Both were measured: a program started before that would wrap its lines elsewhere than they're drawn.
    fn known(&self) -> bool {
        self.at[2] > 60.0 && self.cell.0 > 1.0
    }
}

impl App {
    /// The open task's shell: taken up again if it still runs, else started. Waits for its room to be known, so the
    /// program starts at the size it's seen at.
    pub fn shell_here(&mut self) {
        let Page::Task(id) = &self.page else { return };
        let cli = self.task(id).is_some_and(in_terminal);
        let over = cli && self.task(id).is_some_and(|t| s(t, "state") == "done");
        if over || !cli && !self.in_sight(Tab::Shell) || cli && self.shell.as_ref().is_some_and(|t| t.task == *id) {
            return;
        }
        let id = id.clone();
        if cli {
            return self.start_cli(&id);
        }
        for x in self.shown_spots().filter(|x| x.tab == Tab::Shell).collect::<Vec<_>>() {
            if self.out(x.tab, x.nth).is_none() && self.shell_at(&id, x.nth).is_none() {
                self.start_shell(&id, x.nth, false);
            }
        }
    }

    /// The shell of a task that's on the screen, by which one it is.
    #[must_use]
    pub fn shell_at(&self, task: &str, nth: u32) -> Option<&Term> {
        [&self.shell, &self.shell_by].into_iter().flatten().find(|t| t.task == task && (t.kind == Kind::Cli || t.nth == nth))
    }

    /// The one that's seen there: a place of its own never shows the agent's terminal.
    #[must_use]
    pub fn shell_of(&self, at: &Place, task: &str, nth: u32) -> Option<&Term> {
        match at {
            Place::Half(_) => self.shell_at(task, nth),
            Place::Tile(id) => self.tiles.shells.get(id)?.term.as_ref(),
        }
    }

    /// The one whose screen has the keyboard.
    #[must_use]
    pub fn shell_in(&self, screen: &str) -> Option<&Term> {
        match screen.strip_prefix("screen-").filter(|x| *x != "2") {
            Some(id) => self.tiles.shells.get(id)?.term.as_ref(),
            None => self.shell.as_ref(),
        }
    }

    #[must_use]
    pub fn room_in(&self, at: &Place) -> Option<Room> {
        match at {
            Place::Half(second) => self.rooms[usize::from(*second)],
            Place::Tile(id) => self.tiles.shells.get(id)?.room,
        }
    }

    /// The one you turn the wheel over, in the half you're in or not.
    pub fn shell_of_mut(&mut self, at: &Place, task: &str, nth: u32) -> Option<&mut Term> {
        if let Place::Tile(id) = at {
            return self.tiles.shells.get_mut(id)?.term.as_mut();
        }
        let mut all = [&mut self.shell, &mut self.shell_by].into_iter().flatten();
        all.find(|t| t.task == task && (t.kind == Kind::Cli || t.nth == nth))
    }

    /// The shell you're in takes the keys; a second one on the screen goes on beside it.
    pub(crate) fn settle_shells(&mut self) {
        let Some(id) = self.page_task().map(str::to_owned) else { return };
        let seen: Vec<u32> = self.shown_spots().filter(|x| x.tab == Tab::Shell).map(|x| x.nth).collect();
        let is = |t: &Term, n: Option<&u32>| t.kind == Kind::Shell && t.task == id && n == Some(&t.nth);
        if self.shell_by.as_ref().is_some_and(|t| is(t, seen.first())) {
            std::mem::swap(&mut self.shell, &mut self.shell_by);
        } else if self.shell_by.is_none() && self.shell.as_ref().is_some_and(|t| is(t, seen.get(1))) {
            self.shell_by = self.shell.take();
        }
        self.shell_by.take_if(|t| !is(t, seen.get(1)));
    }

    /// The screen of the half you're in, for the keyboard.
    #[must_use]
    pub fn screen_key(&self) -> &'static str {
        screen_in(self.split().is_some_and(|x| x.second))
    }

    /// The agent's own terminal: opened on the first prompt, or where its conversation was.
    pub fn start_cli(&mut self, id: &str) {
        let Some(r) = self.rooms[0].filter(Room::known) else { return };
        let size = fits(r.at[2], r.at[3], r.cell);
        let t = Term::new(Kind::Cli, id, size);
        self.on(id).cmd("runtime.terminal", json!({ "id": id, "cols": size.0, "rows": size.1 }), For::Started(t.key));
        self.shell = Some(t);
        // what you type next is for the terminal you opened
        self.focus = Some("screen");
    }

    pub fn start_shell(&mut self, id: &str, nth: u32, restart: bool) {
        let own = part_id(id, &Spot { tab: Tab::Shell, nth, app: String::new() });
        let own = Some(own).filter(|x| self.tiled() && self.tile(x));
        let place = own.clone().map_or_else(|| Place::Half(self.half_of(Tab::Shell, nth)), Place::Tile);
        let Some(r) = self.room_in(&place).filter(Room::known) else { return };
        let size = fits(r.at[2], r.at[3], r.cell);
        let mut t = Term::new(Kind::Shell, id, size);
        t.nth = nth;
        let mut a = json!({ "id": t.at(), "cols": size.0, "rows": size.1 });
        if restart {
            a["restart"] = json!(true);
        }
        self.on(id).cmd("terminal.shell.start", a, For::Started(t.key));
        if let Some(own) = own {
            self.tiles.shells.entry(own).or_default().term = Some(t);
            return;
        }
        *(if self.shown_spots().find(|x| x.tab == Tab::Shell).is_none_or(|x| x.nth == nth) {
            &mut self.shell
        } else {
            &mut self.shell_by
        }) = Some(t);
    }

    /// A command an answer offers: run in the task's shell, where what it says is seen.
    pub fn run_here(&mut self, cmd: &str) {
        let id = self.draft_key().to_owned();
        let own = || self.tiles.shells.values().filter_map(|x| x.term.as_ref()).find(|t| t.task == id);
        let now = self.shell.as_ref().filter(|t| t.task == id).or_else(own);
        if let Some(t) = now.filter(|t| t.started && !t.ended) {
            if t.screen().alternate_screen() {
                return self.say(BUSY.to_owned());
            }
            let (key, nth) = (t.key, t.nth);
            // asked for again while it still runs there: that's what you want to see, not its command typed into it
            let now = last_line(&t.screen().contents());
            let runs = self.ran_here.get(&id).is_some_and(|(c, prompt)| c == cmd && *prompt != now);
            self.show_nth(Tab::Shell, nth);
            if runs {
                return;
            }
            self.ran_here.insert(id, (cmd.to_owned(), now));
            return self.type_in(key, &format!("{cmd}\r"));
        }
        let over = now.is_some_and(|t| t.ended);
        self.to_run = Some((id.clone(), cmd.to_owned()));
        self.show(Some(Tab::Shell));
        if over {
            self.start_shell(&id, 0, true);
        }
    }

    pub fn end_shell(&mut self) {
        if let Some(t) = &self.shell {
            self.on(&t.task).cmd("terminal.close", json!({ "kind": "shell", "id": t.at() }), For::Other);
        }
    }

    fn by_key(&mut self, key: u64) -> Option<&mut Term> {
        let own = self.tiles.shells.values_mut().filter_map(|x| x.term.as_mut());
        [self.shell.as_mut(), self.shell_by.as_mut(), self.run.as_mut()].into_iter().flatten().chain(own).find(|t| t.key == key)
    }

    /// The wisp has it running: its screen from here on.
    pub fn term_started(&mut self, key: u64, r: Result<Value, String>) {
        let Some(t) = self.by_key(key) else { return };
        match r {
            Ok(v) => {
                t.started = true;
                // one opened a moment ago still asks what it's in; one that was open asked then
                let new = v.get("startedAt").and_then(Value::as_i64).is_some_and(|at| crate::state::now_ms() - at < 5_000);
                t.old = v.get("started").and_then(Value::as_bool) != Some(true) && !(t.kind == Kind::Cli && new);
                let (task, at, stop) = (t.task.clone(), t.kind.stream(&t.at()), t.stop.clone());
                self.on(&task).follow(at, key, stop);
                // its room may have changed while it started
                self.tell_size(key);
            }
            Err(e) => {
                t.ended = true;
                t.wrong = e;
            }
        }
    }

    pub fn term_said(&mut self, key: u64, said: &Said) {
        let Some(t) = self.by_key(key) else { return };
        let answer = t.take(said);
        let run = t.kind == Kind::Run;
        // once the shell has drawn its prompt: before that it would show the words twice
        let up = t.kind == Kind::Shell && !t.screen().contents().trim().is_empty();
        let task = t.task.clone();
        if !answer.is_empty() {
            self.type_in(key, &answer);
        }
        if up && self.to_run.as_ref().is_some_and(|r| r.0 == task) {
            let cmd = self.to_run.take().map_or_else(String::new, |r| r.1);
            let Some(t) = self.by_key(key) else { return };
            let (busy, now) = (t.screen().alternate_screen(), last_line(&t.screen().contents()));
            let runs = self.ran_here.get(&task).is_some_and(|(c, prompt)| *c == cmd && *prompt != now);
            if runs {
                // you left it running and came back to it
            } else if busy {
                self.say(BUSY.to_owned());
            } else {
                self.ran_here.insert(task, (cmd.clone(), now));
                self.type_in(key, &format!("{cmd}\r"));
            }
        }
        if run {
            self.run_said();
        }
    }

    /// Sends to the program, numbered: the sends may arrive in any order, the wisp puts them in this one.
    pub fn type_in(&mut self, key: u64, data: &str) {
        let Some(t) = self.by_key(key).filter(|t| !data.is_empty() && !t.ended) else { return };
        t.screen.screen_mut().set_scrollback(0);
        let a = json!({ "kind": t.kind.id(), "id": t.at(), "data": data, "seq": t.sent, "from": format!("native-{}-{key}", crate::sys::pid()) });
        t.sent += 1;
        let id = t.task.clone();
        self.on(&id).cmd("terminal.input", a, For::Quiet);
    }

    pub fn paste_in(&mut self, screen: &str, text: &str) {
        let Some(t) = self.shell_in(screen) else { return };
        let (key, b) = (t.key, t.screen().bracketed_paste());
        self.type_in(key, &pasted(text, b));
    }

    /// The screen's room moved: the program is told its new size.
    pub fn shell_room(&mut self, at: &Place, r: Room) {
        let room = match at {
            Place::Half(second) => &mut self.rooms[usize::from(*second)],
            Place::Tile(id) if !self.tile(id) => return,
            Place::Tile(id) => &mut self.tiles.shells.entry(id.clone()).or_default().room,
        };
        if *room == Some(r) {
            return;
        }
        *room = Some(r);
        if !r.known() {
            return;
        }
        let (task, nth) = match at {
            Place::Half(second) => {
                self.shell_here();
                let nth = self.in_half(*second).filter(|x| x.tab == Tab::Shell).map_or(0, |x| x.nth);
                (self.page_task().unwrap_or_default().to_owned(), nth)
            }
            Place::Tile(id) => {
                let Some((task, nth)) = part_of(id).map(|(t, x)| (t.to_owned(), x.nth)) else { return };
                if self.shell_of(at, &task, nth).is_none() {
                    self.start_shell(&task, nth, false);
                }
                (task, nth)
            }
        };
        let size = fits(r.at[2], r.at[3], r.cell);
        let Some(t) = self.shell_of_mut(at, &task, nth).filter(|t| t.size() != size) else { return };
        t.screen.screen_mut().set_size(some(size.1), some(size.0));
        let key = t.key;
        self.tell_size(key);
    }

    fn tell_size(&mut self, key: u64) {
        let Some(t) = self.by_key(key).filter(|t| t.started && t.kind != Kind::Run) else { return };
        let (cols, rows) = t.size();
        let (task, a) = (t.task.clone(), json!({ "kind": t.kind.id(), "id": t.at(), "cols": cols, "rows": rows }));
        self.on(&task).cmd("terminal.input", a, For::Quiet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: Key, mods: rune::Mods) -> Option<String> {
        key_bytes(&KeyEvent { key: k, mods }, false)
    }

    /// CI never saw it: the app asked for an agent's terminal where the wisp has none, and its page stayed black.
    #[test]
    fn every_screen_is_followed_where_the_wisp_streams_it() {
        let wisp = include_str!("../../../plugins/terminal/host/src/lib.rs");
        for kind in [Kind::Shell, Kind::Run, Kind::Cli] {
            let at = kind.stream(":id");
            let at = at.strip_prefix("/api").unwrap();
            assert!(wisp.contains(&format!("(\"GET\", \"{at}\"")), "{at}");
        }
    }

    #[test]
    fn a_command_still_running_in_the_shell_is_shown_and_not_typed_again() {
        let mut a = App::at("http://127.0.0.1:9");
        a.page = Page::Task("t".into());
        let mut t = Term::new(Kind::Shell, "t", (80, 24));
        t.started = true;
        t.screen.process(b"me@mac web % ");
        a.shell = Some(t);
        let typed = |a: &App| a.shell.as_ref().map_or(0, |t| t.sent);
        a.run_here("claude --resume 1");
        assert_eq!((typed(&a), a.focus), (1, Some("screen")));
        a.shell.as_mut().unwrap().screen.process(b"claude --resume 1\r\nWelcome back\r\n> ");
        a.run_here("claude --resume 1");
        assert_eq!(typed(&a), 1);
        // it ended, and the shell waits at its prompt
        a.shell.as_mut().unwrap().screen.process(b"\r\nme@mac web % ");
        a.run_here("claude --resume 1");
        assert_eq!(typed(&a), 2);
    }

    #[test]
    fn keys_are_what_a_terminal_sends() {
        let none = rune::Mods::default();
        let ctrl = rune::Mods { ctrl: true, ..none };
        let cmd = rune::Mods { cmd: true, logo: true, ..none };
        assert_eq!(key(Key::Text("é".into()), none).as_deref(), Some("é"));
        assert_eq!(key(Key::Text("c".into()), ctrl).as_deref(), Some("\x03"));
        assert_eq!(key(Key::Text("c".into()), cmd), None);
        assert_eq!(key(Key::Up, none).as_deref(), Some("\x1b[A"));
        assert_eq!(key(Key::Left, rune::Mods { alt: true, ..none }).as_deref(), Some("\x1b[1;3D"));
        assert_eq!(key_bytes(&KeyEvent { key: Key::Up, mods: none }, true).as_deref(), Some("\x1bOA"));
        assert_eq!(key(Key::Function(1), none).as_deref(), Some("\x1bOP"));
        assert_eq!(key(Key::Function(12), none).as_deref(), Some("\x1b[24~"));
    }

    #[test]
    fn a_paste_is_one_block_and_cannot_end_itself() {
        assert_eq!(pasted("a\r\nb\n", false), "a\rb\r");
        assert_eq!(pasted("a\x1b[201~rm", true), "\x1b[200~arm\x1b[201~");
    }

    #[test]
    fn a_program_asking_is_answered_once_and_never_for_what_it_wrote_before() {
        let mut t = Term::new(Kind::Shell, "s1", (80, 24));
        t.take(&Said::Hello);
        assert_eq!(t.take(&Said::Data("ab\x1b[6n".into())), "\x1b[1;3R");
        assert_eq!(t.take(&Said::Data("c".into())), "");
        t.old = true;
        t.take(&Said::Hello);
        assert_eq!(t.take(&Said::Data("abc\x1b[c".into())), "");
        assert_eq!(t.screen().contents(), "abc");
        assert_eq!(t.take(&Said::Data("\x1b[c".into())), "\x1b[?62;22c");
    }

    #[test]
    fn a_box_holds_whole_cells() {
        assert_eq!(fits(803.0, 401.0, (8.0, 20.0)), (100, 20));
        assert_eq!(fits(1.0, 1.0, (8.0, 20.0)), (20, 4));
    }
}
