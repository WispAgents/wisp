//! Which wisp this window shows, and getting to it: the one on this computer is started when it isn't running, as the
//! desktop app does; one on another computer is reached at its address. What this window remembers is kept beside.

#[cfg(desk)]
use crate::sys::Instant;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rune::TextEdit;
use serde_json::{Map, Value, json};
use wisp_view::model::s;
use wisp_view::sections::Section;

use crate::link::{Link, News};
use crate::net::{self, Ask, Full};
#[cfg(desk)]
use crate::own::Paths;
use crate::own::{self, Me, Tries};
use crate::review::Comment;
use crate::state::{App, Page};

/// How long a wisp may take to come up: its first start migrates and imports.
#[cfg(desk)]
const COMING: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// asking whether it's there
    Looking,
    /// it wasn't: this app started it
    Starting,
    Up,
    /// why there's no wisp to show
    Gone(String),
}

/// The wisp this app started. It isn't tied to this process: a window that closes or crashes mustn't take the agents
/// with it. What stops it is `let_go`, when nothing is left to do.
type Ours = Arc<Mutex<Option<Child>>>;

/// How long a wisp that went quiet has to come back by itself (an update starts it again) before it's started anew.
const BACK: Duration = Duration::from_secs(5);
/// Started again this often in ten minutes, it's broken: that's said, not tried forever.
const TRIES: usize = 3;

/// An address of this computer's own.
#[must_use]
pub fn near(url: &str) -> bool {
    ["//127.0.0.1", "//localhost", "//[::1]"].iter().any(|h| url.contains(h))
}

pub struct Here {
    pub url: String,
    /// what the wisp there calls its computer, once it has answered
    pub called: String,
    pub stage: Stage,
    /// the address being typed
    pub at: TextEdit,
    ours: Ours,
    /// the process of the wisp an app like this one started: this run's, or an earlier one's that was left working
    pub pid: Option<u64>,
    /// when it was last started again
    again: Tries,
    /// this app, as it was when it opened
    me: Me,
}

impl Here {
    #[must_use]
    pub fn new(url: &str) -> Self {
        Self {
            url: url.to_owned(),
            called: String::new(),
            stage: Stage::Looking,
            at: TextEdit::new(short(url)),
            ours: Ours::default(),
            pid: None,
            again: Tries::default(),
            me: Me::default(),
        }
    }
}

/// An address without what every one of them starts with.
#[must_use]
pub fn short(url: &str) -> &str {
    url.trim_start_matches("http://").trim_start_matches("https://")
}

/// What was typed, as an address: `http` when it says nothing, and only a computer and its port.
#[must_use]
pub fn address(typed: &str) -> Option<String> {
    let t = typed.trim();
    let (scheme, rest) = t.split_once("://").unwrap_or(("http", t));
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || "-._:[]".contains(c));
    (ok && matches!(scheme, "http" | "https")).then(|| format!("{scheme}://{host}"))
}

/// Names the one task a window is for.
pub const ONE: &str = "WISP_NATIVE_TASK";

/// Set for a window that opens on the task's preview.
const SHOWS: &str = "WISP_NATIVE_PREVIEW";

pub(crate) fn kept_in() -> Option<PathBuf> {
    let of = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = of("WISP_NATIVE_HOME") {
        return Some(dir.join("window.json"));
    }
    #[cfg(target_os = "android")]
    return Some(android()?.join("window.json"));
    #[cfg(not(target_os = "android"))]
    {
        let base = if cfg!(any(target_os = "macos", target_os = "ios")) {
            of("HOME")?.join("Library/Application Support")
        } else if cfg!(windows) {
            of("APPDATA")?
        } else {
            of("XDG_CONFIG_HOME").or_else(|| Some(of("HOME")?.join(".config")))?
        };
        Some(base.join("dev.wisp.native/window.json"))
    }
}

