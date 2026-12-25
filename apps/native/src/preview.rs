//! A task's app in the Preview tab: run from its folder, or a server its agent started, and the notes made on it by
//! pointing (Design mode, ADR-0182). The notes go to the agent as the web app writes them.

use rune::TextEdit;
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::panel::Tab;
use crate::pins::Pin;
use crate::state::{App, Page};
use crate::term::{Kind, Term};
use crate::web::Web;

/// A phone's page, in its own pixels.
pub const PHONE: (u64, u64) = (390, 844);

/// What a press on the page marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Point,
    Area,
    Draw,
}

impl Tool {
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Point => "pin",
            Self::Area => "area",
            Self::Draw => "draw",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Looks {
    #[default]
    Page,
    Log,
    Words,
}

/// Something the page logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub level: String,
    pub text: String,
}

impl Line {
    #[must_use]
    pub fn bad(&self) -> bool {
        matches!(self.level.as_str(), "error" | "net")
    }
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // separate facts about the page, never a state together
pub struct Preview {
    pub task: String,
    /// which of its task's previews, after the first (ADR-0241): its agent sees and moves the first only
    pub nth: u32,
    /// a server of its own, by its port on that computer, and the one the page comes through
    pub own: Option<u16>,
    own_proxy: Option<u16>,
    /// `terminal.run.info`'s answer; None until it came
    pub info: Option<Value>,
    pub wrong: String,
    /// the command to run it with
    pub cmd: TextEdit,
    /// the port the page comes through on the computer it runs on, once its way from here is known
    pub port: Option<u16>,
    /// where it loads from here, without a path, and a link that opens it once
    base: String,
    first: String,
    /// it's shown as itself, with no stage around it: nothing on it can be pointed at (ADR-0244)
    pub alone: bool,
    /// what a page shown as itself was last told to be
    shown: Option<(u64, String, u64)>,
    /// the page: where it is, and where the app was told to go last
    pub path: String,
    pub want: String,
    pub address: TextEdit,
    /// 0 by 0: as big as the tab
    pub size: (u64, u64),
    pub pointing: bool,
    pub tool: Tool,
    /// what's in its place: the page, what the page logged, what the app said
    pub look: Looks,
    pub log: Vec<Line>,
    /// only what went wrong
    pub errors: bool,
    /// the pages inside know it's dark
    told: bool,
    rev: u64,
    /// its app starts by itself if nothing runs: you said yes to looking at it
    start: bool,
    /// the row's own counts when last followed: its page, its reloads
    go: u64,
    reload: u64,
}

/// Where the app says it listens: the first address of this computer in what it wrote.
#[must_use]
pub fn address_in(said: &str) -> Option<(u16, String)> {
    let mut plain = String::with_capacity(said.len());
    let mut it = said.chars();
    while let Some(c) = it.next() {
        if c != '\x1b' {
            plain.push(c);
        } else if it.next() == Some('[') {
            // a colour in the middle of an address: Vite prints its port in bold
            it.by_ref().find(|c| ('@'..='~').contains(c));
        }
    }
    let mut rest = plain.as_str();
    while let Some(i) = rest.find("http") {
        rest = &rest[i + 4..];
        let x = rest.strip_prefix('s').unwrap_or(rest);
        let Some(x) = x.strip_prefix("://") else { continue };
        let Some(x) = ["localhost:", "127.0.0.1:", "0.0.0.0:", "[::1]:", "[::]:"].iter().find_map(|h| x.strip_prefix(h)) else { continue };
        let end = x.find(|c: char| !c.is_ascii_digit()).unwrap_or(x.len());
        let Some(port) = x[..end].parse().ok().filter(|p| *p > 0) else { continue };
        let path = x[end..].split(|c: char| c.is_whitespace() || "'\"<>`)".contains(c)).next().unwrap_or_default();
        let path = path.trim_end_matches(['.', ',', ';', ':']);
        return Some((port, if path.starts_with('/') { path.to_owned() } else { "/".to_owned() }));
    }
    None
}

/// What was typed as an address: a page of the app, or another server on that computer.
fn typed(v: &str) -> Option<(Option<u16>, String)> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    let bare = v.strip_prefix("http://").unwrap_or(v);
    if ["localhost", "127.0.0.1"].iter().any(|h| bare.starts_with(h)) {
        return address_in(&format!("http://{bare}")).map(|(p, path)| (Some(p), path));
    }
    if v.contains("://") {
        return None;
    }
    Some((None, if v.starts_with('/') { v.to_owned() } else { format!("/{v}") }))
}

