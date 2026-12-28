//! The connection to a wisp: the sync stream (`GET /api/events`) through the same machine the CLI and the TUI use
//! ([`SyncClient`]), and commands (`POST /api/cmd`). It lives on its own threads; the UI thread only drains [`Link::take`].

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::net::{self, Ask, Piece, Stop};
use crate::pics::encoded;
use crate::sys::{Instant, SystemTime, UNIX_EPOCH};

use rune::Waker;
use serde_json::{Value, json};
use wisp_protocol::{ClientMessage, EntityOp, Row, ServerMessage};
use wisp_sync::client::{Input, Options, Output, State, SyncClient};
use wisp_sync::sse::{SseParser, decode_frame};

/// No answer at all: the computer is away.
pub const GONE: &str = "Wisp isn't answering.";

/// What a command was for, so its answer lands where it was asked.
#[derive(Debug, Clone, PartialEq)]
pub enum For {
    Agents,
    Crew,
    /// a new task: open it, if you're still where it was begun. The send's number (0: a button began it).
    Created(u64, crate::state::Page),
    /// a follow-up on this task, and the words to put back if it's refused
    Sent(u64, String, String),
    /// a task leaving or coming back: its state before, put back if it's refused
    Moved(String, Box<Value>),
    /// the panel's reads, for this task
    Files(String),
    File(String),
    Prs(String),
    /// what the wisp found for this question (⌘K)
    Found(String),
    /// a crew member was changed, or came
    CrewMoved,
    Joined,
    /// who wakes whom
    Hands,
    Machines,
    /// this machine is awake
    Awake(String),
    Plans,
    /// words to put on the clipboard
    Copied,
    /// the command that carries a task on in a terminal
    Resume,
    /// a folder put back to before a message
    Restored,
    /// a task carried on in its own terminal here
    TakeOver(String),
    /// an answer on the side, and the files `@` can name
    Aside(String, String),
    Names(String),
    /// how a task began, to write it again
    Again(String),
    Settings,
    Issues,
    /// a file on its way up: the draft it belongs to and its number
    Uploaded(String, u64),
    /// a shell or a running app, started: the screen it's for, by its key
    Started(u64),
    /// where this task's app runs, and the page it shows
    Run(String),
    /// a note's picture: its task and its number
    Shot(String, u64),
    /// a key on its way to a program: nothing to do either way
    Quiet,
    /// nothing to do but say so
    Said(String),
    /// something a page shows, by its key
    Read(String),
    /// something done: what to say, and what to ask again
    Did {
        cmd: String,
        said: String,
        again: Vec<String>,
    },
    /// what to do with it, said where it was asked
    Then(Then),
    Other,
}

type Does = Box<dyn FnOnce(&mut crate::state::App, Result<Value, String>) + Send>;

/// Something to do once, with an answer.
#[derive(Clone)]
pub struct Then(Arc<Mutex<Option<Does>>>);

impl Then {
    pub fn new(f: impl FnOnce(&mut crate::state::App, Result<Value, String>) + Send + 'static) -> Self {
        Self(Arc::new(Mutex::new(Some(Box::new(f)))))
    }

    #[must_use]
    pub fn take(&self) -> Option<Does> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl std::fmt::Debug for Then {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Then")
    }
}

impl PartialEq for Then {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

#[derive(Debug)]
pub enum News {
    /// where the way to this wisp stands
    Here(crate::here::Stage),
    /// the process that answers, and whether this app just started it
    Serves(u64, bool),
    /// what the wisp calls the computer it's on
    Named(String),
    State(State),
    Snapshot(String, Vec<Row>),
    Ops(Vec<EntityOp>),
    /// the text an agent is writing now (never stored)
    Live(Value),
    /// a dictation, by its number
    Heard(u64, crate::voice::Heard),
    /// what listens for a note on the Pad, by its number
    Ear(u64, wisp_pad_api::Who, crate::listen::Says),
    /// a call, by its number
    Call(u64, Box<crate::call::Said>),
    /// a plugin was switched, trusted, put in or taken out
    Plugins,
    /// something the wisp says to every window
    Told(Value),
    Answer(For, Result<Value, String>),
    /// what a shell or a running app wrote, for the screen with this key
    Term(u64, Said),
    /// a file's bytes, for the picture with this key
    Bytes(String, Result<Vec<u8>, String>),
    /// a file's bytes, and what to do with them
    Taken(Take, Result<Vec<u8>, String>),
}

type Takes = Box<dyn FnOnce(&mut crate::state::App, Result<Vec<u8>, String>) + Send>;

/// Something to do once, with a file.
pub struct Take(pub Takes);

impl std::fmt::Debug for Take {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Take")
    }
}

