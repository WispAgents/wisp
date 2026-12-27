//! A phone's own computers. A phone runs no wisp: it signs in to wisp Cloud (or your own grid) and shows the wisp of each
//! computer there, or takes one from the code a computer shows. The grid's device sign-in is the one the app before this
//! had, and so is what's kept, so an update finds the same computers.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::net::{self, Ask, Full};
use crate::pics::encoded;
use crate::sealed;
use crate::state::{App, now_ms};

/// The hosted grid (wisp Cloud).
pub const CLOUD: &str = "https://grid.trywisp.dev";

/// Whether this app is on a phone, with computers of its own to reach. A debug build plays one with `WISP_NATIVE_POCKET`.
#[must_use]
pub fn is() -> bool {
    cfg!(phone) || (cfg!(debug_assertions) && std::env::var_os("WISP_NATIVE_POCKET").is_some())
}

/// Something that came back from a thread, to be done on the app's own.
pub type Came = Box<dyn FnOnce(&mut App) + Send>;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Flow {
    #[default]
    Idle,
    /// asking the grid for a code
    Asking,
    /// the browser has it: the code to compare, and the page once more
    Browser {
        code: String,
        url: String,
    },
    /// signed in: which computers there are
    Listing,
    Failed(String),
}

#[derive(Default)]
pub struct Pocket {
    /// every computer, as the app before this kept them: `{id, kind, name, url, grid, account, computer?}`
    pub list: Vec<Value>,
    /// `{key, grid, handle, name}`
    pub accounts: Vec<Value>,
    /// which grid computers the grid said it can reach, by their saved id
    pub up: std::collections::BTreeMap<String, bool>,
    pub flow: Flow,
    /// which sign-in counts: one let go is never heard again
    turn: u64,
    pub on: String,
    /// the list of computers is open over the page
    pub open: bool,
    /// when the line dropped
    pub since: Option<crate::sys::Instant>,
    /// when Retry was last pressed
    pub tried: Option<crate::sys::Instant>,
    came: Arc<Mutex<Vec<Came>>>,
    /// the one over SSH being opened, or why it isn't
    pub way: Option<crate::tunnel::Way>,
    /// the computers that know this phone, this run (`push.rs`)
    pub paired_now: std::collections::BTreeSet<String>,
    /// the app is out of sight
    pub behind: bool,
    /// what the phone holds the app with
    pub held: String,
    /// a newer build of this app, and when the phone was asked (`newer.rs`)
    pub newer: Option<crate::newer::Newer>,
    pub looked: Option<crate::sys::Instant>,
    /// the last build you put off
    pub put_off: i64,
}

fn file(name: &str) -> Option<std::path::PathBuf> {
    crate::here::kept_in().map(|f| f.with_file_name(name))
}

impl Pocket {
    #[must_use]
    pub fn load() -> Self {
        let read = |name: &str| -> Vec<Value> {
            crate::sys::kept(name, file(&format!("{name}.json"))).and_then(|b| serde_json::from_str(&b).ok()).unwrap_or_default()
        };
        let mut me = Self { list: read("computers"), accounts: read("accounts"), ..Self::default() };
        me.again();
        me.on = crate::sys::kept("on", file("on.txt")).unwrap_or_default();
        me.put_off = crate::sys::kept("put-off", file("put-off.txt")).and_then(|b| b.parse().ok()).unwrap_or(0);
        me
    }

    /// The list as the phone keeps it. An update over the app before this finds it there, with its keys; the accounts
    /// that one kept in its page are read off their computers.
    pub fn again(&mut self) {
        if !crate::native::here() {
            return;
        }
        let Ok(v) = crate::native::ask("list", &json!({})) else { return };
        self.list = v.get("computers").and_then(Value::as_array).cloned().unwrap_or_default();
        self.accounts = accounts_of(&self.list, &self.accounts);
    }

    /// Keeps a computer; `token` is what lets this phone in there.
    fn save(c: &Value, token: &str) -> Result<(), String> {
        if !crate::native::here() {
            return sealed::set(&format!("token/{}", s(c, "id")), token);
        }
        let mut c = c.clone();
        c["token"] = token.into();
        crate::native::ask("saveComputer", &json!({ "computer": c })).map(|_| ())
    }

    pub fn forget(id: &str) {
        if crate::native::here() {
            let _ = crate::native::ask("forgetComputer", &json!({ "id": id }));
        } else {
            sealed::remove(&format!("token/{id}"));
        }
    }

    pub fn keep(&self) {
        crate::sys::keep("computers", file("computers.json"), &Value::from(self.list.clone()).to_string());
        crate::sys::keep("accounts", file("accounts.json"), &Value::from(self.accounts.clone()).to_string());
        crate::sys::keep("on", file("on.txt"), &self.on);
        crate::sys::keep("put-off", file("put-off.txt"), &self.put_off.to_string());
    }

