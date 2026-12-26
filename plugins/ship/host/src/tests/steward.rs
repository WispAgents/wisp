//! ADR-0132's Steward end to end on the fake git and gh: a red check goes back to the task with its log and the fix
//! is pushed, then green; a check that fails on the base too sends nothing; a thread is sent once; a pass with no
//! change stops; `review` sends another vendor's high findings; off clears it.

use std::sync::Arc;

use serde_json::json;
use wisp_review_api::{Finding, Pick, ReviewView, Severity, Status};

use super::{H, h};
use crate::follow::TurnEnd;
use crate::steward::ReviewSaid;

const JOB: &str = "https://github.com/acme/repo/actions/runs/11/job/22";

async fn shipped(h: &H) -> wisp_ship_api::Worktree {
    let wts = h.track("t", &[("repo", None)]);
    h.dirty(&wts[0], 1);
    h.ship.ship_all(&h.call, "t", "feat: x", "", false).await.unwrap_or_else(|e| panic!("{e}"));
    h.dirty(&wts[0], 0);
    wts[0].clone()
}

fn red(h: &H) {
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "conclusion": "FAILURE", "detailsUrl": JOB }]));
    h.gh.lock().run_log = Some("2026-11-26T10:00:00.0000000Z error: expected 3, got 4\n".into());
}

/// The PR's CI ran and passed (GitHub lists its checks a few seconds after a push; before that it waits).
fn ci_passed(h: &H) {
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "conclusion": "SUCCESS" }]));
}

fn steward(h: &H) -> wisp_ship_api::Steward {
    h.task("t").steward.unwrap_or_default()
}

#[tokio::test]
async fn a_red_check_goes_back_with_its_log_then_the_fix_is_pushed_then_green() {
    let h = h();
    let wt = shipped(&h).await;
    red(&h);
    h.ship.set_steward("t", "fix").unwrap_or_else(|e| panic!("{e}"));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    let ups = h.follow_ups("t");
    assert_eq!(ups.len(), 1, "one pass");
    assert!(
        ups[0].contains("## Failing checks") && ups[0].contains("error: expected 3, got 4") && ups[0].contains("Don't push"),
        "{}",
        ups[0]
    );
    assert_eq!((steward(&h).step.as_str(), steward(&h).passes.checks), ("fixing", 1));
    // a second refresh while the pass runs sends nothing more
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.follow_ups("t").len(), 1);
    // the turn fixed it: wisp pushes
    h.dirty(&wt, 1);
    h.ship.finish_steward(&h.call, "t", &TurnEnd::default()).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(steward(&h).step, "watching");
    assert!(h.task("t").shipping.is_none());
    assert!(h.git.lock().log.iter().any(|l| l.starts_with("push")), "{:?}", h.git.lock().log);
    // CI passes on the new head: green, nothing merged
    h.dirty(&wt, 0);
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "conclusion": "SUCCESS" }]));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(steward(&h).step, "green");
    assert_eq!(h.gh.calls("merge").len(), 0, "the Steward never merges");
}

#[tokio::test]
async fn a_check_that_fails_on_the_base_too_sends_nothing() {
    let h = h();
    shipped(&h).await;
    red(&h);
    h.gh.lock().base_runs = json!({ "check_runs": [{ "conclusion": "failure" }] });
    h.ship.set_steward("t", "fix").unwrap_or_else(|e| panic!("{e}"));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.follow_ups("t").len(), 0, "nothing sent: it fails on the base too");
    let s = steward(&h);
    assert_eq!(s.step, "stopped");
    assert!(s.why.unwrap_or_default().contains("fails on `main` too"));
}

