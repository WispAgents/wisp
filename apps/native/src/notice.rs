//! Notifications: a task that asks or finishes while you're elsewhere says so once, through the system, when Settings
//! has them on (`settings.notify`, the desktop's own switch). Only an app that runs from its bundle can post them.

use crate::sys::Instant;
use std::time::Duration;

use serde_json::{Value, json};
use wisp_view::model::s;
use wisp_view::sections::truthy;

use crate::state::{App, Page};

/// The answer's words come a moment after the turn's end: the note waits for them.
const WORDS: Duration = Duration::from_millis(1200);

/// What a row's change says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Asks,
    Ended,
}

#[must_use]
pub fn asking(t: &Value) -> bool {
    matches!(s(t, "state"), "waiting" | "asking")
}

/// No turn of its own ran yet: its folder is being made. A factory's task never has one, and says how it stands.
fn unmade(t: &Value) -> bool {
    s(t, "status") == "info" && t.get("turnCount").and_then(Value::as_i64) == Some(0)
}

/// The change worth telling: a question that appeared, or a run that ended by itself. A helper's end says nothing: its lead
/// is the task you follow. What it asks does: nobody else can answer.
#[must_use]
pub fn edge(was: (bool, bool), t: &Value) -> Option<Edge> {
    let (ran, asked) = was;
    if truthy(t, "archived") || truthy(t, "factoryStation") || wisp_view::model::is_side(t) {
        return None;
    }
    if asking(t) {
        return (!asked).then_some(Edge::Asks);
    }
    if truthy(t, "parentId") || truthy(t, "reportsTo") {
        return None;
    }
    let waits = s(t, "state") == "review" && unmade(t);
    (ran && s(t, "state") != "running" && !waits && !truthy(t, "stopped")).then_some(Edge::Ended)
}

/// A turn of it runs, or asks.
fn at_it(t: &Value) -> bool {
    asking(t) || s(t, "state") == "running" && !unmade(t)
}

/// A turn of it runs now, and none did: a task you follow, not a helper of one.
#[must_use]
pub fn begins(was: bool, t: &Value) -> bool {
    let quiet = ["archived", "factoryStation", "parentId", "reportsTo"].iter().any(|k| truthy(t, k)) || wisp_view::model::is_side(t);
    !was && at_it(t) && !asking(t) && !quiet
}

impl App {
    /// Whether it works and whether it asks, before news is taken in.
    pub fn stood(&self, id: &str) -> (bool, bool) {
        self.task(id).map_or((false, false), |t| (s(t, "state") == "running", asking(t)))
    }

    /// Whether a turn of it runs or asks, before news is taken in.
    pub fn at_it(&self, id: &str) -> bool {
        self.task(id).is_some_and(at_it)
    }

    pub fn heard(&mut self, was: Vec<(String, (bool, bool))>) {
        if !self.notify {
            return;
        }
        for (id, was) in was {
            match self.task(&id).and_then(|t| edge(was, t)) {
                // said aloud, and on the call's own card
                Some(Edge::Asks) if self.call.as_ref().is_some_and(|c| c.helpers.iter().any(|h| h.id == id)) => {}
                Some(Edge::Asks) => {
                    self.due.insert(id, Instant::now());
                }
                Some(Edge::Ended) => {
                    self.due.insert(id, Instant::now() + WORDS);
                    self.link.wake_in(2);
                }
                None => {}
            }
        }
    }

    /// A note's title and words.
    pub fn note(&self, id: &str) -> Option<(String, String)> {
        let t = self.task(id)?;
        let who = self.member(crate::crew::of(t)).map_or_else(String::new, |m| format!("{}: ", s(m, "name")));
        let words = if asking(t) || s(t, "state") == "error" {
            self.plainly(&crate::ui::home::asks(t))
        } else if wisp_view::sections::waiting(t) {
            crate::ui::home::waits(t)
        } else {
            crate::ui::home::first_line(s(t, "preview"))
        };
        Some((format!("{who}{}", s(t, "title")), if words.is_empty() { "It's finished.".to_owned() } else { words }))
    }

    /// Posts what's due; on the window's own thread, once a frame that had news.
    pub fn post(&mut self) {
        self.hold_phone();
        if let Some(id) = self.clicked.lock().ok().filter(|_| self.loaded).and_then(|mut c| c.pop()) {
            rune_notify::bring_to_front();
            self.go(Page::Task(id));
            self.open_shown();
        }
        // the main window says what's new, once
        if self.solo {
            return self.due.clear();
        }
        let count = if self.notify { u32::try_from(crate::ui::home::needs(self).len()).unwrap_or(0) } else { 0 };
        if count != self.badge {
            self.badge = count;
            #[cfg(not(phone))]
            rune_notify::set_badge(count);
        }
        let now = Instant::now();
        let due: Vec<String> = self.due.iter().filter(|d| *d.1 <= now).map(|d| d.0.clone()).collect();
        for id in due {
            self.due.remove(&id);
            // you're looking at it
            let seen = if crate::native::here() { !self.pocket.behind } else { rune_notify::app_focused() };
            if seen && self.page == Page::Task(id.clone()) {
                continue;
            }
            if crate::native::here() {
                if let Some((title, body)) = self.note(&id) {
                    let to = json!({ "to": "session", "id": id });
                    crate::native::tell("schedule", &json!({ "notifications": [{ "id": id, "title": title, "body": body, "extra": to }] }));
                }
            } else if let Some((title, body)) = self.note(&id).filter(|_| rune_notify::available()) {
                rune_notify::post(&rune_notify::Notification::new(format!("task-{id}"), title).body(body).info("task", id));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Edge, edge, json};

    #[test]
    fn a_question_and_an_end_are_told_once_and_nothing_else_is() {
        let t = |v: serde_json::Value| v;
        assert_eq!(edge((true, false), &t(json!({ "state": "waiting" }))), Some(Edge::Asks));
        assert_eq!(edge((false, true), &t(json!({ "state": "waiting" }))), None);
        assert_eq!(edge((true, false), &t(json!({ "state": "review" }))), Some(Edge::Ended));
        assert_eq!(edge((true, false), &t(json!({ "state": "error" }))), Some(Edge::Ended));
        assert_eq!(edge((false, false), &t(json!({ "state": "review" }))), None);
        assert_eq!(edge((true, false), &t(json!({ "state": "review", "stopped": true }))), None);
        assert_eq!(edge((true, false), &t(json!({ "state": "review", "parentId": "lead" }))), None);
        assert_eq!(edge((true, false), &t(json!({ "state": "waiting", "parentId": "lead" }))), Some(Edge::Asks), "a helper's question");
        assert_eq!(edge((true, false), &t(json!({ "state": "review", "reportsTo": "lead" }))), None, "the one that waits for it tells you");
    }

    #[test]
    fn a_folder_being_made_is_no_end() {
        let made = json!({ "state": "review", "status": "info", "turnCount": 0, "queueHeld": true });
        assert_eq!(edge((true, false), &made), None);
        assert_eq!(
            edge((true, false), &json!({ "state": "error", "status": "info", "turnCount": 0 })),
            Some(Edge::Ended),
            "it couldn't be"
        );
        assert_eq!(edge((true, false), &json!({ "state": "review", "status": "done", "turnCount": 0 })), Some(Edge::Ended), "a factory's");
    }
}
