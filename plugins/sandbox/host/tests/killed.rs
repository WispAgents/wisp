//! ADR-0257: while a task runs in a sandbox on one of the user's own destinations, a copy of it is kept here; when the
//! provider says the sandbox is gone, the task lands here from that copy, with why it ended and its log.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use wisp_kernel::{BoxFuture, Call, Clock, Command, Kernel, Manifest, Plugin, Result, Setup, WireError};
use wisp_machines_api::{ChannelRequest, ChannelResponse, MachinesService, MirrorRow, PeerRow, PeerView, RemoteAgent};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::model::{Session, SessionState, Turn};
use wisp_sandbox::SandboxPlugin;
use wisp_sandbox_api::provider::{
    BootstrapOut, CreateSpec, CreatedSandbox, DestConfig, DetectedConfig, LastWords, PROVIDER, ProviderMeta, ProviderStatus, RemoteSandbox,
    RemoteState, SandboxProvider, SetupIo,
};
use wisp_store::{Location, Store, SystemClock};
use wisp_testkit::TestApp;

macro_rules! cmd {
    ($name:ident, $id:literal) => {
        struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            type Args = Value;
            type Out = Value;
        }
    };
}
cmd!(Route, "machines.route");
cmd!(Forget, "machines.remove");
cmd!(Get, "runtime.get");
cmd!(Unpack, "runtime.unpack");

/// A hundred times faster than the wall.
struct Fast;
impl Clock for Fast {
    fn now_ms(&self) -> i64 {
        SystemClock.now_ms() * 100
    }
    fn sleep(&self, ms: u64) -> BoxFuture<'static, ()> {
        Box::pin(tokio::time::sleep(Duration::from_millis(ms.div_ceil(100))))
    }
}

/// One sandbox `m1` of task `t1` on destination `mine`, and what was asked about it.
#[derive(Default)]
struct World {
    killed: AtomicBool,
    unreachable: AtomicBool,
    /// killed, and its link hasn't noticed: a request to it never answers
    silent: AtomicBool,
    copied: Mutex<u32>,
    unpacked: Mutex<Vec<Value>>,
    removed: Mutex<Vec<String>>,
}

impl World {
    fn is_up(&self) -> bool {
        self.silent.load(Ordering::SeqCst) || !(self.killed.load(Ordering::SeqCst) || self.unreachable.load(Ordering::SeqCst))
    }
}

fn task(state: SessionState) -> Session {
    Session { id: SessionId::from("t1"), title: "fix the add bug".into(), agent: "claude".into(), state, ..Session::default() }
}

fn machine(up: bool) -> PeerView {
    let mut m: PeerView = serde_json::from_value(json!({ "id": "m1", "peer": null, "name": "Sandbox", "transport": "sandbox-http",
        "address": "box.test", "port": 443, "command": "", "autoConnect": true, "addedAt": 0, "kind": "sandbox-http", "target": "box.test",
        "defaultCommand": "", "state": if up { "online" } else { "error" }, "steps": [], "error": "", "hint": null, "stale": false,
        "attempt": 0, "since": null, "remote": null, "outdated": null, "log": [], "projects": 0, "working": 0,
        "sandbox": "sb1", "owner": { "task": "m1:t1" }, "destination": "mine" }))
    .unwrap();
    m.data.insert("remote".into(), json!("r1"));
    m
}

struct Peers;
impl MachinesService for Peers {
    fn json(&self, _: &Call, _: &str, _: &str, _: &str, _: Option<Value>, _: Option<u64>) -> BoxFuture<'static, Result<Value>> {
        Box::pin(async { Err(WireError::invalid("not here")) })
    }
    fn stream(&self, _: &Call, _: &str, req: ChannelRequest) -> BoxFuture<'static, Result<ChannelResponse>> {
        let body = if req.path.ends_with("/task") {
            let turn = Turn { prompt: "fix it".into(), text: Some("Looking at add()".into()), ..Turn::default() };
            serde_json::to_vec(&json!({ "session": task(SessionState::Running), "turns": [turn], "events": [] })).unwrap()
        } else {
            b"bytes".to_vec()
        };
        Box::pin(async move {
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            tx.send(body).await.unwrap();
            Ok(ChannelResponse { status: 200, headers: Vec::new(), body: rx, cancel: wisp_kernel::CancellationToken::new() })
        })
    }
    fn usable(&self, _: &Call, _: &str) -> Result<bool> {
        Ok(true)
    }
    fn online(&self, _: &Call, _: &str) -> Result<bool> {
        Ok(true)
    }
    fn agents_of(&self, _: &Call, _: &str) -> Result<Option<Vec<RemoteAgent>>> {
        Ok(None)
    }
    fn rows(&self, _: &Call, _: Option<&str>) -> Result<Vec<MirrorRow>> {
        Ok(Vec::new())
    }
    fn terminal_argv(&self, _: &Call, _: &str, _: &str) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn peers(&self, _: &Call) -> Result<Vec<PeerRow>> {
        Ok(Vec::new())
    }
}

