//! Edit from here (ADR-0256): the conversation back to just before a message of yours, which returns to the box.

use rune::TextEdit;
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::menus::Ask;
use crate::sender::Who;
use crate::state::{App, Page, Turn};

/// What's asked before it goes back.
#[derive(Debug, Clone, Default)]
pub struct Rewind {
    pub task: String,
    pub turn: String,
    /// what its wisp says it would do, once it has said
    pub look: Option<Value>,
    /// the files go back too
    pub files: bool,
    /// it's on its way
    pub going: bool,
}

/// What putting the files back would lose, when they can be.
#[must_use]
pub fn loses(look: &Value) -> Option<(Vec<String>, u64)> {
    let f = look.get("files").filter(|f| f.is_object())?;
    let files = f["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    Some((files, f["commits"].as_u64().unwrap_or(0)))
}

impl App {
    /// Whether a message can be gone back to: yours, in a task of yours.
    #[must_use]
    pub fn can_rewind(&self, task: &str, t: &Turn) -> bool {
        self.conf("runtime.rewind") == &Value::Bool(true)
            && t.who == Who::You
            && self.task(task).is_some_and(|x| s(x, "parentId").is_empty() || !x["sideOf"].is_null())
    }

    pub fn ask_rewind(&mut self, task: &str, turn: &str) {
        self.ask = Some(Ask::Rewind(Rewind { task: task.to_owned(), turn: turn.to_owned(), ..Rewind::default() }));
        let me = turn.to_owned();
        self.then(task, "runtime.rewindPreview", json!({ "id": task, "turnId": turn }), move |a, r| {
            let Some(Ask::Rewind(w)) = a.ask.as_mut().filter(|x| matches!(x, Ask::Rewind(w) if w.turn == me)) else { return };
            match r {
                Ok(v) => w.look = Some(v),
                Err(e) => {
                    a.ask = None;
                    a.say(e);
                }
            }
        });
    }

    pub fn rewind_files(&mut self, on: bool) {
        if let Some(Ask::Rewind(w)) = &mut self.ask {
            w.files = on;
        }
    }

    /// It goes: the question stays until its wisp has done it, so a refusal is read where it was asked.
    pub(crate) fn go_back(&mut self, mut w: Rewind) {
        let Some(look) = w.look.as_ref().filter(|_| !w.going) else {
            self.ask = Some(Ask::Rewind(w));
            return;
        };
        let args = json!({ "id": w.task, "turnId": w.turn, "files": w.files, "stop": look["running"] == Value::Bool(true) });
        w.going = true;
        let (task, turn) = (w.task.clone(), w.turn.clone());
        self.ask = Some(Ask::Rewind(w));
        self.then(&task.clone(), "runtime.rewind", args, move |a, r| {
            if matches!(&a.ask, Some(Ask::Rewind(w)) if w.turn == turn) {
                a.ask = None;
            }
            match r {
                Ok(v) => a.went_back(&task, &v),
                Err(e) => a.say(e),
            }
        });
    }

    /// Its words and what went with them are in the box, over what was being written there.
    fn went_back(&mut self, task: &str, v: &Value) {
        let was = s(v, "text");
        // said on a call: your words alone
        let mut text = crate::suggest::decoded(&if was.starts_with("[spoken") { crate::sender::heard(was).1 } else { was.to_owned() });
        let at = text.len();
        if let Some(had) = self.drafts.get(task).map(|d| d.text.trim()).filter(|x| !x.is_empty()) {
            text = format!("{text}\n\n{had}");
        }
        let mut d = TextEdit::new(text.clone());
        d.set_caret(at);
        self.drafts.insert(task.to_owned(), d);
        self.have_in(task, v["attachments"].as_array().map_or(&[], Vec::as_slice));
        self.went = Some((task.to_owned(), text));
        self.to_prompt = self.page == Page::Task(task.to_owned());
        if v["files"] == Value::Bool(true) {
            self.panel.seen = Value::Null;
            self.read_panel();
        }
    }

    /// The messages the last one took out, back in the conversation.
    pub fn bring_messages_back(&mut self, task: &str) {
        let id = task.to_owned();
        self.then(task, "runtime.rewindUndo", json!({ "id": task }), move |a, r| match r {
            Ok(v) => {
                // the message is in the conversation again: the box keeps it only if you changed it
                if a.went.take().is_some_and(|(t, text)| t == id && a.drafts.get(&id).is_some_and(|d| d.text == text)) {
                    a.drafts.remove(&id);
                    a.files.remove(&id);
                }
                if v["kept"] == Value::Bool(true) {
                    a.say("The messages are back. The files changed since, so they stay as they are".to_owned());
                }
            }
            Err(e) => a.say(e),
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use wisp_protocol::Row;

    use super::{Rewind, loses};
    use crate::link::{Link, News};
    use crate::menus::Ask;
    use crate::state::{App, Page};

    fn app() -> App {
        let mut a = App::with(Link::offline());
        let v = json!({ "id": "t", "state": "review", "title": "x", "created_at": 1, "updated_at": 2 });
        a.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v }])]);
        a.go(Page::Task("t".to_owned()));
        a
    }

    #[test]
    fn its_words_and_files_come_back_over_what_was_being_written() {
        let mut a = app();
        a.drafts.insert("t".to_owned(), rune::TextEdit::new("half a thought".to_owned()));
        a.went_back(
            "t",
            &json!({ "text": "Keep people signed in", "attachments": [{ "name": "a.png", "path": "/a.png" }], "files": false }),
        );
        assert_eq!(a.drafts["t"].text, "Keep people signed in\n\nhalf a thought");
        assert_eq!(a.files["t"].iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a.png"]);
        assert!(a.to_prompt);
    }

    #[test]
    fn it_waits_for_what_would_be_lost_and_files_stay_unless_picked() {
        let mut a = app();
        a.ask_rewind("t", "u2");
        a.asked_yes();
        assert!(matches!(&a.ask, Some(Ask::Rewind(w)) if !w.going && !w.files), "nothing goes before it's said what would");
        if let Some(Ask::Rewind(w)) = &mut a.ask {
            w.look = Some(json!({ "messages": 1 }));
        }
        a.rewind_files(true);
        a.asked_yes();
        assert!(matches!(&a.ask, Some(Ask::Rewind(Rewind { going: true, files: true, .. }))));
    }

    #[test]
    fn what_is_lost_is_read_only_when_files_can_go_back() {
        assert_eq!(loses(&json!({ "files": { "files": ["a"], "commits": 2 } })), Some((vec!["a".to_owned()], 2)));
        assert_eq!(loses(&json!({ "files": Value::Null, "noFiles": "why" })), None);
    }
}
