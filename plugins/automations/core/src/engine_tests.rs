#![allow(clippy::unwrap_used, clippy::assert_is_empty)]

use serde_json::json;
use wisp_automations_api::{Budget, TriggerEvent, TriggerSpec, When};

use super::*;

fn ev(key: &str) -> TriggerEvent {
    TriggerEvent {
        on: "pr.opened".into(),
        key: key.into(),
        at: 0,
        payload: json!({ "branch": "main", "project": "/w/api" }),
        summary: format!("PR {key}"),
        ..TriggerEvent::default()
    }
}

fn spec() -> TriggerSpec {
    TriggerSpec { on: "pr.opened".into(), prompt: "review {event.summary}".into(), ..TriggerSpec::default() }
}

fn w(now: i64) -> World {
    World { now, in_window: true, ..World::default() }
}

#[test]
fn same_event_key_fires_once() {
    let (s, mut st) = (spec(), State::default());
    assert!(matches!(admit("t", &s, &mut st, ev("1"), &w(0)), Decision::Start(_)));
    st.running.clear();
    assert_eq!(admit("t", &s, &mut st, ev("1"), &w(10)), Decision::Nothing, "a second poll of the same key");
    // across a restart: the seen set is the saved state
    let mut again: State = serde_json::from_value(serde_json::to_value(&st).unwrap()).unwrap();
    assert_eq!(admit("t", &s, &mut again, ev("1"), &w(20)), Decision::Nothing);
    // bounded
    for i in 0..(SEEN_MAX + 10) {
        again.running.clear();
        admit("t", &s, &mut again, ev(&format!("k{i}")), &w(30));
    }
    assert_eq!(again.seen.len(), SEEN_MAX);
}

#[test]
fn debounce_batches_ten_pushes_into_one_job() {
    let s = TriggerSpec { debounce: "10m".into(), ..spec() };
    let mut st = State::default();
    for i in 0..10 {
        assert!(matches!(admit("t", &s, &mut st, ev(&format!("push{i}")), &w(i * 1000)), Decision::Batched { due: 600_000 }));
    }
    assert_eq!(flush(&s, &mut st, &w(599_999)), None, "not before its window closes");
    let Some(Decision::Start(job)) = flush(&s, &mut st, &w(600_000)) else { panic!("one job") };
    assert_eq!(job.events.len(), 10);
    assert!(fill(&s.prompt, &job).contains("10 events:"));
    assert!(st.batch.is_empty() && flush(&s, &mut st, &w(700_000)).is_none());
}

fn running(st: &mut State) {
    st.running = vec!["s1".into()];
}

#[test]
fn concurrency_skip() {
    let (s, mut st) = (spec(), State::default());
    running(&mut st);
    assert_eq!(admit("t", &s, &mut st, ev("a"), &w(0)), Decision::Skipped("already running".into()));
}

#[test]
fn concurrency_queue() {
    let s = TriggerSpec { concurrency: "queue".into(), ..spec() };
    let mut st = State::default();
    running(&mut st);
    assert!(matches!(admit("t", &s, &mut st, ev("a"), &w(0)), Decision::Queued(_)));
    assert!(drain(&s, &mut st, &w(1)).is_empty(), "still running");
    ended(&s, &mut st, "s1", &Outcome::default(), 2);
    let d = drain(&s, &mut st, &w(3));
    assert!(matches!(d.as_slice(), [Decision::Start(j)] if j.events[0].key == "a"));
}

#[test]
fn concurrency_replace() {
    let s = TriggerSpec { concurrency: "replace".into(), ..spec() };
    let mut st = State::default();
    running(&mut st);
    let Decision::Replace { stop, job } = admit("t", &s, &mut st, ev("a"), &w(0)) else { panic!("replace") };
    assert_eq!((stop, job.events[0].key.as_str()), (vec!["s1".to_owned()], "a"));
}

#[test]
fn concurrency_parallel() {
    let s = TriggerSpec { concurrency: "parallel:2".into(), ..spec() };
    let mut st = State::default();
    running(&mut st);
    assert!(matches!(admit("t", &s, &mut st, ev("a"), &w(0)), Decision::Start(_)));
    st.running.push("s2".into());
    assert!(matches!(admit("t", &s, &mut st, ev("b"), &w(1)), Decision::Queued(_)));
}