#[tokio::test]
async fn a_thread_is_sent_once_and_a_pass_with_no_change_stops() {
    let h = h();
    shipped(&h).await;
    h.gh.lock().threads = json!({ "data": { "repository": { "pullRequest": { "reviewThreads": { "nodes": [
        { "id": "T1", "isResolved": false, "isOutdated": false, "path": "src/a.rs", "line": 4, "comments": { "nodes": [
            { "author": { "login": "ana", "__typename": "User" }, "body": "This leaks the handle.", "createdAt": "t1" } ] } } ] } } } } });
    ci_passed(&h);
    h.ship.set_steward("t", "fix").unwrap_or_else(|e| panic!("{e}"));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    let ups = h.follow_ups("t");
    assert_eq!(ups.len(), 1);
    assert!(ups[0].contains("src/a.rs:4") && ups[0].contains("> This leaks the handle."), "{}", ups[0]);
    // the agent only answered: nothing to push, the Steward says so and stops
    h.ship.finish_steward(&h.call, "t", &TurnEnd::default()).await.unwrap_or_else(|e| panic!("{e}"));
    let s = steward(&h);
    assert_eq!(s.step, "stopped");
    assert!(s.why.unwrap_or_default().contains("without a change"));
}

#[tokio::test]
async fn with_review_another_vendors_high_findings_go_back_and_medium_ones_dont() {
    let h = h();
    shipped(&h).await;
    let head = h.task("t").pr().map(|p| p.head.clone()).unwrap_or_default();
    let view = |findings: Vec<Finding>| ReviewView {
        status: Status::Done,
        head: head.clone(),
        current: true,
        by: Some(Pick { agent: "codex".into(), model: "gpt-6.2".into() }),
        findings,
        ..ReviewView::default()
    };
    let finding = |severity, text: &str| Finding {
        severity,
        file: Some("src/b.rs".into()),
        line: Some(9),
        text: text.into(),
        constraint: None,
        rule: None,
        unasked: false,
    };
    let said =
        Arc::new(std::sync::Mutex::new(ReviewSaid { view: Some(view(vec![finding(Severity::Medium, "naming")])), why: String::new() }));
    let s2 = said.clone();
    h.ship.set_review_port(Arc::new(move |_c, _id, _head| {
        let s = s2.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        Box::pin(async move { s })
    }));
    ci_passed(&h);
    h.ship.set_steward("t", "review").unwrap_or_else(|e| panic!("{e}"));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.follow_ups("t").len(), 0, "a medium finding stays on the review card");
    assert_eq!((steward(&h).step.as_str(), steward(&h).reviewer.as_deref()), ("green", Some("codex · gpt-6.2")));
    // a new head, and this time a high finding
    h.ship.set_steward("t", "off").unwrap_or_else(|e| panic!("{e}"));
    assert!(h.task("t").steward.is_none(), "off clears it");
    said.lock().unwrap_or_else(std::sync::PoisonError::into_inner).view = Some(view(vec![finding(Severity::High, "drops the error")]));
    h.ship.set_steward("t", "review").unwrap_or_else(|e| panic!("{e}"));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    let ups = h.follow_ups("t");
    assert_eq!(ups.len(), 1);
    assert!(ups[0].contains("src/b.rs:9: drops the error"), "{}", ups[0]);
}

// TRY-36: a change nobody asked for goes back unless the reviewer called it low; it stays marked for its own section
#[test]
fn review_read_sends_back_high_and_unasked_findings_but_not_low_unasked_ones() {
    let f = |severity, text: &str, unasked| Finding {
        severity,
        file: None,
        line: None,
        text: text.into(),
        constraint: None,
        rule: None,
        unasked,
    };
    let said = ReviewSaid {
        view: Some(ReviewView {
            status: Status::Done,
            head: "h1".into(),
            current: true,
            findings: vec![
                f(Severity::High, "bug", false),
                f(Severity::Medium, "renamed helpers", true),
                f(Severity::Low, "reflowed a comment", true),
                f(Severity::Medium, "naming", false),
            ],
            ..ReviewView::default()
        }),
        why: String::new(),
    };
    let wisp_ship_core::steward::ReviewRead::Done { high, .. } = crate::steward::review_read(&said, "h1") else { panic!("done") };
    let got: Vec<(&str, bool)> = high.iter().map(|x| (x.text.as_str(), x.unasked)).collect();
    assert_eq!(got, [("bug", false), ("renamed helpers", true)]);
}

