//! Fork: a copy of a task that goes on by itself. It opens as soon as the wisp has it, before its folder is made.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::{App, Page};

/// A new task's id, as wisp makes them: the time, then chance (UUID 7). None without chance: the wisp picks it.
pub fn new_id(now: i64) -> Option<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).ok()?;
    b[..6].copy_from_slice(&now.to_be_bytes()[2..]);
    b[6] = (b[6] & 0x0f) | 0x70;
    b[8] = (b[8] & 0x3f) | 0x80;
    Some(format!("{:032x}", u128::from_be_bytes(b)))
}

impl App {
    /// Forks a task, from this turn or from its latest, and opens the fork.
    pub fn fork(&mut self, id: &str, turn: Option<&str>) {
        let new = new_id(crate::state::now_ms()).unwrap_or_default();
        let mut args = json!({ "id": id });
        if let Some(t) = turn {
            args["turnId"] = json!(t);
        }
        if !new.is_empty() {
            args["newId"] = json!(new);
        }
        self.past.forks.push((new.clone(), self.page.clone()));
        let done = Then::new(move |a: &mut App, r: Result<Value, String>| {
            // none: it has opened already
            let left = a.past.forks.iter().position(|x| x.0 == new).map(|i| a.past.forks.remove(i));
            match r {
                Ok(v) => {
                    if let Some((_, from)) = left {
                        a.open_fork(s(&v, "id"), &from);
                    }
                }
                Err(e) => a.say(e),
            }
        });
        self.say("Forking it".to_owned());
        self.on(id).cmd("runtime.fork", args, For::Then(done));
    }

    /// The forks that are in the list by now open.
    pub fn open_forks(&mut self) {
        while let Some(i) = self.past.forks.iter().position(|x| self.task(&x.0).is_some()) {
            let (id, from) = self.past.forks.remove(i);
            self.open_fork(&id, &from);
        }
    }

    /// Words in the box stay with the task they were written for. Gone somewhere else meanwhile, you stay there.
    fn open_fork(&mut self, id: &str, from: &Page) {
        if id.is_empty() {
            return;
        }
        if self.page == *from {
            self.go(Page::Task(id.to_owned()));
        } else {
            self.say("Your fork is in the list".to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::new_id;
    use crate::link::{Link, News};
    use crate::state::{App, Page};
    use serde_json::json;
    use wisp_protocol::Row;

    fn list(ids: &[&str]) -> Vec<News> {
        let row = |id: &&str| {
            let v = json!({ "id": id, "state": "running", "title": id, "created_at": 1, "updated_at": 2 });
            Row { e: "session".to_owned(), id: (*id).to_owned(), v }
        };
        vec![News::Snapshot("list".to_owned(), ids.iter().map(row).collect())]
    }

    #[test]
    fn a_fork_opens_as_soon_as_it_is_there_whatever_was_sent_or_written_before() {
        let mut a = App::with(Link::offline());
        a.hear(list(&["t"]));
        a.go(Page::Task("t".to_owned()));
        // a message sent from another page before, and words in this one's box
        a.past.n = 3;
        a.drafts.insert("t".to_owned(), rune::TextEdit::new("half a thought".to_owned()));
        a.fork("t", None);
        let new = a.past.forks[0].0.clone();
        assert_eq!(a.page, Page::Task("t".to_owned()), "not before the wisp has it");
        a.hear(list(&["t", &new]));
        assert_eq!(a.page, Page::Task(new));
        assert_eq!(a.past.forks.len(), 0);
        assert_eq!(a.drafts["t"].text, "half a thought");
    }

    #[test]
    fn gone_somewhere_else_you_stay_there() {
        let mut a = App::with(Link::offline());
        a.hear(list(&["t"]));
        a.go(Page::Task("t".to_owned()));
        a.fork("t", None);
        let new = a.past.forks[0].0.clone();
        a.go(Page::New);
        a.hear(list(&["t", &new]));
        assert_eq!(a.page, Page::New);
    }

    #[test]
    fn its_id_is_one_the_wisp_takes() {
        let id = new_id(1_766_000_000_000).expect("chance");
        assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{id}");
        assert_eq!(&id[12..13], "7");
    }
}
