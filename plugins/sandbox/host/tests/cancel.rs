//! A `/sandbox` launch still under way is cancelled by `sandbox.dismiss` (the owner's 2026-12-07 report: right-click →
//! Cancel, and Cancel on its page): its run stops and the sandbox it made is deleted, whether the grid had made it
//! already (deleted at once) or was still making it (deleted the moment the grid answers).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::{Notify, Semaphore};
use wisp_kernel::{Caller, Command, Manifest, Plugin, Result, Setup};
use wisp_sandbox::SandboxPlugin;
use wisp_store::{Location, Store, SystemClock};
use wisp_testkit::{FakeClock, TestApp};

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
cmd!(Get, "machines.get");
cmd!(Update, "machines.update");
cmd!(New, "grid-client.sandbox");
cmd!(Remove, "grid-client.sandboxRemove");
cmd!(Info, "grid-client.sandboxInfo");

fn view() -> Value {
    // never up while the test runs: the launch waits in its `wake` step
    json!({ "id": "m1", "peer": null, "name": "Sandbox", "transport": "grid", "address": "grid.test", "port": 443, "command": "",
        "autoConnect": true, "addedAt": 0, "kind": "grid", "target": "grid.test", "defaultCommand": "", "state": "connecting", "steps": [],
        "error": "", "hint": null, "stale": false, "attempt": 0, "since": null, "remote": null, "outdated": null, "log": [],
        "projects": 0, "working": 0, "sandbox": "sb1" })
}

/// wisp.machines with the grid's box (`m1`); `polled`: the launch asked how it is (it's made, now waiting for it).
struct Machines {
    polled: Arc<AtomicBool>,
}
impl Plugin for Machines {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.machines", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        s.command::<List, _, _>(|_, _, _| async move { Ok(json!([])) });
        let polled = self.polled.clone();
        s.command::<Get, _, _>(move |_, _, _| {
            polled.store(true, Ordering::SeqCst);
            async move { Ok(view()) }
        });
        s.command::<Update, _, _>(|_, _, _| async move { Ok(view()) });
        Ok(())
    }
}

/// wisp.grid-client: signed in to Claude; makes `sb1` (machine `m1`) once `gate` lets it (when there is one), and
/// says whether it was asked to make one and which sandboxes it was asked to remove.
struct Grid {
    removed: Arc<Mutex<Vec<String>>>,
    asked: Arc<AtomicBool>,
    gate: Option<Arc<Notify>>,
    /// holds its answer about the sign-ins until let go (the launch is cancelled meanwhile)
    info_gate: Option<Arc<Semaphore>>,
}
impl Plugin for Grid {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.grid-client", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let info_gate = self.info_gate.clone();
        s.command::<Info, _, _>(move |_, _, _| {
            let g = info_gate.clone();
            async move {
                // shut until let go, then open for good
                if let Some(g) = g {
                    drop(g.acquire().await);
                }
                Ok(json!({ "logins": { "claude": true } }))
            }
        });
        let (gate, asked) = (self.gate.clone(), self.asked.clone());
        s.command::<New, _, _>(move |_, _, _| {
            let gate = gate.clone();
            asked.store(true, Ordering::SeqCst);
            async move {
                if let Some(g) = gate {
                    g.notified().await;
                }
                Ok(json!({ "id": "sb1", "name": "app", "url": "https://sb1.grid.test", "machine": "m1" }))
            }
        });
        let removed = self.removed.clone();
        s.command::<Remove, _, _>(move |_, _, a: Value| {
            removed.lock().unwrap().push(a["id"].as_str().unwrap_or_default().to_owned());
            async move { Ok(json!({ "ok": true })) }
        });
        Ok(())
    }
}

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..400 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("never: {what}");
}

/// A launch started, waiting where `gate` holds it; then cancelled. The sandboxes the grid was asked to remove.
async fn cancelled(gate: Option<Arc<Notify>>) -> Vec<String> {
    // a fake clock nobody moves: the wait for the box to come up never ends by itself
    let clock = FakeClock::at(1_000);
    let removed = Arc::new(Mutex::new(Vec::new()));
    let (polled, asked) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let k = TestApp::new()
        .clock(&clock)
        .service(Store::open(Location::Memory, Arc::new(SystemClock)).unwrap())
        .with(SandboxPlugin { inside: Some(false), home: None })
        .with(Machines { polled: polled.clone() })
        .with(Grid { removed: removed.clone(), asked: asked.clone(), gate: gate.clone(), info_gate: None })
        .start()
        .await;
    k.call(Caller::user(), "sandbox.start", json!({ "id": "l1", "prompt": "fix the add bug", "agent": "claude" })).await.unwrap();
    if gate.is_some() {
        until("the grid is asked for a box", || asked.load(Ordering::SeqCst)).await;
    } else {
        // made, now waiting for it to answer
        until("the launch waits for its box", || polled.load(Ordering::SeqCst)).await;
    }
    k.call(Caller::user(), "sandbox.dismiss", json!({ "id": "l1" })).await.expect("a running launch is cancelled, not refused");
    if let Some(g) = gate {
        assert!(removed.lock().unwrap().is_empty(), "nothing made yet, nothing to remove");
        g.notify_one();
    }
    let r = removed.clone();
    until("the made box is removed", move || !r.lock().unwrap().is_empty()).await;
    // and it stays cancelled: the run doesn't go on to start a task there
    tokio::time::sleep(Duration::from_millis(50)).await;
    removed.lock().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_launch_whose_box_is_made_deletes_that_box() {
    assert_eq!(cancelled(None).await, ["sb1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_launch_while_the_grid_makes_its_box_deletes_the_box_once_made() {
    assert_eq!(cancelled(Some(Arc::new(Notify::new()))).await, ["sb1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_launch_cancelled_before_the_grid_is_asked_makes_nothing() {
    let clock = FakeClock::at(1_000);
    let removed = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::new(AtomicBool::new(false));
    let info = Arc::new(Semaphore::new(0));
    let k = TestApp::new()
        .clock(&clock)
        .service(Store::open(Location::Memory, Arc::new(SystemClock)).unwrap())
        .with(SandboxPlugin { inside: Some(false), home: None })
        .with(Machines { polled: Arc::new(AtomicBool::new(false)) })
        .with(Grid { removed: removed.clone(), asked: asked.clone(), gate: None, info_gate: Some(info.clone()) })
        .start()
        .await;
    // cancelled while the run still asks for the sign-ins
    k.call(Caller::user(), "sandbox.start", json!({ "id": "l1", "prompt": "fix the add bug", "agent": "claude" })).await.unwrap();
    k.call(Caller::user(), "sandbox.dismiss", json!({ "id": "l1" })).await.unwrap();
    info.add_permits(1);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!asked.load(Ordering::SeqCst), "no box asked for once cancelled");
    assert!(removed.lock().unwrap().is_empty());
}