#[test]
fn rate_limit_holds_with_reason_never_drops() {
    let s = TriggerSpec { rate: "2/h".into(), concurrency: "parallel:9".into(), ..spec() };
    let mut st = State::default();
    assert!(matches!(admit("t", &s, &mut st, ev("1"), &w(0)), Decision::Start(_)));
    assert!(matches!(admit("t", &s, &mut st, ev("2"), &w(1000)), Decision::Start(_)));
    let Decision::Held(why) = admit("t", &s, &mut st, ev("3"), &w(2000)) else { panic!("held") };
    assert!(why.contains("rate 2/h"), "{why}");
    assert_eq!(st.queue.len(), 1, "kept, not dropped");
    assert!(drain(&s, &mut st, &w(10_000)).is_empty(), "the hour isn't up");
    let d = drain(&s, &mut st, &w(3_600_001));
    assert!(matches!(d.as_slice(), [Decision::Start(j)] if j.events[0].key == "3"));
}

#[test]
fn trigger_started_tasks_do_not_retrigger_themselves() {
    let (s, mut st) = (TriggerSpec { on: "task.finished".into(), ..spec() }, State::default());
    let mine = TriggerEvent { on: "task.finished".into(), by: Some("trigger:review".into()), ..ev("x") };
    assert!(matches!(admit("review", &s, &mut st, mine, &w(0)), Decision::Skipped(w) if w.contains("own task")));
    // another trigger's task is fine, until the chain is 3 deep
    let other = TriggerEvent { on: "task.finished".into(), by: Some("trigger:lint".into()), depth: 2, ..ev("y") };
    assert!(matches!(admit("review", &s, &mut st, other, &w(1)), Decision::Start(_)));
    st.running.clear();
    let deep = TriggerEvent { on: "task.finished".into(), by: Some("trigger:lint".into()), depth: 3, ..ev("z") };
    assert!(matches!(admit("review", &s, &mut st, deep, &w(2)), Decision::Skipped(w) if w.contains("loop")));
}

#[test]
fn a_pipeline_step_of_a_task_does_not_fire_its_trigger_again() {
    let (s, mut st) = (TriggerSpec { on: "task.finished".into(), ..spec() }, State::default());
    let task = TriggerEvent { on: "task.finished".into(), ..ev("task-1:turn-1") };
    assert!(matches!(admit("after", &s, &mut st, task, &w(0)), Decision::Start(_)));
    // the trigger's own run ended before the review did: no "already running" to hide a second fire
    st.running.clear();
    let review = TriggerEvent { on: "task.finished".into(), by: Some("pipeline:default".into()), ..ev("review-1:turn-1") };
    assert!(matches!(admit("after", &s, &mut st, review, &w(1)), Decision::Skipped(w) if w.contains("pipeline step")));
    assert_eq!(st.runs_total, 1, "one task, one fire");
}

#[test]
fn mention_in_chat_from_unknown_user_is_refused() {
    let chat = |user: &str| TriggerEvent {
        on: "chat.message".into(),
        key: format!("m-{user}"),
        payload: json!({ "user": user, "text": "@ada deploy please", "channel": "C1" }),
        ..TriggerEvent::default()
    };
    let s = TriggerSpec { on: "chat.message".into(), crew: "ada".into(), users: vec!["bo".into()], ..TriggerSpec::default() };
    let mut st = State::default();
    assert!(matches!(admit("t", &s, &mut st, chat("eve"), &w(0)), Decision::Skipped(w) if w.contains("users")));
    assert!(matches!(admit("t", &s, &mut st, chat("bo"), &w(1)), Decision::Start(_)));
    // no users at all: refused (an open channel says users: anyone)
    let open = TriggerSpec { users: Vec::new(), ..s.clone() };
    assert!(matches!(admit("t", &open, &mut State::default(), chat("eve"), &w(2)), Decision::Skipped(_)));
    let anyone = TriggerSpec { users: vec!["anyone".into()], ..s };
    assert!(matches!(admit("t", &anyone, &mut State::default(), chat("eve"), &w(3)), Decision::Start(_)));
}

#[test]
fn paused_member_queues_wakes_and_resume_drains_in_order() {
    let s = TriggerSpec { crew: "ada".into(), concurrency: "parallel:9".into(), ..spec() };
    let mut st = State::default();
    let paused = World { member_paused: true, ..w(0) };
    for k in ["1", "2", "3"] {
        assert!(matches!(admit("t", &s, &mut st, ev(k), &paused), Decision::Held(_)));
    }
    assert!(drain(&s, &mut st, &paused).is_empty(), "still paused");
    let d = drain(&s, &mut st, &w(10));
    let keys: Vec<String> =
        d.iter().filter_map(|x| if let Decision::Start(j) = x { Some(j.events[0].key.clone()) } else { None }).collect();
    assert_eq!(keys, ["1", "2", "3"]);
}

