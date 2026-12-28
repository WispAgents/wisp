//! The panel beside a task. Its first page is Review (ADR-0225): the pull request, what stands between it and its
//! merge, and the files with what was said about their lines. Closed until asked for; read when it opens, and again when
//! the task's files or its pull requests move.

use std::collections::{BTreeMap, BTreeSet};

use rune::TextEdit;
use serde_json::{Value, json};
use wisp_git_api::{FileDiff, Row};
use wisp_view::model::s;

use crate::link::For;
use crate::review::{self, Comment, Facts, Step, Tone, Work, list, n, yes};
use crate::state::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Review,
    Preview,
    Shell,
    /// a side discussion
    Side,
    /// what it keeps in mind, and how long the conversation has got
    Notes,
    /// what it takes of its context and its computer
    Uses,
    /// what its agent shows while it works
    Watch,
    /// an app of My Stuff pinned beside every task
    App,
    /// a plugin's, which `app` names
    Piece,
    /// a file of the task's folder
    File,
    /// that folder, to walk through
    Files,
}

/// Rows the first read brings: past them a file comes without its rows, read when it's opened.
pub const ROWS: u32 = 2_000;

/// A run of changed lines: one thing to stage or put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// its rows in the file's own list
    pub from: usize,
    pub to: usize,
    pub key: String,
    /// where its change is
    pub line: u32,
    pub staged: bool,
    pub unstaged: bool,
}

#[derive(Debug, Clone)]
pub struct File {
    pub d: FileDiff,
    pub hunks: Vec<Hunk>,
    /// the edits wisp saw, not git's: nothing to stage or put back
    pub seen: bool,
}

/// One row of the page as it's drawn; a list of any length only draws what's on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// the pull request and what's left
    Top,
    /// how many files, and what can be done to all of them
    Files,
    Head(usize),
    Hunk(usize, usize),
    Row(usize, usize),
    /// a line that went and the one that came, side by side; one that stayed is both
    Pair(usize, Option<usize>, Option<usize>),
    /// a line that came with only its spaces changed, when those don't count
    Same(usize, usize),
    /// lines left out
    Rest(usize, usize),
    /// something said on a line, by its place in `said`
    Note(usize),
    /// a comment of yours, by its place among those waiting
    Mine(usize),
    Write,
    Say(usize),
    Gap,
}

/// What a reviewer said on a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub file: String,
    pub line: i64,
    /// who, and what they said; nobody when `by` says it
    pub words: Vec<(String, String)>,
    pub by: String,
    /// the finding itself, which can be fixed or dismissed
    pub finding: Value,
}

#[derive(Debug)]
pub struct Writing {
    pub file: String,
    /// it's on a line that went, by its old number
    pub line: (bool, i64),
    pub quote: String,
    pub text: TextEdit,
}

/// How changes are laid out, the same for every task.
#[derive(Debug, Clone, Copy, Default)]
pub struct Columns {
    /// what went and what came side by side
    pub sided: bool,
    /// a line whose spaces alone changed counts as the same
    pub quiet: bool,
}

#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)] // separate facts about the panel, never a state together
pub struct Panel {
    pub tab: Option<Tab>,
    /// which shell or preview, after the task's first (ADR-0241)
    pub nth: u32,
    /// the Side tab has a new discussion to write, not one you had
    pub fresh: bool,
    /// what you just asked beside the task, until its discussion is there
    pub asked: Option<String>,
    /// Activity, in the conversation's own page: a switch of its own, whatever the panel does
    pub activity: bool,
    /// how wide you dragged it
    pub list: Option<f32>,
    /// the pinned app its tab shows
    pub app: String,
    /// the plugin whose tab it shows
    pub piece: String,
    /// its width once dragged
    pub w: Option<f32>,
    /// it takes the page
    pub wide: bool,
    /// it has the room for halves side by side, whichever task is there: going to another one moves nothing
    pub both: bool,
    pub look: Columns,
    pub files: Option<Vec<File>>,
    /// why there are none: the folder is gone, or the wisp said no
    pub none: String,
    /// the files that show their lines
    pub open: BTreeSet<String>,
    pub at: Vec<At>,
    /// the rows of the files whose own tab shows their changes
    pub own: BTreeMap<String, Vec<At>>,
    pub said: Vec<Said>,
    /// the files you've read, as they were then
    pub viewed: BTreeMap<String, u64>,
    /// files with secrets, shown as they are
    pub bare: BTreeSet<String>,
    pub writing: Option<Writing>,
    /// the pull requests in full, once GitHub answers; until then the task's row says what it knows
    pub prs: Option<Vec<Value>>,
    pub pr: usize,
    /// the lines that show more
    pub more: BTreeSet<String>,
    /// what's being asked now, by the line's id
    pub asking: String,
    /// a commit message being written
    pub commit: Option<TextEdit>,
    /// what each was like when last read: different means read again
    pub seen: Value,
    seen_prs: Value,
    noted: Value,
    busy: bool,
    seen_page: Value,
    /// the file you're in
    pub file: Option<crate::files::Opened>,
    /// the others that are open
    pub by: Vec<crate::files::Opened>,
    seen_open: Value,
    pub tree: crate::tree::Tree,
    /// the finder came from the +
    pub adding: bool,
    /// the tab in hand, and where it would go
    pub held: Option<crate::halves::Spot>,
    pub over: Option<crate::halves::Land>,
    /// the pull request whose files are on the page, when they aren't the folder's
    pub of: String,
    /// the file an answer pointed at: it opens, first in the list, once the files are read
    pub want: String,
}

fn hunks(d: &FileDiff) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    let mut from = None;
    let mut end = |from: usize, to: usize| {
        let rows = &d.rows[from..to];
        let at = rows.iter().find(|r| r.op != ' ').or_else(|| rows.first());
        let st = d.hunk_stage.as_ref().and_then(|h| h.get(out.len()).copied());
        out.push(Hunk {
            from,
            to,
            key: wisp_git_core::hunks::hunk_key(rows),
            line: at.and_then(|r| if r.op == '-' { r.a } else { r.b }).filter(|n| !unnumbered(i64::from(*n))).unwrap_or(1),
            staged: st.map_or(d.staged == Some(true), |h| h.staged),
            unstaged: st.map_or(d.unstaged == Some(true), |h| h.unstaged),
        });
    };
    for (i, r) in d.rows.iter().enumerate() {
        if r.op == '…' {
            if let Some(f) = from.take() {
                end(f, i);
            }
        } else if from.is_none() {
            from = Some(i);
        }
    }
    if let Some(f) = from {
        end(f, d.rows.len());
    }
    out
}

impl File {
    #[must_use]
    pub fn new(d: FileDiff) -> Self {
        Self { hunks: hunks(&d), d, seen: false }
    }

    /// Different once its changes are: a file you read stays read until then.
    #[must_use]
    pub fn mark(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (self.d.add, self.d.del, self.d.held).hash(&mut h);
        self.hunks.iter().for_each(|x| x.key.hash(&mut h));
        h.finish()
    }

    /// Changes git hasn't committed.
    #[must_use]
    pub fn dirty(&self) -> bool {
        self.d.staged == Some(true) || self.d.unstaged == Some(true)
    }

    /// Why there's nothing to show under it.
    /// One to look at, before and now.
    #[must_use]
    pub fn is_pic(&self) -> bool {
        let ext = self.d.path.rsplit('.').next().unwrap_or_default().to_lowercase();
        self.d.binary && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp")
    }

    #[must_use]
    pub fn why(&self) -> String {
        if self.d.binary {
            "Not text".to_owned()
        } else if self.d.held {
            "Reading it".to_owned()
        } else if self.d.more > 0 {
            format!("{} more lines, too many to show here", self.d.more)
        } else if self.d.rows.is_empty() {
            "Nothing in it changed, only its name or its rights".to_owned()
        } else {
            String::new()
        }
    }
}

/// From here on a line's number is ours, not the file's: edits seen as they were made don't say where they are.
pub const UNNUMBERED: u32 = 1 << 30;

#[must_use]
pub fn unnumbered(line: i64) -> bool {
    line >= i64::from(UNNUMBERED)
}

/// The line a row is, as comments name it: old lines by their old number.
fn line_of(r: &Row) -> Option<(bool, i64)> {
    match r.op {
        '-' => r.a.map(|n| (true, i64::from(n))),
        '…' => None,
        _ => r.b.map(|n| (false, i64::from(n))),
    }
}

impl Panel {
    /// Which app, or which plugin, a tab of this kind shows.
    #[must_use]
    pub fn whose(&self, tab: Tab) -> String {
        match tab {
            Tab::App => self.app.clone(),
            Tab::Piece => self.piece.clone(),
            _ => String::new(),
        }
    }

