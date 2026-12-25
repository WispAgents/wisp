//! An app of My Stuff, running in the window: on its own address, in a page that can't leave it. What it asks of wisp
//! is checked here against what you allowed; what it wants changed waits for you. The calls and the shapes they answer
//! with are the ones apps already made speak (`plugins/stuff/api/src/pane.rs`).

use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use wisp_stuff_api::pane::{PANE_CALLS, PANE_USES};
use wisp_view::model::s;
use wisp_view::sections::project_of_row;

use crate::desk::Sheet;
use crate::link::{For, Then};
use crate::net::Ask;
use crate::state::{App, Page, now_ms};
use crate::stuff::has;
use crate::web::Web;

/// The most an app can start or change in a minute, whatever became of it.
const WRITES: usize = 6;
/// The longest words one call can carry.
const LONG: usize = 20_000;
const MINUTE: i64 = 60_000;

/// Something the app asked, by the number its answer goes to.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: u64,
    pub method: String,
    pub args: Vec<Value>,
}

/// What a call asks for, its words checked and cut to size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Tasks,
    Task(String),
    Watch,
    Launch { prompt: String, project: String },
    Say(String, String),
    Settle(String),
    Prs,
    Crew,
    Usage,
}

impl Asked {
    /// Whether it changes something: only so many a minute, and only with your word on it.
    fn writes(&self) -> bool {
        matches!(self, Self::Launch { .. } | Self::Say(..) | Self::Settle(_))
    }
}

fn words(v: Option<&Value>, most: usize) -> Option<String> {
    v.and_then(Value::as_str).filter(|t| !t.trim().is_empty()).map(|t| t.chars().take(most).collect())
}

/// What a method needs you to have allowed.
#[must_use]
pub fn need(method: &str) -> Option<&'static str> {
    PANE_CALLS.iter().find(|c| c.0 == method).map(|c| c.1)
}

/// A call read as what it asks for, or why it can't be.
pub fn asked(c: &Call) -> Result<Asked, String> {
    let (a, b) = (c.args.first(), c.args.get(1));
    let id = || words(a, 40).ok_or_else(|| format!("{}(id) needs a task id.", c.method));
    Ok(match c.method.as_str() {
        "tasks.list" => Asked::Tasks,
        "tasks.get" => Asked::Task(id()?),
        "tasks.watch" => Asked::Watch,
        "tasks.done" => Asked::Settle(id()?),
        "tasks.followUp" => match (words(a, 40), words(b, LONG)) {
            (Some(id), Some(text)) => Asked::Say(id, text),
            _ => return Err("tasks.followUp(id, text) needs a task id and some text.".to_owned()),
        },
        "tasks.launch" => {
            let of = |k: &str, n: usize| words(a.and_then(|a| a.get(k)), n);
            let prompt = words(a, LONG).or_else(|| of("prompt", LONG));
            Asked::Launch {
                prompt: prompt.ok_or("tasks.launch({ prompt, project }) needs a prompt.")?,
                project: of("project", 200).unwrap_or_default(),
            }
        }
        "prs.list" => Asked::Prs,
        "crew.list" => Asked::Crew,
        "usage.accounts" => Asked::Usage,
        m => {
            let all: Vec<&str> = PANE_CALLS.iter().map(|c| c.0).collect();
            let m: String = m.chars().take(60).collect();
            return Err(format!("wisp has no {m}(). Panes can call: {}.", all.join(", ")));
        }
    })
}

/// Where the app is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum At {
    /// a page of its own
    Page,
    /// beside this task
    Task(String),
}

/// The app running in the window: one at a time.
pub struct Pane {
    pub id: String,
    pub at: At,
    /// where it's served, once it is
    pub url: String,
    pub wrong: String,
    pub web: Option<Web>,
    /// where it opens in a tab, when it can't run in here
    pub tab: String,
    /// its address opens it once: loading it again asks for another
    once: bool,
    /// drawn dark, as it was last told
    dark: Option<bool>,
    /// it wants to know when the tasks change, and what it was last told
    watching: bool,
    told: String,
    writes: Vec<i64>,
    /// calls waiting for your word on what it may see
    held: Vec<Call>,
    refused: bool,
}

