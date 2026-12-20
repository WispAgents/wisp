//! ADR-0223: a new task is named by a short run as it starts (`runtime.nameTasks`), the way Regenerate title does it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Rig, rig_with, until};
use wisp_runtime::host::Recorder;
use wisp_runtime_api::commands::StartArgs;
use wisp_runtime_api::model::TurnStatus;

async fn naming(on: bool) -> Rig {
    rig_with(Recorder { settings: [("runtime.nameTasks".to_owned(), on.into())].into(), ..Recorder::default() }).await
}

fn start(prompt: &str) -> StartArgs {
    StartArgs { prompt: prompt.into(), cwd: Some(common::tmp()), ..StartArgs::default() }
}

async fn title(r: &Rig, id: &str) -> String {
    r.rt.get(id).await.unwrap().title
}

async fn answered(r: &Rig, id: &str) {
    until("its answer", || async { r.rt.turns(id, None, None).await.unwrap().iter().any(|t| t.status == TurnStatus::Done) }).await;
}

/// Named while its first turn still runs, and its answer's topic doesn't name it a second time.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_task_is_named_before_its_first_answer() {
    let r = naming(true).await;
    let id = r.rt.create(start("gate name-new fix the login")).await.unwrap().id.0;
    until("its name", || async { title(&r, &id).await == "Login fix" }).await;
    assert!(r.rt.turns(&id, None, None).await.unwrap().iter().all(|t| t.status != TurnStatus::Done), "its turn still runs");
    common::open("name-new");
    answered(&r, &id).await;
    assert_eq!(title(&r, &id).await, "Login fix");
}

/// A title the caller gave stays, and one the harness couldn't write leaves the naming to the answer's topic, as off does.
#[tokio::test(flavor = "multi_thread")]
async fn a_given_title_stays_and_no_name_falls_back_to_the_topic() {
    let r = naming(true).await;
    let given = r.rt.create(StartArgs { title: Some("Mine".into()), ..start("fix the login") }).await.unwrap().id.0;
    answered(&r, &given).await;
    assert_eq!(title(&r, &given).await, "Mine");
    let none = r.rt.create(start("nameless")).await.unwrap().id.0;
    until("its topic", || async { title(&r, &none).await == "Topic of nameless" }).await;
    let off = naming(false).await;
    let id = off.rt.create(start("fix the login")).await.unwrap().id.0;
    answered(&off, &id).await;
    assert_eq!(title(&off, &id).await, "Topic of fix the login");
}

/// A Rename made while the name is being written wins.
#[tokio::test(flavor = "multi_thread")]
async fn a_rename_is_never_overwritten() {
    let r = naming(true).await;
    let id = r.rt.create(start("gate name-renamed fix the login")).await.unwrap().id.0;
    r.rt.rename(&id, "My name").await.unwrap();
    common::open("name-renamed");
    answered(&r, &id).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(title(&r, &id).await, "My name");
}