struct Machines(Arc<World>);
impl Plugin for Machines {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.machines", "version": "1.0.0-alpha.1", "api": "^1",
            "provides": { "machines.peers": { "version": "1.0.0" } } }))
        .unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        s.provide::<wisp_machines_api::service::Peers>(Arc::new(Peers) as Arc<dyn MachinesService>);
        let w = self.0.clone();
        s.command::<wisp_machines_api::commands::List, _, _>(move |_, _, _| {
            let w = w.clone();
            async move { Ok(if w.removed.lock().unwrap().is_empty() { vec![machine(w.is_up())] } else { Vec::new() }) }
        });
        let w = self.0.clone();
        s.command::<Route, _, _>(move |_, _, a: Value| {
            let w = w.clone();
            async move {
                if w.silent.load(Ordering::SeqCst) {
                    return std::future::pending().await;
                }
                match a["cmd"].as_str().unwrap_or_default() {
                    "runtime.get" => Ok(serde_json::to_value(task(SessionState::Running)).unwrap()),
                    "sandbox.keep" => {
                        *w.copied.lock().unwrap() += 1;
                        Ok(json!({ "key": "keep-1", "name": "app", "head": "abc123" }))
                    }
                    c => panic!("{c}"),
                }
            }
        });
        let w = self.0.clone();
        s.command::<Forget, _, _>(move |_, _, a: Value| {
            w.removed.lock().unwrap().push(a["id"].as_str().unwrap_or_default().to_owned());
            async move { Ok(json!({})) }
        });
        Ok(())
    }
}

struct Runtime(Arc<World>);
impl Plugin for Runtime {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.runtime", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let w = self.0.clone();
        s.command::<Unpack, _, _>(move |_, _, a: Value| {
            w.unpacked.lock().unwrap().push(a);
            async move { Ok(json!({ "id": "t1", "resumes": false })) }
        });
        let w = self.0.clone();
        s.command::<Get, _, _>(move |_, _, _| {
            let landed = w.unpacked.lock().unwrap().last().cloned();
            async move {
                let Some(a) = landed else { return Err(WireError::not_found("no task t1")) };
                let mut t = task(SessionState::Error);
                t.ext.insert("wisp.sandbox".into(), a["ext"]["wisp.sandbox"].clone());
                Ok(serde_json::to_value(t).unwrap())
            }
        });
        Ok(())
    }
}

struct Mine(Arc<World>);
impl SandboxProvider for Mine {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta { id: "mine".into(), label: "Mine".into(), ..ProviderMeta::default() }
    }
    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        Box::pin(async { Ok(None) })
    }
    fn status<'a>(&'a self, _: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async { Err(WireError::internal("not asked")) })
    }
    fn bootstrap<'a>(&'a self, _: &'a DestConfig, _: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async { Err(WireError::internal("not asked")) })
    }
    fn teardown<'a>(&'a self, _: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    fn create<'a>(&'a self, _: &'a DestConfig, _: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async { Err(WireError::internal("not asked")) })
    }
    fn list<'a>(&'a self, _: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn remove<'a>(&'a self, _: &'a DestConfig, _: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    fn probe<'a>(&'a self, _: &'a DestConfig, _: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        let gone = self.0.killed.load(Ordering::SeqCst);
        Box::pin(async move { Ok(if gone { RemoteState::Gone } else { RemoteState::Running }) })
    }
    fn last_words<'a>(&'a self, _: &'a DestConfig, _: &'a str) -> BoxFuture<'a, LastWords> {
        Box::pin(async { LastWords { why: "it ran out of memory".into(), log: "wisp is floating\n".into() } })
    }
}