    /// The same tab at the same width, with nothing read yet.
    #[must_use]
    pub fn next(&self) -> Self {
        Self {
            app: self.app.clone(),
            piece: self.piece.clone(),
            tab: self.tab,
            activity: self.activity,
            list: self.list,
            w: self.w,
            wide: self.wide,
            both: self.both,
            look: self.look,
            ..Self::default()
        }
    }

    /// What was read of a task's changes, and what you were doing there, in the panel as it stands now.
    #[must_use]
    pub fn with(&self, was: Self) -> Self {
        Self {
            files: was.files,
            none: was.none,
            open: was.open,
            at: was.at,
            own: was.own,
            said: was.said,
            viewed: was.viewed,
            bare: was.bare,
            writing: was.writing,
            prs: was.prs,
            pr: was.pr,
            more: was.more,
            asking: was.asking,
            commit: was.commit,
            seen: was.seen,
            seen_prs: was.seen_prs,
            noted: was.noted,
            busy: was.busy,
            of: was.of,
            want: was.want,
            ..self.next()
        }
    }

    /// Its page is asked about again, whatever its row said.
    pub(crate) fn page_again(&mut self) {
        self.seen_page = Value::Null;
    }

    /// Which files show their lines from the start: a few whole, or the first of many.
    fn first_open(&mut self) {
        let files = self.files.iter().flatten();
        let fits = |f: &&File| (!f.d.binary || f.is_pic()) && !f.d.held && !f.d.generated && f.d.rows.len() <= 300;
        let noted: BTreeSet<&str> = self.said.iter().map(|x| x.file.as_str()).collect();
        let all: Vec<&File> = files.collect();
        let some = if all.len() <= 3 { 3 } else { 1 };
        let mut open: BTreeSet<String> = all.iter().copied().filter(fits).take(some).map(|f| f.d.path.clone()).collect();
        open.extend(all.iter().filter(|f| noted.contains(f.d.path.as_str())).map(|f| f.d.path.clone()));
        self.open = open;
    }

    /// The page's rows again, after files came, one was folded or something was said.
    fn lay(&mut self, mine: &[Comment]) {
        let mut at = vec![At::Top];
        if self.files.as_ref().is_some_and(|f| !f.is_empty()) {
            at.push(At::Files);
        }
        for (i, f) in self.files.iter().flatten().enumerate() {
            at.push(At::Head(i));
            if self.open.contains(&f.d.path) {
                self.lay_file(i, f, mine, &mut at);
                at.push(At::Gap);
            }
        }
        self.at = at;
        let as_diff = |p: &str| self.file.iter().chain(&self.by).any(|x| x.path == p && x.shows == crate::files::Shows::Diff);
        let mut own = BTreeMap::new();
        for (i, f) in self.files.iter().flatten().enumerate().filter(|(_, f)| as_diff(&f.d.path)) {
            let mut at = Vec::new();
            self.lay_file(i, f, mine, &mut at);
            own.insert(f.d.path.clone(), at);
        }
        self.own = own;
    }

    /// The rows of one file's changes.
    fn lay_file(&self, i: usize, f: &File, mine: &[Comment], at: &mut Vec<At>) {
        let here = |l: Option<(bool, i64)>, at: &mut Vec<At>| {
            let same = |file: &str| file == f.d.path;
            let on = |x: (bool, i64)| Some(x) == l;
            at.extend(self.said.iter().enumerate().filter(|(_, x)| same(&x.file) && on((false, x.line))).map(|(k, _)| At::Note(k)));
            at.extend(mine.iter().enumerate().filter(|(_, x)| same(&x.on) && x.line.is_some_and(on)).map(|(k, _)| At::Mine(k)));
            if self.writing.as_ref().is_some_and(|w| same(&w.file) && on(w.line)) {
                at.push(At::Write);
            }
        };
        // what's said on a line this diff doesn't show stands over it
        let shown: BTreeSet<(bool, i64)> = f.d.rows.iter().filter_map(line_of).collect();
        for (k, x) in self.said.iter().enumerate() {
            if x.file == f.d.path && !shown.contains(&(false, x.line)) {
                at.push(At::Note(k));
            }
        }
        let mut h = 0;
        // the end of a change already laid out whole
        let mut past = 0;
        for (r, row) in f.d.rows.iter().enumerate() {
            if r < past {
                continue;
            }
            if row.op == '…' {
                // before a run it's the run's own row that says how many lines are left out
                if f.hunks.get(h).is_none_or(|x| x.from != r + 1) {
                    at.push(At::Rest(i, r));
                }
                continue;
            }
            if f.hunks.get(h).is_some_and(|x| x.from == r) {
                if r > 0 || f.hunks.len() > 1 {
                    at.push(At::Hunk(i, h));
                }
                h += 1;
            }
            if !self.look.sided && (!self.look.quiet || row.op == ' ') {
                at.push(At::Row(i, r));
                here(line_of(row), at);
                continue;
            }
            if row.op == ' ' {
                at.push(At::Pair(i, Some(r), Some(r)));
                here(line_of(row), at);
                continue;
            }
            past = (r..f.d.rows.len()).find(|x| !matches!(f.d.rows[*x].op, '-' | '+')).unwrap_or(f.d.rows.len());
            for (x, y) in self.change(i, f, r..past) {
                at.push(x);
                for l in y.into_iter().flatten() {
                    here(line_of(&f.d.rows[l]), at);
                }
            }
        }
        if !f.why().is_empty() || f.d.masked || self.bare.contains(&f.d.path) {
            at.push(At::Say(i));
        }
    }

    /// One change as it's drawn, each row with the lines it shows.
    fn change(&self, i: usize, f: &File, of: std::ops::Range<usize>) -> Vec<(At, [Option<usize>; 2])> {
        let (went, came): (Vec<usize>, Vec<usize>) = of.partition(|r| f.d.rows[*r].op == '-');
        let all = crate::pairs::pairs(&f.d.rows, &went, &came, self.look.quiet);
        if self.look.sided {
            return all.into_iter().map(|(a, b, _)| (At::Pair(i, a, b), [a, b])).collect();
        }
        let mut out = Vec::new();
        for part in all.chunk_by(|x, y| x.2 == y.2) {
            if part[0].2 {
                out.extend(part.iter().filter_map(|x| x.1).map(|r| (At::Same(i, r), [Some(r), None])));
                continue;
            }
            let one = |r: usize| (At::Row(i, r), [Some(r), None]);
            out.extend(part.iter().filter_map(|x| x.0).map(one));
            out.extend(part.iter().filter_map(|x| x.1).map(one));
        }
        out
    }

    fn files_came(&mut self, files: Vec<File>) {
        let first = self.files.is_none();
        self.none.clear();
        self.files = Some(files);
        if first {
            self.first_open();
        }
    }

    fn file_came(&mut self, v: &Value) {
        let Some(one) = diffs(v).into_iter().next() else { return };
        if let Some(f) = self.files.iter_mut().flatten().find(|f| f.d.path == one.d.path) {
            *f = File { d: FileDiff { held: false, ..one.d }, ..one };
        }
    }

    #[must_use]
    pub fn read(&self, f: &File) -> bool {
        self.viewed.get(&f.d.path) == Some(&f.mark())
    }
}

/// The files of a `git.changes` answer.
pub fn diffs(v: &Value) -> Vec<File> {
    let one = |x: &Value| serde_json::from_value::<FileDiff>(x.clone()).ok().map(File::new);
    v.pointer("/body/files").and_then(Value::as_array).into_iter().flatten().filter_map(one).collect()
}

static NONE_GONE: BTreeSet<String> = BTreeSet::new();
static NOTHING: Value = Value::Null;

/// A task as its Review reads it: the one you're in with the panel's own, or one whose Review stands among the tasks
/// (ADR-0289).
pub struct Seen<'a> {
    app: &'a App,
    pub id: &'a str,
    pub panel: &'a Panel,
}

impl std::ops::Deref for Seen<'_> {
    type Target = App;

    fn deref(&self) -> &App {
        self.app
    }
}

impl<'a> Seen<'a> {
    /// The open task's own worktree, and the ref its work left from. A task that works in the project's folder has none:
    /// what git says there is everybody's.
    #[must_use]
    pub fn work(&self) -> Option<(String, String)> {
        let session = self.app.open_of(self.id)?.session();
        let tree = session.pointer("/ext/wisp.worktrees")?;
        let path = Some(s(tree, "path")).filter(|x| !x.is_empty())?;
        let base = if s(tree, "baseRef").is_empty() { "HEAD" } else { s(tree, "baseRef") };
        Some((path.to_owned(), base.to_owned()))
    }

