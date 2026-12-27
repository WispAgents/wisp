//! A task you begin opens as soon as the wisp has it. Its worktree takes seconds more: your words are there meanwhile.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::{App, Page, Turn};

/// A new task on its way: the send that made it, and the page it was sent from.
#[derive(Debug)]
pub struct Begun {
    pub id: String,
    n: u64,
    from: Page,
    /// what it's asked, with its files
    first: Value,
    opened: bool,
}

impl App {
    /// Starts a new task, where the next prompt goes, and opens it.
    pub fn begin_task(&mut self, a: Value) {
        self.begin_task_by(&self.there().clone(), a);
    }

    /// The same, through this wisp.
    pub fn begin_task_here(&mut self, a: Value) {
        self.begin_task_by(&self.link.clone(), a);
    }

    fn begin_task_by(&mut self, link: &crate::link::Link, mut a: Value) {
        let why = self.created();
        let (Some(id), For::Created(n, from)) = (crate::fork::new_id(crate::state::now_ms()), &why) else {
            return link.cmd("runtime.create", a, why);
        };
        a["id"] = json!(id);
        let first = json!({ "id": "first", "prompt": a["prompt"], "attachments": a["attachments"] });
        self.past.begun.push(Begun { id: id.clone(), n: *n, from: from.clone(), first, opened: false });
        let done = Then::new(move |a: &mut App, r: Result<Value, String>| a.begun_answered(&id, r));
        link.cmd("runtime.create", a, For::Then(done));
    }

    /// The new tasks that are in the list by now open.
    pub fn open_begun(&mut self) {
        while let Some(i) = self.past.begun.iter().position(|x| !x.opened && self.task(&x.id).is_some()) {
            let x = &mut self.past.begun[i];
            x.opened = true;
            let (id, n, from) = (x.id.clone(), x.n, x.from.clone());
            self.past.answered(n, "");
            self.came(n, &from, &id);
        }
    }

    fn begun_answered(&mut self, id: &str, r: Result<Value, String>) {
        let Some(i) = self.past.begun.iter().position(|x| x.id == id) else { return };
        let x = self.past.begun.remove(i);
        self.past.answered(x.n, "");
        match r {
            Ok(v) => {
                self.past.took(x.n);
                self.ask_notes();
                if !x.opened {
                    self.came(x.n, &x.from, s(&v, "id"));
                }
            }
            // it's there, with your words in it
            Err(e) if x.opened => {
                self.past.took(x.n);
                self.refused(e);
            }
            Err(e) => self.sent_back(x.n, e),
        }
    }

    /// What a task is asked first, before its first turn is there.
    #[must_use]
    pub fn first_words(&self, id: &str) -> Option<Turn> {
        let o = self.open_of(id);
        if o.is_some_and(|o| !o.turns().is_empty()) {
            return None;
        }
        let session = o.map_or(Value::Null, wisp_view::model::Transcript::session);
        let sent = self.past.begun.iter().find(|x| x.id == id).map(|x| x.first.clone());
        let mut first = sent.or_else(|| o?.first_queued()).or_else(|| {
            let words = session.pointer("/ext/wisp.runtime/spec/prompt")?;
            Some(json!({ "id": "first", "prompt": words }))
        })?;
        if s(&first, "prompt").is_empty() && first["attachments"].as_array().is_none_or(Vec::is_empty) {
            return None;
        }
        let row = self.task(id)?;
        first["agent"] = json!(s(row, "agent"));
        first["model"] = json!(s(row, "model"));
        first["started_at"] = row.get("created_at").or_else(|| row.get("createdAt")).cloned().unwrap_or_default();
        Some(crate::state::read_turn(&session, &first))
    }
}

#[cfg(test)]
mod tests {
    use crate::link::{For, Link, News};
    use crate::state::{App, Page};
    use serde_json::{Value, json};
    use wisp_protocol::Row;

    fn list(id: &str) -> Vec<News> {
        let v = json!({ "id": id, "state": "running", "title": "Fix it", "agent": "claude", "created_at": 1, "updated_at": 2 });
        vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: id.to_owned(), v }])]
    }

    /// Sent from the New box: its id, and what waits for its answer.
    fn sent(words: &str) -> (App, String, For) {
        let (link, mut asked) = Link::caught();
        let mut a = App::with(link);
        a.turn_to(Page::New);
        a.drafts.insert(String::new(), rune::TextEdit::new(words.to_owned()));
        a.send(&mut rune::Tx::default());
        let (_, args, why) = asked().into_iter().find(|x| x.0 == "runtime.create").expect("it was sent");
        let id = args["id"].as_str().expect("an id of its own").to_owned();
        (a, id, why)
    }

    fn answer(a: &mut App, why: For, r: Result<Value, String>) {
        a.hear(vec![News::Answer(why, r)]);
    }

    #[test]
    fn it_opens_when_the_wisp_has_it_with_your_words_in_it() {
        let (mut a, id, why) = sent("Fix the login");
        assert_eq!(a.page, Page::New, "not before the wisp has it");
        a.hear(list(&id));
        assert_eq!(a.page, Page::Task(id.clone()));
        assert_eq!(a.first_words(&id).expect("your words").prompt, "Fix the login");
        a.go(Page::New);
        answer(&mut a, why, Ok(json!({ "id": id })));
        assert_eq!(a.page, Page::New, "it opened once");
        assert_eq!(a.past.begun.len() + a.past.sent.len() + a.past.on_way.len(), 0);
    }

    #[test]
    fn gone_somewhere_else_you_stay_there() {
        let (mut a, id, _) = sent("Fix the login");
        a.go(Page::Crew);
        a.hear(list(&id));
        assert_eq!(a.page, Page::Crew);
    }

    #[test]
    fn a_refused_one_is_in_the_box_again() {
        let (mut a, _, why) = sent("Fix the login");
        answer(&mut a, why, Err("No such folder".to_owned()));
        assert_eq!(a.page, Page::New);
        assert_eq!(a.drafts[""].text, "Fix the login");
        assert_eq!(a.past.begun.len(), 0);
    }
}
