//! ADR-0198 over a real `wisp serve`: with `worktrees.makeAhead` on (the default), New task's warm-up (`worktrees.warm {ahead}`) makes
//! the project's worktree ahead, and the task sent next runs in it under its own branch. Off, nothing is
//! made.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use common::{Api, ended, start_with, temp};
use serde_json::json;

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

/// The worktrees git knows for `repo` that are spares (`<project>-ahead-<hex>`).
fn spares(repo: &Path) -> Vec<String> {
    git(repo, &["worktree", "list", "--porcelain"])
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .filter(|p| p.rsplit(['/', '\\']).next().is_some_and(|n| n.contains("-ahead-")))
        .map(str::to_owned)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_typed_a_while_runs_in_the_worktree_made_ahead() {
    let dir = temp("serve-make-ahead");
    let repo = wisp_proc::canonical_blocking(dir.join("proj")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "init"]);
    let (serve, port) = start_with(&dir, &[]);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    api.cmd("runtime.projectAdd", json!({ "path": repo })).await;
    let warm = json!({ "path": repo, "ahead": true, "mode": "auto" });

    api.cmd("settings.set", json!({ "key": "worktrees.makeAhead", "value": false })).await;
    api.cmd("worktrees.warm", warm.clone()).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(spares(&repo).is_empty(), "nothing made with the switch off");

    api.cmd("settings.set", json!({ "key": "worktrees.makeAhead", "value": null })).await;
    api.cmd("worktrees.warm", warm.clone()).await;
    let at = Instant::now();
    while spares(&repo).is_empty() {
        assert!(at.elapsed() < Duration::from_secs(30), "the worktree made ahead never came");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let spare = spares(&repo).remove(0);
    api.cmd("worktrees.warm", warm).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(spares(&repo).len(), 1, "one per project");

    let made = api
        .cmd(
            "runtime.create",
            json!({ "prompt": "fix the login", "title": "Fix the login", "cwd": repo, "agent": "claude", "worktree": true }),
        )
        .await;
    let id = made["id"].as_str().unwrap().to_owned();
    api.until(&id, "the turn ends", |t| t.last().is_some_and(ended)).await;
    let task = api.cmd("runtime.get", json!({ "id": id })).await;
    let cwd = task["cwd"].as_str().unwrap().to_owned();
    assert_eq!(wisp_proc::canonical_blocking(&cwd).unwrap(), wisp_proc::canonical_blocking(&spare).unwrap(), "it ran in the spare");
    let branch = git(Path::new(&cwd), &["symbolic-ref", "--short", "HEAD"]);
    assert!(branch.starts_with("wisp/fix-the-login-"), "under its own branch: {branch}");
    assert!(!git(&repo, &["branch", "--format=%(refname:short)"]).contains("wisp/ahead-"), "no spare branch left");
    drop(serve);
    let _ = std::fs::remove_dir_all(&dir);
}
