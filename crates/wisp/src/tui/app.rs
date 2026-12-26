//! The TUI's state and what keys, the mouse and pastes do to it. Pure: a key changes the [`App`] at once (the
//! optimistic result, ADR-0017) and returns the [`Effect`]s the run loop carries out (commands, a topic to watch,
//! `$EDITOR`); their answers come back through [`App::done`], which keeps or rolls back what the key showed.

#![allow(clippy::many_single_char_names)] // `k` (the key), `v` (a view), `r` (its rows), `p` (the palette)

use std::collections::{BTreeMap, BTreeSet};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use serde_json::{Value, json};
use wisp_tui_api::{Registry, Source, Theme};

use super::composer::{Composer, Edit};
use super::model::{Section, TASK_ORDER, Tasks, Transcript, move_step, move_to_top, reset_order, s};
use super::palette::{Item, OrderOp, Palette, Pick, Scope};

/// Home's name among the screens ([`App::screen`]): what needs you, works, waits and finished.
pub const HOME: &str = "home";

/// What a group of the sidebar is under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    /// a section that stands apart from the projects: Pinned, For later, Done (*Settled*) and Archived
    Section(Section),
    /// a project's tasks, by its name ("" for the ones in none)
    Project(String),
}

impl Head {
    /// Its heading, in the app's words (a done task is a settled one there).
    pub fn title(&self) -> String {
        match self {
            Self::Section(Section::Done) => "Settled".to_owned(),
            Self::Section(s) => s.title().to_owned(),
            Self::Project(p) if p.is_empty() => "No project".to_owned(),
            Self::Project(p) => p.clone(),
        }
    }
}

/// A heading of the sidebar and the tasks under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub head: Head,
    pub ids: Vec<String>,
    pub folded: bool,
}

/// The zone with the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    List,
    Task,
    Side,
    Composer,
}

/// What the side pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Changes,
    Files,
    Terminal,
    Setup,
    /// the task's Notes and how worn its thread is (the GUI's Thread tab, ADR-0097)
    Thread,
}

impl Side {
    pub fn title(self) -> &'static str {
        match self {
            Self::Changes => "Changes",
            Self::Files => "Files",
            Self::Terminal => "Terminal",
            Self::Setup => "Setup",
            Self::Thread => "Thread",
        }
    }
    fn next(self) -> Self {
        match self {
            Self::Changes => Self::Files,
            Self::Files => Self::Terminal,
            Self::Terminal => Self::Setup,
            Self::Setup => Self::Thread,
            Self::Thread => Self::Changes,
        }
    }
}

/// plan → edits → auto (Shift-Tab), as runtime's `Mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Plan,
    Edits,
    Auto,
}

impl Mode {
    pub fn wire(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Edits => "edits",
            Self::Auto => "auto",
        }
    }
    /// A mode as runtime writes it (`"plan"`); anything else isn't one.
    pub fn of(s: &str) -> Option<Self> {
        match s {
            "plan" => Some(Self::Plan),
            "edits" => Some(Self::Edits),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }
    /// How much it lets the agent do, as runtime ranks it (`Mode::rank`): a cap is lifted by a choice above it.
    pub fn rank(self) -> u8 {
        match self {
            Self::Plan => 0,
            Self::Edits => 1,
            Self::Auto => 2,
        }
    }
    /// The mode in the app's words.
    pub fn said(self) -> &'static str {
        match self {
            Self::Plan => "Plan",
            Self::Edits => "Ask before commands",
            Self::Auto => "Full auto",
        }
    }
    fn next(self) -> Self {
        match self {
            Self::Plan => Self::Edits,
            Self::Edits => Self::Auto,
            Self::Auto => Self::Plan,
        }
    }
}

/// Which picker the palette is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Everything,
    At,
    Slash,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Overlay {
    Help,
    Palette(Palette, For),
    /// a row action that asks first: (question, command, args)
    Confirm(String, String, Value),
    /// a view whose source asks for a value first (`"{?File}"`): (view id, label, what's typed)
    Ask(String, String, String),
    /// a row action that asks for a value first (`"{?Name}"`, TRY-7: a new crew member, a job): (label, command, args,
    /// what's typed)
    AskAct(String, String, Value, String),
    /// what went into the open task's first request (ADR-0208, `c`): drawn from its first turn as it is now, so the
    /// numbers the CLI's own count brings later fill in while it's open
    Context,
}

/// A view's rows, as its source last gave them.
#[derive(Debug, Clone, Default, PartialEq)]
#[allow(clippy::struct_field_names)] // `views["crew"].rows`
pub struct Rows {
    pub rows: Vec<Value>,
    /// what the view's source asked for, answered (`"{?File}"`), kept for reloads
    pub asked: Option<String>,
    pub sel: usize,
    pub loading: bool,
    pub error: String,
}

/// Another machine, as `machines.list` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    pub id: String,
    pub name: String,
    pub state: String,
    /// this wisp has a live link to it (its `peer`): All computers follows it
    pub linked: bool,
}

/// What the run loop does after a command answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Then {
    Nothing,
    /// the rows of this view
    View(String),
    /// the `/` menu's commands
    Catalogue,
    /// the `@` picker's crew, machines and My Stuff
    Mentions(String),
    /// a new task: the optimistic row `local` is replaced by the real one; refused, its text and attachments go back
    /// in the box
    Created(String, String, Vec<String>),
    /// a fork of this task: it opens, unless you've gone to another since
    Forked(Option<String>),
    /// `runtime.agents`: the harnesses the New task page offers
    Agents,
    /// a follow-up shown at once under the composer: dropped when it lands, back in the box when refused
    Sent(String),
    /// a stop shown as pending on the task
    Stopped(String),
    /// an answer to the open ask: refused because the ask changed, it says so and isn't sent again
    Answered,
    /// a /btw on this task: its entry (the question, the answer when it lands) goes in the transcript
    Btw(String),
    /// `/rewind` on this task: what going back to before this turn would do, the message back in the box, undone
    RewindLook(String, String),
    Rewound(String),
    RewindUndone,
    /// `e`'s Mark done or Reopen of this task: refused, its row goes back to what it was (the whole row: the mark
    /// took it out of For later too)
    StateSet(String, Value),
    /// a task's row changed as if its command had gone through (saved for later, answered from Home): refused, it goes
    /// back to what the server last said, and this says what didn't happen
    RowSet(String, &'static str),
    /// this task's pull requests merging, asked for on Home
    Merged(String),
    /// manual task order (`runtime.taskOrder`): refused, the list's order goes back to what it was
    OrderSet(Vec<String>),
    /// `machines.list`: the machines the palette's `/machine` offers
    Machines,
    /// `sandbox.info`, then `sandbox.dest.list`: where the palette's `/sandbox` can send a sandbox (ADR-0192)
    SandboxInfo,
    DestList,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Quit,
    /// watch this task's topic (None: none)
    Watch(Option<String>),
    Cmd {
        id: String,
        args: Value,
        then: Then,
    },
    /// a new task or a follow-up, with its attachments (paths: the loop reads their size)
    Send {
        task: Option<String>,
        text: String,
        attachments: Vec<String>,
        /// a new task's mode; a follow-up's only when the user chose one (Shift-Tab) while the task was open: sending
        /// the bar's mode every time asked a capped task for more than its cap, which runtime reads as the user lifting it
        mode: Option<Mode>,
        queue: bool,
        local: String,
        /// a new task's agent picked on the New task page (None: Auto, wisp's default)
        agent: Option<String>,
    },
    /// the composer's text in `$EDITOR`; what's saved comes back with [`App::edited`]
    Editor(String),
    /// Open in <harness>: the terminal handed to `wisp open <task>` (the harness resumes the task there), then back
    OpenIn(String),
    /// the project's files for the `@` picker (`git ls-files`), back as `Then::Mentions("file")`
    Files,
    /// the TUI now runs on this machine (its id; None: this computer): the list is watched there, commands go there.
    /// Stops following the others (All computers).
    Machine(Option<String>),
    /// All computers: follow these machines' lists too (their ids), each task's commands going to its own; what was
    /// followed before and isn't named stops
    Follow(Vec<String>),
}

/// A toast: its text, whether it's an error, and the frame it goes at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub text: String,
    pub bad: bool,
    pub until: u64,
}

/// The layout the last frame drew, for the mouse (zone rects and borders).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hit {
    pub list: ratatui::layout::Rect,
    pub task: ratatui::layout::Rect,
    pub side: ratatui::layout::Rect,
    pub composer: ratatui::layout::Rect,
    /// a screen row of the sidebar → the task drawn there, or a heading's `§key`, or a place's `§nav:`
    pub rows: BTreeMap<u16, String>,
    /// a screen row of Home → the task drawn there
    pub home: BTreeMap<u16, String>,
    /// a screen row of the transcript → the tool step drawn there (a click opens or closes it)
    pub tools: BTreeMap<u16, i64>,
    /// how far the side pane scrolls (its lines less its height), and its height: None when it wasn't drawn
    pub side_max: Option<usize>,
    pub side_page: usize,
    /// one zone at a time (under [`super::draw::ONE_ZONE`] columns): a side pane opened shows in the task's place
    pub narrow: bool,
    /// the transcript's line count and height, and its lines that match the search (top first), for its jumps
    pub lines: usize,
    pub body_h: usize,
    pub matches: Vec<usize>,
}

#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // independent screen flags (new task, online, goto, ascii), not a state machine
pub struct App {
    pub reg: Registry,
    pub th: Theme,
    pub cwd: String,
    pub tasks: Tasks,
    /// the selected task's id (kept across reorders)
    pub sel: Option<String>,
    /// the section heading the cursor is on instead of a task (a folded section's: Enter opens it)
    pub head: Option<Section>,
    /// the sections folded to their heading (Done and Archived at first, as the GUI starts them)
    pub folded: BTreeSet<Section>,
    /// the project the sidebar shows (its name; None: All projects), picked with `/project` in the palette
    pub project: Option<String>,
    /// the machine the TUI runs on: (id, name); None: this computer. `/machine` in the palette, or `--on`
    pub machine: Option<(String, String)>,
    /// the other machines, for `/machine` and All computers; None until `machines.list` answers
    pub machines: Option<Vec<Machine>>,
    /// All computers: this computer's list and every linked machine's in one (`machine` is None then)
    pub all: bool,
    pub open: Option<Transcript>,
    pub composer: Composer,
    /// the composer starts a new task (n), not a follow-up
    pub new_task: bool,
    /// whose draft the box holds ([`App::draft_key`])
    draft_of: String,
    /// tasks whose pull requests are merging
    pub merging: BTreeSet<String>,
    pub focus: Zone,
    pub side: Option<Side>,
    /// the side pane's scroll: lines from its top, or for the Terminal from its end (0: following its output)
    pub side_scroll: usize,
    /// the open task's mode, as its row says, until the user picks another (Shift-Tab)
    pub mode: Mode,
    /// the user pressed Shift-Tab since this task was opened: only then does a follow-up carry `mode`
    pub mode_touched: bool,
    /// the New task page's mode (Shift-Tab there), apart from the open task's
    pub launch_mode: Mode,
    pub overlay: Option<Overlay>,
    /// a view instead of the task (None: the tasks)
    pub screen: Option<String>,
    pub views: BTreeMap<String, Rows>,
    /// the sidebar's and the side pane's widths, in columns
    pub widths: (u16, u16),
    /// the transcript's scroll from its end (0: following)
    pub scroll: u16,
    /// the tool step the cursor is on (its seq)
    pub cursor: Option<i64>,
    pub search: Option<String>,
    /// the transcript search's match last jumped to (an index into `hit.matches`); None: none since the query changed
    pub search_at: Option<usize>,
    pub toasts: Vec<Toast>,
    pub online: bool,
    /// the wall clock in ms, set by the run loop each frame (the rows' "5m"); 0: no times shown
    pub now: i64,
    /// `$TERM` is dumb: ASCII glyphs only
    pub ascii: bool,
    /// something at work is on the screen, as it was last drawn: its mark turns
    pub at_work: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// the frame count (the live line, toasts)
    pub tick: u64,
    /// `g` was pressed: the next key is a goto
    pub goto: bool,
    /// how far the `?` help is scrolled
    pub help_scroll: u16,
    /// the `/` menu's commands: (id, title)
    pub catalogue: Vec<(String, String)>,
    /// the harnesses installed here (id, name), for the New task page's agent (TRY-7)
    pub agents: Vec<(String, String)>,
    /// the New task page's agent: '' is Auto (wisp's default); Ctrl-A steps through `agents`
    pub launch_agent: String,
    /// where `/sandbox` sends a sandbox (ADR-0192): the grid, the user's destinations, the one picked
    pub sandbox: super::sandbox::SandboxPick,
    /// the same commands with their words and arguments, as the CLI types them (`commands.rs`, TRY-7)
    pub cat: wisp_cli_core::verbs::Catalogue,
    /// the `@` picker's items by kind (crew, machines, stuff, files)
    pub mentions: BTreeMap<String, Vec<Item>>,
    /// follow-ups sent, not yet in the session's queue or a turn: (local id, text)
    pub sending: Vec<Sending>,
    /// the task whose queued follow-ups are all in sight, not only the first
    pub queue_open: Option<String>,
    /// tasks with a stop on its way
    pub stopping: Vec<String>,
    pub hit: Hit,
    /// the border being dragged
    pub dragging: Option<Zone>,
    n: u64,
    /// the last `sandbox.warm` asked for (its folder and destination, when): ADR-0202, at most every 30 s
    warmed: (String, i64),
}

