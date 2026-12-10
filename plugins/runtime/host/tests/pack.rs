//! A task packed on one wisp and unpacked on another (ADR-0203): a sandbox task kept here when its sandbox goes, then
//! sent into a new sandbox. It's the same task there; a conversation the harness took back resumes, one it couldn't
//! gives the next run the hand-off note.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{rig, until};
use serde_json::json;
use wisp_runtime_api::commands::{FollowUpArgs, StartArgs, UnpackArgs};
use wisp_runtime_api::model::TurnStatus;

async fn a_done_task(r: &common::Rig) -> String {
    let start =
        StartArgs { prompt: "fix the add bug".into(), agent: Some("fake".into()), cwd: Some(common::tmp()), ..StartArgs::default() };
    let id = r.rt.create(start).await.unwrap().id.0;
    let (rt, sid) = (r.rt.clone(), id.clone());
    until("the first turn", move || {
        let (rt, sid) = (rt.clone(), sid.clone());
        async move { rt.turns(&sid, None, None).await.unwrap().iter().any(|t| t.status == TurnStatus::Done) }
    })
    .await;
    id
}

async fn turns_done(r: &common::Rig, id: &str, n: usize) {
    let (rt, sid) = (r.rt.clone(), id.to_owned());
    until("the turns", move || {
        let (rt, sid) = (rt.clone(), sid.clone());
        async move { rt.turns(&sid, None, None).await.unwrap().iter().filter(|t| t.status == TurnStatus::Done).count() == n }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_packed_task_unpacks_as_the_same_task() {
    let here = rig().await;
    let id = a_done_task(&here).await;
    let mut pack = here.rt.pack_task(&id).await.unwrap();
    assert!(!pack.events.is_empty(), "its event log goes along");
    assert!(pack.events.iter().all(|e| e.get("id").is_none()), "the far side numbers its own rows");
    pack.session.ext.insert("wisp.worktrees".into(), json!({ "path": "/home/wisp/code/app/.wisp/wt" }));
    let there = rig().await;
    let ext = serde_json::Map::from_iter([("wisp.sandbox".to_owned(), json!({ "kept": { "at": 1 } }))]);
    let a = UnpackArgs { pack: pack.clone(), ext, ..UnpackArgs::default() };
    assert_eq!(there.rt.unpack_task(a, false).await.unwrap(), id);
    let s = there.rt.get(&id).await.unwrap();
    assert_eq!(
        (s.title.as_str(), s.agent.as_str(), s.resume_id.as_deref()),
        (pack.session.title.as_str(), "fake", pack.session.resume_id.as_deref())
    );
    assert!(!s.ext.contains_key("wisp.worktrees"), "the worktree was the other computer's");
    assert_eq!(s.ext.get("wisp.sandbox"), Some(&json!({ "kept": { "at": 1 } })));
    let back = there.rt.pack_task(&id).await.unwrap();
    assert_eq!(back.turns.len(), pack.turns.len());
    assert_eq!(back.turns[0].id, pack.turns[0].id);
    assert_eq!(back.events, pack.events, "the same log, row for row");
    assert!(there.rt.list(&wisp_runtime_api::commands::ListArgs::default()).iter().any(|r| r.id.as_str() == id), "listed");
}

#[tokio::test(flavor = "multi_thread")]
async fn unpacking_again_replaces_the_task() {
    let here = rig().await;
    let id = a_done_task(&here).await;
    let pack = here.rt.pack_task(&id).await.unwrap();
    let there = rig().await;
    there.rt.unpack_task(UnpackArgs { pack: pack.clone(), ..UnpackArgs::default() }, false).await.unwrap();
    let mut renamed = pack.clone();
    renamed.session.title = "renamed".into();
    there.rt.unpack_task(UnpackArgs { pack: renamed, ..UnpackArgs::default() }, false).await.unwrap();
    assert_eq!(there.rt.get(&id).await.unwrap().title, "renamed");
    let back = there.rt.pack_task(&id).await.unwrap();
    assert_eq!((back.turns.len(), back.events.len()), (pack.turns.len(), pack.events.len()), "no row twice");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_whose_conversation_cant_come_back_hears_the_hand_off_note() {
    let here = rig().await;
    let id = a_done_task(&here).await;
    let pack = here.rt.pack_task(&id).await.unwrap();
    assert!(pack.session.resume_id.is_some(), "the fake CLI names its conversation");
    // taken back: the next run resumes it, nothing goes ahead of the prompt
    let resumed = rig().await;
    let a =
        UnpackArgs { pack: pack.clone(), cwd: Some(common::tmp()), restore: true, moved_from: "a sandbox".into(), ..UnpackArgs::default() };
    resumed.rt.unpack_task(a, true).await.unwrap();
    resumed.rt.follow_up(FollowUpArgs { id: id.as_str().into(), text: "and the tests".into(), ..FollowUpArgs::default() }).await.unwrap();
    turns_done(&resumed, &id, 2).await;
    let sent = &resumed.sim.spawned()[0].args;
    assert_eq!(sent[0], "and the tests");
    assert!(sent.iter().any(|a| a.starts_with("--resume=")), "{sent:?}");
    // not taken back: no resume, and the earlier turns ahead of the prompt
    let fresh = rig().await;
    let a = UnpackArgs { pack, cwd: Some(common::tmp()), restore: true, moved_from: "a sandbox".into(), ..UnpackArgs::default() };
    fresh.rt.unpack_task(a, false).await.unwrap();
    assert_eq!(fresh.rt.get(&id).await.unwrap().resume_id, None);
    fresh.rt.follow_up(FollowUpArgs { id: id.as_str().into(), text: "and the tests".into(), ..FollowUpArgs::default() }).await.unwrap();
    turns_done(&fresh, &id, 2).await;
    let sent = &fresh.sim.spawned()[0].args;
    assert!(!sent.iter().any(|a| a.starts_with("--resume=")), "{sent:?}");
    assert!(sent[0].contains("ran on another computer (a sandbox)") && sent[0].contains("### Turn 1"), "{}", sent[0]);
    assert!(sent[0].ends_with("and the tests"), "{}", sent[0]);
}
