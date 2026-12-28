//! What you say about part of an answer: words you selected, or one block of it. It waits over the prompt box with the
//! comments on lines, and goes with your next message.

use rune::{SelectionChange, TextEdit, Tx};

use serde_json::Value;
use wisp_view::model::s;

use crate::review::Comment;
use crate::state::App;

/// Words selected in an answer, and where the pointer let them go.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub turn: String,
    /// what they're from: the answer, or a document it gave
    pub name: String,
    pub words: String,
    pub at: [f32; 2],
}

/// A comment being written. `was`: the waiting one it changes.
#[derive(Debug, Clone)]
pub struct Noting {
    pub on: String,
    pub label: String,
    pub quote: String,
    pub text: TextEdit,
    /// where it opens; `None` is over the prompt box
    pub at: Option<[f32; 2]>,
    pub was: Option<usize>,
}

/// What you picked, short enough to quote: whole lines, past a few the rest is left out.
#[must_use]
pub fn quoted(words: &str) -> String {
    const MOST: usize = 600;
    let clean: Vec<&str> = words.trim().lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    let all = clean.join("\n");
    if all.chars().count() <= MOST { all } else { format!("{}\u{2026}", all.chars().take(MOST).collect::<String>().trim_end()) }
}

/// What a block is called when you speak about all of it. `None`: words of the answer, or things to press.
#[must_use]
pub fn block_name(b: &serde_json::Value) -> Option<String> {
    let s = |k| wisp_view::model::s(b, k);
    let kind = match s("type") {
        "files" | "tree" => "the files",
        "diff" | "code" => "the code",
        "tests" => "the tests",
        "chart" => "the chart",
        "stats" => "the numbers",
        "flow" | "graph" => "the diagram",
        "compare" => "the comparison",
        "walk" => "the walk",
        "steps" | "checklist" => "the list",
        "image" => "the picture",
        "video" => "the video",
        "preview" => "the page",
        "map" => "the map",
        "doc" => "the document",
        "terminal" => "the output",
        "commits" => "the commits",
        "callout" => "the note",
        _ => return None,
    };
    let title = [s("title"), s("file"), s("caption")].into_iter().find(|x| !x.trim().is_empty());
    Some(title.map_or_else(|| kind.to_owned(), |t| t.chars().take(60).collect()))
}

/// An answer to paste elsewhere: its words, then what its blocks say. What's only to press stays out.
#[must_use]
pub fn whole(answer: &str, blocks: &[Value]) -> String {
    let mut out = vec![answer.trim().to_owned()];
    // a block can say again what the words before it did
    for b in blocks.iter().map(said) {
        if !out.iter().any(|x| x.contains(b.trim())) {
            out.push(b);
        }
    }
    out.retain(|x| !x.trim().is_empty());
    out.join("\n\n")
}

fn said(b: &Value) -> String {
    let g = |k: &str| s(b, k).trim().to_owned();
    if matches!(s(b, "type"), "next" | "actions" | "app" | "blocked") {
        return String::new();
    }
    let mut out = vec![g("title"), g("question")];
    for k in ["summary", "text", "caption", "command", "output"] {
        out.push(g(k));
    }
    if !g("code").is_empty() {
        out.push(format!("```{}\n{}\n```", s(b, "language"), s(b, "code").trim_end()));
    }
    for k in ["path", "file", "url"] {
        out.push(g(k));
    }
    if s(b, "type") == "tests" {
        let n = |k: &str| b.get(k).and_then(Value::as_i64).unwrap_or(0);
        out.push(format!("{} passed, {} failed", n("passed"), n("failed")));
    }
    for (k, list) in ["items", "options", "nodes", "places", "failures"].iter().filter_map(|k| Some((*k, b.get(*k)?.as_array()?))) {
        let lines = list.iter().map(|x| {
            let done = x.get("done").and_then(Value::as_bool).map(|d| if d { "[x]" } else { "[ ]" });
            let value = x.get("value").map_or_default(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned));
            // an option goes by its label: the reply is what's sent for you
            let keys: &[&str] = if k == "options" { &["label"] } else { &["hash", "name", "label", "title", "path", "text", "message"] };
            let mut w: Vec<String> = x.as_str().map(str::to_owned).into_iter().chain(keys.iter().map(|k| s(x, k).to_owned())).collect();
            w.push(value);
            let head = w.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
            let more = ["detail", "note", "address"].iter().map(|k| s(x, k)).find(|x| !x.is_empty()).map(|x| format!(": {x}"));
            format!("- {}{head}{}", done.map_or_default(|d| format!("{d} ")), more.unwrap_or_default())
        });
        out.push(lines.collect::<Vec<_>>().join("\n"));
    }
    for k in ["before", "after"] {
        let Some(x) = b.get(k) else { continue };
        let items = x.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        let list: Vec<String> = items.map(|i| format!("- {i}")).collect();
        out.push(x.as_str().map_or_else(|| format!("{}\n{}", s(x, "label"), list.join("\n")), str::to_owned));
    }
    out.retain(|x| !x.trim().is_empty());
    out.join("\n")
}

