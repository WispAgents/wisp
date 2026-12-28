//! Any file of the task's folder, in the panel: found by its name or its words, read, changed and saved. Saved only
//! over what was read, and never while the agent works there (the wisp refuses both).

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::panel::Tab;
use crate::review::n;
use crate::state::{App, Page};
use crate::ui::Card;

/// How an open file is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    /// a document, as it reads
    Read,
    Words,
    Diff,
}

/// A document reads as one until you ask for a line of it.
fn first_look(path: &str, line: usize) -> Shows {
    let ending = path.rsplit_once('.').map_or("", |x| x.1);
    if line == 0 && ["md", "markdown"].iter().any(|x| ending.eq_ignore_ascii_case(x)) { Shows::Read } else { Shows::Words }
}

/// A file open in the panel.
#[derive(Debug)]
pub struct Opened {
    pub path: String,
    pub shows: Shows,
    /// the document of the answer that opened it, as it was then
    pub said: Option<crate::doc::Doc>,
    pub text: TextEdit,
    /// what's on disk as far as this knows
    was: String,
    hash: String,
    pub busy: bool,
    /// why it can't be shown
    pub bad: String,
    /// the line to go to once it's read
    line: usize,
    /// you asked for it just now: it takes the keyboard once it's read
    keen: bool,
    /// its task may have written it since it was read
    stale: bool,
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

/// The editor of a half, by its key.
#[must_use]
pub fn editor_in(second: bool) -> &'static str {
    if second { "editor-2" } else { "editor" }
}