/// The folder Android gives this app, which no other app reads: its process has the app's own name.
#[cfg(target_os = "android")]
fn android() -> Option<PathBuf> {
    let name = std::fs::read("/proc/self/cmdline").ok()?;
    let name = String::from_utf8(name.split(|b| *b == 0 || *b == b':').next()?.to_vec()).ok()?;
    Some(PathBuf::from(format!("/data/data/{name}/files")))
}

/// Which of the things to remember came last: a slow write never goes over a newer one.
static KEPT: AtomicU64 = AtomicU64::new(1);
static WRITTEN: Mutex<u64> = Mutex::new(0);

fn put(v: &Value, at: u64) {
    let mut last = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    if at < *last {
        return;
    }
    *last = at;
    crate::sys::keep("window", kept_in(), &v.to_string());
}

/// What this window remembered: its address and its light or dark.
#[must_use]
pub fn kept() -> Value {
    crate::sys::kept("window", kept_in()).and_then(|b| serde_json::from_str(&b).ok()).unwrap_or(Value::Null)
}

/// A cloud computer that sleeps is woken by the first thing asked of it, and its grid answers once it's up.
#[cfg(not(desk))]
const WAKES: u64 = 90;
/// How long until one that waits for room on its grid is asked again.
#[cfg(not(desk))]
const IN_LINE: u64 = 5_000;

/// Asks a wisp whether it's there.
fn health(url: &str, secs: u64) -> Ask {
    Ask::get(format!("{url}/api/health")).within(secs)
}

/// Its grid has no room for it yet, and keeps its place in line.
#[cfg(any(not(desk), all(test, unix)))]
fn in_line(r: Option<&Full>) -> bool {
    r.is_some_and(|r| r.status == 503 && r.json().is_some_and(|v| v.get("queued") == Some(&Value::Bool(true))))
}

/// Asks until there's an answer that isn't its place in line.
#[cfg(not(desk))]
fn asks(url: String, secs: u64, link: crate::link::Link) {
    net::ask(health(&url, secs), move |r| {
        if in_line(r.as_ref()) {
            return net::later(IN_LINE, move || asks(url, secs, link));
        }
        link.tell(News::Here(match there(r.as_ref()) {
            Ok(pid) => {
                if let Some(p) = pid {
                    link.tell(News::Serves(p, false));
                }
                link.try_now();
                Stage::Up
            }
            Err(why) => Stage::Gone(why.unwrap_or_else(|| format!("Nothing answers at {}.", short(&url)))),
        }));
    });
}

/// `Ok` when it's there, with its process; else why not. `Err(None)`: nothing answered.
fn there(r: Option<&Full>) -> Result<Option<u64>, Option<String>> {
    let r = r.ok_or(None)?;
    match r.status {
        401 | 403 => {
            Err(Some("That wisp asks you to sign in. Add its computer in the wisp on this one, and its tasks show here.".to_owned()))
        }
        200 => {
            let v = r.json().unwrap_or(Value::Null);
            if s(&v, "name") == "wisp" {
                Ok(v.get("pid").and_then(Value::as_u64))
            } else {
                Err(Some("What answers there isn't a wisp.".to_owned()))
            }
        }
        _ => Err(Some("What answers there isn't a wisp.".to_owned())),
    }
}

/// `wisp serve` on this computer: the program the app found, else the one a terminal finds.
#[cfg(desk)]
fn command(url: &str) -> Command {
    if let Some(c) = std::env::var_os("WISP_NATIVE_SERVE") {
        let mut sh = Command::new("/bin/sh");
        sh.arg("-c").arg(c);
        return sh;
    }
    let found = own::program();
    let mut c = Command::new(found.as_ref().map_or_else(|| "wisp".into(), |p| p.bin.clone()));
    c.arg("serve");
    if let Some(p) = &found {
        c.envs(p.env.iter().map(|(k, v)| (k, v)));
        // what it's started from may be a disk image or a folder that goes away: its own stays
        if let Some(d) = p.bin.parent() {
            c.current_dir(d);
        }
    }
    if let Some(port) = url.rsplit(':').next() {
        c.env("WISP_PORT", port);
    }
    c
}