fn port(v: &Value, k: &str) -> Option<u16> {
    v.get(k).and_then(Value::as_u64).and_then(|n| u16::try_from(n).ok()).filter(|n| *n > 0)
}

impl Preview {
    /// One of a task's, on the page it was left on.
    #[must_use]
    pub fn of(task: &str, nth: u32, own: Option<u16>, want: String) -> Self {
        Self { task: task.to_owned(), nth, own, want, ..Self::default() }
    }

    fn slot(t: &Value) -> Option<&Value> {
        t.pointer("/ext/wisp.terminal").or_else(|| t.pointer("/plugins/wisp.terminal"))
    }

    pub fn runs(&self) -> bool {
        self.info.as_ref().is_some_and(|i| i.get("open").and_then(Value::as_bool) == Some(true))
    }
}

/// What the row says about the task's app and its page: when it changes, the tab asks again.
#[must_use]
pub fn row_of(t: &Value) -> Value {
    Preview::slot(t).cloned().unwrap_or(Value::Null)
}

/// The agent's last ask to look at the page: its number, where to open it, and why.
fn asked(t: &Value) -> Option<(u64, String, String)> {
    let a = Preview::slot(t)?.pointer("/preview/suggest").filter(|a| a.get("answered") != Some(&Value::Bool(true)))?;
    let seq = a.get("seq").and_then(Value::as_u64).filter(|n| *n > 0)?;
    Some((seq, s(a, "path").to_owned(), s(a, "note").trim().to_owned()))
}

fn count(row: &Value, k: &str) -> u64 {
    row.pointer(&format!("/preview/{k}")).and_then(Value::as_u64).unwrap_or(0)
}

/// The port of the server its agent showed, if that's what the page is.
fn attached(row: &Value) -> Option<u16> {
    row.get("preview").and_then(|p| port(p, "attached"))
}

impl App {
    /// The address people read: the app's own, not the one the page comes through.
    pub fn address(&self) -> String {
        let row = self.task(&self.preview.task).map_or(Value::Null, row_of);
        let app = self.preview.own.or_else(|| attached(&row)).or_else(|| {
            let said = self.run.as_ref().and_then(|r| address_in(&r.said)).map(|x| x.0);
            said.or_else(|| self.preview.info.as_ref().and_then(|i| port(i, "port")))
        });
        let path = if self.preview.path.is_empty() { "/" } else { &self.preview.path };
        app.map_or_else(|| path.to_owned(), |p| format!("localhost:{p}{path}"))
    }

    pub fn read_preview(&mut self, id: &str) {
        let nth = self.nth(crate::panel::Tab::Preview);
        self.turn_preview(id, nth);
        if self.preview.task != id {
            self.preview = self.fresh_preview(id, nth);
            self.web.take_if(|w| w.is_site());
            self.run = None;
            self.aim();
            if self.can_devices(id) && self.devices.list.is_none() {
                self.read_devices();
            }
        }
        if self.preview.own.is_some() && self.preview.own_proxy.is_none() {
            self.point_own();
        }
        self.on(id).cmd("terminal.run.info", json!({ "id": id }), For::Run(id.to_owned()));
    }

    /// Shows a server of the task's computer: in its first preview for its agent too, in another for you alone.
    pub fn point_to(&mut self, port: u16, path: &str) {
        let id = self.preview.task.clone();
        if self.preview.nth == 0 {
            return self.on(&id).cmd("terminal.preview.attach", json!({ "id": id, "port": port, "path": path }), For::Other);
        }
        (self.preview.own, self.preview.own_proxy, self.preview.port) = (Some(port), None, None);
        path.clone_into(&mut self.preview.want);
        self.preview.address = TextEdit::new("");
        self.preview.rev += 1;
        self.point_own();
        self.note_page();
    }

    /// The wisp is back, maybe another run of it: the servers shown in further previews are asked for again.
    pub fn pages_back(&mut self) {
        for (p, _) in &mut self.pages {
            p.own_proxy = None;
        }
        if self.preview.own.is_some() {
            self.preview.own_proxy = None;
            self.point_own();
        }
    }