struct MinePlugin(Arc<World>);
impl Plugin for MinePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "user.mine", "version": "1.0.0", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        s.contribute(&PROVIDER, Arc::new(Mine(self.0.clone())) as Arc<dyn SandboxProvider>);
        Ok(())
    }
}

async fn world() -> (Kernel, Arc<World>, PathBuf) {
    let w = Arc::new(World::default());
    let home = std::env::temp_dir().join(format!("wisp-killed-{}", wisp_kernel::ids::uuid7()));
    std::fs::create_dir_all(&home).unwrap();
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    let k = TestApp::new()
        .service(Arc::new(Fast) as Arc<dyn Clock>)
        .service(store.clone())
        .service(wisp_kernel::services::Paths::new(home.clone()))
        .with(SandboxPlugin { inside: Some(false), home: None })
        .with(Machines(w.clone()))
        .with(Runtime(w.clone()))
        .with(MinePlugin(w.clone()))
        .start()
        .await;
    k.set_setting("sandbox.byoc", Some(json!(true))).unwrap();
    let row = json!({ "name": "mine", "provider": "mine", "config": {}, "at": 0 }).as_object().unwrap().clone();
    store.write(move |s| s.upsert("sandbox.destination", row).map(|_| ())).await.unwrap();
    (k, w, home)
}

async fn until(what: &str, ok: impl Fn() -> bool) {
    for _ in 0..500 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what}");
}

fn kept(home: &std::path::Path, name: &str) -> Option<PathBuf> {
    let mut todo = vec![home.to_owned()];
    while let Some(d) = todo.pop() {
        for p in std::fs::read_dir(&d).ok()?.flatten().map(|e| e.path()) {
            if p.is_dir() {
                todo.push(p);
            } else if p.ends_with(PathBuf::from("kept/t1").join(name)) {
                return Some(p);
            }
        }
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_sandbox_leaves_its_task_here_with_why_and_its_log() {
    let (_k, w, home) = world().await;
    until("a running task is copied, then again", || *w.copied.lock().unwrap() >= 2).await;
    assert!(w.unpacked.lock().unwrap().is_empty(), "a copy is no second task in the list");
    w.killed.store(true, Ordering::SeqCst);
    until("its machine goes", || !w.removed.lock().unwrap().is_empty()).await;
    let landed = w.unpacked.lock().unwrap().clone();
    assert_eq!(landed.len(), 1);
    let (pack, turn) = (&landed[0]["pack"], &landed[0]["pack"]["turns"][0]);
    assert_eq!((pack["session"]["id"].as_str(), pack["session"]["state"].as_str()), (Some("t1"), Some("error")));
    assert_eq!((turn["status"].as_str(), turn["isError"].as_bool()), (Some("error"), Some(true)), "{turn}");
    let log = kept(&home, "sandbox.log").expect("its log is kept");
    let said = turn["text"].as_str().unwrap();
    assert!(said.contains("it ran out of memory") && said.contains(&log.display().to_string()), "{said}");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "wisp is floating\n");
    assert_eq!(landed[0]["ext"]["wisp.sandbox"]["kept"]["destination"], "mine", "a reply reopens it there");
    assert!(kept(&home, "bundle").is_some() && kept(&home, "patch").is_some(), "its work stays for the reopen");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_that_only_stopped_answering_is_left_alone() {
    let (_k, w, home) = world().await;
    until("a copy", || kept(&home, "meta.json").is_some()).await;
    w.unreachable.store(true, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(w.unpacked.lock().unwrap().is_empty() && w.removed.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_killed_during_a_copy_leaves_the_copy_before() {
    let (_k, w, home) = world().await;
    until("a copy", || kept(&home, "meta.json").is_some()).await;
    w.silent.store(true, Ordering::SeqCst);
    w.killed.store(true, Ordering::SeqCst);
    until("its task lands", || !w.unpacked.lock().unwrap().is_empty()).await;
}
