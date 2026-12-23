//! A task whose agent waits for a secret needs you, though its row says it works: the list, Home and the notes show it
//! as they show any question, until it's answered.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::App;

/// Its row as a question; what it said before is kept beside, to put back.
fn marked(t: &mut Value, name: &str) {
    if s(t, "state") == "running" {
        t["wanted"] = json!(s(t, "question"));
        t["state"] = json!("waiting");
        t["question"] = json!(format!("Asks for {name}"));
    }
}

fn cleared(t: &mut Value) {
    let Some(q) = t.as_object_mut().and_then(|o| o.remove("wanted")) else { return };
    t["question"] = q;
    if s(t, "state") == "waiting" {
        t["state"] = json!("running");
    }
}

impl App {
    /// What the wisp tells every window, whatever it shows.
    pub fn told(&mut self, d: &Value) {
        if s(d, "kind") == "secrets.asked" {
            return self.ask_wants(s(d, "task"));
        }
        let words = [s(d, "message"), s(d, "body"), s(d, "title")].into_iter().find(|w| !w.is_empty());
        if let Some(w) = words {
            self.say(w.to_owned());
        }
    }

    /// Which secret this task waits for now, if any.
    pub fn ask_wants(&mut self, task: &str) {
        let id = task.to_owned();
        let came = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let Ok(v) = r else { return };
            let wait = v.as_array().into_iter().flatten().find(|x| s(x, "state") == "waiting");
            me.wants(&id, wait.cloned());
        });
        self.on(task).cmd("secrets.requests", json!({ "taskId": task }), For::Then(came));
    }

    /// It waits for this one now, or for none.
    pub fn wants(&mut self, task: &str, ask: Option<Value>) {
        if self.wants.get(task).map(|x| s(x, "id")) == ask.as_ref().map(|x| s(x, "id")) {
            return;
        }
        let new = ask.is_some() && !self.wants.contains_key(task);
        match ask {
            Some(x) => self.wants.insert(task.to_owned(), x),
            None => self.wants.remove(task),
        };
        if let Some(t) = self.tasks.rows.get_mut(task) {
            cleared(t);
        }
        self.rewant([task.to_owned()].iter());
        self.arrange();
        if new && self.notify {
            self.due.insert(task.to_owned(), crate::sys::Instant::now());
        }
    }

    /// Rows that just came say what the wisp knows: the ones that wait for a secret are marked again.
    pub fn rewant<'a>(&mut self, ids: impl Iterator<Item = &'a String>) {
        for id in ids {
            if let Some(t) = self.tasks.rows.get_mut(id).filter(|t| t.get("workflowStep").is_some_and(Value::is_object))
                && let Some(x) = crate::plain::step(s(t, "title"))
            {
                t["title"] = json!(x);
            }
            let Some(name) = self.wants.get(id).map(|x| s(x, "name").to_owned()) else { continue };
            let Some(t) = self.tasks.rows.get_mut(id) else { continue };
            // it ended, or stopped, before you answered
            if matches!(s(t, "state"), "running" | "waiting") {
                marked(t, &name);
            } else {
                cleared(t);
                self.wants.remove(id);
            }
        }
    }

    /// The list came whole: what works may have been waiting since before the app opened.
    pub fn look_wants(&mut self) {
        if self.conf("secrets.enabled").as_bool() != Some(true) {
            return;
        }
        let works = self.tasks.rows.iter().filter(|(id, t)| s(t, "state") == "running" && !self.wants.contains_key(*id));
        let ids: Vec<String> = works.map(|x| x.0.clone()).collect();
        for id in ids {
            self.ask_wants(&id);
        }
    }

    /// The open task says it first. Reads 1Password's state while one waits, so that answering can offer it.
    pub fn read_wants(&mut self) {
        let Some(id) = self.open.as_ref().map(|o| o.task.clone()) else { return };
        let waits = self.asked_secrets(&id).into_iter().find(|r| s(r, "state") == "waiting");
        if waits.is_some() && !self.reads.contains_key("vaults") {
            self.read("vaults", "secrets.status", json!({}));
        }
        // a task's rows come after its page: nothing there yet isn't an answer
        if waits.is_some() || !self.turns.is_empty() {
            self.wants(&id, waits);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{cleared, marked};
    use serde_json::json;

    #[test]
    fn a_task_waiting_for_a_secret_is_a_question_until_it_is_answered() {
        let was = json!({ "state": "running", "question": "" });
        let mut t = was.clone();
        marked(&mut t, "KEY");
        assert_eq!((t["state"].as_str(), t["question"].as_str()), (Some("waiting"), Some("Asks for KEY")));
        let again = t.clone();
        marked(&mut t, "KEY");
        assert_eq!(t, again);
        cleared(&mut t);
        assert_eq!(t, was);
    }
}
