//! Which wisp this window shows, and getting to it: the one on this computer is started when it isn't running, as the
//! desktop app does; one on another computer is reached at its address. What this window remembers is kept beside.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rune::TextEdit;
use serde_json::{Map, Value, json};
use wisp_view::model::s;

use crate::link::{Link, News};
use crate::review::Comment;
use crate::state::{App, Page};

/// The wisp on this computer.
pub const HOME: &str = "http://127.0.0.1:4477";
/// How long a wisp may take to come up: its first start migrates and imports.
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

/// The wisp this app started. Its end of the pipe closes with this process, however that ends, and the wisp stops then
/// (`WISP_EXIT_WITH_STDIN`).
type Ours = Arc<Mutex<Option<(Child, Option<ChildStdin>)>>>;

pub struct Here {
    pub url: String,
    pub stage: Stage,
    /// the address being typed
    pub at: TextEdit,
    ours: Ours,
}

impl Here {
    #[must_use]
    pub fn new(url: &str) -> Self {
        Self { url: url.to_owned(), stage: Stage::Looking, at: TextEdit::new(short(url)), ours: Ours::default() }
    }
}

/// An address without what every one of them starts with.
#[must_use]
pub fn short(url: &str) -> &str {
    url.trim_start_matches("http://")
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

fn kept_in() -> Option<PathBuf> {
    let of = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = of("WISP_NATIVE_HOME") {
        return Some(dir.join("window.json"));
    }
    let base = if cfg!(target_os = "macos") {
        of("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        of("APPDATA")?
    } else {
        of("XDG_CONFIG_HOME").or_else(|| Some(of("HOME")?.join(".config")))?
    };
    Some(base.join("dev.wisp.native/window.json"))
}

/// Which of the things to remember came last: a slow write never goes over a newer one.
static KEPT: AtomicU64 = AtomicU64::new(1);
static WRITTEN: Mutex<u64> = Mutex::new(0);

fn put(v: &Value, at: u64) {
    let Some(p) = kept_in() else { return };
    let mut last = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    if at < *last {
        return;
    }
    *last = at;
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // whole or not at all: a window that dies while it writes keeps what it had
    let new = p.with_extension("new");
    if std::fs::write(&new, v.to_string()).is_ok() {
        let _ = std::fs::rename(new, p);
    }
}

/// What this window remembered: its address and its light or dark.
#[must_use]
pub fn kept() -> Value {
    kept_in().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

/// Asks a wisp whether it's there: `Ok` when it is, else why not.
fn asks(agent: &ureq::Agent, url: &str) -> Result<(), Option<String>> {
    let got = agent.get(format!("{url}/api/health")).call().map_err(|_| None)?;
    match got.status().as_u16() {
        401 | 403 => {
            Err(Some("That wisp asks you to sign in. Add its computer in the wisp on this one, and its tasks show here.".to_owned()))
        }
        200 => {
            let v: Value = got.into_body().read_json().unwrap_or(Value::Null);
            if s(&v, "name") == "wisp" { Ok(()) } else { Err(Some("What answers there isn't a wisp.".to_owned())) }
        }
        _ => Err(Some("What answers there isn't a wisp.".to_owned())),
    }
}

/// `wisp serve`, with the PATH a terminal has: an app opened from the Dock has almost none, and the agents need it.
fn command() -> Command {
    if let Some(c) = std::env::var_os("WISP_NATIVE_SERVE") {
        let mut sh = Command::new("/bin/sh");
        sh.arg("-c").arg(c);
        return sh;
    }
    if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "wisp serve"]);
        return c;
    }
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let mut c = Command::new(shell);
    c.args(["-l", "-i", "-c", "exec wisp serve"]);
    c
}

fn start(ours: &Ours) -> Result<(), String> {
    let mut child = command()
        .env("WISP_EXIT_WITH_STDIN", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("wisp couldn't start: {e}"))?;
    let pipe = child.stdin.take();
    *ours.lock().unwrap_or_else(PoisonError::into_inner) = Some((child, pipe));
    Ok(())
}

/// Why the wisp this app started ended, or None while it runs.
fn ended(ours: &Ours, said: &Mutex<String>) -> Option<String> {
    let mut o = ours.lock().unwrap_or_else(PoisonError::into_inner);
    let (child, _) = o.as_mut()?;
    let code = child.try_wait().ok().flatten()?.code();
    *o = None;
    if code == Some(127) {
        return Some("wisp isn't installed on this computer yet.".to_owned());
    }
    let said = said.lock().unwrap_or_else(PoisonError::into_inner);
    let last = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("It said nothing.").trim();
    Some(format!("wisp stopped as it started. {last}"))
}

