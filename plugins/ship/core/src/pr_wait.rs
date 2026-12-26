//! An agent waiting on a PR's checks (`wisp_pr` with `wait`): when the wait is over and what the agent is told
//! then. The agent asks; nothing waits unasked.

use std::fmt::Write as _;

use wisp_ship_api::{PrSummary, PrWait, ShipTask};

use crate::follow::CHECKS_GRACE_MS;

/// Every PR the task follows: its repos' and those attached.
pub fn prs(task: &ShipTask) -> impl Iterator<Item = &PrSummary> {
    task.repos.iter().filter_map(|r| r.pr.as_ref()).chain(task.prs.iter().map(|x| &x.pr))
}

/// The PR a wait is on, as last read.
pub fn pr_of<'a>(task: &'a ShipTask, w: &PrWait) -> Option<&'a PrSummary> {
    prs(task).find(|p| p.url == w.url)
}

/// Over: the PR merged or closed, its checks all finished, or none showed within the grace (a repo with no CI).
pub fn over(pr: &PrSummary, since: i64, now: i64) -> bool {
    if !pr.is_open() {
        return true;
    }
    let c = pr.checks;
    if c.pass + c.fail + c.pending == 0 {
        return now - since >= CHECKS_GRACE_MS;
    }
    c.pending == 0 && !pr.waiting_checks
}

/// Starts waiting on `pr` (once per PR). False when there's nothing to wait for: its checks already finished.
pub fn add(task: &mut ShipTask, pr: &PrSummary, now: i64) -> bool {
    let started = pr.checks.pass + pr.checks.fail + pr.checks.pending > 0;
    if !pr.is_open() || (started && over(pr, now, now)) {
        return false;
    }
    if !task.waits.iter().any(|w| w.url == pr.url) {
        task.waits.push(PrWait { url: pr.url.clone(), number: pr.number, head: pr.head.clone(), since: now });
    }
    true
}

/// Stops waiting on the PR at `url`.
pub fn drop(task: &mut ShipTask, url: &str) {
    task.waits.retain(|w| w.url != url);
}

/// Takes the waits that are over at `now`, with their PRs as read. A wait whose PR the task no longer follows
/// is dropped. A new commit starts the grace again: GitHub lists none of its checks for a few seconds.
pub fn take_over(task: &mut ShipTask, now: i64) -> Vec<PrSummary> {
    let mut done = Vec::new();
    let mut keep = Vec::new();
    for mut w in std::mem::take(&mut task.waits) {
        let pr = pr_of(task, &w);
        if let Some(p) = pr.filter(|p| p.head != w.head) {
            w.head.clone_from(&p.head);
            w.since = now;
        }
        match pr {
            Some(p) if over(p, w.since, now) => done.push(p.clone()),
            Some(_) => keep.push(w),
            None => {}
        }
    }
    task.waits = keep;
    done
}

/// What the PR's checks came to, in a few words: "12 passed, 1 failed".
pub fn tally(pr: &PrSummary) -> String {
    let c = pr.checks;
    let mut parts = Vec::new();
    if c.pass > 0 {
        parts.push(format!("{} passed", c.pass));
    }
    if c.fail > 0 {
        parts.push(format!("{} failed", c.fail));
    }
    if c.pending > 0 {
        parts.push(format!("{} still running", c.pending));
    }
    parts.join(", ")
}

