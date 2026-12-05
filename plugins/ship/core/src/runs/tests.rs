use serde_json::json;

use super::*;

fn gh(status: &str, conclusion: &str) -> Value {
    json!({
        "databaseId": 4_821_000_u64, "number": 4821, "attempt": 1, "workflowName": "Release", "displayTitle": "chore: release 2.4.0 (#1360)",
        "event": "push", "headBranch": "main", "headSha": "a1b2c3d4e5f6", "url": "https://github.com/WispAgents/wisp/actions/runs/4821000",
        "status": status, "conclusion": conclusion,
        "createdAt": "2026-12-05T10:00:00Z", "startedAt": "2026-12-05T10:00:05Z", "updatedAt": "2026-12-05T10:06:45Z",
        "jobs": [
            { "databaseId": 1, "name": "build", "status": "completed", "conclusion": "success", "url": "https://github.com/WispAgents/wisp/actions/runs/4821000/job/1", "steps": [] },
            { "databaseId": 2, "name": "test (22)", "status": "completed", "conclusion": "success", "steps": [] },
            { "databaseId": 3, "name": "publish-npm", "status": "completed", "conclusion": if conclusion.is_empty() { "" } else { "failure" },
              "steps": [ { "name": "Checkout", "conclusion": "success" }, { "name": "npm publish", "conclusion": "failure" } ] },
            { "databaseId": 4, "name": "tap", "status": if conclusion.is_empty() { "queued" } else { "completed" }, "conclusion": if conclusion.is_empty() { "" } else { "skipped" } }
        ]
    })
}

const NOW: i64 = 1_796_000_000_000;

#[test]
fn a_run_reads_from_gh_with_its_jobs_and_first_failed_step() {
    let r = run_of(&gh("COMPLETED", "FAILURE"), "", NOW);
    assert_eq!((r.repo.as_str(), r.id, r.number, r.attempt), ("WispAgents/wisp", 4_821_000, 4821, 1));
    assert_eq!((r.status.as_str(), r.conclusion.as_str()), ("completed", "failure"), "gh's upper case is lowered");
    assert_eq!(r.jobs.len(), 4);
    assert_eq!(r.jobs[1].name, "test (22)", "a matrix job's name is kept whole");
    assert_eq!(r.jobs[2].failed_step, "npm publish");
    assert_eq!(tone(&r), "fail");
    assert_eq!(label(&r), "Release #4821");
}

#[test]
fn a_huge_matrix_keeps_its_first_jobs() {
    let mut j = gh("in_progress", "");
    j["jobs"] = Value::Array((0..100).map(|i| json!({ "databaseId": i, "name": format!("shard {i}"), "status": "queued" })).collect());
    assert_eq!(run_of(&j, "a/b", NOW).jobs.len(), MAX_JOBS);
}

#[test]
fn refs_come_as_links_with_tails_repo_hash_id_or_a_bare_id() {
    let want = RunRef { repo: "a/b".into(), id: 7 };
    for s in [
        "https://github.com/a/b/actions/runs/7",
        "https://github.com/a/b/actions/runs/7/job/9",
        "github.com/a/b/actions/runs/7/attempts/2",
        "a/b#7",
    ] {
        assert_eq!(parse_ref(s, "").as_ref(), Some(&want), "{s}");
    }
    assert_eq!(parse_ref("7", "a/b"), Some(want.clone()));
    assert_eq!(parse_ref("#7", "a/b"), Some(want));
    for bad in
        ["", "0", "7", "a/b#x", "https://github.com/a/b/pull/7", "https://github.com/a/b/actions/workflows/x.yml", "a/b/c#7", "../b#7"]
    {
        assert_eq!(parse_ref(bad, ""), None, "{bad}");
    }
    assert_eq!(RunRef { repo: "a/b".into(), id: 7 }.url(), "https://github.com/a/b/actions/runs/7");
}

#[test]
fn a_run_is_followed_once_ten_at_most_and_detached_by_id() {
    let mut t = ShipTask::default();
    let mut r = run_of(&gh("in_progress", ""), "", NOW);
    r.wake = true;
    attach(&mut t, r.clone()).unwrap();
    // the same run again (a pasted link of a run the agent attached): replaced, never twice, its wake as given now
    let mut again = r.clone();
    again.wake = false;
    again.status = "completed".into();
    attach(&mut t, again).unwrap();
    assert_eq!(t.runs.len(), 1);
    assert_eq!((t.runs[0].status.as_str(), t.runs[0].wake), ("completed", false));
    for i in 1..MAX_RUNS as u64 {
        attach(&mut t, AttachedRun { repo: "a/b".into(), id: i, ..AttachedRun::default() }).unwrap();
    }
    let eleventh = attach(&mut t, AttachedRun { repo: "a/b".into(), id: 99, ..AttachedRun::default() });
    assert!(eleventh.unwrap_err().message().contains("already follows 10 runs"));
    let gone = detach(&mut t, &RunRef { repo: "WispAgents/wisp".into(), id: 4_821_000 }).unwrap();
    assert_eq!(gone.number, 4821);
    assert!(detach(&mut t, &RunRef { repo: "a/b".into(), id: 12345 }).is_err(), "a run it doesn't have");
}

