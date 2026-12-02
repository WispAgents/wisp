//! A recipe declared in a repo's `.wisp/` runs in that repo (QA 2026-12-02): `wisp run <recipe>` ran it in an empty
//! scratch folder, under no project, as a repo's triggers did before workflows QA round 23.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::{Api, start, temp};
use serde_json::{Value, json};

fn run(cwd: &Path, prog: &str, args: &[&str], env: &[(&str, String)]) -> (i32, String, String) {
    let o = Command::new(prog)
        .args(args)
        .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
        .env("NO_COLOR", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .env_remove("WISP_TASK")
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repos_recipe_runs_in_the_repo() {
    let dir = temp("serve-repo-recipe");
    let repo = wisp_proc::canonical_blocking(dir.join("proj")).unwrap();
    std::fs::create_dir_all(repo.join(".wisp")).unwrap();
    std::fs::write(repo.join(".wisp/wisp.yml"), "wisp: 1\ntasks:\n  notes:\n    prompt: \"Write release notes for {version}\"\n").unwrap();
    for g in [&["init", "-q", "-b", "main"][..], &["add", "."], &["commit", "-qm", "init"]] {
        assert_eq!(run(&repo, "git", g, &[]).0, 0);
    }
    let (_serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let env = [("WISP_HOME", dir.join("home").display().to_string()), ("WISP_PORT", port.to_string())];
    let wisp = env!("CARGO_BIN_EXE_wisp");
    let (code, out, err) = run(&repo, wisp, &["apply", "--yes"], &env);
    assert_eq!(code, 0, "{out}{err}");
    // from anywhere: the recipe is the repo's
    let (code, out, err) = run(&dir, wisp, &["run", "notes", "2.1.0"], &env);
    assert_eq!(code, 0, "{out}{err}");
    let id =
        out.split_whitespace().find(|w| w.len() == 32 && w.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or_else(|| panic!("{out}{err}"));
    let s = api.cmd("runtime.get", json!({ "id": id })).await;
    let root = s
        .pointer("/ext/wisp.worktrees/root")
        .and_then(Value::as_str)
        .map_or_else(|| s["cwd"].as_str().unwrap_or_default().to_owned(), str::to_owned);
    assert_eq!(root, repo.display().to_string(), "the recipe ran in its repo: {s}");
    // and apply → plan stays unchanged
    let (code, out, err) = run(&repo, wisp, &["plan"], &env);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("0 to add, 0 to change, 0 to remove"), "{out}{err}");
}