    /// The computer shown last, else the first there is.
    #[must_use]
    pub fn current(&self) -> Option<&Value> {
        self.list.iter().find(|c| s(c, "id") == self.on).or_else(|| self.list.first())
    }
}

/// Every account known already, one with no computer left too, and every one some saved computer is of: `<grid>#<handle>`.
fn accounts_of(list: &[Value], had: &[Value]) -> Vec<Value> {
    let mut out = had.to_vec();
    for key in list.iter().map(|c| s(c, "account")).filter(|k| !k.is_empty()) {
        if out.iter().any(|a| s(a, "key") == key) {
            continue;
        }
        if let Some((grid, handle)) = key.rsplit_once('#') {
            out.push(json!({ "key": key, "grid": grid, "handle": handle, "name": handle }));
        }
    }
    out
}

/// What a grid says when it's asked for a code.
#[derive(Debug, PartialEq, Eq)]
struct Code {
    device: String,
    user: String,
    every: u64,
    lives: i64,
}

fn code(r: Option<&Full>) -> Result<Code, String> {
    let r = r.ok_or("Can't reach wisp Cloud. Check this phone's connection and try again.")?;
    let b = r.json().unwrap_or_default();
    if r.status >= 500 {
        return Err("wisp Cloud is having trouble right now. Try again in a few minutes.".to_owned());
    }
    let device = s(&b, "device_code").to_owned();
    if !r.fine() || device.is_empty() {
        return Err("That address isn't a wisp Grid.".to_owned());
    }
    let n = |k: &str, or: i64| b.get(k).and_then(Value::as_i64).filter(|x| *x > 0).unwrap_or(or);
    Ok(Code { device, user: s(&b, "user_code").to_owned(), every: n("interval", 5).unsigned_abs(), lives: n("expires_in", 600) })
}

/// One try at the token the browser's yes gives.
#[derive(Debug, PartialEq)]
enum Try {
    Again,
    Slower,
    In(Value),
    Over(&'static str),
}

fn granted(r: Option<&Full>) -> Try {
    // offline for a moment, or a grid restarting: asked again
    let Some(r) = r else { return Try::Again };
    let b = r.json().unwrap_or_default();
    match s(&b, "error") {
        "slow_down" => Try::Slower,
        "authorization_pending" => Try::Again,
        _ if r.status == 429 || r.status >= 500 => Try::Again,
        "access_denied" => Try::Over("Sign-in was declined in the browser."),
        "expired_token" | "invalid_grant" => Try::Over("The code expired. Sign in again."),
        "" if !s(&b, "token").is_empty() => Try::In(b),
        "" => Try::Again,
        _ => Try::Over("That address isn't a wisp Grid."),
    }
}

/// A grid's address as it's typed: https unless it runs on this very phone.
pub fn grid(typed: &str) -> Result<String, &'static str> {
    let t = typed.trim().trim_end_matches('/');
    let (http, host) = match (t.strip_prefix("https://"), t.strip_prefix("http://")) {
        (Some(h), _) => (false, h),
        (_, Some(h)) => (true, h),
        _ => (false, t),
    };
    let host = host.split(['/', '?', '#']).next().unwrap_or("");
    let bare = host.split(':').next().unwrap_or("");
    let near = bare == "127.0.0.1" || bare == "localhost" || bare.ends_with(".localhost");
    if bare.is_empty() || (!bare.contains('.') && !near) || host.contains(char::is_whitespace) || host.contains('@') {
        return Err("That isn't an address. Try grid.example.com");
    }
    if http && !near {
        return Err("Use its https address: your sign-in goes over it.");
    }
    Ok(format!("{}://{host}", if near { "http" } else { "https" }))
}

/// Where the browser goes: the provider's own sign-in, then the grid's page that lets this code in.
#[must_use]
pub fn page(grid: &str, via: &str, user: &str) -> String {
    let app = if cfg!(target_os = "android") { "android" } else { "ios" };
    let back = format!("/activate?code={}&app={app}", encoded(user));
    if via.is_empty() { format!("{grid}{back}") } else { format!("{grid}/auth/{via}/start?return={}", encoded(&back).replace('/', "%2F")) }
}