/// One thing a program's stream says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// attached: everything it wrote comes again after this
    Hello,
    Data(String),
    /// it ended, or isn't there
    Ended,
}

/// Where a file's bytes are: read on the link's own thread, never the window's.
#[derive(Debug, Clone)]
pub enum Bytes {
    File(std::path::PathBuf),
    Here(Vec<u8>),
    /// one the system's picker gave
    Picked(rune::FileHandle),
    /// one pasted in a browser, which reads it itself
    #[cfg(target_arch = "wasm32")]
    Pasted(rune::WebFile),
}

enum In {
    Watch(String, bool),
    /// a command, what it takes, whose it is (empty: yours), and what it's for
    Cmd(String, Value, String, For),
    Upload {
        to: &'static str,
        name: String,
        mime: String,
        from: Bytes,
        why: For,
    },
    Fetch {
        path: String,
        key: String,
    },
    Take {
        path: String,
        then: Take,
    },
    Follow {
        path: String,
        key: u64,
        stop: Stop,
    },
    Chunk(u64, Vec<u8>),
    Ended(u64),
    /// a phone came back to the app, or its way there opened: a try that waits its turn goes now
    Now,
    /// a wait for another try is over, by its number
    Again(u64),
    /// a sub or an unsub went up
    Posted,
    Close,
}

#[derive(Default)]
struct Out {
    news: Vec<News>,
    waker: Option<Waker>,
}

/// The UI's end: say what to follow and what to do, take what came.
#[derive(Clone)]
pub struct Link {
    at: Arc<str>,
    tx: Tx,
    out: Arc<Mutex<Out>>,
}

fn put(out: &Mutex<Out>, news: News) {
    let mut o = out.lock().unwrap_or_else(PoisonError::into_inner);
    o.news.push(news);
    if let Some(w) = o.waker.clone() {
        drop(o);
        w();
    }
}

/// A key no other command has: the time and a counter (a command is run once per key, so a resend is safe).
fn fresh_key() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("native-{t:x}-{:x}-{:x}", crate::sys::pid(), N.fetch_add(1, Ordering::Relaxed))
}

impl Link {
    /// Connects to the wisp at `url` and follows `topics`.
    #[must_use]
    pub fn open(url: &str, topics: &[&str]) -> Self {
        Self::opened(url, topics, false)
    }

    /// The same, without waking a computer that sleeps: only a task opened there does.
    #[must_use]
    pub fn open_quiet(url: &str, topics: &[&str]) -> Self {
        Self::opened(url, topics, true)
    }

    fn opened(url: &str, topics: &[&str], passive: bool) -> Self {
        let out = Arc::new(Mutex::new(Out::default()));
        let topics: Vec<String> = topics.iter().map(|t| (*t).to_owned()).collect();
        let at: Arc<str> = url.trim_end_matches('/').into();
        let tx = start(at.to_string(), out.clone(), topics, passive);
        Self { at, tx, out }
    }

    /// A link to nowhere: tests and the speed check hand the app its news themselves.
    #[must_use]
    pub fn offline() -> Self {
        Self { at: "".into(), tx: nowhere(), out: Arc::default() }
    }

    /// The same, and what's asked of it: each command with what it takes and what waits for its answer.
    #[cfg(test)]
    pub fn caught() -> (Self, impl FnMut() -> Vec<(String, Value, For)>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let asked = move || {
            let cmd = |x| if let In::Cmd(cmd, args, _, why) = x { Some((cmd, args, why)) } else { None };
            rx.try_iter().filter_map(cmd).collect()
        };
        (Self { at: "".into(), tx, out: Arc::default() }, asked)
    }

    pub fn waker(&self, w: &Waker) {
        let mut o = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = !o.news.is_empty();
        o.waker = Some(w.clone());
        drop(o);
        if waiting {
            w();
        }
    }

    pub(crate) fn put(&self, n: News) {
        put(&self.out, n);
    }

    /// Leaves this wisp: its stream ends and nothing more comes from it.
    pub fn close(&self) {
        let _ = self.tx.send(In::Close);
    }

