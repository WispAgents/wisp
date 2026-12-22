//! Any file of the task's folder, in the panel: found by its name or its words, read, changed and saved. Saved only
//! over what was read, and never while the agent works there (the wisp refuses both).

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::review::n;
use crate::state::{App, Page};
use crate::ui::Card;

/// A file open in the panel.
#[derive(Debug)]
pub struct Opened {
    pub path: String,
    pub text: TextEdit,
    /// what's on disk as far as this knows
    was: String,
    hash: String,
    pub busy: bool,
    /// why it can't be shown
    pub bad: String,
    /// the line to go to once it's read
    line: usize,
    /// which task wrote each line, where the repo keeps its story: line, task, its title
    pub why: Vec<(usize, String, String)>,
}

impl Opened {
    #[must_use]
    pub fn changed(&self) -> bool {
        self.text.text != self.was
    }

    /// The line the caret's on, and the last one selected.
    #[must_use]
    pub fn lines(&self) -> (usize, usize) {
        let (a, b) = self.text.range();
        let of = |at: usize| self.text.text.get(..at).map_or(1, |t| t.matches('\n').count() + 1);
        (of(a), of(b))
    }
}

/// Where in the text a line starts.
fn start_of(text: &str, line: usize) -> usize {
    text.match_indices('\n').nth(line.saturating_sub(2)).filter(|_| line > 1).map_or(0, |(i, _)| i + 1)
}

/// The name around that place, if it's in one.
#[must_use]
pub fn name_at(text: &str, at: usize) -> &str {
    let is = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let from = text.get(..at).map_or(0, |t| t.rfind(|c| !is(c)).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8)));
    let to = text.get(at..).map_or(text.len(), |t| at + t.find(|c| !is(c)).unwrap_or(t.len()));
    text.get(from..to).filter(|w| !w.starts_with(|c: char| c.is_ascii_digit())).unwrap_or_default()
}

/// The best place a name is declared: the same kind of file, not this one, first.
fn best<'a>(hits: &'a [Value], here: &str) -> Option<&'a Value> {
    let ext = |p: &str| p.rsplit('.').next().unwrap_or_default().to_owned();
    let mine = ext(here);
    let same = |h: &&Value| ext(s(h, "path")) == mine;
    hits.iter().filter(same).find(|h| s(h, "path") != here).or_else(|| hits.iter().find(same)).or_else(|| hits.first())
}

impl App {
    /// The finder over the page: names as you type, then the files whose words match.
    pub fn find_file(&mut self, tx: &mut Tx) {
        let id = self.draft_key().to_owned();
        if self.names.get(&id).is_none_or(std::vec::Vec::is_empty) {
            self.on(&id).cmd("worktrees.files", json!({ "id": id }), For::Names(id.clone()));
        }
        self.pop_q = TextEdit::new("");
        self.hits.clear();
        self.hit = 0;
        (self.lens.uses, self.lens.swap) = (None, None);
        self.card = Some(Card::Files);
        tx.focus_when_shown("files-q", false);
    }

    /// What's found so far: names first, then lines of files.
    pub fn found_files(&self) -> Vec<(String, usize, String)> {
        let q = self.pop_q.text.trim();
        let words = |h: &Value| (s(h, "path").to_owned(), usize::try_from(n(h, "line")).unwrap_or(0), s(h, "text").to_owned());
        if self.lens.uses.is_some() {
            let low = q.to_lowercase();
            let fits = |h: &&Value| format!("{} {}", s(h, "path"), s(h, "text")).to_lowercase().contains(&low);
            return self.hits.iter().filter(fits).map(words).collect();
        }
        if self.lens.swap.is_some() {
            return self.hits.iter().filter(|h| !q.is_empty() && s(h, "text").contains(q)).map(words).collect();
        }
        let Some(all) = self.names.get(self.draft_key()) else { return Vec::new() };
        let mut out: Vec<(String, usize, String)> = if q.is_empty() {
            let changed = self.panel.files.iter().flatten().map(|f| f.d.path.clone());
            let mut out: Vec<String> = changed.take(60).collect();
            let rest: Vec<String> = all.iter().filter(|f| !out.contains(f)).take(60).cloned().collect();
            out.extend(rest);
            out.into_iter().map(|f| (f, 0, String::new())).collect()
        } else {
            crate::suggest::files(all, q).into_iter().take(40).map(|f| (f.to_owned(), 0, String::new())).collect()
        };
        out.extend(self.hits.iter().map(words));
        out
    }

    /// The files' words are looked through too, once there are a few letters to look for.
    pub fn files_typed(&mut self) {
        self.hit = 0;
        if self.lens.uses.is_some() {
            return;
        }
        self.hits.clear();
        let q = self.pop_q.text.trim().to_owned();
        if q.chars().count() < 3 {
            return;
        }
        let id = self.draft_key().to_owned();
        self.then(&id.clone(), "worktrees.grep", json!({ "id": id, "q": q }), move |s, r| {
            if s.card == Some(Card::Files) && s.pop_q.text.trim() == q {
                s.hits = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default().into_iter().take(60).collect();
            }
        });
    }

