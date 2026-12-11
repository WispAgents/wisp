#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_workflows_api::{FlowTest, StepSpec, StepState, WorkflowSpec};

use super::*;
use crate::{Action, Run};

fn step(prompt: &str, needs: &[&str]) -> StepSpec {
    StepSpec { prompt: prompt.into(), needs: needs.iter().map(|s| (*s).to_owned()).collect(), ..StepSpec::default() }
}

/// tests → (fix if failures) → deploy (if no failures) ; report needs fix and deploy
fn release() -> WorkflowSpec {
    let mut fix = step("Fix these: ${{ tasks.tests.output.failures }}", &["tests"]);
    fix.when = "${{ tasks.tests.output.failed > 0 }}".into();
    let mut deploy = step("Deploy ${{ inputs.version }}", &["tests"]);
    deploy.when = "${{ tasks.tests.output.failed == 0 }}".into();
    WorkflowSpec {
        inputs: [("version".to_owned(), json!("2.1"))].into(),
        tasks: [
            ("tests".to_owned(), step("Run the tests", &[])),
            ("fix".to_owned(), fix),
            ("deploy".to_owned(), deploy),
            ("report".to_owned(), step("Report: ${{ tasks.fix.output.text }}", &["fix", "deploy"])),
        ]
        .into(),
        ..WorkflowSpec::default()
    }
}

/// Drives a run, answering each started node with `answer(node)`.
fn drive(spec: WorkflowSpec, answer: impl Fn(&str) -> (bool, Value)) -> Run {
    let mut run = Run::new(spec, &BTreeMap::new());
    let mut now = 1_000;
    for _ in 0..50 {
        let acts = run.next(now);
        if acts.is_empty() && run.over() {
            break;
        }
        for a in acts {
            if let Action::Start { node, .. } = a {
                run.started(&node, &format!("T-{node}"));
                now += 1_000;
                run.now = now;
                let (ok, out) = answer(&node);
                run.finished(&node, ok, out, if ok { "" } else { "it ended error" }, 0.5);
                run.ended_at(&node, now);
            }
        }
        now += 10;
    }
    run
}

#[test]
fn every_decision_is_traced_with_what_it_read() {
    let run = drive(release(), |n| match n {
        "tests" => (true, json!({ "failed": 0, "text": "all green" })),
        _ => (true, json!({ "text": "ok" })),
    });
    let t = &run.trace;
    let started: Vec<&str> = t.iter().filter(|e| e.kind == TraceKind::Started).map(|e| e.node.as_str()).collect();
    assert_eq!(started, ["tests", "deploy", "report"]);
    let skip = t.iter().find(|e| e.kind == TraceKind::Skipped && e.node == "fix").unwrap();
    assert_eq!(skip.why, "if: ${{ tasks.tests.output.failed > 0 }} was false");
    assert_eq!(skip.data["reads"][0]["paths"][0]["value"], json!(0), "{skip:?}");
    let deploy = t.iter().find(|e| e.kind == TraceKind::Started && e.node == "deploy").unwrap();
    assert_eq!(deploy.data["prompt"], "Deploy 2.1");
    assert_eq!(deploy.data["reads"][0]["paths"][0]["path"], "inputs.version");
    // the report read a step that was skipped: its read says why it was empty
    let report = t.iter().find(|e| e.kind == TraceKind::Started && e.node == "report").unwrap();
    assert_eq!(report.data["reads"][0]["paths"][0]["empty"], "fix is skipped: it gave no output", "{report:?}");
    let done = t.iter().filter(|e| e.kind == TraceKind::Finished).count();
    assert_eq!(done, 3);
}

#[test]
fn why_names_the_root_cause_and_what_it_held_back() {
    let run = drive(release(), |n| match n {
        "tests" => (false, Value::Null),
        _ => (true, json!({})),
    });
    let w = why(&run, "", &run.trace).unwrap();
    assert_eq!(w["roots"][0], "tests failed: it ended error");
    assert!(w["summary"][1].as_str().unwrap().contains("held back"), "{w}");
    let w = why(&run, "report", &run.trace).unwrap();
    let reasons = w["steps"][0]["reasons"].as_array().unwrap();
    assert_eq!(reasons[0], "a task it needs failed");
    assert!(reasons[1].as_str().unwrap().contains("fix (a task it needs failed)"), "{reasons:?}");
    assert!(why(&run, "nope", &run.trace).unwrap_err().contains("no step nope"));
}