/// The New task page's next agent: Auto, then each installed harness, then Auto again.
fn next_agent(agents: &[(String, String)], now: &str) -> String {
    let at = agents.iter().position(|(id, _)| id == now);
    match at {
        None if now.is_empty() => agents.first().map(|(id, _)| id.clone()).unwrap_or_default(),
        Some(i) if i + 1 < agents.len() => agents[i + 1].0.clone(),
        _ => String::new(),
    }
}

/// A follow-up on its way: refused, it goes back to the box of the task it was written for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sending {
    local: String,
    pub task: String,
    pub text: String,
    attachments: Vec<String>,
}

/// A command that never reached wisp (the client's `wisp at …: error sending request for url …`), in plain words;
/// None: wisp answered, and its own words say why.
fn unreachable(e: &str) -> Option<String> {
    let l = e.to_lowercase();
    ["error sending request", "connection refused", "connection reset", "tcp connect error", "timed out", "broken pipe"]
        .iter()
        .any(|x| l.contains(x))
        .then(|| "wisp isn't answering; your prompt is still in the box".to_owned())
}

fn ctrl(k: &KeyEvent, c: char) -> bool {
    k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char(c)
}

fn alt(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::ALT)
}

const TOAST_FRAMES: u64 = 60 * 4;

impl App {
    pub fn new(reg: Registry, th: Theme, cwd: &str) -> Self {
        Self {
            reg,
            th,
            cwd: cwd.to_owned(),
            tasks: Tasks::default(),
            sel: None,
            head: None,
            folded: Section::ALL.into_iter().filter(|x| x.folded_at_first()).collect(),
            project: None,
            machine: None,
            machines: None,
            all: false,
            open: None,
            composer: Composer::default(),
            new_task: false,
            draft_of: String::new(),
            merging: BTreeSet::new(),
            focus: Zone::List,
            side: None,
            side_scroll: 0,
            mode: Mode::Auto,
            mode_touched: false,
            launch_mode: Mode::Auto,
            overlay: None,
            screen: None,
            views: BTreeMap::new(),
            widths: (36, 56),
            scroll: 0,
            cursor: None,
            search: None,
            search_at: None,
            toasts: Vec::new(),
            online: true,
            now: 0,
            warmed: (String::new(), 0),
            ascii: false,
            at_work: std::sync::Arc::default(),
            tick: 0,
            goto: false,
            help_scroll: 0,
            catalogue: Vec::new(),
            cat: wisp_cli_core::verbs::Catalogue::default(),
            agents: Vec::new(),
            launch_agent: String::new(),
            sandbox: super::sandbox::SandboxPick::default(),
            mentions: BTreeMap::new(),
            sending: Vec::new(),
            queue_open: None,
            stopping: Vec::new(),
            hit: Hit::default(),
            dragging: None,
            n: 0,
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, bad: bool) {
        self.toasts.push(Toast { text: text.into(), bad, until: self.tick + TOAST_FRAMES });
    }

    /// One frame went by.
    pub fn frame(&mut self) {
        self.tick += 1;
        let t = self.tick;
        self.toasts.retain(|x| x.until > t);
    }

    fn local(&mut self) -> String {
        self.n += 1;
        format!("local-{}", self.n)
    }

    /// The sidebar as it's drawn: Pinned, then each project's tasks (what needs you first, then what works and what
    /// waits), For later, and Settled and Archived folded to their heading. The project shown and the list search
    /// narrow it; a search opens every fold, so what it finds shows.
    pub fn groups(&self) -> Vec<Group> {
        let q = self.list_query();
        let mut out: Vec<Group> = Vec::new();
        for (sec, id, t) in self.tasks.ordered(self.project.as_deref()) {
            if !q.is_empty() && !s(t, "title").to_lowercase().contains(&q) {
                continue;
            }
            let head = self.head_of(sec, t);
            if let Some(x) = out.iter_mut().find(|x| x.head == head) {
                x.ids.push(id.clone());
            } else {
                let folded = q.is_empty() && matches!(head, Head::Section(sec) if self.folded.contains(&sec));
                out.push(Group { head, ids: vec![id.clone()], folded });
            }
        }
        let kept = self.tasks.project_order();
        let place = |h: &Head| match h {
            Head::Section(Section::Pinned) => (0, false, 0, String::new()),
            // your own order first, then by name; the tasks in no project last
            Head::Project(p) => (1, p.is_empty(), kept.iter().position(|x| x == p).unwrap_or(usize::MAX), p.clone()),
            Head::Section(s) => (2 + usize::from(*s >= Section::Done), false, usize::from(*s == Section::Archived), String::new()),
        };
        out.sort_by_cached_key(|g| place(&g.head));
        out
    }

    /// What a task is listed under: a project by the name you gave it, or its folder's when it's none of yours.
    fn head_of(&self, sec: Section, t: &Value) -> Head {
        if !matches!(sec, Section::NeedsYou | Section::Working | Section::Scheduled) {
            return Head::Section(sec);
        }
        Head::Project(self.tasks.project_of(t).map_or_else(|| super::draw::project_label(s(t, "cwd")), |p| p.id.clone()))
    }

    fn list_query(&self) -> String {
        self.search.as_ref().filter(|_| self.focus == Zone::List).map(|q| q.to_lowercase()).unwrap_or_default()
    }

    /// What j and k move between, in order: the tasks the sidebar shows, and the heading of each section that folds
    /// (Done, Archived: its key, `§done`), so a folded one can be opened. A search opens them all and has no headings.
    pub fn order(&self) -> Vec<String> {
        let mut o = Vec::new();
        let searching = !self.list_query().is_empty();
        for g in self.groups() {
            // a search opens every section: no heading to stop on
            if let Head::Section(sec) = g.head
                && sec.folded_at_first()
                && !searching
            {
                o.push(sec.key().to_owned());
            }
            if !g.folded {
                o.extend(g.ids);
            }
        }
        o
    }

    /// The tasks the sidebar shows (no headings).
    pub fn task_order(&self) -> Vec<String> {
        self.order().into_iter().filter(|x| Section::of_key(x).is_none()).collect()
    }

    /// The row the cursor is on: the selected task, or a heading.
    pub fn cur(&self) -> Option<String> {
        self.sel.clone().or_else(|| self.head.map(|h| h.key().to_owned()))
    }

    fn index(&self) -> Option<usize> {
        let o = self.order();
        let cur = self.cur()?;
        o.iter().position(|x| *x == cur)
    }

    /// The cursor to row `key` (a task's id, or a heading's `§done`).
    fn go_row(&mut self, key: Option<String>) -> Vec<Effect> {
        if let Some(h) = key.as_deref().and_then(Section::of_key) {
            self.head = Some(h);
            return self.select(None);
        }
        self.head = None;
        self.select(key)
    }

    #[cfg(test)]
    pub fn go_row_for_test(&mut self, id: &str) {
        self.go_row(Some(id.to_owned()));
    }

    /// Folds the section open or shut (Enter on its heading, or a click).
    fn fold(&mut self, sec: Section) {
        if !self.folded.remove(&sec) {
            self.folded.insert(sec);
        }
    }

    /// The list changed. Nothing selected yet (the first snapshot): the top row, of Home when it shows.
    pub fn listed(&mut self, changed: &[String]) -> Vec<Effect> {
        let _ = changed;
        let gone = self.sel.as_ref().is_some_and(|id| !self.tasks.rows.contains_key(id));
        // a new task being written (or one that didn't start, back in the box) keeps the box: selecting would file
        // the draft under another task
        if (self.sel.is_none() && self.head.is_none() && !self.new_task) || gone {
            let first = self.home_order().into_iter().next().or_else(|| self.task_order().into_iter().next());
            let was = self.draft_of.clone();
            let writing = gone && !was.is_empty() && self.focus == Zone::Composer;
            let fx = self.go_row(first);
            if writing {
                // its task went under your fingers: you go on writing, to New task. The next letter is neither a reply
                // to the task that took its place nor a key on it (`y` allows)
                self.new_task = true;
                self.screen = None;
                self.sync_draft();
            }
            if gone && let Some((text, attachments)) = self.composer.take_draft(&was) {
                self.give_back("", &text, attachments);
                self.toast("That task is gone. What you wrote is in New task", true);
            }
            return fx;
        }
        Vec::new()
    }

    /// Home's tasks in the order it draws them, while it's the page shown.
    fn home_order(&self) -> Vec<String> {
        if self.screen.as_deref() == Some(HOME) { super::home::parts(self).order() } else { Vec::new() }
    }

    /// That task on the screen, the keys on it.
    fn open_task(&mut self, id: String) -> Vec<Effect> {
        self.screen = None;
        self.focus = Zone::Task;
        self.go_row(Some(id))
    }

    fn select(&mut self, id: Option<String>) -> Vec<Effect> {
        if id == self.sel {
            return Vec::new();
        }
        self.sel.clone_from(&id);
        self.sync_draft();
        self.open = id.as_deref().map(Transcript::new);
        self.scroll = 0;
        self.side_scroll = 0;
        self.search_at = None;
        self.cursor = None;
        // the bar shows this task's mode, and a reply leaves it as it is until the user picks one
        self.mode_touched = false;
        self.mode = id.as_ref().and_then(|id| self.tasks.rows.get(id)).and_then(|t| Mode::of(s(t, "mode"))).unwrap_or(Mode::Auto);
        vec![Effect::Watch(id)]
    }

    /// The box starts a task: on New task, on Home (whose cursor is only on a card), and with no task picked. Else it
    /// writes to the open task.
    pub fn fresh(&self) -> bool {
        self.new_task || self.sel.is_none() || self.screen.as_deref() == Some(HOME)
    }

    /// The box holds the draft of what it writes to: New task's own, or the open task's.
    fn sync_draft(&mut self) {
        let of = if self.fresh() { String::new() } else { self.sel.clone().unwrap_or_default() };
        if of != self.draft_of {
            self.composer.switch(&self.draft_of, &of);
            self.draft_of = of;
        }
    }

    /// After any input: New task lasts while its box is written in (a key meant for a page never acts under it), and
    /// the box shows the draft of what it now writes to.
    fn settle_box(&mut self) {
        self.new_task &= self.focus == Zone::Composer;
        self.sync_draft();
    }

    /// The focus goes to the box, which starts a task where [`App::fresh`] says so.
    fn write(&mut self) {
        self.new_task = self.fresh();
        self.focus = Zone::Composer;
        self.sync_draft();
    }

    /// The open task's row came (its topic): the bar follows its mode, unless the user picked one since.
    pub fn task_mode_came(&mut self) {
        if self.mode_touched {
            return;
        }
        if let Some(m) = self.open.as_ref().and_then(|t| Mode::of(s(&t.session(), "mode"))) {
            self.mode = m;
        }
    }

    /// The open task's mode cap (a channel's or a crew job's, F-chan-10): its row's `capped`, or its session's slot.
    pub fn cap(&self) -> Option<Mode> {
        let row = self.sel.as_ref().and_then(|id| self.tasks.rows.get(id)).and_then(|t| Mode::of(s(t, "capped")));
        row.or_else(|| {
            let session = self.open.as_ref()?.session();
            let c = session.pointer("/ext/wisp.runtime/capped").filter(|c| !c.is_null())?;
            // a cap with no readable mode is Edits, as runtime reads it
            Some(c.get("mode").and_then(Value::as_str).and_then(Mode::of).unwrap_or(Mode::Edits))
        })
    }

    /// The mode the bar shows: the New task page's, or the open task's.
    pub fn shown_mode(&self) -> Mode {
        if self.fresh() { self.launch_mode } else { self.mode }
    }

    /// Shift-Tab: the next mode for the new task, or for this task's next reply (warned when it lifts a cap).
    fn cycle_mode(&mut self) {
        if self.fresh() {
            self.launch_mode = self.launch_mode.next();
            return;
        }
        self.mode = self.mode.next();
        self.mode_touched = true;
        if let Some(c) = self.cap().filter(|c| self.mode.rank() > c.rank()) {
            self.toast(format!("Sending in {} lifts this task's {} cap", self.mode.wire(), c.wire()), false);
        }
    }

    fn moved(&mut self, by: isize) -> Vec<Effect> {
        let o = self.order();
        if o.is_empty() {
            return Vec::new();
        }
        let i = self.index().map_or(0, |i| i.saturating_add_signed(by).min(o.len() - 1));
        self.go_row(o.get(i).cloned())
    }

    pub fn running(&self) -> bool {
        self.open.as_ref().is_some_and(|t| t.running().is_some())
    }

    /// The rows of the open task's feed that open, in order (what j/k move between): its calls and the rows that
    /// hold others, as they're drawn now (ADR-0221).
    pub fn steps(&self) -> Vec<i64> {
        let Some(t) = &self.open else { return Vec::new() };
        let mut keys: Vec<i64> = Vec::new();
        for k in super::draw::transcript(self, t, 200).1.into_iter().flatten() {
            if keys.last() != Some(&k) {
                keys.push(k);
            }
        }
        keys
    }

    fn step(&mut self, by: isize) {
        let st = self.steps();
        if st.is_empty() {
            return;
        }
        let i = self
            .cursor
            .and_then(|c| st.iter().position(|x| *x == c))
            .map_or(st.len() - 1, |i| i.saturating_add_signed(by).min(st.len() - 1));
        self.cursor = Some(st[i]);
    }

    /// A key.
    pub fn key(&mut self, k: KeyEvent) -> Vec<Effect> {
        let fx = self.on_key(k);
        self.settle_box();
        fx
    }

    fn on_key(&mut self, k: KeyEvent) -> Vec<Effect> {
        if ctrl(&k, 'c') {
            return vec![Effect::Quit];
        }
        if let Some(o) = self.overlay.take() {
            return self.overlay_key(o, k);
        }
        if ctrl(&k, 'k') || (k.code == KeyCode::Char(':') && self.focus != Zone::Composer) {
            return self.palette();
        }
        // from the box too; a digit alone answers a question
        if alt(&k)
            && let KeyCode::Char(c @ '1'..='9') = k.code
        {
            self.goto = false;
            let nth = usize::from(u8::try_from(c).unwrap_or(b'1') - b'1');
            return self.task_order().into_iter().nth(nth).map_or_else(Vec::new, |id| self.open_task(id));
        }
        if self.goto && self.focus != Zone::Composer {
            self.goto = false;
            if let KeyCode::Char(c) = k.code {
                return self.go(c);
            }
        }
        // an open search takes every key outside the composer: in the side pane `d` closed it and `s` asked to stop
        // the task while the user thought they were typing; the transcript is what it searches, so the focus goes there
        if self.search.is_some() && self.focus != Zone::Composer {
            if self.focus == Zone::Side {
                self.focus = Zone::Task;
            }
            return self.search_key(k);
        }
        if k.code == KeyCode::BackTab {
            self.cycle_mode();
            return Vec::new();
        }
        if self.focus == Zone::Composer {
            return self.composer_key(k);
        }
        // on Home it goes to the sidebar, as Esc does: the keys can't be on one with the other on the screen
        if k.code == KeyCode::Tab && self.screen.as_deref() != Some(HOME) {
            self.focus = match self.focus {
                Zone::List => Zone::Task,
                Zone::Task if self.side.is_some() => Zone::Side,
                // one zone at a time, the side pane stands in for the task: Tab goes back to it
                Zone::Side if self.hit.narrow => Zone::Task,
                _ => Zone::List,
            };
            return Vec::new();
        }
        match k.code {
            KeyCode::Char('?') => {
                self.overlay = Some(Overlay::Help);
                return Vec::new();
            }
            KeyCode::Char('q') => return vec![Effect::Quit],
            KeyCode::Char('g') => {
                self.goto = true;
                return Vec::new();
            }
            KeyCode::Char('[') => {
                self.resize(-2);
                return Vec::new();
            }
            KeyCode::Char(']') => {
                self.resize(2);
                return Vec::new();
            }
            _ => {}
        }
        if let Some(v) = self.screen.clone() {
            return if v == HOME { self.home_key(k) } else { self.view_key(&v, k) };
        }
        match self.focus {
            Zone::List => self.list_key(k),
            Zone::Task => self.task_key(k),
            Zone::Side => self.side_key(k),
            Zone::Composer => Vec::new(),
        }
    }

    /// The side pane focused: j k ↑ ↓, `PgUp` `PgDn`, g g `Home` and G `End` scroll it (the transcript and its step cursor stay
    /// where they are), Esc h ← go back to the task, `/` searches the transcript; any other key is the task's.
    fn side_key(&mut self, k: KeyEvent) -> Vec<Effect> {
        let page = isize::try_from(self.hit.side_page.max(1)).unwrap_or(10);
        match k.code {
            KeyCode::Char('j') | KeyCode::Down => self.side_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.side_by(-1),
            KeyCode::PageDown => self.side_by(page),
            KeyCode::PageUp => self.side_by(-page),
            KeyCode::Home => self.side_top(),
            KeyCode::Char('G') | KeyCode::End => self.side_end(),
            KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left => self.focus = Zone::Task,
            KeyCode::Char('/') => {
                self.focus = Zone::Task;
                return self.task_key(k);
            }
            _ => return self.task_key(k),
        }
        Vec::new()
    }

    /// The side pane `down` lines further down (up when negative), kept inside what the last frame drew: a `PgUp`
    /// past the top counted on, and as many `PgDn`s went by before the pane moved again.
    fn side_by(&mut self, down: isize) {
        let max = self.hit.side_max.unwrap_or(usize::MAX);
        // the Terminal counts from its end (0 follows its output), the others from their top
        let by = if self.side == Some(Side::Terminal) { -down } else { down };
        self.side_scroll = self.side_scroll.min(max).saturating_add_signed(by).min(max);
    }

    fn side_top(&mut self) {
        self.side_scroll = if self.side == Some(Side::Terminal) { self.hit.side_max.unwrap_or(usize::MAX) } else { 0 };
    }

    fn side_end(&mut self) {
        self.side_scroll = if self.side == Some(Side::Terminal) { 0 } else { self.hit.side_max.unwrap_or(usize::MAX) };
    }

    /// The side pane shows `side` (None: closed), from its top (the Terminal: its end). Closed, the focus it had goes
    /// to the task; opened one zone at a time, it takes the focus, or it would open where nothing shows it.
    fn set_side(&mut self, side: Option<Side>) {
        if side != self.side {
            self.side_scroll = 0;
        }
        self.side = side;
        if side.is_none() && self.focus == Zone::Side {
            self.focus = Zone::Task;
        }
        if side.is_some() && self.hit.narrow {
            self.focus = Zone::Side;
        }
    }

    /// The transcript search's next match (`by` 1) or previous one (-1), wrapping, scrolled into sight a third of the
    /// way down: marking the matches alone left them off screen while the view followed the end.
    fn jump(&mut self, by: isize) {
        let n = self.hit.matches.len();
        if n == 0 {
            return;
        }
        let ni = isize::try_from(n).unwrap_or(isize::MAX);
        let i = match self.search_at {
            None if by > 0 => 0,
            None => n - 1,
            Some(i) => usize::try_from((isize::try_from(i).unwrap_or(0) + by).rem_euclid(ni)).unwrap_or(0),
        };
        self.search_at = Some(i);
        let (line, lines, h) = (self.hit.matches[i], self.hit.lines, self.hit.body_h.max(1));
        let end = (line + h - h / 3).min(lines).max(h.min(lines));
        self.scroll = u16::try_from(lines - end).unwrap_or(u16::MAX);
    }

    /// Enter (or Space again) on an open step cut at its first lines: all of its output. False: there was no cut.
    fn show_all(&mut self) -> bool {
        match (self.cursor, self.open.as_mut()) {
            (Some(c), Some(t)) => t.show_all(c),
            _ => false,
        }
    }

    /// `/` search: the list filters as you type, ↑ ↓ (Ctrl-P Ctrl-N) move between the matches and Enter opens the
    /// highlighted one (the first, when the highlighted row is filtered out); with no match, Enter does nothing. In a
    /// task it marks what matches, and ↓ Ctrl-N Enter (↑ Ctrl-P) scroll to the next (previous) one; Esc closes it.
    fn search_key(&mut self, k: KeyEvent) -> Vec<Effect> {
        let by = match k.code {
            KeyCode::Down => 1,
            KeyCode::Up => -1,
            _ if ctrl(&k, 'n') => 1,
            _ if ctrl(&k, 'p') => -1,
            _ => 0,
        };
        if by != 0 && self.focus == Zone::List {
            let o = self.order();
            if o.is_empty() {
                return Vec::new();
            }
            // a highlighted row the query filtered out counts as the first match
            let i = self.index().unwrap_or(0).saturating_add_signed(by).min(o.len() - 1);
            return self.go_row(o.get(i).cloned());
        }
        if by != 0 && self.focus == Zone::Task {
            self.jump(by);
            return Vec::new();
        }
        match k.code {
            KeyCode::Enter if self.focus == Zone::List => {
                let o = self.task_order();
                let Some(pick) = self.sel.clone().filter(|s| o.contains(s)).or_else(|| o.first().cloned()) else { return Vec::new() };
                self.search = None;
                self.focus = Zone::Task;
                return self.go_row(Some(pick));
            }
            KeyCode::Enter if self.focus == Zone::Task => self.jump(1),
            KeyCode::Esc | KeyCode::Enter => {
                self.search = None;
                self.search_at = None;
            }
            KeyCode::Backspace => {
                if let Some(q) = self.search.as_mut() {
                    q.pop();
                }
                self.search_at = None;
            }
            KeyCode::Char(c) => {
                if let Some(q) = self.search.as_mut() {
                    q.push(c);
                }
                self.search_at = None;
            }
            _ => {}
        }
        Vec::new()
    }

    fn resize(&mut self, by: i16) {
        // one zone at a time the side pane is the whole width: there is no width to change
        if self.focus == Zone::Side && self.hit.narrow {
            return;
        }
        let w = if self.focus == Zone::Side { &mut self.widths.1 } else { &mut self.widths.0 };
        *w = w.saturating_add_signed(by).clamp(20, 90);
    }

    fn go(&mut self, c: char) -> Vec<Effect> {
        if c == 'g' && self.focus == Zone::Side {
            self.side_top();
            return Vec::new();
        }
        if c == 't' {
            self.screen = None;
            self.focus = Zone::List;
            return Vec::new();
        }
        if c == 'o' {
            return self.go_home();
        }
        let Some(v) = self.reg.views.iter().find(|v| v.goto() == Some(c)).map(|v| v.id().to_owned()) else { return Vec::new() };
        self.open_view(&v)
    }

    /// Home, the cursor on the first task that needs you (or on the one it was on, when Home lists it).
    pub fn go_home(&mut self) -> Vec<Effect> {
        self.screen = Some(HOME.to_owned());
        self.new_task = false;
        self.focus = Zone::Task;
        self.search = None;
        let o = self.home_order();
        if self.sel.as_ref().is_some_and(|id| o.contains(id)) {
            return Vec::new();
        }
        o.into_iter().next().map_or_else(Vec::new, |id| self.go_row(Some(id)))
    }

    /// Home: j k move over what it lists, a number answers the question the cursor is on (or merges its pull request),
    /// Enter opens the task; n, s, e and L as in the sidebar, where Esc goes.
    fn home_key(&mut self, k: KeyEvent) -> Vec<Effect> {
        let o = self.home_order();
        let at = self.sel.as_ref().and_then(|id| o.iter().position(|x| x == id));
        let to = |i: usize| o.get(i.min(o.len().saturating_sub(1))).cloned();
        match k.code {
            KeyCode::Down | KeyCode::Char('j') => to(at.map_or(0, |i| i + 1)).map_or_else(Vec::new, |id| self.go_row(Some(id))),
            KeyCode::Up | KeyCode::Char('k') => to(at.unwrap_or(0).saturating_sub(1)).map_or_else(Vec::new, |id| self.go_row(Some(id))),
            KeyCode::Esc | KeyCode::Tab | KeyCode::Char('h') | KeyCode::Left => {
                self.screen = None;
                self.focus = Zone::List;
                Vec::new()
            }
            // the box here starts a task: Home has none of its own to reply to
            KeyCode::Char('n' | 'i') => {
                self.new_task = true;
                self.focus = Zone::Composer;
                Vec::new()
            }
            KeyCode::Char('/') => {
                self.screen = None;
                self.focus = Zone::List;
                self.search = Some(String::new());
                Vec::new()
            }
            // the rest is about the task the cursor is on, so there has to be one
            _ if at.is_none() => Vec::new(),
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                self.screen = None;
                self.focus = Zone::Task;
                Vec::new()
            }
            KeyCode::Char(c @ '1'..='9') => self.home_pick(usize::from(u8::try_from(c).unwrap_or(b'1') - b'1')),
            KeyCode::Char('s') => self.ask_stop(),
            KeyCode::Char(c @ ('e' | 'L')) => {
                let mut fx = if c == 'e' { self.toggle_done() } else { self.toggle_later() };
                // it left Home: the cursor goes to what took its place
                let now = self.home_order();
                if !fx.is_empty() && self.sel.as_ref().is_some_and(|id| !now.contains(id)) && !now.is_empty() {
                    let next = now.get(at.unwrap_or(0).min(now.len() - 1)).cloned();
                    fx.extend(self.go_row(next));
                }
                fx
            }
            _ => Vec::new(),
        }
    }

