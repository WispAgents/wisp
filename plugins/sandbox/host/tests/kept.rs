//! ADR-0203 on this computer: with `sandbox.keepTasks` on, deleting a task's sandbox keeps its task here first (its
//! parts read raw from the sandbox, the task unpacked under its own id), and one that can't be kept stays; off, the
//! drop is as it was. A follow-up on a kept task reopens it (the `sandbox_reopen` veto, its launch as the `then`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::{BoxFuture, Call, Caller, Command, Kernel, Manifest, Plugin, Result, Setup, WireError};
use wisp_machines_api::{ChannelRequest, ChannelResponse, MachinesService, MirrorRow, PeerRow, RemoteAgent};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::model::Session;
use wisp_sandbox::SandboxPlugin;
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
cmd!(List, "machines.list");
cmd!(Route, "machines.route");
cmd!(Remove, "grid-client.sandboxRemove");
cmd!(Get, "runtime.get");
cmd!(Unpack, "runtime.unpack");
cmd!(FollowUp, "runtime.followUp");

#[derive(Default)]
struct Seen {
    removed: Vec<String>,
    unpacked: Vec<Value>,
    fetched: Vec<String>,
}

fn machine(id: &str, task: &str) -> Value {
    json!({ "id": id, "peer": null, "name": format!("Sandbox {id}"), "transport": "grid", "address": "grid.test", "port": 443,
        "command": "", "autoConnect": true, "addedAt": 0, "kind": "grid", "target": "grid.test", "defaultCommand": "", "state": "online",
        "steps": [], "error": "", "hint": null, "stale": false, "attempt": 0, "since": null, "remote": null, "outdated": null, "log": [],
        "projects": 0, "working": 0, "sandbox": format!("sb-{id}"), "owner": { "task": format!("{id}:{task}") }, "cwd": "/home/u/code/app" })
}

/// A sandbox's parts as `sandbox.keep` there left them, read through `machines.peers@1`.
struct Peers(Arc<Mutex<Seen>>);
impl MachinesService for Peers {
    fn json(&self, _: &Call, _: &str, _: &str, _: &str, _: Option<Value>, _: Option<u64>) -> BoxFuture<'static, Result<Value>> {
        Box::pin(async { Err(WireError::invalid("not here")) })
    }
    fn stream(&self, _: &Call, id: &str, req: ChannelRequest) -> BoxFuture<'static, Result<ChannelResponse>> {
        self.0.lock().unwrap().fetched.push(format!("{id} {} {}", req.method, req.path));
        let body: Vec<u8> = match req.path.rsplit('/').next().unwrap_or_default() {
            "task" => serde_json::to_vec(&json!({
                "session": Session { id: SessionId::from("t1"), title: "fix the add bug".into(), agent: "claude".into(), ..Session::default() },
                "turns": [], "events": [], "conversation": "bG9n"
            }))
            .unwrap(),
            "bundle" => b"bundle bytes".to_vec(),
            _ => Vec::new(),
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

/// wisp.machines with three task sandboxes: `m1` keeps its task, `m2` fails to, `m3`'s task was deleted there. Plus the grid's remove and
/// runtime here (`t1` kept once unpacked, `t2` a task of this computer's own).
struct World(Arc<Mutex<Seen>>);
impl Plugin for World {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.machines", "version": "1.0.0-alpha.1", "api": "^1",
            "provides": { "machines.peers": { "version": "1.0.0" } } }))
        .unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        s.provide::<wisp_machines_api::service::Peers>(Arc::new(Peers(self.0.clone())) as Arc<dyn MachinesService>);
        s.command::<List, _, _>(|_, _, _| async move { Ok(json!([machine("m1", "t1"), machine("m2", "t2"), machine("m3", "t3")])) });
        s.command::<Route, _, _>(|_, _, a: Value| async move {
            match (a["cmd"].as_str().unwrap_or_default(), a["id"].as_str().unwrap_or_default()) {
                ("sandbox.keep", "m1") => {
                    assert_eq!(a["args"]["task"], "t1", "{a}");
                    Ok(json!({ "key": "keep-1", "name": "app", "head": "abc123", "branch": "fix", "thin": true }))
                }
                ("runtime.get", "m3") => Err(WireError::not_found("no task t3")),
                ("runtime.get", _) => {
                    Ok(serde_json::to_value(Session { id: SessionId::from(a["args"]["id"].as_str().unwrap()), ..Session::default() })
                        .unwrap())
                }
                ("sandbox.keep", "m2") => Err(WireError::internal("git bundle: disk full")),
                (c, m) => panic!("{c} routed to {m}"),
            }
        });
        Ok(())
    }
}

/// The grid: the sandboxes it was asked to delete.
struct Grid(Arc<Mutex<Seen>>);
impl Plugin for Grid {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.grid-client", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let seen = self.0.clone();
        s.command::<Remove, _, _>(move |_, _, a: Value| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().removed.push(a["id"].as_str().unwrap_or_default().to_owned());
                Ok(json!({}))
            }
        });
        Ok(())
    }
}