#[test]
fn member_quiet_answer_is_skipped_not_failed() {
    let (s, mut st) = (spec(), State::default());
    st.running = vec!["s1".into()];
    st.failures = 2;
    assert_eq!(ended(&s, &mut st, "s1", &Outcome { quiet: true, ..Outcome::default() }, 5), None);
    assert_eq!((st.failures, st.deliveries.back().unwrap().result.as_str()), (2, "skipped by member"));
}

#[test]
fn three_failures_pause_and_notify() {
    let s = TriggerSpec { cooldown: "1m".into(), ..spec() };
    let mut st = State::default();
    let failed = Outcome { failed: true, ..Outcome::default() };
    for i in 0..2 {
        st.running = vec![format!("s{i}")];
        assert_eq!(ended(&s, &mut st, &format!("s{i}"), &failed, i), None);
    }
    // a cooldown holds the next one
    assert!(matches!(admit("t", &s, &mut st, ev("a"), &w(10)), Decision::Held(w) if w.contains("cooling")));
    st.running = vec!["s9".into()];
    let why = ended(&s, &mut st, "s9", &failed, 100).unwrap();
    assert!(why.contains("3 failed runs"));
    assert_eq!(st.deliveries.back().map(|l| l.why.as_str()), Some("3 in a row"));
    assert!(matches!(admit("t", &s, &mut st, ev("b"), &w(200_000)), Decision::Skipped(w) if w.starts_with("paused")));
}

#[test]
fn poll_backoff_on_gh_rate_limit() {
    let every = 300_000;
    assert_eq!(next_poll(every, 0, 0, PollOutcome::Ok), (300_000, 0));
    // a rate limit waits for its reset, and isn't a failure
    assert_eq!(next_poll(every, 0, 2, PollOutcome::RateLimited { reset_at: 1_800_000 }), (1_800_000, 2));
    // an error backs off, doubling, at most an hour
    assert_eq!(next_poll(every, 0, 0, PollOutcome::Failed), (600_000, 1));
    assert_eq!(next_poll(every, 0, 5, PollOutcome::Failed).0, 3_600_000);
}

#[test]
fn approval_never_added_in_full_auto() {
    let s = TriggerSpec { approval: true, ..spec() };
    assert!(matches!(admit("t", &s, &mut State::default(), ev("a"), &w(0)), Decision::Awaiting(_)));
    let auto = World { full_auto: true, ..w(0) };
    assert!(matches!(admit("t", &s, &mut State::default(), ev("a"), &auto), Decision::Start(_)), "Full auto never asks");
}

#[test]
fn budget_guard_holds_triggered_run_over_daily_cap() {
    let s = TriggerSpec { budget: Some(Budget { per_day: Some(1.0), per_run: None }), concurrency: "parallel:9".into(), ..spec() };
    let mut st = State::default();
    let Decision::Start(_) = admit("t", &s, &mut st, ev("1"), &w(0)) else { panic!() };
    st.running = vec!["s1".into()];
    ended(&s, &mut st, "s1", &Outcome { cost: 1.2, ..Outcome::default() }, 10);
    let Decision::Held(why) = admit("t", &s, &mut st, ev("2"), &w(20)) else { panic!("held") };
    assert!(why.contains("budget"), "{why}");
    // the next day it goes
    let d = drain(&s, &mut st, &w(86_400_000 + 5));
    assert!(matches!(d.as_slice(), [Decision::Start(_)]));
}

#[test]
fn filters_if_and_windows() {
    let s = TriggerSpec { project: "/w/api".into(), cond: "event.payload.branch == 'main'".into(), ..spec() };
    let mut st = State::default();
    assert!(matches!(admit("t", &s, &mut st, ev("1"), &w(0)), Decision::Start(_)));
    let other = TriggerEvent { payload: json!({ "branch": "dev", "project": "/w/api" }), ..ev("2") };
    st.running.clear();
    assert_eq!(admit("t", &s, &mut st, other, &w(1)), Decision::Nothing);
    let elsewhere = TriggerEvent { payload: json!({ "branch": "main", "project": "/w/web" }), ..ev("3") };
    assert_eq!(admit("t", &s, &mut st, elsewhere, &w(2)), Decision::Nothing);
    let night = TriggerSpec { when: Some(When { hours: "9-17".into(), outside: "queue".into(), ..When::default() }), ..spec() };
    assert!(matches!(admit("t", &night, &mut State::default(), ev("4"), &World { in_window: false, ..w(0) }), Decision::Queued(_)));
    assert!(glob("pr.*", "pr.opened") && glob("*ed", "pr.opened") && !glob("pr.*", "issue.opened") && glob("a*b*c", "axxbyyc"));
}