/// Something the finder has: a file, at a line and what's on it, or something else to open beside the task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    Thing(&'static str, &'static str),
    At(String, usize, String),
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
        self.panel.adding = false;
        self.open_finder(tx);
    }

    /// The + at the end of the tabs: what the task changed, what can stand beside it, and any file by its name.
    pub fn add_tab(&mut self, second: bool, tx: &mut Tx) {
        self.face(second);
        self.panel.adding = true;
        self.read_changes();
        self.open_finder(tx);
    }

    fn open_finder(&mut self, tx: &mut Tx) {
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

    /// The finder's list: with the + it has what else can be opened, under what the task changed.
    pub fn hits(&self) -> Vec<Hit> {
        let at = |x: (String, usize, String)| Hit::At(x.0, x.1, x.2);
        let q = self.pop_q.text.trim().to_lowercase();
        if !self.panel.adding {
            return self.found_files().into_iter().map(at).collect();
        }
        let own = self.task(self.draft_key()).is_some_and(crate::term::in_terminal);
        let things = [
            ("files", "Files", true),
            ("shell", "Shell", !own),
            ("preview", "Preview", crate::web::APPS),
            ("side", "Side discussion", true),
            ("notes", "Notes", true),
            ("uses", "Resources", true),
        ];
        let things = things.into_iter().filter(|x| x.2 && x.1.to_lowercase().contains(&q)).map(|x| Hit::Thing(x.0, x.1));
        if q.is_empty() {
            let files = self.panel.files.iter().flatten().filter(|f| f.d.status != 'D').take(6);
            return files.map(|f| Hit::At(f.d.path.clone(), 0, String::new())).chain(things).collect();
        }
        things.chain(self.found_files().into_iter().map(at)).collect()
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
                if self.panel.tab == Some(Tab::File) {
                    tx.focus(self.editor_now(), false);
                }
            }
            rune::Key::Down => self.move_hit(1),
            rune::Key::Up => self.move_hit(-1),
            rune::Key::Enter if self.lens.swap.is_none() => self.pick_hit(self.hit, tx),
            rune::Key::Enter => self.swap_all(),
            _ => return false,
        }
        true
    }

    fn move_hit(&mut self, by: isize) {
        let n = self.hits().len().cast_signed();
        if n > 0 {
            self.hit = (self.hit.cast_signed() + by).rem_euclid(n).cast_unsigned();
            self.reveal = Some(format!("hit-{}", self.hit));
        }
    }

    pub fn pick_hit(&mut self, i: usize, tx: &mut Tx) {
        let Some(hit) = self.hits().into_iter().nth(i) else { return };
        self.card = None;
        match hit {
            Hit::At(path, line, _) => self.edit_file(&path, line),
            Hit::Thing(what, _) => self.add_thing(what, tx),
        }
    }

    pub fn add_thing(&mut self, what: &str, tx: &mut Tx) {
        match what {
            "side" => self.new_side(tx),
            // a phone's first shell has no tab until it's open
            "shell" if self.narrow.get() && self.panel.tab != Some(Tab::Shell) => self.show(Some(Tab::Shell)),
            "shell" => {
                self.open_more(Tab::Shell);
                self.focus = Some(self.screen_key());
            }
            "preview" => self.open_more(Tab::Preview),
            "find" => self.find_file(tx),
            _ => self.show(crate::halves::of_kind(what)),
        }
    }

    /// Opens a file an answer names beside the conversation, `shows` when it's asked for a way of its own.
    pub fn open_named(&mut self, path: &str, line: usize, shows: Option<Shows>) {
        let path = self.named_whole(path);
        let shows = shows.unwrap_or_else(|| first_look(&path, line));
        if shows == Shows::Words {
            return self.edit_file(&path, line);
        }
        let Some(nth) = self.tab_of(&path) else { return };
        if self.opened(&path).is_none() {
            self.read_file(&path, 0, false);
        }
        self.show_as(&path, shows);
        self.show_nth(Tab::File, nth);
        self.keep();
    }

    /// A file's row in an answer, pressed.
    pub fn open_file_said(&mut self, path: &str, shows: Option<Shows>) {
        match self.in_folder(path) {
            Some(path) => self.open_named(&path, 0, shows),
            None => self.say("That file is outside this task's folder".to_owned()),
        }
    }

    /// Some agents name a file by its end alone: the one the task changed is meant.
    fn named_whole(&self, path: &str) -> String {
        let end = format!("/{path}");
        let mut all = self.panel.files.iter().flatten().map(|f| f.d.path.as_str());
        if all.clone().any(|p| p == path) {
            return path.to_owned();
        }
        all.find(|p| p.ends_with(&end)).unwrap_or(path).to_owned()
    }

    pub fn show_as(&mut self, path: &str, shows: Shows) {
        let Some(f) = self.opened_mut(path) else { return };
        f.shows = shows;
        self.read_held(path);
        self.relay();
    }

    pub(crate) fn said_in(&mut self, path: &str, doc: crate::doc::Doc) {
        if let Some(f) = self.opened_mut(path) {
            f.said = Some(doc);
        }
    }

    /// What a file can be shown as: only what there is of it.
    #[must_use]
    pub fn ways_of(&self, f: &Opened) -> Vec<Shows> {
        let d = self.panel.files.as_ref().map(|all| all.iter().find(|x| x.d.path == f.path));
        let diff = d.map_or(f.shows == Shows::Diff, |d| d.is_some());
        let gone = d.flatten().is_some_and(|d| d.d.status == 'D');
        let first = first_look(&f.path, 0);
        [Shows::Read, Shows::Words, Shows::Diff]
            .into_iter()
            .filter(|x| match x {
                Shows::Read => first == Shows::Read && (!gone || f.said.is_some()),
                Shows::Words => !gone,
                Shows::Diff => diff,
            })
            .collect()
    }

    /// How it's shown now: its changes may have gone since you asked for them.
    #[must_use]
    pub fn shown_as(&self, f: &Opened) -> Shows {
        let ways = self.ways_of(f);
        if ways.contains(&f.shows) { f.shows } else { ways.first().copied().unwrap_or(Shows::Words) }
    }

    /// Opens a file in a tab of its own to be changed, at a line if there's one to go to, or goes to the one it has.
    pub fn edit_file(&mut self, path: &str, line: usize) {
        let Some(nth) = self.tab_of(path) else { return };
        if let Some(f) = self.opened_mut(path) {
            f.shows = Shows::Words;
            let at = start_of(&f.text.text, line);
            f.text.set_caret(at);
            f.line = line;
            self.show_nth(Tab::File, nth);
            self.go_to_line(line);
        } else {
            self.read_file(path, line, true);
            if let Some(f) = self.opened_mut(path) {
                f.shows = Shows::Words;
            }
            self.show_nth(Tab::File, nth);
        }
        self.keep();
    }

    fn read_file(&mut self, path: &str, line: usize, keen: bool) {
        self.panel.by.push(Opened {
            path: path.to_owned(),
            shows: first_look(path, line),
            said: None,
            text: TextEdit::new(""),
            was: String::new(),
            hash: String::new(),
            busy: true,
            bad: String::new(),
            line,
            keen,
            stale: false,
            why: Vec::new(),
        });
        self.ask_file(path);
    }

    fn ask_file(&mut self, path: &str) {
        let (id, path) = (self.draft_key().to_owned(), path.to_owned());
        self.then(&id.clone(), "worktrees.source", json!({ "id": id, "path": path }), move |s, r| s.file_read(&path, r));
    }

    #[must_use]
    pub fn opened(&self, path: &str) -> Option<&Opened> {
        self.panel.file.iter().chain(&self.panel.by).find(|f| f.path == path)
    }

    fn opened_mut(&mut self, path: &str) -> Option<&mut Opened> {
        self.panel.file.iter_mut().chain(&mut self.panel.by).find(|f| f.path == path)
    }

    /// The file this half shows, once it's asked for.
    #[must_use]
    pub fn file_in(&self, second: bool) -> Option<&Opened> {
        let x = self.in_half(second).filter(|x| x.tab == Tab::File)?;
        self.opened(self.path_of(x.nth)?)
    }

    /// Typing in a half's file: you're in that half.
    pub fn typed_in(&mut self, second: bool) -> Option<&mut TextEdit> {
        let path = self.file_in(second)?.path.clone();
        self.opened_mut(&path).map(|f| &mut f.text)
    }

    /// The file you're in is the one the keys and the language's words are about; the others wait as they are.
    pub(crate) fn settle_files(&mut self) {
        let of = |s: &Self, x: crate::halves::Spot| (x.tab == Tab::File).then(|| s.path_of(x.nth).map(str::to_owned)).flatten();
        let seen: Vec<String> = self.shown_spots().filter_map(|x| of(self, x)).collect();
        for path in &seen {
            match self.opened_mut(path) {
                None => self.read_file(path, 0, false),
                Some(f) if f.stale && !f.busy && !f.changed() => {
                    f.stale = false;
                    f.busy = true;
                    self.ask_file(path);
                }
                Some(_) => {}
            }
        }
        if self.panel.file.as_ref().map(|f| &f.path) == seen.first() {
            return;
        }
        self.panel.by.extend(self.panel.file.take());
        self.lens.problems.clear();
        self.no_offers();
        let at = seen.first().and_then(|p| self.panel.by.iter().position(|f| f.path == *p));
        self.panel.file = at.map(|i| self.panel.by.remove(i));
        if self.panel.file.as_ref().is_some_and(|f| !f.busy && f.bad.is_empty()) {
            self.file_typed();
        }
    }

    /// The task wrote files since: those you haven't changed are read again, the ones on the screen at once.
    pub(crate) fn files_moved(&mut self) {
        for f in self.panel.file.iter_mut().chain(&mut self.panel.by) {
            f.stale = true;
        }
        self.settle_files();
    }

    /// The window's own Close, with the caret in a file: that file's tab goes, not the window.
    pub(crate) fn shut_tab(&mut self, at: Option<&str>) -> bool {
        if at != Some(self.editor_now()) || self.panel.tab != Some(Tab::File) {
            return false;
        }
        self.close_more(Tab::File, self.panel.nth);
        if self.panel.tab == Some(Tab::File) && self.sheet.is_none() {
            self.focus = Some(self.editor_now());
        }
        true
    }

    pub(crate) fn shut_file(&mut self, path: &str) {
        self.panel.file.take_if(|f| f.path == path);
        self.panel.by.retain(|f| f.path != path);
    }

    /// The files with changes that aren't saved, taken along as you leave their task.
    pub(crate) fn unsaved(&mut self) -> Vec<Opened> {
        let all = self.panel.file.take().into_iter().chain(std::mem::take(&mut self.panel.by));
        all.filter(Opened::changed).collect()
    }

    pub fn file_read(&mut self, path: &str, r: Result<Value, String>) {
        let Some(f) = self.opened_mut(path).filter(|f| f.busy) else { return };
        f.busy = false;
        let v = match r {
            Ok(v) => v,
            Err(e) => {
                f.bad = e;
                return;
            }
        };
        f.bad.clear();
        // typed in while it was read again: what you wrote stays, and saving says it changed under you
        if f.changed() || !f.hash.is_empty() && f.hash == s(&v, "hash") {
            return;
        }
        let line = if f.hash.is_empty() { f.line } else { f.lines().0 };
        s(&v, "text").clone_into(&mut f.was);
        s(&v, "hash").clone_into(&mut f.hash);
        f.text = TextEdit::new(&f.was).with_return_inserts_newline(true);
        f.text.set_caret(start_of(&f.was, line));
        f.why.clear();
        let keen = std::mem::take(&mut f.keen);
        if self.panel.file.as_ref().is_some_and(|f| f.path == path) {
            self.file_typed();
            if keen {
                self.focus = Some(self.editor_now());
                if line > 0 {
                    self.go_to_line(line);
                }
            }
        }
        let (id, me) = (self.draft_key().to_owned(), path.to_owned());
        self.then(&id, "history.blame", json!({ "target": me, "repo": s(&v, "root"), "byLine": true }), move |a, r| {
            let Some(f) = a.opened_mut(&me) else { return };
            f.why.clear();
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
        let list = if self.split().is_some_and(|x| x.second) { "file-in-2" } else { "file-in" };
        self.glide = Some((list, (line.saturating_sub(6) as f32) * 20.0));
        self.focus = Some(self.editor_now());
    }

    /// The editor of the half you're in, for the keyboard.
    #[must_use]
    pub fn editor_now(&self) -> &'static str {
        editor_in(self.split().is_some_and(|x| x.second))
    }

    /// They changed on disk: read again, the caret on its line.
    pub fn read_file_again(&mut self) {
        self.files_moved();
    }

    /// A file that goes away has changes: they're saved, or left on purpose, before what comes next.
    pub(crate) fn save_first(&mut self, path: &str, next: impl Fn(&mut Self) + Send + Sync + 'static) {
        let next = std::sync::Arc::new(next);
        let (then, of, save) = (next.clone(), path.to_owned(), path.to_owned());
        let name = path.rsplit('/').next().unwrap_or(path);
        let ask = crate::desk::Sheet::new("Save what you changed?", "Save", move |s, _| {
            let next = next.clone();
            s.save_then(&save, move |s| next(s));
        });
        self.sheet = Some(ask.note(format!("{name} has changes that aren't saved.")).also("Leave it unsaved", move |s| {
            s.sheet = None;
            s.shut_file(&of);
            then(s);
        }));
        self.focus = Some("sheet-go");
    }

    pub fn save_file(&mut self) {
        let Some(path) = self.panel.file.as_ref().map(|f| f.path.clone()) else { return };
        self.save_then(&path, |_| {});
    }

    /// What comes next waits for the save, and doesn't happen when it's refused.
    fn save_then(&mut self, path: &str, next: impl Fn(&mut Self) + Send + 'static) {
        let id = self.draft_key().to_owned();
        let Some(f) = self.opened_mut(path).filter(|f| f.changed() && !f.busy && f.bad.is_empty()) else { return };
        f.busy = true;
        let (path, text) = (f.path.clone(), f.text.text.clone());
        let args = json!({ "id": id, "path": path, "text": text, "hash": f.hash });
        self.then(&id.clone(), "worktrees.save", args, move |s, r| {
            // another task may have the same file open by now
            let here = s.draft_key() == id;
            let Some(f) = s.opened_mut(&path).filter(|_| here) else {
                if r.is_ok() {
                    s.files_again_of(&id);
                }
                return;
            };
            f.busy = false;
            match r {
                Ok(v) => {
                    f.was = text;
                    wisp_view::model::s(&v, "hash").clone_into(&mut f.hash);
                    s.files_again_of(&id);
                    next(s);
                }
                Err(e) => s.say(e),
            }
        });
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
