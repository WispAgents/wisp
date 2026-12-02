//! `wisp "@Ada …"` (QA 2026-12-02): a launch that starts with crew members is a job for each, as New task's `@Ada …` is
//! in the app (F-comp-16); it started a task of your own with `@Ada` in the words. `@README.md …` stays a task.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::{Api, start, temp};
use serde_json::{Value, json};

fn wisp(dir: &Path, port: u16, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_wisp"))
        .args(args)
        .env("WISP_HOME", dir.join("home"))
        .env("WISP_PORT", port.to_string())
        .env("NO_COLOR", "1")
        .env_remove("WISP_TASK")
        .current_dir(dir.join("proj"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

fn crew_of(task: &Value) -> String {
    task["ext"]["wisp.crew"]["id"].as_str().unwrap_or_default().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_launch_that_starts_with_a_member_is_their_job() {
    let dir = temp("serve-cli-mention");
    let (_serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let ada = api.cmd("crew.create", json!({ "name": "Ada", "agent": "claude" })).await["id"].as_str().unwrap().to_owned();
    let bo = api.cmd("crew.create", json!({ "name": "Bo", "agent": "claude" })).await["id"].as_str().unwrap().to_owned();

    let (code, out, err) = wisp(&dir, port, &["@ada add a subtract function", "-d"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Ada's job"), "{out}{err}");
    let id = out.split('(').nth(1).and_then(|r| r.split(')').next()).unwrap().to_owned();
    let task = api.cmd("runtime.get", json!({ "id": id })).await;
    assert_eq!(crew_of(&task), ada, "Ada's job: {task}");
    assert_eq!(task["ext"]["wisp.crew"]["prompt"], "add a subtract function", "without the name: {task}");

    // two members: a job each
    let before = api.cmd("runtime.list", json!({})).await.as_array().unwrap().len();
    let (code, out, err) = wisp(&dir, port, &["@Ada, @bo: review math.js", "-d"]);
    assert_eq!(code, 0, "{out}{err}");
    let list = api.cmd("runtime.list", json!({})).await;
    assert_eq!(list.as_array().unwrap().len(), before + 2, "{out}{err}");
    assert!(out.contains("Bo's job") && out.contains("Ada's job"), "{out}");

    // a name alone starts nothing and says what's missing
    let n = api.cmd("runtime.list", json!({})).await.as_array().unwrap().len();
    let (code, _, err) = wisp(&dir, port, &["@ada", "@bo", "-d"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("what should Ada and Bo do?"), "{err}");
    assert_eq!(api.cmd("runtime.list", json!({})).await.as_array().unwrap().len(), n);

    // not a member: a task of your own, as typed
    let (code, out, err) = wisp(&dir, port, &["@math.js explain it", "-d"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("launched"), "{out}{err}");
    let id = out.split_whitespace().find(|w| w.len() == 32).unwrap();
    let task = api.cmd("runtime.get", json!({ "id": id })).await;
    assert_eq!(crew_of(&task), "", "{task}");

    // a reply that starts with a member asks them in that task, as the app's reply box does
    let (code, out, err) = wisp(&dir, port, &["reply", id, "@bo can you check this?"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("asked Bo"), "{out}{err}");
    let bo_jobs = api.cmd("crew.get", json!({ "id": bo })).await;
    let mut asked = false;
    for j in bo_jobs["jobList"].as_array().unwrap() {
        let t = api.cmd("runtime.get", json!({ "id": j["sessionId"] })).await;
        asked |= t.to_string().contains("can you check this?");
    }
    assert!(asked, "Bo was asked: {bo_jobs}");
}