#[test]
fn a_project_on_a_webhook_or_schedule_trigger_is_where_it_runs_not_a_filter() {
    for on in ["webhook", "schedule", "once", "manual", "chat.message"] {
        // a chat trigger names who may start it (anyone, here)
        let users = if on == "chat.message" { vec!["anyone".into()] } else { Vec::new() };
        let s = TriggerSpec { on: on.into(), project: "/w/api".into(), users, ..spec() };
        let e =
            TriggerEvent { on: on.into(), key: format!("{on}:1"), payload: json!({ "ref": "refs/heads/main" }), ..TriggerEvent::default() };
        assert!(matches!(admit("t", &s, &mut State::default(), e, &w(0)), Decision::Start(_)), "{on}");
    }
    // an explicit match on project still filters, and an event source's flat project too
    let s = TriggerSpec { on: "webhook".into(), filters: [("project".to_owned(), json!("/w/api"))].into_iter().collect(), ..spec() };
    let e = TriggerEvent { on: "webhook".into(), key: "w:2".into(), payload: json!({}), ..TriggerEvent::default() };
    assert_eq!(admit("t", &s, &mut State::default(), e, &w(0)), Decision::Nothing);
}

#[test]
fn crew_wake_cycles_are_found() {
    let reported = |member: &str| TriggerSpec {
        on: "crew.reported".into(),
        filters: [("member".to_owned(), json!(member))].into_iter().collect(),
        ..TriggerSpec::default()
    };
    let wakes = vec![("bo".to_owned(), reported("ada")), ("cy".to_owned(), reported("bo"))];
    assert_eq!(wake_cycle(&wake_edges(&wakes)), None);
    let mut looped = wakes;
    looped.push(("ada".to_owned(), reported("cy")));
    assert_eq!(wake_cycle(&wake_edges(&looped)), Some(vec!["ada".to_owned(), "bo".to_owned(), "cy".to_owned(), "ada".to_owned()]));
}

#[test]
fn test_dry_run_starts_nothing() {
    let s = TriggerSpec { rate: "2/h".into(), concurrency: "parallel:5".into(), ..spec() };
    let st = State::default();
    let tried = dry_run("t", &s, &st, vec![ev("1"), ev("2"), ev("3")], &w(0));
    let words: Vec<&str> = tried.iter().map(|t| word(&t.decision).0).collect();
    assert_eq!(words, ["started", "started", "held"], "the rate shows as it would");
    assert_eq!(tried[0].prompt, "review PR 1", "the template filled from the event");
    assert_eq!(st, State::default(), "the real state is untouched: no seen keys, no runs, no queue");
    // and the real trigger still fires on those keys afterwards
    let mut real = st;
    assert!(matches!(admit("t", &s, &mut real, ev("1"), &w(1)), Decision::Start(_)));
}

#[test]
fn source_plugin_off_marks_triggers_unavailable() {
    let owners = vec![("wisp.github".to_owned(), false)];
    let why = availability("ci.failed", &owners).unwrap();
    assert!(why.contains("wisp.github") && why.contains("off"), "{why}");
    assert_eq!(availability("ci.failed", &[("wisp.github".to_owned(), true)]), None);
    assert_eq!(availability("nobody.offers", &[]).as_deref(), Some("no plugin offers nobody.offers"));
    // an unavailable trigger stays listed (its state keeps it) and skips with why, without a failure
    let mut st = State { unavailable: Some(why.clone()), ..State::default() };
    assert_eq!(admit("t", &spec(), &mut st, ev("1"), &w(0)), Decision::Skipped(why));
    assert_eq!((st.failures, st.paused.is_none()), (0, true));
    // switched back on: it runs
    st.unavailable = availability("ci.failed", &[("wisp.github".to_owned(), true)]);
    assert!(matches!(admit("t", &spec(), &mut st, ev("2"), &w(1)), Decision::Start(_)));
}

#[test]
fn when_windows_read_days_and_hours() {
    let h = 3_600_000;
    let mon = 4 * 86_400_000; // 1970-01-05 was a Monday
    let office = When { days: vec!["mon-fri".into()], hours: "09:00-18:00".into(), ..When::default() };
    assert!(in_window(&office, mon + 10 * h));
    assert!(!in_window(&office, mon + 19 * h));
    assert!(!in_window(&office, mon - 14 * h), "Sunday 10:00");
    let night = When { days: vec!["fri".into()], hours: "22:00-06:00".into(), ..When::default() };
    let fri = mon + 4 * 86_400_000;
    assert!(in_window(&night, fri + 23 * h));
    assert!(in_window(&night, fri + 24 * h + 2 * h), "Saturday 02:00 belongs to Friday night");
    assert!(!in_window(&night, fri + 2 * h), "Friday 02:00 is Thursday's night");
}