/// What the wisp this app started last says: in a file, as it may outlive the app that would read a pipe.
#[cfg(desk)]
fn log() -> Option<PathBuf> {
    kept_in().map(|p| p.with_file_name("serve.log"))
}

#[cfg(desk)]
fn start(url: &str, ours: &Ours) -> Result<(), String> {
    let said = log().and_then(|p| {
        std::fs::create_dir_all(p.parent()?).ok()?;
        std::fs::File::create(p).ok()
    });
    let paths = Paths::ask(kept_in().map(|p| p.with_file_name("shell-path")));
    let mut c = command(url);
    c.env("WISP_DESKTOP", "native")
        // told the PATH on its input when that comes late, and it lives on when the input closes
        .env("WISP_STDIN_PATH", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(said.map_or_else(Stdio::null, Stdio::from));
    if let Some(p) = &paths.now {
        c.env("PATH", p);
    }
    // a group of its own: Ctrl-C in the terminal that opened the app isn't for it
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    // no console window beside the app
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let mut child = c.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "wisp isn't installed on this computer yet.".to_owned(),
        _ => format!("wisp couldn't start: {e}"),
    })?;
    if let Some(i) = child.stdin.take() {
        paths.tell(i);
    }
    *ours.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
    Ok(())
}

/// Why the wisp this app started ended, or None while it runs.
#[cfg(desk)]
fn ended(ours: &Ours) -> Option<String> {
    let mut o = ours.lock().unwrap_or_else(PoisonError::into_inner);
    let code = o.as_mut()?.try_wait().ok().flatten()?.code();
    *o = None;
    if code == Some(127) {
        return Some("wisp isn't installed on this computer yet.".to_owned());
    }
    let said = log().and_then(|p| std::fs::read(p).ok()).map_or_else(String::new, |b| String::from_utf8_lossy(&b).into_owned());
    let last = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("It said nothing.").trim();
    Some(format!("wisp stopped as it started. {last}"))
}