    /// The pull request on the page: as GitHub has it, else as the task's row does.
    #[must_use]
    pub fn pull(&self) -> Option<&'a Value> {
        let row = self.app.task(self.id).and_then(|t| t.get("pr")).filter(|p| n(p, "number") > 0);
        self.panel.prs.as_ref().and_then(|p| p.get(self.panel.pr).or_else(|| p.first())).or(row)
    }

    /// Who reviewed it, by name.
    #[must_use]
    pub fn reviewer(&self) -> String {
        let id = self.app.task(self.id).and_then(|t| t.pointer("/review/by/agent")).and_then(Value::as_str).unwrap_or_default();
        if id.is_empty() { "Another agent".to_owned() } else { self.app.named(id, "").0 }
    }

    #[must_use]
    pub fn facts(&self, by: &'a str) -> Facts<'a> {
        let tests = self.app.turns_of(self.id).iter().rev().flat_map(|t| t.blocks.iter().rev()).find(|b| s(b, "type") == "tests");
        Facts {
            task: self.app.task(self.id).unwrap_or(&NOTHING),
            pr: self.pull(),
            by,
            gone: self.app.gone.get(self.id).unwrap_or(&NONE_GONE),
            tests: tests.map(|b| (n(b, "passed"), n(b, "failed"))),
        }
    }

    /// The task's work as the page's foot weighs it.
    #[must_use]
    pub fn standing(&self) -> Work {
        let t = self.app.task(self.id).unwrap_or(&NOTHING);
        let ship = t.get("toShip").unwrap_or(&NOTHING);
        let busy = s(t, "state") == "running";
        // a settled one is brought back first
        let own = self.work().is_some() && self.panel.none.is_empty() && s(t, "state") != "done";
        let read = self.panel.files.as_ref().filter(|f| own && self.panel.of.is_empty() && f.iter().all(|x| !x.seen));
        Work {
            own,
            dirty: read.map_or_else(|| n(ship, "dirty"), |f| i64::try_from(f.iter().filter(|x| x.dirty()).count()).unwrap_or(0)),
            ahead: n(ship, "ahead"),
            unpushed: n(ship, "unpushed"),
            busy,
            asks: !busy && s(t, "agent") != "wisp",
            single: self.panel.prs.as_ref().is_none_or(|p| p.len() < 2),
        }
    }
}

impl App {
    #[must_use]
    pub fn seen<'a>(&'a self, id: &'a str) -> Seen<'a> {
        let out = self.tiles.outs.get(id).filter(|_| id != self.draft_key());
        Seen { app: self, id, panel: out.unwrap_or(&self.panel) }
    }

    pub fn work(&self) -> Option<(String, String)> {
        self.seen(self.draft_key()).work()
    }

    pub fn pull(&self) -> Option<&Value> {
        self.seen(self.draft_key()).pull()
    }

    pub fn reviewer(&self) -> String {
        self.seen(self.draft_key()).reviewer()
    }

    pub fn facts<'a>(&'a self, by: &'a str) -> Facts<'a> {
        self.seen(self.draft_key()).facts(by)
    }

    /// Shows this beside the task, the first of its kind, or puts the panel away.
    pub fn show(&mut self, tab: Option<Tab>) {
        self.show_it(tab, 0);
    }

    pub fn show_nth(&mut self, tab: Tab, nth: u32) {
        self.show_it(Some(tab), nth);
    }

    fn show_it(&mut self, tab: Option<Tab>, nth: u32) {
        if let Some(out) = tab.and_then(|t| self.out(t, nth)) {
            self.go_tile(&out);
            self.keep();
            return;
        }
        if self.preview.pointing && (tab != Some(Tab::Preview) || nth != self.preview.nth) {
            self.nav.before = None;
            self.end_design();
        }
        // what a swipe brings back
        if matches!(self.panel.tab, Some(Tab::Review | Tab::Shell | Tab::Notes)) {
            self.slide.tab = self.panel.tab;
        }
        match tab {
            Some(tab) => {
                let app = self.panel.whose(tab);
                self.turn_halves(&crate::halves::Spot { tab, nth, app });
                self.ask_for(tab);
            }
            None => self.note_layout(),
        }
        let moved = (self.panel.tab, self.panel.nth) != (tab, nth);
        (self.panel.tab, self.panel.nth) = (tab, nth);
        if moved {
            self.keep();
        }
        self.settle_panel();
        if tab == Some(Tab::Preview) && nth == 0 {
            let id = self.draft_key().to_owned();
            self.page_answered(&id);
        }
        // on a phone it covers the task: a page running in an answer would go on drawing with nobody to see it
        if tab.is_some() && self.narrow.get() {
            self.covers.end();
            self.end_mini();
        }
        // what you type next is for the terminal you opened
        if tab == Some(Tab::Shell) {
            self.focus = Some(self.screen_key());
        }
        if tab.is_none() {
            self.panel.wide = false;
        }
        self.panel.seen = Value::Null;
        self.panel.seen_page = Value::Null;
        self.panel.seen_prs = Value::Null;
        if tab == Some(Tab::Preview) {
            self.take_page(nth);
        }
        self.read_panel();
    }

    /// The button in the header, and `]`: open where there's something to see, or put it away.
    pub fn toggle_panel(&mut self) {
        match self.last_spot().filter(|_| self.panel.tab.is_none()) {
            Some(at) => {
                self.show_nth(at.tab, at.nth);
                self.take_layout();
            }
            None if self.panel.tab.is_some() => self.show(None),
            None => {
                let first = [Tab::Review, Tab::Preview, Tab::Shell].into_iter().find(|t| self.out(*t, 0).is_none());
                self.show(Some(first.unwrap_or(Tab::Notes)));
            }
        }
    }

    /// Asks again when what it shows has moved since; called after every batch of news.
    pub fn read_panel(&mut self) {
        self.shell_here();
        if self.split().is_some() {
            self.tidy_panel();
        }
        self.beside_piece();
        for x in self.shown_spots().collect::<Vec<_>>() {
            let free = x.tab != Tab::Preview || self.page_task().is_none_or(|id| self.page_free(id, x.nth));
            if free && self.out(x.tab, x.nth).is_none() {
                self.read_tab(x.tab, x.nth);
            }
        }
        self.read_outs();
    }

    /// What the task changed in its folder.
    pub(crate) fn read_changes(&mut self) {
        let id = self.draft_key().to_owned();
        let Some(t) = self.task(&id) else { return };
        let get = |k: &str| t.get(k).cloned().unwrap_or(Value::Null);
        let files = json!(["c", get("changed"), get("state"), get("turnCount"), get("toShip"), self.panel.pr]);
        if self.panel.seen != files && !self.panel.busy {
            self.read_files(&id, files);
        }
    }

    pub(crate) fn read_tab(&mut self, tab: Tab, nth: u32) {
        let id = self.draft_key().to_owned();
        let Some(t) = self.task(&id) else { return };
        let get = |k: &str| t.get(k).cloned().unwrap_or(Value::Null);
        match tab {
            // its page and its app are asked about each time the row says something new, never waited for
            Tab::Preview => {
                let now = json!(["v", crate::preview::row_of(t)]);
                if self.panel.seen_page != now || self.preview.task != id || self.preview.nth != nth {
                    self.panel.seen_page = now;
                    self.read_preview(&id, nth);
                }
            }
            Tab::Shell | Tab::Side | Tab::Notes | Tab::Uses | Tab::Watch | Tab::App | Tab::Piece => {}
            Tab::File => {
                let now = json!([id, get("changed"), get("state"), get("turnCount")]);
                if self.panel.seen_open != now {
                    let first = self.panel.seen_open.is_null();
                    self.panel.seen_open = now;
                    if !first {
                        self.files_moved();
                    }
                }
                self.read_changes();
            }
            Tab::Files => {
                let now = json!([id, get("changed"), get("state"), get("turnCount")]);
                self.read_tree(&id, &now);
                self.read_changes();
            }
            Tab::Review => {
                let prs = json!(["p", get("pr"), get("prs")]);
                let noted = json!([get("review"), get("risk")]);
                let any = ship_items(t).iter().any(|i| i.number > 0);
                if self.panel.seen_prs != prs {
                    self.panel.seen_prs = prs;
                    if any {
                        self.on(&id).cmd("ship.details", json!({ "session": id }), For::Prs(id.clone()));
                    }
                }
                self.read_changes();
                if self.panel.noted != noted {
                    self.panel.noted = noted;
                    self.relay();
                }
            }
        }
    }