    /// The whole address of something this wisp serves, for the browser.
    #[must_use]
    pub fn address(&self, path: &str) -> String {
        if path.starts_with("http") { path.to_owned() } else { format!("{}{path}", self.at) }
    }

    /// Where this wisp is, for something that reads from it by itself.
    #[must_use]
    pub fn at(&self) -> Arc<str> {
        self.at.clone()
    }

    /// Reads a file the wisp serves: a picture in an answer, one sent with a message.
    pub fn fetch(&self, path: String, key: String) {
        let _ = self.tx.send(In::Fetch { path, key });
    }

    /// Follows what a program writes (`/api/sessions/<id>/shell`) until it ends or `stop` is set; a dropped connection is
    /// taken up again, and the program's whole screen comes again with it.
    pub fn follow(&self, path: String, key: u64, stop: Stop) {
        let _ = self.tx.send(In::Follow { path, key, stop });
    }

    /// Another frame after `secs` even if nothing comes (a toast that has to go).
    pub fn try_now(&self) {
        let _ = self.tx.send(In::Now);
    }

    pub fn wake_in(&self, secs: u64) {
        self.wake_ms(secs * 1000);
    }

    pub fn wake_ms(&self, ms: u64) {
        let out = self.out.clone();
        net::later(ms, move || {
            let w = out.lock().unwrap_or_else(PoisonError::into_inner).waker.clone();
            if let Some(w) = w {
                w();
            }
        });
    }

    pub fn take(&self) -> Vec<News> {
        std::mem::take(&mut self.out.lock().unwrap_or_else(PoisonError::into_inner).news)
    }

    pub fn watch(&self, topic: String, on: bool) {
        let _ = self.tx.send(In::Watch(topic, on));
    }

    /// Sends a file's bytes up; a prompt then names it by the id that comes back.
    pub fn upload(&self, name: String, mime: String, from: Bytes, why: For) {
        self.upload_to("/api/uploads", name, mime, from, why);
    }

    pub fn upload_to(&self, to: &'static str, name: String, mime: String, from: Bytes, why: For) {
        let _ = self.tx.send(In::Upload { to, name, mime, from, why });
    }

    /// Reads a file the wisp serves, for something to be done with it here.
    pub fn bytes(&self, path: String, then: impl FnOnce(&mut crate::state::App, Result<Vec<u8>, String>) + Send + 'static) {
        let _ = self.tx.send(In::Take { path, then: Take(Box::new(then)) });
    }

    pub fn cmd(&self, cmd: &str, args: Value, why: For) {
        self.cmd_as("", cmd, args, why);
    }

    /// The same, asked by a plugin of yours: held to what it may do, never to what you may.
    pub fn cmd_as(&self, plugin: &str, cmd: &str, args: Value, why: For) {
        let _ = self.tx.send(In::Cmd(cmd.to_owned(), args, plugin.to_owned(), why));
    }
}

impl Link {
    /// Both go to one wisp.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.at == other.at
    }
}

/// How a word reaches the connection: an app keeps it on a thread of its own, a browser runs it between two frames.
#[cfg(not(target_arch = "wasm32"))]
type Tx = std::sync::mpsc::Sender<In>;
#[cfg(target_arch = "wasm32")]
type Tx = page::Tx;

#[cfg(not(target_arch = "wasm32"))]
fn start(url: String, out: Arc<Mutex<Out>>, topics: Vec<String>, passive: bool) -> Tx {
    let (tx, rx) = std::sync::mpsc::channel();
    let back = tx.clone();
    std::thread::spawn(move || {
        let mut w = Wire::new(url, back, out);
        w.begin(topics, passive);
        while rx.recv().is_ok_and(|x| w.hear(x)) {}
    });
    tx
}

#[cfg(target_arch = "wasm32")]
fn start(url: String, out: Arc<Mutex<Out>>, topics: Vec<String>, passive: bool) -> Tx {
    let tx = Tx::default();
    let mut w = Wire::new(url, tx.clone(), out);
    w.begin(topics, passive);
    tx.run(w);
    tx
}

fn nowhere() -> Tx {
    #[cfg(not(target_arch = "wasm32"))]
    return std::sync::mpsc::channel().0;
    #[cfg(target_arch = "wasm32")]
    return Tx::default();
}

