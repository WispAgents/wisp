//! A turn whose agent answers with a background command still running (a CI watcher, a long test run). In every mode
//! (Chat mode, blocks off, the blocks protocol) the turn waits for it: the CLI wakes the agent when it finishes, and
//! that answer ends the turn. Chat mode used to end the turn on the first answer and kill the CLI 3 s later, so the
//! watcher died and the agent never came back. The wait is capped by `runtime.backgroundWait` (minutes) from that
//! answer, however quiet the command is; then wisp stops it, the turn ends with the answer it gave, and the agent's
//! next turn hears that the command never finished.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Fake, Recording, rig_timed, run_of, tmp, until};
use wisp_runtime::Recorder;
use wisp_runtime_api::commands::{FollowUpArgs, StartArgs};
use wisp_runtime_api::model::TurnStatus;

fn ended(r: &common::Rig, id: &str, n: usize) -> impl std::future::Future<Output = bool> {
    let (rt, id) = (r.rt.clone(), id.to_owned());
    async move { rt.turns(&id, None, None).await.unwrap().get(n).is_some_and(|t| t.status != TurnStatus::Running) }
}

fn waiting(r: &common::Rig, id: &str) -> impl std::future::Future<Output = bool> {
    let (rt, id) = (r.rt.clone(), id.to_owned());
    async move {
        let Some(t) = rt.turns(&id, None, None).await.unwrap().pop() else { return false };
        let page = rt.activity(t.id.as_str(), None).await.unwrap();
        page.items.iter().any(|s| format!("{:?}", s.activity).contains("Waiting on background task"))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_mode_answer_with_a_background_command_running_waits_then_its_next_turn_hears_it_was_stopped() {
    let clock = wisp_testkit::FakeClock::at(1_700_000_000_000);
    let (harness, runs) = Recording::of(Fake::harness());
    let settings = [("runtime.backgroundWait".to_owned(), serde_json::json!(1))].into();
    let r = rig_timed(Recorder { settings, harnesses: vec![harness], ..Recorder::default() }, clock.service()).await;
    let id = r.rt.create(StartArgs { prompt: "devserver start it".into(), cwd: Some(tmp()), ..StartArgs::default() }).await.unwrap().id;
    until("the Chat mode turn waits on its background command", || waiting(&r, id.as_str())).await;
    // a follow-up sent meanwhile waits behind it
    let out =
        r.rt.follow_up(FollowUpArgs { id: id.clone(), text: "next".into(), queue: Some(true), ..FollowUpArgs::default() }).await.unwrap();
    assert!(out.turn_id.is_none() && out.queued.is_some(), "queued behind the waiting turn: {out:?}");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(r.rt.turns(id.as_str(), None, None).await.unwrap()[0].status, TurnStatus::Running, "Chat mode waits too");
    clock.advance(59_000);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(r.rt.turns(id.as_str(), None, None).await.unwrap()[0].status, TurnStatus::Running, "not before runtime.backgroundWait");
    clock.advance(1_001);
    until("runtime.backgroundWait ends the turn", || ended(&r, id.as_str(), 0)).await;
    let t = r.rt.turns(id.as_str(), None, None).await.unwrap();
    assert_eq!(t[0].status, TurnStatus::Done, "it ends with the answer it gave, not an error: {:?}", t[0]);
    assert_eq!(t[0].text.as_deref(), Some("The dev server is up on http://localhost:3000."));
    // its CLI (and the command) stopped, the queued follow-up runs, told first what never finished
    let next = run_of(&runs, "next").await;
    assert!(next.prompt.starts_with("(wisp: your last turn ended before these background commands finished"), "{}", next.prompt);
    assert!(next.prompt.contains("- npm run dev)") && next.prompt.contains("resume_later"), "{}", next.prompt);
    until("the follow-up's turn ends", || ended(&r, id.as_str(), 1)).await;
    {
        use wisp_proc::ProcService as _;
        until("the stopped CLI is gone", || async { r.sim.live() == 0 }).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocks_protocol_answer_waits_on_its_background_command_until_the_default_wait() {
    let clock = wisp_testkit::FakeClock::at(1_700_000_000_000);
    let settings = [("settings.transcript".to_owned(), serde_json::Value::Bool(false))].into();
    let r = rig_timed(Recorder { settings, ..Recorder::default() }, clock.service()).await;
    let id = r.rt.create(StartArgs { prompt: "devserver start it".into(), cwd: Some(tmp()), ..StartArgs::default() }).await.unwrap().id;
    until("the turn waits on its background command", || waiting(&r, id.as_str())).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(r.rt.turns(id.as_str(), None, None).await.unwrap()[0].status, TurnStatus::Running);
    clock.advance(u64::try_from(wisp_runtime_core::activity::BACKGROUND_WAIT_MS).unwrap() - 60_000);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(r.rt.turns(id.as_str(), None, None).await.unwrap()[0].status, TurnStatus::Running, "not before its deadline");
    clock.advance(60_001);
    until("the default wait ends the turn", || ended(&r, id.as_str(), 0)).await;
    let t = r.rt.turns(id.as_str(), None, None).await.unwrap();
    assert_eq!(t[0].status, TurnStatus::Done, "it ends with the answer it gave, not an error: {:?}", t[0]);
    assert_eq!(t[0].text.as_deref(), Some("The dev server is up on http://localhost:3000."));
}

/// A question taken back while the finished turn's CLI still lingers leaves the task in Review, as when it has gone.
/// Before, a lingering run counted as one still going: the task went back to Running and nothing landed it again (CI
/// flake in `serve_automations_audit`'s `drop_goal_takes_its_keep_going_question_back…`, when the goal's turn lingered).
#[tokio::test(flavor = "multi_thread")]
async fn a_question_taken_back_while_the_cli_lingers_leaves_the_task_in_review() {
    use wisp_proc::ProcService as _;
    use wisp_runtime_api::model::SessionState;
    let clock = wisp_testkit::FakeClock::at(1_700_000_000_000);
    let settings = [("runtime.backgroundWait".to_owned(), serde_json::json!(1))].into();
    let r = rig_timed(Recorder { settings, ..Recorder::default() }, clock.service()).await;
    let id = r.rt.create(StartArgs { prompt: "devserver start it".into(), cwd: Some(tmp()), ..StartArgs::default() }).await.unwrap().id;
    until("the turn waits on its background command", || waiting(&r, id.as_str())).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await; // the wait is armed just after the row says so
    // its turn lands when runtime.backgroundWait runs out; its CLI then lingers for LINGER before it is let go
    clock.advance(60_001);
    until("the turn ends", || ended(&r, id.as_str(), 0)).await;
    assert_eq!(r.sim.live(), 1, "the finished turn's CLI lingers");
    let ask = wisp_runtime_api::commands::AskArgs { id: id.clone(), question: "Keep going?".into(), options: Vec::new(), details: None };
    r.rt.ask(ask).await.unwrap();
    assert_eq!(r.rt.get(id.as_str()).await.unwrap().state, SessionState::Waiting);
    r.rt.unask(&id, "Keep going?").await.unwrap();
    assert_eq!(r.sim.live(), 1, "still lingering");
    assert_eq!(r.rt.get(id.as_str()).await.unwrap().state, SessionState::Review, "its turn had landed: Review");
}