fn list(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// Where an app opens from here.
pub struct Door {
    pub url: String,
    /// it can be shown in here
    inside: bool,
    pub once: bool,
}

/// `http://localhost:4100/a` is port 4100 and `/a`.
fn port_of(url: &str) -> Option<(u16, String)> {
    let rest = url.split_once("://").map_or(url, |x| x.1);
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let port = host.rsplit_once(':')?.1.parse().ok()?;
    Some((port, if path.is_empty() { "/".to_owned() } else { path.to_owned() }))
}

/// Words with anything that looks like a key or a token masked.
fn safe(t: &str) -> String {
    wisp_envmask::secret_scan::mask_secrets(t)
}

fn pr_light(p: &Value) -> Value {
    if s(p, "url").is_empty() {
        return Value::Null;
    }
    let get = |k: &str| p.get(k).cloned().unwrap_or(Value::Null);
    json!({
        "number": get("number"), "url": get("url"), "state": get("state"), "draft": has(p, "draft"),
        "checks": get("checks"), "review": get("review"), "conflict": has(p, "conflict"),
    })
}

/// A name an account can be told by, never its address.
fn account_name(label: &str, n: usize) -> String {
    if label.contains('@') { format!("Account {n}") } else { safe(label) }
}

fn windows(l: &Value) -> Vec<Value> {
    l.as_array()
        .into_iter()
        .flatten()
        .map(|w| {
            let used = w.get("used").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 1.0);
            json!({
                "id": s(w, "id"), "label": safe(s(w, "label")), "used": used,
                "resetsAt": w.get("resetsAt").cloned().unwrap_or(Value::Null), "periods": [], "shrink": null,
            })
        })
        .collect()
}

/// How fast the shortest window that can say goes: its share in an hour, since it began.
#[allow(clippy::cast_precision_loss)] // hours of a week
fn burn(l: &Value, now: i64) -> (Value, String) {
    let n = |w: &Value, k: &str| w.get(k).and_then(Value::as_i64).unwrap_or(0);
    let mut by: Vec<&Value> = l.as_array().into_iter().flatten().filter(|w| n(w, "ms") > 0).collect();
    by.sort_by_key(|w| n(w, "ms"));
    for w in by {
        let (ms, ends, used) = (n(w, "ms"), n(w, "resetsAt"), w.get("used").and_then(Value::as_f64).unwrap_or(0.0));
        let spent = now - (ends - ms);
        if ends <= now || used < 0.05 || spent < (ms / 10).min(30 * MINUTE) {
            continue;
        }
        let rate = used / (spent as f64 / (60 * MINUTE) as f64);
        return (json!((rate * 10_000.0).round() / 10_000.0), s(w, "label").to_owned());
    }
    (Value::Null, String::new())
}

/// Each agent's plan windows, as an app reads them.
fn usage(agents: &[(String, String, Value)], now: i64) -> Value {
    let mut out = Vec::new();
    for (id, name, v) in agents {
        let accounts = v.get("accounts").and_then(Value::as_array).cloned().unwrap_or_default();
        let many = accounts.len() > 1;
        let mut row = |label: String, l: &Value| {
            let (rate, of) = burn(l, now);
            out.push(json!({
                "agent": id, "agentName": safe(name), "account": label, "windows": windows(l), "burnPerHour": rate, "burnWindow": of,
            }));
        };
        for (i, a) in accounts.iter().enumerate() {
            let label = if s(a, "label").is_empty() { s(a, "account") } else { s(a, "label") };
            row(if many { account_name(label, i + 1) } else { String::new() }, a.get("windows").unwrap_or(&Value::Null));
        }
        if accounts.is_empty() {
            row(String::new(), &Value::Null);
        }
    }
    json!(out)
}