#[test]
fn why_a_skipped_step_shows_its_if_read_and_a_waiting_one_what_it_waits_on() {
    let run = drive(release(), |n| match n {
        "tests" => (true, json!({ "failed": 2, "failures": ["a", "b"] })),
        _ => (true, json!({ "text": "fixed" })),
    });
    let w = why(&run, "deploy", &run.trace).unwrap();
    assert_eq!(w["steps"][0]["state"], "skipped");
    assert_eq!(w["steps"][0]["reads"][0]["value"], json!(false));
    assert_eq!(w["steps"][0]["reads"][0]["paths"][0]["value"], json!(2));
    let mut fresh = Run::new(release(), &BTreeMap::new());
    fresh.next(0);
    let w = why(&fresh, "fix", &fresh.trace).unwrap();
    assert_eq!(w["steps"][0]["summary"], "fix: waits for tests (running)");
}

#[test]
fn inspect_shows_each_try_and_who_read_its_output() {
    let mut s = release();
    s.tasks.get_mut("tests").unwrap().retries = 1;
    let mut tries = 0;
    let cell = std::cell::Cell::new(0);
    let run = drive(s, |n| {
        if n == "tests" {
            cell.set(cell.get() + 1);
            if cell.get() == 1 {
                return (false, Value::Null);
            }
            return (true, json!({ "failed": 1, "failures": ["x"] }));
        }
        (true, json!({ "text": "ok" }))
    });
    tries += cell.get();
    assert_eq!(tries, 2);
    let i = inspect(&run, "tests", &run.trace).unwrap();
    let one = &i["steps"][0];
    assert_eq!(one["tries"].as_array().unwrap().len(), 2, "{one}");
    assert_eq!(one["tries"][0]["ended"]["ok"], json!(false));
    assert_eq!(one["tries"][1]["attempt"], json!(2));
    assert!(one["tries"][1]["prompt"].as_str().unwrap().contains("Your last try didn't do"), "a retry is told why");
    let readers: Vec<&str> = one["readBy"].as_array().unwrap().iter().filter_map(|r| r["node"].as_str()).collect();
    assert!(readers.contains(&"fix") && readers.contains(&"deploy"), "{readers:?}");
}

#[test]
fn the_timeline_finds_the_critical_path_and_the_waits() {
    let run = drive(release(), |n| match n {
        "tests" => (true, json!({ "failed": 0 })),
        _ => (true, json!({})),
    });
    let t = timeline(&run, &run.trace, 0, Some(10_000));
    assert_eq!(t["criticalPath"], json!(["tests", "deploy", "report"]));
    let tests = t["steps"].as_array().unwrap().iter().find(|s| s["id"] == "tests").unwrap();
    assert_eq!(tests["waitMs"], json!(1_000), "it started at the first look, 1 s after the run");
    assert_eq!(t["totalMs"], json!(10_000));
}

/// CI flake (`a_runs_trace_answers_why_inspect_timeline_export_and_a_rerun`): a skipped step was dated by its trace
/// entry, which the run loop may write well after its need ended. Then it "ended" last and the critical path ran
/// through it (`a, b, c`); dated by its need's end, it ties with `a` and the step that ran wins (`a, c`).
#[test]
fn a_skip_written_late_still_ends_when_its_need_did() {
    let mut b = step("fix", &["a"]);
    b.when = "${{ tasks.a.output.failed > 0 }}".into();
    let spec = WorkflowSpec {
        tasks: [("a".to_owned(), step("test it", &[])), ("b".to_owned(), b), ("c".to_owned(), step("report", &["a", "b"]))].into(),
        ..WorkflowSpec::default()
    };
    let mut run = drive(spec, |_| (true, json!({ "failed": 0 })));
    let t = timeline(&run, &run.trace, 0, None);
    assert_eq!(t["criticalPath"], json!(["a", "c"]), "{t}");
    // the same run with b's skip written 2 s late, as the run loop got to it
    let mut trace = run.trace.clone();
    for e in trace.iter_mut().filter(|e| e.node == "b") {
        e.at += 2_000;
    }
    run.trace.clone_from(&trace);
    let t = timeline(&run, &trace, 0, None);
    assert_eq!(t["criticalPath"], json!(["a", "c"]), "{t}");
    let c = t["steps"].as_array().unwrap().iter().find(|s| s["id"] == "c").unwrap();
    let a = t["steps"].as_array().unwrap().iter().find(|s| s["id"] == "a").unwrap();
    assert_eq!(c["readyAt"], a["endedAt"], "c was ready when a ended: {t}");
}

