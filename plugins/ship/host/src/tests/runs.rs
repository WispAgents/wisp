//! ADR-0172: GitHub Actions runs on a task, on the fake gh. A run is attached (by link, id or newest of a workflow),
//! read while it runs, and wakes the task once per attempt when it ends, with the failed jobs' log tails.

use serde_json::{Value, json};
use wisp_ship_core::runs::RunRef;

use super::h;
use crate::runs::Wanted;
use crate::ship::Out;

fn run(id: u64, status: &str, conclusion: &str) -> Value {
    json!({
        "databaseId": id, "number": 48, "attempt": 1, "workflowName": "Release", "path": "release.yml", "displayTitle": "chore: release",
        "event": "push", "headBranch": "main", "headSha": "a1b2c3d4", "url": format!("https://github.com/acme/repo/actions/runs/{id}"),
        "status": status, "conclusion": conclusion, "createdAt": "1970-01-01T00:16:40Z", "startedAt": "1970-01-01T00:16:40Z", "updatedAt": "1970-01-01T00:20:00Z",
        "jobs": [
            { "databaseId": 1, "name": "build", "status": "completed", "conclusion": "success" },
            { "databaseId": 2, "name": "publish", "status": status, "conclusion": if conclusion.is_empty() { "" } else { "failure" },
              "steps": [ { "name": "npm publish", "conclusion": if conclusion.is_empty() { "" } else { "failure" } } ] }
        ]
    })
}

fn wakes(outs: &[Out], id: &str) -> Vec<String> {
    outs.iter().filter_map(|o| if let Out::Wake { session, prompt } = o { (session == id).then(|| prompt.clone()) } else { None }).collect()
}

fn want(id: u64) -> Wanted {
    Wanted::Run(RunRef { repo: "acme/repo".into(), id })
}

#[tokio::test]
async fn a_run_is_read_while_it_runs_and_wakes_the_task_once_when_it_fails() {
    let h = h();
    h.ship.set_runs_on(true);
    h.track("t", &[("repo", None)]);
    h.gh.add_run(run(7, "in_progress", ""));
    let r = h.ship.attach_run("t", &want(7), true).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((r.number, r.wake, r.status.as_str()), (48, true, "in_progress"));
    assert_eq!(h.task("t").runs.len(), 1);
    // not due yet: no read
    let reads = || h.gh.calls("view").iter().filter(|a| a.first().is_some_and(|x| x == "run")).count();
    let before = reads();
    h.ship.poll_runs(20).await;
    assert_eq!(reads(), before, "read again only after 15 s");
    // it fails; the next due look reads it, wakes the task with the failed step and the log
    h.gh.set_run(7, |r| *r = run(7, "completed", "failure"));
    h.gh.lock().run_log = Some("publish\tnpm publish\t2026-12-05T10:00:00Z npm error code E403".into());
    h.clock.now.fetch_add(16_000, std::sync::atomic::Ordering::SeqCst);
    h.ship.poll_runs(20).await;
    let w = wakes(&h.outs(), "t");
    assert_eq!(w.len(), 1, "{:?}", h.outs());
    assert!(w[0].contains("**Release #48** on `main` (`a1b2c3d`) **failed**"), "{}", w[0]);
    assert!(w[0].contains("`publish` → step `npm publish`") && w[0].contains("npm error code E403"), "{}", w[0]);
    assert_eq!(h.task("t").runs[0].woke, 1);
    // ended: never read again, never woken twice
    h.clock.now.fetch_add(120_000, std::sync::atomic::Ordering::SeqCst);
    let before = reads();
    h.ship.poll_runs(20).await;
    assert_eq!((reads(), wakes(&h.outs(), "t").len()), (before, 1));
}

