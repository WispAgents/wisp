//! A plugin's code that runs by itself (ADR-0283): the actions you start from Search, a key or a task's menu, and what
//! it's told of your tasks. It shows nothing: it says a line, asks in a form of the app's, puts words in the prompt box,
//! copies, or moves the app about. All but the first only just after you started it, and nothing here sends.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::notice::Edge;
use crate::piece::{Piece, SOON};
use crate::state::{App, Page};
use crate::sys::Instant;

/// Where such code is attached.
pub const RUN: &str = "shell.run";
/// The fields one form has at most, by the names the app gives them.
const FIELDS: [&str; 6] = ["f0", "f1", "f2", "f3", "f4", "f5"];
/// The longest line it says.
const LINE: usize = 200;
const COPIES: usize = 100_000;

/// Something a plugin lets you start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    /// the entry it's in and its own name: `user.a.run#standup`
    pub id: String,
    pub title: String,
    pub words: String,
    /// whose it is
    pub from: String,
    /// about the open task
    pub task: bool,
    /// the key its plugin gave it, and the one it has: yours, or that one while nothing else has it
    pub own: String,
    pub key: String,
    /// its command in the prompt box, without the /
    pub slash: String,
}

/// One line of its words, as long as it may be.
fn line(v: &Value, k: &str, most: usize) -> String {
    crate::box_piece::seen(s(v, k)).replace('\n', " ").trim().chars().take(most).collect()
}

impl App {
    /// What the plugins that are on let you start here. None where their code can't run.
    #[must_use]
    pub fn acts(&self) -> Vec<Act> {
        let mut out: Vec<Act> = Vec::new();
        if !crate::web::APPS {
            return out;
        }
        for u in self.pieces_in(RUN) {
            for a in u.get("actions").and_then(Value::as_array).into_iter().flatten().chain(self.bits.added(s(u, "id"))) {
                let id = format!("{}#{}", s(u, "id"), s(a, "id"));
                let own = s(a, "key").to_owned();
                let key = self.keys.get(&id).cloned().unwrap_or_else(|| own.clone());
                let taken = crate::keys::does(&self.keys, &key).is_some() || out.iter().any(|x| x.key == key);
                out.push(Act {
                    id,
                    title: s(a, "title").to_owned(),
                    words: s(a, "words").to_owned(),
                    from: s(u, "title").to_owned(),
                    task: a.get("task") == Some(&Value::Bool(true)),
                    own,
                    key: if taken { String::new() } else { key },
                    slash: s(a, "slash").to_owned(),
                });
            }
        }
        out
    }

    /// The one this key starts here.
    #[must_use]
    pub fn act_on(&self, typed: &str) -> Option<Act> {
        let open = matches!(self.page, Page::Task(_));
        self.acts().into_iter().find(|a| !typed.is_empty() && a.key == typed && (open || !a.task))
    }

    /// Started, on this task or on the one that's open.
    pub fn start_act(&mut self, id: &str, task: Option<&str>) {
        self.start_with(id, task, "");
    }

    /// The same, with the words typed after its command.
    pub fn start_with(&mut self, id: &str, task: Option<&str>, text: &str) {
        let Some((entry, name)) = id.split_once('#') else { return };
        let Some(u) = self.pieces_in(RUN).find(|u| s(u, "id") == entry).cloned() else { return };
        let open = match &self.page {
            Page::Task(id) => Some(id.as_str()),
            _ => None,
        };
        let about = task.or(open).and_then(|t| self.task(t)).map(crate::change::about);
        if !self.ran.iter().any(|p| p.id == entry) {
            self.ran.push(Piece::of(&u, self.tried_piece(entry).is_some(), None));
        }
        let Some(p) = self.ran.iter_mut().find(|p| p.id == entry) else { return };
        p.pressed = Some(Instant::now());
        p.tell(&format!("action.{name}"), &json!({ "task": about, "text": text }));
    }

    /// What plugins run now: one that changed starts again, one that's off stops, and one that hears, shows or draws runs.
    pub fn run_acts(&mut self) {
        if !crate::web::APPS {
            return;
        }
        let all: Vec<(Value, bool)> = self.pieces_in(RUN).map(|u| (u.clone(), self.tried_piece(s(u, "id")).is_some())).collect();
        self.ran.retain(|p| p.place != RUN || all.iter().any(|(u, trying)| p.same(u, *trying)));
        let on: Vec<String> = self.ran.iter().map(|p| p.id.clone()).collect();
        self.bits.only(&on);
        for (u, trying) in all {
            let waits = u.get("adds") == Some(&Value::Bool(true))
                || ["hears", "shows", "draws", "steps"].iter().any(|k| u.get(k).and_then(Value::as_array).is_some_and(|l| !l.is_empty()));
            if waits && !self.ran.iter().any(|p| p.id == s(&u, "id")) {
                self.ran.push(Piece::of(&u, trying, None));
            }
        }
        self.beside_piece();
    }

