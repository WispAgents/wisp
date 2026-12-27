//! A plugin's button in the prompt box (ADR-0237): what a press starts, and what its code may then do with the box. It
//! puts words where you are, or reads what's there when it asked to, and both only just after you pressed it. Nothing
//! here sends, picks an agent or a mode, or hears a key: there's nothing to ask for.

use std::time::Duration;

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::piece::Piece;
use crate::state::App;
use crate::sys::Instant;

/// The buttons the box has room for at most, whoever they're from. The others are in the + menu.
pub const MOST: usize = 4;
/// The longest words one puts there at once.
const LONGEST: usize = 4_000;
/// A page of its own says you pressed something in it for as long as its browser does: once in this long counts.
const AGAIN: Duration = Duration::from_secs(1);

/// The box one was pressed in, and what it did since.
#[derive(Debug, Clone, Default)]
pub struct Into {
    /// whose words are in it: a task's, a member's, or what a new task starts with
    pub draft: String,
    /// it's the box of the task beside
    pub side: bool,
    /// it has no card: its code runs and that's all
    pub silent: bool,
    /// it asked to read what's in the box, and you were told
    pub reads: bool,
    /// when it last put words in, and last read
    put: Option<Instant>,
    read: Option<Instant>,
}

/// Words as they'll be seen: nothing that hides them, turns them round or pushes them out of sight.
pub(crate) fn seen(text: &str) -> String {
    let mut out = String::new();
    let (mut lines, mut gaps) = (0, 0);
    for c in text.replace("\r\n", "\n").replace('\r', "\n").chars().take(LONGEST) {
        match c {
            '\n' => (lines, gaps) = (lines + 1, 0),
            ' ' | '\t' | '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{3000}' => gaps += 1,
            '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' => continue,
            c if c.is_control() => continue,
            _ => (lines, gaps) = (0, 0),
        }
        if lines <= 2 && gaps <= 40 {
            out.push(c);
        }
    }
    out
}

impl Piece {
    /// It has nothing to show: a button that only runs its code.
    #[must_use]
    pub fn silent(&self) -> bool {
        self.into.as_ref().is_some_and(|i| i.silent)
    }

    /// Whether a press of yours is behind this: the button's own or one in its card, once each time.
    fn may(&mut self, read: bool, browser: bool) -> bool {
        let soon = self.pressed.filter(|t| t.elapsed() < crate::piece::SOON);
        let Some(into) = self.into.as_mut() else { return false };
        let last = if read { &mut into.read } else { &mut into.put };
        // a press in the app is known here; one in its page is the browser's to say
        let fresh = soon.is_some_and(|p| last.is_none_or(|l| l < p));
        let again = self.html.is_some() && browser && last.is_none_or(|l| l.elapsed() > AGAIN);
        let yes = fresh || again;
        if yes {
            *last = Some(Instant::now());
        }
        yes
    }
}

impl App {
    /// The buttons plugins put in the box. One that's only tried is among the first, or you'd try something you can't see.
    #[must_use]
    pub fn box_pieces(&self) -> Vec<&Value> {
        let mut all: Vec<&Value> = self.pieces_in("shell.box").collect();
        if all.len() > MOST {
            all.sort_by_key(|u| self.tried_piece(s(u, "id")).is_none());
        }
        all
    }

    /// One is pressed: its card opens over the box, or its code runs and is done.
    pub fn press_box(&mut self, id: &str, side: bool) {
        let was = self.pieces.iter().any(|p| p.id == id && p.into.as_ref().is_some_and(|i| i.side == side) && !p.silent());
        self.shut_box();
        self.pop = None;
        self.suggest = None;
        let Some(u) = self.box_pieces().into_iter().find(|u| s(u, "id") == id).cloned().filter(|_| !was) else { return };
        let beside = || self.beside.as_ref().map(|b| b.t.task.clone());
        let draft = if side { beside().unwrap_or_default() } else { self.draft_key().to_owned() };
        let trying = self.tried_piece(id).is_some();
        let about = self.task(&draft).map_or(Value::Null, crate::change::about);
        let mut p = Piece::of(&u, trying, Some(about));
        p.pressed = Some(Instant::now());
        let yes = |k: &str| u.get(k) == Some(&Value::Bool(true));
        p.into = Some(Into { draft, side, silent: yes("silent"), reads: yes("reads"), ..Into::default() });
        if p.silent() && !crate::web::APPS {
            return self.toast(&format!("{}: {}", p.title, crate::ui::change::ELSEWHERE), None);
        }
        if p.silent() {
            // you go on writing
            self.focus = Some(if side { "side-prompt" } else { "prompt" });
        } else {
            self.change.open = Some(id.to_owned());
        }
        if crate::web::APPS {
            self.pieces.push(p);
        }
    }