#[tokio::test]
async fn an_unknown_mode_is_refused() {
    let h = h();
    shipped(&h).await;
    assert!(h.ship.set_steward("t", "sometimes").is_err());
}

#[tokio::test]
async fn a_pr_just_opened_with_no_checks_listed_waits_and_the_steward_does_not_say_green() {
    // PR #996: read the second it opened, GitHub listed no checks; the card showed passed and the Steward green
    let h = h();
    shipped(&h).await;
    h.ship.set_steward("t", "fix").unwrap_or_else(|e| panic!("{e}"));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    assert!(h.task("t").pr().is_some_and(|p| p.waiting_checks), "no checks yet after the push: waiting for them");
    assert_eq!(steward(&h).step, "watching", "nothing ran yet: not green");
    // GitHub lists them running: still not green
    h.gh.lock().checks = Some(json!([{ "__typename": "CheckRun", "name": "test", "status": "IN_PROGRESS" }]));
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    let pr = h.task("t").pr().cloned().unwrap_or_default();
    assert!(!pr.waiting_checks && pr.checks.pending == 1, "{pr:?}");
    assert_eq!(steward(&h).step, "watching");
    // they pass: now green
    ci_passed(&h);
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(steward(&h).step, "green");
}

const DOCS: &str = "https://github.com/acme/docs/pull/9";

/// A PR its agent opened from another folder: attached, not the task's own branch's.
async fn elsewhere(h: &H) {
    h.track("t", &[("repo", None)]);
    h.gh.add_pr(json!({ "number": 9, "url": DOCS, "title": "Docs", "state": "OPEN", "isDraft": false, "headRefName": "docs-x", "baseRefName": "main", "headRefOid": "aaa" }));
    h.ship.attach(&h.call, "t", DOCS, false).await.unwrap_or_else(|e| panic!("{e}"));
    later(h);
}

/// Long enough since the last push for GitHub to show it.
fn later(h: &H) {
    h.ship.tasks.update("t", |t| t.pushed_at = 0);
}

fn at_docs(h: &H) -> wisp_ship_api::Steward {
    h.task("t").prs[0].steward.clone().unwrap_or_default()
}

async fn look(h: &H) {
    h.ship.refresh(&h.call, "t").await.unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test]
async fn a_pr_from_another_folder_is_fixed_again_and_again_until_green_and_its_agent_pushes() {
    let h = h();
    elsewhere(&h).await;
    red(&h);
    h.ship.set_steward_on("t", "#9", "fix").unwrap_or_else(|e| panic!("{e}"));
    look(&h).await;
    look(&h).await;
    let ups = h.follow_ups("t");
    assert_eq!(ups.len(), 1, "one pass at a time");
    assert!(
        ups[0].contains("`docs-x`") && ups[0].contains("push to that branch yourself") && !ups[0].contains("wisp pushes"),
        "{}",
        ups[0]
    );
    // its agent pushed: another check fails, so it goes back a second time
    h.ship.finish_steward(&h.call, "t", &TurnEnd::default()).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(!h.git.lock().log.iter().any(|l| l.starts_with("push")), "wisp doesn't push a branch that isn't the task's");
    h.gh.lock().prs.get_mut(&9).unwrap_or_else(|| panic!("no PR"))["headRefOid"] = json!("bbb");
    h.gh.lock().run_log = Some("error: missing link in README\n".into());
    later(&h);
    look(&h).await;
    assert_eq!((h.follow_ups("t").len(), at_docs(&h).passes.checks), (2, 2));
    h.ship.finish_steward(&h.call, "t", &TurnEnd::default()).await.unwrap_or_else(|e| panic!("{e}"));
    h.gh.lock().prs.get_mut(&9).unwrap_or_else(|| panic!("no PR"))["headRefOid"] = json!("ccc");
    ci_passed(&h);
    later(&h);
    look(&h).await;
    assert_eq!(at_docs(&h).step, "green");
    assert_eq!(h.gh.calls("merge").len(), 0, "never merges");
    // a push after that breaks it: it's still kept
    h.gh.lock().prs.get_mut(&9).unwrap_or_else(|| panic!("no PR"))["headRefOid"] = json!("ddd");
    red(&h);
    h.gh.lock().run_log = Some("error: a third thing\n".into());
    look(&h).await;
    assert_eq!(h.follow_ups("t").len(), 3);
}

