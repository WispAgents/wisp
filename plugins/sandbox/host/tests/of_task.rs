//! design/worktrees-on-done.md: Mark done asks about the task's own sandbox (and its goal's judges'), each with whether
//! deleting it loses work: changes since it came in that aren't committed and pushed, or a box that couldn't be asked.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use serde_json::{Value, json};
use wisp_kernel::{Caller, Command, Manifest, Plugin, Result, Setup, WireError};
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

fn machine(id: &str, owner: &Value, cwd: &str) -> Value {
    // a whole `machines.list` row (PeerView), with the sandbox's data flattened into it
    let mut v = json!({ "id": id, "peer": null, "name": format!("Sandbox {id}"), "transport": "grid", "address": "grid.test", "port": 443,
        "command": "", "autoConnect": true, "addedAt": 0, "kind": "grid", "target": "grid.test", "defaultCommand": "", "state": "online",
        "steps": [], "error": "", "hint": null, "stale": false, "attempt": 0, "since": null, "remote": null, "outdated": null, "log": [],
        "projects": 0, "working": 0, "sandbox": format!("sb-{id}"), "owner": owner });
    if !cwd.is_empty() {
        v["cwd"] = json!(cwd);
    }
    v
}

/// wisp.machines with a task's sandboxes: `m1` with a commit never pushed, `m2` pushed, `m3` its judges', `m4` one made
/// before launches noted its folder (its task there says it), `m5` that doesn't answer; `m6` another task's, `m7` a
/// delegate's of the same task (not asked about).
struct Machines;
impl Plugin for Machines {
    fn manifest(&self) -> Manifest {
        Manifest::from_value(json!({ "wispPlugin": 1, "id": "wisp.machines", "version": "1.0.0-alpha.1", "api": "^1" })).unwrap()
    }
    fn setup(&self, s: &mut Setup) -> Result<()> {
        s.command::<List, _, _>(|_, _, _| async move {
            let task = json!({ "task": "peer1:t1" });
            Ok(json!([
                machine("m1", &task, "/home/u/code/app"),
                machine("m2", &task, "/home/u/code/app"),
                machine("m3", &json!({ "judges": "t1" }), ""),
                machine("m4", &task, ""),
                machine("m5", &task, "/home/u/code/app"),
                machine("m6", &json!({ "task": "peer1:t2" }), "/home/u/code/app"),
                machine("m7", &json!({ "lead": "t1", "member": "far" }), "/home/u/code/app"),
            ]))
        });
        s.command::<Route, _, _>(|_, _, a: Value| async move {
            let id = a["id"].as_str().unwrap_or_default().to_owned();
            match (a["cmd"].as_str().unwrap_or_default(), id.as_str()) {
                ("runtime.get", "m4") => {
                    assert_eq!(a["args"]["id"], "t1", "{a}");
                    let task = Session { id: SessionId::from("t1"), cwd: "/home/u/code/old".into(), ..Session::default() };
                    Ok(serde_json::to_value(task).unwrap())
                }
                ("sandbox.patch", "m1") => Ok(json!({ "patch": "diff --git a/x b/x\n" })),
                ("sandbox.patch", "m2") => Ok(json!({ "patch": "diff --git a/x b/x\n", "pushed": true })),
                ("sandbox.patch", "m4") => {
                    assert_eq!(a["args"]["cwd"], "/home/u/code/old", "{a}");
                    Ok(json!({ "patch": "", "uncommitted": 1 }))
                }
                ("sandbox.patch", "m6") => Ok(json!({ "patch": "" })),
                ("sandbox.patch", "m5") => Err(WireError::unavailable("the sandbox isn't reachable")),
                (cmd, m) => panic!("{cmd} routed to {m}: Done asks only the task's own"),
            }
        });
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn done_asks_about_a_tasks_own_sandbox_and_what_deleting_it_loses() {
    let k = TestApp::new()
        .service(Store::open(Location::Memory, Arc::new(SystemClock)).unwrap())
        .with(SandboxPlugin { inside: Some(false), home: None })
        .with(Machines)
        .start()
        .await;
    let out = k.call(Caller::user(), "sandbox.ofTask", json!({ "task": "peer1:t1" })).await.unwrap();
    let rows = out["sandboxes"].as_array().unwrap();
    let row = |m: &str| rows.iter().find(|r| r["machine"] == m).cloned().unwrap_or(Value::Null);
    let ids: Vec<&str> = rows.iter().map(|r| r["machine"].as_str().unwrap()).collect();
    assert_eq!(ids, ["m1", "m2", "m3", "m4", "m5"], "{out}");
    assert_eq!(row("m1")["holds"], true, "a commit never pushed: {out}");
    assert_eq!(row("m1")["name"], "Sandbox m1");
    assert_eq!(row("m1")["owner"], "task");
    assert_eq!(row("m2")["holds"], false, "pushed and nothing uncommitted: {out}");
    assert_eq!(row("m3")["holds"], false, "judges only read");
    assert_eq!(row("m3")["owner"], "judges");
    assert_eq!(row("m4")["holds"], false, "nothing changed since it came in: {out}");
    assert_eq!(row("m4")["uncommitted"], 1);
    assert!(row("m5")["holds"].is_null(), "couldn't ask: Done counts it as holding work: {out}");
    // by its bare id too, and a task with none has none
    let bare = k.call(Caller::user(), "sandbox.ofTask", json!({ "task": "t2" })).await.unwrap();
    assert_eq!(bare["sandboxes"].as_array().unwrap().len(), 1, "{bare}");
    let none = k.call(Caller::user(), "sandbox.ofTask", json!({ "task": "peer1:t9" })).await.unwrap();
    assert_eq!(none["sandboxes"], json!([]));
}