#[test]
fn a_replay_says_what_an_edited_workflow_would_do_with_the_recorded_outputs() {
    let run = drive(release(), |n| match n {
        "tests" => (true, json!({ "failed": 0 })),
        _ => (true, json!({ "text": "shipped" })),
    });
    // the fix: deploy now also needs a version above 2
    let mut edited = release();
    edited.tasks.get_mut("deploy").unwrap().when = "${{ tasks.tests.output.failed == 0 && inputs.version > 3 }}".into();
    let r = replay(&run, &run.trace, Some(edited));
    let changes: Vec<&str> = r["changes"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(changes.iter().any(|c| c.starts_with("deploy: done → skipped")), "{changes:?}");
    assert_eq!(changes.len(), 1, "a step skipped by its if holds nothing back: report still runs: {changes:?}");
    let same = replay(&run, &run.trace, None);
    assert_eq!(same["changes"], json!(["nothing changes: every step does what it did"]));
}

#[test]
fn a_replay_that_starts_a_step_the_run_never_ran_says_it_needs_an_agent() {
    let run = drive(release(), |n| match n {
        "tests" => (true, json!({ "failed": 0 })),
        _ => (true, json!({})),
    });
    let mut edited = release();
    edited.tasks.get_mut("fix").unwrap().when = String::new();
    let r = replay(&run, &run.trace, Some(edited));
    let fix = r["steps"].as_array().unwrap().iter().find(|s| s["id"] == "fix").unwrap();
    assert_eq!((fix["was"].as_str(), fix["now"].as_str(), fix["needsAgent"].as_bool()), (Some("skipped"), Some("done"), Some(true)));
}

#[test]
fn flow_tests_check_the_path_and_the_prompts() {
    let tests = vec![
        FlowTest {
            name: "failures go to fix".into(),
            outputs: [("tests".to_owned(), json!({ "failed": 2, "failures": ["a"] }))].into(),
            expect: [("fix".to_owned(), "done".to_owned()), ("deploy".to_owned(), "skipped".to_owned())].into(),
            prompts: [("fix".to_owned(), "[\"a\"]".to_owned())].into(),
            ..FlowTest::default()
        },
        FlowTest {
            name: "a crash stops everything".into(),
            outputs: [("tests".to_owned(), json!({ "ok": false, "why": "crashed" }))].into(),
            expect: [("report".to_owned(), "done".to_owned())].into(),
            ..FlowTest::default()
        },
    ];
    let r = run_tests(&release(), &tests);
    assert_eq!((r["passed"].as_u64(), r["failed"].as_u64()), (Some(1), Some(1)), "{r}");
    assert_eq!(r["tests"][1]["failures"][0], "report: expected done, got skipped: a task it needs failed");
    assert_eq!(r["tests"][0]["assumed"], json!(["fix", "report"]), "steps with no canned output count as done");
}

#[test]
fn a_diff_says_what_changed_between_two_runs() {
    let a = drive(release(), |n| if n == "tests" { (true, json!({ "failed": 0 })) } else { (true, json!({})) });
    let mut edited = release();
    edited.tasks.get_mut("deploy").unwrap().agent = "codex".into();
    let b = drive(edited, |n| if n == "tests" { (true, json!({ "failed": 3, "failures": [] })) } else { (true, json!({})) });
    let d = diff(&Side { id: "A", run: &a, trace: &a.trace }, &Side { id: "B", run: &b, trace: &b.trace });
    assert_eq!(d["workflow"], json!(["deploy.agent: none → \"codex\""]));
    let lines: Vec<&str> = d["stepChanges"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(lines.iter().any(|l| l.starts_with("deploy: done → skipped")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("tests:") && l.contains("output")), "{lines:?}");
}

#[test]
fn a_rerun_from_a_step_keeps_what_came_before_it() {
    let run = drive(release(), |n| match n {
        "tests" => (true, json!({ "failed": 1, "failures": ["x"] })),
        "fix" => (false, Value::Null),
        _ => (true, json!({})),
    });
    let mut again = Run::rerun_from(&run, "R1", "fix", release()).unwrap();
    assert_eq!(again.runs["tests"].state, StepState::Done);
    assert_eq!(again.runs["tests"].output, json!({ "failed": 1, "failures": ["x"] }));
    assert_eq!(again.runs["fix"].state, StepState::Waiting);
    let started: Vec<String> = again
        .next(0)
        .into_iter()
        .filter_map(|a| if let Action::Start { node, prompt, .. } = a { Some(format!("{node}: {prompt}")) } else { None })
        .collect();
    assert_eq!(started, ["fix: Fix these: [\"x\"]"], "only fix starts, with the kept output");
    assert!(Run::rerun_from(&run, "R1", "ghost", release()).unwrap_err().contains("no step ghost"));
}

#[test]
fn an_otlp_export_has_a_span_per_step_under_the_run() {
    let run = drive(release(), |n| if n == "tests" { (true, json!({ "failed": 0 })) } else { (true, json!({})) });
    let o = otlp("R1", "release", &run, &run.trace, 0, Some(9_000));
    let spans = o["resourceSpans"][0]["scopeSpans"][0]["spans"].as_array().unwrap();
    assert_eq!(spans.len(), 4, "the run, tests, deploy, report (fix never started)");
    assert_eq!(spans[0]["traceId"].as_str().unwrap().len(), 32);
    assert!(spans[1..].iter().all(|s| s["parentSpanId"] == spans[0]["spanId"]));
    assert_eq!(spans[0]["endTimeUnixNano"], "9000000000");
}

/// A real run (ADR-0204 scenario 1): `fix` fans out over `find.output.failures`, but `find` has no output schema, so it
/// answered in prose; `fix` was skipped, `report` summarised `[]`, and the run ended done. `lint` says so before it
/// runs, `why` says it after, and the skipped fan-out reads as skipped (it read as failed).
#[test]
fn a_fan_out_over_a_step_with_no_output_schema_is_caught_before_and_explained_after() {
    let mut fix = step("Fix: ${{ item }}", &["find"]);
    fix.foreach = "${{ tasks.find.output.failures }}".into();
    let spec = WorkflowSpec {
        tasks: [
            ("find".to_owned(), step("List the failing tests", &[])),
            ("fix".to_owned(), fix),
            ("report".to_owned(), step("Summarise: ${{ tasks.fix.output }}", &["fix"])),
        ]
        .into(),
        ..WorkflowSpec::default()
    };
    let warnings = lint(&spec);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].starts_with("fix's foreach reads tasks.find.output.failures, but find has no output schema"), "{warnings:?}");

    let run = drive(spec, |_| (true, json!({ "text": "FAIL add, FAIL mul" })));
    let w = why(&run, "", &run.trace).unwrap();
    let summary: Vec<&str> = w["summary"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(summary.iter().any(|s| s.starts_with("skipped: fix (foreach")), "{summary:?}");
    assert!(summary.iter().any(|s| s.starts_with("ran on nothing: report read tasks.fix.output")), "{summary:?}");
    assert!(!summary.contains(&"every step ended done"), "{summary:?}");
    let f = &why(&run, "fix", &run.trace).unwrap()["steps"][0];
    assert!(f["summary"].as_str().unwrap().starts_with("fix: skipped: foreach"), "{f}");
    let reasons: Vec<&str> = f["reasons"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(reasons.iter().any(|r| r.starts_with("find has no output schema")), "{reasons:?}");
    // report read fix's state as skipped, not failed
    let report = run.nodes.iter().find(|n| n.id == "report").unwrap();
    assert_eq!(run.scope(report)["tasks"]["fix"]["state"], "skipped");
    // the timeline goes through the skipped step: report was ready when fix was skipped, not at the run's start
    let t = timeline(&run, &run.trace, 1_000, None);
    assert_eq!(t["criticalPath"], json!(["find", "fix", "report"]), "{t}");
    // a flow test's expect of a fan-out run names the runs there are
    let t = FlowTest {
        name: "two".into(),
        outputs: [("find".to_owned(), json!({ "failures": ["add", "mul"] }))].into(),
        expect: [("fix[0]".to_owned(), "done".to_owned())].into(),
        ..FlowTest::default()
    };
    let mut fix = step("Fix: ${{ item }}", &["find"]);
    fix.foreach = "${{ tasks.find.output.failures }}".into();
    let spec = WorkflowSpec { tasks: [("find".to_owned(), step("x", &[])), ("fix".to_owned(), fix)].into(), ..WorkflowSpec::default() };
    let r = run_tests(&spec, &[t]);
    assert_eq!(r["tests"][0]["failures"][0], "expect.fix[0]: no such run of fix (its runs: fix[1], fix[2]; they count from 1)");
    assert_eq!(r["warnings"].as_array().unwrap().len(), 1);
}

/// ADR-0204 scenario 1, the fix: `find` given an output schema. Its prompt changes (it's asked for an output block), so
/// what it recorded (prose) answers the old prompt: the replay doesn't fail it on that, it says an agent is needed
/// from `find` and that a rerun from it runs it for real.
#[test]
fn a_replay_of_a_step_whose_prompt_changed_needs_its_agent_not_its_old_answer() {
    let mut fix = step("Fix: ${{ item }}", &["find"]);
    fix.foreach = "${{ tasks.find.output.failures }}".into();
    let spec = WorkflowSpec {
        tasks: [("find".to_owned(), step("List the failing tests", &[])), ("fix".to_owned(), fix)].into(),
        ..WorkflowSpec::default()
    };
    let run = drive(spec.clone(), |_| (true, json!({ "text": "FAIL add" })));
    let mut edited = spec;
    edited.tasks.get_mut("find").unwrap().output =
        Some(json!({ "type": "object", "properties": { "failures": { "type": "array" } }, "required": ["failures"] }));
    let r = replay(&run, &run.trace, Some(edited));
    let changes: Vec<&str> = r["changes"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let find = changes.iter().find(|c| c.starts_with("find: ")).unwrap();
    assert!(find.starts_with("find: done → done; its prompt changes"), "{changes:?}");
    assert!(find.contains("answered the old prompt"), "{changes:?}");
    assert!(changes.last().unwrap().contains("workflows rerun from find"), "{changes:?}");
    assert_eq!(r["state"], "done", "{r}");
}

/// ADR-0204 scenario 1, again: `find` "worked" for 6 minutes; its task waited on a permission prompt. `why` says so.
#[test]
fn a_running_step_whose_task_asks_you_says_it_waits_on_you() {
    let mut run = Run::new(release(), &BTreeMap::new());
    run.next(1_000);
    run.started("tests", "T-tests");
    let mut w = why(&run, "", &run.trace).unwrap();
    with_asks(&mut w, &[("tests".to_owned(), "Allow Claude Code to run `node test.js`?".to_owned())].into());
    assert_eq!(w["summary"][0], "waiting on you: tests (Allow Claude Code to run `node test.js`?)");
    let t = w["steps"].as_array().unwrap().iter().find(|s| s["node"] == "tests").unwrap();
    assert_eq!(t["summary"], "tests: waits on you: Allow Claude Code to run `node test.js`?");
    assert!(t["reasons"][0].as_str().unwrap().starts_with("its task waits on your answer"), "{t}");
}

/// A run wisp's restart cut isn't "every step ended done": it says what was cut and how to pick it up.
#[test]
fn a_run_cut_by_a_restart_says_so_and_how_to_pick_it_up() {
    let mut run = Run::new(release(), &BTreeMap::new());
    run.next(1_000);
    run.started("tests", "T-tests");
    run.stop(2_000);
    for r in run.runs.values_mut() {
        if r.why == "stopped" {
            crate::STOPPED.clone_into(&mut r.why);
        }
    }
    let w = why(&run, "", &run.trace).unwrap();
    let summary: Vec<&str> = w["summary"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(summary.iter().any(|s| s.starts_with("wisp stopped while it went") && s.contains("retry: [tests]")), "{summary:?}");
    assert!(!summary.contains(&"every step ended done"), "{summary:?}");
}

/// A diff of a run whose foreach made nothing and one whose foreach made two: one line for the step.
#[test]
fn a_diff_says_a_fan_out_that_changed_in_one_line() {
    let mut fix = step("Fix: ${{ item }}", &["find"]);
    fix.foreach = "${{ tasks.find.output.failures }}".into();
    let spec = WorkflowSpec { tasks: [("find".to_owned(), step("x", &[])), ("fix".to_owned(), fix)].into(), ..WorkflowSpec::default() };
    let a = drive(spec.clone(), |_| (true, json!({ "text": "FAIL add" })));
    let b = drive(spec, |n| if n == "find" { (true, json!({ "failures": ["add", "mul"] })) } else { (true, json!({ "text": "fixed" })) });
    let d = diff(&Side { id: "A", run: &a, trace: &a.trace }, &Side { id: "B", run: &b, trace: &b.trace });
    let lines: Vec<&str> = d["stepChanges"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(
        lines.iter().any(|l| l.starts_with("fix: skipped (foreach") && l.ends_with("→ 2 runs (fix[1] done, fix[2] done)")),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l.starts_with("fix[1]")), "{lines:?}");
}