/// Finds the wisp at `url`, starting the one on this computer when `may`.
fn look(url: &str, may: bool, ours: &Ours, tell: &dyn Fn(Stage)) {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(4))).build().into();
    match asks(&agent, url) {
        Ok(()) => return tell(Stage::Up),
        Err(Some(why)) => return tell(Stage::Gone(why)),
        Err(None) if !may => return tell(Stage::Gone(format!("Nothing answers at {}.", short(url)))),
        Err(None) => {}
    }
    tell(Stage::Starting);
    if let Err(e) = start(ours) {
        return tell(Stage::Gone(e));
    }
    let said = Arc::new(Mutex::new(String::new()));
    let err = ours.lock().unwrap_or_else(PoisonError::into_inner).as_mut().and_then(|c| c.0.stderr.take());
    if let Some(mut err) = err {
        // read for as long as it runs, or its pipe fills and it stops; only the end is kept
        let said = said.clone();
        std::thread::spawn(move || {
            let mut b = [0_u8; 4096];
            while let Ok(n @ 1..) = err.read(&mut b) {
                let mut s = said.lock().unwrap_or_else(PoisonError::into_inner);
                s.push_str(&String::from_utf8_lossy(&b[..n]));
                if s.len() > 16_384 {
                    let from = (s.len() - 4096..s.len()).find(|i| s.is_char_boundary(*i)).unwrap_or(0);
                    s.drain(..from);
                }
            }
        });
    }
    let since = Instant::now();
    while since.elapsed() < COMING {
        if asks(&agent, url).is_ok() {
            return tell(Stage::Up);
        }
        if let Some(why) = ended(ours, &said) {
            return tell(Stage::Gone(why));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    tell(Stage::Gone("wisp is taking too long to start.".to_owned()));
}

impl App {
    /// Looks for its wisp without holding the window up.
    pub fn look_here(&mut self) {
        self.here.stage = Stage::Looking;
        let (url, ours, link) = (self.here.url.clone(), self.here.ours.clone(), self.link.clone());
        let may = std::env::var_os("WISP_NATIVE_SERVE").is_some() || (url == HOME && std::env::var_os("WISP_URL").is_none());
        std::thread::spawn(move || look(&url, may, &ours, &|st| link.tell(News::Here(st))));
    }

    pub fn here_is(&mut self, st: Stage) {
        // it wasn't up when the link first tried: it would wait its turn to try again
        let late = self.here.stage == Stage::Starting && st == Stage::Up && !self.loaded;
        self.here.stage = st;
        if late {
            let url = self.here.url.clone();
            self.connect(&url);
        }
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
        let mut new = Self::at(url);
        new.here.ours = self.here.ours.clone();
        new.here.stage = Stage::Looking;
        new.dark = self.dark;
        (new.size, new.spells) = (self.size, self.spells);
        (new.panel.look.sided, new.panel.look.quiet) = (self.panel.look.sided, self.panel.look.quiet);
        new.drafts = std::mem::take(&mut self.drafts);
        new.files = std::mem::take(&mut self.files);
        new.files_made = self.files_made;
        new.clicked = self.clicked.clone();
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
        self.turn_to(Page::Home);
        self.keep();
        self.look_here();
    }

    /// Remembers this window's own things.
    pub fn keep(&self) {
        if self.solo {
            return;
        }
        let (v, at) = (self.to_keep(), KEPT.fetch_add(1, Relaxed));
        std::thread::spawn(move || put(&v, at));
    }

    /// The same before the window goes, when nothing after it may run.
    pub fn keep_now(&self) {
        if self.solo {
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

    fn to_keep(&self) -> Value {
        // an address given for one run isn't this window's own
        let at =
            if std::env::var_os("WISP_URL").is_some() { kept().get("at").cloned().unwrap_or(Value::Null) } else { json!(self.here.url) };
        json!({ "at": at, "middle": self.middle(), "dark": self.dark, "spared": self.spared.1, "mic": self.mic, "size": self.size, "spells": self.spells, "places": self.spot.places(), "cleans": self.cleans, "shut": self.nav.shut, "side": self.nav.w, "folded": self.folded, "keys": self.keys, "lines": [self.stuff.lines, self.stuff.by_task, self.panel.look.sided, self.panel.look.quiet], "sent": self.past.prompts })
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