#[cfg(desk)]
/// Finds the wisp at `url`, starting the one on this computer when `may`.
fn look(url: &str, may: bool, ours: &Ours, tell: &dyn Fn(Stage), whose: &dyn Fn(u64, bool)) {
    let asks = || there(net::wait(health(url, 4)).as_ref());
    match asks() {
        Ok(pid) => {
            if let Some(p) = pid {
                whose(p, false);
            }
            return tell(Stage::Up);
        }
        Err(Some(why)) => return tell(Stage::Gone(why)),
        Err(None) if !may => return tell(Stage::Gone(format!("Nothing answers at {}.", short(url)))),
        Err(None) => {}
    }
    tell(Stage::Starting);
    if let Err(e) = start(url, ours) {
        return tell(Stage::Gone(e));
    }
    let since = Instant::now();
    while since.elapsed() < COMING {
        if let Ok(pid) = asks() {
            if let Some(p) = pid {
                whose(p, true);
            }
            return tell(Stage::Up);
        }
        if let Some(why) = ended(ours) {
            return tell(Stage::Gone(why));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    tell(Stage::Gone("wisp is taking too long to start.".to_owned()));
}

/// Whether a task of this computer still needs its wisp.
fn needed(t: &Value) -> bool {
    let far = !s(t, crate::far::FROM).is_empty();
    let sec = wisp_view::sections::Section::of(t);
    !far && (matches!(s(t, "state"), "running" | "starting" | "queued" | "waiting" | "asking")
        || matches!(sec, wisp_view::sections::Section::Working | wisp_view::sections::Section::Scheduled))
}

/// Whether the wisp at this address is this app's to start and to stop: only the one on this computer.
fn own(url: &str) -> bool {
    cfg!(desk) && (std::env::var_os("WISP_NATIVE_SERVE").is_some() || (url == own::home() && std::env::var_os("WISP_URL").is_none()))
}

/// Asks a wisp to finish: it stops its agents, then itself.
fn finish(pid: u64) {
    if cfg!(windows) {
        let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    } else {
        let _ = Command::new("/bin/kill").args(["-TERM", &pid.to_string()]).stderr(Stdio::null()).status();
    }
}

impl App {
    /// Looks for its wisp without holding the window up.
    pub fn look_here(&mut self) {
        // a phone with no computer yet has nowhere to look
        self.here.stage = if self.here.url.is_empty() { Stage::Gone(String::new()) } else { Stage::Looking };
        if self.here.url.is_empty() {
            return;
        }
        self.look_after(Duration::ZERO);
    }

    fn look_after(&self, wait: Duration) {
        let (url, ours, link) = (self.here.url.clone(), self.here.ours.clone(), self.link.clone());
        let may = own(&url);
        #[cfg(desk)]
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            look(&url, may, &ours, &|st| link.tell(News::Here(st)), &|pid, new| link.tell(News::Serves(pid, new)));
        });
        // a phone or a page starts no wisp: it's there or it isn't
        #[cfg(not(desk))]
        {
            let secs = if self.pocket.current().is_some_and(crate::pocket::in_cloud) { WAKES } else { 4 };
            net::later(u64::try_from(wait.as_millis()).unwrap_or(0), move || {
                let _ = (may, ours);
                asks(url, secs, link);
            });
        }
    }

    /// The wisp that answers is this process. One this app started is remembered, so the next run knows it for its own.
    pub fn serves(&mut self, pid: u64, new: bool) {
        if !own(&self.here.url) {
            return;
        }
        let mine = new || kept().get("serves").and_then(Value::as_u64) == Some(pid);
        self.here.pid = mine.then_some(pid);
        self.keep();
    }

    /// The line to the wisp went. One this app runs is started again if it doesn't come back by itself.
    pub fn went_quiet(&mut self) {
        // an update took it down: this window is the old one, and the new one opens in its place
        if own(&self.here.url) && self.newer_app() {
            return;
        }
        if self.here.pid.is_none() || !own(&self.here.url) || self.here.stage != Stage::Up {
            return;
        }
        if !self.here.again.once_more(TRIES) {
            self.here.pid = None;
            return self.say("wisp keeps stopping on this computer. Restart the app to try once more".to_owned());
        }
        self.look_after(BACK);
    }

    /// Whether an update put a newer app here: this one then ends and the newer one opens. Windows' installer closes the
    /// app and opens the new one itself, and so does the `wisp` npm brought: there it's enough to go, and not to start
    /// the old wisp under their hands.
    fn newer_app(&mut self) -> bool {
        let new = self.here.me.replaced();
        let taken = self.here.pid.is_some() && s(self.got("update"), "status") == "restarting" && (cfg!(windows) || !own::has_its_own());
        if self.solo || !(new || taken) {
            return false;
        }
        self.here.pid = None;
        self.keep_now();
        self.make_way = Some(new);
        true
    }

    /// Ends this app for the newer one, on the next beat. `true`: it's this app's to open it.
    pub fn go_for_newer(&mut self, tx: &mut rune::Tx) {
        match self.make_way.take() {
            Some(true) if !cfg!(windows) && !own::start_after_me() => tx.relaunch(),
            Some(_) => tx.quit(),
            None => {}
        }
    }

    /// The app closes. The wisp it started goes with it only when there's nothing left for it to do: an agent that
    /// works, a question that's open, or a task that's due keeps it up, and the next window finds it there.
    pub fn let_go(&mut self) {
        let Some(pid) = self.here.pid.filter(|_| !self.solo) else { return };
        // a crew member with a schedule or something to listen to works while nobody looks
        let on_call = |m: &Value| !s(m, "cron").is_empty() || m.get("on").and_then(Value::as_array).is_some_and(|x| !x.is_empty());
        if self.loaded && !self.tasks.rows.values().any(needed) && !self.crew.iter().any(on_call) {
            finish(pid);
        }
    }

    pub fn here_is(&mut self, st: Stage) {
        // it wasn't up when the link first tried: it would wait its turn to try again
        let late = self.here.stage == Stage::Starting && st == Stage::Up && !self.loaded;
        self.here.stage = st;
        if late {
            let url = self.here.url.clone();
            self.connect(&url);
            self.here.stage = Stage::Up;
        }
    }

    /// A new task, ready to be written.
    pub fn new_task(&mut self, tx: &mut rune::Tx) {
        self.go(Page::New);
        tx.focus("prompt", false);
    }

    /// This task in a window of its own: another run of this app, so each has its own place and size.
    pub fn own_window(&mut self, id: &str) {
        self.another_window(id, "");
    }

    /// The preview you're looking at, in a window of its own beside this one.
    pub fn preview_window(&mut self) {
        let id = self.preview.task.clone();
        let path = if self.preview.path.is_empty() { "/".to_owned() } else { self.preview.path.clone() };
        self.show(None);
        self.another_window(&id, &path);
    }

    /// In a window that opened on a preview: once its task is up, the page it was on.
    pub fn open_shown(&mut self) {
        if let Some(path) = self.solo.then(|| std::env::var(SHOWS).ok()).flatten().filter(|p| !p.is_empty()) {
            self.show(Some(crate::panel::Tab::Preview));
            self.start_at(path);
        }
    }

    /// A newer wisp, put in place of this one: asked first when it would stop tasks that work.
    pub fn update(&mut self) {
        let u = self.got("update");
        let (new, running) =
            (wisp_view::model::s(u, "latest").to_owned(), u.get("running").and_then(serde_json::Value::as_i64).unwrap_or(0));
        let go = |s: &mut Self, force: bool| {
            s.act("update.install", serde_json::json!({ "force": force }), "Updating wisp. It starts again by itself", &["update"]);
        };
        if running == 0 {
            return go(self, false);
        }
        let stops = crate::review::count(running, "working task");
        self.sure(&format!("Update wisp to {new}?"), &format!("It starts again, and {stops} will be stopped."), "Update", move |s| {
            go(s, true);
        });
    }

    #[cfg(not(desk))]
    fn another_window(&mut self, id: &str, _: &str) {
        // a browser's own window is a tab
        self.visit = Some(format!("{}{}", self.here.url, crate::route::path_of(&Page::Task(id.to_owned()))));
    }

    #[cfg(desk)]
    fn another_window(&mut self, id: &str, shows: &str) {
        let run = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .env("WISP_URL", &self.here.url)
                .env(ONE, id)
                .env(SHOWS, shows)
                .stdin(std::process::Stdio::null())
                .spawn()
        });
        match run {
            // waited for, so nothing of it is left once it's closed
            Ok(mut c) => drop(std::thread::spawn(move || c.wait())),
            Err(_) => self.say("The window couldn't open".to_owned()),
        }
    }

    /// Shows the wisp at `url` in this window. What was typed here and what this app started stay.
    pub fn connect(&mut self, url: &str) {
        self.link.close();
        for f in self.far.values() {
            f.link.close();
        }
        let mine = self.to_keep();
        let mut new = Self::at(url);
        new.as_kept(&mine);
        (new.keeps, new.solo) = (self.keeps, self.solo);
        new.here.ours = self.here.ours.clone();
        // the same wisp, reached again: still this app's own
        if url == self.here.url {
            new.here.pid = self.here.pid;
            new.here.again = std::mem::take(&mut self.here.again);
        }
        std::mem::swap(&mut new.here.me, &mut self.here.me);
        new.told = self.told.clone();
        new.menu = self.menu.take();
        new.here.stage = Stage::Looking;
        new.drafts = std::mem::take(&mut self.drafts);
        new.files = std::mem::take(&mut self.files);
        new.files_made = self.files_made;
        new.clicked = self.clicked.clone();
        new.pocket = std::mem::take(&mut self.pocket);
        if let Some(w) = self.waker.clone() {
            new.link.waker(&w);
            new.waker = Some(w);
        }
        *self = new;
    }

    /// The address typed, tried at once.
    pub fn connect_typed(&mut self) {
        let Some(url) = address(&self.here.at.text) else {
            return self.say("That isn't an address. Try 192.168.1.20:4477".to_owned());
        };
        self.connect(&url);
        self.turn_to(Page::New);
        self.keep();
        self.look_here();
    }

    /// Remembers this window's own things.
    pub fn keep(&self) {
        if self.solo || !self.keeps {
            return;
        }
        let (v, at) = (self.to_keep(), KEPT.fetch_add(1, Relaxed));
        crate::net::apart(move || put(&v, at));
    }

    /// Keeps what you write a second after you stop, so an app that's ended without a word loses a second of it at most.
    pub fn words_due(&mut self) {
        let key = self.draft_key();
        let now = self.drafts.get(key).map_or("", |d| d.text.as_str());
        if now != self.writing.0 {
            self.writing = (now.to_owned(), Some(crate::sys::Instant::now()));
            self.link.wake_ms(1050);
        } else if self.writing.1.is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(1)) {
            self.writing.1 = None;
            self.keep();
        }
    }

    /// The same before the window goes, when nothing after it may run.
    pub fn keep_now(&self) {
        if self.solo || !self.keeps {
            return;
        }
        put(&self.to_keep(), KEPT.fetch_add(1, Relaxed));
    }

    /// What you were in the middle of: words not sent, comments not sent, findings you said no to.
    fn middle(&self) -> Value {
        let words = |d: &rune::TextEdit| Some(d.text.clone()).filter(|t| !t.trim().is_empty());
        let drafts: Map<String, Value> = self.drafts.iter().filter_map(|(k, d)| Some((k.clone(), json!(words(d)?)))).collect();
        let list = |c: &Vec<Comment>| c.iter().map(Comment::kept).collect::<Vec<_>>();
        let said: Map<String, Value> = self.comments.iter().filter(|x| !x.1.is_empty()).map(|(k, c)| (k.clone(), json!(list(c)))).collect();
        let gone: Map<String, Value> = self.gone.iter().filter(|x| !x.1.is_empty()).map(|(k, g)| (k.clone(), json!(g))).collect();
        json!({ "drafts": drafts, "said": said, "gone": gone })
    }

    /// Back in the middle of it, when a window opens.
    pub fn take_up(&mut self, v: &Value) {
        let of = |k: &str| v.get(k).and_then(Value::as_object).cloned().into_iter().flatten();
        self.drafts.extend(of("drafts").filter_map(|(k, t)| Some((k, rune::TextEdit::new(t.as_str()?)))));
        let list = |c: &Value| c.as_array().into_iter().flatten().map(Comment::from_kept).collect();
        self.comments = of("said").map(|(k, c)| (k, list(&c))).collect();
        self.gone = of("gone").filter_map(|(k, g)| Some((k, serde_json::from_value(g).ok()?))).collect();
    }

    /// The task you're on, for the next window to open at; until the first list came, the one this window is to open at.
    fn was_on(&self) -> Option<&str> {
        match &self.page {
            Page::Task(id) => Some(id),
            _ => self.back_to.as_deref(),
        }
    }

    /// The window opens at the task you left it on, unless you've gone somewhere since or it's out of the way.
    pub fn back_on(&mut self) {
        let Some(id) = self.back_to.take() else { return };
        let there = self.task(&id).is_some_and(|t| !matches!(Section::of(t), Section::Done | Section::Archived | Section::Later));
        if self.page == Page::New && there {
            self.go(Page::Task(id));
        }
    }

    fn to_keep(&self) -> Value {
        // an address given for one run isn't this window's own
        let at =
            if std::env::var_os("WISP_URL").is_some() { kept().get("at").cloned().unwrap_or(Value::Null) } else { json!(self.here.url) };
        json!({ "at": at, "middle": self.middle(), "dark": self.dark, "theme": self.theme, "spared": self.spared.1, "pageAsks": self.page_asks, "mic": self.mic, "size": self.size, "spells": self.spells, "places": self.spot.places(), "cleans": self.cleans, "noTips": self.no_tips, "cut": self.cut.answered, "shut": self.nav.shut, "pad": [self.pad.board, self.pad.project], "side": self.nav.w, "folded": self.folded, "keys": self.keys, "lines": [self.stuff.lines, self.stuff.by_task, self.panel.look.sided, self.panel.look.quiet], "sent": self.past.prompts, "activity": [self.panel.activity && !self.narrow.get(), self.panel.list], "shapes": self.pics.shapes, "serves": self.here.pid, "open": self.was_on(), "tiles": [self.tiles.at, crate::tiles::kept(&self.tiles.cols), self.tiles.part.as_ref().or(self.tiles.back.as_ref())], "more": self.kept_more(), "panels": self.kept_layouts() })
    }
}