struct Wire {
    url: String,
    id: String,
    tx: Tx,
    out: Arc<Mutex<Out>>,
    sync: SyncClient,
    parser: SseParser,
    /// which opened stream counts: a late chunk of the one before is dropped
    stream: Arc<AtomicU64>,
    reading: Stop,
    start: Instant,
    /// subs and unsubs keep their order: one goes at a time
    posts: VecDeque<ClientMessage>,
    posting: bool,
    /// which wait for another try counts
    retry: u64,
    waits: bool,
}

impl Wire {
    fn new(url: String, tx: Tx, out: Arc<Mutex<Out>>) -> Self {
        let id = fresh_key();
        let sync = SyncClient::new(Options::new("local", id.clone(), env!("CARGO_PKG_VERSION")));
        Self {
            url,
            id,
            tx,
            out,
            sync,
            parser: SseParser::new(),
            stream: Arc::default(),
            reading: Stop::default(),
            start: Instant::now(),
            posts: VecDeque::new(),
            posting: false,
            retry: 0,
            waits: false,
        }
    }

    fn now(&self) -> i64 {
        i64::try_from(self.start.elapsed().as_millis()).unwrap_or(i64::MAX)
    }

    fn step(&mut self, input: Input) {
        let now = self.now();
        let outs = self.sync.handle(input, now);
        self.carry(outs);
    }

    fn begin(&mut self, topics: Vec<String>, passive: bool) {
        for topic in topics {
            self.step(Input::Subscribe { topic, passive });
        }
        self.step(Input::Open);
    }

    /// One word said to the connection. False: it's over.
    fn hear(&mut self, got: In) -> bool {
        match got {
            In::Watch(topic, true) => self.step(Input::Subscribe { topic, passive: false }),
            In::Watch(topic, false) => self.step(Input::Unsubscribe { topic, passive: false }),
            In::Cmd(cmd, args, of, why) => self.cmd(&cmd, &args, &of, why),
            In::Upload { to, name, mime, from, why } => self.upload(to, name, &mime, from, why),
            In::Fetch { path, key } => self.fetch(&path, move |r| News::Bytes(key, r)),
            In::Take { path, then } => self.fetch(&path, move |r| News::Taken(then, r)),
            In::Follow { path, key, stop } => follow(format!("{}{path}", self.url), key, stop, self.out.clone(), 250),
            In::Chunk(n, bytes) if n == self.stream.load(Ordering::Relaxed) => {
                for e in self.parser.push(&bytes) {
                    if let Some((id, messages)) = decode_frame(&e) {
                        for m in &messages {
                            if let ServerMessage::Welcome(w) = m {
                                put(&self.out, News::Named(w.peer.name.clone()));
                            }
                        }
                        self.step(Input::Frame { id, messages });
                    }
                }
            }
            In::Ended(n) if n == self.stream.load(Ordering::Relaxed) => self.step(Input::Lost),
            In::Now if self.waits => self.step(Input::Open),
            In::Chunk(..) | In::Ended(_) | In::Now => {}
            In::Again(n) => {
                if n == self.retry {
                    self.step(Input::Open);
                }
            }
            In::Posted => {
                self.posting = false;
                self.post();
            }
            In::Close => {
                self.stream.fetch_add(1, Ordering::Relaxed);
                self.reading.leave();
                return false;
            }
        }
        true
    }

    fn post(&mut self) {
        if self.posting {
            return;
        }
        let Some(m) = self.posts.pop_front() else { return };
        self.posting = true;
        let body = serde_json::to_vec(&m).unwrap_or_default();
        let tx = self.tx.clone();
        let a = Ask::post(format!("{}/api/events", self.url), "application/json", body).with("x-wisp-client", &self.id).within(20);
        net::ask(a, move |_| {
            let _ = tx.send(In::Posted);
        });
    }

    fn carry(&mut self, outs: Vec<Output>) {
        for o in outs {
            match o {
                Output::Request { params } => self.open(&params),
                Output::Send(m) => {
                    self.posts.push_back(m);
                    self.post();
                }
                Output::Snapshot { topic, rows, .. } => put(&self.out, News::Snapshot(topic, rows)),
                Output::EntityOps { ops, .. } => put(&self.out, News::Ops(ops)),
                Output::Notice(n) if n.kind == "live" => put(&self.out, News::Live(n.data)),
                Output::Notice(n) if n.kind == "plugins.changed" => put(&self.out, News::Plugins),
                Output::Notice(n) if n.kind == "toast" => put(&self.out, News::Told(n.data)),
                Output::State { state, .. } => put(&self.out, News::State(state)),
                Output::Retry { at } => {
                    self.retry += 1;
                    self.waits = true;
                    let (n, tx) = (self.retry, self.tx.clone());
                    net::later(u64::try_from(at - self.now()).unwrap_or(0), move || {
                        let _ = tx.send(In::Again(n));
                    });
                }
                _ => {}
            }
        }
    }

