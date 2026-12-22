//! The connection to a wisp: the sync stream (`GET /api/events`) through the same machine the CLI and the TUI use
//! ([`SyncClient`]), and commands (`POST /api/cmd`). It lives on its own threads; the UI thread only drains [`Link::take`].

use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rune::Waker;
use serde_json::{Value, json};
use wisp_protocol::{ClientMessage, EntityOp, Row};
use wisp_sync::client::{Input, Options, Output, State, SyncClient};
use wisp_sync::sse::{SseParser, decode_frame};

/// What a command was for, so its answer lands where it was asked.
#[derive(Debug, Clone, PartialEq)]
pub enum For {
    Agents,
    Crew,
    /// a new task: open it, if you're still where it was begun. The send's number (0: a button began it).
    Created(u64, crate::state::Page),
    /// a side discussion: open it beside its task
    Side,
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
    Aside(String),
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
    /// the port here that reaches the page on the computer it runs on
    Forwarded(String),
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
    State(State),
    Snapshot(String, Vec<Row>),
    Ops(Vec<EntityOp>),
    /// the text an agent is writing now (never stored)
    Live(Value),
    /// a dictation, by its number
    Heard(u64, crate::voice::Heard),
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
        stop: Arc<AtomicBool>,
    },
    Chunk(u64, Vec<u8>),
    Ended(u64),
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
    tx: Sender<In>,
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
    use std::sync::atomic::AtomicU64;
    static N: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("native-{t:x}-{:x}-{:x}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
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
        let (tx, rx) = channel();
        let out = Arc::new(Mutex::new(Out::default()));
        let topics: Vec<String> = topics.iter().map(|t| (*t).to_owned()).collect();
        let at: Arc<str> = url.trim_end_matches('/').into();
        let (url, back, o) = (url.trim_end_matches('/').to_owned(), tx.clone(), out.clone());
        std::thread::spawn(move || Wire::new(url, back, o).run(&rx, topics, passive));
        Self { at, tx, out }
    }

    /// A link to nowhere: tests and the speed check hand the app its news themselves.
    #[must_use]
    pub fn offline() -> Self {
        let (tx, _) = channel();
        Self { at: "".into(), tx, out: Arc::default() }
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
    pub fn follow(&self, path: String, key: u64, stop: Arc<AtomicBool>) {
        let _ = self.tx.send(In::Follow { path, key, stop });
    }

    /// Another frame after `secs` even if nothing comes (a toast that has to go).
    pub fn wake_in(&self, secs: u64) {
        self.wake_ms(secs * 1000);
    }

    pub fn wake_ms(&self, ms: u64) {
        let out = self.out.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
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

struct Wire {
    url: String,
    id: String,
    agent: ureq::Agent,
    tx: Sender<In>,
    out: Arc<Mutex<Out>>,
    sync: SyncClient,
    parser: SseParser,
    /// which opened stream counts: a late chunk of the one before is dropped
    stream: u64,
    start: Instant,
    retry: Option<Instant>,
    posts: Sender<ClientMessage>,
}

impl Wire {
    fn new(url: String, tx: Sender<In>, out: Arc<Mutex<Out>>) -> Self {
        let id = fresh_key();
        let agent: ureq::Agent =
            ureq::Agent::config_builder().http_status_as_error(false).timeout_connect(Some(Duration::from_secs(5))).build().into();
        // subs and unsubs keep their order, so one thread posts them
        let (posts, rx) = channel::<ClientMessage>();
        let (a, to, client) = (agent.clone(), format!("{url}/api/events"), id.clone());
        std::thread::spawn(move || {
            for m in rx {
                let _ = a
                    .post(&to)
                    .header("x-wisp-client", &client)
                    .config()
                    .timeout_global(Some(Duration::from_secs(20)))
                    .build()
                    .send_json(&m);
            }
        });
        let sync = SyncClient::new(Options::new("local", id.clone(), env!("CARGO_PKG_VERSION")));
        Self { url, id, agent, tx, out, sync, parser: SseParser::new(), stream: 0, start: Instant::now(), retry: None, posts }
    }

    fn now(&self) -> i64 {
        i64::try_from(self.start.elapsed().as_millis()).unwrap_or(i64::MAX)
    }

    fn step(&mut self, input: Input) {
        let now = self.now();
        let outs = self.sync.handle(input, now);
        self.carry(outs);
    }

    fn run(mut self, rx: &Receiver<In>, topics: Vec<String>, passive: bool) {
        for topic in topics {
            self.step(Input::Subscribe { topic, passive });
        }
        self.step(Input::Open);
        loop {
            let got = match self.retry {
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match got {
                Ok(In::Watch(topic, true)) => self.step(Input::Subscribe { topic, passive: false }),
                Ok(In::Watch(topic, false)) => self.step(Input::Unsubscribe { topic, passive: false }),
                Ok(In::Cmd(cmd, args, of, why)) => self.cmd(cmd, args, of, why),
                Ok(In::Upload { to, name, mime, from, why }) => self.upload(to, name, mime, from, why),
                Ok(In::Fetch { path, key }) => self.fetch(&path, move |r| News::Bytes(key, r)),
                Ok(In::Take { path, then }) => self.fetch(&path, move |r| News::Taken(then, r)),
                Ok(In::Follow { path, key, stop }) => self.follow(&path, key, stop),
                Ok(In::Chunk(n, bytes)) if n == self.stream => {
                    for e in self.parser.push(&bytes) {
                        if let Some((id, messages)) = decode_frame(&e) {
                            self.step(Input::Frame { id, messages });
                        }
                    }
                }
                Ok(In::Ended(n)) if n == self.stream => self.step(Input::Lost),
                Ok(In::Close) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {
                    self.retry = None;
                    self.step(Input::Open);
                }
            }
        }
    }

    fn carry(&mut self, outs: Vec<Output>) {
        for o in outs {
            match o {
                Output::Request { params } => self.open(&params),
                Output::Send(m) => {
                    let _ = self.posts.send(m);
                }
                Output::Snapshot { topic, rows, .. } => put(&self.out, News::Snapshot(topic, rows)),
                Output::EntityOps { ops, .. } => put(&self.out, News::Ops(ops)),
                Output::Notice(n) if n.kind == "live" => put(&self.out, News::Live(n.data)),
                Output::Notice(n) if n.kind == "plugins.changed" => put(&self.out, News::Plugins),
                Output::Notice(n) if n.kind == "toast" => put(&self.out, News::Told(n.data)),
                Output::State { state, .. } => put(&self.out, News::State(state)),
                Output::Retry { at } => {
                    self.retry = Some(self.start + Duration::from_millis(u64::try_from(at).unwrap_or(0)));
                }
                _ => {}
            }
        }
    }

    fn open(&mut self, params: &BTreeMap<String, String>) {
        self.stream += 1;
        self.parser = SseParser::new();
        let (n, tx, agent, url) = (self.stream, self.tx.clone(), self.agent.clone(), format!("{}/api/events", self.url));
        let params = params.clone();
        std::thread::spawn(move || {
            let mut req = agent.get(&url).header("accept", "text/event-stream");
            for (k, v) in &params {
                req = req.query(k, v);
            }
            if let Ok(res) = req.call()
                && res.status().is_success()
            {
                let mut body = res.into_body().into_reader();
                let mut buf = vec![0_u8; 64 * 1024];
                while let Ok(len) = body.read(&mut buf) {
                    if len == 0 || tx.send(In::Chunk(n, buf[..len].to_vec())).is_err() {
                        break;
                    }
                }
            }
            let _ = tx.send(In::Ended(n));
        });
    }

    fn fetch(&self, path: &str, news: impl FnOnce(Result<Vec<u8>, String>) -> News + Send + 'static) {
        let (agent, out) = (self.agent.clone(), self.out.clone());
        let url = if path.starts_with("http") { path.to_owned() } else { format!("{}{path}", self.url) };
        std::thread::spawn(move || {
            let got = agent.get(&url).config().timeout_global(Some(Duration::from_secs(60))).build().call();
            let got = match got {
                Ok(res) if res.status().is_success() => {
                    res.into_body().with_config().limit(64 << 20).read_to_vec().map_err(|_| "That file is too big to show here.".to_owned())
                }
                _ => Err("That file isn't there any more.".to_owned()),
            };
            put(&out, news(got));
        });
    }

    fn follow(&self, path: &str, key: u64, stop: Arc<AtomicBool>) {
        let (agent, out, url) = (self.agent.clone(), self.out.clone(), format!("{}{path}", self.url));
        std::thread::spawn(move || {
            let mut wait = Duration::from_millis(250);
            while !stop.load(Ordering::Relaxed) {
                if let Ok(res) = agent.get(&url).header("accept", "text/event-stream").call()
                    && res.status().is_success()
                {
                    wait = Duration::from_millis(250);
                    if program(res.into_body().into_reader(), key, &stop, &out) {
                        return;
                    }
                }
                std::thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_secs(5));
            }
        });
    }

    fn upload(&self, to: &str, name: String, mime: String, from: Bytes, why: For) {
        let (agent, out, url) = (self.agent.clone(), self.out.clone(), format!("{}{to}", self.url));
        std::thread::spawn(move || {
            let bytes = match from {
                Bytes::Here(b) => Ok(b),
                Bytes::File(p) => std::fs::read(&p).map_err(|_| format!("{name} couldn't be read.")),
            };
            let answer = bytes.and_then(|b| {
                let r = agent
                    .post(&url)
                    .query("name", &name)
                    .query("type", &mime)
                    .header("content-type", "application/octet-stream")
                    .config()
                    .timeout_global(Some(Duration::from_secs(300)))
                    .build()
                    .send(&b[..]);
                match r {
                    Err(_) => Err("wisp isn't answering.".to_owned()),
                    Ok(mut res) => {
                        let ok = res.status().is_success();
                        match res.body_mut().read_json::<Value>() {
                            Ok(v) if ok => Ok(v),
                            Ok(v) => Err(["/error/message", "/message", "/error"]
                                .iter()
                                .find_map(|k| v.pointer(k).and_then(Value::as_str))
                                .unwrap_or("That file couldn't be attached.")
                                .to_owned()),
                            Err(_) => Err("That file couldn't be attached.".to_owned()),
                        }
                    }
                }
            });
            put(&out, News::Answer(why, answer));
        });
    }

    fn cmd(&self, cmd: String, args: Value, of: String, why: For) {
        let (agent, out, url, client) = (self.agent.clone(), self.out.clone(), format!("{}/api/cmd", self.url), self.id.clone());
        std::thread::spawn(move || {
            let mut r = agent.post(&url);
            if !of.is_empty() {
                r = r.header("x-wisp-plugin", of);
            }
            let r = r
                .header("idempotency-key", fresh_key())
                .header("x-wisp-client", client)
                .config()
                .timeout_global(Some(Duration::from_secs(60)))
                .build()
                .send_json(json!({ "cmd": cmd, "args": args }));
            let answer = match r {
                Err(_) => Err("wisp isn't answering.".to_owned()),
                Ok(mut res) => match res.body_mut().read_json::<Value>() {
                    Ok(v) if v.get("ok") == Some(&Value::Bool(true)) => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
                    Ok(v) if v.pointer("/error/reason").and_then(Value::as_str) == Some(crate::launch::HOLD) => {
                        Err(crate::launch::HOLD.to_owned())
                    }
                    Ok(v) => Err(v.pointer("/error/message").and_then(Value::as_str).unwrap_or("That didn't work.").to_owned()),
                    Err(_) => Err("wisp's answer couldn't be read.".to_owned()),
                },
            };
            put(&out, News::Answer(why, answer));
        });
    }
}

/// Reads a program's stream to the window. True: it has ended, or nobody looks at it any more.
fn program(mut from: impl Read, key: u64, stop: &AtomicBool, out: &Mutex<Out>) -> bool {
    let mut parser = SseParser::new();
    let mut buf = vec![0_u8; 64 * 1024];
    while let Ok(len) = from.read(&mut buf) {
        if stop.load(Ordering::Relaxed) {
            return true;
        }
        if len == 0 {
            return false;
        }
        for e in parser.push(&buf[..len]) {
            match e.event.as_str() {
                "hello" => put(out, News::Term(key, Said::Hello)),
                "data" => {
                    if let Ok(t) = serde_json::from_str::<String>(&e.data) {
                        put(out, News::Term(key, Said::Data(t)));
                    }
                }
                "exit" | "gone" => {
                    put(out, News::Term(key, Said::Ended));
                    return true;
                }
                _ => {}
            }
        }
    }
    false
}
