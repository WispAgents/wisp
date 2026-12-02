//! Ship right after wisp starts (QA 2026-12-02): ship learns the tasks with a worktree in a pass a moment after it
//! starts, so `wisp ship <id>` with wisp not running (the CLI starts it, then asks at once) was refused "Ship it works
//! on worktree sessions" for a task that has one. Each ship command follows its task on demand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::Command;

use common::{Api, ended, start_with, temp};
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
async fn ship_knows_a_worktree_task_the_moment_wisp_is_back() {
    let dir = temp("serve-ship-restart");
    let repo = wisp_proc::canonical_blocking(dir.join("proj")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "init"]);
    let (serve, port) = start_with(&dir, &[]);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let made = api.cmd("runtime.create", json!({ "prompt": "fix it", "cwd": repo, "agent": "claude", "worktree": true })).await;
    let id = made["id"].as_str().unwrap().to_owned();
    api.until(&id, "the first turn ends", |t| t.last().is_some_and(ended)).await;
    serve.stop();
    let (serve, port) = common::restart(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    // at once: before ship's own pass over the tasks (1.5 s after it starts)
    let v = api.try_cmd("ship.view", json!({ "session": id })).await;
    assert_eq!(v["ok"], true, "the task's worktree is known at once: {v}");
    assert_eq!(v["result"]["branch"].as_str().map(|b| b.starts_with("wisp/")), Some(true), "{v}");
    drop(serve);
}