    fn read_files(&mut self, id: &str, now: Value) {
        // another of its pull requests: its files are GitHub's, the folder's are its first one's
        let of = if self.panel.pr > 0 { self.pull().map_or_default(|p| s(p, "url").to_owned()) } else { String::new() };
        if of != self.panel.of {
            self.panel.files = None;
            of.clone_into(&mut self.panel.of);
        }
        if !of.is_empty() {
            self.on(id).cmd("ship.pr_diff", json!({ "session": id, "url": of }), For::Files(id.to_owned()));
        } else if let Some((path, base)) = self.work() {
            let bare: Vec<&String> = self.panel.bare.iter().collect();
            let args = json!({ "path": path, "base": base, "rowsMax": ROWS, "inline": true, "reveal": bare });
            self.on(id).cmd("git.changes", args, For::Files(id.to_owned()));
        } else if self.open.as_ref().is_some_and(|o| !o.session().is_null()) {
            let files = self.seen_files();
            self.panel.seen = now;
            self.panel.files_came(files);
            self.want_file();
            return self.relay();
        } else {
            return;
        }
        self.panel.busy = true;
        self.panel.seen = now;
    }

    /// Without a worktree of its own: the edits wisp saw its agent make, file by file.
    fn seen_files(&self) -> Vec<File> {
        let mut out: Vec<File> = Vec::new();
        let cwd = self.task(self.draft_key()).map_or("", |t| s(t, "cwd"));
        for e in self.turns.iter().flat_map(crate::state::Turn::edited) {
            let path = e.file.strip_prefix(cwd).filter(|_| !cwd.is_empty()).map_or(e.file.as_str(), |p| p.trim_start_matches('/'));
            let status = match e.change {
                "added" => 'A',
                "deleted" => 'D',
                _ => 'M',
            };
            let i = out.iter().position(|f| f.d.path == path).unwrap_or_else(|| {
                out.push(File { seen: true, ..File::new(FileDiff::new(path, status)) });
                out.len() - 1
            });
            let d = &mut out[i].d;
            if !d.rows.is_empty() && !e.rows.is_empty() {
                d.rows.push(Row::gap(0));
            }
            d.rows.extend(e.rows.iter().map(|(op, t)| Row { op: *op, text: Some(t.clone()), a: None, b: None, count: None }));
            d.add += u32::try_from(e.count('+')).unwrap_or(0);
            d.del += u32::try_from(e.count('-')).unwrap_or(0);
        }
        for f in &mut out {
            f.hunks = hunks(&f.d);
            // which line of the file each is isn't known: a number of its own holds what's said on it
            for (r, n) in f.d.rows.iter_mut().filter(|r| r.text.is_some()).zip(UNNUMBERED..) {
                (r.a, r.b) = (Some(n), Some(n));
            }
        }
        out
    }

    /// What was said on its lines, worked out again, and the page's rows with it.
    pub fn relay(&mut self) {
        self.lay_tree();
        let by = self.reviewer();
        let f = self.facts(&by);
        let own = self.panel.of.is_empty();
        let mut said: Vec<Said> = Vec::new();
        for x in f.findings().into_iter().filter(|x| own && !s(x, "file").is_empty()) {
            let whose = if yes(x, "unasked") { format!("{by}, not asked for") } else { by.clone() };
            said.push(Said {
                file: s(x, "file").to_owned(),
                line: n(x, "line"),
                words: vec![(String::new(), s(x, "text").to_owned())],
                by: whose,
                finding: x.clone(),
            });
        }
        for t in f.pr.map_or_default(|p| review::talk(p).live) {
            said.push(Said {
                file: s(t, "path").to_owned(),
                line: n(t, "line"),
                words: list(t, "notes").map(|x| (s(x, "author").to_owned(), review::gist(s(x, "body")))).collect(),
                by: String::new(),
                finding: Value::Null,
            });
        }
        if said != self.panel.said {
            // a file somebody said something on opens the first time they do
            for x in &said {
                if !self.panel.said.iter().any(|o| o.file == x.file) {
                    self.panel.open.insert(x.file.clone());
                }
            }
            self.panel.said = said;
        }
        let none = Vec::new();
        let mine = self.comments.get(self.draft_key()).unwrap_or(&none).clone();
        self.panel.lay(&mine);
    }

    pub fn panel_came(&mut self, why: For, r: Result<Value, String>) {
        let now = self.draft_key().to_owned();
        if let For::Files(id) | For::File(id) | For::Prs(id) = &why
            && *id != now
        {
            let id = id.clone();
            return self.in_out(&id, move |s| s.panel_came(why, r));
        }
        match why {
            For::Files(id) => {
                self.panel.busy = false;
                match r {
                    // a pull request's own diff comes as git writes it
                    Ok(Value::String(t)) => {
                        let files = wisp_git_core::diff::parse_diff(&t).into_iter().map(|d| File { seen: true, ..File::new(d) });
                        self.panel.files_came(files.collect());
                        self.want_file();
                    }
                    Ok(v) if v.is_null() => {
                        let files = self.seen_files();
                        self.panel.files_came(files);
                    }
                    Ok(v) => {
                        self.panel.files_came(diffs(&v));
                        self.want_file();
                        let as_diff = self.panel.file.iter().chain(&self.panel.by).filter(|f| f.shows == crate::files::Shows::Diff);
                        as_diff.for_each(|f| self.read_held(&f.path));
                        self.pics_again();
                    }
                    // the folder went once the work was in: GitHub still has what it changed
                    Err(e) => {
                        if let Some(url) = self.pull().map(|p| s(p, "url").to_owned()).filter(|u| *u != self.panel.of && !u.is_empty()) {
                            url.clone_into(&mut self.panel.of);
                            self.on(&id).cmd("ship.pr_diff", json!({ "session": id, "url": url }), For::Files(id.clone()));
                            self.panel.busy = true;
                        } else {
                            let files = self.seen_files();
                            self.panel.none = if e.contains("no such folder") {
                                "Its folder was cleaned up. Each answer still shows what it changed.".to_owned()
                            } else {
                                e
                            };
                            self.panel.files = Some(files);
                        }
                    }
                }
                self.relay();
            }
            For::File(_) => {
                if let Ok(v) = r {
                    self.panel.file_came(&v);
                    self.relay();
                }
            }
            For::Prs(_) => {
                // GitHub out of reach: what the row knows stays on the page
                if let Ok(v) = r {
                    self.panel.prs = v.as_array().cloned();
                    self.relay();
                }
            }
            _ => {}
        }
    }

    /// What's read of this task's changes, wherever that stands: an answer may come once you're in another one.
    pub(crate) fn panel_of(&mut self, id: &str) -> Option<&mut Panel> {
        if self.draft_key() == id { Some(&mut self.panel) } else { self.tiles.outs.get_mut(id) }
    }

    /// Something changed this task's files: they're read again, in place.
    pub(crate) fn files_again_of(&mut self, id: &str) {
        if let Some(p) = self.panel_of(id) {
            p.seen = Value::Null;
        }
        self.read_panel();
    }

    fn relay_of(&mut self, id: &str) {
        if self.draft_key() == id {
            self.relay();
        } else {
            self.in_out(id, Self::relay);
        }
    }

    /// Reads the files again, in place.
    pub fn files_again(&mut self) {
        self.panel.seen = Value::Null;
        self.read_panel();
    }

    /// A file an answer names, opened in Review.
    pub fn show_file(&mut self, path: &str) {
        path.clone_into(&mut self.panel.want);
        self.show(Some(Tab::Review));
        self.want_file();
        self.relay();
    }

    fn want_file(&mut self) {
        let want = std::mem::take(&mut self.panel.want);
        if want.is_empty() {
            return;
        }
        let Some(files) = &mut self.panel.files else {
            self.panel.want = want;
            return;
        };
        let same = |f: &File| {
            let p = &f.d.path;
            *p == want || p.ends_with(&format!("/{want}")) || want.ends_with(&format!("/{p}"))
        };
        let Some(i) = files.iter().position(same) else {
            return self.say("That file has no changes any more".to_owned());
        };
        let f = files.remove(i);
        let shut = !self.panel.open.contains(&f.d.path);
        files.insert(0, f);
        if shut {
            self.fold_file(0);
        }
    }

    pub fn fold_file(&mut self, i: usize) {
        let Some(f) = self.panel.files.iter().flatten().nth(i) else { return };
        let path = f.d.path.clone();
        if !self.panel.open.remove(&path) {
            self.panel.open.insert(path.clone());
            self.read_held(&path);
        }
        self.relay();
    }

