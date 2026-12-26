//! An agent waits on a PR's checks (`wisp_pr` with `wait`): the task wakes once when they finish, with the failed
//! ones by name; a PR nobody waits on never wakes it.

use serde_json::json;

use super::h;
use crate::ship::Out;

const URL: &str = "https://github.com/acme/docs/pull/9";

fn wakes(h: &super::H) -> Vec<String> {
    h.outs()
        .into_iter()
        .filter_map(|o| if let Out::Wake { session, prompt } = o { (session == "t").then_some(prompt) } else { None })
        .collect()
}

fn later(h: &super::H, ms: i64) {
    h.clock.now.fetch_add(ms, std::sync::atomic::Ordering::SeqCst);
}

fn attach(h: &super::H) {
    h.track("t", &[("repo", None)]);
    h.gh.add_pr(json!({"number": 9, "url": URL, "title": "Docs", "state": "OPEN", "isDraft": false, "headRefName": "docs-x", "baseRefName": "main", "headRefOid": "abc", "statusCheckRollup": []}));
    h.gh.lock().checks = Some(
        json!([{ "__typename": "CheckRun", "name": "build", "conclusion": "SUCCESS" }, { "__typename": "CheckRun", "name": "test", "status": "IN_PROGRESS" }]),
    );
}

#[tokio::test]
async fn a_pr_the_agent_waits_on_wakes_the_task_once_when_its_checks_finish() {
    let h = h();
    attach(&h);
    let a = h.ship.attach(&h.call, "t", URL, false).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(h.ship.wait_on("t", &a.pr).unwrap_or_else(|e| panic!("{e}")), "a check still runs: worth waiting on");
    assert_eq!(h.task("t").waits.len(), 1);
    // still running: no wake
    later(&h, 11_000);
    h.ship.poll(&h.call).await;
    assert!(wakes(&h).is_empty(), "{:?}", h.outs());
    // test fails: one wake, with its name
    h.gh.lock().checks = Some(
        json!([{ "__typename": "CheckRun", "name": "build", "conclusion": "SUCCESS" }, { "__typename": "CheckRun", "name": "test", "conclusion": "FAILURE" }]),
    );
    later(&h, 11_000);
    h.ship.poll(&h.call).await;
    let w = wakes(&h);
    assert_eq!(w.len(), 1, "{:?}", h.outs());
    assert!(w[0].starts_with("The checks you waited on failed on PR #9 (Docs): 1 passed, 1 failed."), "{}", w[0]);
    assert_eq!(h.task("t").waits, [] as [wisp_ship_api::PrWait; 0]);
    // over: never woken twice
    later(&h, 61_000);
    h.ship.poll(&h.call).await;
    assert_eq!(wakes(&h).len(), 1);
}

#[tokio::test]
async fn a_push_during_the_wait_gives_the_new_commits_checks_time_to_show() {
    let h = h();
    attach(&h);
    let a = h.ship.attach(&h.call, "t", URL, false).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(h.ship.wait_on("t", &a.pr).unwrap_or_else(|e| panic!("{e}")));
    // long into the wait a commit is pushed: GitHub lists none of its checks yet
    later(&h, 600_000);
    h.gh.lock().heads.insert("docs-x".into(), "def".into());
    h.gh.lock().checks = Some(json!([]));
    h.ship.poll(&h.call).await;
    assert!(wakes(&h).is_empty(), "its checks are on their way: {:?}", h.outs());
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "status": "QUEUED", "conclusion": "" }]));
    later(&h, 200_000);
    h.ship.poll(&h.call).await;
    assert!(wakes(&h).is_empty(), "queued isn't none: {:?}", h.outs());
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "conclusion": "SUCCESS" }]));
    later(&h, 11_000);
    h.ship.poll(&h.call).await;
    assert!(wakes(&h)[0].contains("1 passed"), "{:?}", h.outs());
}

#[tokio::test]
async fn an_attached_pr_nobody_waits_on_never_wakes_the_task() {
    let h = h();
    attach(&h);
    h.ship.attach(&h.call, "t", URL, false).await.unwrap_or_else(|e| panic!("{e}"));
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "conclusion": "FAILURE" }]));
    later(&h, 61_000);
    h.ship.poll(&h.call).await;
    assert!(wakes(&h).is_empty(), "the agent didn't ask: {:?}", h.outs());
}

#[tokio::test]
async fn waiting_on_finished_checks_waits_for_nothing_and_detaching_drops_the_wait() {
    let h = h();
    attach(&h);
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "conclusion": "SUCCESS" }]));
    let a = h.ship.attach(&h.call, "t", URL, false).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(!h.ship.wait_on("t", &a.pr).unwrap_or_else(|e| panic!("{e}")));
    assert_eq!(h.task("t").waits, [] as [wisp_ship_api::PrWait; 0]);
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "status": "IN_PROGRESS" }]));
    later(&h, 11_000);
    h.ship.poll(&h.call).await;
    let pr = h.task("t").prs[0].pr.clone();
    assert!(h.ship.wait_on("t", &pr).unwrap_or_else(|e| panic!("{e}")));
    h.ship.attach(&h.call, "t", URL, true).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(h.task("t").waits.is_empty(), "detached: nothing left to wait on");
}