    /// A number on Home: the answer goes to the question the row carries, by its id, and the card leaves at once.
    fn home_pick(&mut self, i: usize) -> Vec<Effect> {
        let Some(id) = self.sel.clone() else { return Vec::new() };
        let Some(row) = self.tasks.rows.get(&id).cloned() else { return Vec::new() };
        if let Some(ask) = super::home::ask(&row) {
            let Some(text) = ask.options.get(i) else { return Vec::new() };
            if let Some(Value::Object(m)) = self.tasks.rows.get_mut(&id) {
                m.insert("state".into(), json!("running"));
                if let Some(Value::Object(e)) = m.get_mut("ext").and_then(|e| e.get_mut("wisp.runtime")) {
                    e.remove("ask");
                }
            }
            self.toast(format!("Answered: {text}"), false);
            return vec![Effect::Cmd {
                id: "runtime.answer".into(),
                args: json!({ "id": id, "text": text, "askId": ask.id }),
                then: Then::RowSet(id, "Not answered"),
            }];
        }
        if self.merging.contains(&id) {
            return Vec::new();
        }
        match (super::home::to_merge(&row), i) {
            (Some(all), 0) => {
                // ship merges every open one of the task, so the question names them all
                let how = if all.len() == 1 { "It goes" } else { "Each goes" };
                let say = format!(
                    "Merge {}? {how} in as one commit, and the task's worktree is removed unless there's work left in it.",
                    super::home::numbers(&all)
                );
                self.overlay = Some(Overlay::Confirm(say, "ship.merge".into(), json!({ "session": id, "admin": false })));
            }
            (Some(_), 1) => {
                self.screen = None;
                self.focus = Zone::Task;
            }
            _ => {}
        }
        Vec::new()
    }

