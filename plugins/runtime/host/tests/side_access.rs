//! A side discussion has its main task's access on every harness (audit user-side-full-access): the main task's mode,
//! never below Edits (it used to fall back to Plan on a harness that can't ask before a write), its commands run without
//! a card, Allow & retry works on it, and its first run gets the main task's MCP servers. Its write to a file the main
//! task changed isn't made: it becomes a proposal on the main task, applied or discarded there (audit
//! user-side-edits-for-approval).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use common::{Fake, Recording, rig_on, run_of, until};
use serde_json::{Value, json};
use wisp_runtime::Recorder;
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands::{ApprovalArgs, FollowUpArgs, StartArgs};
use wisp_runtime_api::model::{Mode, Session, TurnStatus};
use wisp_runtime_api::points::{McpQuery, RunPart};

/// Stands in for wisp.connectors: a run gets the connectors its task names and its overlay's, and the mode each run
/// asked them for is kept.
#[derive(Default)]
struct Conn(Mutex<Vec<(String, Mode)>>);

impl RunPart for Conn {
    fn id(&self) -> &'static str {
        "test.conn"
    }
    fn mcp_servers(&self, s: &Session, q: &McpQuery) -> BTreeMap<String, Value> {
        self.0.lock().unwrap().push((s.id.0.clone(), q.mode));
        let own = s.ext.get("wisp.runtime");
        let named = own.and_then(|o| o.pointer("/spec/connectors")).and_then(Value::as_array).cloned().unwrap_or_default();
        let overlay = own.and_then(|o| o.get("connectors")).and_then(Value::as_object).cloned().unwrap_or_default();
        named
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .chain(overlay.keys().cloned())
            .map(|n| (n, json!({ "command": "x" })))
            .collect()
    }
}