    fn open(&mut self, params: &BTreeMap<String, String>) {
        self.parser = SseParser::new();
        // a try that was waiting is this one
        self.retry += 1;
        self.waits = false;
        let n = self.stream.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, now) = (self.tx.clone(), self.stream.clone());
        let mut url = format!("{}/api/events", self.url);
        for (i, (k, v)) in params.iter().enumerate() {
            let _ = write!(url, "{}{k}={}", if i == 0 { '?' } else { '&' }, encoded(v));
        }
        std::mem::take(&mut self.reading).leave();
        net::stream(Ask::get(url).with("accept", "text/event-stream"), self.reading.clone(), move |p| match p {
            Piece::Began(s) => (200..300).contains(&s),
            // another was opened since, or this wisp was left: this one is let go of
            Piece::Bytes(b) => now.load(Ordering::Relaxed) == n && tx.send(In::Chunk(n, b.to_vec())).is_ok(),
            Piece::Ended => tx.send(In::Ended(n)).is_ok(),
        });
    }

    fn fetch(&self, path: &str, news: impl FnOnce(Result<Vec<u8>, String>) -> News + Send + 'static) {
        let out = self.out.clone();
        let url = if path.starts_with("http") { path.to_owned() } else { format!("{}{path}", self.url) };
        net::ask(Ask::get(url).within(60), move |r| {
            let r = r.filter(net::Full::fine).map(|r| r.body);
            put(&out, news(r.ok_or_else(|| "That file isn't there any more, or it's too big to show here.".to_owned())));
        });
    }

    fn upload(&self, to: &str, name: String, mime: &str, from: Bytes, why: For) {
        let (out, url) = (self.out.clone(), format!("{}{to}?name={}&type={}", self.url, encoded(&name), encoded(mime)));
        let said = name.clone();
        let send = move |b: Option<Vec<u8>>| {
            let Some(b) = b else {
                return put(&out, News::Answer(why, Err(format!("{said} couldn't be read."))));
            };
            net::ask(Ask::post(url, "application/octet-stream", b).within(300), move |r| {
                let answer = match r {
                    None => Err(GONE.to_owned()),
                    Some(r) => match r.json() {
                        Some(v) if r.fine() => Ok(v),
                        v => Err(v
                            .iter()
                            .flat_map(|v| ["/error/message", "/message", "/error"].map(|k| v.pointer(k)))
                            .find_map(|x| x.and_then(Value::as_str))
                            .unwrap_or("That file couldn't be attached.")
                            .to_owned()),
                    },
                };
                put(&out, News::Answer(why, answer));
            });
        };
        // read where the window doesn't wait for it
        let from = match from {
            Bytes::Here(b) => rune::FileHandle::from_bytes(name, b),
            Bytes::File(p) => rune::FileHandle::from_path(p),
            Bytes::Picked(f) => f,
            #[cfg(target_arch = "wasm32")]
            Bytes::Pasted(f) => return net::pasted(f, send),
        };
        net::whole(vec![from], move |b| send(b.into_iter().next().and_then(Result::ok)));
    }

    fn cmd(&self, cmd: &str, args: &Value, of: &str, why: For) {
        let out = self.out.clone();
        let mut a = Ask::json(format!("{}/api/cmd", self.url), &json!({ "cmd": cmd, "args": args }))
            .with("idempotency-key", fresh_key())
            .with("x-wisp-client", &self.id)
            .within(60);
        if !of.is_empty() {
            a = a.with("x-wisp-plugin", of);
        }
        net::ask(a, move |r| {
            put(&out, News::Answer(why, answered(r)));
        });
    }
}