#[test]
fn a_fresh_read_keeps_what_wisp_decided() {
    let mut prev = run_of(&gh("in_progress", ""), "", NOW - 60_000);
    prev.wake = true;
    prev.woke = 1;
    let fresh = refreshed(&prev, run_of(&gh("completed", "success"), "", NOW));
    assert!(fresh.wake && fresh.woke == 1 && fresh.attached_at == NOW - 60_000 && fresh.checked_at == NOW);
}

#[test]
fn unfinished_runs_are_read_every_15s_then_every_minute_and_never_once_ended() {
    let mut r = run_of(&gh("in_progress", ""), "", NOW);
    let started = parse_ms(&r.started_at).unwrap();
    r.checked_at = started;
    assert!(!due(&r, started + 10_000, 1));
    assert!(due(&r, started + 15_000, 1));
    // ten minutes in: once a minute
    r.checked_at = started + SLOW_AFTER_MS;
    assert!(!due(&r, started + SLOW_AFTER_MS + 30_000, 1));
    assert!(due(&r, started + SLOW_AFTER_MS + 60_000, 1));
    // many runs at once: stretched so the reads stay under the hourly cap
    assert_eq!(interval(&r, started + 1_000, 50), 120_000);
    r.status = "completed".into();
    assert!(!due(&r, started + 99 * 60_000, 1));
}

#[test]
fn a_run_wakes_the_task_once_per_attempt_and_only_with_waking_on() {
    let mut r = run_of(&gh("completed", "failure"), "", NOW);
    assert!(!wakes(&r), "waking off");
    r.wake = true;
    assert!(wakes(&r));
    r.woke = r.attempt;
    assert!(!wakes(&r), "this attempt already woke it");
    r.attempt = 2; // a re-run
    assert!(wakes(&r));
    r.status = "in_progress".into();
    assert!(!wakes(&r), "not before it ends");
}

#[test]
fn every_ending_has_its_tone_and_words() {
    let mut r = AttachedRun { status: "completed".into(), ..AttachedRun::default() };
    for (c, t, w) in [
        ("success", "pass", "passed"),
        ("failure", "fail", "failed"),
        ("timed_out", "fail", "timed out"),
        ("cancelled", "neutral", "was cancelled"),
        ("skipped", "neutral", "was skipped"),
        ("action_required", "fail", "needs someone to approve it"),
    ] {
        r.conclusion = c.into();
        assert_eq!((tone(&r), outcome(&r)), (t, w), "{c}");
    }
    r.status = "queued".into();
    assert_eq!((tone(&r), state_line(&r, NOW).as_str()), ("pending", "queued"));
}

#[test]
fn the_state_line_counts_jobs_and_says_how_long() {
    let running = run_of(&gh("in_progress", ""), "", NOW);
    assert_eq!(state_line(&running, NOW), "running, 3 of 4 jobs done");
    let ended = run_of(&gh("completed", "failure"), "", NOW);
    assert_eq!(state_line(&ended, NOW), "failed after 6m 40s");
    assert_eq!((span(45_000), span(3_720_000)), ("45s".to_owned(), "1h 2m".to_owned()));
}

#[test]
fn the_agent_is_told_to_end_its_turn_only_when_it_will_be_woken() {
    let mut r = run_of(&gh("in_progress", ""), "", NOW);
    r.wake = true;
    assert!(attach_text(&r, NOW).contains("End your turn"));
    r.wake = false;
    assert!(!attach_text(&r, NOW).contains("End your turn"));
    let done = run_of(&gh("completed", "success"), "", NOW);
    assert!(attach_text(&done, NOW).contains("already ended"));
}

#[test]
fn the_wake_names_the_failed_step_the_passed_jobs_and_the_log_tail() {
    let r = run_of(&gh("completed", "failure"), "", NOW);
    let text = wake_text(&[(r, vec![(3, "npm error code E403\n".into()), (1, "   ".into())])], NOW);
    assert!(text.starts_with("GitHub run finished: **Release #4821** on `main` (`a1b2c3d`) **failed** after 6m 40s."), "{text}");
    assert!(text.contains("Failed: `publish-npm` → step `npm publish`. Passed: build, test (22)."), "{text}");
    assert!(text.contains("The end of `publish-npm`'s log:\n```\nnpm error code E403\n```"), "{text}");
    assert!(!text.contains("`build`'s log"), "an empty log adds nothing");
    let ok = run_of(&gh("completed", "success"), "", NOW);
    let two = wake_text(&[(ok.clone(), vec![]), (ok, vec![])], NOW);
    assert_eq!(two.matches("GitHub run finished").count(), 2, "runs ending together go in one follow-up");
}