    /// A key while the finder is open. True: it was the finder's.
    pub fn finder_key(&mut self, e: &rune::KeyEvent, tx: &mut Tx) -> bool {
        match &e.key {
            rune::Key::Escape => {
                self.card = None;
                if self.panel.file.is_some() {
                    tx.focus("editor", false);
                }
            }
            rune::Key::Down => self.move_hit(1),
            rune::Key::Up => self.move_hit(-1),
            rune::Key::Enter if self.lens.swap.is_none() => self.pick_hit(self.hit),
            rune::Key::Enter => self.swap_all(),
            _ => return false,
        }
        true
    }

    fn move_hit(&mut self, by: isize) {
        let n = self.found_files().len().cast_signed();
        if n > 0 {
            self.hit = (self.hit.cast_signed() + by).rem_euclid(n).cast_unsigned();
            self.reveal = Some(format!("hit-{}", self.hit));
        }
    }

    pub fn pick_hit(&mut self, i: usize) {
        let Some((path, line, _)) = self.found_files().into_iter().nth(i) else { return };
        self.card = None;
        self.edit_file(&path, line);
    }

    /// Opens a file in the panel, at a line if there's one to go to.
    pub fn edit_file(&mut self, path: &str, line: usize) {
        if self.panel.tab != Some(crate::panel::Tab::Review) {
            self.show(Some(crate::panel::Tab::Review));
        }
        if let Some(f) = self.panel.file.as_mut().filter(|f| f.path == path) {
            let at = start_of(&f.text.text, line);
            f.text.set_caret(at);
            self.go_to_line(line);
            return;
        }
        if self.panel.file.as_ref().is_some_and(Opened::changed) {
            let path = path.to_owned();
            return self.save_first(move |s| s.edit_file(&path, line));
        }
        self.panel.file = Some(Opened {
            path: path.to_owned(),
            text: TextEdit::new(""),
            was: String::new(),
            hash: String::new(),
            busy: true,
            bad: String::new(),
            line,
            why: Vec::new(),
        });
        let (id, path) = (self.draft_key().to_owned(), path.to_owned());
        self.then(&id.clone(), "worktrees.source", json!({ "id": id, "path": path }), move |s, r| s.file_read(&path, r));
    }

    fn file_read(&mut self, path: &str, r: Result<Value, String>) {
        let Some(f) = self.panel.file.as_mut().filter(|f| f.path == path && f.busy) else { return };
        f.busy = false;
        let v = match r {
            Ok(v) => v,
            Err(e) => {
                f.bad = e;
                return;
            }
        };
        s(&v, "text").clone_into(&mut f.was);
        s(&v, "hash").clone_into(&mut f.hash);
        f.text = TextEdit::new(&f.was).with_return_inserts_newline(true);
        let line = f.line;
        f.text.set_caret(start_of(&f.was, line));
        self.file_typed();
        self.focus = Some("editor");
        if line > 0 {
            self.go_to_line(line);
        }
        let (id, me) = (self.draft_key().to_owned(), path.to_owned());
        self.then(&id, "history.blame", json!({ "target": me, "repo": s(&v, "root"), "byLine": true }), move |a, r| {
            let Some(f) = a.panel.file.as_mut().filter(|f| f.path == me) else { return };
            let v = r.unwrap_or(Value::Null);
            let lines = v.get("byLine").and_then(Value::as_array).into_iter().flatten();
            let mut last = String::new();
            for x in lines {
                // said where a task's lines begin, not on each of them
                let (task, line) = (s(x, "task"), usize::try_from(n(x, "line")).unwrap_or(0));
                if !task.is_empty() && task != last {
                    f.why.push((line, task.to_owned(), s(x, "title").to_owned()));
                }
                task.clone_into(&mut last);
            }
        });
    }

    #[allow(clippy::cast_precision_loss)] // a line's place on the screen
    pub(crate) fn go_to_line(&mut self, line: usize) {
        self.glide = Some(("file-in", (line.saturating_sub(6) as f32) * 20.0));
        self.focus = Some("editor");
    }

    /// It changed on disk: read again, the caret on its line.
    pub fn read_file_again(&mut self) {
        let id = self.draft_key().to_owned();
        let Some(f) = self.panel.file.as_mut().filter(|f| !f.changed() && !f.busy) else { return };
        f.line = f.lines().0;
        f.busy = true;
        f.why.clear();
        let path = f.path.clone();
        self.then(&id.clone(), "worktrees.source", json!({ "id": id, "path": path }), move |s, r| s.file_read(&path, r));
    }

    /// The open file has changes: they're saved, or left on purpose, before what comes next.
    fn save_first(&mut self, next: impl Fn(&mut Self) + Send + Sync + 'static) {
        let next = std::sync::Arc::new(next);
        let then = next.clone();
        let name = self.panel.file.as_ref().map_or("", |f| f.path.rsplit('/').next().unwrap_or(&f.path)).to_owned();
        let ask = crate::desk::Sheet::new("Save what you changed?", "Save", move |s, _| {
            let next = next.clone();
            s.save_then(move |s| next(s));
        });
        self.sheet = Some(ask.note(format!("{name} has changes that aren't saved.")).also("Leave it unsaved", move |s| {
            s.sheet = None;
            s.panel.file = None;
            then(s);
        }));
        self.focus = Some("sheet-go");
    }

