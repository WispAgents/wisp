//! The document of an answer: its file opens beside the conversation, and one with no file there over the page.

use rune::Tx;
use serde_json::Value;
use wisp_view::model::s;

use crate::state::App;
use crate::ui::Card;

/// As it was when its answer came: the file may have moved on since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    /// the answer it's in
    pub turn: String,
    pub name: String,
    pub path: String,
    pub text: String,
}

impl App {
    /// Opens a document as the file it is. One that isn't in the task's folder is read over the page, from the answer.
    pub fn read_doc(&mut self, task: &str, b: &Value, tx: &mut Tx) {
        let (path, text) = (s(b, "path").to_owned(), s(b, "text").to_owned());
        if text.trim().is_empty() {
            return self.follow_url(&path, tx);
        }
        let turn = self.turns_of(task).iter().rev().find(|t| t.blocks.contains(b)).map_or_else(String::new, |t| t.id.clone());
        self.lit = None;
        let name = crate::ui::doc::name_of(b).to_owned();
        if let Some(path) = self.in_folder(&path).filter(|_| self.page_task().is_some()) {
            self.open_named(&path, 0, None);
            return self.said_in(&path, Doc { turn, name, path: path.clone(), text });
        }
        self.doc = Some(Doc { turn, name, path, text });
        self.card = Some(Card::Doc);
    }

    /// The one being read.
    #[must_use]
    pub fn reading_doc(&self) -> Option<&Doc> {
        self.doc.as_ref().filter(|_| self.card == Some(Card::Doc))
    }

    pub fn shut_doc(&mut self) {
        (self.card, self.doc, self.lit) = (None, None, None);
    }
}
