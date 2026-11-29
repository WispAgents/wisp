//! `GET /api/status`'s `live`: the turns running here. The grid stops a box it reads as idle, and nothing in v2 said a
//! turn ran (v1 counted them): a hub's or a sandbox's agent working with nobody watching was stopped mid-turn after
//! the idle time, its job left "running" in a box that was asleep (a team's Linear triage, found on a dev hub).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{rig_with, tmp, until};
use wisp_proc::ProcService as _;
use wisp_runtime::Recorder;
use wisp_runtime_api::commands::StartArgs;
use wisp_runtime_api::model::TurnStatus;

#[tokio::test(flavor = "multi_thread")]
async fn a_running_turn_counts_as_live_until_it_ends() {
    let r = rig_with(Recorder::default()).await;
    assert_eq!(r.rt.running_count(), 0);
    let id =
        r.rt.create(StartArgs { prompt: "devserver hold live-count".into(), cwd: Some(tmp()), ..StartArgs::default() }).await.unwrap().id;
    until("the CLI runs", || async { r.sim.live() == 1 }).await;
    assert_eq!(r.rt.running_count(), 1, "its turn keeps the box up");
    common::open("live-count");
    let (rt, sid) = (r.rt.clone(), id.0.clone());
    until("the turn ends", || {
        let (rt, sid) = (rt.clone(), sid.clone());
        async move { rt.turns(&sid, None, None).await.unwrap().first().is_some_and(|t| t.status != TurnStatus::Running) }
    })
    .await;
    until("nothing runs any more", || async { r.rt.running_count() == 0 }).await;
}