/// The follow-up that wakes the agent: each PR it waited on, how its checks ended, the failed ones by name.
pub fn wake_text(ended: &[(PrSummary, Vec<String>)]) -> String {
    let mut out = String::new();
    for (pr, failed) in ended {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let head = format!("PR #{} ({})", pr.number, pr.title);
        if pr.is_merged() {
            let _ = write!(out, "{head} was merged while you waited on its checks. {}", pr.url);
            continue;
        }
        if !pr.is_open() {
            let _ = write!(out, "{head} was closed while you waited on its checks. {}", pr.url);
            continue;
        }
        let c = pr.checks;
        if c.pass + c.fail + c.pending == 0 {
            let _ = write!(out, "{head} has no checks: none showed up, so its repo likely runs no CI on it. {}", pr.url);
            continue;
        }
        let verdict = if c.fail > 0 { "failed" } else { "passed" };
        let _ = write!(out, "The checks you waited on {verdict} on {head}: {}. {}", tally(pr), pr.url);
        if !failed.is_empty() {
            let _ = write!(out, "\nFailed: {}.", failed.join(", "));
        }
        if c.fail > 0 {
            let _ = write!(out, " `gh pr checks {}` lists them, `gh run view --log-failed` shows why.", pr.number);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use wisp_ship_api::{AttachedPr, Checks};

    use super::*;

    fn pr(pass: u32, fail: u32, pending: u32) -> PrSummary {
        PrSummary {
            number: 7,
            url: "https://github.com/o/r/pull/7".into(),
            title: "Fix it".into(),
            state: "OPEN".into(),
            checks: Checks { pass, fail, pending },
            ..PrSummary::default()
        }
    }

    fn task_with(p: PrSummary) -> ShipTask {
        ShipTask { session: "t".into(), prs: vec![AttachedPr { repo: "o/r".into(), pr: p, steward: None }], ..ShipTask::default() }
    }

    #[test]
    fn a_wait_is_over_when_every_check_finished_or_the_pr_merged_or_closed() {
        assert!(!over(&pr(3, 0, 2), 0, 1_000));
        assert!(over(&pr(3, 1, 0), 0, 1_000));
        assert!(!over(&PrSummary { waiting_checks: true, ..pr(3, 0, 0) }, 0, 1_000), "a new head's checks are on their way");
        assert!(over(&PrSummary { state: "MERGED".into(), ..pr(0, 0, 4) }, 0, 1_000));
        assert!(over(&PrSummary { state: "CLOSED".into(), ..pr(0, 0, 4) }, 0, 1_000));
    }

    #[test]
    fn no_checks_yet_is_not_passed_until_the_grace_runs_out() {
        assert!(!over(&pr(0, 0, 0), 1_000, 1_000 + CHECKS_GRACE_MS - 1));
        assert!(over(&pr(0, 0, 0), 1_000, 1_000 + CHECKS_GRACE_MS));
    }

    #[test]
    fn asking_to_wait_on_finished_checks_waits_for_nothing_and_asking_twice_waits_once() {
        let mut t = task_with(pr(5, 0, 0));
        assert!(!add(&mut t, &pr(5, 0, 0), 10));
        assert!(t.waits.is_empty());
        let running = pr(2, 0, 3);
        assert!(add(&mut t, &running, 10));
        assert!(add(&mut t, &running, 20));
        assert_eq!(t.waits, vec![PrWait { url: running.url.clone(), number: 7, head: running.head.clone(), since: 10 }]);
        assert!(add(&mut t, &pr(0, 0, 0), 30), "just pushed, no checks listed yet: worth waiting on");
    }

    #[test]
    fn take_over_hands_back_finished_prs_keeps_running_ones_and_drops_unfollowed_ones() {
        let mut t = task_with(pr(2, 0, 3));
        t.waits = vec![
            PrWait { url: "https://github.com/o/r/pull/7".into(), number: 7, head: String::new(), since: 0 },
            PrWait { url: "https://github.com/o/r/pull/99".into(), number: 99, head: String::new(), since: 0 },
        ];
        assert!(take_over(&mut t, 1_000).is_empty());
        assert_eq!(t.waits.len(), 1, "#99 isn't followed any more");
        t.prs[0].pr.checks = Checks { pass: 4, fail: 1, pending: 0 };
        let done = take_over(&mut t, 2_000);
        assert_eq!(done.len(), 1);
        assert!(t.waits.is_empty());
    }

    #[test]
    fn the_wake_names_the_pr_its_tally_and_the_failed_checks() {
        let text = wake_text(&[(pr(11, 1, 0), vec!["rust (ubuntu-latest)".into()])]);
        assert!(text.starts_with("The checks you waited on failed on PR #7 (Fix it): 11 passed, 1 failed."), "{text}");
        assert!(text.contains("Failed: rust (ubuntu-latest)."), "{text}");
        assert!(text.contains("gh pr checks 7"), "{text}");
        let green = wake_text(&[(pr(12, 0, 0), vec![])]);
        assert!(green.starts_with("The checks you waited on passed on PR #7 (Fix it): 12 passed."), "{green}");
        let merged = wake_text(&[(PrSummary { state: "MERGED".into(), ..pr(12, 0, 0) }, vec![])]);
        assert!(merged.contains("was merged while you waited"), "{merged}");
    }
}
