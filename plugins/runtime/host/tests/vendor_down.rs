//! A vendor not answering (ADR-0168, TRY-39): three tasks stuck on one harness in half an hour are an outage; the
//! phone hears once; Move all hands each to another vendor's harness through Continue on…'s follow-up, and never to
//! the same vendor or one whose vendor isn't known.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Fake, rig_on, until};
use serde_json::json;
use wisp_runtime::Recorder;
use wisp_runtime_api::commands::{HandoffContext, ListArgs, MoveStuckArgs, RunPick, StartArgs};
use wisp_runtime_api::model::TurnStatus;

fn host(on: bool) -> Recorder {
    let mut h = Recorder::default();
    h.settings.insert("runtime.vendorDown".into(), json!(on));
    h.answers.insert("runtime.followUp".into(), json!({}));
    h.answers.insert("channels.send".into(), json!({ "sent": 1 }));
    h
}

async fn stuck_tasks(r: &common::Rig, n: usize) -> Vec<String> {
    let mut ids = Vec::new();
    for i in 0..n {
        let start = StartArgs {
            prompt: format!("capacity {i}"),
            agent: Some("fake".into()),
            model: Some("gpt-5".into()),
            cwd: Some(common::tmp()),
            ..StartArgs::default()
        };
        let id = r.rt.create(start).await.unwrap().id.0;
        let (rt, sid) = (r.rt.clone(), id.clone());
        // stuck means the row says so: move_stuck and the outage read the listed row's `stuck` field, which the row
        // gets when it's rebuilt after the turn's end is written, so a turn already in Error isn't enough (CI flake:
        // move_all_hands moved 2 of 3, the last row not rebuilt yet)
        until("the run at capacity", move || {
            let (rt, sid) = (rt.clone(), sid.clone());
            async move {
                rt.turns(&sid, None, None).await.unwrap().iter().any(|t| t.status == TurnStatus::Error)
                    && rt
                        .list(&ListArgs { archived: None, limit: None })
                        .iter()
                        .any(|s| s.id.as_str() == sid && s.fields.contains_key("stuck"))
            }
        })
        .await;
        // the list row is marked stuck after the turn's error is recorded, and that mark is what vendor down reads: wait
        // for it too, or the last task created can still look unstuck when the test moves them (flaked in CI, #1398)
        let (rt, sid) = (r.rt.clone(), id.clone());
        until("the row marked stuck", move || {
            let (rt, sid) = (rt.clone(), sid.clone());
            async move { rt.list(&ListArgs::default()).iter().any(|s| s.id.as_str() == sid && s.fields.contains_key("stuck")) }
        })
        .await;
        ids.push(id);
    }
    ids
}