#[test]
fn a_dotted_match_key_reads_into_the_payload_and_through_lists_v1_linear_label() {
    // v1 hooks.js linear: an issue created, optionally with a label (any of its labels, by name)
    let mut f = std::collections::BTreeMap::new();
    f.insert("type".to_owned(), json!("Issue"));
    f.insert("action".to_owned(), json!("create"));
    f.insert("data.labels.name".to_owned(), json!("wisp"));
    let s = TriggerSpec { on: "webhook".into(), filters: f, ..spec() };
    let body = |action: &str, labels: serde_json::Value| TriggerEvent {
        on: "webhook".into(),
        payload: json!({ "type": "Issue", "action": action, "data": { "title": "Crash on save", "labels": labels } }),
        ..ev("l")
    };
    assert!(filters_pass(&s, &body("create", json!([{ "name": "bug" }, { "name": "wisp" }]))), "one of its labels");
    assert!(!filters_pass(&s, &body("create", json!([{ "name": "bug" }]))), "not labelled");
    assert!(!filters_pass(&s, &body("create", json!([]))), "no labels");
    assert!(!filters_pass(&s, &body("update", json!([{ "name": "wisp" }]))), "an update, not an issue created");
    let none = TriggerEvent { on: "webhook".into(), payload: json!({ "type": "Issue", "action": "create" }), ..ev("n") };
    assert!(!filters_pass(&s, &none), "no data at all");
    let mut flat = std::collections::BTreeMap::new();
    flat.insert("repo.name".to_owned(), json!("wisp"));
    let s = TriggerSpec { on: "webhook".into(), filters: flat, ..spec() };
    let dotted = TriggerEvent { on: "webhook".into(), payload: json!({ "repo.name": "wisp" }), ..ev("d") };
    assert!(filters_pass(&s, &dotted), "a flat key with a dot in it still matches itself");
}

#[test]
fn a_chat_trigger_with_users_starts_nothing_for_someone_not_listed_and_reads_the_keyword_in_the_text() {
    let mut f = std::collections::BTreeMap::new();
    f.insert("channel".to_owned(), json!("slack"));
    f.insert("keyword".to_owned(), json!("deploy"));
    let s = TriggerSpec { on: "chat.message".into(), users: vec!["U1".into()], filters: f, ..spec() };
    let msg = |user: &str, text: &str| TriggerEvent {
        on: "chat.message".into(),
        payload: json!({ "channel": "slack", "user": user, "text": text, "trusted": true }),
        ..ev(&format!("{user}{text}"))
    };
    assert!(matches!(admit("t", &s, &mut State::default(), msg("U1", "please Deploy main"), &w(0)), Decision::Start(_)));
    assert!(
        matches!(admit("t", &s, &mut State::default(), msg("U2", "please deploy main"), &w(0)), Decision::Skipped(_)),
        "not listed: skipped, with why"
    );
    assert_eq!(admit("t", &s, &mut State::default(), msg("U1", "hello"), &w(0)), Decision::Nothing, "no keyword");
}

/// A trigger on a Windows project hears the tasks in it and in its subfolders, either separator, any case (CI
/// 8bb8ccd0: `C:\…` paths went to `glob`, an exact match, so a task one folder down, or spelled `c:/…`, was missed).
#[test]
fn a_trigger_on_a_windows_project_hears_its_tasks_and_their_subfolders() {
    let s = TriggerSpec { project: r"C:\Users\runneradmin\t\proj".into(), ..spec() };
    let at = |cwd: &str, n: &str| {
        let e = TriggerEvent { payload: json!({ "cwd": cwd }), ..ev(n) };
        matches!(admit("t", &s, &mut State::default(), e, &w(0)), Decision::Start(_))
    };
    assert!(at(r"C:\Users\runneradmin\t\proj", "1"));
    assert!(at(r"C:\Users\runneradmin\t\proj\src", "2"));
    assert!(at("c:/users/runneradmin/t/proj/src", "3"), "either separator, any case");
    assert!(!at(r"C:\Users\runneradmin\t\proj2", "4"), "a sibling with a shared prefix");
    assert!(!at(r"C:\Users\runneradmin\t", "5"));
    let glob_spec = TriggerSpec { project: r"C:\work\*".into(), ..spec() };
    let e = TriggerEvent { payload: json!({ "cwd": r"C:\work\api" }), ..ev("7") };
    assert!(matches!(admit("t", &glob_spec, &mut State::default(), e, &w(0)), Decision::Start(_)), "a Windows pattern is a glob");
    let unc = TriggerSpec { project: r"\\srv\share\proj".into(), ..spec() };
    let e = TriggerEvent { payload: json!({ "cwd": r"\\srv\share\proj\x" }), ..ev("6") };
    assert!(matches!(admit("t", &unc, &mut State::default(), e, &w(0)), Decision::Start(_)));
}