/// The code a computer shows (*Settings, Computers, Add your phone*): `wisp+grid://<grid>?pair=wgp_…&name=Studio`.
#[must_use]
pub fn scanned(text: &str) -> Option<(String, String)> {
    let (host, q) = text.trim().strip_prefix("wisp+grid://")?.split_once('?')?;
    let host = host.trim_end_matches('/');
    let near = host.starts_with("localhost") || host.starts_with("127.0.0.1");
    if host.is_empty() || (!host.contains('.') && !near) || host.contains(['/', '@', '#']) {
        return None;
    }
    let code = q.split('&').find_map(|p| p.strip_prefix("pair="))?;
    let good =
        code.strip_prefix("wgp_").is_some_and(|c| c.len() >= 20 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)));
    good.then(|| (format!("{}://{host}", if near { "http" } else { "https" }), code.to_owned()))
}

/// The account's cloud computer, which sleeps until it's asked something; its own computers are on or they aren't.
#[must_use]
pub fn in_cloud(c: &Value) -> bool {
    s(c, "kind") == "grid" && s(c, "computer").is_empty()
}

/// A computer of an account (its grid and key), as this phone keeps it. What else was known of it stays.
fn kept_as((grid, key): (&str, &str), computer: Option<&str>, name: &str, url: &str, had: &[Value]) -> Value {
    let id = format!("cloud:{key}:{}", computer.unwrap_or("box"));
    let mut c = had.iter().find(|x| s(x, "id") == id).cloned().unwrap_or_else(|| json!({ "id": id }));
    for (k, v) in [("kind", "grid"), ("name", name), ("url", url.trim_end_matches('/')), ("grid", grid), ("account", key)] {
        c[k] = v.into();
    }
    if let Some(x) = computer {
        c["computer"] = x.into();
    }
    c
}