impl App {
    /// Shows an app, starting it if it isn't up. The one that ran before it leaves the window.
    pub fn start_app(&mut self, id: &str, at: At) {
        if let Some(p) = self.pane.as_mut().filter(|p| p.id == id) {
            if p.at != at {
                p.at = at;
                self.tell_where();
            }
            return;
        }
        self.pane = Some(Pane {
            id: id.to_owned(),
            at,
            url: String::new(),
            wrong: String::new(),
            web: None,
            tab: String::new(),
            once: false,
            dark: None,
            watching: false,
            told: String::new(),
            writes: Vec::new(),
            held: Vec::new(),
            refused: false,
        });
        let own = id.to_owned();
        self.launched(id, move |a, r| {
            let Some(p) = a.pane.as_mut().filter(|p| p.id == own) else { return };
            match r {
                Ok(d) if crate::web::APPS && d.inside => {
                    p.once = d.once;
                    p.url = d.url;
                    p.web = Some(Web::app(&p.url));
                }
                Ok(d) => {
                    p.url.clone_from(&d.url);
                    // a phone goes there at once, as its other pages do
                    if crate::pocket::is() {
                        a.visit = Some(d.url);
                    } else {
                        p.tab = d.url;
                    }
                }
                Err(e) => p.wrong = e,
            }
        });
    }