/// The link's end that says something came.
impl Link {
    pub fn tell(&self, n: News) {
        self.put(n);
    }
}

#[cfg(test)]
mod tests {
    /// Quitting ends an idle wisp this app started, and leaves one that works.
    #[cfg(unix)]
    #[test]
    fn a_cloud_computer_in_line_is_asked_again_and_one_that_failed_is_not() {
        let r = |status, body: serde_json::Value| crate::net::Full { status, body: body.to_string().into_bytes() };
        assert!(super::in_line(Some(&r(503, serde_json::json!({ "queued": true, "position": 2 })))));
        assert!(!super::in_line(Some(&r(503, serde_json::json!({ "error": "It stopped as it started." })))));
        assert!(!super::in_line(None));
    }

    #[test]
    fn a_test_never_writes_over_what_the_app_keeps() {
        assert!(!crate::state::App::with(crate::link::Link::offline()).keeps);
    }

    #[test]
    fn quitting_stops_its_wisp_only_when_nothing_works() {
        let quit = |state: &str| {
            let mut c = std::process::Command::new("sleep").arg("30").spawn().unwrap();
            let mut a = crate::state::App::at("http://127.0.0.1:9");
            a.here.pid = Some(u64::from(c.id()));
            a.loaded = true;
            a.tasks.rows.insert("t".to_owned(), serde_json::json!({ "id": "t", "state": state }));
            a.let_go();
            std::thread::sleep(std::time::Duration::from_millis(300));
            let gone = c.try_wait().unwrap().is_some();
            let _ = c.kill();
            let _ = c.wait();
            gone
        };
        assert!(quit("done"));
        assert!(!quit("running"));
    }

    #[test]
    fn a_wisp_stays_up_for_work_and_not_for_what_is_done() {
        let of = |v: serde_json::Value| super::needed(&v);
        assert!(of(serde_json::json!({ "state": "running" })) && of(serde_json::json!({ "state": "waiting" })));
        assert!(!of(serde_json::json!({ "state": "done" })) && !of(serde_json::json!({ "state": "review" })));
        assert!(!of(serde_json::json!({ "state": "running", crate::far::FROM: "studio" })), "that's another computer's");
    }

    use super::address;

    #[test]
    fn an_address_is_a_computer_and_its_port() {
        let is = |t: &str, a: &str| assert_eq!(address(t).as_deref(), Some(a), "{t}");
        is(" 192.168.1.20:4477/ ", "http://192.168.1.20:4477");
        is("https://box.example.dev/#/s/1", "https://box.example.dev");
        is("localhost:4477", "http://localhost:4477");
        for no in ["", "http://", "my box", "file:///etc/passwd", "a@b"] {
            assert_eq!(address(no), None, "{no}");
        }
    }
}