/// A hub's webhook event says its project both ways (ADR-0148 §8e): a trigger naming the project by name or by folder
/// hears it, and one on another project doesn't.
#[test]
fn a_webhook_event_says_its_project_by_name_and_folder_and_either_matches() {
    let at = |project: &str, n: &str| {
        let s = TriggerSpec { project: project.into(), ..spec() };
        let e = TriggerEvent { payload: json!({ "project": "app", "cwd": "/hub/repos/app/app" }), ..ev(n) };
        matches!(admit("t", &s, &mut State::default(), e, &w(0)), Decision::Start(_))
    };
    assert!(at("app", "1"), "by name");
    assert!(at("/hub/repos/app/app", "2"), "by folder");
    assert!(!at("web", "3") && !at("/hub/repos/web/web", "4"), "another project");
}

fn starts(d: &[Decision]) -> Vec<String> {
    d.iter().filter_map(|x| if let Decision::Start(j) = x { Some(j.events[0].key.clone()) } else { None }).collect()
}

/// Five events queued outside a `queue` trigger's hours: the tick drained them all at once before they opened (drain
/// read neither `when` nor what it had just started), five runs of a trigger that runs one at a time.
#[test]
fn a_drain_waits_for_the_hours_and_starts_one_at_a_time() {
    let s = TriggerSpec {
        concurrency: "queue".into(),
        when: Some(When { hours: "9-17".into(), outside: "queue".into(), ..When::default() }),
        ..spec()
    };
    let mut st = State::default();
    let night = World { in_window: false, ..w(0) };
    for k in ["1", "2", "3", "4", "5"] {
        assert!(matches!(admit("t", &s, &mut st, ev(k), &night), Decision::Queued(_)));
    }
    assert!(drain(&s, &mut st, &night).is_empty(), "its hours aren't open");
    assert_eq!(st.queue.len(), 5);
    let d = drain(&s, &mut st, &w(10));
    assert_eq!(starts(&d), ["1"], "one at a time: the next waits for it");
    assert_eq!(st.queue.iter().map(|j| j.events[0].key.as_str()).collect::<Vec<_>>(), ["2", "3", "4", "5"], "in order");
    // the default (skip while one runs) also starts one, and keeps the rest
    let mut st = State::default();
    for k in ["1", "2", "3"] {
        admit("t", &TriggerSpec { concurrency: String::new(), ..s.clone() }, &mut st, ev(k), &night);
    }
    assert_eq!(starts(&drain(&TriggerSpec { concurrency: String::new(), ..s.clone() }, &mut st, &w(10))), ["1"]);
    assert!(st.running.is_empty(), "what drain counted isn't left in running");
}

#[test]
fn a_parallel_drain_starts_up_to_its_limit() {
    let s = TriggerSpec { concurrency: "parallel:2".into(), rate: "1/h".into(), ..spec() };
    let mut st = State::default();
    assert!(matches!(admit("t", &s, &mut st, ev("0"), &w(0)), Decision::Start(_)));
    for k in ["1", "2", "3", "4", "5"] {
        assert!(matches!(admit("t", &s, &mut st, ev(k), &w(1)), Decision::Held(_)), "the rate holds it");
    }
    let free = TriggerSpec { rate: String::new(), ..s.clone() };
    assert_eq!(starts(&drain(&free, &mut st, &w(2))), ["1", "2"], "two, none running");
    assert_eq!(st.queue.len(), 3);
    let mut st2 = State { queue: st.queue.clone(), running: vec!["s1".into()], ..State::default() };
    assert_eq!(starts(&drain(&free, &mut st2, &w(3))), ["3"], "two less the one running");
}

#[test]
fn a_paused_or_switched_off_trigger_drains_nothing_and_keeps_its_queue() {
    let s = TriggerSpec { concurrency: "parallel:9".into(), ..spec() };
    let mut st = State::default();
    let paused = World { member_paused: true, ..w(0) };
    for k in ["1", "2"] {
        admit("t", &s, &mut st, ev(k), &paused);
    }
    st.paused = Some("3 failed runs in a row".into());
    assert!(drain(&s, &mut st, &w(1)).is_empty(), "paused");
    assert_eq!(st.queue.len(), 2);
    st.paused = None;
    let off = TriggerSpec { enabled: Some(false), ..s.clone() };
    assert!(drain(&off, &mut st, &w(2)).is_empty(), "switched off");
    assert_eq!(st.queue.len(), 2);
    assert_eq!(starts(&drain(&s, &mut st, &w(3))), ["1", "2"]);
}