    /// Runs it and finds where it opens from here.
    pub fn launched(&mut self, id: &str, then: impl FnOnce(&mut Self, Result<Door, String>) + Send + 'static) {
        let ran = Then::new(move |a: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => a.door(s(&v, "url"), then),
            Err(e) => then(a, Err(e)),
        });
        self.link.cmd("stuff.launch", json!({ "id": id }), For::Then(ran));
    }

    /// Opens it in a tab. An address that opens it once is asked for again each time.
    pub fn app_tab(&mut self) {
        let Some(p) = &mut self.pane else { return };
        let now = std::mem::take(&mut p.tab);
        let (id, had) = (p.id.clone(), !now.is_empty());
        self.visit = Some(now).filter(|u| !u.is_empty());
        self.launched(&id.clone(), move |a, r| match r {
            Ok(d) if !had => a.visit = Some(d.url),
            Ok(d) => {
                if let Some(p) = a.pane.as_mut().filter(|p| p.id == id) {
                    p.tab = d.url;
                }
            }
            Err(e) => a.say(e),
        });
    }

    /// Where a page its computer serves for itself (`http://localhost:4100/`) opens from here (ADR-0199): as it is on
    /// that computer, through the tunnel over SSH, and at the grid's own address for it through a grid.
    pub fn door(&mut self, url: &str, then: impl FnOnce(&mut Self, Result<Door, String>) + Send + 'static) {
        let Some((port, path)) = port_of(url) else { return then(self, Err("It has no address.".to_owned())) };
        let ssh = self.pocket.current().filter(|c| crate::pocket::is() && s(c, "kind") == "ssh").map(|c| s(c, "id").to_owned());
        if let Some(id) = ssh {
            return self.phone("forward", &json!({ "id": id, "port": port }), move |a, r| {
                let there =
                    r.and_then(|v| v.get("port").and_then(Value::as_u64).ok_or_else(|| "Its address couldn't be opened.".to_owned()));
                then(a, there.map(|p| Door { url: format!("http://127.0.0.1:{p}{path}"), inside: true, once: false }));
            });
        }
        if crate::here::near(&self.here.url) {
            return then(self, Ok(Door { url: url.to_owned(), inside: true, once: false }));
        }
        let away = format!("It runs on {}, at localhost:{port}. Open it there.", self.home_said());
        let ask = Ask::get(format!("{}/_grid/preview?port={port}&path={}", self.here.url, crate::pics::encoded(&path)));
        let link = self.link.clone();
        crate::net::ask(ask.with("accept", "application/json").within(20), move |r| {
            let found = match r {
                None => Err(crate::link::GONE.to_owned()),
                Some(r) => match r.json() {
                    Some(v) if r.fine() && s(&v, "url").starts_with("http") => Ok(v),
                    // its previews are off
                    Some(_) if r.status == 400 => {
                        Err("This grid doesn't show its computers' pages yet. Its owner can turn previews on.".to_owned())
                    }
                    Some(v) if !s(&v, "error").is_empty() => Err(s(&v, "error").to_owned()),
                    _ => Err(away),
                },
            };
            let came = Then::new(move |a: &mut App, r: Result<Value, String>| {
                // its sign-in is a cookie: a browser keeps it for a page inside this one, a phone's app doesn't
                then(a, r.map(|v| Door { url: s(&v, "url").to_owned(), inside: cfg!(target_arch = "wasm32"), once: true }));
            });
            link.tell(crate::link::News::Answer(For::Then(came), found));
        });
    }

    pub fn close_app(&mut self, id: &str) {
        if self.pane.as_ref().is_some_and(|p| p.id == id) {
            self.pane = None;
        }
    }

    pub fn reload_app(&mut self) {
        match &self.pane {
            Some(p) if p.wrong.is_empty() && !p.once => {
                if let Some(w) = &p.web {
                    w.call("stage.reload()");
                }
            }
            Some(p) => {
                let (id, at) = (p.id.clone(), p.at.clone());
                self.pane = None;
                self.start_app(&id, at);
            }
            None => {}
        }
    }

    fn post_app(&self, m: &Value) {
        if let Some(w) = self.pane.as_ref().and_then(|p| p.web.as_ref()) {
            w.call(&format!("stage.post({m})"));
        }
    }

    /// Where it is, and light or dark.
    pub fn tell_where(&self) {
        let Some(p) = &self.pane else { return };
        let home = self.pinned("home").iter().any(|x| s(x, "id") == p.id);
        let (at, task) = match &p.at {
            At::Task(t) => ("task", json!(t)),
            At::Page => (if home { "home" } else { "window" }, Value::Null),
        };
        let theme = if self.dark_now.get() { "dark" } else { "light" };
        self.tone();
        self.post_app(&json!({ "wispPane": 1, "event": "context", "data": { "where": at, "task": task, "theme": theme } }));
    }

    /// What shows around the app, and before it's there: the window's own colour.
    fn tone(&self) {
        let c = if self.dark_now.get() { "#111111" } else { "#ffffff" };
        if let Some(w) = self.pane.as_ref().and_then(|p| p.web.as_ref()) {
            w.call(&format!("stage.tone(\"{c}\")"));
            #[cfg(target_os = "ios")]
            w.tint(self.dark_now.get());
        }
    }

    fn answer_app(&self, id: u64, r: Result<Value, String>) {
        self.post_app(&match r {
            Ok(v) => json!({ "wispPane": 1, "id": id, "result": v }),
            Err(e) => json!({ "wispPane": 1, "id": id, "error": e }),
        });
    }

    /// What the app said since the last frame.
    pub fn poll_app(&mut self) -> bool {
        let waker = self.waker.clone();
        let Some(p) = &mut self.pane else { return false };
        let Some(w) = &mut p.web else { return false };
        if let Err(e) = w.fill(waker) {
            p.wrong = e;
            p.web = None;
            return true;
        }
        let said = w.take();
        // the window is drawn the other way now: so is the app in it
        if p.dark.replace(self.dark_now.get()).is_some_and(|was| was != self.dark_now.get()) {
            self.tell_where();
        }
        for m in &said {
            match s(m, "t") {
                "stage" => {
                    let url = self.pane.as_ref().map_or_default(|p| json!(p.url));
                    self.tone();
                    if let Some(w) = self.pane.as_ref().and_then(|p| p.web.as_ref()) {
                        w.call(&format!("stage.open({url})"));
                    }
                }
                // a page that loads again starts from nothing
                "hello" => {
                    if let Some(p) = &mut self.pane {
                        (p.watching, p.held) = (false, Vec::new());
                    }
                    self.tell_where();
                }
                "call" => {
                    let args = m.get("args").and_then(Value::as_array).cloned().unwrap_or_default();
                    let id = m.get("id").and_then(Value::as_u64).unwrap_or(0);
                    self.app_asks(Call { id, method: s(m, "method").to_owned(), args });
                }
                _ => {}
            }
        }
        !said.is_empty()
    }

    fn app_asks(&mut self, c: Call) {
        let Some(it) = self.pane.as_ref().and_then(|p| self.thing(&p.id)).cloned() else {
            return self.answer_app(c.id, Err("This app isn't in My Stuff any more.".to_owned()));
        };
        let what = match asked(&c) {
            Ok(w) => w,
            Err(e) => return self.answer_app(c.id, Err(e)),
        };
        let use_ = need(&c.method).unwrap_or_default();
        if !list(&it, "allowed").iter().any(|u| u == use_) {
            let wants = list(&it, "uses").iter().any(|u| u == use_);
            let Some(p) = &mut self.pane else { return };
            if wants && !p.refused {
                p.held.push(c);
                if p.held.len() == 1 {
                    self.ask_allow(&it, true);
                }
                return;
            }
            let why = format!("Not allowed: {}() needs \"{use_}\". Add it to \"uses\" in wisp-app.json, then allow it.", c.method);
            return self.answer_app(c.id, Err(why));
        }
        if what.writes() { self.app_writes(c.id, what, &it) } else { self.app_reads(c.id, &what) }
    }

    /// What this app asks to see and do: yours to allow, all of it or none.
    pub fn ask_allow(&mut self, it: &Value, held: bool) {
        let (id, name, uses) = (s(it, "id").to_owned(), s(it, "title").to_owned(), list(it, "uses"));
        let says: Vec<String> = uses.iter().filter_map(|u| PANE_USES.iter().find(|x| x.0 == u)).map(|x| format!("{}.", x.1)).collect();
        let mut note = says.join("\n");
        note.push_str("\n\nIt runs on its own address, but whoever wrote it can see what it reads.");
        if has(it, "risky") {
            note.push_str(" Its code can send data straight out of wisp.");
        }
        let task = match self.pane.as_ref().map(|p| &p.at) {
            Some(At::Task(t)) => Some(t.clone()),
            _ => None,
        };
        let sheet = Sheet::new(&format!("Let {name} do this?"), "Allow", move |a, _| {
            let own = id.clone();
            let args = json!({ "id": id, "uses": uses, "task": task });
            if let Some(x) = &mut a.sheet {
                x.busy = true;
            }
            a.link.cmd("stuff.allow", args, For::Then(Then::new(move |a, r| a.allowed(&own, r))));
        })
        .note(note);
        self.sheet = Some(if held { sheet.or_else(App::not_allowed) } else { sheet });
    }

    fn not_allowed(&mut self) {
        let Some(p) = &mut self.pane else { return };
        p.refused = true;
        for c in std::mem::take(&mut p.held) {
            self.answer_app(c.id, Err("You didn't allow it.".to_owned()));
        }
    }

    fn allowed(&mut self, id: &str, r: Result<Value, String>) {
        self.sheet = None;
        self.reread(&["stuff".to_owned()]);
        if let Err(e) = r {
            self.say(e);
            return self.not_allowed();
        }
        // the row says so before its news does: the calls that waited go on at once
        if let Some(it) = self
            .reads
            .get_mut("stuff")
            .and_then(|r| r.v.as_mut())
            .and_then(Value::as_array_mut)
            .and_then(|l| l.iter_mut().find(|x| s(x, "id") == id))
        {
            it["allowed"] = it["uses"].clone();
            it["changed"] = json!(false);
        }
        let held = self.pane.as_mut().filter(|p| p.id == id).map(|p| (p.refused = false, std::mem::take(&mut p.held)).1);
        for c in held.unwrap_or_default() {
            self.app_asks(c);
        }
    }

    fn task_light(&self, t: &Value) -> Value {
        let get = |k: &str| t.get(k).cloned().unwrap_or(Value::Null);
        let project = project_of_row(t, &self.tasks.projects.list).map_or("", |p| p.id.as_str());
        let agent = self.named(s(t, "agent"), "").0;
        let crew = t.pointer("/ext/wisp.crew").filter(|c| !s(c, "id").is_empty());
        let mut v = json!({
            "id": get("id"), "title": safe(s(t, "title")), "state": s(t, "state"), "status": s(t, "status"), "project": project,
            "agent": s(t, "agent"), "harness": agent, "account": "", "machine": "", "model": s(t, "model"), "mode": s(t, "mode"),
            "branch": s(t, "branch"), "summary": safe(s(t, "preview")), "live": safe(s(t, "live")), "unread": has(t, "unread"),
            "archived": has(t, "archived"), "asks": has(t, "question") || has(t, "ask"), "pr": pr_light(&get("pr")),
            "createdAt": get("createdAt"), "updatedAt": wisp_view::model::updated(t),
        });
        if let Some(c) = crew {
            v["crew"] = json!({ "id": s(c, "id"), "name": s(c, "name") });
        }
        v
    }

    /// The tasks an app sees: yours, not a task's helpers.
    fn app_tasks(&self) -> impl Iterator<Item = &Value> {
        self.tasks.rows.values().filter(|t| !has(t, "parentId") && s(t, "agent") != "wisp")
    }

    fn app_reads(&mut self, id: u64, what: &Asked) {
        let r = match what {
            Asked::Tasks => Ok(self.app_tasks().map(|t| self.task_light(t)).collect()),
            Asked::Task(t) => self.app_tasks().find(|x| s(x, "id") == t).map(|x| self.task_light(x)).ok_or_else(|| format!("No task {t}.")),
            Asked::Prs => Ok(self.app_prs()),
            Asked::Crew => Ok(self
                .crew
                .iter()
                .map(|m| {
                    let next = m.get("nextAt").cloned().unwrap_or(Value::Null);
                    json!({ "id": s(m, "id"), "name": s(m, "name"), "role": s(m, "role"), "busy": has(m, "running") || has(m, "busy"), "nextAt": next })
                })
                .collect()),
            Asked::Watch => {
                if let Some(p) = &mut self.pane {
                    p.watching = true;
                }
                Ok(json!(true))
            }
            _ => return self.app_usage(id),
        };
        self.answer_app(id, r);
    }

    fn app_prs(&self) -> Value {
        let mut out: Vec<Value> = Vec::new();
        for t in self.app_tasks() {
            let own = project_of_row(t, &self.tasks.projects.list).map_or("", |p| p.id.as_str());
            let more =
                t.get("prs").and_then(Value::as_array).into_iter().flatten().map(|x| (s(x, "repo"), x.get("pr").unwrap_or(&Value::Null)));
            for (repo, pr) in t.get("pr").map(|p| (own, p)).into_iter().chain(more) {
                let mut v = pr_light(pr);
                if v.is_null() || out.iter().any(|x| x["url"] == v["url"]) {
                    continue;
                }
                v["repo"] = json!(if repo.is_empty() { own } else { repo });
                v["task"] = t["id"].clone();
                v["title"] = json!(safe(s(t, "title")));
                out.push(v);
            }
        }
        json!(out)
    }

    /// Every agent's plan is asked for at once; the last answer sends them all.
    fn app_usage(&self, id: u64) {
        let agents: Vec<(String, String)> = self.agents.iter().filter(|a| a.id != "auto").map(|a| (a.id.clone(), a.name.clone())).collect();
        let all: Arc<Mutex<Vec<(String, String, Value)>>> = Arc::default();
        let many = agents.len();
        if many == 0 {
            return self.answer_app(id, Ok(json!([])));
        }
        for (agent, name) in agents {
            let (all, own) = (all.clone(), agent.clone());
            let done = Then::new(move |a: &mut App, r: Result<Value, String>| {
                let mut l = all.lock().unwrap_or_else(PoisonError::into_inner);
                l.push((own, name, r.unwrap_or_default()));
                if l.len() == many {
                    l.sort_by(|a, b| a.0.cmp(&b.0));
                    a.answer_app(id, Ok(usage(&l, now_ms())));
                }
            });
            self.link.cmd("budget.view", json!({ "agent": agent, "named": true }), For::Then(done));
        }
    }

    /// Something it wants changed: held to a few a minute, checked with the wisp, then shown to you.
    fn app_writes(&mut self, id: u64, what: Asked, it: &Value) {
        let now = now_ms();
        let Some(p) = &mut self.pane else { return };
        p.writes.retain(|at| now - at < MINUTE);
        if p.writes.len() >= WRITES {
            return self.answer_app(id, Err(format!("Slow down: a pane can start or change {WRITES} tasks a minute.")));
        }
        p.writes.push(now);
        let (app, name) = (p.id.clone(), s(it, "title").to_owned());
        self.link.cmd(
            "stuff.grant",
            json!({ "id": app }),
            For::Then(Then::new(move |a, r| match r {
                Err(e) => a.answer_app(id, Err(e)),
                Ok(g) if has(&g, "changed") => a.answer_app(id, Err("This pane changed since you allowed it: allow it again.".to_owned())),
                Ok(g) if !list(&g, "allowed").iter().any(|u| u == "tasks:write") => {
                    a.answer_app(id, Err("Not allowed: it needs \"tasks:write\".".to_owned()));
                }
                Ok(_) => a.app_confirms(id, &what, &name),
            })),
        );
    }

    /// The card you press Send on: what it wrote, where it goes and how freely the agent works there.
    fn app_confirms(&mut self, id: u64, what: &Asked, name: &str) {
        if self.sheet.is_some() {
            return self.answer_app(id, Err("A card is already waiting for you.".to_owned()));
        }
        let mode = |m: &str| crate::ui::prompt::mode_name(m).to_lowercase();
        let (title, about, words) = match what {
            Asked::Settle(t) => {
                if self.task(t).is_none() {
                    return self.answer_app(id, Err(format!("No task {t}.")));
                }
                self.settle(t);
                return self.answer_app(id, Ok(json!(true)));
            }
            Asked::Say(t, text) => {
                let Some(row) = self.task(t) else { return self.answer_app(id, Err(format!("No task {t}."))) };
                let about =
                    format!("To \u{201c}{}\u{201d}, on {}, {}.", s(row, "title"), self.named(s(row, "agent"), "").0, mode(s(row, "mode")));
                (format!("{name} wants to send a follow-up"), about, text.clone())
            }
            Asked::Launch { prompt, project } => {
                let on = self.tasks.projects.list.iter().find(|p| p.id == *project);
                if !project.is_empty() && on.is_none() {
                    return self.answer_app(id, Err(format!("No project {project}.")));
                }
                let at = on.map_or_else(|| "In a folder of its own".to_owned(), |p| format!("In {}", p.id));
                let agent = if self.pick.agent.is_empty() { "your usual agent".to_owned() } else { self.named(&self.pick.agent, "").0 };
                (format!("{name} wants to start a task"), format!("{at}, on {agent}, {}.", mode(&self.pick.mode)), prompt.clone())
            }
            _ => return,
        };
        let (what, own) = (what.clone(), name.to_owned());
        let sheet = Sheet::new(&title, "Send", move |a, _| a.app_sends(id, &what, &own))
            .note(format!("{about} The app wrote this, not you."))
            .code(shown(&words))
            .or_else(move |a| a.answer_app(id, Err("You didn't send it.".to_owned())));
        self.sheet = Some(sheet);
    }

    fn app_sends(&mut self, id: u64, what: &Asked, name: &str) {
        match what {
            Asked::Say(t, text) => {
                self.on(t).cmd(
                    "runtime.followUp",
                    json!({ "id": t, "text": text }),
                    For::Then(Then::new(move |a, r| a.answer_app(id, r.map(|_| json!(true))))),
                );
            }
            Asked::Launch { prompt, project } => {
                let mut args = json!({ "prompt": prompt });
                match self.tasks.projects.list.iter().find(|p| p.id == *project) {
                    Some(p) if !project.is_empty() => args["cwd"] = json!(p.path),
                    _ => args["scratch"] = json!(true),
                }
                let p = &self.pick;
                for (k, v) in [("agent", &p.agent), ("model", &p.model), ("effort", &p.effort), ("mode", &p.mode)] {
                    if !v.is_empty() {
                        args[k] = json!(v);
                    }
                }
                let name = name.to_owned();
                let first = prompt.lines().next().unwrap_or_default().to_owned();
                self.link.cmd("runtime.create", args, For::Then(Then::new(move |a, r| {
                    if r.is_ok() {
                        a.say(format!("{name} started a task"));
                    }
                    a.answer_app(id, r.map(|v| json!({ "id": s(&v, "id"), "title": if s(&v, "title").is_empty() { &first } else { s(&v, "title") }, "state": "running" })));
                })));
            }
            _ => {}
        }
    }

    /// The tasks moved: an app that watches them is told, once for all that came together.
    pub fn tell_app(&mut self) {
        if !self.pane.as_ref().is_some_and(|p| p.watching) {
            return;
        }
        // whole, as `tasks.list` gives them: an app shows what it's told, and would lose what isn't
        let all: Value = self.app_tasks().map(|t| self.task_light(t)).collect();
        let now = all.to_string();
        if let Some(p) = self.pane.as_mut().filter(|p| p.told != now) {
            p.told = now;
            self.post_app(&json!({ "wispPane": 1, "event": "tasks", "data": all }));
        }
    }

    /// The app follows you: its page, or its tab beside the task you're on.
    pub fn app_here(&mut self) {
        match &self.page {
            Page::App(id) => {
                let id = id.clone();
                self.start_app(&id, At::Page);
            }
            Page::Task(t) if self.panel.tab == Some(crate::panel::Tab::App) => {
                let (id, t) = (self.panel.app.clone(), t.clone());
                self.start_app(&id, At::Task(t));
            }
            _ => {}
        }
    }
}

