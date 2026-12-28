//! A trigger on a project hears the project's tasks that run in a wisp worktree (QA 2026-12-02): `task.done` said only
//! the task's own folder (`<home>/worktrees/<repo>-<id>`), which is under no project, so `on: task.done` declared in the
//! repo's `.wisp/` never fired for a task in a worktree, the default. Its `task.*` facts say the project's folder too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::Command;

use common::{Api, ended, start, temp};
use serde_json::json;

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_trigger_hears_its_tasks_in_a_worktree() {
    let dir = temp("serve-trigger-wt");
    let repo = wisp_proc::canonical_blocking(dir.join("proj")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "init"]);
    let (_serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let r = api
        .try_cmd(
            "resources.apply",
            json!({ "resources": [
                { "kind": "trigger", "name": "after-done", "spec": { "on": "task.done", "prompt": "Summarise {event.summary}", "project": repo } }
            ] }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    let made = api.cmd("runtime.create", json!({ "prompt": "fix it", "cwd": repo, "agent": "claude", "worktree": true })).await;
    let id = made["id"].as_str().unwrap().to_owned();
    api.until(&id, "the first turn ends", |t| t.last().is_some_and(ended)).await;
    let s = api.cmd("runtime.get", json!({ "id": id })).await;
    assert_ne!(s["cwd"], json!(repo.display().to_string()), "it ran in a worktree: {s}");
    api.cmd("runtime.setState", json!({ "id": id, "state": "done" })).await;
    // its task.done reaches the durable event log (what `trigger test` reads) after setState answers
    let at = std::time::Instant::now();
    let (mine, tried) = loop {
        let tried = api.cmd("automations.trigger.test", json!({ "name": "after-done" })).await;
        let mine = tried.as_array().unwrap().iter().find(|t| t["key"].as_str().is_some_and(|k| k.starts_with(&id))).cloned();
        if let Some(mine) = mine {
            break (mine, tried);
        }
        assert!(at.elapsed() < std::time::Duration::from_secs(60), "its task.done is tried: {tried}");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    // the trigger itself may have it before we ask: it takes only an event that's for it
    let took = mine["why"].as_str().is_some_and(|w| w.starts_with("it already took this event"));
    assert!(took || mine["result"] == "would start", "the project's trigger hears its worktree task: {tried}");
}