#[test]
fn me_in_a_filter_is_who_this_computer_is_so_a_shared_trigger_fires_on_one_teammates() {
    let mut f = std::collections::BTreeMap::new();
    f.insert("assignees".to_owned(), json!("me"));
    let s = TriggerSpec { on: "issue.labeled".into(), filters: f, ..spec() };
    let on = |me: Option<&str>, assignees: serde_json::Value| {
        let mut payload = json!({ "assignee": assignees[0].clone(), "assignees": assignees, "author": "sam" });
        if let Some(m) = me {
            payload["me"] = json!(m);
        }
        TriggerEvent { on: "issue.labeled".into(), payload, ..ev("i") }
    };
    assert!(filters_pass(&s, &on(Some("omar"), json!(["lena", "omar"]))), "any of its assignees");
    assert!(!filters_pass(&s, &on(Some("ada"), json!(["lena", "omar"]))), "a teammate's issue: not on this computer");
    assert!(!filters_pass(&s, &on(None, json!(["me"]))), "not signed in: `me` is nobody, never the word itself");
    // a list may mix me with others; author works the same; anything not `me` is as it was
    let mut f = std::collections::BTreeMap::new();
    f.insert("author".to_owned(), json!(["me", "dependabot"]));
    let s = TriggerSpec { on: "issue.opened".into(), filters: f, ..spec() };
    assert!(filters_pass(&s, &TriggerEvent { payload: json!({ "author": "sam", "me": "sam" }), ..ev("a") }));
    assert!(filters_pass(&s, &TriggerEvent { payload: json!({ "author": "dependabot", "me": "sam" }), ..ev("b") }));
    assert!(filters_pass(&s, &TriggerEvent { payload: json!({ "author": "dependabot" }), ..ev("c") }), "the rest of the list still holds");
    assert!(!filters_pass(&s, &TriggerEvent { payload: json!({ "author": "lena", "me": "sam" }), ..ev("d") }));
}

fn with(k: &str, want: serde_json::Value) -> TriggerSpec {
    let mut f = std::collections::BTreeMap::new();
    f.insert(k.to_owned(), want);
    TriggerSpec { on: "pr.review_requested".into(), filters: f, ..spec() }
}
fn pay(p: serde_json::Value) -> TriggerEvent {
    TriggerEvent { payload: p, ..ev("p") }
}

#[test]
fn a_bang_is_never_that_value_on_one_value_a_list_or_nothing() {
    assert!(filters_pass(&with("author", json!("!dependabot")), &pay(json!({ "author": "lena" }))));
    assert!(!filters_pass(&with("author", json!("!dependabot")), &pay(json!({ "author": "dependabot" }))));
    let not_bots = with("author", json!(["!dependabot", "!renovate*"]));
    assert!(!filters_pass(&not_bots, &pay(json!({ "author": "renovate-bot" }))), "a glob after the bang");
    assert!(filters_pass(&not_bots, &pay(json!({ "author": "sam" }))));
    // on a list, none of it: an issue labelled wip is refused whatever else it has
    assert!(!filters_pass(&with("labels", json!("!wip")), &pay(json!({ "labels": ["bug", "wip"] }))));
    assert!(filters_pass(&with("labels", json!("!wip")), &pay(json!({ "labels": ["bug"] }))));
    assert!(filters_pass(&with("labels", json!("!wip")), &pay(json!({}))), "nothing there: nothing to refuse");
    // wanted and refused together: a bug, and not wip
    let both = with("labels", json!(["bug", "!wip"]));
    assert!(filters_pass(&both, &pay(json!({ "labels": ["bug"] }))));
    assert!(!filters_pass(&both, &pay(json!({ "labels": ["bug", "wip"] }))));
    assert!(!filters_pass(&both, &pay(json!({ "labels": ["docs"] }))));
    // !me: anyone but me; not knowing me, nobody
    assert!(filters_pass(&with("author", json!("!me")), &pay(json!({ "author": "sam", "me": "omar" }))));
    assert!(!filters_pass(&with("author", json!("!me")), &pay(json!({ "author": "omar", "me": "omar" }))));
    assert!(!filters_pass(&with("author", json!("!me")), &pay(json!({ "author": "sam" }))));
}