    /// A long file came without its lines: they're read once it's looked at.
    pub(crate) fn read_held(&self, path: &str) {
        let Some(f) = self.panel.files.iter().flatten().find(|f| f.d.path == path && f.d.held) else { return };
        if let Some((dir, base)) = self.work() {
            let id = self.draft_key().to_owned();
            let only: Vec<String> = std::iter::once(f.d.path.clone()).chain(f.d.from.clone()).collect();
            self.on(&id).cmd("git.changes", json!({ "path": dir, "base": base, "only": only, "inline": true }), For::File(id));
        }
    }

    /// Every file open, or every one folded.
    pub fn fold_all(&mut self) {
        let can = |f: &File| !f.d.binary && !f.d.held && !f.d.generated;
        let all: BTreeSet<String> = self.panel.files.iter().flatten().filter(|f| can(f)).map(|f| f.d.path.clone()).collect();
        self.panel.open = if all.is_subset(&self.panel.open) { BTreeSet::new() } else { all };
        self.relay();
    }

    /// Read: it folds until its changes do.
    pub fn view_file(&mut self, i: usize) {
        let Some(f) = self.panel.files.iter().flatten().nth(i) else { return };
        let (path, mark, was) = (f.d.path.clone(), f.mark(), self.panel.read(f));
        if was {
            self.panel.viewed.remove(&path);
            self.panel.open.insert(path);
        } else {
            self.panel.open.remove(&path);
            self.panel.viewed.insert(path, mark);
        }
        self.relay();
    }

    /// Shows a file's secrets as they are, or hides them again.
    pub fn bare_file(&mut self, path: &str) {
        if !self.panel.bare.remove(path) {
            self.panel.bare.insert(path.to_owned());
        }
        self.files_again();
    }

    pub fn stage_file(&mut self, path: &str, hunk: Option<usize>, back: bool) {
        let Some((dir, base)) = self.work() else { return };
        let mut args = json!({ "dir": dir, "base": base, "path": path, "unstage": back });
        // it says so at once; git's own read comes after
        if let Some(f) = self.panel.files.iter_mut().flatten().find(|f| f.d.path == path) {
            for (i, h) in f.hunks.iter_mut().enumerate().filter(|(i, _)| hunk.is_none_or(|x| x == *i)) {
                (h.staged, h.unstaged) = (!back, back);
                if hunk == Some(i) {
                    args["hunk"] = json!(i);
                    args["key"] = json!(h.key);
                }
            }
            f.d.staged = Some(if f.hunks.is_empty() { !back } else { f.hunks.iter().any(|h| h.staged) });
            f.d.unstaged = Some(if f.hunks.is_empty() { back } else { f.hunks.iter().any(|h| h.unstaged) });
        }
        let id = self.draft_key().to_owned();
        self.then(&id.clone(), "git.stage", args, move |s, r| {
            if let Err(e) = r {
                s.say(e);
            }
            s.files_again_of(&id);
        });
    }

    /// Puts a file, or one run of its lines, back as it was before the task; Undo brings the work back.
    pub fn revert(&mut self, path: &str, hunk: Option<usize>) {
        let id = self.draft_key().to_owned();
        // its own folder, whichever task you're in once the answer is there
        let Some(work) = self.work() else { return };
        let Some(f) = self.panel.files.iter().flatten().find(|f| f.d.path == path) else { return };
        let key = hunk.and_then(|h| f.hunks.get(h)).map(|h| h.key.clone());
        let (gone, from, path) = (f.d.status == 'D', f.d.from.clone().filter(|_| hunk.is_none()), path.to_owned());
        if gone {
            return self.revert_now(&id, work, path, hunk.zip(key), from, Some(Value::Null));
        }
        // read first, so Undo is exact; a file that can't be read as text has none
        self.then(&id.clone(), "worktrees.source", json!({ "id": id, "path": path }), move |s, r| {
            let before = r.ok().and_then(|v| v.get("text").cloned());
            s.revert_now(&id, work, path, hunk.zip(key), from, before);
        });
    }

    fn revert_now(
        &mut self,
        id: &str,
        (dir, base): (String, String),
        path: String,
        hunk: Option<(usize, String)>,
        from: Option<String>,
        before: Option<Value>,
    ) {
        let mut args = json!({ "dir": dir, "base": base, "path": path });
        if let Some((i, key)) = hunk {
            args["hunk"] = json!(i);
            args["key"] = json!(key);
        }
        let me = id.to_owned();
        self.then(id, "git.revert", args, move |s, r| {
            s.files_again_of(&me);
            let v = match r {
                Ok(v) => v,
                Err(e) => return s.say(e),
            };
            let Some(before) = before else { return s.say("Put back".to_owned()) };
            let hash = v.get("hash").cloned().unwrap_or(Value::Null);
            s.undoable("Put back", move |s| {
                let mut a = json!({ "dir": dir, "base": base, "path": path, "restore": before });
                if !hash.is_null() {
                    a["hash"] = hash.clone();
                }
                let of = me.clone();
                let again = move |s: &mut Self, r: Result<Value, String>| {
                    if let Err(e) = r {
                        s.say(e);
                    }
                    s.files_again_of(&of);
                };
                s.then(&me, "git.revert", a, again.clone());
                // a rename: the old name came back with the revert, and goes again
                if let Some(old) = &from {
                    s.then(&me, "git.revert", json!({ "dir": dir, "base": base, "path": old, "restore": Value::Null }), again);
                }
            });
        });
    }

    /// Commits what's staged, or everything when nothing is.
    pub fn commit(&mut self) {
        let Some((dir, _)) = self.work() else { return };
        let Some(m) = self.panel.commit.take() else { return };
        let id = self.draft_key().to_owned();
        let title = self.task(&id).map_or("", |t| s(t, "title"));
        let words = if m.text.trim().is_empty() { title } else { m.text.trim() };
        let all = !self.panel.files.iter().flatten().any(|f| f.d.staged == Some(true));
        let args = json!({ "dir": dir, "message": words, "all": all });
        "commit".clone_into(&mut self.panel.asking);
        let of = id.clone();
        self.then(&id, "git.commit", args, move |s, r| {
            if let Some(p) = s.panel_of(&of) {
                p.asking.clear();
            }
            match r {
                Ok(v) => {
                    s.say(format!("Committed {}", wisp_view::model::s(&v, "sha")));
                    // what's left to ship is counted again, so the next step is there
                    s.on(&of).cmd("ship.recheck", json!({ "session": of }), For::Quiet);
                }
                Err(e) => {
                    // in another task by now: its words wait for you there
                    if s.draft_key() != of {
                        let new = s.panel.next();
                        s.tiles.outs.entry(of.clone()).or_insert(new);
                    }
                    if let Some(p) = s.panel_of(&of) {
                        p.commit = Some(m);
                    }
                    s.say(e);
                }
            }
            s.files_again_of(&of);
        });
    }

    // ---- comments ------------------------------------------------------------------------------------------------------

    /// Starts writing on a line, or opens what you already said there.
    pub fn write_on(&mut self, file: &str, line: (bool, i64), quote: &str, tx: &mut rune::Tx) {
        let had = self.comments.get(self.draft_key()).into_iter().flatten().find(|c| c.on == file && c.line == Some(line));
        let text = TextEdit::new(had.map_or("", |c| c.note.as_str()));
        self.panel.writing = Some(Writing { file: file.to_owned(), line, quote: quote.to_owned(), text });
        self.relay();
        tx.focus_when_shown(format!("comment-{}", self.draft_key()), false);
    }

    pub fn keep_comment(&mut self) {
        let Some(w) = self.panel.writing.take() else { return };
        let note = w.text.text.trim().to_owned();
        if !note.is_empty() {
            let one = Comment { on: w.file, line: Some(w.line), label: String::new(), quote: w.quote, note };
            let list = self.comments.entry(self.draft_key().to_owned()).or_default();
            match list.iter_mut().find(|c| c.on == one.on && c.line == one.line) {
                Some(c) => *c = one,
                None => list.push(one),
            }
            self.keep();
        }
        self.relay();
    }

    /// There's something you said on a line, waiting to go with your next message.
    pub fn commented(&self) -> bool {
        !self.starts() && self.comments.get(self.draft_key()).is_some_and(|c| !c.is_empty())
    }

    /// One that waits, opened where it was written.
    pub fn back_to_comment(&mut self, c: &Comment, tx: &mut rune::Tx) {
        let Some(line) = c.line else { return self.note_again(c, tx) };
        if self.panel.tab != Some(Tab::Review) {
            self.show(Some(Tab::Review));
        }
        self.panel.open.insert(c.on.clone());
        self.write_on(&c.on, line, &c.quote, tx);
    }