/// An account's own computers as its grid lists them, and whether each is on. None when that's no list.
fn own_of(of: (&str, &str), listed: &Value, had: &[Value]) -> Option<Vec<(Value, bool)>> {
    let rows = listed.as_array().or_else(|| listed.get("computers").and_then(Value::as_array))?;
    let rows = rows.iter().filter(|c| !s(c, "id").is_empty() && !s(c, "url").is_empty());
    let one = |c: &Value| {
        let name = Some(s(c, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| s(c, "id"));
        (kept_as(of, Some(s(c, "id")), name, s(c, "url"), had), c.get("online") == Some(&Value::Bool(true)))
    };
    Some(rows.map(one).collect())
}

/// Where the page goes when its account's computers changed.
#[derive(Debug, PartialEq, Eq)]
enum Goes {
    Stays,
    To(String),
    Left,
}

/// What changes when a grid lists other computers than this phone keeps.
struct Followed {
    list: Vec<Value>,
    save: Vec<Value>,
    gone: Vec<Value>,
    /// addresses no computer has any more
    left: Vec<String>,
    page: Goes,
}

/// The account's computers are the ones its grid lists (`now`): new ones come, one that moved has its new address, one
/// that's gone leaves. None when nothing changed. The cloud computer isn't in that list, and stays.
fn followed(list: &[Value], key: &str, now: &[Value], shown: Option<&Value>) -> Option<Followed> {
    let (had, mut all): (Vec<Value>, Vec<Value>) = list.iter().cloned().partition(|c| s(c, "account") == key && !in_cloud(c));
    if had == now {
        return None;
    }
    let has = |l: &[Value], k: &str, c: &Value| l.iter().any(|x| s(x, k) == s(c, k));
    // a phone with no computer yet goes straight to its first, as after a sign-in
    let first = now.first().filter(|_| list.is_empty()).map_or(Goes::Stays, |n| Goes::To(s(n, "id").to_owned()));
    let page = shown.filter(|w| had.contains(w)).map_or(first, |w| {
        // added to the grid anew, a computer has another id: it goes by its name
        let same = now.iter().find(|n| s(n, "id") == s(w, "id"));
        match same.or_else(|| now.iter().find(|n| s(n, "name") == s(w, "name") && !has(&had, "id", n))) {
            Some(n) if s(n, "id") == s(w, "id") && s(n, "url") == s(w, "url") => Goes::Stays,
            Some(n) => Goes::To(s(n, "id").to_owned()),
            None => Goes::Left,
        }
    });
    all.extend(now.iter().cloned());
    Some(Followed {
        list: all,
        save: now.iter().filter(|c| !had.contains(c)).cloned().collect(),
        gone: had.iter().filter(|c| !has(now, "id", c)).cloned().collect(),
        left: had.iter().filter(|c| !has(now, "url", c)).map(|c| s(c, "url").to_owned()).collect(),
        page,
    })
}

/// The account a sign-in let in, and every computer it reaches: the cloud one first. Ones saved before keep what else was
/// known of them.
fn taken(grid: &str, b: &Value, listed: &Value, had: &[Value]) -> (Value, Vec<Value>, Vec<(String, bool)>) {
    let (user, inst) = (b.get("user").unwrap_or(&Value::Null), b.get("instance").unwrap_or(&Value::Null));
    let handle = Some(s(user, "handle")).filter(|h| !h.is_empty()).unwrap_or_else(|| s(inst, "handle"));
    let key = format!("{grid}#{handle}");
    let name = Some(s(user, "name")).filter(|n| !n.is_empty()).unwrap_or(handle);
    let account = json!({ "key": key, "grid": grid, "handle": handle, "name": name });
    let (mut all, mut up) = (Vec::new(), Vec::new());
    if !s(inst, "url").is_empty() {
        let c = kept_as((grid, &key), None, Some(s(inst, "name")).filter(|n| !n.is_empty()).unwrap_or("Cloud"), s(inst, "url"), had);
        up.push((s(&c, "id").to_owned(), true));
        all.push(c);
    }
    for (c, on) in own_of((grid, &key), listed, had).unwrap_or_default() {
        up.push((s(&c, "id").to_owned(), on));
        all.push(c);
    }
    (account, all, up)
}

impl App {
    /// The name of the computer this app shows, as it's said.
    #[must_use]
    pub fn home_name(&self) -> String {
        match self.pocket.current() {
            Some(c) if is() => s(c, "name").to_owned(),
            _ if self.on_cloud().is_some() => "wisp Cloud".to_owned(),
            // from elsewhere, the computer goes by its own name; its address is only for one that hasn't said it
            _ if is() || !self.is_local() => match self.here.called.trim() {
                "" | "this computer" => crate::here::short(&self.here.url).to_owned(),
                name => name.to_owned(),
            },
            _ => "This computer".to_owned(),
        }
    }

    /// The same inside a sentence.
    #[must_use]
    pub fn home_said(&self) -> String {
        let name = self.home_name();
        if name == "This computer" { "this computer".to_owned() } else { name }
    }

    /// Has it done on the app's own thread, at its next frame.
    fn come(came: &Arc<Mutex<Vec<Came>>>, waker: Option<&rune::Waker>, f: impl FnOnce(&mut Self) + Send + 'static) {
        came.lock().unwrap_or_else(PoisonError::into_inner).push(Box::new(f));
        if let Some(w) = waker {
            w();
        }
    }

    /// A way back onto the app's own thread for an answer that comes on another.
    pub fn pocket_hand(&self) -> impl Fn(Came) + Send + 'static {
        let (came, waker) = (self.pocket.came.clone(), self.waker.clone());
        move |f| Self::come(&came, waker.as_ref(), f)
    }

    pub fn poll_pocket(&mut self) -> bool {
        let all = std::mem::take(&mut *self.pocket.came.lock().unwrap_or_else(PoisonError::into_inner));
        let some = !all.is_empty();
        for f in all {
            f(self);
        }
        some
    }

    /// Signs in to a grid: a code from it, the browser for the yes, then every computer of the account.
    pub fn pocket_in(&mut self, grid: &str, via: &'static str) {
        self.pocket.turn += 1;
        self.pocket.flow = Flow::Asking;
        let (turn, grid, came, waker) = (self.pocket.turn, grid.to_owned(), self.pocket.came.clone(), self.waker.clone());
        net::apart(move || {
            let say = |f: Came| {
                Self::come(&came, waker.as_ref(), move |a: &mut Self| {
                    if a.pocket.turn == turn {
                        f(a);
                    }
                });
            };
            let over = |why: String| say(Box::new(move |a: &mut Self| a.pocket.flow = Flow::Failed(why)));
            let c = match code(ask(Ask::json(format!("{grid}/api/device/code"), &json!({ "name": phone_name() }))).as_ref()) {
                Ok(c) => c,
                Err(why) => return over(why),
            };
            let (user, url) = (c.user.clone(), page(&grid, via, &c.user));
            say(Box::new(move |a: &mut Self| {
                a.pocket_page(&url);
                a.pocket.flow = Flow::Browser { code: user, url };
            }));
            let (mut every, until) = (c.every, now_ms() + c.lives * 1000);
            loop {
                std::thread::sleep(Duration::from_secs(every));
                if now_ms() > until {
                    return over("The code expired. Sign in again.".to_owned());
                }
                match granted(ask(Ask::json(format!("{grid}/api/device/token"), &json!({ "device_code": c.device }))).as_ref()) {
                    Try::Again => {}
                    Try::Slower => every += 5,
                    Try::Over(why) => return over(why.to_owned()),
                    Try::In(b) => return Self::let_in_by(&grid, b, &say),
                }
            }
        });
    }

    /// A code a computer showed, scanned: this phone is let in at once, with no page to open.
    pub fn pocket_pair(&mut self, text: &str) -> bool {
        let Some((grid, code)) = scanned(text) else { return false };
        self.pocket.turn += 1;
        self.pocket.flow = Flow::Listing;
        let (turn, came, waker) = (self.pocket.turn, self.pocket.came.clone(), self.waker.clone());
        net::apart(move || {
            let say = |f: Came| {
                Self::come(&came, waker.as_ref(), move |a: &mut Self| {
                    if a.pocket.turn == turn {
                        f(a);
                    }
                });
            };
            let r = ask(Ask::json(format!("{grid}/api/device/pair/redeem"), &json!({ "code": code, "name": phone_name() })));
            let b = r.as_ref().and_then(Full::json).unwrap_or_default();
            if s(&b, "token").starts_with("wgd_") {
                return Self::let_in_by(&grid, b, &say);
            }
            let why = if s(&b, "error") == "invalid_grant" {
                "That code was used or is too old. Show it again on your computer and scan it."
            } else if r.is_none() {
                "Can't reach wisp Cloud. Check this phone's connection and try again."
            } else {
                "That code didn't work. Show it again on your computer and scan it."
            };
            say(Box::new(move |a: &mut Self| a.pocket.flow = Flow::Failed(why.to_owned())));
        });
        true
    }

    fn let_in_by(grid: &str, b: Value, say: &dyn Fn(Came)) {
        say(Box::new(|a: &mut Self| {
            a.pocket.flow = Flow::Listing;
            crate::native::tell("closeInApp", &json!({}));
        }));
        let token = s(&b, "token").to_owned();
        let listed = ask(Ask::get(format!("{grid}/api/computers")).with("authorization", format!("Bearer {token}")));
        let listed = listed.filter(Full::fine).as_ref().and_then(Full::json).unwrap_or_default();
        let grid = grid.to_owned();
        say(Box::new(move |a: &mut Self| a.pocket_took(&grid, &b, &listed, &token)));
    }

    fn pocket_took(&mut self, grid: &str, b: &Value, listed: &Value, token: &str) {
        let (account, all, up) = taken(grid, b, listed, &self.pocket.list);
        let key = s(&account, "key").to_owned();
        for c in &all {
            if let Err(why) = Pocket::save(c, token) {
                self.pocket.flow = Flow::Failed(format!("This phone can't keep your sign-in safely: {why}"));
                return;
            }
        }
        let _ = sealed::set(&key, token);
        self.pocket.accounts.retain(|x| s(x, "key") != key);
        self.pocket.accounts.push(account);
        self.pocket.list.retain(|x| s(x, "account") != key);
        self.pocket.list.extend(all);
        self.pocket.up.extend(up);
        self.pocket.flow = Flow::Idle;
        self.pocket.keep();
        // the first sign-in on a phone goes straight in: the cloud computer, or the first that's on
        if self.pocket.list.iter().all(|c| s(c, "id") != self.pocket.on) {
            let first =
                self.pocket.list.iter().find(|c| self.pocket.up.get(s(c, "id")) == Some(&true)).or_else(|| self.pocket.list.first());
            if let Some(id) = first.map(|c| s(c, "id").to_owned()) {
                self.pocket_open(&id);
            }
        }
    }

    /// The sign-in's page: over the app on a phone, so it goes by itself once you're in.
    pub fn pocket_page(&mut self, url: &str) {
        if crate::native::here() {
            crate::native::tell("openInApp", &json!({ "url": url }));
        } else {
            self.visit = Some(url.to_owned());
        }
    }

    pub fn pocket_cancel(&mut self) {
        crate::native::tell("closeInApp", &json!({}));
        self.pocket.turn += 1;
        self.pocket.flow = Flow::Idle;
    }

    /// Shows this computer's wisp. What was being written stays.
    pub fn pocket_open(&mut self, id: &str) {
        let Some(c) = self.pocket.list.iter().find(|c| s(c, "id") == id).cloned() else { return };
        id.clone_into(&mut self.pocket.on);
        self.pocket.open = false;
        self.pocket.since = None;
        self.pocket.keep();
        self.pocket.way = None;
        if crate::tunnel::is(&c) {
            self.connect("");
            return self.tunnel_open(&c, "");
        }
        let_in(&c);
        self.connect(s(&c, "url"));
        self.look_here();
    }

    /// Looks for the computer shown last once more.
    pub fn pocket_again(&mut self) {
        match self.pocket.current().cloned() {
            Some(c) if crate::tunnel::is(&c) => {
                s(&c, "id").clone_into(&mut self.pocket.on);
                self.tunnel_open(&c, "");
            }
            // none was open, since the one before left the list
            Some(c) if self.here.url.is_empty() => self.pocket_open(s(&c, "id")),
            _ => {
                self.look_here();
                self.pocket_look();
            }
        }
    }

    /// Reads a code with this phone's camera, and lets the computer that shows it in.
    pub fn pocket_scan(&mut self) {
        self.phone("scanCode", &json!({}), |a, r| match r {
            Ok(v) if v.get("denied") == Some(&Value::Bool(true)) => {
                a.say("wisp may not use the camera. Allow it in this phone's Settings.".to_owned());
            }
            Ok(v) => {
                let text = s(&v, "text").to_owned();
                if !text.is_empty() && !a.pocket_read(&text) {
                    a.say("That isn't a wisp code. On your computer: Settings, Computers, Add your phone.".to_owned());
                }
            }
            Err(e) => a.say(e),
        });
    }

    /// A code read by the camera, in the app or outside it.
    pub fn pocket_read(&mut self, text: &str) -> bool {
        if let Some(c) = crate::tunnel::scanned(text) {
            self.tunnel_keep(c, "");
            return true;
        }
        self.pocket_pair(text)
    }

    /// The one shown left the list: nothing is, until another is picked.
    pub fn left(&mut self) {
        if self.pocket.list.iter().all(|c| s(c, "id") != self.pocket.on) {
            self.pocket.on.clear();
            self.pocket.way = None;
            self.connect("");
            self.here.stage = crate::here::Stage::Gone(String::new());
            self.pocket.open = false;
        }
    }

    /// Signs out: the grid forgets this phone, and its computers leave the list.
    pub fn pocket_out(&mut self, key: &str) {
        let of = |c: &Value| s(c, "account") == key;
        let grid = self.pocket.accounts.iter().find(|a| s(a, "key") == key).map(|a| s(a, "grid").to_owned());
        if let (Some(grid), Some(token)) = (grid, sealed::get(key)) {
            net::ask(Ask::json(format!("{grid}/api/device/revoke"), &json!({})).with("authorization", format!("Bearer {token}")), |_| ());
        }
        sealed::remove(key);
        for c in self.pocket.list.iter().filter(|c| of(c)) {
            Pocket::forget(s(c, "id"));
            net::trust(s(c, "url"), None);
        }
        self.pocket.list.retain(|c| !of(c));
        self.pocket.accounts.retain(|a| s(a, "key") != key);
        self.pocket.keep();
        self.left();
    }

    /// Asks each account which computers it has, and which are on.
    pub fn pocket_look(&mut self) {
        for a in &self.pocket.accounts {
            let (grid, key) = (s(a, "grid").to_owned(), s(a, "key").to_owned());
            let Some(token) = sealed::get(&key) else { continue };
            let (came, waker, turn) = (self.pocket.came.clone(), self.waker.clone(), self.pocket.turn);
            net::ask(Ask::get(format!("{grid}/api/computers")).with("authorization", format!("Bearer {token}")).within(15), move |r| {
                let Some(v) = r.filter(Full::fine).as_ref().and_then(Full::json) else { return };
                Self::come(&came, waker.as_ref(), move |a: &mut Self| {
                    // a sign-in since then knows better, and a sign-out isn't undone
                    if a.pocket.turn == turn && a.pocket.accounts.iter().any(|x| s(x, "key") == key) {
                        a.pocket_follow((&grid, &key), &v, &token);
                    }
                });
            });
        }
    }

    /// Keeps what the grid lists of an account, and the page goes along with the computer it shows.
    fn pocket_follow(&mut self, of: (&str, &str), listed: &Value, token: &str) {
        let Some(now) = own_of(of, listed, &self.pocket.list) else { return };
        self.pocket.up.extend(now.iter().map(|(c, on)| (s(c, "id").to_owned(), *on)));
        let now: Vec<Value> = now.into_iter().map(|x| x.0).collect();
        let Some(f) = followed(&self.pocket.list, of.1, &now, self.pocket.current()) else { return };
        if f.save.iter().any(|c| Pocket::save(c, token).is_err()) {
            return;
        }
        for c in &f.gone {
            Pocket::forget(s(c, "id"));
            self.pocket.up.remove(s(c, "id"));
        }
        for url in &f.left {
            net::trust(url, None);
        }
        self.pocket.list = f.list;
        self.pocket.keep();
        match f.page {
            Goes::Stays => {}
            Goes::To(id) => {
                let open = self.pocket.open;
                self.pocket_open(&id);
                self.pocket.open = open;
            }
            Goes::Left => self.left(),
        }
    }
}

