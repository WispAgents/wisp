//! Search (⌘K): the places of the app and every task you have, as you type; the words inside tasks come from the wisp.

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::state::{App, Page};

const SHOWN: usize = 14;

#[derive(Debug, Default)]
pub struct Find {
    pub q: TextEdit,
    pub at: usize,
    pub hits: Vec<Hit>,
    /// what the wisp found in the tasks' words, for the last question it was asked
    said: Vec<Hit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub to: Page,
    pub title: String,
    pub under: String,
}

const PLACES: [(&str, Page); 8] = [
    ("New task", Page::New),
    ("Home", Page::Home),
    ("Crew", Page::Crew),
    ("Scheduled", Page::Scheduled),
    ("For later", Page::Later),
    ("My Stuff", Page::Stuff),
    ("Settled", Page::Settled),
    ("Settings", Page::Settings(crate::settings::Part::General)),
];

/// Every word typed is somewhere in it, whatever the case.
fn has(words: &[String], title: &str) -> bool {
    let t = title.to_lowercase();
    words.iter().all(|w| t.contains(w.as_str()))
}

impl App {
    pub fn open_find(&mut self, tx: &mut Tx) {
        self.find = Some(Find::default());
        self.pop = None;
        self.drawer = false;
        self.look_up();
        tx.focus_when_shown("find-in", true);
    }

    /// The list for what's typed now.
    pub fn look_up(&mut self) {
        let Some(f) = &self.find else { return };
        let words: Vec<String> = f.q.text.to_lowercase().split_whitespace().map(str::to_owned).collect();
        let mut hits: Vec<Hit> = PLACES
            .iter()
            .filter(|(n, _)| words.is_empty() || has(&words, n))
            .map(|(n, p)| Hit { to: p.clone(), title: (*n).to_owned(), under: String::new() })
            .collect();
        if words.is_empty() {
            hits.clear();
        }
        for m in self.crew.iter().filter(|m| !words.is_empty() && has(&words, s(m, "name"))) {
            hits.push(Hit { to: Page::Member(s(m, "id").to_owned()), title: s(m, "name").to_owned(), under: s(m, "role").to_owned() });
        }
        let mut tasks: Vec<(i64, &String, &Value)> = self
            .tasks
            .rows
            .iter()
            .filter(|(_, t)| has(&words, s(t, "title")))
            .map(|(id, t)| (wisp_view::model::updated(t), id, t))
            .collect();
        tasks.sort_by_key(|x| std::cmp::Reverse(x.0));
        for (_, id, t) in tasks.into_iter().take(SHOWN) {
            hits.push(Hit { to: Page::Task(id.clone()), title: s(t, "title").to_owned(), under: self.project(t) });
        }
        for h in &f.said {
            if !words.is_empty() && !hits.iter().any(|x| x.to == h.to) {
                hits.push(h.clone());
            }
        }
        hits.truncate(SHOWN);
        if let Some(f) = &mut self.find {
            f.at = f.at.min(hits.len().saturating_sub(1));
            f.hits = hits;
        }
    }

    /// The words changed: this computer's own list at once, and the wisp's search of what was said in tasks.
    pub fn typed(&mut self) {
        let Some(f) = &mut self.find else { return };
        f.at = 0;
        f.said.clear();
        let q = f.q.text.trim().to_owned();
        if q.len() > 1 {
            self.link.cmd("runtime.search", json!({ "q": q }), For::Found(q.clone()));
        }
        self.look_up();
    }

    pub fn found(&mut self, q: &str, r: &Value) {
        let Some(f) = self.find.as_mut().filter(|f| f.q.text.trim() == q) else { return };
        let list = r.as_array().or_else(|| r.get("hits").and_then(Value::as_array));
        f.said = list
            .into_iter()
            .flatten()
            .map(|h| Hit {
                to: Page::Task(s(h, "id").to_owned()),
                title: s(h, "title").to_owned(),
                under: crate::ui::home::first_line(s(h, "snippet")),
            })
            .collect();
        self.look_up();
    }

    pub fn move_find(&mut self, by: isize) {
        if let Some(f) = self.find.as_mut().filter(|f| !f.hits.is_empty()) {
            let n = f.hits.len().cast_signed();
            f.at = (f.at.cast_signed() + by).rem_euclid(n).cast_unsigned();
        }
    }

    pub fn pick_find(&mut self, i: usize, tx: &mut Tx) {
        let Some(to) = self.find.as_ref().and_then(|f| f.hits.get(i)).map(|h| h.to.clone()) else { return };
        self.find = None;
        let new = to == Page::New;
        self.go(to);
        if new {
            tx.focus("prompt", false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Find, has};
    use crate::link::{Link, News};
    use crate::state::{App, Page};
    use serde_json::json;
    use wisp_protocol::Row;

    #[test]
    fn it_finds_places_and_tasks_by_any_of_their_words() {
        let mut a = App::with(Link::offline());
        let row = |id: &str, title: &str, state: &str| Row {
            e: "session".into(),
            id: id.into(),
            v: json!({ "id": id, "title": title, "state": state }),
        };
        a.hear(vec![News::Snapshot(
            "list".into(),
            vec![row("t", "Fix the flaky sync test", "done"), row("u", "Write the guide", "review")],
        )]);
        a.find = Some(Find { q: rune::TextEdit::new("TEST fix"), ..Find::default() });
        a.look_up();
        let f = a.find.as_ref().unwrap();
        assert_eq!(f.hits.iter().map(|h| &h.to).collect::<Vec<_>>(), [&Page::Task("t".into())], "a settled one too");
        a.found("TEST fix", &json!([{ "id": "z", "title": "Older", "snippet": "the fix for that test" }, { "id": "t", "title": "Fix" }]));
        assert_eq!(a.find.as_ref().unwrap().hits.len(), 2, "one the wisp found too, and none twice");
        a.found("something else", &json!([{ "id": "y", "title": "Late" }]));
        assert_eq!(a.find.as_ref().unwrap().hits.len(), 2, "an answer to an older question is dropped");
        a.find.as_mut().unwrap().q = rune::TextEdit::new("sett");
        a.look_up();
        assert!(a.find.as_ref().unwrap().hits.iter().any(|h| matches!(h.to, Page::Settings(_))));
        assert!(has(&[], "anything"));
    }
}