#[tokio::test]
async fn an_agent_that_did_not_push_or_that_waits_itself_is_left_alone() {
    let h = h();
    elsewhere(&h).await;
    red(&h);
    h.ship.set_steward_on("t", DOCS, "fix").unwrap_or_else(|e| panic!("{e}"));
    // its agent asked to hear of these checks: two of us would answer the same failure
    h.ship
        .tasks
        .update("t", |t| t.waits = vec![wisp_ship_api::PrWait { url: DOCS.into(), number: 9, head: String::new(), since: i64::MAX }]);
    h.ship.steward_look_attached("t").await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.follow_ups("t").len(), 0);
    h.ship.tasks.update("t", |t| t.waits.clear());
    look(&h).await;
    assert_eq!(h.follow_ups("t").len(), 1);
    // the turn ends with nothing pushed
    h.ship.finish_steward(&h.call, "t", &TurnEnd::default()).await.unwrap_or_else(|e| panic!("{e}"));
    look(&h).await;
    assert_eq!(at_docs(&h).step, "watching", "GitHub may not show a push yet");
    later(&h);
    look(&h).await;
    assert_eq!((at_docs(&h).step.as_str(), h.follow_ups("t").len()), ("stopped", 1));
    assert!(at_docs(&h).why.unwrap_or_default().contains("without pushing"));
}

#[tokio::test]
async fn a_conflict_on_an_attached_pr_goes_back_too_and_unknown_prs_are_refused() {
    let h = h();
    elsewhere(&h).await;
    ci_passed(&h);
    h.gh.lock().mergeable = Some("CONFLICTING".into());
    h.ship.set_steward_on("t", "", "fix").unwrap_or_else(|e| panic!("{e}"));
    look(&h).await;
    assert!(h.follow_ups("t")[0].contains("merge `origin/main` into its branch"), "{:?}", h.follow_ups("t"));
    assert_eq!(at_docs(&h).passes.conflicts, 1);
    assert!(h.ship.set_steward_on("t", "#77", "fix").is_err());
    h.ship.set_steward_on("t", "9", "off").unwrap_or_else(|e| panic!("{e}"));
    assert!(h.task("t").prs[0].steward.is_none());
}

#[tokio::test]
async fn the_setting_covers_a_new_pr_of_yours_and_nobody_elses() {
    let h = h();
    elsewhere(&h).await;
    let pr = h.task("t").prs[0].pr.clone();
    let mine = |yes: bool| json!({ "data": { "repository": { "pullRequest": { "viewerDidAuthor": yes } } } });
    h.gh.lock().threads = mine(false);
    assert!(!h.ship.steward_new("t", &pr, false, Some("fix")).await.unwrap_or(true), "somebody else's");
    h.gh.lock().threads = mine(true);
    assert!(!h.ship.steward_new("t", &pr, false, Some("off")).await.unwrap_or(true), "the setting is off");
    assert!(!h.ship.steward_new("t", &pr, true, Some("fix")).await.unwrap_or(true), "followed before: your choice stands");
    assert!(h.ship.steward_new("t", &pr, false, Some("fix")).await.unwrap_or(false));
    assert_eq!(at_docs(&h).mode, "fix");
}