fn ask(a: Ask) -> Option<Full> {
    #[cfg(not(target_arch = "wasm32"))]
    return net::wait(a.within(20));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = a;
        None
    }
}

/// Everything asked of this computer carries the word that lets this phone in.
pub fn let_in(c: &Value) {
    let id = s(c, "id");
    let word = if crate::native::here() {
        crate::native::ask("connect", &json!({ "id": id })).ok().map(|r| s(&r, "token").to_owned()).filter(|t| !t.is_empty())
    } else {
        sealed::get(&format!("token/{id}"))
    };
    net::trust(s(c, "url"), word);
}

fn phone_name() -> &'static str {
    if cfg!(target_os = "ios") { "iPhone" } else { "Android phone" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(status: u16, b: &Value) -> Full {
        Full { status, body: serde_json::to_vec(b).unwrap() }
    }

    #[test]
    fn a_code_is_asked_for_and_waited_on_as_the_grid_says() {
        let c = code(Some(&full(200, &json!({ "device_code": "d", "user_code": "AB-12", "interval": 3, "expires_in": 60 })))).unwrap();
        assert_eq!(c, Code { device: "d".into(), user: "AB-12".into(), every: 3, lives: 60 });
        assert!(code(None).unwrap_err().contains("Can't reach"));
        assert!(code(Some(&full(503, &json!({})))).unwrap_err().contains("trouble"));
        assert!(code(Some(&full(200, &json!({ "hello": 1 })))).unwrap_err().contains("isn't a wisp Grid"));
        let t = |st, b: Value| granted(Some(&full(st, &b)));
        assert_eq!(granted(None), Try::Again);
        assert_eq!(t(400, json!({ "error": "authorization_pending" })), Try::Again);
        assert_eq!(t(400, json!({ "error": "slow_down" })), Try::Slower);
        assert_eq!(t(502, json!({})), Try::Again);
        assert!(matches!(t(400, json!({ "error": "access_denied" })), Try::Over(w) if w.contains("declined")));
        assert!(matches!(t(400, json!({ "error": "invalid_grant" })), Try::Over(w) if w.contains("expired")));
        assert!(matches!(t(200, json!({ "token": "wgd_x" })), Try::In(_)));
    }

    #[test]
    fn the_browser_goes_to_the_provider_and_comes_back_to_the_code() {
        assert_eq!(
            page("https://g.x", "github", "AB 12"),
            "https://g.x/auth/github/start?return=%2Factivate%3Fcode%3DAB%252012%26app%3Dios"
        );
        assert_eq!(page("https://g.x", "", "AB"), "https://g.x/activate?code=AB&app=ios");
    }

    #[test]
    fn a_typed_grid_is_https_unless_it_is_on_this_phone() {
        assert_eq!(grid(" grid.example.com/ "), Ok("https://grid.example.com".to_owned()));
        assert_eq!(grid("https://g.x/settings"), Ok("https://g.x".to_owned()));
        assert_eq!(grid("wisp.localhost:4960"), Ok("http://wisp.localhost:4960".to_owned()));
        assert!(grid("http://g.x").unwrap_err().contains("https"));
        for bad in ["", "studio", "a b.c", "me@g.x"] {
            assert!(grid(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_a_code_of_ours_is_taken_from_a_camera() {
        let good = "wisp+grid://grid.trywisp.dev?pair=wgp_abcdefghij0123456789&name=Studio";
        assert_eq!(scanned(good), Some((CLOUD.to_owned(), "wgp_abcdefghij0123456789".to_owned())));
        for bad in [
            "https://grid.trywisp.dev?pair=wgp_abcdefghij0123456789",
            "wisp+grid://evil?pair=wgp_abcdefghij0123456789",
            "wisp+grid://a.b?pair=wgp_short",
            "wisp+grid://a.b/c?pair=wgp_abcdefghij0123456789",
            "",
        ] {
            assert_eq!(scanned(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_accounts_are_there_after_an_update() {
        let list = [
            json!({ "id": "1", "account": "https://g.x#ada" }),
            json!({ "id": "2", "account": "https://g.x#ada" }),
            json!({ "id": "3", "kind": "ssh" }),
        ];
        let all = accounts_of(&list, &[]);
        assert_eq!(all, [json!({ "key": "https://g.x#ada", "grid": "https://g.x", "handle": "ada", "name": "ada" })]);
        let named = [json!({ "key": "https://g.x#ada", "name": "Ada" })];
        assert_eq!(accounts_of(&list, &named), named);
    }

    #[test]
    fn a_sign_in_brings_every_computer_and_keeps_what_was_known() {
        let b = json!({ "token": "wgd_x", "user": { "handle": "ada", "name": "Ada" }, "instance": { "url": "https://ada.g.x/", "name": "Cloud" } });
        let had = [json!({ "id": "cloud:https://g.x#ada:m1", "name": "Old", "peer": "p1" })];
        let listed = json!([{ "id": "m1", "name": "Studio", "url": "https://m1.g.x", "online": false }, { "id": "", "url": "x" }]);
        let (a, all, up) = taken("https://g.x", &b, &listed, &had);
        assert_eq!((s(&a, "key"), s(&a, "name")), ("https://g.x#ada", "Ada"));
        assert_eq!(all.iter().map(|c| s(c, "name")).collect::<Vec<_>>(), ["Cloud", "Studio"]);
        assert_eq!(all.iter().map(in_cloud).collect::<Vec<_>>(), [true, false]);
        assert_eq!((s(&all[0], "url"), s(&all[1], "peer")), ("https://ada.g.x", "p1"));
        assert_eq!(up.iter().map(|x| x.1).collect::<Vec<_>>(), [true, false]);
    }

    const ADA: &str = "https://g.x#ada";

    /// What this phone keeps, once the grid lists this.
    fn follow(list: &[Value], listed: &Value, on: &str) -> Option<Followed> {
        let now: Vec<Value> = own_of(("https://g.x", ADA), listed, list).unwrap().into_iter().map(|x| x.0).collect();
        followed(list, ADA, &now, list.iter().find(|c| s(c, "id").ends_with(on)))
    }

    fn mine() -> Vec<Value> {
        vec![
            kept_as(("https://g.x", ADA), None, "Cloud", "https://ada.g.x", &[]),
            kept_as(("https://g.x", ADA), Some("m1"), "Studio", "https://studio-3--ada.g.x", &[]),
            json!({ "id": "ssh:1", "kind": "ssh", "name": "Pi" }),
            kept_as(("https://g.x", "https://g.x#bob"), Some("b1"), "Bob's", "https://bob.g.x", &[]),
        ]
    }

    #[test]
    fn a_computer_added_to_the_grid_anew_is_found_at_its_new_address() {
        let listed = json!([{ "id": "m2", "name": "Studio", "url": "https://studio--ada.g.x", "online": true }]);
        let f = follow(&mine(), &listed, ":m1").unwrap();
        assert_eq!(f.list.iter().map(|c| s(c, "name")).collect::<Vec<_>>(), ["Cloud", "Pi", "Bob's", "Studio"]);
        assert_eq!(f.save.iter().map(|c| s(c, "url")).collect::<Vec<_>>(), ["https://studio--ada.g.x"]);
        assert_eq!(f.gone.iter().map(|c| s(c, "computer")).collect::<Vec<_>>(), ["m1"]);
        assert_eq!(f.left, ["https://studio-3--ada.g.x"]);
        assert_eq!(f.page, Goes::To(format!("cloud:{ADA}:m2")));
    }

    #[test]
    fn the_page_moves_only_with_the_computer_it_shows() {
        let studio = |url: &str| json!({ "id": "m1", "name": "Studio", "url": url, "online": false });
        let old = "https://studio-3--ada.g.x";
        assert!(follow(&mine(), &json!([studio(old)]), ":m1").is_none(), "off isn't gone");
        let moved = follow(&mine(), &json!([studio("https://new--ada.g.x")]), ":m1").unwrap();
        assert_eq!((moved.page, moved.gone.len()), (Goes::To(format!("cloud:{ADA}:m1")), 0));
        let more = json!([studio(old), { "id": "m2", "name": "Laptop", "url": "https://laptop--ada.g.x" }]);
        let more = follow(&mine(), &more, ":m1").unwrap();
        assert_eq!((more.page, more.list.len(), more.left.len()), (Goes::Stays, 5, 0));
        let gone = |on: &str| follow(&mine(), &json!([]), on).unwrap().page;
        assert_eq!([gone(":m1"), gone(":box"), gone("ssh:1")], [Goes::Left, Goes::Stays, Goes::Stays]);
    }

    #[test]
    fn the_first_computer_of_a_phone_with_none_is_opened() {
        let listed = json!([{ "id": "m2", "name": "Studio", "url": "https://studio--ada.g.x", "online": true }]);
        let f = follow(&[], &listed, ":m1").unwrap();
        assert_eq!((f.page, f.list.len()), (Goes::To(format!("cloud:{ADA}:m2")), 1));
    }

    #[test]
    fn an_answer_that_is_no_list_changes_nothing() {
        assert!(own_of(("https://g.x", ADA), &json!({ "error": "busy" }), &mine()).is_none());
    }

    #[test]
    fn an_account_with_no_computer_left_is_still_asked() {
        let ada = json!({ "key": ADA, "grid": "https://g.x", "handle": "ada", "name": "Ada" });
        assert_eq!(accounts_of(&[], std::slice::from_ref(&ada)), [ada]);
    }
}