fn told(r: &common::Rig) -> Vec<serde_json::Value> {
    r.host.asked.lock().unwrap().iter().filter(|(c, _)| c == "channels.send").map(|(_, v)| v.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn three_tasks_at_capacity_on_one_harness_are_an_outage_the_phone_hears_of_once() {
    let r = rig_on(host(true), vec![Fake::named("fake", "Fake CLI", &["low"]), Fake::named("other", "Other CLI", &["low"])]).await;
    let ids = stuck_tasks(&r, 2).await;
    assert!(r.rt.vendor_down().outages.is_empty(), "two is a bad half hour, not a vendor down");
    let mut ids3 = stuck_tasks(&r, 1).await;
    let mut all = ids.clone();
    all.append(&mut ids3);
    until("the notice", || {
        let n = told(&r).len();
        async move { n == 1 }
    })
    .await;
    let o = r.rt.vendor_down().outages;
    assert_eq!(o.len(), 1);
    assert_eq!((o[0].agent.as_str(), o[0].name.as_str(), o[0].class.as_str()), ("fake", "Fake CLI", "capacity"));
    assert_eq!(o[0].tasks.iter().map(|t| t.0.clone()).collect::<Vec<_>>(), all, "oldest first");
    let notice = &told(&r)[0]["msg"];
    assert_eq!(notice["title"], "Fake CLI isn't answering on 3 tasks");
    // a fourth in the same outage: no second notice
    stuck_tasks(&r, 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(told(&r).len(), 1, "once per outage");
}

#[tokio::test(flavor = "multi_thread")]
async fn off_by_default_nothing_is_listed_and_no_one_is_told() {
    let r = rig_on(host(false), vec![Fake::named("fake", "Fake CLI", &["low"])]).await;
    stuck_tasks(&r, 3).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(r.rt.vendor_down().outages, [], "off: nothing listed");
    assert_eq!(told(&r), Vec::<serde_json::Value>::new(), "off: no one told");
}

#[tokio::test(flavor = "multi_thread")]
async fn move_all_hands_each_stuck_task_to_another_vendor_with_its_latest_turn_and_never_to_the_same_one() {
    let r = rig_on(host(true), vec![Fake::named("fake", "Fake CLI", &["low"]), Fake::named("other", "Other CLI", &["low"])]).await;
    let ids = stuck_tasks(&r, 3).await;
    let follow_ups = || -> Vec<serde_json::Value> {
        r.host.asked.lock().unwrap().iter().filter(|(c, _)| c == "runtime.followUp").map(|(_, v)| v.clone()).collect()
    };
    // the same vendor (OpenAI's model on another harness): refused whole, nothing sent
    let same = MoveStuckArgs {
        agent: "fake".into(),
        to: RunPick { agent: Some("other".into()), model: Some("gpt-5-mini".into()), ..RunPick::default() },
        ids: None,
        confirm_limit: false,
    };
    let e = r.rt.move_stuck(same).await.unwrap_err().to_string();
    assert!(e.contains("another vendor"), "{e}");
    // a harness whose vendor isn't known might be the same one
    let unknown = MoveStuckArgs {
        agent: "fake".into(),
        to: RunPick { agent: Some("other".into()), ..RunPick::default() },
        ids: None,
        confirm_limit: false,
    };
    assert!(r.rt.move_stuck(unknown).await.is_err());
    assert!(follow_ups().is_empty(), "never sent on a refusal");
    // Anthropic's model: every stuck task gets one follow-up there, with its latest turn
    let to = RunPick { agent: Some("other".into()), model: Some("claude-sonnet".into()), ..RunPick::default() };
    let moved = r.rt.move_stuck(MoveStuckArgs { agent: "fake".into(), to, ids: None, confirm_limit: false }).await.unwrap();
    let mut got: Vec<String> = moved.moved.iter().map(|x| x.0.clone()).collect();
    got.sort();
    let mut want = ids.clone();
    want.sort();
    assert_eq!(got, want);
    let sent = follow_ups();
    assert_eq!(sent.len(), 3);
    for f in &sent {
        assert_eq!(f["run"], json!({ "agent": "other", "model": "claude-sonnet" }));
        assert_eq!(f["handoff"], serde_json::to_value(HandoffContext::Summary).unwrap());
        assert_eq!(
            f["text"],
            "Fake CLI stopped answering (its model is at capacity), so this task moved here. Carry on from where it stopped."
        );
    }
    // a pick of them, and one that isn't stuck there: said, never sent
    let to = RunPick { agent: Some("other".into()), model: Some("claude-sonnet".into()), ..RunPick::default() };
    let pick = vec![wisp_runtime_api::SessionId(ids[0].clone()), wisp_runtime_api::SessionId("nope".into())];
    let some = r.rt.move_stuck(MoveStuckArgs { agent: "fake".into(), to, ids: Some(pick), confirm_limit: true }).await.unwrap();
    assert_eq!(some.moved.len(), 1);
    let yes = |f: &serde_json::Value| f["confirm_limit"] == json!(true) || f["confirmLimit"] == json!(true);
    assert_eq!(follow_ups().iter().filter(|f| yes(f)).count(), 1, "a yes past the limit's line goes with the move, only when said");
    assert_eq!((some.skipped[0].id.0.as_str(), some.skipped[0].why.as_str()), ("nope", "not stuck on Fake CLI"));
}