    pub fn open_view(&mut self, id: &str) -> Vec<Effect> {
        self.screen = Some(id.to_owned());
        self.focus = Zone::Task;
        self.load(id)
    }

    fn load(&mut self, id: &str) -> Vec<Effect> {
        let Some(v) = self.reg.find(id) else { return Vec::new() };
        let r = self.views.entry(id.to_owned()).or_default();
        match v.source() {
            Source::Command { id: cmd, args, .. } => {
                // a source that asks (a file to blame): the answer first, then the load
                if let Some(label) = wisp_tui_api::asks(&args) {
                    let Some(answer) = r.asked.clone() else {
                        self.overlay = Some(Overlay::Ask(id.to_owned(), label, String::new()));
                        return Vec::new();
                    };
                    r.loading = true;
                    let args = wisp_tui_api::fill_asked(&args, &answer, &self.cwd);
                    return vec![Effect::Cmd { id: cmd, args, then: Then::View(id.to_owned()) }];
                }
                r.loading = true;
                let args = wisp_tui_api::fill_asked(&args, "", &self.cwd);
                vec![Effect::Cmd { id: cmd, args, then: Then::View(id.to_owned()) }]
            }
            // a topic view is fed by the loop's watch of it
            Source::Topic { .. } => Vec::new(),
        }
    }