/// What a command came to.
fn answered(r: Option<net::Full>) -> Result<Value, String> {
    let Some(r) = r else { return Err(GONE.to_owned()) };
    let v = r.json();
    let said = v.as_ref().and_then(|v| v.pointer("/error/message")).and_then(Value::as_str).map(str::to_owned);
    match v {
        Some(mut v) if v.get("ok") == Some(&Value::Bool(true)) => Ok(v.get_mut("result").map_or_default(Value::take)),
        Some(v) if v.pointer("/error/reason").and_then(Value::as_str) == Some(crate::launch::HOLD) => Err(crate::launch::HOLD.to_owned()),
        // what stands before the wisp answered, not the wisp
        _ if said.is_none() && (502..=504).contains(&r.status) => Err(GONE.to_owned()),
        Some(_) => Err(said.unwrap_or_else(|| "That didn't work.".to_owned())),
        None => Err("wisp's answer couldn't be read.".to_owned()),
    }
}

/// Follows what a program writes, and takes it up again when it drops, until it has ended or nobody looks.
fn follow(url: String, key: u64, stop: Stop, out: Arc<Mutex<Out>>, wait: u64) {
    if stop.left() {
        return;
    }
    let mut parser = SseParser::new();
    let (mut over, mut wait) = (false, wait);
    net::stream(Ask::get(url.clone()).with("accept", "text/event-stream"), stop.clone(), move |p| match p {
        Piece::Began(s) => {
            let fine = (200..300).contains(&s);
            if fine {
                wait = 250;
            }
            // the wisp has no such screen: said, not asked for again and again behind an empty page
            if s == 404 {
                put(&out, News::Term(key, Said::Ended));
                over = true;
            }
            fine
        }
        Piece::Bytes(b) => {
            for e in parser.push(b) {
                match e.event.as_str() {
                    "hello" => put(&out, News::Term(key, Said::Hello)),
                    "data" => {
                        if let Ok(t) = serde_json::from_str::<String>(&e.data) {
                            put(&out, News::Term(key, Said::Data(t)));
                        }
                    }
                    "exit" | "gone" => {
                        put(&out, News::Term(key, Said::Ended));
                        over = true;
                        return false;
                    }
                    _ => {}
                }
            }
            true
        }
        Piece::Ended => {
            if !over {
                let (url, stop, out) = (url.clone(), stop.clone(), out.clone());
                net::later(wait, move || follow(url, key, stop, out, (wait * 2).min(5_000)));
            }
            false
        }
    });
}

/// The connection in a browser: there's one thread, so a word waits in a row and is heard right after what said it.
#[cfg(target_arch = "wasm32")]
mod page {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex, PoisonError};

    use super::{In, Wire};

    #[derive(Default)]
    struct Row {
        words: VecDeque<In>,
        wire: Option<Box<Wire>>,
        due: bool,
        over: bool,
    }

    #[derive(Clone, Default)]
    pub struct Tx(Arc<Mutex<Row>>);

    impl Tx {
        pub fn send(&self, x: In) -> Result<(), ()> {
            let mut r = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if r.over {
                return Err(());
            }
            r.words.push_back(x);
            if !std::mem::replace(&mut r.due, true) {
                let me = self.clone();
                wasm_bindgen_futures::spawn_local(async move { me.hear() });
            }
            Ok(())
        }

        pub fn run(&self, wire: Wire) {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).wire = Some(Box::new(wire));
        }

        fn hear(&self) {
            loop {
                let (x, mut wire) = {
                    let mut r = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                    let (Some(x), true) = (r.words.pop_front(), r.wire.is_some()) else {
                        r.due = false;
                        return;
                    };
                    let Some(w) = r.wire.take() else { return };
                    (x, w)
                };
                // what it does may say more words: the row is free meanwhile
                let on = wire.hear(x);
                let mut r = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                if on {
                    r.wire = Some(wire);
                } else {
                    (r.over, r.words) = (true, VecDeque::new());
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GONE, answered};
    use crate::net::Full;

    #[test]
    fn what_stands_before_a_wisp_thats_away_isnt_the_wisp_refusing() {
        let said = |status, body: &str| answered(Some(Full { status, body: body.as_bytes().to_vec() })).unwrap_err();
        assert_eq!(said(502, r#"{"error":"wisp here didn't answer"}"#), GONE);
        assert_eq!(said(504, "<html>"), GONE);
        assert_eq!(said(503, r#"{"ok":false,"error":{"code":"unavailable","message":"no codex"}}"#), "no codex");
        assert_eq!(said(400, r#"{"ok":false,"error":{"message":"too long"}}"#), "too long");
        assert_eq!(answered(None).unwrap_err(), GONE);
    }
}