    /// Tasks changed: those that hear of it are told. `was`: whether each worked and whether it asked; `at`: those a turn ran in.
    pub fn tell_acts(&mut self, was: &[(String, (bool, bool))], at: &[String]) {
        if self.ran.is_empty() || !self.loaded {
            return;
        }
        for (id, was) in was {
            let Some(t) = self.task(id) else { continue };
            let what = match crate::notice::edge(*was, t) {
                Some(Edge::Asks) => "task.asks",
                Some(Edge::Ended) if s(t, "state") == "error" => "task.failed",
                Some(Edge::Ended) => "task.done",
                None if crate::notice::begins(at.contains(id), t) => "task.started",
                None => continue,
            };
            let about = crate::change::about(t);
            let hear: Vec<String> = self
                .pieces_in(RUN)
                .filter(|u| u.get("hears").and_then(Value::as_array).is_some_and(|l| l.iter().any(|h| h == what)))
                .map(|u| s(u, "id").to_owned())
                .collect();
            for p in self.ran.iter_mut().filter(|p| hear.contains(&p.id)) {
                p.tell(what, &about);
            }
        }
    }

    /// Its code asks something of the app. The answer goes back to it, or why there's none.
    pub fn act_asked(&mut self, id: &str, m: &Value) {
        let n = m.get("id").cloned().unwrap_or_default();
        let got = match self.act_answer(id, m, &n) {
            Ok(Some(v)) => json!({ "t": "result", "id": n, "ok": true, "value": v }),
            // it's told once you've answered
            Ok(None) => return,
            Err(e) => json!({ "t": "result", "id": n, "ok": false, "error": e }),
        };
        if let Some(p) = self.ran.iter().find(|p| p.id == id) {
            p.post(&got);
        }
    }

