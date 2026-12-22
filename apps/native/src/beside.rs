//! A side discussion open beside the task it's about (ADR-0224): the panel's own tab, with that task's turns and a
//! reply box. What there can be one of (the keys, the prompt box and what it adds) stays with the main task.

use rune::TextEdit;
use serde_json::{Value, json};
use wisp_protocol::{Change, EntityOp};
use wisp_view::model::{Transcript, s};
use wisp_view::sections::Section;

use crate::panel::Tab;
use crate::state::{App, Dirty, Page, Turn};

/// A task being read: its transcript, its turns as they're drawn, and which of them something came for.
#[derive(Debug)]
pub struct Seat {
    pub t: Transcript,
    pub turns: Vec<Turn>,
    pub dirty: Dirty,
}

/// Takes in a task's news, noting which turns to read again.
pub fn take_in(o: &mut Transcript, dirty: &mut Dirty, news: &[EntityOp]) {
    let topic = format!("session:{}", o.task);
    // a change to the task's own row, which the list has too, comes once: on the list
    let own = |x: &EntityOp| x.topic.as_str() == "list" && x.e == "session" && x.id == o.task && matches!(x.change, Change::Patch { .. });
    let mine: Vec<EntityOp> = news.iter().filter(|x| x.topic.as_str() == topic || own(x)).cloned().collect();
    if mine.is_empty() {
        return;
    }
    for op in &mine {
        match (op.e.as_str(), &op.change) {
            ("turn", Change::Del) => *dirty = Dirty::All,
            ("turn", _) => dirty.turn(op.id.clone()),
            ("event", Change::Upsert { v }) => dirty.turn(s(v, "turn_id").to_owned()),
            ("event", Change::Append { v }) => v.iter().for_each(|x| dirty.turn(s(x, "turn_id").to_owned())),
            ("event", _) => *dirty = Dirty::All,
            // the session's own row: its title, its queue. No turn is drawn from it
            _ => {}
        }
    }
    o.ops(mine);
}

impl App {
    /// The transcript of a task on screen: the page's, or the one beside it.
    pub fn open_of(&self, id: &str) -> Option<&Transcript> {
        self.open.as_ref().filter(|o| o.task == id).or_else(|| self.beside.as_ref().map(|b| &b.t).filter(|t| t.task == id))
    }

    pub fn turns_of(&self, id: &str) -> &[Turn] {
        match &self.beside {
            Some(b) if b.t.task == id => &b.turns,
            _ => &self.turns,
        }
    }

    /// Opens a task beside the one on screen. With no task there, or no room, it opens as the page.
    pub fn open_beside(&mut self, id: &str) {
        let Page::Task(main) = &self.page else { return self.go(Page::Task(id.to_owned())) };
        if self.narrow.get() || main == id {
            return self.go(Page::Task(id.to_owned()));
        }
        if self.beside.as_ref().is_none_or(|b| b.t.task != id) {
            self.leave_beside();
            self.on(id).watch(format!("session:{id}"), true);
            let (t, turns) = self.from_kept(id);
            self.drafts.entry(id.to_owned()).or_insert_with(|| TextEdit::new(""));
            self.beside = Some(Seat { t, turns, dirty: Dirty::No });
        }
        if self.task(id).is_some_and(|t| t.get("unread").and_then(Value::as_bool) == Some(true)) {
            self.on(id).cmd("runtime.markRead", json!({ "id": id, "unread": false }), crate::link::For::Other);
        }
        self.show(Some(Tab::Side));
    }

    /// Lets the task beside go; it stays whole in memory a while, as any task you leave.
    pub fn leave_beside(&mut self) {
        if let Some(b) = self.beside.take() {
            self.put_by(b.t, b.turns);
        }
        if self.panel.tab == Some(Tab::Side) {
            self.panel.tab = None;
        }
    }

    /// A discussion that was settled or deleted closes by itself.
    pub fn check_beside(&mut self) {
        let over = self.beside.as_ref().is_some_and(|b| {
            self.task(&b.t.task).map_or(!b.turns.is_empty(), |t| matches!(Section::of(t), Section::Done | Section::Archived))
        });
        if over {
            self.leave_beside();
        }
    }

    /// The side box's words go to the task beside, without what the main box adds.
    pub fn send_beside(&mut self) {
        let Some(id) = self.beside.as_ref().map(|b| b.t.task.clone()) else { return };
        let Some(text) = self.drafts.get(&id).map(|d| d.text.trim().to_owned()).filter(|t| !t.is_empty()) else { return };
        let extra = std::mem::take(&mut self.extra);
        self.past.n = 0;
        self.send_on(&id, &text, None, &[]);
        self.extra = extra;
        self.drafts.insert(id, TextEdit::new(""));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_task_asks_next_replaces_what_it_asked() {
        let of = |topic: &str, change: Value| -> EntityOp {
            let mut o = json!({ "topic": topic, "e": "session", "id": "t" });
            o.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            serde_json::from_value(o).unwrap()
        };
        let mut o = Transcript::new("t");
        let mut dirty = Dirty::No;
        let row = json!({ "id": "t", "body": { "ext": { "wisp.runtime": { "ask": { "id": "1", "question": "First?" } } } } });
        take_in(&mut o, &mut dirty, &[of("session:t", json!({ "op": "upsert", "v": row }))]);
        assert_eq!(o.ask().unwrap().question, "First?");
        // the wisp sends a change to a row two topics have once, on the list
        let next = json!([{ "op": "replace", "path": "/body/ext/wisp.runtime/ask", "value": { "id": "2", "question": "Second?" } }]);
        take_in(&mut o, &mut dirty, &[of("list", json!({ "op": "patch", "ops": next }))]);
        assert_eq!(o.ask().unwrap().question, "Second?");
        // another task's isn't this one's
        let mut other = of("list", json!({ "op": "patch", "ops": [{ "op": "remove", "path": "/body/ext/wisp.runtime/ask" }] }));
        other.id = "u".to_owned();
        take_in(&mut o, &mut dirty, &[other]);
        assert!(o.ask().is_some());
    }
}