    fn point_own(&mut self) {
        let Some(to) = self.preview.own else { return };
        let (id, nth) = (self.preview.task.clone(), self.preview.nth);
        let came = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            // another is looked at by now: this one asks again when you're back
            if (me.preview.nth, me.preview.own) != (nth, Some(to)) {
                return;
            }
            match r {
                Ok(v) => {
                    me.preview.own_proxy = port(&v, "proxy");
                    me.find_page();
                }
                Err(e) => me.preview.wrong = e,
            }
        });
        let a = json!({ "id": crate::more::id_of(&id, nth), "port": to, "path": self.preview.want });
        self.on(&id).cmd("terminal.preview.attach", a, For::Then(came));
    }

    pub fn run_info(&mut self, id: &str, r: Result<Value, String>) {
        if self.preview.task != id {
            return;
        }
        let v = match r {
            Ok(v) => v,
            Err(e) => {
                self.preview.info.get_or_insert(Value::Null);
                self.preview.wrong = e;
                return;
            }
        };
        self.preview.wrong.clear();
        if self.preview.cmd.text.is_empty() {
            self.preview.cmd = TextEdit::new(s(&v, "guess"));
        }
        let open = v.get("open").and_then(Value::as_bool) == Some(true);
        self.preview.info = Some(v);
        if open && self.run.as_ref().is_none_or(|t| t.ended) {
            let t = Term::new(Kind::Run, id, (100, 24));
            let key = t.key;
            self.run = Some(t);
            self.term_started(key, Ok(json!({ "started": false })));
        }
        self.follow_row(id);
        self.find_page();
        if std::mem::take(&mut self.preview.start) && !open && attached(&self.task(id).map_or(Value::Null, row_of)).is_none() {
            self.run_app(false);
        }
    }

    /// Opens on this page, not the one the agent went to last.
    pub fn start_at(&mut self, path: String) {
        let row = self.task(self.draft_key()).map_or(Value::Null, row_of);
        (self.preview.go, self.preview.want) = (count(&row, "go"), path);
    }

    /// The agent's own moves: the page it went to, the size it asked for, a reload.
    fn follow_row(&mut self, id: &str) {
        let row = self.task(id).map_or(Value::Null, row_of);
        let p = &mut self.preview;
        if p.nth > 0 {
            // it starts where the first one is; from there on it's moved by you
            if p.want.is_empty() {
                row.pointer("/preview/path").and_then(Value::as_str).unwrap_or("/").clone_into(&mut p.want);
            }
            return;
        }
        let (go, reload) = (count(&row, "go"), count(&row, "reload"));
        if go != p.go || p.want.is_empty() {
            p.go = go;
            let path = row.pointer("/preview/path").and_then(Value::as_str).unwrap_or_default();
            if !path.is_empty() {
                path.clone_into(&mut p.want);
                p.rev += 1;
            }
            let side = |k: &str| row.pointer(&format!("/preview/viewport/{k}")).and_then(Value::as_u64).unwrap_or(0);
            p.size = (side("width"), side("height"));
        }
        if reload != p.reload {
            p.reload = reload;
            p.rev += 1;
        }
    }

    /// The port its page comes through: the wisp's proxy, which is on the task's own computer.
    fn find_page(&mut self) {
        let id = self.preview.task.clone();
        let row = self.task(&id).map_or(Value::Null, row_of);
        let own = self.preview.own.is_some();
        let through = if own { self.preview.own_proxy } else { self.preview.info.as_ref().and_then(|i| port(i, "proxy")) };
        let Some(proxy) = through else {
            self.preview.port = None;
            return self.aim();
        };
        if !own && attached(&row).is_none() && self.run.as_ref().and_then(|r| address_in(&r.said)).is_none() {
            return;
        }
        // it's there already, and a link that opens it once isn't asked for on every word of the task's row
        if self.preview.alone && self.preview.port == Some(proxy) {
            return self.aim();
        }
        let of = crate::more::id_of(&id, self.preview.nth);
        let want = if self.preview.want.is_empty() { "/".to_owned() } else { self.preview.want.clone() };
        self.way_to(&id, proxy, &want.clone(), move |me, r| {
            // another is looked at by now: this one asks again when you're back
            if crate::more::id_of(&me.preview.task, me.preview.nth) != of {
                return;
            }
            match r {
                Ok(w) => {
                    let p = &mut me.preview;
                    p.wrong.clear();
                    p.first = if w.alone && p.want.trim_end_matches('/') == want.trim_end_matches('/') { w.url } else { String::new() };
                    (p.port, p.base, p.alone, p.shown) = (Some(proxy), w.base, w.alone, None);
                }
                Err(e) => (me.preview.port, me.preview.wrong) = (None, e),
            }
            me.aim();
        });
    }

    /// The app wrote something: once it says where it listens, its page can load.
    pub fn run_said(&mut self) {
        let Some(t) = &self.run else { return };
        if self.preview.own.is_some() {
            // it isn't the task's app that's shown here
        } else if t.ended {
            self.preview.port = None;
            self.end_design();
            self.aim();
            let id = self.preview.task.clone();
            self.on(&id).cmd("terminal.run.info", json!({ "id": id }), For::Run(id));
        } else if self.preview.port.is_none()
            && let Some((_, path)) = address_in(&t.said)
        {
            if self.preview.want.is_empty() {
                self.preview.want = path;
            }
            self.find_page();
        }
    }

    pub fn run_app(&mut self, restart: bool) {
        let command = self.preview.cmd.text.trim().to_owned();
        if command.is_empty() {
            return;
        }
        let id = self.preview.task.clone();
        let t = Term::new(Kind::Run, &id, (100, 24));
        self.preview.port = None;
        self.preview.wrong.clear();
        self.on(&id).cmd(
            "terminal.run.start",
            json!({ "id": id, "command": command, "cols": 100, "rows": 24, "restart": restart }),
            For::Started(t.key),
        );
        self.run = Some(t);
        self.aim();
    }

    pub fn stop_app(&mut self) {
        let id = self.preview.task.clone();
        let row = self.task(&id).map_or(Value::Null, row_of);
        if self.preview.own.take().is_some() {
            let at = crate::more::id_of(&id, self.preview.nth);
            self.on(&id).cmd("terminal.preview.attach", json!({ "id": at, "port": 0 }), For::Quiet);
            (self.preview.own_proxy, self.preview.port) = (None, None);
            self.preview.address = TextEdit::new("");
            self.note_page();
            self.find_page();
        } else if attached(&row).is_some() {
            self.on(&id).cmd("terminal.preview.attach", json!({ "id": id, "port": 0 }), For::Other);
        } else {
            self.on(&id).cmd("terminal.close", json!({ "kind": "run", "id": id }), For::Other);
        }
    }

    /// Goes to what was typed over the page.
    pub fn go_to(&mut self) {
        match typed(&self.preview.address.text) {
            None => self.say("The preview shows pages of this task's computer".to_owned()),
            Some((Some(p), path)) if !self.address().starts_with(&format!("localhost:{p}/")) => {
                self.point_to(p, &path);
            }
            Some((_, path)) => {
                self.preview.want = path;
                self.preview.rev += 1;
                self.aim();
            }
        }
    }

    /// A page an answer names, beside the task: only one its own computer serves.
    pub fn show_page(&mut self, url: &str) -> bool {
        let id = self.draft_key().to_owned();
        let Some((port, path)) = crate::door::own_page(url).filter(|_| self.task(&id).is_some() && crate::web::APPS) else { return false };
        self.on(&id).cmd("terminal.preview.attach", json!({ "id": id, "port": port, "path": path }), For::Other);
        self.show(Some(crate::panel::Tab::Preview));
        true
    }

    /// The window is drawn dark or light; the pages inside are told on the next turn.
    pub fn shown_dark(&self, dark: bool) {
        if self.dark_now.replace(dark) != dark
            && let Some(w) = &self.waker
        {
            w();
        }
    }

    pub fn reload_page(&mut self) {
        if self.preview.alone {
            self.preview.port = None;
            return self.find_page();
        }
        self.stage("stage.go('reload')");
    }

    fn stage(&self, js: &str) {
        if let Some(w) = &self.web {
            w.call(js);
        }
    }

    /// Tells the stage what to show now. The web view is made the first time there's a page.
    pub fn aim(&mut self) {
        if self.preview.port.is_some() && crate::web::APPS {
            let alone = self.preview.alone;
            self.web.take_if(|w| w.is_site() != alone);
            if alone {
                self.aim_alone();
            } else if self.web.is_none() {
                self.web = Some(Web::new());
            }
        }
        if self.preview.port.is_some() && self.preview.address.text.is_empty() {
            self.preview.path.clone_from(&self.preview.want);
            self.preview.address = TextEdit::new(self.address());
        }
        let p = &self.preview;
        let pins = self.marks(&p.task, "");
        let to = json!({
            "url": self.page_url(),
            "rev": p.rev, "w": p.size.0, "h": p.size.1,
            "tool": p.pointing.then_some(p.tool.id()),
            "dark": self.dark_now.get(),
            "pins": pins,
        });
        if !self.preview.alone {
            self.stage(&format!("window.stage && stage.set({to})"));
        }
        // a phone in its place is pointed at the same way
        self.aim_device();
    }

    /// The page as itself: made again when it's to be another one, or as wide as another screen.
    fn aim_alone(&mut self) {
        let to = (self.preview.rev, self.page_url(), self.preview.size.0);
        if self.web.is_some() && self.preview.shown.as_ref() == Some(&to) {
            return;
        }
        let first = std::mem::take(&mut self.preview.first);
        let url = if first.is_empty() { &to.1 } else { &first };
        self.web = Some(Web::site(url, u16::try_from(to.2).unwrap_or(0)));
        self.preview.shown = Some(to);
        self.link.wake_ms(0);
    }

    /// Where the page loads from here; empty while there's none.
    pub fn page_url(&self) -> String {
        let want = if self.preview.want.is_empty() { "/" } else { &self.preview.want };
        self.preview.port.map_or_else(String::new, |_| format!("{}{want}", self.preview.base))
    }

    /// The page in the browser.
    pub fn page_out(&mut self) {
        let Some(port) = self.preview.port else { return };
        let (id, want) = (self.preview.task.clone(), if self.preview.want.is_empty() { "/" } else { &self.preview.want });
        let url = format!("http://localhost:{port}{want}");
        self.go_out(&id, &url);
    }

    pub fn point(&mut self) {
        if self.preview.pointing {
            self.end_design();
            return;
        }
        self.nav.before.get_or_insert((self.panel.tab, self.panel.w));
        self.preview.pointing = true;
        self.preview.look = Looks::Page;
        self.aim();
    }

    /// Its agent asks you to look at the page (`wisp_preview open`): what it says of it. Not one you've answered, nor
    /// while you're looking.
    #[must_use]
    pub fn page_ask(&self, id: &str) -> Option<String> {
        let (seq, path, note) = asked(self.task(id)?)?;
        let news = self.page_asks.get(id).is_none_or(|was| seq > *was);
        (news && self.panel.tab != Some(crate::panel::Tab::Preview)).then_some(if note.is_empty() { path } else { note })
    }

    /// It has your answer: a press, its page opened some other way, or a message to it. Said to its wisp too, so your
    /// other apps don't ask it again.
    pub fn page_answered(&mut self, id: &str) {
        let Some((seq, ..)) = self.task(id).and_then(asked) else { return };
        if self.page_asks.get(id).is_some_and(|was| seq <= *was) {
            return;
        }
        self.page_asks.insert(id.to_owned(), seq);
        self.keep();
        // an older wisp doesn't know the word: this app remembers all the same
        self.on(id).cmd("terminal.preview.answered", json!({ "id": id, "seq": seq }), For::Quiet);
    }

    /// Yes: the page beside the task, to use as it is. Nothing runs yet: its app is started. No: gone until it asks again.
    pub fn answer_page(&mut self, id: &str, yes: bool) {
        let Some((_, path, _)) = self.task(id).and_then(asked) else { return };
        self.page_answered(id);
        if !yes {
            return;
        }
        self.show(Some(crate::panel::Tab::Preview));
        self.preview.start = true;
        if !path.is_empty() {
            self.start_at(path);
            self.preview.rev += 1;
            self.aim();
        }
    }

    /// Straight to pointing at the page, for what's asked to be edited that way.
    pub fn design(&mut self) {
        if self.designing() {
            self.end_design();
            return;
        }
        self.nav.before = Some((self.panel.tab, self.panel.w));
        self.show_nth(crate::panel::Tab::Preview, self.nth(crate::panel::Tab::Preview));
        self.preview.pointing = false;
        self.point();
    }

    /// Pointing at the page.
    pub fn designing(&self) -> bool {
        self.preview.pointing && self.panel.tab == Some(crate::panel::Tab::Preview)
    }

    /// Everything where it was before pointing began.
    pub fn end_design(&mut self) {
        let was = self.nav.before.take();
        if !self.preview.pointing {
            return;
        }
        self.preview.pointing = false;
        self.aim();
        if let Some((tab, w)) = was {
            self.panel.w = w;
            if self.panel.tab != tab {
                self.show(tab);
            }
        }
    }

    /// What the stage said: where the page is, and the notes made on it.
    pub fn poll_web(&mut self) -> bool {
        self.fill_web();
        if self.preview.told != self.dark_now.get() {
            self.preview.told = self.dark_now.get();
            self.aim();
        }
        let said = self.web.as_ref().map_or_else(Vec::new, Web::take);
        for m in &said {
            match s(m, "t") {
                "out" => self.visit = Some(s(m, "url").to_owned()),
                "stage" => self.aim(),
                "ready" | "page" => {
                    s(m, "path").clone_into(&mut self.preview.path);
                    self.preview.address = TextEdit::new(self.address());
                    self.note_page();
                }
                "tool" if s(m, "tool").is_empty() => {
                    self.end_design();
                }
                "note" => self.pin(m),
                "log" => self.logged(m),
                "shot" => self.shot(m.get("ref").and_then(Value::as_u64).unwrap_or(0), s(m, "shot")),
                _ => {}
            }
        }
        !said.is_empty()
    }

    /// The page's place was drawn: the page goes in it.
    pub fn fill_web(&mut self) {
        let waker = self.waker.clone();
        if let Some(Err(e)) = self.web.as_mut().map(|w| w.fill(waker)) {
            self.preview.wrong = e;
            self.web = None;
        }
    }

    /// A press of Shot: the page as it is, and what to change on it.
    pub fn whole_page(&mut self) {
        if self.device_on() {
            self.device_shot();
        } else {
            self.stage("stage.go('shot')");
        }
    }

    pub fn page_back(&self, on: bool) {
        self.stage(match (self.preview.alone, on) {
            (true, true) => "history.forward()",
            (true, false) => "history.back()",
            (false, true) => "stage.go('forward')",
            (false, false) => "stage.go('back')",
        });
    }

    /// The page's own log, with the address people know instead of the proxy's.
    fn logged(&mut self, m: &Value) {
        let (from, to) = (self.preview.base.split_once("://").map_or_else(String::new, |x| x.1.to_owned()), self.address());
        let to = to.split('/').next().unwrap_or_default().to_owned();
        for x in crate::member::all(m, "lines") {
            let level = if s(x, "level") == "load" { "page" } else { s(x, "level") };
            let text: String = s(x, "text").chars().take(2000).collect();
            let text = if from.is_empty() || to.is_empty() { text } else { text.replace(&from, &to) };
            self.preview.log.push(Line { level: level.to_owned(), text });
        }
        let much = self.preview.log.len().saturating_sub(500);
        self.preview.log.drain(..much);
    }

    fn pin(&mut self, m: &Value) {
        let key = self.preview.task.clone();
        let mut on = m.clone();
        let shot = on.as_object_mut().and_then(|o| o.remove("shot")).and_then(|v| v.as_str().map(str::to_owned));
        let n = self.next_note(&key);
        // it's in your message now, so that shows
        self.panel.wide = false;
        self.pins.entry(key.clone()).or_default().push(Pin { n, words: s(m, "note").to_owned(), on, shot: None, sent: None });
        if let Some(d) = shot {
            self.picture(&key, n, &d);
        }
        self.aim();
    }

    /// The page's picture of what a note is about came after it.
    fn shot(&self, at: u64, data: &str) {
        let task = &self.preview.task;
        let of = |p: &&Pin| p.on.get("ref").and_then(Value::as_u64) == Some(at);
        if let Some(p) = self.pins.get(task).into_iter().flatten().find(of) {
            self.picture(task, p.n, data);
        }
    }

    pub fn shot_up(&mut self, task: &str, n: u64, r: Result<Value, String>) {
        // a picture that couldn't go up is left out: the note says no screenshot then
        if let (Some(p), Ok(v)) = (self.pins.get_mut(task).and_then(|l| l.iter_mut().find(|p| p.n == n)), r) {
            p.shot = Some(json!({ "id": s(&v, "id"), "name": s(&v, "name"), "mime": s(&v, "mime"), "size": v["size"] }));
        }
    }

    /// The task's own page is where the panel looks now.
    pub fn sees_preview(&self) -> bool {
        self.panel.tab == Some(Tab::Preview) && matches!(&self.page, Page::Task(id) if *id == self.preview.task)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_found_in_what_the_app_says() {
        assert_eq!(address_in("  Local:   http://localhost:\x1b[1m5173\x1b[22m/app"), Some((5173, "/app".into())));
        assert_eq!(address_in("see https://example.com:80/, on http://0.0.0.0:3000."), Some((3000, "/".into())));
        assert_eq!(address_in("nothing yet"), None);
        assert_eq!(typed("pricing?a=1"), Some((None, "/pricing?a=1".into())));
        assert_eq!(typed("localhost:8080/x"), Some((Some(8080), "/x".into())));
        assert_eq!(typed("https://example.com"), None);
    }
}