/// The app's words as they are: what doesn't print, or turns the text around, is written out.
#[must_use]
pub fn shown(t: &str) -> String {
    let hidden = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(u32::from(c), 0xAD | 0x34F | 0x61C | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFEFF | 0xE0000..=0xE007F)
    };
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        if hidden(c) {
            let _ = write!(out, "<U+{:04X}>", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Asked, Call, asked, need, pr_light, shown, usage};

    fn call(m: &str, args: &serde_json::Value) -> Call {
        Call { id: 1, method: m.to_owned(), args: args.as_array().cloned().unwrap_or_default() }
    }

    #[test]
    fn a_call_is_read_or_told_what_it_lacks() {
        assert_eq!(asked(&call("tasks.launch", &json!(["Fix it"]))), Ok(Asked::Launch { prompt: "Fix it".into(), project: String::new() }));
        let p = json!([{ "prompt": "Fix it", "project": "site", "mode": "auto" }]);
        assert_eq!(asked(&call("tasks.launch", &p)), Ok(Asked::Launch { prompt: "Fix it".into(), project: "site".into() }));
        assert!(asked(&call("tasks.launch", &json!([{ "prompt": "  " }]))).is_err());
        assert!(asked(&call("tasks.followUp", &json!(["t1"]))).is_err());
        assert!(asked(&call("secrets.read", &json!([]))).unwrap_err().starts_with("wisp has no secrets.read()"));
        assert_eq!(asked(&call("tasks.followUp", &json!(["t1", "x".repeat(30_000)]))), Ok(Asked::Say("t1".into(), "x".repeat(20_000))));
    }

    #[test]
    fn every_call_needs_something_allowed() {
        assert_eq!((need("tasks.done"), need("usage.accounts"), need("tasks.delete")), (Some("tasks:write"), Some("usage:read"), None));
    }

    #[test]
    fn hidden_characters_are_written_out() {
        assert_eq!(shown("run\u{202e} it\nnow\u{200b}"), "run<U+202E> it\nnow<U+200B>");
    }

    #[test]
    fn an_address_never_names_an_account() {
        let w = json!([{ "id": "5h", "label": "5-hour", "used": 1.4, "resetsAt": 7_200_000, "ms": 18_000_000 }]);
        let v = json!({ "accounts": [{ "account": "a", "label": "me@x.dev", "windows": w }, { "account": "b", "label": "Work", "windows": [] }] });
        let u = usage(&[("claude".into(), "Claude Code".into(), v)], 0);
        assert_eq!((u[0]["account"].as_str(), u[1]["account"].as_str()), (Some("Account 1"), Some("Work")));
        assert_eq!((u[0]["windows"][0]["used"].as_f64(), u[0]["burnWindow"].as_str()), (Some(1.0), Some("5-hour")));
        assert!(pr_light(&json!({ "number": 3 })).is_null());
    }

    #[test]
    fn an_apps_address_is_its_port_and_its_page() {
        assert_eq!(super::port_of("http://localhost:4100/a?x=1"), Some((4100, "/a?x=1".to_owned())));
        assert_eq!(super::port_of("http://localhost:4100"), Some((4100, "/".to_owned())));
        assert_eq!(super::port_of("https://x.example/"), None);
    }
}