#[tokio::test]
async fn a_rerun_arms_waking_again_and_a_cancel_reads_the_run_back() {
    let h = h();
    h.ship.set_runs_on(true);
    h.track("t", &[("repo", None)]);
    h.gh.add_run(run(7, "completed", "failure"));
    let r = h.ship.attach_run("t", &want(7), true).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.woke, 1, "over already when attached: nothing to wake for");
    let again = h.ship.rerun_run("t", &RunRef { repo: String::new(), id: 7 }, true).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((again.attempt, again.status.as_str()), (2, "queued"));
    assert!(h.gh.calls("rerun").iter().any(|a| a.contains(&"--failed".to_owned())), "only the failed jobs");
    h.gh.set_run(7, |r| {
        r["status"] = json!("completed");
        r["conclusion"] = json!("success");
    });
    h.clock.now.fetch_add(16_000, std::sync::atomic::Ordering::SeqCst);
    h.ship.poll_runs(20).await;
    let w = wakes(&h.outs(), "t");
    assert_eq!(w.len(), 1, "the new attempt wakes it");
    assert!(w[0].contains("**passed**"), "{}", w[0]);
    let c = h.ship.cancel_run("t", &RunRef { repo: "acme/repo".into(), id: 7 }).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.conclusion, "cancelled");
}

#[tokio::test]
async fn waking_off_a_pasted_run_and_the_setting_off_wake_nobody() {
    let h = h();
    h.track("t", &[("repo", None)]);
    h.gh.add_run(run(7, "in_progress", ""));
    h.gh.add_run(json!({ "databaseId": 8, "status": "in_progress", "url": "https://github.com/acme/repo/actions/runs/8", "jobs": [] }));
    // the setting off: pasted links stay links, the tick reads nothing
    assert_eq!(crate::run_wire::attach_links(&h.ship, "t", "see https://github.com/acme/repo/actions/runs/7").await, 0);
    h.ship.set_runs_on(true);
    let n = crate::run_wire::attach_links(
        &h.ship,
        "t",
        "see https://github.com/acme/repo/actions/runs/7/job/2 and github.com/acme/repo/actions/runs/404",
    )
    .await;
    assert_eq!(n, 1, "a run gh can't read stays text");
    assert!(!h.task("t").runs[0].wake, "whoever pasted it is there: no wake");
    assert_eq!(crate::run_wire::attach_links(&h.ship, "t", "again https://github.com/acme/repo/actions/runs/7").await, 0, "once");
    h.ship.attach_run("t", &want(8), true).await.unwrap_or_else(|e| panic!("{e}"));
    h.ship.set_run_wake("t", &RunRef { repo: "acme/repo".into(), id: 8 }, false).unwrap_or_else(|e| panic!("{e}"));
    h.gh.set_run(7, |r| *r = run(7, "completed", "failure"));
    h.gh.set_run(8, |r| {
        r["status"] = json!("completed");
        r["conclusion"] = json!("success");
    });
    h.clock.now.fetch_add(16_000, std::sync::atomic::Ordering::SeqCst);
    h.ship.poll_runs(20).await;
    assert_eq!(wakes(&h.outs(), "t"), Vec::<String>::new());
    assert!(h.task("t").runs.iter().all(|r| r.status == "completed"), "still read: the card shows how they ended");
    h.ship.detach_run("t", &RunRef { repo: "acme/repo".into(), id: 8 }).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.task("t").runs.len(), 1);
}

#[tokio::test]
async fn the_newest_run_of_a_workflow_is_found_and_a_missing_one_refused() {
    let h = h();
    h.ship.set_runs_on(true);
    h.track("t", &[("repo", None)]);
    let mut newest = run(9, "queued", "");
    newest["createdAt"] = json!("1970-01-01T00:16:40Z"); // the fake clock's now: just made
    h.gh.add_run(run(5, "completed", "success"));
    h.gh.add_run(newest);
    let w = Wanted::Newest { repo: "acme/repo".into(), workflow: "release.yml".into(), branch: "main".into() };
    let r = h.ship.attach_run("t", &w, true).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.id, 9);
    let none = Wanted::Newest { repo: "acme/repo".into(), workflow: "deploy.yml".into(), branch: String::new() };
    tokio::time::pause();
    let e = h.ship.attach_run("t", &none, true).await.unwrap_err();
    assert!(e.to_string().contains("No run of deploy.yml started yet"), "{e}");
}
