//! A task you begin opens as you send it, before the wisp has it: your words are there while it's prepared.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::compose::Place;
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
    /// how it stands in the list until the wisp's own row is there
    row: Value,
    opened: bool,
}

/// Marks a row made here.
const OURS: &str = "begun";

impl App {
    /// Starts a new task, where the next prompt goes, and opens it.
    pub fn begin_task(&mut self, a: Value) {
        let far = if let Place::Far(id) = &self.place { id.clone() } else { String::new() };
        self.begin_task_by(&self.there().clone(), &far, a);
    }

    /// The same, through this wisp.
    pub fn begin_task_here(&mut self, a: Value) {
        self.begin_task_by(&self.link.clone(), "", a);
        self.open_begun();
    }

    fn begin_task_by(&mut self, link: &crate::link::Link, far: &str, mut a: Value) {
        let why = self.created();
        let (Some(id), For::Created(n, from)) = (crate::fork::new_id(crate::state::now_ms()), &why) else {
            return link.cmd("runtime.create", a, why);
        };
        a["id"] = json!(id);
        let first = json!({ "id": "first", "prompt": a["prompt"], "attachments": a["attachments"] });
        let words = crate::ui::home::first_line(&crate::suggest::decoded(s(&a, "prompt")));
        let now = crate::state::now_ms();
        let mut row = json!({
            "id": id, "title": if s(&a, "title").is_empty() { &words } else { s(&a, "title") }, "state": "running", "status": "info",
            "turnCount": 0, "agent": a["agent"], "model": a["model"], "mode": a["mode"], "cwd": a["cwd"], "createdAt": now, "updatedAt": now,
            "project": s(&a, "cwd").trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next(), OURS: true,
        });
        if !far.is_empty() {
            row[crate::far::FROM] = json!(far);
        }
        self.past.begun.push(Begun { id: id.clone(), n: *n, from: from.clone(), first, row, opened: false });
        let done = Then::new(move |a: &mut App, r: Result<Value, String>| a.begun_answered(&id, r));
        link.cmd("runtime.create", a, For::Then(done));
    }

    /// The new tasks are in the list, and open.
    pub fn open_begun(&mut self) {
        let mut new = false;
        for x in &self.past.begun {
            if !self.tasks.rows.contains_key(&x.id) {
                self.tasks.rows.insert(x.id.clone(), x.row.clone());
                new = true;
            }
        }
        if new {
            self.arrange();
        }
        while let Some(i) = self.past.begun.iter().position(|x| !x.opened) {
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
                if s(&v, "id") != id {
                    // an older wisp gave it an id of its own
                    self.drop_ours(id);
                    self.came(x.n, &Page::Task(id.to_owned()), s(&v, "id"));
                }
            }
            // it's there, with your words in it
            Err(e) if self.task(id).is_some_and(|t| t.get(OURS).is_none()) => {
                self.past.took(x.n);
                self.refused(e);
            }
            Err(e) => {
                if self.page == Page::Task(id.to_owned()) {
                    self.go(x.from);
                }
                self.drop_ours(id);
                self.sent_back(x.n, e);
            }
        }
    }

    fn drop_ours(&mut self, id: &str) {
        if self.task(id).is_some_and(|t| t.get(OURS).is_some()) {
            self.tasks.rows.remove(id);
            self.drafts.remove(id);
            self.arrange();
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
    use wisp_view::model::s;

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
    fn it_opens_as_you_send_it_with_your_words_in_it() {
        let (mut a, id, why) = sent("Fix the login");
        assert_eq!(a.page, Page::Task(id.clone()));
        assert_eq!(a.first_words(&id).expect("your words").prompt, "Fix the login");
        assert_eq!(s(a.task(&id).expect("in the list"), "title"), "Fix the login");
        a.hear(list(&id));
        assert_eq!(s(a.task(&id).expect("the wisp's own"), "title"), "Fix it");
        a.go(Page::New);
        answer(&mut a, why, Ok(json!({ "id": id })));
        assert_eq!(a.page, Page::New, "it opened once");
        assert_eq!(a.past.begun.len() + a.past.sent.len() + a.past.on_way.len(), 0);
    }

    #[test]
    fn a_list_without_it_yet_doesn_t_take_it_away() {
        let (mut a, id, _) = sent("Fix the login");
        a.hear(list("another"));
        assert_eq!(a.page, Page::Task(id.clone()));
        assert!(a.task(&id).is_some());
    }

    #[test]
    fn a_refused_one_is_in_the_box_again() {
        let (mut a, id, why) = sent("Fix the login");
        answer(&mut a, why, Err("No such folder".to_owned()));
        assert_eq!(a.page, Page::New);
        assert_eq!(a.drafts[""].text, "Fix the login");
        assert!(a.task(&id).is_none());
        assert_eq!(a.past.begun.len(), 0);
    }

    #[test]
    fn a_page_the_wisp_does_not_have_yet_asks_nothing_of_it() {
        let (link, mut asked) = Link::caught();
        let mut a = App::with(link);
        a.turn_to(Page::New);
        a.drafts.insert(String::new(), rune::TextEdit::new("Fix it".to_owned()));
        a.send(&mut rune::Tx::default());
        a.hear(Vec::new());
        let about: Vec<String> = asked().into_iter().filter(|x| x.0 != "runtime.create").map(|x| format!("{} {}", x.0, x.1)).collect();
        assert_eq!(about, Vec::<String>::new());
    }
}