    pub fn drop_comment(&mut self, i: usize) {
        let key = self.draft_key().to_owned();
        let Some(l) = self.comments.get_mut(&key).filter(|l| i < l.len()) else { return };
        let was = l.remove(i);
        self.keep();
        self.relay();
        self.undoable("Comment removed", move |s| {
            let l = s.comments.entry(key.clone()).or_default();
            l.insert(i.min(l.len()), was.clone());
            s.relay_of(&key);
        });
    }

    /// A finding you don't agree with: it goes, and a later review saying the same stays quiet.
    pub fn dismiss(&mut self, f: &Value) {
        let (id, key) = (self.draft_key().to_owned(), review::finding_key(f));
        self.gone.entry(id.clone()).or_default().insert(key.clone());
        self.keep();
        self.relay();
        self.undoable("Dismissed", move |s| {
            if let Some(g) = s.gone.get_mut(&id) {
                g.remove(&key);
            }
            s.keep();
            s.relay_of(&id);
        });
    }

    // ---- asking the agent: always the reply box, never sent, so you look first ------------------------------------------

    pub fn to_reply(&mut self, words: &str, tx: &mut rune::Tx) {
        let was = self.draft().map_or_else(String::new, |d| d.text.trim_end().to_owned());
        self.write(&if was.is_empty() { words.to_owned() } else { format!("{was}\n\n{words}") });
        if self.narrow.get() {
            self.show(None);
        }
        self.panel.wide = false;
        tx.focus_when_shown("prompt", false);
    }

    /// A line's own button.
    pub fn line_do(&mut self, l: &review::Line, tx: &mut rune::Tx) {
        let id = self.draft_key().to_owned();
        let by = self.reviewer();
        let Some(p) = self.pull().cloned() else { return };
        let number = n(&p, "number");
        match l.act {
            Some(review::Act::Check) => {
                l.id.clone_into(&mut self.panel.asking);
                let check = l.check.clone();
                self.logs(&id, vec![s(&check, "url").to_owned()], move |s, logs| {
                    s.filled(&review::check_text(&check, number, logs.first().map_or("", String::as_str)));
                });
            }
            Some(review::Act::Findings) => {
                let words = review::findings_text(&by, number, &self.facts(&by).findings());
                self.to_reply(&words, tx);
            }
            Some(review::Act::Changes) => self.to_reply(&review::changes_text(&p), tx),
            Some(review::Act::Conflict) => {
                l.id.clone_into(&mut self.panel.asking);
                self.then(&id.clone(), "ship.fix_conflicts", json!({ "session": id }), move |s, r| {
                    s.asked_it(&id, r, "Asked it to resolve them");
                });
            }
            Some(review::Act::Review) => {
                l.id.clone_into(&mut self.panel.asking);
                self.then(&id.clone(), "review.maybe", json!({ "id": id, "force": true }), move |s, r| s.asked_it(&id, r, ""));
            }
            None => {}
        }
    }

    /// One finding, on its own.
    pub fn fix_finding(&mut self, f: &Value, tx: &mut rune::Tx) {
        let by = self.reviewer();
        let words = review::findings_text(&by, self.pull().map_or(0, |p| n(p, "number")), &[f]);
        self.to_reply(&words, tx);
    }

    fn asked_it(&mut self, id: &str, r: Result<Value, String>, done: &str) {
        if let Some(p) = self.panel_of(id) {
            p.asking.clear();
        }
        match r {
            Err(e) => self.say(e),
            Ok(v) if !s(&v, "why").is_empty() => self.say(s(&v, "why").to_owned()),
            Ok(_) if !done.is_empty() => self.say(done.to_owned()),
            Ok(_) => {}
        }
    }

    /// The words a check's log took a while to bring: in the box, unless you moved on to another task.
    fn filled(&mut self, words: &str) {
        self.panel.asking.clear();
        let was = self.draft().map_or_else(String::new, |d| d.text.trim_end().to_owned());
        self.write(&if was.is_empty() { words.to_owned() } else { format!("{was}\n\n{words}") });
        self.panel.wide = false;
        self.focus = Some("prompt");
        if self.narrow.get() {
            self.show(None);
        }
    }

    /// The ends of these checks' logs, in order, one after the other.
    fn logs(&mut self, id: &str, mut urls: Vec<String>, done: impl FnOnce(&mut Self, Vec<String>) + Send + 'static) {
        type Done = Box<dyn FnOnce(&mut App, Vec<String>) + Send>;
        fn step(s: &mut App, id: String, mut left: Vec<String>, mut got: Vec<String>, done: Done) {
            let Some(url) = left.pop() else {
                if s.draft_key() == id {
                    done(s, got);
                } else if let Some(p) = s.panel_of(&id) {
                    p.asking.clear();
                }
                return;
            };
            s.then(&id.clone(), "ship.check_log", json!({ "session": id, "url": url }), move |s, r| {
                got.push(r.ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default());
                step(s, id, left, got, done);
            });
        }
        urls.reverse();
        step(self, id.to_owned(), urls, Vec::new(), Box::new(done));
    }

    /// What the foot offers.
    pub fn next_step(&mut self, x: Step, tx: &mut rune::Tx) {
        let id = self.draft_key().to_owned();
        match x {
            Step::Commit => {
                self.panel.commit = Some(TextEdit::new(""));
                tx.focus_when_shown(format!("commit-{id}"), false);
            }
            Step::Open | Step::Push => self.ship_sheet(tx),
            Step::Merge => self.merge(&id),
            Step::FixAll => {
                let by = self.reviewer();
                let f = self.facts(&by);
                let urls = f.pr.map_or_default(|p| review::failing(p).iter().map(|c| s(c, "url").to_owned()).collect());
                "all".clone_into(&mut self.panel.asking);
                self.logs(&id, urls, |s, logs| {
                    let by = s.reviewer();
                    let words = review::all_text(&s.facts(&by), &logs);
                    s.filled(&words);
                });
            }
        }
    }

    pub fn pick_pr(&mut self, i: usize) {
        self.panel.pr = i;
        self.panel.files = None;
        self.panel.more.clear();
        self.relay();
        self.read_panel();
    }

    /// Asks GitHub now.
    pub fn check_now(&mut self) {
        let id = self.draft_key().to_owned();
        "now".clone_into(&mut self.panel.asking);
        self.then(&id.clone(), "ship.refresh", json!({ "session": id }), move |s, r| {
            s.asked_it(&id, r, "");
            if let Some(p) = s.panel_of(&id) {
                p.seen_prs = Value::Null;
            }
            s.read_panel();
        });
    }

    /// Asks, then merges: what's wrong with it is said first, and a branch whose rules hold it back is asked about again.
    pub fn merge(&mut self, id: &str) {
        let Some(t) = self.task(id) else { return };
        let p = t.get("pr").cloned().unwrap_or(Value::Null);
        let (wait, fail) = (p.get("checks").map_or(0, |c| n(c, "pending")), p.get("checks").map_or(0, |c| n(c, "fail")));
        let mut why = Vec::new();
        if fail > 0 {
            why.push(format!("{} failing.", review::count(fail, "check")));
        }
        if wait > 0 {
            why.push(format!("{} still running.", review::count(wait, "check")));
        }
        if s(&p, "review") == "REVIEW_REQUIRED" {
            why.push("Nobody has reviewed it yet.".to_owned());
        }
        let waiting = self.comments.get(id).map_or(0, Vec::len);
        if waiting > 0 {
            why.push(format!("You have {} you haven't sent.", review::count(i64::try_from(waiting).unwrap_or(0), "comment")));
        }
        let admin = !why.is_empty();
        why.push(format!("It goes into {} as one commit, and its worktree is removed unless there's work left in it.", review::base(&p)));
        let me = id.to_owned();
        let go = if admin { "Merge anyway" } else { "Merge" };
        self.sure(&format!("Merge #{}?", n(&p, "number")), &why.join(" "), go, move |s| s.merge_now(&me, admin));
        if let Some(sheet) = self.sheet.as_mut() {
            sheet.danger = admin;
        }
    }

