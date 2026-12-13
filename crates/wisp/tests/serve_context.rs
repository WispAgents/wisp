//! ADR-0208 / ADR-0215: what went into a task's first request, on by default. Its first pieces are on the turn while it
//! still runs (before the agent's first word), and what came later rides on the turn's end write; a second turn has
//! none.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};

fn context(turn: &Value) -> &Value {
    &turn["ext"]["wisp.runtime"]["context"]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_turn_has_what_went_in_while_it_runs_and_after_it_ends() {
    let dir = temp("serve-context");
    let (rec, gates) = (dir.join("rec"), common::gates(&dir));
    let proj = dir.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(proj.join("CLAUDE.md"), "a".repeat(400)).unwrap();
    let (serve, port) = start_with(&dir, &[("FAKE_GATE", gates.to_str().unwrap()), ("FAKE_RECORD", rec.to_str().unwrap())]);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let made = api.cmd("runtime.create", json!({ "prompt": "gate first", "cwd": proj, "agent": "claude" })).await;
    let id = made["id"].as_str().unwrap().to_owned();

    // the run waits at its gate: the early write is already there, with wisp's own view of the folder
    let running = api.until(&id, "the first turn's context while it runs", |t| t.first().is_some_and(|t| !context(t).is_null())).await;
    assert!(!ended(&running[0]), "still running: {}", running[0]);
    let files = context(&running[0])["files"].to_string();
    assert!(files.contains("CLAUDE.md"), "the folder's instruction file: {}", context(&running[0]));

    common::open_gate(&gates, "first");
    let done = api.until(&id, "the first turn ends", |t| t.first().is_some_and(ended)).await;
    assert!(context(&done[0])["files"].to_string().contains("CLAUDE.md"), "kept at the end: {}", done[0]);

    api.cmd("runtime.followUp", json!({ "id": id, "text": "one more" })).await;
    let both = api.until(&id, "the second turn ends", |t| t.len() == 2 && t.last().is_some_and(ended)).await;
    assert!(context(&both[1]).is_null(), "only the first request's: {}", both[1]);
    drop(serve);
    let _ = std::fs::remove_dir_all(&dir);
}