    fn act_answer(&mut self, id: &str, m: &Value, n: &Value) -> Result<Option<Value>, &'static str> {
        let p = self.ran.iter().find(|p| p.id == id && p.place == RUN).ok_or("only code that runs by itself can do that")?;
        let (title, soon) = (p.title.clone(), p.pressed.is_some_and(|t| t.elapsed() < SOON));
        let v = m.get("value").unwrap_or(&Value::Null);
        if s(m, "do") == "action" {
            return self.act_added(id, v).map(|()| Some(Value::Null));
        }
        if s(m, "do") == "say" {
            let line = crate::box_piece::seen(v.as_str().unwrap_or_default()).replace('\n', " ");
            let line: String = line.trim().chars().take(LINE).collect();
            if !line.is_empty() {
                // under its name, so it can't pass for wisp's
                self.toast(&format!("{title}: {line}"), None);
            }
            return Ok(Some(Value::Null));
        }
        if matches!(s(m, "do"), "mark" | "under" | "foot" | "redraw") {
            self.puts(id, s(m, "do"), v)?;
            return Ok(Some(Value::Null));
        }
        if !soon {
            return Err("only within 5 seconds of one of its actions being started, or of an answer to wisp.ask");
        }
        match s(m, "do") {
            "ask" => return self.act_asks(id, &title, v, n),
            "write" => {
                let key = self.draft_key().to_owned();
                let shows = self.writes_here();
                let d = self.drafts.get_mut(&key).filter(|_| shows).ok_or("there's no prompt box here")?;
                let words = crate::box_piece::seen(v.as_str().unwrap_or_default());
                d.undo_group(|d| d.insert(&words));
                self.focus = Some("prompt");
            }
            "copy" => {
                self.copies = Some(v.as_str().unwrap_or_default().chars().take(COPIES).collect());
                self.toast(&format!("{title}: Copied"), None);
            }
            "go" => self.act_goes(v.as_str().unwrap_or_default())?,
            _ => return Err("it can say, ask, write, copy and go"),
        }
        Ok(Some(Value::Null))
    }

    /// A form of the app's with its questions. Closed, the answer is nothing.
    fn act_asks(&mut self, id: &str, title: &str, v: &Value, n: &Value) -> Result<Option<Value>, &'static str> {
        if self.sheet.is_some() {
            return Err("something else is being asked");
        }
        let asked: Vec<&Value> = v.get("fields").and_then(Value::as_array).into_iter().flatten().take(FIELDS.len()).collect();
        let names: Vec<(&'static str, String)> = FIELDS.into_iter().zip(asked.iter().map(|f| s(f, "id").to_owned())).collect();
        let to = id.to_owned();
        let num = n.clone();
        let reply = move |a: &mut Self, v: &Value| {
            if let Some(p) = a.ran.iter_mut().find(|p| p.id == to) {
                // what you answered is a press of yours
                p.pressed = Some(Instant::now());
                p.post(&json!({ "t": "result", "id": num, "ok": true, "value": v }));
            }
        };
        let no = reply.clone();
        let head = Some(line(v, "title", 80)).filter(|t| !t.is_empty()).unwrap_or_else(|| title.to_owned());
        let go = Some(line(v, "go", 24)).filter(|t| !t.is_empty()).unwrap_or_else(|| "OK".to_owned());
        let note = format!("{title} asks. {}", line(v, "note", 300));
        let mut sheet = Sheet::new(&head, &go, move |a, v| {
            let got: serde_json::Map<String, Value> =
                names.iter().map(|(ours, its)| (its.clone(), v.get(*ours).cloned().unwrap_or(Value::Null))).collect();
            reply(a, &Value::Object(got));
        })
        .note(note.trim())
        .or_else(move |a| no(a, &Value::Null));
        for (f, ours) in asked.iter().zip(FIELDS) {
            let kind = match s(f, "kind") {
                "area" => Kind::Area,
                "switch" => Kind::Switch,
                "pick" => Kind::Pick(
                    f.get("options")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .take(50)
                        .map(|o| (s(o, "value").to_owned(), line(o, "label", 80)))
                        .collect(),
                ),
                _ => Kind::Line,
            };
            let one = field(ours, &line(f, "name", 60), kind);
            sheet = sheet.with(match f.get("value") {
                Some(Value::Bool(b)) => one.on(*b),
                Some(Value::String(t)) => one.is(t),
                _ => one,
            });
        }
        sheet.theirs = Some(Instant::now());
        // the key you're still pressing isn't a yes
        self.focus = Some(if asked.iter().any(|f| matches!(s(f, "kind"), "line" | "area" | "")) { "f-f0" } else { "sheet-no" });
        self.sheet = Some(sheet);
        Ok(None)
    }

    /// One more of its actions, from code that adds its own. One of the same name takes its place.
    fn act_added(&mut self, id: &str, v: &Value) -> Result<(), &'static str> {
        let adds = self.pieces_in(RUN).any(|u| s(u, "id") == id && u.get("adds") == Some(&Value::Bool(true)));
        if !adds {
            return Err("its entry needs \"adds\": true");
        }
        let word = |k: &str, most: usize| {
            let x = s(v, k);
            x.len() <= most && x.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        if s(v, "id").is_empty() || !word("id", 40) {
            return Err("id must be a short name in lowercase (write-standup)");
        }
        if !word("slash", 20) {
            return Err("slash must be a word in lowercase, without its /");
        }
        let (title, key) = (line(v, "title", 40), s(v, "key"));
        if title.is_empty() {
            return Err("it needs a title");
        }
        if key.chars().count() > 1 || key.chars().any(|c| c.is_control() || c.is_whitespace() || c.is_ascii_digit()) {
            return Err("key must be one letter or sign, not a digit");
        }
        let task = v.get("task") == Some(&Value::Bool(true));
        let one =
            json!({ "id": s(v, "id"), "title": title, "key": key, "slash": s(v, "slash"), "task": task, "words": line(v, "words", 100) });
        self.bits.add(id, one)
    }

    /// Another place, or something shown or put away: what a key of yours does, less what starts or ends work.
    fn act_goes(&mut self, to: &str) -> Result<(), &'static str> {
        match to {
            "new" => {
                self.go(Page::New);
                self.focus = Some("prompt");
            }
            "next" => self.step(1),
            "previous" => self.step(-1),
            "sidebar" => self.toggle_side(),
            "write" => self.focus = Some("prompt"),
            "keys" => self.ask = Some(crate::menus::Ask::Keys),
            "activity" => self.toggle_activity(),
            "panel" => self.toggle_panel(),
            "review" => self.show(Some(crate::panel::Tab::Review)),
            "pad" if self.pad_on() => self.go(Page::Pad),
            _ => return Err("there's no such place to go"),
        }
        Ok(())
    }
}