    /// What a button in the box opened is put away, and its code stops.
    pub fn shut_box(&mut self) {
        self.pieces.retain(|p| p.into.is_none());
        if self.change.open.as_ref().is_some_and(|o| self.pieces_in("shell.box").any(|u| s(u, "id") == o)) {
            self.change.open = None;
        }
    }

    /// Its code asks something of the box. The answer goes back to it, or why there's none.
    pub fn box_asked(&mut self, i: usize, m: &Value) {
        let Some((id, silent, title)) = self.pieces.get(i).map(|p| (p.id.clone(), p.silent(), p.title.clone())) else { return };
        let got = self.box_answer(i, m);
        if let Err(e) = got
            && silent
        {
            self.toast(&format!("{title} didn't do anything: {e}"), None);
        }
        let Some(p) = self.pieces.iter().find(|p| p.id == id) else { return };
        let n = m.get("id").cloned().unwrap_or_default();
        p.post(&match got {
            Ok(v) => json!({ "t": "result", "id": n, "ok": true, "value": v }),
            Err(e) => json!({ "t": "result", "id": n, "ok": false, "error": e }),
        });
    }

    fn box_answer(&mut self, i: usize, m: &Value) -> Result<Value, &'static str> {
        const GONE: &str = "that box isn't open any more";
        let read = match s(m, "do") {
            "read" => true,
            "insert" => false,
            _ => return Err("the box has only insert and read"),
        };
        let p = self.pieces.get_mut(i).ok_or(GONE)?;
        let into = p.into.clone().ok_or("only a button in the prompt box can use it")?;
        if read && !into.reads {
            return Err("it didn't ask to read the box: its permissions have no box:read");
        }
        if !p.may(read, m.get("pressed") == Some(&Value::Bool(true))) {
            return Err("only within 5 seconds of a press on its button or in its card, once each time");
        }
        // the box it was pressed in is still the one in sight
        let there = if into.side { self.beside.as_ref().is_some_and(|b| b.t.task == into.draft) } else { self.draft_key() == into.draft };
        let d = self.drafts.get_mut(&into.draft).filter(|_| there).ok_or(GONE)?;
        if read {
            let names: Vec<&str> = self.files.get(&into.draft).into_iter().flatten().map(|f| f.name.as_str()).collect();
            return Ok(json!({ "text": d.text, "files": names }));
        }
        let words = seen(s(m, "text"));
        // one step of its own: Undo takes it out, and only it
        d.undo_group(|d| d.insert(&words));
        Ok(Value::Null)
    }

    /// One whose plugin went, or isn't tried any more, stops.
    pub fn stop_box(&mut self) {
        let gone = |p: &Piece| p.into.is_some() && !self.pieces_in("shell.box").any(|u| s(u, "id") == p.id);
        if self.pieces.iter().any(gone) {
            self.change.open = None;
            self.pieces.retain(|p| p.into.is_none());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Duration;

    use serde_json::{Value, json};

    use super::seen;
    use crate::link::Link;
    use crate::state::{App, Page};
    use crate::sys::Instant;
    use crate::web::APPS;

    fn button(more: &Value) -> Value {
        let mut u = json!({ "plugin": "user.a", "id": "user.a.b", "place": "shell.box", "title": "List", "icon": "list", "module": "1", "silent": true });
        for (k, v) in more.as_object().unwrap() {
            u[k] = v.clone();
        }
        u
    }

    /// New task with "one two" in its box, the cursor after "one", and this button in it, pressed.
    fn pressed(u: &Value) -> App {
        let mut a = App::with(Link::offline());
        a.change.drawn = vec![u.clone()];
        a.go(Page::New);
        a.write("one two");
        a.drafts.get_mut("").unwrap().set_caret(3);
        a.press_box("user.a.b", false);
        a
    }

    fn insert(text: &str) -> Value {
        json!({ "t": "box", "id": 1, "do": "insert", "text": text })
    }

    #[test]
    fn words_go_in_where_the_cursor_is_and_undo_takes_them_out() {
        if !APPS {
            return;
        }
        let mut a = pressed(&button(&json!({})));
        assert_eq!(a.box_answer(0, &insert(" and a half")), Ok(Value::Null));
        assert_eq!(a.drafts[""].text, "one and a half two");
        // the same press isn't good for more
        assert!(a.box_answer(0, &insert("again")).unwrap_err().contains("once each time"));
        a.drafts.get_mut("").unwrap().undo();
        assert_eq!(a.drafts[""].text, "one two");
        assert!(a.change.open.is_none() && a.focus == Some("prompt"), "you go on writing");
        // what's typed after it is a step of its own
        a.press_box("user.a.b", false);
        a.box_answer(0, &insert("X")).unwrap();
        a.drafts.get_mut("").unwrap().insert_user("y");
        a.drafts.get_mut("").unwrap().undo();
        assert!(a.drafts[""].text.contains('X'));
    }

    #[test]
    fn reading_needs_its_permission_and_your_press() {
        if !APPS {
            return;
        }
        let read = json!({ "t": "box", "id": 1, "do": "read" });
        let mut a = pressed(&button(&json!({})));
        assert!(a.box_answer(0, &read).unwrap_err().contains("box:read"));
        let mut a = pressed(&button(&json!({ "reads": true })));
        assert_eq!(a.box_answer(0, &read), Ok(json!({ "text": "one two", "files": [] })));
        assert!(a.box_answer(0, &read).is_err(), "once each press");
        assert!(a.box_answer(0, &insert("!")).is_ok(), "and it may still answer in the box");
        // too late, and never pressed
        let mut a = pressed(&button(&json!({ "reads": true })));
        a.pieces[0].pressed = Instant::now().checked_sub(Duration::from_secs(6));
        assert!(a.box_answer(0, &read).is_err() && a.box_answer(0, &insert("!")).is_err());
        a.pieces[0].pressed = None;
        assert!(a.box_answer(0, &read).is_err());
        // a component can't say you pressed something
        let forged = json!({ "t": "box", "id": 1, "do": "read", "pressed": true });
        assert!(a.box_answer(0, &forged).is_err());
        // on another page there's another box
        let mut a = pressed(&button(&json!({ "reads": true })));
        a.pieces[0].into.as_mut().unwrap().draft = "else".into();
        assert!(a.box_answer(0, &read).unwrap_err().contains("isn't open"));
    }

    #[test]
    fn a_page_of_its_own_is_believed_when_the_browser_says_you_pressed_it_and_not_all_the_time() {
        if !APPS {
            return;
        }
        let u = button(&json!({ "module": "", "html": "<b>x</b>", "silent": false, "reads": true }));
        let mut a = pressed(&u);
        assert_eq!(a.change.open.as_deref(), Some("user.a.b"));
        a.pieces[0].pressed = None;
        let said = |yes: bool| json!({ "t": "box", "id": 1, "do": "read", "pressed": yes });
        assert!(a.box_answer(0, &said(false)).is_err());
        assert!(a.box_answer(0, &said(true)).is_ok());
        assert!(a.box_answer(0, &said(true)).is_err(), "not again at once");
    }

    #[test]
    fn a_hostile_one_finds_nothing_to_send_hear_or_pick_with_and_no_other_place_has_the_box() {
        if !APPS {
            return;
        }
        let mut a = pressed(&button(&json!({ "reads": true })));
        for what in ["send", "keys", "submit", "agent", "mode", "", "Read"] {
            assert!(a.box_answer(0, &json!({ "do": what, "id": 1 })).unwrap_err().contains("only insert and read"), "{what}");
        }
        // words that would send themselves in a box where Enter sends are only words
        a.box_answer(0, &insert("go\n\r\n")).unwrap();
        assert!(a.sent.is_none() && a.drafts[""].text.starts_with("onego\n"));
        let mut a = App::with(Link::offline());
        a.change.drawn = vec![button(&json!({ "place": "shell.side", "reads": true, "silent": false }))];
        a.start_piece("user.a.b", None);
        a.pieces[0].pressed = Some(Instant::now());
        assert!(a.box_answer(0, &insert("x")).unwrap_err().contains("only a button in the prompt box"));
    }

    #[test]
    fn one_that_is_tried_reads_only_as_its_card_says_and_stops_with_the_trying() {
        if !APPS {
            return;
        }
        let read = json!({ "t": "box", "id": 1, "do": "read" });
        for (reads, ok) in [(false, false), (true, true)] {
            let mut a = App::with(Link::offline());
            a.go(Page::New);
            a.try_change("", Some(json!({ "id": "user.a", "ui": [button(&json!({ "reads": reads, "silent": false }))] })));
            a.press_box("user.a.b", false);
            assert_eq!(a.box_answer(0, &read).is_ok(), ok);
            a.try_change("", None);
            assert!(a.pieces.is_empty() && a.change.open.is_none() && a.box_pieces().is_empty());
        }
    }

    #[test]
    fn words_are_put_in_as_they_will_be_seen() {
        assert_eq!(seen("- one\r\n- two\n\tthree"), "- one\n- two\n\tthree");
        assert_eq!(seen("a\n\n\n\n\n\nb"), "a\n\nb");
        assert_eq!(seen(&format!("a{}b", " ".repeat(500))).len(), 42);
        assert_eq!(seen("pay \u{202e}me\u{200b} \u{1b}[31mnow\0"), "pay me [31mnow");
        assert_eq!(seen("👩\u{200d}💻 é 続"), "👩\u{200d}💻 é 続");
        assert_eq!(seen(&"x".repeat(9_000)).len(), 4_000);
    }
}
