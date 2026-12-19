//! Live text (ADR-0221 §2): with the new feed on, the prose and thoughts a harness writes reach the task's watchers as
//! they come, as splice frames, and are never stored; the whole step at each block's end is what's kept. Off (the
//! default), nothing is sent and the turn is stored as before.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{rig_with, tmp, until};
use wisp_runtime::Recorder;
use wisp_runtime_api::commands::StartArgs;
use wisp_runtime_api::model::TurnStatus;
use wisp_runtime_core::live::Frame;

/// What a watcher shows for one block: each frame keeps `offset` UTF-16 units and appends its text.
fn replay(frames: &[&Frame]) -> String {
    let mut have: Vec<u16> = Vec::new();
    for f in frames {
        have.truncate(f.offset);
        have.extend(f.text.encode_utf16());
    }
    String::from_utf16(&have).unwrap()
}

async fn run(prompt: &str) -> (Vec<(String, Vec<Frame>)>, Vec<(u64, serde_json::Value)>, String) {
    let r = rig_with(Recorder::default()).await;
    let id = r.rt.create(StartArgs { prompt: prompt.into(), cwd: Some(tmp()), ..StartArgs::default() }).await.unwrap().id;
    let (rt, sid) = (r.rt.clone(), id.0.clone());
    until("the turn ends", || {
        let (rt, sid) = (rt.clone(), sid.clone());
        async move { rt.turns(&sid, None, None).await.unwrap().first().is_some_and(|t| t.status != TurnStatus::Running) }
    })
    .await;
    let turn = r.rt.turns(&id.0, None, None).await.unwrap()[0].id.clone();
    let steps = r.rt.activity(turn.as_str(), None).await.unwrap().items;
    let steps = steps.into_iter().map(|s| (s.seq, serde_json::to_value(&s.activity).unwrap())).collect();
    let frames = std::mem::take(&mut *r.host.frames.lock().unwrap());
    (frames, steps, id.0)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_prose_reaches_watchers_as_it_is_written_and_only_the_whole_is_kept() {
    let (sent, steps, sid) = run("livetext please").await;
    assert!(sent.iter().all(|(s, _)| *s == sid), "every frame goes to the task's own watchers");
    let frames: Vec<&Frame> = sent.iter().flat_map(|(_, f)| f).collect();
    let mut keys: Vec<&str> = frames.iter().map(|f| f.key.as_str()).collect();
    keys.dedup();
    assert_eq!(keys.len(), 2, "a thought block, then a prose block: {frames:#?}");
    let block = |k: &str| frames.iter().filter(|f| f.key == k).copied().collect::<Vec<_>>();
    let (thought, prose) = (block(keys[0]), block(keys[1]));
    assert!(thought.iter().all(|f| f.thinking) && prose.iter().all(|f| !f.thinking));
    assert_eq!(replay(&thought).trim_end(), "Let me think.");
    assert!("Hello world, all done".starts_with(&replay(&prose)), "only whole words leave: {:?}", replay(&prose));
    assert!(thought.last().unwrap().end && prose.last().unwrap().end, "each block is ended");
    // the stored steps: the whole thought and text, and no live piece among them
    let kinds: Vec<&str> = steps.iter().filter_map(|(_, a)| a["kind"].as_str()).collect();
    assert!(kinds.contains(&"thinking") && kinds.contains(&"text"), "{kinds:?}");
    assert!(!steps.iter().any(|(_, a)| a.to_string().contains("Let me th\"")), "a live piece is never stored");
    // a watcher drops a block once a stored step after its `after` is there: the step that ends it comes later
    let text_seq = steps.iter().find(|(_, a)| a["kind"] == "text").unwrap().0;
    assert!(prose[0].after < text_seq, "the prose's stored step comes after the block began");
}

/// QA r4: a failed Edit takes back the change its input promised, so the turn's changes shrink: the drive went on
/// slicing from the count it had told, panicked and left the turn running for good.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_edit_takes_its_change_back_and_the_turn_still_ends() {
    let r = rig_with(Recorder::default()).await;
    let id = r.rt.create(StartArgs { prompt: "takeback please".into(), cwd: Some(tmp()), ..StartArgs::default() }).await.unwrap().id;
    let (rt, sid) = (r.rt.clone(), id.0.clone());
    until("the turn ends", || {
        let (rt, sid) = (rt.clone(), sid.clone());
        async move { rt.turns(&sid, None, None).await.unwrap().first().is_some_and(|t| t.status != TurnStatus::Running) }
    })
    .await;
    let turn = &r.rt.turns(&id.0, None, None).await.unwrap()[0];
    assert_eq!(turn.status, TurnStatus::Done, "{}", serde_json::to_string(turn).unwrap());
    let changes = serde_json::to_value(turn).unwrap().pointer("/ext/wisp.runtime/changes").cloned().unwrap_or_default();
    assert!(changes.as_array().is_none_or(Vec::is_empty), "nothing changed: {changes}");
}