    fn view_key(&mut self, id: &str, k: KeyEvent) -> Vec<Effect> {
        let Some(v) = self.reg.find(id) else { return Vec::new() };
        let r = self.views.entry(id.to_owned()).or_default();
        let n = r.rows.len();
        match k.code {
            KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left => {
                self.screen = None;
                self.focus = Zone::List;
            }
            KeyCode::Down | KeyCode::Char('j') => r.sel = (r.sel + 1).min(n.saturating_sub(1)),
            KeyCode::Up | KeyCode::Char('k') => r.sel = r.sel.saturating_sub(1),
            KeyCode::Char('r') => return self.load(id),
            // a view that asked for something (a file to blame): ask again
            KeyCode::Char('A') if matches!(v.source(), Source::Command { ref args, .. } if wisp_tui_api::asks(args).is_some()) => {
                let label = match v.source() {
                    Source::Command { args, .. } => wisp_tui_api::asks(&args).unwrap_or_default(),
                    Source::Topic { .. } => String::new(),
                };
                let had = r.asked.clone().unwrap_or_default();
                self.overlay = Some(Overlay::Ask(id.to_owned(), label, had));
                return Vec::new();
            }
            KeyCode::Char(c) => {
                let Some(a) = v.actions().into_iter().find(|a| a.key == c) else { return Vec::new() };
                // an action that reads its row needs one; one that doesn't (a new member) works on an empty table
                let reads_row = a.args.to_string().contains("{/");
                let row = match r.rows.get(r.sel).cloned() {
                    Some(row) => row,
                    None if !reads_row => Value::Null,
                    None => return Vec::new(),
                };
                {
                    let args = wisp_tui_api::fill(&a.args, &row);
                    if let Some(label) = wisp_tui_api::asks(&args) {
                        self.overlay = Some(Overlay::AskAct(label, a.command, args, String::new()));
                        return Vec::new();
                    }
                    if a.confirm {
                        self.overlay = Some(Overlay::Confirm(
                            format!(
                                "{} {}?",
                                a.label,
                                wisp_tui_api::cell(&row, &v.columns().first().map(|c| c.pointer.clone()).unwrap_or_default())
                            ),
                            a.command,
                            args,
                        ));
                        return Vec::new();
                    }
                    return vec![Effect::Cmd { id: a.command, args, then: Then::View(id.to_owned()) }];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn list_key(&mut self, k: KeyEvent) -> Vec<Effect> {
        if let Some(h) = self.head
            && matches!(k.code, KeyCode::Enter | KeyCode::Char('l' | ' ') | KeyCode::Right)
        {
            self.fold(h);
            return Vec::new();
        }
        match k.code {
            KeyCode::Up if k.modifiers.contains(KeyModifiers::ALT) => self.reorder_sel(OrderOp::Up),
            KeyCode::Down if k.modifiers.contains(KeyModifiers::ALT) => self.reorder_sel(OrderOp::Down),
            KeyCode::Char('K') => self.reorder_sel(OrderOp::Up),
            KeyCode::Char('J') => self.reorder_sel(OrderOp::Down),
            KeyCode::Char('T') => self.reorder_sel(OrderOp::Top),
            KeyCode::Char('U') => self.reorder_sel(OrderOp::Reset),
            KeyCode::Down | KeyCode::Char('j') => self.moved(1),
            KeyCode::Up | KeyCode::Char('k') => self.moved(-1),
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                self.focus = Zone::Task;
                Vec::new()
            }
            // i writes to the selected task; with none there is nothing to reply to, so it starts one, as n does
            KeyCode::Char('i') => {
                self.new_task = self.sel.is_none();
                self.focus = Zone::Composer;
                Vec::new()
            }
            KeyCode::Char('n') => {
                self.new_task = true;
                self.focus = Zone::Composer;
                Vec::new()
            }
            KeyCode::Char('/') => {
                self.search = Some(String::new());
                Vec::new()
            }
            KeyCode::Char('s') => self.ask_stop(),
            KeyCode::Char('e') => self.toggle_done(),
            KeyCode::Char('L') => self.toggle_later(),
            _ => Vec::new(),
        }
    }

    /// The tasks a move of `id` goes among: the ones under its heading in its section, as they're drawn. A step over one
    /// in another project would change nothing you see.
    fn beside(&self, id: &str) -> Vec<String> {
        let Some(row) = self.tasks.rows.get(id) else { return Vec::new() };
        let sec = Section::of(row);
        let head = self.head_of(sec, row);
        let all = self.tasks.ordered(self.project.as_deref()).into_iter();
        all.filter(|(s, _, t)| *s == sec && self.head_of(*s, t) == head).map(|(_, x, _)| x.clone()).collect()
    }

    /// Reorder the selected task within its orderable section (`Needs you`, `Working`, `Scheduled`, `For later`).
    /// `Done` and `Archived` ignore manual order.
    fn reorder_sel(&mut self, op: OrderOp) -> Vec<Effect> {
        let Some(id) = self.sel.clone() else { return Vec::new() };
        let Some(row) = self.tasks.rows.get(&id) else { return Vec::new() };
        let sec = Section::of(row);
        if !sec.is_orderable() {
            return Vec::new();
        }
        let sec_ids = self.beside(&id);
        let live: BTreeSet<String> =
            self.tasks.ordered(None).into_iter().filter(|(s, _, _)| s.is_orderable()).map(|(_, tid, _)| tid.clone()).collect();
        let before = self.tasks.order.clone();
        let next = match op {
            OrderOp::Top => move_to_top(&before, &id, Some(&live)),
            OrderOp::Up => move_step(&before, &sec_ids, &id, -1, Some(&live)),
            OrderOp::Down => move_step(&before, &sec_ids, &id, 1, Some(&live)),
            OrderOp::Reset => reset_order(&before, &id, Some(&live)),
        };
        if next == before {
            return Vec::new();
        }
        self.tasks.order.clone_from(&next);
        vec![Effect::Cmd { id: "settings.set".into(), args: json!({ "key": TASK_ORDER, "value": next }), then: Then::OrderSet(before) }]
    }

    /// The selected task has a turn running: its transcript says so, or (not loaded yet) its row.
    fn sel_running(&self) -> bool {
        let Some(id) = &self.sel else { return false };
        let open = self.open.as_ref().filter(|t| t.task == *id);
        open.is_some_and(|t| t.running().is_some()) || self.tasks.rows.get(id).is_some_and(|t| s(t, "state") == "running")
    }

    /// `s` or `/stop`: a stop ends the whole run, so it asks first, and only a running task has one to end. Esc
    /// stopped it too, and Esc is how you go back: one key pressed to leave a pane killed the task.
    fn ask_stop(&mut self) -> Vec<Effect> {
        let Some(id) = self.sel.clone().filter(|id| !self.stopping.contains(id)) else { return Vec::new() };
        if !self.sel_running() {
            return Vec::new();
        }
        let title =
            self.tasks.rows.get(&id).map(|t| s(t, "title").to_owned()).filter(|t| !t.is_empty()).unwrap_or_else(|| "this task".into());
        self.overlay = Some(Overlay::Confirm(format!("Stop {title}?"), "runtime.stop".into(), json!({ "id": id })));
        Vec::new()
    }

    /// `L`: Save for later, or back from it, as the app's. Only a task that isn't working can wait: the server keeps the
    /// mark on a working one too, but its row stays where it is, so the key would seem to do nothing.
    fn toggle_later(&mut self) -> Vec<Effect> {
        let Some(id) = self.sel.clone().filter(|id| !id.starts_with("local-")) else { return Vec::new() };
        let Some(row) = self.tasks.rows.get(&id) else { return Vec::new() };
        if self.sel_running() || !matches!(s(row, "state"), "review" | "done") {
            self.toast("Only a finished task can be saved for later", true);
            return Vec::new();
        }
        let on = !super::sections::truthy(row, "forLater");
        if let Some(Value::Object(m)) = self.tasks.rows.get_mut(&id) {
            if on {
                m.insert("forLater".into(), json!({ "at": self.now.max(1) }));
            } else {
                m.remove("forLater");
            }
        }
        self.toast(if on { "Saved for later · L brings it back" } else { "Back from later" }, false);
        let then = Then::RowSet(id.clone(), if on { "Not saved for later" } else { "Not brought back" });
        vec![Effect::Cmd { id: "runtime.forLater".into(), args: json!({ "id": id, "forLater": on }), then }]
    }

    /// `e`: Settle, or Reopen a settled task, as the GUI's `E` (shell-list's toggleDone). The row moves at once (Done
    /// takes it out of For later, as the server does) and goes back if the server refuses. A task still working can't
    /// be marked done: it says so and sends nothing.
    fn toggle_done(&mut self) -> Vec<Effect> {
        let Some(id) = self.sel.clone().filter(|id| !id.starts_with("local-")) else { return Vec::new() };
        let Some(row) = self.tasks.rows.get(&id) else { return Vec::new() };
        if self.sel_running() || matches!(s(row, "state"), "running" | "starting" | "queued" | "waiting" | "asking") {
            self.toast("Still working: stop it first (s)", true);
            return Vec::new();
        }
        let before = row.clone();
        let next = if s(row, "state") == "done" { "review" } else { "done" };
        if let Some(Value::Object(m)) = self.tasks.rows.get_mut(&id) {
            m.insert("state".into(), json!(next));
            m.remove("forLater");
        }
        self.toast(if next == "done" { "Settled · e reopens it" } else { "Reopened" }, false);
        vec![Effect::Cmd { id: "runtime.setState".into(), args: json!({ "id": id, "state": next }), then: Then::StateSet(id, before) }]
    }

    /// The stop, confirmed: one on its way per task.
    fn stop(&mut self, id: String) -> Vec<Effect> {
        if self.stopping.contains(&id) {
            return Vec::new();
        }
        self.stopping.push(id.clone());
        vec![Effect::Cmd { id: "runtime.stop".into(), args: json!({ "id": id }), then: Then::Stopped(id) }]
    }

    /// The answer to the open ask, naming it (`askId`): a setup card is answered only that way, and an answer to a
    /// question since answered or replaced is refused instead of landing on the next one.
    fn answer(&mut self, text: &str) -> Vec<Effect> {
        let Some(ask) = self.open.as_ref().and_then(Transcript::ask) else { return Vec::new() };
        let id = self.sel.clone().unwrap_or_default();
        vec![Effect::Cmd { id: "runtime.answer".into(), args: json!({ "id": id, "text": text, "askId": ask.id }), then: Then::Answered }]
    }

    /// y a n on an approval: its own Allow / Always / Deny. On a question they're no answer (they fall through).
    fn approve(&mut self, word: &str) -> Vec<Effect> {
        let pick = self
            .open
            .as_ref()
            .and_then(Transcript::ask)
            .filter(super::model::Ask::is_approval)
            .and_then(|a| a.option(word).map(str::to_owned));
        pick.map_or_else(Vec::new, |o| self.answer(&o))
    }

    fn task_key(&mut self, k: KeyEvent) -> Vec<Effect> {
        let ask = self.open.as_ref().and_then(Transcript::ask);
        let approval = ask.as_ref().is_some_and(super::model::Ask::is_approval);
        match k.code {
            KeyCode::Char(c @ '1'..='9') if ask.is_some() => {
                let opts = ask.map(|a| a.options).unwrap_or_default();
                let i = usize::from(u8::try_from(c).unwrap_or(b'1') - b'1');
                opts.get(i).cloned().map_or_else(Vec::new, |o| self.answer(&o))
            }
            // the last answer's question block, still unanswered: its option's reply goes as the follow-up
            KeyCode::Char(c @ '1'..='9') if self.sel.is_some() && !self.running() => {
                let opts = self.open.as_ref().map(Transcript::block_options).unwrap_or_default();
                let i = usize::from(u8::try_from(c).unwrap_or(b'1') - b'1');
                let Some(text) = opts.get(i).cloned() else { return Vec::new() };
                let local = self.local();
                let task = self.sel.clone().unwrap_or_default();
                self.sending.push(Sending { local: local.clone(), task, text: text.clone(), attachments: Vec::new() });
                let mode = self.mode_touched.then_some(self.mode);
                vec![Effect::Send { task: self.sel.clone(), text, attachments: Vec::new(), mode, queue: false, local, agent: None }]
            }
            KeyCode::Char('y') if approval => self.approve("allow"),
            KeyCode::Char('a') if approval => self.approve("always"),
            KeyCode::Char('n') if approval => self.approve("deny"),
            KeyCode::Char('i') | KeyCode::Enter => {
                // Enter on an open step cut at its first lines shows the rest; anywhere else it writes
                if k.code == KeyCode::Enter && self.show_all() {
                    return Vec::new();
                }
                if self.sel.is_some() {
                    self.new_task = false;
                    self.focus = Zone::Composer;
                }
                Vec::new()
            }
            KeyCode::Up if k.modifiers.contains(KeyModifiers::ALT) => self.reorder_sel(OrderOp::Up),
            KeyCode::Down if k.modifiers.contains(KeyModifiers::ALT) => self.reorder_sel(OrderOp::Down),
            KeyCode::Char('j') | KeyCode::Down => {
                self.step(1);
                Vec::new()
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.step(-1);
                Vec::new()
            }
            // o: Open in <harness> (v1's Take over): the terminal goes to `wisp open <task>` until it's done
            KeyCode::Char('o') => {
                self.sel.clone().filter(|id| !id.starts_with("local-")).map_or_else(Vec::new, |id| vec![Effect::OpenIn(id)])
            }
            KeyCode::Char(' ') => {
                // Space opens a step, again shows all of an output it cut, and then closes it
                if let (Some(c), Some(t)) = (self.cursor, self.open.as_mut())
                    && !t.show_all(c)
                {
                    t.toggle(c);
                }
                Vec::new()
            }
            // what went into the first request (ADR-0208), as the GUI's chip under it opens
            KeyCode::Char('c') if self.open.is_some() => {
                self.help_scroll = 0;
                self.overlay = Some(Overlay::Context);
                Vec::new()
            }
            KeyCode::Char('d') => {
                self.set_side(if self.side == Some(Side::Changes) { None } else { Some(Side::Changes) });
                Vec::new()
            }
            // t: the Thread pane (its Notes and health), as the GUI's Thread tab; again: close it
            KeyCode::Char('t') => {
                self.set_side(if self.side == Some(Side::Thread) { None } else { Some(Side::Thread) });
                Vec::new()
            }
            KeyCode::Char('p') if self.side.is_some() => {
                self.set_side(self.side.map(Side::next));
                Vec::new()
            }
            KeyCode::Char('s') => self.ask_stop(),
            KeyCode::Char('e') => self.toggle_done(),
            KeyCode::Char('L') => self.toggle_later(),
            KeyCode::Char('T') => self.reorder_sel(OrderOp::Top),
            KeyCode::Char('U') => self.reorder_sel(OrderOp::Reset),
            // Esc only ever goes back: stopping is `s`, and it asks
            KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left => {
                self.focus = Zone::List;
                Vec::new()
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_add(10);
                Vec::new()
            }
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_sub(10);
                Vec::new()
            }
            KeyCode::Char('G') | KeyCode::End => {
                self.scroll = 0;
                Vec::new()
            }
            KeyCode::Char('/') => {
                self.search = Some(String::new());
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn composer_key(&mut self, k: KeyEvent) -> Vec<Effect> {
        let newline = k.code == KeyCode::Enter && (alt(&k) || k.modifiers.contains(KeyModifiers::SHIFT)) || ctrl(&k, 'j');
        if newline {
            self.composer.newline();
            return Vec::new();
        }
        if ctrl(&k, 'a') && self.new_task {
            self.launch_agent = next_agent(&self.agents, &self.launch_agent);
            return Vec::new();
        }
        if ctrl(&k, 'e') {
            // the editor gets every collapsed paste put back: a `[pasted 40 lines]` token saved back lost the paste
            return vec![Effect::Editor(self.composer.expanded())];
        }
        if ctrl(&k, 's') {
            return self.send_now();
        }
        if alt(&k) && k.code == KeyCode::Char('q') {
            self.queue_open = if self.queue_open == self.sel { None } else { self.sel.clone() };
            return Vec::new();
        }
        if alt(&k) && matches!(k.code, KeyCode::Up | KeyCode::Down) {
            return self.reorder(if k.code == KeyCode::Up { -1 } else { 1 });
        }
        match k.code {
            KeyCode::Enter => return self.send(),
            // Esc leaves the composer, a turn running or not: stopping is `s` (or /stop), and it asks
            KeyCode::Esc => {
                // over Home or a view, that page comes back
                self.focus = if self.new_task && self.screen.is_none() { Zone::List } else { Zone::Task };
                self.new_task = false;
            }
            // to the sidebar, so the page over it goes: the keys can't be on one with the other on the screen
            KeyCode::Tab => (self.focus, self.screen) = (Zone::List, None),
            KeyCode::Backspace => self.composer.backspace(),
            KeyCode::Left => self.composer.left(),
            KeyCode::Right => self.composer.right(),
            KeyCode::Up => self.composer.up(),
            KeyCode::Down => self.composer.down(),
            KeyCode::Char(c) => match self.composer.char(c) {
                Edit::At => return self.picker(For::At),
                Edit::Slash => return self.picker(For::Slash),
                Edit::Typed if self.new_task => return self.warm_sandbox(),
                Edit::Typed => {}
            },
            _ => {}
        }
        Vec::new()
    }

    /// The queued follow-ups as the session has them (whole items, for `runtime.queue.edit`).
    fn queue_items(&self) -> Vec<Value> {
        self.open.as_ref().and_then(|t| t.session().get("queue").and_then(Value::as_array).cloned()).unwrap_or_default()
    }

    fn reorder(&mut self, by: isize) -> Vec<Effect> {
        let mut items = self.queue_items();
        if items.len() < 2 {
            return Vec::new();
        }
        // the last one moves (the one just queued), the way the GUI's drag does it
        let from = items.len() - 1;
        // it's moved in sight
        self.queue_open.clone_from(&self.sel);
        let to = from.saturating_add_signed(by).min(items.len() - 1);
        let it = items.remove(from);
        items.insert(to, it);
        let id = self.sel.clone().unwrap_or_default();
        vec![Effect::Cmd { id: "runtime.queue.edit".into(), args: json!({ "id": id, "items": items }), then: Then::Nothing }]
    }

    fn send_now(&mut self) -> Vec<Effect> {
        let Some(first) = self.queue_items().into_iter().next() else { return Vec::new() };
        let id = self.sel.clone().unwrap_or_default();
        vec![Effect::Cmd { id: "runtime.queue.sendNow".into(), args: json!({ "id": id, "itemId": first["id"] }), then: Then::Nothing }]
    }

    /// Enter in the composer: a new task, a follow-up (queued while a turn runs), or a `/` command.
    fn send(&mut self) -> Vec<Effect> {
        if !self.fresh() && self.sel.as_ref().is_some_and(|id| id.starts_with("local-")) {
            // it has no id to send to yet: what's written stays, and is the real one's a moment later
            self.toast("It's still starting. Send this in a moment", false);
            return Vec::new();
        }
        let attachments = self.composer.attachments.clone();
        let text = self.composer.take();
        if text.is_empty() {
            return Vec::new();
        }
        let task = if self.new_task { None } else { self.sel.clone() };
        if let Some(rest) = text.strip_prefix('/')
            && let Some(fx) = self.slash(rest, task.as_deref())
        {
            return fx;
        }
        let local = self.local();
        if task.is_none() {
            // the new task shows at once, at the top, selected; the real one replaces it
            self.tasks.rows.insert(
                local.clone(),
                json!({ "id": local, "title": text.lines().next().unwrap_or_default(), "state": "starting", "mode": self.launch_mode.wire(), "updated_at": i64::MAX }),
            );
            let fx = self.select(Some(local.clone()));
            drop(fx);
            self.new_task = false;
            self.screen = None;
            self.focus = Zone::Task;
        } else {
            let task = task.clone().unwrap_or_default();
            self.sending.push(Sending { local: local.clone(), task, text: text.clone(), attachments: attachments.clone() });
        }
        let queue = self.running();
        let agent = if task.is_none() && !self.launch_agent.is_empty() { Some(self.launch_agent.clone()) } else { None };
        let mode = if task.is_none() { Some(self.launch_mode) } else { self.mode_touched.then_some(self.mode) };
        vec![Effect::Send { task, text, attachments, mode, queue, local, agent }]
    }

    /// `/sandbox [@destination] what to do` on New task: a sandbox of its own (ADR-0192: wisp.sandbox reads the
    /// @destination, as from every frontend); the task shows in the list once it started there.
    fn start_sandbox(&mut self, args: &str) -> Vec<Effect> {
        if args.is_empty() {
            return self.sandbox_palette();
        }
        if args.starts_with('@') && !args.trim_start_matches('@').contains(char::is_whitespace) {
            self.toast("/sandbox [@destination] what the task is", true);
            return Vec::new();
        }
        self.n += 1;
        let mut a = json!({ "id": format!("tui-{:x}-{}", self.now, self.n), "prompt": args });
        let cwd = self.launch_cwd();
        if !cwd.is_empty() {
            a["cwd"] = json!(cwd);
        }
        if !self.launch_agent.is_empty() {
            a["agent"] = json!(self.launch_agent);
        }
        if let Some(d) = self.sandbox.destination_for(args) {
            a["destination"] = json!(d);
        }
        self.toast("Preparing the sandbox…", false);
        vec![Effect::Cmd { id: "sandbox.start".into(), args: a, then: Then::Nothing }]
    }

    /// New task's box says `/sandbox <what>`: a sandbox made while it's typed (ADR-0202, with `sandbox.makeAhead` on),
    /// asked for on the first key and at most every 30 s for the same folder and destination.
    fn warm_sandbox(&mut self) -> Vec<Effect> {
        let text = self.composer.text();
        let Some(prompt) = text.trim_start().strip_prefix("/sandbox ").map(str::trim_start).filter(|p| !p.is_empty()) else {
            return Vec::new();
        };
        let named = prompt.strip_prefix('@').and_then(|r| r.split_once(char::is_whitespace)).map(|(d, _)| d.to_owned());
        let destination = named.or_else(|| self.sandbox.destination_for(prompt));
        let cwd = self.launch_cwd();
        let key = format!("{cwd}\u{0}{}", destination.as_deref().unwrap_or_default());
        if key == self.warmed.0 && self.now - self.warmed.1 < 30_000 {
            return Vec::new();
        }
        self.warmed = (key, self.now);
        let mut a = json!({});
        if !cwd.is_empty() {
            a["cwd"] = json!(cwd);
        }
        if let Some(d) = destination {
            a["destination"] = json!(d);
        }
        vec![Effect::Cmd { id: "sandbox.warm".into(), args: a, then: Then::Nothing }]
    }

    /// `/btw …`, `/fork`, `/rewind`, `/stop`, or `/<catalogue command> [json args]` (the open task's id by default).
    fn slash(&mut self, rest: &str, task: Option<&str>) -> Option<Vec<Effect>> {
        let (word, args) = rest.split_once(char::is_whitespace).map_or((rest, ""), |(w, a)| (w, a.trim()));
        let id = task.unwrap_or_default();
        let fx = match word {
            // runtime.btw reads `question` (BtwArgs): `text` was refused every time. It needs a task to ask on
            "btw" => {
                if task.is_none() {
                    self.toast("Open a task to ask it on the side", true);
                    return Some(Vec::new());
                }
                if args.is_empty() {
                    self.toast("/btw needs a question", true);
                    return Some(Vec::new());
                }
                Effect::Cmd { id: "runtime.btw".into(), args: json!({ "id": id, "question": args }), then: Then::Btw(id.to_owned()) }
            }
            "sandbox" if task.is_none() => return Some(self.start_sandbox(args)),
            "fork" => Effect::Cmd { id: "runtime.fork".into(), args: json!({ "id": id }), then: Then::Forked(task.map(str::to_owned)) },
            "rewind" => return Some(self.rewind(args, task)),
            "stop" => return Some(self.ask_stop()),
            "help" => {
                self.overlay = Some(Overlay::Help);
                return Some(Vec::new());
            }
            _ if super::commands::parse(&self.cat, &format!("/{rest}"), task).is_some() => {
                match super::commands::parse(&self.cat, &format!("/{rest}"), task) {
                    Some(Ok((cmd, a))) => Effect::Cmd { id: cmd, args: a, then: Then::Nothing },
                    Some(Err(why)) => {
                        // the line stays in the box to fix
                        self.toast(why, true);
                        return Some(Vec::new());
                    }
                    None => return None,
                }
            }
            w if self.catalogue.iter().any(|(c, _)| c == w) => {
                let a = serde_json::from_str::<Value>(args)
                    .unwrap_or_else(|_| if args.is_empty() { json!({ "id": id }) } else { json!({ "id": id, "text": args }) });
                Effect::Cmd { id: w.to_owned(), args: a, then: Then::Nothing }
            }
            _ => return None,
        };
        Some(vec![fx])
    }

    /// Ctrl-K: Go to, over everything; `/task`, `/machine` and `/project` narrow it to one kind (owner, 2026-12-07: one
    /// shortcut switches tasks, machines and projects). The machines load the first time.
    fn palette(&mut self) -> Vec<Effect> {
        let tasks: Vec<Item> = self
            .task_order()
            .into_iter()
            .map(|id| Item { label: s(&self.tasks.rows[&id], "title").to_owned(), kind: "task".into(), pick: Pick::OpenTask(id) })
            .collect();
        let mut items = tasks.clone();
        if let Some(id) = self.sel.as_deref()
            && let Some(row) = self.tasks.rows.get(id)
            && Section::of(row).is_orderable()
        {
            let sec_ids = self.beside(id);
            let pos = sec_ids.iter().position(|x| x.as_str() == id);
            if pos.is_some_and(|i| i > 0) {
                items.push(Item { label: "Move task to top".into(), kind: "order".into(), pick: Pick::TaskOrder(OrderOp::Top) });
                items.push(Item { label: "Move task up".into(), kind: "order".into(), pick: Pick::TaskOrder(OrderOp::Up) });
            }
            if pos.is_some_and(|i| i + 1 < sec_ids.len()) {
                items.push(Item { label: "Move task down".into(), kind: "order".into(), pick: Pick::TaskOrder(OrderOp::Down) });
            }
            if self.tasks.order.iter().any(|x| x == id) {
                items.push(Item { label: "Reset task order".into(), kind: "order".into(), pick: Pick::TaskOrder(OrderOp::Reset) });
            }
        }
        items.push(Item { label: "Home".into(), kind: "view".into(), pick: Pick::View(HOME.into()) });
        items.extend(self.reg.views.iter().map(|v| Item {
            label: v.title().to_owned(),
            kind: "view".into(),
            pick: Pick::View(v.id().to_owned()),
        }));
        items.extend(super::commands::items(&self.cat, false));
        if let Some(rows) = self.views.get("settings") {
            items.extend(rows.rows.iter().map(|r| Item {
                label: s(r, "key").to_owned(),
                kind: "setting".into(),
                pick: Pick::Setting(s(r, "key").to_owned()),
            }));
        }
        let scopes = vec![
            Scope { word: "task".into(), hint: "go to a task".into(), items: tasks },
            Scope { word: "machine".into(), hint: "switch computer".into(), items: self.machine_items() },
            Scope { word: "project".into(), hint: "show one project".into(), items: self.project_items() },
            Scope { word: "sandbox".into(), hint: "where a sandbox runs".into(), items: self.sandbox.items() },
        ];
        self.overlay = Some(Overlay::Palette(Palette::new("Go to", items).scoped(scopes), For::Everything));
        let mut fx = Vec::new();
        if self.machines.is_none() {
            fx.push(Effect::Cmd { id: "machines.list".into(), args: json!({}), then: Then::Machines });
        }
        // once (it asks the grid); `/sandbox` alone asks again, so a destination added since shows there
        if !self.sandbox.loaded {
            fx.push(Effect::Cmd { id: "sandbox.info".into(), args: json!({}), then: Then::SandboxInfo });
        }
        fx
    }

    /// `/sandbox` alone in New task's box: Go to, on where a sandbox runs, asked afresh.
    fn sandbox_palette(&mut self) -> Vec<Effect> {
        let mut fx = self.palette();
        if let Some(Overlay::Palette(p, _)) = &mut self.overlay {
            p.query = "/sandbox ".into();
            p.sel = 0;
        }
        if self.sandbox.loaded {
            fx.push(Effect::Cmd { id: "sandbox.info".into(), args: json!({}), then: Then::SandboxInfo });
        }
        fx
    }

    /// The `/sandbox` scope's rows, again (its answer came while the palette was open).
    fn sandbox_items_now(&mut self) {
        let items = self.sandbox.items();
        if let Some(Overlay::Palette(p, For::Everything)) = &mut self.overlay
            && let Some(sc) = p.scopes.iter_mut().find(|sc| sc.word == "sandbox")
        {
            sc.items = items;
        }
    }

    /// `/machine`'s rows: All computers, this computer, then the others, the one the TUI is on marked.
    fn machine_items(&self) -> Vec<Item> {
        let on = self.machine.as_ref().map(|m| m.0.as_str());
        let now = |here: bool, other: String| if here { "● here now".to_owned() } else { other };
        let linked = self.linked().len();
        let all = Item {
            label: "All computers".into(),
            kind: now(self.all, format!("{} computer{}", linked + 1, if linked == 0 { "" } else { "s" })),
            pick: Pick::AllComputers,
        };
        let here =
            Item { label: "This computer".into(), kind: now(!self.all && on.is_none(), "machine".into()), pick: Pick::Machine(None) };
        let others = self.machines.iter().flatten().map(|m| Item {
            label: m.name.clone(),
            kind: now(!self.all && on == Some(m.id.as_str()), if m.state.is_empty() { "machine".into() } else { m.state.clone() }),
            pick: Pick::Machine(Some(m.id.clone())),
        });
        [all, here].into_iter().chain(others).collect()
    }

    /// The machines this wisp has a live link to: what All computers follows, as the app does (`followMachines`).
    pub fn linked(&self) -> Vec<String> {
        self.machines.iter().flatten().filter(|m| m.linked).map(|m| m.id.clone()).collect()
    }

    /// A machine's name, from its id (as typed until `machines.list` says).
    pub fn machine_name(&self, id: &str) -> String {
        let listed = self.machines.iter().flatten().find(|m| m.id == id).map(|m| m.name.clone());
        let on = || self.machine.as_ref().filter(|m| m.0 == id).map(|m| m.1.clone());
        listed.or_else(on).unwrap_or_else(|| id.to_owned())
    }

    /// The machine task `id` runs on (None: this computer): All computers' row says, else the one the TUI is on.
    pub fn machine_of(&self, id: &str) -> Option<String> {
        if self.all { self.tasks.on.get(id).cloned() } else { self.machine.as_ref().map(|m| m.0.clone()) }
    }

    /// `/project`'s rows: All projects, then each, with how many of its tasks need you.
    fn project_items(&self) -> Vec<Item> {
        let needs = |p: Option<&str>| self.tasks.ordered(p).into_iter().filter(|(sec, _, _)| *sec == Section::NeedsYou).count();
        let kind = |p: Option<&str>| {
            let n = needs(p);
            let now = if self.project.as_deref() == p { "● " } else { "" };
            if n > 0 {
                format!("{now}{n} need you")
            } else if now.is_empty() {
                "project".into()
            } else {
                "● shown".into()
            }
        };
        let all = Item { label: "All projects".into(), kind: kind(None), pick: Pick::Project(None) };
        let each =
            self.tasks.projects.names().into_iter().map(|p| Item { label: p.clone(), kind: kind(Some(&p)), pick: Pick::Project(Some(p)) });
        std::iter::once(all).chain(each).collect()
    }

    /// The list empties for another one: its rows, project and cursor are the old list's.
    fn new_list(&mut self) -> Vec<Effect> {
        self.project = None;
        self.tasks = Tasks::default();
        self.head = None;
        self.screen = None;
        self.focus = Zone::List;
        self.select(None)
    }

    /// A machine picked: the TUI moves there (the list empties until that machine's comes).
    fn move_to_machine(&mut self, id: Option<String>) -> Vec<Effect> {
        let now = self.machine.as_ref().map(|m| m.0.clone());
        if id == now && !self.all {
            return Vec::new();
        }
        let name = id.as_deref().map(|id| self.machine_name(id));
        self.machine = id.clone().zip(name.clone());
        self.all = false;
        self.toast(format!("On {}", name.as_deref().unwrap_or("this computer")), false);
        let mut fx = self.new_list();
        fx.push(Effect::Machine(id));
        fx
    }

    /// All computers: this computer's list and every linked machine's, in one (the app's All computers). Commands on a
    /// task go to the machine it runs on; a new task starts here.
    fn move_to_all(&mut self) -> Vec<Effect> {
        if self.all {
            return Vec::new();
        }
        self.all = true;
        self.machine = None;
        self.toast("On all computers", false);
        let mut fx = self.new_list();
        fx.push(Effect::Machine(None));
        fx.push(Effect::Follow(self.linked()));
        fx
    }

    /// A project picked: the sidebar shows its tasks alone (None: all of them), the cursor on one of them.
    fn show_project(&mut self, id: Option<String>) -> Vec<Effect> {
        self.project = id;
        self.screen = None;
        self.focus = Zone::List;
        let o = self.order();
        if self.cur().is_some_and(|c| o.contains(&c)) {
            return Vec::new();
        }
        let first = self.task_order().first().cloned();
        self.head = None;
        if first.is_none() {
            return self.select(None);
        }
        self.go_row(first)
    }

    /// The machines came: kept for `/machine`, and an open palette shows them. On All computers, the linked ones are
    /// followed (again: one linked or unlinked since).
    fn machines_came(&mut self, v: &Value) -> Vec<Effect> {
        let was = self.linked();
        let list: Vec<Machine> = v
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| {
                let id = s(m, "id").to_owned();
                let name = machine_name(m, &id);
                Machine { id, name, state: s(m, "state").to_owned(), linked: !s(m, "peer").is_empty() }
            })
            .collect();
        self.machines = Some(list);
        // `--on box` named it as typed: its id and name now
        if let Some(m) = self
            .machine
            .as_ref()
            .and_then(|(id, _)| self.machines.iter().flatten().find(|m| m.id == *id || m.name == *id))
            .map(|m| (m.id.clone(), m.name.clone()))
        {
            self.machine = Some(m);
        }
        let items = self.machine_items();
        if let Some(Overlay::Palette(p, For::Everything)) = &mut self.overlay
            && let Some(sc) = p.scopes.iter_mut().find(|sc| sc.word == "machine")
        {
            sc.items = items;
        }
        let now = self.linked();
        if self.all && now != was { vec![Effect::Follow(now)] } else { Vec::new() }
    }

    /// Where a new task runs: the shown project's folder, else (on another machine, where this folder means nothing)
    /// that machine's default, else the folder the TUI was started in. A new task starts on the TUI's own machine (on
    /// All computers: this one), so only that machine's folder for the project counts.
    pub fn launch_cwd(&self) -> String {
        let project = self.project.as_ref().and_then(|p| self.tasks.projects.list.iter().find(|x| x.id == *p && x.on.is_empty()));
        match (project, &self.machine) {
            (Some(p), _) if !p.path.is_empty() => p.path.clone(),
            (_, Some(_)) => String::new(),
            _ => self.cwd.clone(),
        }
    }

    fn picker(&mut self, f: For) -> Vec<Effect> {
        let items: Vec<Item> = if f == For::Slash {
            ["btw", "fork", "rewind", "stop", "sandbox", "help"]
                .iter()
                .map(|c| Item { label: (*c).to_owned(), kind: "wisp".into(), pick: Pick::Insert(format!("/{c} ")) })
                .chain(super::commands::items(&self.cat, true))
                .collect()
        } else {
            let mut v: Vec<Item> = self
                .task_order()
                .into_iter()
                .map(|id| Item {
                    label: s(&self.tasks.rows[&id], "title").to_owned(),
                    kind: "task".into(),
                    pick: Pick::Insert(format!("@[{}](task:{id}) ", s(&self.tasks.rows[&id], "title"))),
                })
                .collect();
            v.extend(self.mentions.values().flatten().cloned());
            v
        };
        self.overlay = Some(Overlay::Palette(Palette::new(if f == For::Slash { "Command" } else { "Mention" }, items), f));
        let mut fx = Vec::new();
        if f == For::Slash && self.catalogue.is_empty() {
            fx.push(Effect::Cmd { id: "cli.catalogue".into(), args: json!({}), then: Then::Catalogue });
        }
        if f == For::At && self.mentions.is_empty() {
            for (cmd, kind) in [("crew.list", "crew"), ("machines.list", "machine"), ("stuff.list", "stuff")] {
                fx.push(Effect::Cmd { id: cmd.into(), args: json!({}), then: Then::Mentions(kind.into()) });
            }
            fx.push(Effect::Files);
        }
        fx
    }

    /// A row action asking for its value (TRY-7): Enter runs it with what's typed, Esc drops it.
    fn ask_act_key(&mut self, label: String, cmd: String, args: Value, mut text: String, k: KeyEvent) -> Vec<Effect> {
        match k.code {
            KeyCode::Esc => return Vec::new(),
            KeyCode::Enter if !text.trim().is_empty() => {
                let args = wisp_tui_api::fill_asked(&args, text.trim(), &self.cwd);
                let then = self.screen.clone().map_or(Then::Nothing, Then::View);
                return vec![Effect::Cmd { id: cmd, args, then }];
            }
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) => text.push(c),
            _ => {}
        }
        self.overlay = Some(Overlay::AskAct(label, cmd, args, text));
        Vec::new()
    }

    fn overlay_key(&mut self, o: Overlay, k: KeyEvent) -> Vec<Effect> {
        match o {
            // j k scroll a help (or what went in) taller than the screen; any other key closes it
            o @ (Overlay::Help | Overlay::Context) => {
                match k.code {
                    KeyCode::Char('j') | KeyCode::Down => self.help_scroll = self.help_scroll.saturating_add(1),
                    KeyCode::Char('k') | KeyCode::Up => self.help_scroll = self.help_scroll.saturating_sub(1),
                    _ => {
                        self.help_scroll = 0;
                        return Vec::new();
                    }
                }
                self.overlay = Some(o);
                Vec::new()
            }
            Overlay::Ask(view, label, mut text) => {
                match k.code {
                    KeyCode::Esc => {
                        // nothing asked yet: the view has nothing to show, so it closes too
                        if self.views.get(&view).is_none_or(|r| r.asked.is_none()) {
                            self.screen = None;
                            self.focus = Zone::List;
                        }
                        return Vec::new();
                    }
                    KeyCode::Enter if !text.trim().is_empty() => {
                        self.views.entry(view.clone()).or_default().asked = Some(text.trim().to_owned());
                        return self.load(&view);
                    }
                    KeyCode::Backspace => {
                        text.pop();
                    }
                    KeyCode::Char(c) => text.push(c),
                    _ => {}
                }
                self.overlay = Some(Overlay::Ask(view, label, text));
                Vec::new()
            }
            Overlay::AskAct(label, cmd, args, text) => self.ask_act_key(label, cmd, args, text, k),
            Overlay::Confirm(_, cmd, args) => {
                if matches!(k.code, KeyCode::Char('y') | KeyCode::Enter) {
                    // a stop asked for with `s` or /stop: one on its way per task, shown pending on its row
                    if cmd == "runtime.stop" {
                        return self.stop(s(&args, "id").to_owned());
                    }
                    if cmd == "ship.merge" && self.screen.as_deref() == Some(HOME) {
                        let id = s(&args, "session").to_owned();
                        self.merging.insert(id.clone());
                        self.toast("Merging", false);
                        return vec![Effect::Cmd { id: cmd, args, then: Then::Merged(id) }];
                    }
                    let then = self.screen.clone().filter(|v| v != HOME).map_or(Then::Nothing, Then::View);
                    return vec![Effect::Cmd { id: cmd, args, then }];
                }
                Vec::new()
            }
            Overlay::Palette(mut p, f) => {
                let lead = if f == For::Slash { '/' } else { '@' };
                match k.code {
                    KeyCode::Esc => return Vec::new(),
                    KeyCode::Enter | KeyCode::Tab if p.complete() => {}
                    KeyCode::Enter | KeyCode::Tab => {
                        if let Some(it) = p.chosen() {
                            return self.picked(it, f, lead);
                        }
                        return Vec::new();
                    }
                    KeyCode::Down => p.sel = (p.sel + 1).min(p.shown().len().saturating_sub(1)),
                    KeyCode::Up => p.sel = p.sel.saturating_sub(1),
                    KeyCode::Backspace => {
                        if f == For::Everything {
                            p.query.pop();
                        } else {
                            if p.query.is_empty() {
                                self.composer.backspace();
                                return Vec::new();
                            }
                            self.composer.backspace();
                            p.query = self.composer.word(lead);
                        }
                        p.sel = 0;
                    }
                    KeyCode::Char(c) => {
                        if f == For::Everything {
                            p.query.push(c);
                        } else if c == ' ' && f == For::At {
                            self.composer.insert(" ");
                            return Vec::new();
                        } else {
                            self.composer.insert(&c.to_string());
                            p.query = self.composer.word(lead);
                        }
                        p.sel = 0;
                    }
                    _ => {}
                }
                self.overlay = Some(Overlay::Palette(p, f));
                Vec::new()
            }
        }
    }

    fn picked(&mut self, it: Item, f: For, lead: char) -> Vec<Effect> {
        match it.pick {
            Pick::OpenTask(id) => self.open_task(id),
            Pick::View(v) if v == HOME => self.go_home(),
            Pick::View(v) => self.open_view(&v),
            Pick::Setting(_) => self.open_view("settings"),
            Pick::Machine(id) => self.move_to_machine(id),
            Pick::AllComputers => self.move_to_all(),
            Pick::Project(id) => self.show_project(id),
            Pick::Destination(name) => {
                match self.sandbox.pick(&name) {
                    Some(why) => self.toast(why, true),
                    None => self
                        .toast(format!("New sandboxes run on {}", if name == super::sandbox::GRID { "wisp Grid" } else { &name }), false),
                }
                Vec::new()
            }
            Pick::RewindTo { task, turn } => self.rewind_look(task, turn),
            Pick::Rewind { task, turn, files, stop } => {
                let args = json!({ "id": task, "turnId": turn, "files": files, "stop": stop });
                vec![Effect::Cmd { id: "runtime.rewind".into(), args, then: Then::Rewound(task) }]
            }
            Pick::TaskOrder(op) => self.reorder_sel(op),
            // completed in the palette, never picked
            Pick::Scope(_) => Vec::new(),
            // the command goes before what was written, which stays (set() emptied the draft, its pastes and images)
            Pick::Command(id) => {
                self.focus = Zone::Composer;
                self.write();
                self.composer.prefix(&format!("/{id} "));
                Vec::new()
            }
            Pick::Insert(text) => {
                if f == For::Everything {
                    self.write();
                    self.composer.insert(&text);
                } else {
                    self.composer.replace_word(lead, &text);
                }
                self.focus = Zone::Composer;
                Vec::new()
            }
        }
    }

    /// A paste (bracketed): into the composer, which collapses a long one.
    pub fn paste(&mut self, text: &str) {
        if self.focus != Zone::Composer {
            self.write();
        }
        self.composer.paste(text);
    }

    /// `$EDITOR` came back: what it saved replaces the box, or (no editor, a non-zero exit) the box stays as it was
    /// and a toast says why.
    pub fn edited(&mut self, got: std::result::Result<String, String>) {
        match got {
            Ok(text) => self.composer.set(text.trim_end_matches('\n')),
            Err(why) => self.toast(format!("Editor didn't save ({why})"), true),
        }
    }

    /// Open in <harness> came back: a failure says so (the TUI took the screen back over whatever the child printed).
    pub fn opened_in(&mut self, id: &str, got: std::result::Result<(), String>) {
        if let Err(why) = got {
            let agent = self.tasks.rows.get(id).map(|t| s(t, "agent").to_owned()).filter(|a| !a.is_empty());
            self.toast(format!("Couldn't open in {} ({why})", agent.as_deref().unwrap_or("its harness")), true);
        }
    }

    /// The mouse: a click focuses a zone (and picks a row, opens a step), the wheel scrolls, a drag on a border
    /// resizes.
    pub fn mouse(&mut self, m: MouseEvent) -> Vec<Effect> {
        let fx = self.on_mouse(m);
        self.settle_box();
        fx
    }

    fn on_mouse(&mut self, m: MouseEvent) -> Vec<Effect> {
        let h = self.hit.clone();
        let inside = |r: ratatui::layout::Rect| m.column >= r.x && m.column < r.x + r.width && m.row >= r.y && m.row < r.y + r.height;
        match m.kind {
            MouseEventKind::Drag(MouseButton::Left) => {
                match self.dragging {
                    Some(Zone::List) => self.widths.0 = m.column.saturating_sub(h.list.x).clamp(20, 90),
                    Some(Zone::Side) => self.widths.1 = (h.side.x + h.side.width).saturating_sub(m.column).clamp(20, 90),
                    _ => {}
                }
                Vec::new()
            }
            MouseEventKind::Up(_) => {
                self.dragging = None;
                Vec::new()
            }
            // a press on a border starts a resize
            MouseEventKind::Down(MouseButton::Left) if h.list.width > 0 && m.column.abs_diff(h.list.x + h.list.width) <= 1 => {
                self.dragging = Some(Zone::List);
                Vec::new()
            }
            MouseEventKind::Down(MouseButton::Left) if h.side.width > 0 && m.column.abs_diff(h.side.x.saturating_sub(1)) <= 1 => {
                self.dragging = Some(Zone::Side);
                Vec::new()
            }
            // the wheel over the side pane scrolls it, not the transcript beside it
            MouseEventKind::ScrollUp if inside(h.side) => {
                self.side_by(-3);
                Vec::new()
            }
            MouseEventKind::ScrollDown if inside(h.side) => {
                self.side_by(3);
                Vec::new()
            }
            // New task over a page: there's nothing in it to scroll, and what it covers stays put
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp if inside(h.task) && self.new_task => Vec::new(),
            MouseEventKind::ScrollDown if inside(h.task) && self.screen.as_deref() == Some(HOME) => self.home_key(KeyCode::Down.into()),
            MouseEventKind::ScrollUp if inside(h.task) && self.screen.as_deref() == Some(HOME) => self.home_key(KeyCode::Up.into()),
            MouseEventKind::ScrollUp if inside(h.task) => {
                self.scroll = self.scroll.saturating_add(3);
                Vec::new()
            }
            MouseEventKind::ScrollDown if inside(h.task) => {
                self.scroll = self.scroll.saturating_sub(3);
                Vec::new()
            }
            MouseEventKind::ScrollDown if inside(h.list) => self.moved(1),
            MouseEventKind::ScrollUp if inside(h.list) => self.moved(-1),
            MouseEventKind::Down(MouseButton::Left) => {
                if inside(h.composer) {
                    self.write();
                } else if inside(h.list) {
                    if let Some(to) = h.rows.get(&m.row).and_then(|x| x.strip_prefix(super::rail::NAV)) {
                        return self.place(to);
                    }
                    self.focus = Zone::List;
                    if let Some(id) = h.rows.get(&m.row).cloned() {
                        // from a page, the task clicked shows
                        self.screen = None;
                        self.new_task = false;
                        // a click on a heading folds its section open or shut
                        if let Some(sec) = Section::of_key(&id) {
                            self.fold(sec);
                        }
                        return self.go_row(Some(id));
                    }
                } else if inside(h.side) {
                    self.focus = Zone::Side;
                } else if inside(h.task) {
                    self.focus = Zone::Task;
                    if let Some(id) = h.home.get(&m.row).cloned() {
                        // a click picks the card; one on the picked opens its task
                        if self.sel.as_ref() == Some(&id) {
                            self.screen = None;
                        }
                        return self.go_row(Some(id));
                    }
                    if let Some(seq) = h.tools.get(&m.row).copied()
                        && let Some(t) = self.open.as_mut()
                    {
                        self.cursor = Some(seq);
                        t.toggle(seq);
                    }
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// A click on one of the sidebar's places.
    fn place(&mut self, to: &str) -> Vec<Effect> {
        match to {
            "new" => {
                self.new_task = true;
                self.focus = Zone::Composer;
                Vec::new()
            }
            "search" => self.palette(),
            HOME => self.go_home(),
            v => self.open_view(v),
        }
    }

    /// `runtime.agents`: the installed harnesses New task offers.
    fn agents_came(&mut self, v: &Value) {
        self.agents = v
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a.get("available") == Some(&Value::Bool(true)))
            .map(|a| (s(a, "id").to_owned(), s(a, "name").to_owned()))
            .collect();
    }

    /// `cli.catalogue`: the commands, for the `/` menu and the palette (one opened before it came gets them now).
    fn catalogue_came(&mut self, v: Value) {
        self.catalogue = v.as_array().into_iter().flatten().map(|c| (s(c, "id").to_owned(), s(c, "title").to_owned())).collect();
        let list: Vec<wisp_kernel::CommandInfo> = serde_json::from_value(v).unwrap_or_default();
        self.cat = wisp_cli_core::verbs::Catalogue::new(list);
        match &mut self.overlay {
            Some(Overlay::Palette(p, For::Slash)) => p.items.extend(super::commands::items(&self.cat, true)),
            Some(Overlay::Palette(p, For::Everything)) => p.items.extend(super::commands::items(&self.cat, false)),
            _ => {}
        }
    }

    /// `runtime.create` answered: the real task takes the place of the row shown for it, or its prompt comes back.
    fn created(&mut self, local: &str, text: &str, attachments: Vec<String>, got: std::result::Result<Value, String>) -> Vec<Effect> {
        self.tasks.rows.remove(local);
        match got {
            Ok(v) => {
                let id = s(&v, "id").to_owned();
                if !self.tasks.rows.contains_key(&id) {
                    self.tasks
                        .rows
                        .insert(id.clone(), json!({ "id": id, "title": s(&v, "title"), "state": "starting", "updated_at": i64::MAX - 1 }));
                }
                // what was written for it meanwhile is its own
                if let Some((reply, more)) = self.composer.take_draft(local) {
                    self.composer.keep_for(&id, &reply, more);
                }
                if self.draft_of == local {
                    self.draft_of.clone_from(&id);
                }
                // you went to another task since: it starts without taking you, or your keys, away from that one
                if self.sel.as_ref().is_some_and(|x| x != local) {
                    return Vec::new();
                }
                self.sel = None;
                self.select(Some(id))
            }
            Err(e) => self.not_started(local, text, attachments, &e),
        }
    }

    /// What was sent and refused goes back to the box it was written in: at once when it's the one shown and empty, else
    /// as that task's draft.
    fn give_back(&mut self, of: &str, text: &str, attachments: Vec<String>) {
        if self.draft_of != of {
            self.composer.keep_for(of, text, attachments);
        } else if self.composer.is_empty() {
            self.composer.set(text);
            self.composer.attachments = attachments;
        } else {
            // something newer is in it: both stay, the newer one where the cursor is
            let newer = self.composer.expanded();
            let had = std::mem::take(&mut self.composer.attachments);
            let (text, all) = super::composer::joined((text, attachments), (&newer, had));
            self.composer.set(&text);
            self.composer.attachments = all;
        }
    }

    /// A new task that didn't start: the prompt comes back to New task, nothing lost (jumping to another task hid it
    /// in that task's draft). While you write to another task it waits there, with the toast to say so.
    fn not_started(&mut self, local: &str, text: &str, mut attachments: Vec<String>, e: &str) -> Vec<Effect> {
        let here = self.sel.as_deref() == Some(local);
        if here {
            self.sel = None;
            self.open = None;
            self.mode_touched = false;
            self.sync_draft();
        }
        // a reply already begun on it stays with it, under its prompt
        let show = here || self.composer.is_empty();
        if show {
            self.screen = None;
            self.focus = Zone::Composer;
        }
        let mut whole = text.to_owned();
        if let Some((reply, more)) = self.composer.take_draft(local) {
            (whole, attachments) = super::composer::joined((&whole, attachments), (&reply, more));
        }
        self.give_back("", &whole, attachments);
        if show {
            self.new_task = true;
            self.sync_draft();
        }
        let said = match unreachable(e) {
            Some(plain) if show => plain,
            Some(_) => format!("Didn't start \"{}\": wisp isn't answering. It's in New task", text.lines().next().unwrap_or_default()),
            None => format!("Didn't start: {e}"),
        };
        self.toast(said, true);
        if here { vec![Effect::Watch(None)] } else { Vec::new() }
    }

    /// `runtime.btw` answered with its entry (pending: the answer lands on the session later): into the transcript,
    /// as a side entry. No entry in the answer: what it said, as a toast.
    fn btw_came(&mut self, task: &str, got: std::result::Result<Value, String>) {
        match got {
            Ok(v) if v.get("question").is_some() => match self.open.as_mut().filter(|t| t.task == task) {
                Some(t) => {
                    t.asked.retain(|x| s(x, "id") != s(&v, "id"));
                    t.asked.push(v);
                    self.scroll = 0;
                }
                None => self.toast(format!("Asked on the side: {}", s(&v, "question")), false),
            },
            Ok(v) => {
                let said = v.as_str().map_or_else(|| s(&v, "answer").to_owned(), str::to_owned);
                if !said.is_empty() {
                    self.toast(said, false);
                }
            }
            Err(e) => self.toast(format!("/btw: {e}"), true),
        }
    }

    fn view_done(&mut self, v: &str, got: std::result::Result<Value, String>) -> Vec<Effect> {
        let rows = self.views.entry(v.to_owned()).or_default();
        rows.loading = false;
        match got {
            Ok(val) => {
                let ptr = match self.reg.find(v).map(|x| x.source()) {
                    Some(Source::Command { rows, .. }) => rows,
                    _ => String::new(),
                };
                let list = if ptr.is_empty() { &val } else { val.pointer(&ptr).unwrap_or(&Value::Null) };
                // a row action's answer isn't the list: open the task it started, say when it queued, else reload the list
                if let Some(a) = list.as_array() {
                    rows.rows = self.reg.find(v).map_or_else(|| a.clone(), |x| x.shape(a.clone()));
                    rows.sel = rows.sel.min(rows.rows.len().saturating_sub(1));
                    rows.error.clear();
                    Vec::new()
                } else if let Some(sess) = val.get("session").filter(|x| !s(x, "id").is_empty()) {
                    let id = s(sess, "id").to_owned();
                    if !self.tasks.rows.contains_key(&id) {
                        self.tasks.rows.insert(
                            id.clone(),
                            json!({ "id": id, "title": s(sess, "title"), "state": "starting", "updated_at": i64::MAX - 1 }),
                        );
                    }
                    self.screen = None;
                    self.new_task = false;
                    self.focus = Zone::Task;
                    self.sel = None;
                    self.select(Some(id))
                } else {
                    if val.get("queued").and_then(Value::as_str).is_some() {
                        let msg =
                            val.get("position").and_then(Value::as_u64).map_or_else(|| "Queued".to_owned(), |n| format!("Queued (#{n})"));
                        self.toast(msg, false);
                    }
                    self.load(v)
                }
            }
            Err(e) => {
                rows.error.clone_from(&e);
                self.toast(e, true);
                Vec::new()
            }
        }
    }

    /// A command answered.
    pub fn done(&mut self, then: Then, got: std::result::Result<Value, String>) -> Vec<Effect> {
        let fx = self.on_done(then, got);
        self.settle_box();
        fx
    }

    fn on_done(&mut self, then: Then, got: std::result::Result<Value, String>) -> Vec<Effect> {
        match (then, got) {
            // no agents list: New task offers Auto only
            (Then::Nothing | Then::Answered | Then::StateSet(..) | Then::RowSet(..) | Then::OrderSet(_), Ok(_))
            | (Then::Agents, Err(_)) => {}
            // an answer refused (the ask changed: the run loop put it in plain words) is said, never sent again
            (
                Then::Nothing
                | Then::Catalogue
                | Then::Mentions(_)
                | Then::Answered
                | Then::Forked(_)
                | Then::RewindLook(..)
                | Then::Rewound(_)
                | Then::RewindUndone,
                Err(e),
            ) => self.toast(e, true),
            (Then::RewindLook(task, turn), Ok(look)) => self.rewind_looked(&task, &turn, &look),
            (Then::Rewound(task), Ok(v)) => self.rewound(&task, &v),
            (Then::RewindUndone, Ok(v)) => {
                let kept = v["kept"] == Value::Bool(true);
                self.toast(if kept { "Back. The files changed since, so they stay" } else { "Back as it was" }, false);
            }
            (Then::Forked(from), Ok(v)) => {
                let id = s(&v, "id").to_owned();
                if self.sel == from && !id.is_empty() {
                    return self.select(Some(id));
                }
                self.toast("Your fork is in the list", false);
            }
            (Then::Btw(task), got) => self.btw_came(&task, got),
            (Then::View(v), got) => return self.view_done(&v, got),
            (Then::Agents, Ok(v)) => self.agents_came(&v),
            (Then::Machines, Ok(v)) => return self.machines_came(&v),
            // no machines list: `/machine` offers this computer alone
            (Then::Machines, Err(_)) => self.machines = Some(Vec::new()),
            (Then::SandboxInfo, Ok(v)) => {
                let more = self.sandbox.info_came(&v);
                self.sandbox_items_now();
                if more {
                    return vec![Effect::Cmd { id: "sandbox.dest.list".into(), args: json!({}), then: Then::DestList }];
                }
            }
            (Then::DestList, Ok(v)) => {
                self.sandbox.list_came(&v);
                self.sandbox_items_now();
            }
            // no answer: `/sandbox` offers nothing to pick, and `/sandbox …` goes to the server's default
            (Then::SandboxInfo | Then::DestList, Err(_)) => self.sandbox.loaded = true,
            (Then::Catalogue, Ok(v)) => self.catalogue_came(v),
            (Then::Mentions(kind), Ok(v)) => {
                let items: Vec<Item> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| {
                        if let Some(path) = r.as_str() {
                            return Item { label: path.to_owned(), kind: kind.clone(), pick: Pick::Insert(format!("@{path} ")) };
                        }
                        let name =
                            [s(r, "name"), s(r, "title"), s(r, "id")].into_iter().find(|x| !x.is_empty()).unwrap_or_default().to_owned();
                        Item { label: name.clone(), kind: kind.clone(), pick: Pick::Insert(format!("@[{name}]({kind}:{}) ", s(r, "id"))) }
                    })
                    .collect();
                if let Some(Overlay::Palette(p, For::At)) = &mut self.overlay {
                    p.items.extend(items.iter().cloned());
                }
                self.mentions.insert(kind, items);
            }
            (Then::Created(local, text, attachments), got) => return self.created(&local, &text, attachments, got),
            (Then::Sent(local), got) => {
                let Some(i) = self.sending.iter().position(|x| x.local == local) else { return Vec::new() };
                let Sending { task, text, attachments, .. } = self.sending.remove(i);
                if let Err(e) = got {
                    // refused: what was written comes back, nothing lost
                    // a task that went has no box to give it back to
                    let of = if self.tasks.rows.contains_key(&task) { task } else { String::new() };
                    self.give_back(&of, &text, attachments);
                    let said = match unreachable(&e) {
                        Some(plain) if self.draft_of == of => plain,
                        Some(_) => "Not sent: wisp isn't answering. It's back in that task's box".to_owned(),
                        None => format!("Not sent: {e}"),
                    };
                    self.toast(said, true);
                }
            }
            (Then::StateSet(id, before), Err(e)) => {
                let back = s(&before, "state") != "done";
                self.tasks.rows.insert(id, before);
                self.toast(format!("{}: {e}", if back { "Not settled" } else { "Not reopened" }), true);
            }
            (Then::RowSet(id, what), Err(e)) => {
                self.tasks.reset(&id);
                self.toast(format!("{what}: {e}"), true);
            }
            (Then::Merged(id), got) => {
                self.merging.remove(&id);
                match got {
                    Ok(_) => self.toast("Merged", false),
                    Err(e) => self.toast(format!("Not merged: {e}"), true),
                }
            }
            (Then::OrderSet(before), Err(e)) => {
                self.tasks.order = before;
                self.toast(format!("Order not saved: {e}"), true);
            }
            (Then::Stopped(id), got) => {
                self.stopping.retain(|x| *x != id);
                if let Err(e) = got {
                    self.toast(format!("Didn't stop: {e}"), true);
                }
            }
        }
        Vec::new()
    }
}

/// A machine's name in the TUI: a sandbox's machine row is named after its task, and the wisp in it calls itself This
/// computer, so it says Sandbox and where (the GUI's Run on pill, *Sandbox · sbx*); any other by its own name.
pub(crate) fn machine_name(m: &Value, id: &str) -> String {
    if !s(m, "sandbox").is_empty() {
        let at = s(m, "destination");
        return if at.is_empty() || at == "grid" { "Sandbox".to_owned() } else { format!("Sandbox · {at}") };
    }
    if s(m, "name").is_empty() { id.to_owned() } else { s(m, "name").to_owned() }
}