fn folder(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("wisp-side-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    wisp_proc::canonical_blocking(&d).unwrap().display().to_string()
}

async fn done(r: &common::Rig, id: &str, n: usize) {
    until("its turns", || async {
        let t = r.rt.turns(id, None, None).await.unwrap();
        t.len() == n && t.iter().all(|t| t.status != TurnStatus::Running)
    })
    .await;
}

/// A side discussion of `main`, as `runtime.create` makes one the user starts (`mark_side`, `side_of_main`).
fn side(main: &SessionId, prompt: &str, slot: &Value) -> StartArgs {
    let mut own = json!({ "sideOf": { "id": main.as_str(), "title": "The main task" } });
    for (k, v) in slot.as_object().cloned().unwrap_or_default() {
        own[k] = v;
    }
    let mut a = StartArgs { prompt: prompt.into(), parent_id: Some(main.clone()), mode: Some(Mode::Plan), ..StartArgs::default() };
    a.ext.insert("wisp.runtime".into(), own);
    a
}

#[tokio::test(flavor = "multi_thread")]
async fn a_side_of_a_full_auto_task_runs_in_full_auto_on_a_harness_without_a_gate_and_gets_its_mcp_servers() {
    let conn = Arc::new(Conn::default());
    let (h, runs) = Recording::of(Fake::harness());
    let r = rig_on(Recorder { parts: vec![conn.clone()], ..Recorder::default() }, vec![h]).await;
    let setup = json!({ "spec": { "connectors": ["linear"] }, "connectors": { "docs": { "command": "d" } }, "subagents": [{ "name": "rev", "agent": "fake" }] });
    let mut a = StartArgs { prompt: "main work".into(), cwd: Some(folder("auto")), mode: Some(Mode::Auto), ..StartArgs::default() };
    a.ext.insert("wisp.runtime".into(), setup.clone());
    let main = r.rt.create(a).await.unwrap().id;
    done(&r, main.as_str(), 1).await;
    let s = r.rt.create(side(&main, "side talk", &setup)).await.unwrap().id;
    let run = run_of(&runs, "side talk").await;
    assert_eq!(run.mode, Mode::Auto, "the main task's Full auto, not Plan");
    assert!(run.side && run.plan_commands, "it runs commands");
    let parent = run_of(&runs, "main work").await;
    assert_eq!(run.mcp_servers.keys().collect::<Vec<_>>(), parent.mcp_servers.keys().collect::<Vec<_>>());
    let asked = conn.0.lock().unwrap().iter().find(|(id, _)| *id == s.0).map(|(_, m)| *m);
    assert_eq!(asked, Some(Mode::Auto), "McpQuery.mode is the mode it runs in");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_side_of_a_plan_task_runs_in_edits_never_plan() {
    let (h, runs) = Recording::of(Fake::harness());
    let r = rig_on(Recorder::default(), vec![h]).await;
    let a = StartArgs { prompt: "plan it".into(), cwd: Some(folder("plan")), mode: Some(Mode::Plan), ..StartArgs::default() };
    let main = r.rt.create(a).await.unwrap().id;
    done(&r, main.as_str(), 1).await;
    r.rt.create(side(&main, "side of plan", &json!({}))).await.unwrap();
    assert_eq!(run_of(&runs, "side of plan").await.mode, Mode::Edits);
}

/// ADR-0302: a mode the user picked for a side is its own, and asks as that mode does.
#[tokio::test(flavor = "multi_thread")]
async fn a_side_keeps_the_mode_picked_for_it() {
    let (h, runs) = Recording::of(Fake::harness());
    let r = rig_on(Recorder::default(), vec![h]).await;
    let a = StartArgs { prompt: "main work".into(), cwd: Some(folder("own-mode")), mode: Some(Mode::Auto), ..StartArgs::default() };
    let main = r.rt.create(a).await.unwrap().id;
    done(&r, main.as_str(), 1).await;
    let own = json!({ "sideOf": { "id": main.as_str(), "title": "The main task", "ownMode": true } });
    let s = r.rt.create(side(&main, "picked plan", &own)).await.unwrap().id;
    assert_eq!(run_of(&runs, "picked plan").await.mode, Mode::Plan);
    done(&r, s.as_str(), 1).await;
    // picked later, on one that ran as its main task did
    let s = r.rt.create(side(&main, "as the main", &json!({}))).await.unwrap().id;
    assert_eq!(run_of(&runs, "as the main").await.mode, Mode::Auto);
    done(&r, s.as_str(), 1).await;
    r.rt.set_mode(s.as_str(), Mode::Edits).await.unwrap();
    r.rt.follow_up(FollowUpArgs { id: s.clone(), text: "now edits".into(), ..FollowUpArgs::default() }).await.unwrap();
    assert_eq!(run_of(&runs, "now edits").await.mode, Mode::Edits);
}

/// ADR-0302: the main task is on another computer: the side works in its own folder and hears how the task stood.
#[tokio::test(flavor = "multi_thread")]
async fn a_side_of_a_task_on_another_computer_is_told_how_it_stood() {
    let (h, runs) = Recording::of(Fake::harness());
    let r = rig_on(Recorder::default(), vec![h]).await;
    let away = json!({ "sideOf": { "id": "gone", "title": "Fix login", "on": "studio" }, "sideStands": "It began with: fix it" });
    let dir = folder("away");
    let a = StartArgs { cwd: Some(dir.clone()), ..side(&"gone".into(), "does it build?", &away) };
    r.rt.create(a).await.unwrap();
    let run = run_of(&runs, "does it build?").await;
    assert!(run.prompt.contains("“Fix login”, on studio") && run.prompt.contains("It began with: fix it"), "{}", run.prompt);
    assert!(!run.prompt.contains("was deleted") && run.cwd == dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sides_command_runs_without_a_card_and_allow_and_retry_works_on_it() {
    let r = rig_on(Recorder::default(), vec![Fake::harness()]).await;
    // in Edits (a Full auto run's refusals are its harness's own: nothing to allow)
    let a = StartArgs { prompt: "main work".into(), cwd: Some(folder("cmd")), mode: Some(Mode::Edits), ..StartArgs::default() };
    let main = r.rt.create(a).await.unwrap().id;
    done(&r, main.as_str(), 1).await;
    let s = r.rt.create(side(&main, "blocked side", &json!({}))).await.unwrap().id;
    done(&r, s.as_str(), 1).await;
    let bash = ApprovalArgs { id: s.clone(), tool: "Bash".into(), input: json!({ "command": "npm test" }), tool_use_id: None };
    let out = r.rt.approval(bash).await.unwrap();
    assert_eq!(out["behavior"], "allow", "{out}");
    assert!(r.rt.get(s.as_str()).await.unwrap().ext["wisp.runtime"].get("ask").is_none(), "no card");
    // what its permissions blocked, allowed and retried there (was: "A side discussion can't allow this")
    let out = r.rt.approve_blocked(&s, None, true, "user:full").await.unwrap();
    assert!(out["turnId"].is_string() || out["queued"].is_string(), "{out}");
}

/// ADR-0239: a side's write to a file the main task changed is its to make: allowed, no card, nothing proposed.
#[tokio::test(flavor = "multi_thread")]
async fn a_side_writes_a_file_the_main_task_changed() {
    let (fake, runs) = Recording::of(Fake::harness());
    let r = rig_on(Recorder::default(), vec![fake]).await;
    let dir = folder("side-writes");
    std::fs::write(format!("{dir}/a.ts"), "main's\n").unwrap();
    let main = r.rt.create(StartArgs { prompt: "main work".into(), cwd: Some(dir.clone()), ..StartArgs::default() }).await.unwrap().id;
    done(&r, main.as_str(), 1).await;
    let s = r.rt.create(side(&main, "side talk", &json!({}))).await.unwrap().id;
    done(&r, s.as_str(), 1).await;
    assert!(!run_of(&runs, "side talk").await.gate, "its harness is not told to hold its writes");
    let input = json!({ "file_path": format!("{dir}/a.ts"), "content": "side's\n" });
    let out = r.rt.approval(ApprovalArgs { id: s.clone(), tool: "Write".into(), input: input.clone(), tool_use_id: None }).await.unwrap();
    assert_eq!(out, json!({ "behavior": "allow", "updatedInput": input }));
    assert!(r.rt.get(main.as_str()).await.unwrap().ext.get("wisp.runtime").is_none_or(|o| o.get("proposals").is_none()));
    assert!(r.rt.get(s.as_str()).await.unwrap().ext["wisp.runtime"].get("ask").is_none(), "no card");
    std::fs::remove_dir_all(&dir).ok();
}

/// A proposal an older wisp left on the main task can still be answered: applied while the file reads as it did (and the
/// main task's agent told once), a Conflict once it changed, discarded with nothing written.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_from_before_is_still_applied_or_discarded() {
    let (fake, runs) = Recording::of(Fake::harness());
    let r = rig_on(Recorder::default(), vec![fake]).await;
    let dir = folder("old-proposals");
    let file = format!("{dir}/a.ts");
    std::fs::write(&file, "main's\n").unwrap();
    let p = |id: &str, before: &str, after: &str| json!({ "id": id, "side": "gone", "sideTitle": "Side", "path": "a.ts", "file": file, "before": before, "after": after, "at": 1 });
    let list = json!([p("one", "main's\n", "side's\n"), p("two", "main's\n", "again\n")]);
    let ext = [("wisp.runtime".to_owned(), json!({ "proposals": list }))].into();
    let start = StartArgs { prompt: "main work".into(), cwd: Some(dir.clone()), ext, ..StartArgs::default() };
    let main = r.rt.create(start).await.unwrap().id;
    done(&r, main.as_str(), 1).await;
    r.rt.apply_proposal(&main, "one").await.unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "side's\n");
    let err = r.rt.apply_proposal(&main, "two").await.unwrap_err().to_string();
    assert!(err.contains("changed since"), "{err}");
    r.rt.discard_proposal(&main, "two").await.unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "side's\n", "nothing written");
    let next = FollowUpArgs { id: main.clone(), text: "main next".into(), ..FollowUpArgs::default() };
    r.rt.follow_up(next).await.unwrap();
    let told = run_of(&runs, "main next").await.prompt;
    assert!(told.contains("applied a change a side discussion proposed"), "{told}");
    done(&r, main.as_str(), 2).await;
    let slot = r.rt.get(main.as_str()).await.unwrap().ext.get("wisp.runtime").cloned().unwrap_or_default();
    assert!(slot.get("proposals").is_none() && slot.get("sideApplied").is_none(), "{slot}");
    std::fs::remove_dir_all(&dir).ok();
}

/// ADR-0277: a call about a task is a side discussion that asks: what it heard may not be what was said.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_about_a_task_never_runs_a_command_unasked() {
    let r = rig_on(Recorder::default(), vec![Fake::harness()]).await;
    let a = StartArgs { prompt: "main work".into(), cwd: Some(folder("call")), mode: Some(Mode::Edits), ..StartArgs::default() };
    let main = r.rt.create(a).await.unwrap().id;
    done(&r, main.as_str(), 1).await;
    let call = StartArgs { talk: true, works: true, mode: Some(Mode::Edits), ..side(&main, "a call", &json!({})) };
    let s = r.rt.create(call).await.unwrap().id;
    done(&r, s.as_str(), 1).await;
    assert!(r.rt.get(s.as_str()).await.unwrap().works());
    let bash = ApprovalArgs { id: s, tool: "Bash".into(), input: json!({ "command": "npm test" }), tool_use_id: None };
    let out = tokio::time::timeout(std::time::Duration::from_millis(500), r.rt.approval(bash)).await;
    assert!(!out.is_ok_and(|x| x.is_ok_and(|v| v["behavior"] == "allow")), "nobody pressed Allow");
}