struct Runtime(Arc<Mutex<Seen>>);
impl Plugin for Runtime {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.runtime", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let seen = self.0.clone();
        s.command::<Unpack, _, _>(move |_, _, a: Value| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().unpacked.push(a);
                Ok(json!({ "id": "t1", "resumes": false }))
            }
        });
        s.command::<Get, _, _>(|_, _, a: Value| async move {
            let id = a["id"].as_str().unwrap_or_default().to_owned();
            let mut t = Session { id: SessionId::from(id.as_str()), title: "fix the add bug".into(), ..Session::default() };
            if id == "t1" {
                t.ext.insert("wisp.sandbox".into(), json!({ "kept": { "at": 1, "name": "app" } }));
            }
            Ok(serde_json::to_value(t).unwrap())
        });
        // as runtime does: its follow-up asks `before:followUp` first
        s.command::<FollowUp, _, _>(|ctx, call, a: Value| async move {
            let args: wisp_runtime_api::commands::FollowUpArgs = serde_json::from_value(a).unwrap();
            ctx.run_hook::<wisp_runtime_api::hooks::BeforeFollowUp>(&call, args).await?;
            Ok(json!({ "turnId": "u1" }))
        });
        Ok(())
    }
}

async fn world(keep: bool) -> (Kernel, Arc<Mutex<Seen>>, PathBuf) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let home = std::env::temp_dir().join(format!("wisp-kept-{}", wisp_kernel::ids::uuid7()));
    std::fs::create_dir_all(&home).unwrap();
    let k = TestApp::new()
        .service(Arc::new(SystemClock) as Arc<dyn wisp_kernel::Clock>)
        .service(Store::open(Location::Memory, Arc::new(SystemClock)).unwrap())
        .service(wisp_kernel::services::Paths::new(home.clone()))
        .with(SandboxPlugin { inside: Some(false), home: None })
        .with(World(seen.clone()))
        .with(Grid(seen.clone()))
        .with(Runtime(seen.clone()))
        .start()
        .await;
    if keep {
        k.set_setting("sandbox.keepTasks", Some(json!(true))).unwrap();
    }
    (k, seen, home)
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_tasks_sandbox_keeps_its_task_here_first() {
    let (k, seen, home) = world(true).await;
    let out = k.call(Caller::user(), "sandbox.drop", json!({ "machine": "m1" })).await.unwrap();
    assert_eq!(out["dropped"], 1, "{out}");
    let s = seen.lock().unwrap();
    assert_eq!(s.removed, ["sb-m1"]);
    assert_eq!(s.fetched, ["m1 GET /sandbox/kept/keep-1/task", "m1 GET /sandbox/kept/keep-1/bundle", "m1 GET /sandbox/kept/keep-1/patch"]);
    assert_eq!(s.unpacked.len(), 1);
    let u = &s.unpacked[0];
    assert_eq!(u["pack"]["session"]["id"], "t1");
    assert!(u["pack"].get("conversation").is_none_or(Value::is_null), "this computer's harness never resumes it: {u}");
    assert_eq!(u["ext"]["wisp.sandbox"]["kept"]["name"], "app", "{u}");
    assert!(u.get("restore").is_none_or(|r| r == false), "{u}");
    let kept = find(&home, "t1");
    assert_eq!(std::fs::read(kept.join("bundle")).unwrap(), b"bundle bytes");
    let first: Value = serde_json::from_slice(&std::fs::read(kept.join("task")).unwrap()).unwrap();
    assert_eq!(first["conversation"], "bG9n", "the log is kept for the reopen");
    let meta: Value = serde_json::from_slice(&std::fs::read(kept.join("meta.json")).unwrap()).unwrap();
    assert_eq!((meta["kept"]["head"].as_str(), meta["kept"]["thin"].as_bool()), (Some("abc123"), Some(true)), "{meta}");
}

/// The kept task's folder, wherever `Paths` puts a plugin's own.
fn find(home: &std::path::Path, task: &str) -> PathBuf {
    let mut todo = vec![home.to_owned()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == task) && p.parent().is_some_and(|q| q.ends_with("kept")) {
                    return p;
                }
                todo.push(p);
            }
        }
    }
    panic!("no kept folder for {task} under {}", home.display())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_whose_task_cant_be_kept_stays() {
    let (k, seen, _) = world(true).await;
    let e = k.call(Caller::user(), "sandbox.drop", json!({ "machine": "m2" })).await.unwrap_err();
    assert!(e.message.contains("Couldn't keep this task") && e.message.contains("still there"), "{e:?}");
    assert!(seen.lock().unwrap().removed.is_empty(), "nothing deleted");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_whose_task_was_deleted_there_goes_with_nothing_to_keep() {
    let (k, seen, _) = world(true).await;
    k.call(Caller::user(), "sandbox.drop", json!({ "machine": "m3" })).await.unwrap();
    let s = seen.lock().unwrap();
    assert_eq!(s.removed, ["sb-m3"]);
    assert!(s.fetched.is_empty() && s.unpacked.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn with_the_switch_off_a_drop_keeps_nothing() {
    let (k, seen, _) = world(false).await;
    k.call(Caller::user(), "sandbox.drop", json!({ "machine": "m2" })).await.unwrap();
    let s = seen.lock().unwrap();
    assert_eq!(s.removed, ["sb-m2"]);
    assert!(s.fetched.is_empty() && s.unpacked.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_on_a_kept_task_reopens_it_and_no_other_does() {
    let (k, _, _) = world(true).await;
    let e = k.call(Caller::user(), "runtime.followUp", json!({ "id": "t1", "text": "and the tests" })).await.unwrap_err();
    assert_eq!(e.details.as_ref().and_then(|d| d.get("reason")), Some(&json!("sandbox_reopen")), "{e:?}");
    assert!(e.message.contains("reopens in a new sandbox"), "{e:?}");
    // another task's follow-up goes as it is
    k.call(Caller::user(), "runtime.followUp", json!({ "id": "t2", "text": "go on" })).await.unwrap();
}