    pub fn save_file(&mut self) {
        self.save_then(|_| {});
    }

    /// What comes next waits for the save, and doesn't happen when it's refused.
    fn save_then(&mut self, next: impl Fn(&mut Self) + Send + 'static) {
        let id = self.draft_key().to_owned();
        let Some(f) = self.panel.file.as_mut().filter(|f| f.changed() && !f.busy && f.bad.is_empty()) else { return };
        f.busy = true;
        let (path, text) = (f.path.clone(), f.text.text.clone());
        let args = json!({ "id": id, "path": path, "text": text, "hash": f.hash });
        self.then(&id, "worktrees.save", args, move |s, r| {
            let Some(f) = s.panel.file.as_mut().filter(|f| f.path == path) else { return };
            f.busy = false;
            match r {
                Ok(v) => {
                    f.was = text;
                    wisp_view::model::s(&v, "hash").clone_into(&mut f.hash);
                    s.files_again();
                    next(s);
                }
                Err(e) => s.say(e),
            }
        });
    }

    /// Back to the changes; what isn't saved is asked about.
    pub fn close_file(&mut self) {
        if self.panel.file.as_ref().is_some_and(Opened::changed) {
            return self.save_first(Self::close_file);
        }
        self.panel.file = None;
    }

    /// Where the name under the caret is declared in the task's folder.
    pub fn go_to_name(&mut self, at: usize) {
        let Some(f) = &self.panel.file else { return };
        let (here, name) = (f.path.clone(), name_at(&f.text.text, at).to_owned());
        if name.is_empty() {
            return self.say("Put the caret on a name first".to_owned());
        }
        // the language's own server knows; without one it's looked for as a word that's declared
        self.ask_server("definition", at, move |s, v| {
            let hits = v.get("hits").and_then(Value::as_array).cloned().unwrap_or_default();
            if let Some(h) = hits.first() {
                return s.edit_file(wisp_view::model::s(h, "path"), usize::try_from(n(h, "line")).unwrap_or(0));
            }
            s.go_to_word(name, here);
        });
    }

    fn go_to_word(&mut self, name: String, here: String) {
        let id = self.draft_key().to_owned();
        self.then(&id.clone(), "worktrees.grep", json!({ "id": id, "def": name }), move |s, r| {
            let hits = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            match best(&hits, &here) {
                Some(h) => s.edit_file(wisp_view::model::s(h, "path"), usize::try_from(n(h, "line")).unwrap_or(0)),
                None => s.say(format!("{name} isn't declared in this folder")),
            }
        });
    }

    /// The file at the caret's line, in the editor Settings names.
    pub fn edit_file_out(&mut self, at: usize, tx: &mut Tx) {
        let Some(f) = &self.panel.file else { return };
        let line = f.text.text.get(..at).map_or(1, |t| t.matches('\n').count() + 1);
        let full = self.whole_path(&f.path);
        self.edit_at(&full, line, tx);
    }

    /// Names the file, or the lines selected, in the reply box.
    pub fn ask_about_file(&mut self, tx: &mut Tx) {
        let Some(f) = &self.panel.file else { return };
        let (a, b) = f.lines();
        let at = if a == b { format!("@{} ", f.path) } else { format!("@{} lines {a} to {b}: ", f.path) };
        self.to_reply(&at, tx);
    }

    /// The task that wrote a line: it opens, unless it's from somebody else's wisp.
    pub fn open_writer(&mut self, task: &str, title: &str) {
        if self.task(task).is_some() {
            self.go(Page::Task(task.to_owned()));
        } else {
            self.say(format!("Written in \u{201c}{title}\u{201d}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{best, name_at, start_of};

    #[test]
    fn a_line_starts_after_the_break_before_it() {
        let t = "a\nbb\n\nc";
        assert_eq!([0, 1, 2, 3, 4, 9].map(|n| start_of(t, n)), [0, 0, 2, 5, 6, 0]);
    }

    #[test]
    fn the_name_under_the_caret_is_found_from_anywhere_in_it() {
        let t = "let foo_bar = été(42);";
        assert_eq!([4, 7, 11, 14].map(|i| name_at(t, i)), ["foo_bar", "foo_bar", "foo_bar", "été"]);
        assert_eq!(name_at(t, t.find('4').unwrap()), "");
        assert_eq!(name_at("x", 1), "x");
    }

    #[test]
    fn a_name_declared_in_the_same_kind_of_file_comes_first() {
        let hits = [json!({ "path": "a.md" }), json!({ "path": "me.rs" }), json!({ "path": "b.rs" })];
        assert_eq!(best(&hits, "me.rs").unwrap()["path"], "b.rs");
        assert_eq!(best(&hits[..2], "me.rs").unwrap()["path"], "me.rs");
        assert_eq!(best(&hits[..1], "me.rs").unwrap()["path"], "a.md");
        assert!(best(&[], "me.rs").is_none());
    }
}
