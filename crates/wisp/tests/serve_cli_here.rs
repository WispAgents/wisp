//! Work started from a terminal runs where you typed it, as `wisp "…"` does (QA 2026-12-02): a task planned with
//! `wisp later plan` and a crew member made with `wisp crew create` each ran in an empty scratch folder, under no
//! project.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::{Api, start, temp};
use serde_json::json;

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

#[tokio::test(flavor = "multi_thread")]
async fn a_task_planned_from_a_folder_runs_in_that_folder() {
    let dir = temp("serve-later-cli");
    let (_serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let proj = wisp_proc::canonical_blocking(dir.join("proj")).unwrap().display().to_string();
    let (code, out, err) = wisp(&dir, port, &["later", "plan", "task", "--prompt", "add a changelog", "--in", "1h"]);
    assert_eq!(code, 0, "{out}{err}");
    // and a folder typed relative is this shell's
    std::fs::create_dir_all(dir.join("proj/sub")).unwrap();
    let (code, out, err) = wisp(&dir, port, &["later", "plan", "task", "--prompt", "in sub", "--folder", "sub", "--in", "1h"]);
    assert_eq!(code, 0, "{out}{err}");
    let plans = api.cmd("later.plans", json!({})).await;
    let all = plans.as_array().unwrap();
    let cwd = |prompt: &str| {
        let p = all.iter().find(|x| x["body"]["prompt"] == prompt).unwrap_or_else(|| panic!("no plan {prompt}: {plans}"));
        p["body"]["cwd"].as_str().unwrap_or_default().to_owned()
    };
    assert_eq!(cwd("add a changelog"), proj, "planned where it was typed: {plans}");
    let sub = wisp_proc::canonical_blocking(dir.join("proj/sub")).unwrap().display().to_string();
    assert_eq!(cwd("in sub"), sub, "the relative folder, from here: {plans}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crew_member_made_from_a_folder_works_in_that_folder() {
    let dir = temp("serve-crew-cli");
    let (_serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let proj = wisp_proc::canonical_blocking(dir.join("proj")).unwrap().display().to_string();
    let (code, out, err) = wisp(&dir, port, &["crew", "create", "--name", "Ada", "--agent", "claude"]);
    assert_eq!(code, 0, "{out}{err}");
    let ada = api.cmd("crew.get", json!({ "id": "Ada" })).await;
    assert_eq!(ada["cwd"], json!(proj), "their folder is where they were made: {ada}");
    // one on another computer or in a sandbox keeps none of this one's folders
    let (code, out, err) = wisp(&dir, port, &["crew", "create", "--name", "Sam", "--agent", "claude", "--sandbox", "box"]);
    assert_eq!(code, 0, "{out}{err}");
    let sam = api.cmd("crew.get", json!({ "id": "Sam" })).await;
    assert_eq!(sam["cwd"], json!(""), "{sam}");
}