impl App {
    /// The selection in a turn moved, ended or went.
    pub fn picking(&mut self, turn: &str, name: &str, c: &SelectionChange, tx: &mut Tx) {
        let words = c.selection().map(|x| quoted(x.text())).filter(|w| !w.is_empty() && !c.dragging());
        let now = words.map(|words| Picked { turn: turn.to_owned(), name: name.to_owned(), words, at: self.at.get() });
        // another turn's selection may have begun before this one hears its own is gone
        if now.is_none() && self.lit.as_ref().is_none_or(|p| p.turn != turn || p.name != name) {
            return tx.live_only();
        }
        self.lit = now;
    }

    fn question_of(&self, turn: &str) -> String {
        self.turns.iter().find(|t| t.id == turn).map_or_else(String::new, |t| {
            let plain = crate::suggest::decoded(&t.prompt);
            crate::review::comments_in(&plain).map_or(plain.as_str(), |x| x.1).trim().to_owned()
        })
    }

    /// Starts a comment on the words that are selected.
    pub fn note_picked(&mut self, tx: &mut Tx) {
        let Some(p) = self.lit.take() else { return };
        let (on, at) = (self.question_of(&p.turn), Some(p.at));
        self.noting = Some(Noting { on, label: p.name, quote: p.words, text: TextEdit::new(""), at, was: None });
        tx.focus_when_shown("remark", false);
    }

    /// Starts one on a whole block: a chart, a table, a list of files.
    pub fn note_block(&mut self, turn: &str, label: &str, at: [f32; 2], tx: &mut Tx) {
        let (on, label) = (self.question_of(turn), label.to_owned());
        self.noting = Some(Noting { on, label, quote: String::new(), text: TextEdit::new(""), at: Some(at), was: None });
        tx.focus_when_shown("remark", false);
    }

    /// One that waits, to change what it says.
    pub fn note_again(&mut self, c: &Comment, tx: &mut Tx) {
        let was = self.comments.get(self.draft_key()).and_then(|l| l.iter().position(|x| x == c));
        let text = TextEdit::new(c.note.clone());
        self.noting = Some(Noting { on: c.on.clone(), label: c.label.clone(), quote: c.quote.clone(), text, at: None, was });
        tx.focus_when_shown("remark", false);
    }

    pub fn keep_note(&mut self, tx: &mut Tx) {
        let Some(w) = self.noting.take() else { return };
        let note = w.text.text.trim().to_owned();
        if !note.is_empty() {
            let one = Comment { on: w.on, line: None, label: w.label, quote: w.quote, note };
            let list = self.comments.entry(self.draft_key().to_owned()).or_default();
            match w.was.and_then(|i| list.get_mut(i)) {
                Some(c) => *c = one,
                None => list.push(one),
            }
            self.keep();
        }
        tx.focus("prompt", false);
    }

    pub fn drop_note(&mut self) {
        self.noting = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{block_name, quoted, whole};
    use serde_json::json;

    #[test]
    fn a_block_goes_by_its_title_else_by_what_it_is() {
        assert_eq!(block_name(&json!({ "type": "chart", "title": "Load" })).as_deref(), Some("Load"));
        assert_eq!(block_name(&json!({ "type": "tests" })).as_deref(), Some("the tests"));
        assert_eq!(block_name(&json!({ "type": "question" })), None);
    }

    #[test]
    fn a_quote_is_whole_lines_and_never_a_page() {
        assert_eq!(quoted("  one  \n\n two \n"), "one\n two");
        let long = quoted(&"word ".repeat(400));
        assert!(long.chars().count() <= 601 && long.ends_with('\u{2026}'), "{}", long.len());
    }

    #[test]
    fn a_copied_answer_has_what_its_blocks_say() {
        let blocks = [
            json!({ "type": "steps", "title": "What I did", "items": [{ "title": "Read it", "detail": "all" }, { "text": "Ship", "done": false }] }),
            json!({ "type": "code", "language": "sh", "code": "ls\n" }),
            json!({ "type": "stats", "items": [{ "label": "tests", "value": 42 }] }),
            json!({ "type": "next", "items": ["Do more"] }),
        ];
        let is = "All done.\n\nWhat I did\n- Read it: all\n- [ ] Ship\n\n```sh\nls\n```\n\n- tests 42";
        assert_eq!(whole(" All done. ", &blocks), is);
        assert_eq!(whole("", &[]), "");
    }
}
