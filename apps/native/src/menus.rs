//! What a right click offers, and what picking it does. The menus are the system's own.

use rune::{PopupAnchor, PopupItem, PopupMenu, TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;
use wisp_view::sections::{Section, truthy};

use crate::clock::BACKS;
use crate::link::For;
use crate::panel::Tab;
use crate::state::{App, Page};

/// A small question over the page, asked before something is done.
#[derive(Debug)]
pub enum Ask {
    Rename(String, Box<TextEdit>),
    Delete(String),
    /// the files as they were before a message: its task and its turn
    Restore(String, String),
    /// the conversation as it was before a message
    Rewind(crate::rewind::Rewind),
    /// a crew member leaving
    Remove(String),
    /// the keys there are: nothing to answer
    Keys,
}

fn item(id: impl Into<String>, name: impl Into<String>) -> PopupItem {
    PopupItem::new(id, name)
}

/// An item with the key that does the same without the menu.
fn keyed(id: &str, name: &str, key: &str) -> PopupItem {
    let i = item(id, name);
    // a browser's menu is drawn by the toolkit, which writes anything but a lone letter out: "super+f"
    if !tells(cfg!(target_arch = "wasm32"), key) {
        return i;
    }
    match key.parse() {
        Ok(k) => i.key_equivalent(k),
        Err(_) => i,
    }
}

/// A key as a menu writes it: `shift+r` for `R`.
fn menu_key(k: &str) -> String {
    if k.chars().count() == 1 && k.chars().all(char::is_uppercase) { format!("shift+{}", k.to_lowercase()) } else { k.to_lowercase() }
}

/// Whether a menu can show this key as people read it.
fn tells(web: bool, key: &str) -> bool {
    !web || key.chars().count() == 1
}

/// Whether a task's answers end with a report: its own word first, then what Settings says.
fn reports(t: &Value, chat: bool) -> bool {
    match t.pointer("/ext/wisp.view").and_then(Value::as_str) {
        Some("ledger") => true,
        Some("chat") => false,
        _ => !chat,
    }
}

/// The editors a file can go to: what Settings keeps, the name, and how its address starts.
pub const EDITORS: [(&str, &str, &str); 6] = [
    ("vscode", "VS Code", "vscode://file"),
    ("cursor", "Cursor", "cursor://file"),
    ("windsurf", "Windsurf", "windsurf://file"),
    ("zed", "Zed", "zed://file"),
    ("idea", "JetBrains", "idea://open?file="),
    ("none", "Copy the path", ""),
];

/// The address that opens a path in an editor. None: there's no such editor, or the path isn't whole.
fn editor_url(id: &str, path: &str, line: usize) -> Option<String> {
    let start = EDITORS.iter().find(|e| e.0 == id && !e.2.is_empty())?.2;
    if !path.starts_with('/') {
        return None;
    }
    let safe = crate::pics::encoded(path);
    let at = match (line, id) {
        (0, _) => String::new(),
        (n, "idea") => format!("&line={n}"),
        (n, _) => format!(":{n}"),
    };
    Some(format!("{start}{safe}{at}"))
}

impl App {
    /// Whether the next task's place is the computer this window is on.
    #[must_use]
    pub fn is_here_now(&self) -> bool {
        !matches!(self.place, crate::compose::Place::Far(_)) && self.is_local()
    }

    /// Whether the wisp this window shows runs on this computer.
    #[must_use]
    pub fn is_local(&self) -> bool {
        // a phone's own address is a tunnel's end
        !crate::pocket::is() && crate::here::near(&self.here.url)
    }

    /// Whether this task's files are on the computer this window is on.
    pub fn is_here(&self, task: &str) -> bool {
        self.machine_of(task).is_none() && self.is_local()
    }

    /// Where a task can be opened.
    fn places(&self, open: bool) -> PopupMenu {
        let mut m = PopupMenu::new();
        if !open {
            m = m.item(item("open", "Open"));
            if matches!(self.page, Page::Task(_)) && !self.narrow.get() {
                let name = if self.tiles_on() { "Open side by side" } else { "Open beside this one" };
                m = m.item(item("beside", name));
            }
        }
        if self.solo || self.narrow.get() || cfg!(phone) { m } else { m.item(item("window", "Open in its own window")) }
    }

    /// The key, as a menu takes it: a capital is Shift and the letter.
    fn key_of(&self, x: crate::keys::Do) -> String {
        menu_key(&self.raw_key(x))
    }

    fn shows(&self) -> PopupMenu {
        PopupMenu::new()
            .item(keyed("activity", "Activity", &self.key_of(crate::keys::Do::Activity)))
            .item(keyed("changes", "Review", &self.key_of(crate::keys::Do::Changes)))
            .item(item("shell", "Shell"))
            .item(keyed("preview", "Preview", &self.key_of(crate::keys::Do::Preview)))
            .item(item("notes", "Notes"))
            .item(item("sides", "Side discussions"))
    }

    /// The buttons plugins put on a task, where its header has no room for them.
    fn crowded_out(&self, open: bool) -> Vec<&Value> {
        if open { self.pieces_in("shell.toolbar").skip(self.change.fits.get()).collect() } else { Vec::new() }
    }

    /// What plugins let you do with a task: their buttons that found no room, then their actions.
    fn act_items(&self, mut m: PopupMenu, open: bool) -> PopupMenu {
        for u in self.crowded_out(open) {
            m = m.item(item(format!("piece-{}", s(u, "id")), s(u, "title")));
        }
        self.acts().into_iter().filter(|a| a.task).fold(m, |m, a| m.item(keyed(&format!("act-{}", a.id), &a.title, &menu_key(&a.key))))
    }

    /// Whether its answers end with a report, to turn round.
    fn ending(&self, t: &Value) -> PopupItem {
        let ends = reports(t, !self.conf_is("settings.transcript", "off"));
        item("report", if ends { "Answer as in a chat" } else { "End answers with a report" })
    }

    /// Everything one task can do, in the same order wherever it's asked for.
    #[allow(clippy::too_many_lines)] // a line for each thing it offers
    pub fn task_menu(&self, id: &str) -> PopupMenu {
        let Some(t) = self.task(id) else { return PopupMenu::new() };
        let sec = Section::of(t);
        let away = matches!(sec, Section::Done | Section::Archived | Section::Later);
        let open = self.page == Page::Task(id.to_owned());
        let working = matches!(s(t, "state"), "running" | "starting" | "queued");
        let mut m = self.places(open);
        if self.tiled() && self.tile(id) {
            m = m.item(item("untile", "Put it away"));
        }
        let mut m = self.act_items(m.separator(), open);
        if working {
            m = m.item(item("stop", "Stop"));
        }
        if away {
            m = m.item(item("back", "Bring back"));
        } else {
            let later = BACKS
                .iter()
                .enumerate()
                .fold(PopupMenu::new(), |m, (i, (_, name))| m.item(item(format!("later-{i}"), *name)))
                .item(item("later-at", "Another time…"));
            if !working {
                m = m.item(keyed("settle", "Settle", &self.key(crate::keys::Do::Settle).to_lowercase()));
            }
            m = m.submenu("For later", later);
        }
        m = m.separator().item(keyed("rename", "Rename…", &self.key(crate::keys::Do::Rename).to_lowercase()));
        if t.get("turnCount").and_then(Value::as_i64).unwrap_or(0) > 0 {
            m = m.item(item("retitle", "Name it after its work"));
        }
        if !away {
            m = m.item(item("pin", if truthy(t, "pinned") { "Unpin" } else { "Pin" }));
        }
        if !working && !open {
            m = m.item(item("unread", if truthy(t, "unread") { "Mark as read" } else { "Mark as unread" }));
        }
        m = m.separator().item(keyed("again", "Run again…", &self.key_of(crate::keys::Do::Again))).item(keyed(
            "fork",
            "Fork",
            &self.key_of(crate::keys::Do::Fork),
        ));
        // writing somewhere else: this one can be named there
        if !open {
            m = m.item(item("mention", "Name it in your message"));
        }
        if !working && t.get("turnCount").and_then(Value::as_i64).unwrap_or(0) > 0 {
            m = m.item(item("compact", "Compact now"));
        }
        m = m.item(item("used", "Resources"));
        m = m.item(item("recipe", "Save its prompt…"));
        let now = s(t, "agent");
        if self.agents.iter().any(|a| a.id != now) && !working {
            m = m.item(item("hand", "Hand it on…"));
        }
        if !working && !s(t, "cwd").is_empty() {
            m = m.item(item(
                "save",
                if crate::saved::kept(t).is_some_and(|k| k != crate::saved::Kept::Offered) {
                    "Save it in the repo again"
                } else {
                    "Save it in the repo"
                },
            ));
        }
        m = m.separator().submenu("Show", self.shows()).item(self.ending(t));
        if !crate::term::in_terminal(t) {
            m = m.item(keyed("find", "Find in it", "cmd+f"));
        }
        if s(t, "agent") == "claude" {
            // the list's row doesn't carry it: the open task's own does
            let own = self.open_of(id).map_or_default(|o| s(&o.session(), "lean").to_owned());
            let now = if own.is_empty() { "follow" } else { &own };
            let one = |id: &str, name: &str| item(format!("lean-{id}"), name).checked(now == id);
            m = m.submenu(
                "Lean runs",
                PopupMenu::new().item(one("follow", "As Settings says")).item(one("on", "Always")).item(one("off", "Never")),
            );
        }
        let mut copy = PopupMenu::new().item(item("copy-title", "Title")).item(item("copy-link", "Link"));
        if !s(t, "branch").is_empty() {
            copy = copy.item(item("copy-branch", "Branch"));
        }
        if !s(t, "cwd").is_empty() {
            copy = copy.item(item("copy-folder", "Folder"));
        }
        copy = copy.item(item("copy-resume", "Command to go on in a terminal")).item(item("copy-id", "Task ID"));
        m = m.submenu("Copy", copy);
        if self.can_share(id) {
            m = m.item(item("share", "Share…"));
        }
        if self.can_adopt(id) {
            m = m.item(item("adopt", "Add it to your crew…"));
        }
        if !working {
            m = m.item(keyed("terminal", "Go on in a terminal", &self.key_of(crate::keys::Do::Terminal)));
        }
        if self.is_here(id) && !s(t, "cwd").is_empty() {
            if let Some(name) = self.editor() {
                m = m.item(item("editor", format!("Open in {name}")));
            }
            m = m.item(item("folder", "Show its folder")).item(item("prompt-there", "Open a terminal in its folder"));
        }
        m.item(item("browser", "Open in the browser")).separator().item(item("delete", "Delete…").destructive(true))
    }

    pub fn open_task_menu(&self, id: &str, at: impl Into<PopupAnchor>, tx: &mut Tx) {
        let of = id.to_owned();
        tx.popup_menu(self.task_menu(id), at, move |s: &mut Self, picked, tx| {
            if let Some(what) = picked {
                s.task_do(&of, what, tx);
            }
        });
    }

    #[allow(clippy::too_many_lines)] // a line for each thing it offers
    pub fn task_do(&mut self, id: &str, what: &str, tx: &mut Tx) {
        let Some(t) = self.task(id) else { return };
        let copy = |k: &str| s(t, k).to_owned();
        if what == "later-at" {
            return self.park_at(id, tx);
        }
        if let Some(b) = what.strip_prefix("later-").and_then(|i| i.parse::<usize>().ok()).and_then(|i| BACKS.get(i)) {
            return self.park(id, b.0);
        }
        if let Some(p) = what.strip_prefix("piece-") {
            return self.press_piece(p, id);
        }
        if let Some(a) = what.strip_prefix("act-") {
            return self.start_act(a, Some(id));
        }
        match what {
            "open" => self.go(Page::Task(id.to_owned())),
            "compact" => self.compact(id),
            "used" => self.show_resources(id),
            "hand" => self.hand_on(id, None, None, tx),
            "beside" if self.tiles_on() => self.open_tile(id),
            "beside" => self.open_beside(id),
            "untile" => self.put_tile_away(id),
            "window" => self.own_window(id),
            "save" => self.save_in_repo(id),
            "stop" => self.ask_stop(id),
            "settle" => self.settle(id),
            "back" => self.bring_back(id),
            "rename" => self.ask_rename(id, tx),
            "retitle" => {
                self.say("Naming it".to_owned());
                self.on(id).cmd("runtime.retitle", json!({ "id": id }), For::Quiet);
            }
            "find" => {
                self.go(Page::Task(id.to_owned()));
                self.open_seek(tx);
            }
            "lean-follow" | "lean-on" | "lean-off" => {
                let to = what.trim_start_matches("lean-");
                let a = if to == "follow" { json!({ "id": id }) } else { json!({ "id": id, "lean": to }) };
                self.say("From its next run on".to_owned());
                self.on(id).cmd("runtime.setLean", a, For::Other);
            }
            "report" => {
                let Some(t) = self.task(id) else { return };
                let chat = !self.conf_is("settings.transcript", "off");
                let on = !reports(t, chat);
                // back to what Settings says is no word of its own
                let view = if on == chat { json!(if on { "ledger" } else { "chat" }) } else { Value::Null };
                let said = if on { "Its next answers end with a report" } else { "Its next answers read as a chat" };
                self.on(id).cmd("runtime.setExt", json!({ "id": id, "plugin": "wisp.view", "value": view }), For::Said(said.to_owned()));
            }
            "pin" => self.mark(id, "pinned", "runtime.pin"),
            "unread" => self.mark(id, "unread", "runtime.markRead"),
            "recipe" => self.keep_prompt(id),
            "again" => {
                self.say("Reading what it was asked".to_owned());
                self.on(id).cmd("runtime.spec", json!({ "id": id }), For::Again(id.to_owned()));
            }
            "fork" => self.fork(id, None),
            "activity" => {
                self.go(Page::Task(id.to_owned()));
                self.panel.activity = false;
                self.toggle_activity();
            }
            "changes" | "shell" | "preview" | "notes" => {
                self.go(Page::Task(id.to_owned()));
                self.show(Some(match what {
                    "changes" => Tab::Review,
                    "shell" => Tab::Shell,
                    "notes" => Tab::Notes,
                    _ => Tab::Preview,
                }));
                if what == "shell" {
                    tx.focus(self.screen_key(), false);
                }
            }
            "sides" => {
                self.go(Page::Task(id.to_owned()));
                self.open_sides();
            }
            "mention" => self.mention(id, tx),
            "copy-title" => self.copied(copy("title"), "the title", tx),
            "copy-link" => self.copied(self.address_of(id), "its link", tx),
            "copy-branch" => self.copied(copy("branch"), "the branch", tx),
            "copy-folder" => self.copied(copy("cwd"), "the folder", tx),
            "copy-id" => self.copied(id.to_owned(), "the task's ID", tx),
            "copy-resume" => {
                self.say("Getting the command".to_owned());
                self.on(id).cmd("runtime.resumeCommand", json!({ "id": id }), For::Resume);
            }
            "share" => self.share(id, false),
            "adopt" => self.adopt(id, tx),
            "terminal" => {
                // the terminal app Settings names, on this computer; the shell beside the task otherwise
                if self.is_here(id) && !matches!(self.conf("terminal.terminal").as_str(), None | Some("" | "wisp")) {
                    self.say("Opening its terminal".to_owned());
                    return self.on(id).cmd("runtime.terminal", json!({ "id": id, "app": true }), For::Said(String::new()));
                }
                self.go(Page::Task(id.to_owned()));
                self.say("Opening its terminal".to_owned());
                self.on(id).cmd("runtime.resumeCommand", json!({ "id": id }), For::TakeOver(id.to_owned()));
            }
            "folder" => self.reveal(&copy("cwd"), tx),
            "prompt-there" => {
                let a = json!({ "cwd": copy("cwd"), "argv": [] });
                self.say("Opening a terminal".to_owned());
                self.on(id).cmd("terminal.app.open", a, For::Said(String::new()));
            }
            "editor" => self.edit_at(&copy("cwd"), 0, tx),
            "browser" => {
                let _ = tx.open_url(&self.address_of(id));
            }
            "delete" => self.ask = Some(Ask::Delete(id.to_owned())),
            _ => {}
        }
    }

    /// The task's own page in a browser.
    pub fn address_of(&self, id: &str) -> String {
        format!("{}/#/s/{id}", self.here.url)
    }

    pub fn copied(&mut self, words: String, what: &str, tx: &mut Tx) {
        tx.copy(words);
        self.say(format!("Copied {what}"));
    }

    /// The editor Settings names, as it's called. None: it's set to copy paths.
    #[must_use]
    pub fn editor(&self) -> Option<&'static str> {
        let id = self.conf("settings.editor").as_str().unwrap_or("vscode");
        EDITORS.iter().find(|e| e.0 == id && !e.2.is_empty()).map(|e| e.1)
    }

    /// A file of the open task, from the top of the disk.
    #[must_use]
    pub fn whole_path(&self, path: &str) -> String {
        if path.starts_with('/') {
            return path.to_owned();
        }
        format!("{}/{path}", self.task(self.draft_key()).map_or("", |t| s(t, "cwd")).trim_end_matches('/'))
    }

    /// Opens a file or a folder of this computer in your editor, at a line when there's one.
    pub fn edit_at(&mut self, path: &str, line: usize, tx: &mut Tx) {
        let id = self.conf("settings.editor").as_str().unwrap_or("vscode").to_owned();
        match editor_url(&id, path, line) {
            Some(url) if tx.open_url(&url).is_ok() => {}
            _ => self.copied(path.to_owned(), "its path", tx),
        }
    }

    pub fn reveal(&mut self, path: &str, tx: &mut Tx) {
        if !std::path::Path::new(path).exists() || tx.reveal_path(path).is_err() {
            self.say("It isn't on this computer any more".to_owned());
        }
    }

    /// Turns a mark on or off: here at once, then on the wisp.
    pub(crate) fn mark(&mut self, id: &str, name: &str, cmd: &'static str) {
        let Some(was) = self.task(id).cloned() else { return };
        let now = !truthy(&was, name);
        self.set_row(id, name, json!(now));
        self.on(id).cmd(cmd, json!({ "id": id, name: now }), For::Moved(id.to_owned(), Box::new(was)));
    }

    pub(crate) fn set_row(&mut self, id: &str, name: &str, v: Value) {
        if let Some(o) = self.tasks.rows.get_mut(id).and_then(Value::as_object_mut) {
            o.insert(name.to_owned(), v);
        }
        self.arrange();
    }

    /// A new prompt, written as this task's first one was.
    pub fn again(&mut self, id: &str, spec: &Value) {
        let far = self.machine_of(id).map(str::to_owned);
        let project = self.task(id).map_or_else(String::new, |t| self.project(t));
        self.go(Page::New);
        self.place = far.map_or(crate::compose::Place::Here, crate::compose::Place::Far);
        s(spec, "agent").clone_into(&mut self.pick.agent);
        s(spec, "model").clone_into(&mut self.pick.model);
        if !s(spec, "mode").is_empty() {
            s(spec, "mode").clone_into(&mut self.pick.mode);
        }
        if self.projects().list.iter().any(|p| p.id == project) {
            self.pick.project = project;
        }
        s(spec, "effort").clone_into(&mut self.pick.effort);
        self.write(&crate::suggest::decoded(s(spec, "prompt")));
        self.to_prompt = true;
        // the spec has the words; the first turn has what went with them
        self.then(id, "runtime.turns", json!({ "id": id, "before": 1 }), |s, r| {
            let files = r.ok().and_then(|v| v.as_array()?.first()?.get("attachments")?.as_array().cloned()).unwrap_or_default();
            if s.page == Page::New && s.files.get("").is_none_or(Vec::is_empty) {
                s.have(&files);
            }
        });
    }

    /// Names this task in what you're writing.
    fn mention(&mut self, id: &str, tx: &mut Tx) {
        let Some(name) = self.task(id).map(|t| s(t, "title").to_owned()) else { return };
        let had = self.draft().map_or_else(String::new, |d| d.text.clone());
        let gap = if had.is_empty() || had.ends_with(char::is_whitespace) { "" } else { " " };
        self.write(&format!("{had}{gap}@{name} "));
        let (key, link) = (self.draft_key().to_owned(), format!("wisp:{id}"));
        let kept = self.linked.entry(key).or_default();
        if !kept.iter().any(|x| x.1 == link) {
            kept.push((name, link));
        }
        tx.focus("prompt", false);
    }

    /// These words in the prompt box, the caret after them.
    pub fn write(&mut self, words: &str) {
        let words = words.to_owned();
        if let Some(d) = self.draft() {
            let end = words.len();
            *d = TextEdit::new(words);
            d.set_caret(end);
        }
    }

    pub fn ask_rename(&mut self, id: &str, tx: &mut Tx) {
        let Some(t) = self.task(id) else { return };
        self.ask = Some(Ask::Rename(id.to_owned(), Box::new(TextEdit::new(s(t, "title")))));
        tx.focus("ask-name", false);
    }

    /// Yes to what was asked.
    pub fn asked_yes(&mut self) {
        match self.ask.take() {
            Some(Ask::Rename(id, e)) => {
                let title = e.text.trim().to_owned();
                let Some(was) = self.task(&id).cloned() else { return };
                if title.is_empty() || title == s(&was, "title") {
                    return;
                }
                self.set_row(&id, "title", json!(title));
                self.on(&id).cmd("runtime.rename", json!({ "id": id, "title": title }), For::Moved(id.clone(), Box::new(was)));
            }
            Some(Ask::Delete(id)) => {
                let Some(was) = self.task(&id).cloned() else { return };
                self.on(&id).cmd("runtime.delete", json!({ "id": id }), For::Moved(id.clone(), Box::new(was)));
                self.tasks.rows.remove(&id);
                self.arrange();
                if self.page == Page::Task(id.clone()) {
                    self.go(self.up_next());
                }
                self.say("Deleted".to_owned());
            }
            Some(Ask::Restore(id, turn)) => {
                self.say("Putting the files back".to_owned());
                self.on(&id).cmd("git.restoreTurn", json!({ "id": id, "turn": turn }), For::Restored);
            }
            Some(Ask::Remove(id)) => {
                self.link.cmd("crew.remove", json!({ "id": id }), For::CrewMoved);
                self.crew.retain(|m| s(m, "id") != id);
                if self.page == Page::Member(id) {
                    self.go(Page::Crew);
                }
            }
            Some(Ask::Rewind(w)) => self.go_back(w),
            Some(Ask::Keys) | None => {}
        }
    }

    /// One message and its answer.
    pub fn turn_menu(&self, task: &str, turn: &str, block: Option<crate::keeps::Part>, at: impl Into<PopupAnchor>, tx: &mut Tx) {
        let Some(t) = self.turns_of(task).iter().find(|t| t.id == turn) else { return };
        let mut m = PopupMenu::new();
        if let Some(b) = &block {
            if self.draft_key() == task {
                m = m.item(item("remark", format!("Comment on {}\u{2026}", b.name)));
            }
            if let Some(k) = &b.keep {
                m = m.item(item("keep", if self.kept_as(k).is_some() { "Take out of My Stuff" } else { "Keep in My Stuff" }));
            }
            if b.pic.is_some() {
                m = m.item(item("pic", "Copy the picture"));
            }
            if b.path.is_some() && self.is_here(task) {
                m = m.item(item("folder", "Show in its folder"));
            }
            m = m.separator();
        }
        if !t.answer.is_empty() {
            m = m.item(item("answer", "Copy answer"));
        }
        m = m.item(item("prompt", "Copy your message")).separator();
        if self.can_rewind(task, t) {
            m = m.item(item("rewind", "Edit from here…"));
        }
        m = m
            .item(item("edit", "Write it again"))
            .item(item("fork", "Fork from here"))
            .separator()
            .item(item("restore", "Undo its changes…"));
        let turn = turn.to_owned();
        let id = task.to_owned();
        tx.popup_menu(m, at, move |s: &mut Self, picked, tx| {
            let Some(t) = s.turns_of(&id).iter().find(|t| t.id == turn) else { return };
            let (answer, prompt) =
                (crate::remarks::whole(&crate::state::without_blocks(&t.answer), &t.blocks), crate::suggest::decoded(&t.prompt));
            match picked {
                Some("answer") => s.copied(answer, "the answer", tx),
                Some("prompt") => s.copied(prompt, "your message", tx),
                Some("edit") => {
                    if s.draft_key() == id {
                        s.write(&prompt);
                        tx.focus("prompt", false);
                    } else {
                        s.drafts.insert(id, TextEdit::new(prompt));
                        tx.focus("side-prompt", false);
                    }
                }
                Some("remark") => {
                    if let Some(b) = &block {
                        s.note_block(&turn, &b.name, b.at, tx);
                    }
                }
                Some("keep") => {
                    if let Some(k) = block.as_ref().and_then(|b| b.keep.as_ref()) {
                        s.keep_or_not(k);
                    }
                }
                Some("pic") => {
                    if let Some(k) = block.as_ref().and_then(|b| b.pic.as_deref()) {
                        s.copy_pic(k);
                    }
                }
                Some("folder") => {
                    if let Some(p) = block.as_ref().and_then(|b| b.path.as_deref()) {
                        let full = s.whole_path(p);
                        s.reveal(&full, tx);
                    }
                }
                Some("restore") => s.ask = Some(Ask::Restore(id, turn)),
                Some("fork") => s.fork(&id, Some(&turn)),
                Some("rewind") => s.ask_rewind(&id, &turn),
                _ => {}
            }
        });
    }

    /// A file of the open task: `path` as its agent wrote it.
    pub fn file_menu(&self, path: &str, at: impl Into<PopupAnchor>, tx: &mut Tx) {
        let id = self.draft_key().to_owned();
        let full = self.whole_path(path);
        let on = self.panel.files.iter().flatten().find(|f| f.d.path == path).filter(|_| self.in_sight(Tab::Review));
        let mut m = PopupMenu::new();
        if on.is_none() {
            m = m.item(item("changes", "Show its changes"));
        }
        m = m.item(item("edit", "Read or edit it here")).item(item("mention", "Name it in your message")).separator();
        if self.is_here(&id) {
            m = m.item(item("open", "Open"));
            if let Some(name) = self.editor() {
                m = m.item(item("editor", format!("Open in {name}")));
            }
            m = m.item(item("reveal", "Show in its folder")).separator();
        }
        m = m.item(item("copy", "Copy path"));
        if let Some(f) = on.filter(|f| !f.seen) {
            m = m.separator();
            if f.d.unstaged == Some(true) {
                m = m.item(item("stage", "Stage"));
            }
            if f.d.staged == Some(true) {
                m = m.item(item("unstage", "Unstage"));
            }
            if f.d.masked || self.panel.bare.contains(path) {
                m = m.item(item("bare", if f.d.masked { "Show its values" } else { "Hide its values" }));
            }
            let back = match f.d.status {
                'A' => "Delete the file",
                'D' => "Bring it back",
                _ => "Put it back as it was",
            };
            m = m.item(item("revert", back).destructive(f.d.status != 'D'));
        }
        let path = path.to_owned();
        tx.popup_menu(m, at, move |s: &mut Self, picked, tx| match picked {
            Some("changes") => s.show_file(&path),
            Some("edit") => s.edit_file(&path, 0),
            Some("stage") => s.stage_file(&path, None, false),
            Some("unstage") => s.stage_file(&path, None, true),
            Some("bare") => s.bare_file(&path),
            Some("revert") => s.revert(&path, None),
            Some("mention") => {
                if let Some(d) = s.draft() {
                    let gap = if d.text.is_empty() || d.text.ends_with(char::is_whitespace) { "" } else { " " };
                    *d = TextEdit::new(format!("{}{gap}@{path} ", d.text));
                }
                tx.focus("prompt", false);
            }
            Some("open") if std::path::Path::new(&full).exists() => {
                let _ = tx.open_path(&full);
            }
            Some("open" | "reveal") => s.reveal(&full, tx),
            Some("editor") => s.edit_at(&full, 0, tx),
            Some("copy") => s.copied(full, "the path", tx),
            _ => {}
        });
    }

    /// A changed line.
    pub fn line_menu(&self, path: &str, line: (bool, i64), quote: &str, at: impl Into<PopupAnchor>, tx: &mut Tx) {
        let mut m = PopupMenu::new().item(item("say", "Comment on this line")).item(item("copy", "Copy line"));
        if !line.0 && !crate::panel::unnumbered(line.1) {
            m = m.item(item("edit", "Edit here"));
            if let Some(name) = self.editor().filter(|_| self.is_here(self.draft_key())) {
                m = m.item(item("editor", format!("Open in {name}")));
            }
        }
        let (path, quote) = (path.to_owned(), quote.to_owned());
        tx.popup_menu(m, at, move |s: &mut Self, picked, tx| match picked {
            Some("say") => s.write_on(&path, line, &quote, tx),
            Some("copy") => s.copied(quote, "the line", tx),
            Some("edit") => s.edit_file(&path, usize::try_from(line.1).unwrap_or(0)),
            Some("editor") => {
                let full = s.whole_path(&path);
                s.edit_at(&full, usize::try_from(line.1).unwrap_or(0), tx);
            }
            _ => {}
        });
    }

    pub fn member_menu(&self, id: &str, at: impl Into<PopupAnchor>, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let off = m.get("paused") == Some(&Value::Bool(true));
        let menu = PopupMenu::new()
            .item(item("job", "Give a job"))
            .item(item("look", "Look around now"))
            .item(item("only", if self.nav.only.as_deref() == Some(id) { "Show everyone's tasks" } else { "Only their tasks in the list" }))
            .item(item("pause", if off { "Resume" } else { "Pause" }))
            .separator()
            .item(item("about", "About them"))
            .item(item("edit", "Edit…"))
            .item(item("face", "Change their face…"))
            .item(item("share", "Share…"));
        // one a recipe brought changes with it until you take them over
        let brought = m.get("spell").is_some_and(|x| !x.is_null() && x != "");
        let menu = if brought { menu.item(item("mine", "Make them yours")) } else { menu };
        let menu = menu.separator().item(item("remove", "Remove…").destructive(true));
        let id = id.to_owned();
        tx.popup_menu(menu, at, move |s: &mut Self, picked, tx| match picked {
            Some("job") => {
                s.go(Page::Member(id.clone()));
                tx.focus("prompt", false);
            }
            Some("only") => s.only_member(&id),
            Some("pause") => s.pause_member(&id),
            Some("edit") => s.edit_member(&id, tx),
            Some("face") => s.open_face(&id),
            Some("about") => {
                s.go(Page::Member(id.clone()));
                s.about = true;
            }
            Some("look") => s.check_in(&id),
            Some("mine") => s.act("crew.detach", json!({ "id": id }), "They're yours now", &[]),
            Some("share") => s.give_away(std::slice::from_ref(&id), tx),
            Some("remove") => s.ask = Some(Ask::Remove(id.clone())),
            _ => {}
        });
    }

    /// The task before or after the open one, in the sidebar's order.
    pub fn step(&mut self, by: isize) {
        let ids: Vec<&String> = self.listed().collect();
        let at = ids.iter().position(|id| self.page == Page::Task((*id).clone()));
        let to = match at {
            Some(i) => i.checked_add_signed(by),
            None if by > 0 => Some(0),
            None => ids.len().checked_sub(1),
        };
        if let Some(id) = to.and_then(|i| ids.get(i)) {
            self.go(Page::Task((*id).clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_task_ends_with_a_report_by_its_own_word_else_as_settings_say() {
        let own = |v: &str| serde_json::json!({ "ext": { "wisp.view": v } });
        let none = serde_json::json!({});
        assert!(super::reports(&own("ledger"), true) && !super::reports(&own("chat"), false));
        assert!(super::reports(&none, false) && !super::reports(&none, true));
    }

    #[test]
    fn a_browser_menu_shows_only_keys_people_can_read() {
        assert!(super::tells(true, "e") && !super::tells(true, "cmd+f") && !super::tells(true, "shift+r"));
        assert!(super::tells(false, "cmd+f"));
    }

    #[test]
    fn a_file_opens_in_the_editor_at_its_line() {
        assert_eq!(super::editor_url("zed", "/a/b c.rs", 12).as_deref(), Some("zed://file/a/b%20c.rs:12"));
        assert_eq!(super::editor_url("idea", "/a/b.rs", 3).as_deref(), Some("idea://open?file=/a/b.rs&line=3"));
        assert_eq!(super::editor_url("vscode", "/a", 0).as_deref(), Some("vscode://file/a"));
        assert!(super::editor_url("none", "/a", 0).is_none() && super::editor_url("vscode", "a.rs", 0).is_none());
    }

    use serde_json::json;

    use super::App;
    use crate::link::{Link, News};
    use crate::state::{Page, Side};
    use wisp_view::sections::Section;

    fn app(rows: &[serde_json::Value]) -> App {
        let mut a = App::with(Link::offline());
        let rows = rows
            .iter()
            .map(|v| wisp_protocol::Row { e: "session".to_owned(), id: v["id"].as_str().unwrap().to_owned(), v: v.clone() })
            .collect();
        a.hear(vec![News::Snapshot("list".to_owned(), rows)]);
        a
    }

    #[test]
    fn a_members_check_ins_are_one_line_until_opened() {
        let one = |id: &str, title: &str, at: i64| json!({ "id": id, "state": "review", "title": title, "updated_at": at });
        let mut a = app(&[one("a", "Scout \u{b7} Check-in", 5), one("m", "Mine", 4), one("b", "Scout \u{b7} Check-in", 3)]);
        let shown =
            |a: &App| a.side.iter().filter_map(|x| if let Side::Task(id) = x { Some(id.clone()) } else { None }).collect::<Vec<_>>();
        assert_eq!((shown(&a).len(), a.same.len()), (2, 1));
        let lead = a.same.keys().next().unwrap().clone();
        a.fold_same(&lead);
        assert_eq!(shown(&a).len(), 3);
        a.fold_same(&lead);
        assert_eq!(shown(&a).len(), 2);
    }

    #[test]
    fn a_menu_offers_only_what_the_task_can_do_now() {
        let a = app(&[
            json!({ "id": "r", "state": "running", "title": "r", "updated_at": 3 }),
            json!({ "id": "f", "state": "review", "title": "f", "updated_at": 2 }),
            json!({ "id": "d", "state": "done", "title": "d", "updated_at": 1 }),
        ]);
        let has = |id: &str, what: &str| a.task_menu(id).find(what).is_some();
        assert!(has("r", "stop") && !has("r", "settle") && has("r", "later-0"));
        assert!(has("f", "settle") && !has("f", "stop") && !has("f", "back"));
        assert!(has("d", "back") && !has("d", "settle") && !has("d", "pin"));
        assert_eq!(a.task_menu("gone").entries().len(), 0);
    }

    #[test]
    fn a_pinned_task_leads_until_it_is_settled() {
        let mut a = app(&[
            json!({ "id": "a", "state": "review", "title": "a", "project": "web", "updated_at": 2 }),
            json!({ "id": "b", "state": "review", "title": "b", "project": "web", "updated_at": 1, "pinned": true }),
        ]);
        assert!(matches!(&a.side[..2], [Side::Project(p), Side::Task(id)] if p == "Pinned" && id == "b"));
        a.step(1);
        assert_eq!(a.page, Page::Task("b".to_owned()));
        a.step(1);
        assert_eq!(a.page, Page::Task("a".to_owned()));
        a.settle("b");
        assert!(!a.side.iter().any(|x| matches!(x, Side::Task(id) if id == "b")));
    }

    #[test]
    fn a_waiting_task_leaves_when_settled_and_undo_brings_its_check_in_back() {
        let wait = json!([{ "id": "l", "at": 9_000_000_000_000_i64, "text": "look at CI", "by": "agent", "waitingOn": "CI" }]);
        let mut a = app(&[json!({ "id": "w", "state": "review", "title": "w", "later": wait, "updated_at": 1 })]);
        let waits = |a: &App| a.list(Section::Scheduled).iter().any(|id| id == "w");
        assert!(waits(&a));
        a.settle("w");
        assert!(!waits(&a) && a.list(Section::Done).iter().any(|id| id == "w"));
        a.undo();
        assert!(waits(&a));
        a.settle_all(&["w".to_owned()]);
        assert!(!waits(&a));
    }
}
