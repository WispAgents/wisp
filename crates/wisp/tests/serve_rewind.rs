//! "Edit from here" on a real `wisp serve` with the fake agent (ADR-0256): what other plugins keep for the agent goes back
//! with the conversation: a goal at work is paused, the follow-ups the agent set since are dropped and yours stay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::{Api, ended, start, temp};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_goal_pauses_and_the_agents_follow_ups_go_when_the_conversation_goes_back() {
    let dir = temp("serve-rewind");
    let (_serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    api.cmd("settings.set", json!({ "key": "runtime.rewind", "value": true })).await;
    let made = api
        .cmd("runtime.create", json!({ "prompt": "fix the add bug", "cwd": dir.join("proj"), "agent": "claude", "worktree": false }))
        .await;
    let id = made["id"].as_str().unwrap().to_owned();
    api.until(&id, "the first turn ends", |t| t.last().is_some_and(ended)).await;
    api.cmd("runtime.followUp", json!({ "id": id, "text": "now sub" })).await;
    let turns = api.until(&id, "the second turn ends", |t| t.len() == 2 && t.iter().all(ended)).await;
    api.cmd("later.add", json!({ "sessionId": id, "text": "mine", "in": 30 })).await;
    api.cmd("later.agent.schedule", json!({ "session": id, "minutes": 10, "message": "the agent's" })).await;
    api.cmd("goal.set", json!({ "id": id, "text": "add adds" })).await;
    api.cmd("goal.resume", json!({ "id": id })).await;

    let back = api.cmd("runtime.rewind", json!({ "id": id, "turnId": turns[1]["id"] })).await;
    assert_eq!((back["text"].as_str(), back["messages"].as_u64()), (Some("now sub"), Some(1)), "{back}");
    let at = Instant::now();
    loop {
        let list = api.cmd("later.list", json!({ "sessionId": id })).await;
        let left: Vec<&str> = list.as_array().unwrap().iter().filter_map(|l| l["text"].as_str()).collect();
        let task = api.cmd("runtime.get", json!({ "id": id })).await;
        if left == ["mine"] && task["ext"]["wisp.goal"].to_string().contains("\"paused\"") {
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(15), "{left:?} {task}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(api.turns(&id).await.len(), 1);
    let rows = api.cmd("runtime.list", json!({})).await;
    assert_eq!(
        (&rows[0]["turnCount"], &rows[0]["rewound"]),
        (&json!(1), &json!(1)),
        "a device that has it open waits for that many: {rows}"
    );
}
