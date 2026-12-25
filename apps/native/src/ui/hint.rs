//! What a name in a file is, as the language's own server says it.

use rune::El;
use serde_json::json;
use wisp_view::model::s;

use super::{Look, button, words};
use crate::state::App;
use crate::theme;

/// What the wisp keeps under this name.
const READ: &str = "hint";

/// Line and column of a place in a text, both from 1, the column as editors count it.
pub fn place(text: &str, at: usize) -> (usize, usize) {
    let before = text.get(..at).unwrap_or(text);
    let line = before.rsplit('\n').next().unwrap_or_default();
    (before.matches('\n').count() + 1, line.encode_utf16().count() + 1)
}

impl App {
    pub fn what_is(&mut self, at: usize) {
        let Some(f) = &self.panel.file else { return };
        let name = crate::files::name_at(&f.text.text, at).to_owned();
        if name.is_empty() {
            return self.say("Put the caret on a name first".to_owned());
        }
        let (line, col) = place(&f.text.text, at);
        let id = self.draft_key().to_owned();
        let args = json!({ "id": id, "op": "hover", "path": f.path, "text": f.text.text, "line": line, "col": col });
        self.reads.insert(READ.to_owned(), crate::desk::Read::default());
        self.hint = name;
        self.card = Some(super::Card::Hint);
        self.then(&id, "lsp.ask", args, |s, r| s.read_came(READ, r));
    }

    /// The language's server, put on this computer. Its answer is there the next time.
    fn install_server(&mut self, lang: &str) {
        self.card = None;
        self.say("Installing it".to_owned());
        let id = self.draft_key().to_owned();
        self.then(&id, "lsp.install", json!({ "lang": lang }), |s, r| match r {
            Ok(_) => s.say("Installed. Ask again".to_owned()),
            Err(e) => s.say(e),
        });
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let close = |s: &mut App| s.card = None;
    let v = app.got(READ);
    let says = s(v, "hover");
    let inner = if let Some(say) = app.unread(READ) {
        super::desk::unread(app, READ, &say, l)
    } else if !says.is_empty() {
        super::task::prose("hint", says, false, l)
    } else if s(v, "lsp").is_empty() {
        let c = rune::col().key("hint").w_full().gap(12.0);
        let lang = s(v, "lang").to_owned();
        match s(v, "install") {
            "" if !lang.is_empty() => {
                c.child(words("none", "This computer has no language server for it. Install one, then ask again.", theme::body(), l.t.mut_))
            }
            "" => c.child(words("none", "wisp can't read this kind of file by its names yet.", theme::body(), l.t.mut_)),
            name => c
                .child(words(
                    "none",
                    format!("To say what it is, wisp needs the {name} language server. It isn't on this computer yet."),
                    theme::body(),
                    l.t.mut_,
                ))
                .child(button("get", "Install it", true, l).self_start().on_press(move |s: &mut App| s.install_server(&lang))),
        }
    } else {
        super::desk::quiet("Nothing is said of it.", l)
    };
    super::desk::card(&app.hint, 600.0, inner, close, l)
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_place_counts_from_one_as_editors_do() {
        assert_eq!(place("ab\ncd", 0), (1, 1));
        assert_eq!(place("ab\ncd", 4), (2, 2));
        assert_eq!(place("\u{1f600}x", 4), (1, 3));
    }
}