#[test]
fn numbers_compare_and_bools_match_from_yaml_or_the_command_line() {
    assert!(filters_pass(&with("size", json!("<400")), &pay(json!({ "size": 120 }))));
    assert!(!filters_pass(&with("size", json!("<400")), &pay(json!({ "size": 400 }))));
    assert!(filters_pass(&with("size", json!("<= 400")), &pay(json!({ "size": 400 }))));
    assert!(filters_pass(&with("comments", json!(">=2")), &pay(json!({ "comments": "3" }))), "a number given as text");
    assert!(!filters_pass(&with("size", json!("<400")), &pay(json!({}))), "no size: not small");
    assert!(filters_pass(&with("draft", json!(false)), &pay(json!({ "draft": false }))));
    assert!(!filters_pass(&with("draft", json!(false)), &pay(json!({ "draft": true }))));
    assert!(filters_pass(&with("draft", json!("false")), &pay(json!({ "draft": false }))), "--match draft=false");
    assert!(filters_pass(&with("bot", json!(false)), &pay(json!({ "bot": false }))));
}

#[test]
fn paths_read_file_by_file_like_gitignore() {
    let src_not_docs = with("paths", json!(["src/**", "!**/*.md"]));
    assert!(filters_pass(&src_not_docs, &pay(json!({ "paths": ["src/api/a.rs", "README.md"] }))));
    assert!(!filters_pass(&src_not_docs, &pay(json!({ "paths": ["src/api/notes.md"] }))), "only docs in src");
    assert!(!filters_pass(&src_not_docs, &pay(json!({ "paths": ["web/app.ts"] }))));
    let not_docs = with("paths", json!("!**/*.md"));
    assert!(filters_pass(&not_docs, &pay(json!({ "paths": ["a.md", "b.rs"] }))), "one file that isn't docs");
    assert!(!filters_pass(&not_docs, &pay(json!({ "paths": ["a.md"] }))));
    assert!(!filters_pass(&not_docs, &pay(json!({}))), "no files said: no match");
    assert!(filters_pass(&with("paths", json!("src/**/lib.rs")), &pay(json!({ "paths": ["src/lib.rs"] }))), "**/ is zero folders too");
}

/// A hub's Slack question ran as a harness nobody signed in to: the log said "failed, 1 in a row" and nothing else.
#[test]
fn a_failed_run_says_what_its_turn_said() {
    let s = spec();
    let mut st = State { running: vec!["s1".into()], ..State::default() };
    let o = Outcome { failed: true, why: "Not logged in ·\n Please run /login".into(), ..Outcome::default() };
    ended(&s, &mut st, "s1", &o, 1);
    assert_eq!(st.deliveries.back().map(|l| l.why.as_str()), Some("1 in a row: Not logged in · Please run /login"));
}

/// ADR-0202: an event a trigger turns away silently (`Nothing`, nothing logged) says which part of it did.
#[test]
fn why_not_says_which_part_of_a_trigger_turned_an_event_away() {
    let st = State::default();
    let mut s = spec();
    s.filters.insert("branch".into(), json!("release"));
    assert_eq!(why_not(&s, &st, &ev("1")).unwrap(), "its filter branch wants \"release\", the event has \"main\"");
    s.filters.insert("branch".into(), json!("main"));
    s.filters.insert("labels.name".into(), json!("bug"));
    assert_eq!(why_not(&s, &st, &ev("1")).unwrap(), "its filter labels.name wants \"bug\", the event has nothing there");
    s.filters.remove("labels.name");
    s.cond = "${{ event.payload.draft == false }}".into();
    assert_eq!(why_not(&s, &st, &ev("1")).unwrap(), "its if (${{ event.payload.draft == false }}) was false: event.payload.draft = null");
    s.cond = String::new();
    assert_eq!(why_not(&s, &st, &ev("1")), None, "it is for it");
    assert_eq!(
        why_not(&TriggerSpec { on: "issue.opened".into(), ..spec() }, &st, &ev("1")).unwrap(),
        "it listens to issue.opened, not pr.opened"
    );
    assert!(why_not(&TriggerSpec { on: "pr.*".into(), ..spec() }, &st, &ev("1")).is_none(), "a glob takes it");
    let mut seen = State::default();
    seen.seen.push_back("1".into());
    assert_eq!(why_not(&spec(), &seen, &ev("1")).unwrap(), "it already took this event (1)");
    assert_eq!(why_not(&TriggerSpec { enabled: Some(false), ..spec() }, &st, &ev("1")).unwrap(), "it's switched off");
}