    fn merge_now(&mut self, id: &str, admin: bool) {
        self.say("Merging".to_owned());
        let me = id.to_owned();
        self.then(id, "ship.merge", json!({ "session": id, "admin": admin }), move |s, r| match r {
            Ok(v) => {
                let kept: Vec<String> = list(&v, "kept").filter_map(Value::as_str).map(kept).collect();
                s.say(if kept.is_empty() { "Merged".to_owned() } else { format!("Merged. {}", kept.join(" ")) });
                if let Some(p) = s.panel_of(&me) {
                    p.seen_prs = Value::Null;
                }
                s.files_again_of(&me);
            }
            Err(e) if !admin && e.contains("rules") => {
                let me = me.clone();
                s.sure(
                    "Its branch has rules",
                    &format!("{e} You can merge past them if you're allowed to."),
                    "Merge past them",
                    move |s| {
                        s.merge_now(&me, true);
                    },
                );
            }
            Err(e) => s.say(e),
        });
    }

    /// Asks the task's agent to fix what stops its pull request.
    /// Fixes what fails on this pull request until it's green, or lets it be.
    pub fn keep_fixing(&mut self, id: &str, url: &str, on: bool) {
        let set = self.conf.get("ship.steward").and_then(|x| x.get("value")).and_then(Value::as_str);
        let mode = match (on, set) {
            (false, _) => "off",
            (true, Some("review")) => "review",
            (true, _) => "fix",
        };
        self.keep_green(id, url, mode);
    }
}

impl App {
    /// Runs a command, then this with its answer.
    pub fn then(&mut self, id: &str, cmd: &str, args: Value, f: impl FnOnce(&mut Self, Result<Value, String>) + Send + 'static) {
        self.on(id).cmd(cmd, args, For::Then(crate::link::Then::new(f)));
    }
}

/// Why its worktree stayed, without the path nobody reads.
fn kept(x: &str) -> String {
    match x.strip_prefix("The worktree ").and_then(|r| r.split_once(" was kept")) {
        Some((_, why)) => format!("Its worktree was kept{why}"),
        None => x.to_owned(),
    }
}

/// The colour of a line's mark.
#[must_use]
pub fn tone(t: Tone) -> Stand {
    match t {
        Tone::Bad => Stand::Failed,
        Tone::Warn => Stand::Conflict,
        Tone::Wait => Stand::Open,
        Tone::Good => Stand::Ready,
    }
}

/// Where a pull request or a run stands, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stand {
    Conflict,
    Failed,
    Running,
    Ready,
    Open,
    Ran,
    Merged,
    Closed,
}

/// Whether a pull request's task goes on fixing what fails on it, and where that stands (ADR-0228).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Keep {
    #[default]
    Off,
    On,
    /// at it now, for the so-manieth time
    Fixing(i64),
    /// it gave up: why
    Stopped(String),
}

#[must_use]
pub fn keep(st: Option<&Value>) -> Keep {
    let Some(st) = st.filter(|x| x.is_object()) else { return Keep::Off };
    match s(st, "step") {
        "stopped" => Keep::Stopped(s(st, "why").to_owned()),
        "fixing" | "pushing" => {
            let p = st.get("passes").unwrap_or(&NOTHING);
            Keep::Fixing(["checks", "threads", "review", "conflicts"].iter().map(|k| n(p, k)).sum::<i64>().max(1))
        }
        _ => Keep::On,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// 0 for a run
    pub number: i64,
    pub stand: Stand,
    /// a pull request's own name
    pub title: String,
    pub words: String,
    pub url: String,
    pub keep: Keep,
}

#[must_use]
pub fn pr_item(p: &Value) -> Item {
    let c = |k: &str| p.pointer("/checks").map_or(0, |c| n(c, k));
    let (pass, fail, wait) = (c("pass"), c("fail"), c("pending"));
    let (stand, words) = match s(p, "state") {
        "MERGED" => (Stand::Merged, "Merged".to_owned()),
        "CLOSED" => (Stand::Closed, "Closed".to_owned()),
        _ if yes(p, "conflict") => (Stand::Conflict, format!("Conflicts with {}", s(p, "base"))),
        _ if fail > 0 => (Stand::Failed, if fail == 1 { "A check failed".to_owned() } else { format!("{fail} checks failed") }),
        _ if wait > 0 => (Stand::Running, format!("Checks are running, {pass} of {} passed", pass + wait)),
        _ if yes(p, "draft") => (Stand::Open, "Draft".to_owned()),
        _ if s(p, "review") == "CHANGES_REQUESTED" => (Stand::Open, "Changes asked for".to_owned()),
        _ if s(p, "review") == "REVIEW_REQUIRED" => (Stand::Open, "Waiting for a review".to_owned()),
        _ => (Stand::Ready, "Ready to merge".to_owned()),
    };
    Item { number: n(p, "number"), stand, title: s(p, "title").trim().to_owned(), words, url: s(p, "url").to_owned(), keep: Keep::Off }
}

#[must_use]
pub fn run_item(u: &Value) -> Item {
    let name = if s(u, "workflow").is_empty() { "Run" } else { s(u, "workflow").rsplit('/').next().unwrap_or("Run") };
    let (stand, words) = match (s(u, "status"), s(u, "conclusion")) {
        ("completed", "success") => (Stand::Ran, format!("{name} finished")),
        ("completed", "cancelled" | "skipped") => (Stand::Closed, format!("{name} was cancelled")),
        ("completed", _) => (Stand::Failed, format!("{name} failed")),
        _ => (Stand::Running, format!("{name} is running")),
    };
    Item { number: 0, stand, title: String::new(), words, url: s(u, "url").to_owned(), keep: Keep::Off }
}

/// The task's runs as they stand: of one workflow on one repository the last alone, since a release that failed and then
/// went through didn't fail.
#[must_use]
pub fn runs_now(t: &Value) -> Vec<&Value> {
    let all: Vec<&Value> = list(t, "runs").collect();
    let same = |a: &Value, b: &Value| s(a, "repo") == s(b, "repo") && s(a, "workflow") == s(b, "workflow");
    let newer = |i: usize, a: &Value| {
        all.iter()
            .enumerate()
            .any(|(j, b)| same(a, b) && (s(b, "createdAt"), j) > (s(a, "createdAt"), i) && s(b, "conclusion") != "cancelled")
    };
    all.iter().enumerate().filter(|(i, a)| !newer(*i, a)).map(|(_, a)| *a).collect()
}

/// Still worth a word over the prompt box: not merged, closed or gone through.
#[must_use]
pub fn live(i: &Item) -> bool {
    !matches!(i.stand, Stand::Ran | Stand::Merged | Stand::Closed)
}

/// The task's pull requests and runs, the one most worth knowing first.
pub fn ship_items(t: &Value) -> Vec<Item> {
    let list = |k: &str| t.get(k).and_then(Value::as_array).into_iter().flatten();
    let mut out: Vec<Item> = Vec::new();
    let one = t.get("pr").filter(|p| p.is_object()).map(|p| (p, t.get("steward"))).into_iter();
    for (p, st) in one.chain(list("prs").map(|x| (x.get("pr").unwrap_or(x), x.get("steward")))).filter(|x| n(x.0, "number") > 0) {
        let i = Item { keep: if s(p, "state") == "OPEN" { keep(st) } else { Keep::Off }, ..pr_item(p) };
        if !out.iter().any(|x| x.url == i.url) {
            out.push(i);
        }
    }
    out.extend(runs_now(t).into_iter().map(run_item));
    out.sort_by_key(|i| i.stand);
    out
}

/// There's work here to open a pull request with, and none yet.
#[must_use]
pub fn can_ship(t: &Value) -> Option<String> {
    let also = list(t, "also").any(|a| !s(a, "branch").is_empty());
    let busy = matches!(s(t, "state"), "running" | "waiting") || t.get("shipping").is_some_and(|x| !x.is_null());
    if busy || s(t, "agent") == "wisp" || s(t, "branch").is_empty() && !also {
        return None;
    }
    let (left, pr) = (t.get("toShip").filter(|x| !x.is_null()), t.get("pr").unwrap_or(&NOTHING));
    let some = |k: &str| left.is_some_and(|x| n(x, k) > 0);
    let has = match (left.and_then(|x| x.get("repos")).and_then(Value::as_i64), s(pr, "state")) {
        (Some(repos), _) => repos > 0,
        // after a merge, only the work since; onto one that's open, only what it doesn't have
        (_, "MERGED") => some("dirty") || some("unpushed"),
        // not looked at yet: it might
        _ if left.is_none() => true,
        (_, "OPEN") => some("dirty") || some("unpushed"),
        _ => some("dirty") || some("ahead"),
    };
    has.then(|| if s(pr, "state") == "OPEN" && !also { format!("Push to #{}", n(pr, "number")) } else { "Open pull request".to_owned() })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{At, File, Keep, Panel, Said, Stand, can_ship, diffs, ship_items};
    use crate::review::Comment;

    fn pr(n: i64, state: &str, pass: i64, fail: i64, pending: i64) -> Value {
        json!({ "number": n, "state": state, "url": format!("u{n}"), "base": "main", "checks": { "pass": pass, "fail": fail, "pending": pending } })
    }

    #[test]
    fn a_pull_request_keeps_its_name_and_a_run_is_named_by_its_words() {
        let p = super::pr_item(&json!({ "number": 7, "state": "MERGED", "title": " Limit the API " }));
        assert_eq!((p.title.as_str(), p.words.as_str()), ("Limit the API", "Merged"));
        let r = super::run_item(&json!({ "workflow": ".github/workflows/ci.yml", "status": "completed", "conclusion": "success" }));
        assert_eq!((r.title.as_str(), r.words.as_str()), ("", "ci.yml finished"));
    }

    #[test]
    fn what_most_needs_knowing_comes_first_and_each_pull_request_once() {
        let t = json!({ "pr": pr(1, "MERGED", 3, 0, 0), "prs": [{ "repo": "a", "pr": pr(1, "MERGED", 3, 0, 0) }, { "repo": "b", "pr": pr(2, "OPEN", 5, 0, 3) }],
            "runs": [{ "workflow": "Deploy", "status": "completed", "conclusion": "failure", "url": "r" }] });
        let got = ship_items(&t);
        assert_eq!(
            got.iter().map(|i| i.words.as_str()).collect::<Vec<_>>(),
            ["Deploy failed", "Checks are running, 5 of 8 passed", "Merged"]
        );
    }

    #[test]
    fn a_run_that_went_through_later_did_not_fail() {
        let run = |w: &str, at: &str, how: &str| json!({ "repo": "a", "workflow": w, "status": "completed", "conclusion": how, "createdAt": at, "url": at });
        let t = json!({ "runs": [run("release", "1", "failure"), run("release", "2", "cancelled"), run("release", "3", "success"), run("main", "1", "failure")] });
        assert_eq!(ship_items(&t).iter().map(|i| i.words.as_str()).collect::<Vec<_>>(), ["main failed", "release finished"]);
        let t = json!({ "runs": [run("release", "1", "failure"), run("release", "2", "cancelled")] });
        assert_eq!(ship_items(&t)[0].words, "release failed", "one that was cancelled says nothing about it");
    }

    #[test]
    fn each_pull_request_says_whether_it_is_kept_fixed() {
        let st = |step: &str| json!({ "mode": "fix", "step": step, "why": "Tried 3 times", "passes": { "checks": 1, "conflicts": 1 } });
        let t = json!({ "pr": pr(1, "OPEN", 1, 2, 0), "steward": st("fixing"),
            "prs": [{ "repo": "b", "pr": pr(2, "OPEN", 1, 1, 0), "steward": st("stopped") }, { "repo": "b", "pr": pr(3, "OPEN", 1, 0, 1) },
                { "repo": "b", "pr": pr(4, "MERGED", 1, 0, 0), "steward": st("stopped") }] });
        let of = |n: i64| ship_items(&t).into_iter().find(|i| i.number == n).unwrap().keep;
        assert_eq!((of(1), of(2)), (Keep::Fixing(2), Keep::Stopped("Tried 3 times".to_owned())));
        assert_eq!((of(3), of(4)), (Keep::Off, Keep::Off));
    }

    #[test]
    fn a_pull_request_is_ready_only_with_nothing_in_its_way() {
        let stand = |p: Value| ship_items(&json!({ "pr": p }))[0].stand;
        assert_eq!(stand(pr(1, "OPEN", 3, 0, 0)), Stand::Ready);
        let with = |k: &str, v: Value| {
            let mut p = pr(1, "OPEN", 3, 0, 0);
            p[k] = v;
            stand(p)
        };
        assert_eq!(with("conflict", json!(true)), Stand::Conflict);
        assert_eq!(with("draft", json!(true)), Stand::Open);
        assert_eq!(with("review", json!("REVIEW_REQUIRED")), Stand::Open);
        assert_eq!(with("review", json!("CHANGES_REQUESTED")), Stand::Open);
    }

    #[test]
    fn ship_it_is_offered_for_new_work_only() {
        let can = |t: Value| can_ship(&t).unwrap_or_default();
        assert_eq!(can(json!({})), "", "no branch of its own");
        assert_eq!(can(json!({ "branch": "b" })), "Open pull request", "not looked at yet");
        assert_eq!(can(json!({ "branch": "b", "state": "running" })), "");
        assert_eq!(can(json!({ "branch": "b", "toShip": { "ahead": 1, "dirty": 0 } })), "Open pull request");
        assert_eq!(can(json!({ "branch": "b", "toShip": { "ahead": 0, "dirty": 0 } })), "");
        assert_eq!(can(json!({ "branch": "b", "toShip": { "ahead": 1 }, "pr": pr(1, "OPEN", 1, 0, 0) })), "", "it's all in there");
        assert_eq!(can(json!({ "branch": "b", "toShip": { "dirty": 1 }, "pr": pr(1, "OPEN", 1, 0, 0) })), "Push to #1");
        assert_eq!(can(json!({ "branch": "b", "toShip": { "ahead": 1 }, "pr": pr(1, "MERGED", 1, 0, 0) })), "", "merged");
        assert_eq!(
            can(json!({ "branch": "b", "toShip": { "unpushed": 1 }, "pr": pr(1, "MERGED", 1, 0, 0) })),
            "Open pull request",
            "work since"
        );
        assert_eq!(can(json!({ "branch": "b", "toShip": { "repos": 2 }, "pr": pr(1, "OPEN", 1, 0, 0) })), "Push to #1");
    }

    fn git(path: &str, held: bool) -> Value {
        let rows = json!([{ "op": " ", "text": "a", "a": 1, "b": 1 }, { "op": "-", "text": "b", "a": 2 }, { "op": "+", "text": "\tx", "b": 2 },
            { "op": "…", "count": 9 }, { "op": "+", "text": "z", "b": 12 }]);
        json!({ "path": path, "status": "M", "add": 2, "del": 1, "binary": false, "more": 0, "held": held, "staged": true, "unstaged": true,
            "hunkStage": [{ "staged": true, "unstaged": false }, { "staged": false, "unstaged": true }], "rows": if held { json!([]) } else { rows } })
    }

    fn read(files: &[Value]) -> Vec<File> {
        diffs(&json!({ "body": { "kind": "inline", "files": files } }))
    }

    #[test]
    fn a_file_shows_its_runs_of_lines_and_what_was_said_under_the_line_it_is_about() {
        let mut p = Panel::default();
        p.files_came(read(&[git("a", false), git("b", true)]));
        let said = |line: i64| Said { file: "a".into(), line, words: Vec::new(), by: String::new(), finding: Value::Null };
        p.said = vec![said(2), said(99)];
        p.lay(&[Comment { on: "a".into(), line: Some((true, 2)), label: String::new(), quote: String::new(), note: "why".into() }]);
        assert_eq!(
            p.at,
            [
                At::Top,
                At::Files,
                At::Head(0),
                At::Note(1),
                At::Hunk(0, 0),
                At::Row(0, 0),
                At::Row(0, 1),
                At::Mine(0),
                At::Row(0, 2),
                At::Note(0),
                At::Hunk(0, 1),
                At::Row(0, 4),
                At::Gap,
                At::Head(1)
            ]
        );
        let h = &p.files.as_ref().unwrap()[0].hunks;
        assert_eq!((h[0].line, h[0].staged, h[0].unstaged), (2, true, false));
        assert_eq!((h[1].line, h[1].staged, h[1].unstaged), (12, false, true));
        p.open.insert("b".to_owned());
        p.file_came(&json!({ "body": { "files": [git("b", false)] } }));
        assert!(!p.files.as_ref().unwrap()[1].d.held, "b's lines came");
    }

    #[test]
    fn a_file_you_read_stays_read_until_it_changes() {
        let mut p = Panel::default();
        p.files_came(read(&[git("a", false)]));
        let f = p.files.as_ref().unwrap()[0].clone();
        p.viewed.insert("a".to_owned(), f.mark());
        assert!(p.read(&f));
        let mut x = git("a", false);
        x["rows"][1]["text"] = json!("changed since");
        assert!(!p.read(&read(&[x])[0]));
    }

    #[test]
    fn many_files_open_one_and_a_few_open_whole() {
        let mut p = Panel::default();
        p.files_came(read(&[git("a", false), git("b", false)]));
        assert_eq!(p.open.len(), 2);
        let mut p = Panel::default();
        p.files_came(read(&["a", "b", "c", "d", "e"].map(|x| git(x, false))));
        assert_eq!(p.open.len(), 1);
    }
}
