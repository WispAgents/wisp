//! A turn's life in pure code: harness events → transcript and head (v1 runner.js `#onEvent`, `stepOf`,
//! `clipOutput`), how it ends and where the task lands (`#finishTurn`, `settle`, `skipHeld`), the list row
//! (`summarize`), event upcasters, and the v1 session file round trip (plan §4.8).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![recursion_limit = "256"]

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_runtime_api::harness::{HarnessChangeOp, HarnessEvent};
use wisp_runtime_api::model::{
    Activity, ChangeOp, Edit, Presentation, Session, SessionState, ToolKind, Turn, TurnLimit, TurnRefusal, TurnStatus,
};
use wisp_runtime_api::points::Outcome;
use wisp_runtime_core::activity::{self, Effect, Head, MAX_OUTPUT};
use wisp_runtime_core::land::{self, Ending, Facts};
use wisp_runtime_core::summary::{RowFacts, summarize};
use wisp_runtime_core::{blocks, import, upcast};

fn ev(v: Value) -> HarnessEvent {
    HarnessEvent::from_v1(v).unwrap()
}

fn apply(h: &mut Head, v: Value) -> Effect {
    activity::apply(h, &ev(v))
}

#[test]
fn v1_event_json_reads_as_the_contract() {
    for v in [
        json!({"type":"session","id":"abc"}),
        json!({"type":"tool","kind":"run","label":"npm test","detail":"npm test","id":"c1"}),
        json!({"type":"tool_error","name":"Bash","text":"exit 1","id":"c1"}),
        json!({"type":"change","file":"a.ts","op":"create","edits":[{"before":"","after":"x"}],"beforeFile":null}),
        json!({"type":"limits","windows":[{"id":"5h","used":0.4,"resetsAt":1.7e12,"ms":null}],"rejected":"5h","complete":true}),
        json!({"type":"result","text":"done","isError":false,"stats":{"costUsd":0.01,"durationMs":1200,"totals":{"x":1}},"background":0}),
    ] {
        let e = ev(v.clone());
        assert_eq!(HarnessEvent::from_v1(serde_json::to_value(&e).unwrap()).unwrap(), e, "{v}");
    }
}

#[test]
fn tool_calls_text_and_failures_become_steps() {
    let mut h = Head::default();
    let e = apply(&mut h, json!({"type":"tool","kind":"run","label":"Run tests","id":"c1","output":"ok"}));
    assert!(
        matches!(e, Effect::Append(Activity::Tool { tool: ToolKind::Run, ref call_id, output: Some(_), .. }) if call_id.as_deref() == Some("c1"))
    );
    // a read's output isn't shown (it is the file)
    let e = apply(&mut h, json!({"type":"tool","kind":"read","label":"Read a.ts","output":"…"}));
    assert!(matches!(e, Effect::Append(Activity::Tool { output: None, .. })));
    assert_eq!(
        apply(&mut h, json!({"type":"tool_error","text":"boom"})),
        Effect::Append(Activity::ToolError { name: "Tool".into(), text: "boom".into(), call_id: None, hide: Vec::new(), full: None })
    );
    apply(&mut h, json!({"type":"text","text":"hello"}));
    assert_eq!(h.text.as_deref(), Some("hello"));
    apply(&mut h, json!({"type":"session","id":"conv"}));
    assert_eq!(h.resume_id.as_deref(), Some("conv"));
}

#[test]
fn long_output_keeps_its_first_and_last_lines() {
    let text = (0..400).map(|i| format!("line {i}\n")).collect::<Vec<_>>().concat();
    let out = activity::clip_output(&text);
    assert!(out.encode_utf16().count() < MAX_OUTPUT);
    assert!(out.starts_with("line 0\n") && out.ends_with("line 399"));
    assert!(out.contains(" lines cut …"));
    assert_eq!(activity::clip_output("short\n\n"), "short");
}

#[test]
fn changes_merge_per_file_and_blocked_actions_dedupe() {
    let mut h = Head::default();
    for (op, after) in [("create", "a"), ("edit", "b")] {
        apply(&mut h, json!({"type":"change","file":"x.ts","op":op,"edits":[{"before":"","after":after}]}));
    }
    assert_eq!((h.changes.len(), h.changes[0].op, h.changes[0].edits.len()), (1, ChangeOp::Add, 2));
    assert_eq!(HarnessChangeOp::Write.normalised(), ChangeOp::Modify);
    for _ in 0..2 {
        apply(&mut h, json!({"type":"blocked","tool":"Bash","detail":"npm publish","rule":"Bash(npm publish)"}));
    }
    assert_eq!(h.blocked.len(), 1);
}

#[test]
fn a_plain_text_result_with_background_tasks_keeps_the_turn_open() {
    let mut h = Head::default();
    apply(&mut h, json!({"type":"background","tasks":["dev server"]}));
    let e = apply(&mut h, json!({"type":"result","text":"I'll report once it's done","isError":false,"background":1}));
    assert!(
        matches!(e, Effect::Waiting(Activity::Tool { tool: ToolKind::Background, ref label, .. }) if label == "Waiting on background task: dev server")
    );
    let e = apply(&mut h, json!({"type":"result","text":"all done","isError":false}));
    assert!(matches!(e, Effect::Finish { ref text, .. } if text == "all done"));
    // a full presentation is no different: what it left running is waited on (what stays up starts detached)
    let full = "```wisp\n{\"blocks\":[{\"type\":\"hero\",\"title\":\"Up\"}]}\n```";
    assert!(matches!(apply(&mut Head::default(), json!({"type":"result","text":full,"isError":false,"background":1})), Effect::Waiting(_)));
}

/// Chat mode (and blocks off) too: an answer with a background command still running is not the end, whatever it says,
/// and the turn waits on the shell (up to `runtime.backgroundWait`). A failed or stopped run ends at once; subagents at
/// work wait without the shell's deadline (their reports come back into the run).
#[test]
fn any_answer_with_a_background_command_running_waits_in_every_mode() {
    let mut h = Head::default();
    apply(&mut h, json!({"type":"background","tasks":["Wait for CI on #1245"]}));
    let e = apply(&mut h, json!({"type":"result","text":"I'll merge it once CI passes.","isError":false,"background":1}));
    assert!(matches!(e, Effect::Waiting(_)), "{e:?}");
    assert!(h.waits_on_shell(), "only a shell is running: the wait's deadline applies");
    for r in [
        json!({"type":"result","text":"x","isError":true,"background":1}),
        json!({"type":"result","text":"x","isError":false,"stopped":true,"background":1}),
    ] {
        assert!(matches!(apply(&mut Head::default(), r.clone()), Effect::Finish { .. }), "{r}");
    }
    let mut h = Head::default();
    let e = apply(&mut h, json!({"type":"result","text":"on it","isError":false,"background":1,"backgroundAgents":1}));
    assert!(matches!(e, Effect::Waiting(_)), "{e:?}");
    assert!(!h.waits_on_shell());
}

#[test]
fn a_run_that_exits_without_a_result_ends_with_the_interim_or_an_error() {
    let mut h = Head { interim: Some(("so far".into(), None)), ..Head::default() };
    assert!(matches!(activity::exit_without_result(&mut h), Effect::Finish { ref text, is_error: false, .. } if text == "so far"));
    assert!(matches!(activity::exit_without_result(&mut h), Effect::Finish { is_error: true, .. }));
}

fn ending(stopped: bool, interrupted: bool, is_error: bool, text: &str) -> Ending<'_> {
    Ending { stopped, interrupted, is_error, text, harness: "Claude Code", changes: &[], reason: None, signed_out: false }
}

#[test]
fn a_turn_ends_stopped_interrupted_failed_or_done() {
    let parse = |t: &str| blocks::presentation(t, &[]);
    let (s, p) = land::end_presentation(&ending(true, false, false, ""), parse);
    assert_eq!((s, p.blocks[0]["title"].as_str()), (TurnStatus::Stopped, Some("Stopped")));
    assert_eq!(land::end_presentation(&ending(true, true, false, ""), parse).1.blocks[0]["title"], "Interrupted");
    let (s, p) = land::end_presentation(&ending(false, false, true, "\n  Error: rate limited\nmore"), parse);
    assert_eq!(s, TurnStatus::Error);
    assert_eq!((p.blocks[0]["title"].as_str(), p.blocks[0]["summary"].as_str()), (Some("Claude Code failed"), Some("Error: rate limited")));
    let (s, p) = land::end_presentation(&ending(false, false, false, "plain answer"), parse);
    assert!(s == TurnStatus::Done && p.fallback);
}

#[test]
fn a_signed_out_turn_asks_to_sign_in_and_says_expired_only_when_it_was() {
    let out = |text: &str| {
        let e = Ending { signed_out: true, ..ending(false, false, true, text) };
        let (s, p) = land::end_presentation(&e, |t| blocks::presentation(t, &[]));
        assert_eq!(s, TurnStatus::Error);
        (p.blocks[0]["title"].as_str().unwrap_or("").to_owned(), p.blocks[0]["summary"].as_str().unwrap_or("").to_owned())
    };
    // a fresh install (a new grid box): never signed in, so nothing expired
    let (title, summary) = out("Not logged in · Please run /login");
    assert_eq!(title, "Sign in to Claude Code");
    assert_eq!(summary, "Claude Code isn't signed in here. Sign in and this request runs again.");
    assert!(!summary.contains("expired"));
    for lapsed in ["Login expired · Please run /login", "OAuth token revoked · Please run /login", "OAuth token has expired"] {
        assert_eq!(out(lapsed).0, "Claude Code's sign-in expired", "{lapsed}");
    }
}

#[test]
fn the_first_answer_names_the_task_after_its_topic_never_its_title() {
    let p = blocks::presentation("```wisp\n{\"blocks\":[{\"type\":\"hero\",\"title\":\"Added X\",\"topic\":\" Rate limit \"}]}\n```", &[]);
    assert_eq!(land::topic_title(&p).as_deref(), Some("Rate limit"));
    let quick = blocks::presentation("It is 42.\n\n```wisp\n{\"topic\":\"The answer\",\"blocks\":[]}\n```", &[]);
    assert_eq!(land::topic_title(&quick).as_deref(), Some("The answer"));
    assert_eq!(land::topic_title(&Presentation::default()), None);
    assert_eq!(land::auto_title("  fix   the\nlogin"), "fix the");
    assert_eq!(land::auto_title(&"x".repeat(80)).chars().count(), 64);
}

#[test]
fn a_regenerated_title_is_the_answers_first_line_cleaned() {
    assert_eq!(land::retitle_answer("\n  Title: \"Rate limit on /login.\"\nmore").as_deref(), Some("Rate limit on /login"));
    assert_eq!(land::retitle_answer("**Dark   mode for Settings**").as_deref(), Some("Dark mode for Settings"));
    assert_eq!(land::retitle_answer("“v1.2 release”").as_deref(), Some("v1.2 release"));
    assert_eq!(land::retitle_answer(" \n \"\" \n"), None);
    assert_eq!(land::retitle_answer(&"y".repeat(90)).unwrap().chars().count(), 64);
    // a harness that said its failure as its answer, or wrote a sentence: no title (an error read as a task's title)
    assert_eq!(land::retitle_answer("cursor-acp error: Error: Authentication required. Please run 'agent login'"), None);
    assert_eq!(land::retitle_answer("Error: model not found"), None);
    assert_eq!(land::retitle_answer("I think a good name for this task would be the login rate limit fix"), None);
    assert_eq!(land::retitle_answer("Error page for /login").as_deref(), Some("Error page for /login"));
    let p = blocks::presentation(
        "```wisp\n{\"blocks\":[{\"type\":\"hero\",\"title\":\"Limiter added\",\"summary\":\"5 per minute\"}]}\n```",
        &[],
    );
    let asks = vec![("fix  the\nlogin".to_owned(), Some(p)), ("and the reset page".to_owned(), None)];
    let prompt = land::retitle_prompt(&asks);
    assert!(prompt.contains("Ask 1: fix the login\nAnswer: Limiter added (5 per minute)"), "{prompt}");
    assert!(prompt.ends_with("Ask 2: and the reset page"), "{prompt}");
    assert!(prompt.contains("never after routine steps"), "merges and CI waits named tasks: {prompt}");
}

#[test]
fn where_a_task_lands() {
    let none = || None;
    let l = land::land(Facts::default(), Outcome::default(), none);
    assert_eq!((l.state, l.unread, l.notify), (SessionState::Review, true, true));
    // a follow-up about to start: Working, no notification, and no after-turn step is asked
    let l = land::land(Facts { follow_up_waits: true, ..Facts::default() }, Outcome::default(), || panic!("not asked"));
    assert_eq!((l.state, l.unread, l.notify, l.handing), (SessionState::Running, false, false, true));
    // a lead waiting on its delegates
    let l = land::land(Facts { owes: true, ..Facts::default() }, Outcome::default(), none);
    assert_eq!((l.state, l.notify), (SessionState::Running, false));
    // an after-turn step holds it
    let l = land::land(Facts::default(), Outcome::default(), || Some("wisp.goal".into()));
    assert_eq!((l.state, l.run_after.as_deref()), (SessionState::Running, Some("wisp.goal")));
}

#[test]
fn where_a_task_lands_after_housekeeping_quiet_outcomes_and_settle() {
    let none = || None;
    // a compaction is housekeeping: never checked, quiet when it knows where the task was
    let l = land::land(Facts { compact: true, compact_back: true, ..Facts::default() }, Outcome::default(), || panic!("not asked"));
    assert!(l.quiet && !l.notify && l.state == SessionState::Done);
    // a quiet crew check-in is filed and archived; For later is parked unread, nobody pinged
    let l = land::land(Facts::default(), Outcome { quiet: true, ..Outcome::default() }, none);
    assert!(l.archive && !l.unread && !l.notify);
    let l = land::land(Facts::default(), Outcome { later: true, ..Outcome::default() }, none);
    assert!(l.for_later && l.unread && !l.notify);
    // a subagent reports to its lead, not to the user
    assert!(!land::land(Facts { sub: true, ..Facts::default() }, Outcome::default(), none).notify);
    // settle: a goal wants it next, or it lands
    assert!(land::settle(true, false, false, none).is_none());
    assert_eq!(land::settle(false, false, false, || Some("g".into())).unwrap().run_after.as_deref(), Some("g"));
    let l = land::settle(false, true, false, none).unwrap();
    assert!(!l.unread && !l.notify);
}

#[test]
fn a_skipped_held_turn_says_why() {
    assert_eq!(land::skipped("limit", "Claude 5-hour", "").blocks[0]["summary"], "Claude 5-hour window was near its limit.");
    assert_eq!(land::skipped("harness", "", "Codex").blocks[0]["summary"], "Codex had changed and wasn’t trusted.");
    // audit D3: a trust hold (wisp.worktrees' `trust`) said "Its usage window was near its limit."
    assert_eq!(land::skipped("trust", "Its usage", "").blocks[0]["summary"], "This repo’s hooks, servers or setup weren’t trusted.");
    assert_eq!(land::skipped("harness-changed", "Its usage", "Codex").blocks[0]["summary"], "Codex had changed and wasn’t trusted.");
    assert_eq!(land::skipped("setup", "Its setup", "").blocks[0]["summary"], "Its worktree setup had failed.");
}

fn session() -> Session {
    Session { id: "s1".into(), title: "T".into(), agent: "claude".into(), cwd: "/p".into(), ..Session::default() }
}

fn done_turn(summary: &str, status: &str) -> Turn {
    let p = Presentation {
        blocks: vec![json!({"type":"hero","title":"x","summary":summary,"status":status})],
        v: 1,
        ..Presentation::default()
    };
    Turn { status: TurnStatus::Done, presentation: Some(p), ..Turn::default() }
}

#[test]
fn a_chat_mode_answer_with_no_hero_says_its_first_sentence_on_the_row() {
    // Chat mode answers have no hero: the row read blank (owner's tasks, 2026-12-10); now it reads their opening line
    let chat = |blocks: Vec<Value>| Turn {
        status: TurnStatus::Done,
        presentation: Some(Presentation { blocks, v: 1, ..Presentation::default() }),
        ..Turn::default()
    };
    let row_of = |t: &Turn| {
        summarize(&session(), &RowFacts { last: Some(t), report: Some(t), turn_count: 1, ..RowFacts::default() }, BTreeMap::new())
    };
    let t = chat(vec![
        json!({"type":"markdown","text":"I opened **PR #1480**: long diffs in [`Diff.tsx`](packages/ui/Diff.tsx) open trimmed. CI hasn't run yet."}),
        json!({"type":"diff","file":"packages/ui/Diff.tsx"}),
    ]);
    assert_eq!(row_of(&t).preview, "I opened PR #1480: long diffs in Diff.tsx open trimmed.");
    // a heading, a fence and a table come before the prose: skipped; a version's dots don't end the sentence
    let t =
        chat(vec![json!({"type":"markdown","text":"## Result\n\n```sh\nnpm test\n```\n| a | b |\n- Released 1.0.0-alpha.36 to npm\n"})]);
    assert_eq!(row_of(&t).preview, "Released 1.0.0-alpha.36 to npm");
    // blocks only, or the empty-answer placeholder: nothing to say
    assert_eq!(row_of(&chat(vec![json!({"type":"diff","file":"a.ts"})])).preview, "");
    assert_eq!(row_of(&chat(vec![json!({"type":"markdown","text":"_The agent finished without a message._"})])).preview, "");
    // a hero still wins, even before prose
    let t = chat(vec![
        json!({"type":"markdown","text":"Prose."}),
        json!({"type":"hero","title":"x","summary":"From the hero","status":"done"}),
    ]);
    assert_eq!(row_of(&t).preview, "From the hero");
    // the answer's top-level status is the row's when no hero says one
    let mut t = chat(vec![json!({"type":"markdown","text":"Half done."})]);
    assert_eq!(row_of(&t).status, "info");
    t.presentation.as_mut().unwrap().status = Some("partial".into());
    assert_eq!(row_of(&t).status, "partial");
    // a long first sentence is cut to 200 characters
    let long = "word ".repeat(80);
    let p = row_of(&chat(vec![json!({"type":"markdown","text":long})])).preview;
    assert!(p.ends_with('…') && p.chars().count() <= 200, "{p}");
}

#[test]
fn the_row_says_what_the_last_answer_said_and_what_runs_now() {
    let s = session();
    let none = BTreeMap::new;
    let done = done_turn("Added the limiter", "partial");
    let row = summarize(&s, &RowFacts { last: Some(&done), report: Some(&done), turn_count: 1, ..RowFacts::default() }, none());
    assert_eq!((row.status.as_str(), row.preview.as_str(), row.live.as_str()), ("partial", "Added the limiter", ""));
    let running = Turn { status: TurnStatus::Running, ..Turn::default() };
    let row = summarize(
        &s,
        &RowFacts { last: Some(&running), report: Some(&running), live_step: Some("Run tests"), ..RowFacts::default() },
        none(),
    );
    assert_eq!((row.status.as_str(), row.live.as_str()), ("running", "Run tests"));
    // before its first step the row says what the task's page says (it read Starting up for a whole text-only turn, R1-11)
    let row = summarize(&s, &RowFacts { last: Some(&running), report: Some(&running), ..RowFacts::default() }, none());
    assert_eq!((row.status.as_str(), row.live.as_str()), ("running", "Working"));
    let compact = Turn { status: TurnStatus::Running, by: Some("compact".into()), ..Turn::default() };
    assert_eq!(summarize(&s, &RowFacts { last: Some(&compact), ..RowFacts::default() }, none()).live, "Compacting");
}

/// R5-04: a stopped run's hero says "partial", like an answer that did part of the job; the row says it was stopped, so
/// a phone's notice doesn't say "… is ready" for a job you had just stopped.
#[test]
fn the_row_says_its_last_run_was_stopped_r5_04() {
    let s = session();
    let partial = done_turn("Added half the limiter", "partial");
    let row = summarize(&s, &RowFacts { last: Some(&partial), report: Some(&partial), ..RowFacts::default() }, BTreeMap::new());
    assert!(!row.fields.contains_key("stopped"), "an answer that did part of it wasn't stopped: {:?}", row.fields);
    let stopped = Turn { status: TurnStatus::Stopped, ..done_turn("You stopped this run. Follow up to pick it back up.", "partial") };
    let row = summarize(&s, &RowFacts { last: Some(&stopped), report: Some(&stopped), ..RowFacts::default() }, BTreeMap::new());
    assert_eq!((row.status.as_str(), &row.fields["stopped"]), ("partial", &json!(true)));
}

/// Audit G15: a factory run's own task has no turns of its own, so its row said "info" (Report) beside the band's Done.
/// A plugin's `status` is the row's when the task's turns don't say one; a turn running or held still wins.
#[test]
fn a_plugins_status_is_the_rows_when_the_tasks_own_turns_say_none_audit_g15() {
    let s = session();
    let said = || BTreeMap::from([("status".to_owned(), json!("failed")), ("factory".to_owned(), json!({ "state": "failed" }))]);
    let row = summarize(&s, &RowFacts::default(), said());
    assert_eq!(row.status, "failed");
    assert!(!row.fields.contains_key("status"), "said once, as the row's status: {:?}", row.fields);
    assert_eq!(row.fields["factory"]["state"], "failed", "the plugin's other fields stay");
    let running = Turn { status: TurnStatus::Running, ..Turn::default() };
    assert_eq!(summarize(&s, &RowFacts { last: Some(&running), ..RowFacts::default() }, said()).status, "running");
    let held = Turn { status: TurnStatus::Held, ..Turn::default() };
    assert_eq!(summarize(&s, &RowFacts { last: Some(&held), ..RowFacts::default() }, said()).status, "held");
    assert_eq!(summarize(&s, &RowFacts::default(), BTreeMap::new()).status, "info", "none said: as before");
}

#[test]
fn the_row_says_who_a_lead_waits_on_what_it_asks_and_what_plugins_add() {
    let s = session();
    let none = BTreeMap::new;
    let done = done_turn("Added the limiter", "partial");
    let running = Turn { status: TurnStatus::Running, ..Turn::default() };
    let names = ["Ada".to_owned(), "Bo".to_owned(), "Ada".to_owned()];
    let row = summarize(&s, &RowFacts { last: Some(&done), report: Some(&done), waiting_on: &names, ..RowFacts::default() }, none());
    assert_eq!((row.status.as_str(), row.live.as_str()), ("running", "Waiting on Ada, Bo"));
    let opts = ["Yes".to_owned()];
    let row = summarize(&s, &RowFacts { last: Some(&running), ask: Some(("Ship it?", &opts, false)), ..RowFacts::default() }, none());
    assert_eq!(row.live, "Asks: Ship it?");
    assert_eq!(row.fields["options"], json!(["Yes"]));
    let failed = Turn { status: TurnStatus::Error, ..Turn::default() };
    assert_eq!(summarize(&s, &RowFacts { last: Some(&failed), report: Some(&failed), ..RowFacts::default() }, none()).status, "blocked");
    // contributed fields are flattened onto the row (v1 names)
    let row = summarize(&s, &RowFacts::default(), BTreeMap::from([("branch".to_owned(), json!("feat/x"))]));
    assert_eq!(serde_json::to_value(&row).unwrap()["branch"], "feat/x");
}

#[test]
fn the_row_says_when_its_last_run_started_and_ended() {
    // v1 team.js: a delegate's row in the lead's team panel ticks from its turn's start; a finished one shows its time
    let s = session();
    let none = BTreeMap::new;
    let running = Turn { status: TurnStatus::Running, started_at: 1_000, ..Turn::default() };
    let row = serde_json::to_value(summarize(&s, &RowFacts { last: Some(&running), ..RowFacts::default() }, none())).unwrap();
    assert_eq!((&row["startedAt"], row.get("endedAt")), (&json!(1_000), None));
    let done = Turn { started_at: 1_000, ended_at: Some(48_000), ..done_turn("Reviewed", "done") };
    let row =
        serde_json::to_value(summarize(&s, &RowFacts { last: Some(&done), report: Some(&done), ..RowFacts::default() }, none())).unwrap();
    assert_eq!((&row["startedAt"], &row["endedAt"]), (&json!(1_000), &json!(48_000)));
    let fresh = serde_json::to_value(summarize(&s, &RowFacts::default(), none())).unwrap();
    assert_eq!((fresh.get("startedAt"), fresh.get("endedAt")), (None, None), "a task with no run yet has neither");
}

#[test]
fn a_crashed_limited_or_refused_run_says_which_on_its_row() {
    // F-task-14 (v1 format.js haltOf): the row's pill reads `halt` over the agent's "Blocked"
    let s = session();
    let none = BTreeMap::new;
    let row = |t: &Turn| summarize(&s, &RowFacts { last: Some(t), report: Some(t), ..RowFacts::default() }, none());
    let crashed = Turn { status: TurnStatus::Error, ..Turn::default() };
    assert_eq!((row(&crashed).status.as_str(), row(&crashed).fields.get("halt")), ("blocked", Some(&json!("failed"))));
    let limit = Turn { status: TurnStatus::Error, limit: Some(TurnLimit { until: 1, ..TurnLimit::default() }), ..Turn::default() };
    assert_eq!(row(&limit).fields.get("halt"), Some(&json!("limit")));
    let refused = Turn {
        status: TurnStatus::Error,
        refusal: Some(TurnRefusal { agent: "claude".into(), model: String::new(), vendor: None, kind: "policy".into(), line: None }),
        ..Turn::default()
    };
    assert_eq!(row(&refused).fields.get("halt"), Some(&json!("refused")));
    // a finished run has none, and a later good turn clears it
    assert_eq!(row(&done_turn("ok", "done")).fields.get("halt"), None);
    // refused before it ran (B9): Blocked on the row, as its card says, never Failed
    let not_started = Turn {
        status: TurnStatus::Error,
        presentation: Some(Presentation {
            blocks: vec![
                json!({ "type": "hero", "title": wisp_runtime_core::summary::NOT_STARTED, "summary": "Its folder is gone.", "status": "blocked" }),
            ],
            ..Presentation::default()
        }),
        ..Turn::default()
    };
    assert_eq!((row(&not_started).status.as_str(), row(&not_started).fields.get("halt")), ("blocked", None));
    // QA desktop r2 #6: a run that failed signed out says Signed out on its row (Sign in), not Failed
    let mut signed_out = Turn { status: TurnStatus::Error, ..Turn::default() };
    signed_out.ext.insert("wisp.runtime".into(), json!({ "authFailed": true }));
    assert_eq!(row(&signed_out).fields.get("halt"), Some(&json!("signedOut")));
}

#[test]
fn v1_activity_items_read_through_the_v0_upcaster_and_back() {
    let items = [
        json!({"t":1,"kind":"run","label":"npm test","detail":"npm test","call":"c1","output":"ok"}),
        json!({"t":2,"kind":"text","label":"hi"}),
        json!({"t":3,"kind":"error","label":"Bash failed: exit 1"}),
        json!({"t":4,"kind":"check","label":"Checking the tests","by":"wisp"}),
    ];
    let read: Vec<Activity> = items.iter().map(|i| upcast::read(0, i).unwrap()).collect();
    assert!(matches!(&read[0], Activity::Tool { tool: ToolKind::Run, call_id: Some(c), .. } if c == "c1"));
    assert_eq!(read[2], Activity::ToolError { name: "Bash".into(), text: "exit 1".into(), call_id: None, hide: Vec::new(), full: None });
    assert!(matches!(&read[3], Activity::Notice { text, .. } if text == "Checking the tests"));
    for (a, i) in read.iter().zip(&items) {
        let mut back = upcast::to_v0(a);
        back["t"] = i["t"].clone();
        assert_eq!(&back, i);
        assert_eq!(upcast::read(1, &serde_json::to_value(a).unwrap()).as_ref(), Some(a));
    }
}

fn v1_file() -> Value {
    json!({
        "id": "0036ab2aedd1", "title": "Fix login", "titleAuto": true, "agent": "claude", "model": "opus", "effort": "high",
        "mode": "edits", "cwd": "/repo", "state": "review", "unread": true, "createdAt": 1000, "updatedAt": 2000.0,
        "agentSessionId": "conv-1", "worktree": {"branch": "wisp/x", "cwd": "/wt"}, "goal": {"text": "green CI"},
        "queue": [{"id": "q1", "text": "and docs", "attachments": [], "mode": "plan"}], "queueHeld": true,
        "turns": [
            {"id": "t1", "prompt": "fix it", "agent": "claude", "model": "opus", "effort": "high", "mode": "edits", "attachments": [],
             "startedAt": 1000, "endedAt": 1500, "status": "done", "raw": "done", "stats": {"costUsd": 0.5, "inputTokens": 10, "cacheReadTokens": 3},
             "presentation": {"blocks": [{"type": "hero", "title": "Fixed", "status": "done"}]},
             "activity": [{"t": 1100, "kind": "edit", "label": "Edit a.ts", "file": "a.ts"}],
             "changes": [{"file": "a.ts", "op": "edit", "edits": [{"before": "a", "after": "b"}]}], "checkpoint": {"commit": "abc"}},
            {"id": "t2", "prompt": "more", "agent": "claude", "model": "opus", "effort": "high", "mode": "edits", "attachments": [],
             "startedAt": 1600, "endedAt": null, "status": "running", "activity": [], "changes": []}
        ]
    })
}

#[test]
fn a_v1_session_file_imports_1_to_1() {
    let i = import::from_v1(&v1_file()).unwrap();
    let s = &i.session;
    assert_eq!(
        (s.id.as_str(), s.title.as_str(), s.updated_at, s.resume_id.as_deref()),
        ("0036ab2aedd1", "Fix login", 2000, Some("conv-1"))
    );
    assert!(s.queue_held && s.queue[0].opts.as_ref().unwrap()["mode"] == "plan");
    assert_eq!(s.ext["v1"]["worktree"]["branch"], "wisp/x", "other plugins' fields wait for their owner");
    let t = &i.turns[0];
    assert_eq!((t.turn.idx, t.turn.status, t.turn.changed_files), (0, TurnStatus::Done, Some(1)));
    assert_eq!(t.turn.presentation.as_ref().unwrap().v, 0, "rebuilt lazily by the current parser");
    assert_eq!(t.turn.stats.as_ref().unwrap().cache_tokens, Some(3));
    assert_eq!(t.steps.len(), 1);
    assert_eq!(t.changes[0].edits, vec![Edit { before: "a".into(), after: "b".into() }]);
    assert_eq!(t.turn.ext["v1"]["checkpoint"]["commit"], "abc");
    // a turn running when v1 stopped never finished
    assert_eq!(i.turns[1].turn.status, TurnStatus::Stopped);
    assert!(import::from_v1(&json!({"title": "no id"})).is_err());
}

/// v1 kept a turn's edits on `turn.changes`; a live v2 turn keeps them in `ext["wisp.runtime"].changes` (finish.rs),
/// where the ledger, the opened turn's files and the Changes pane read them. An imported turn has them there too: a
/// file named twice is one entry, an entry without a path is dropped, and one bad edit doesn't lose the file's others.
#[test]
fn a_v1_turns_changes_land_where_a_live_turn_keeps_them() {
    let mut v = v1_file();
    v["turns"][0]["changes"] = json!([
        {"file": "a.ts", "op": "edit", "edits": [{"before": "a", "after": "b"}]},
        {"file": "b.ts", "op": "create", "beforeFile": null, "edits": [{"before": "", "after": "new"}]},
        {"file": "a.ts", "op": "write", "edits": [{"old": "b", "new": "c"}, 7]},
        {"file": "", "op": "edit", "edits": []}
    ]);
    let i = import::from_v1(&v).unwrap();
    let t = &i.turns[0].turn;
    assert_eq!(t.changed_files, Some(2), "two files, not four entries");
    let kept = &t.ext["wisp.runtime"]["changes"];
    assert_eq!(
        kept,
        &json!([
            {"file": "a.ts", "op": "modify", "edits": [{"before": "a", "after": "b"}, {"before": "b", "after": "c"}]},
            {"file": "b.ts", "op": "add", "edits": [{"before": "", "after": "new"}]}
        ])
    );
    assert!(t.ext["v1"].get("changes").is_none(), "not kept twice");
    // a turn that changed nothing has no slot and no count
    assert!(!i.turns[1].turn.ext.contains_key("wisp.runtime") && i.turns[1].turn.changed_files.is_none());
}

/// Saved for later (`runtime.forLater` writes `ext["wisp.runtime"].forLater`) is on the row for the list's For later
/// section; a held turn's row names that turn, so Later's Start / Skip can release it.
#[test]
fn the_row_carries_for_later_and_the_held_turns_id() {
    let mut s = session();
    s.ext.insert("wisp.runtime".into(), json!({ "forLater": { "at": 5, "by": "you" } }));
    let held = Turn {
        id: "t9".into(),
        status: TurnStatus::Held,
        held: Some(serde_json::from_value(json!({ "kind": "limit", "by": "budget" })).unwrap()),
        ..Turn::default()
    };
    let row = summarize(&s, &RowFacts { last: Some(&held), ..RowFacts::default() }, BTreeMap::new());
    let v = serde_json::to_value(&row).unwrap();
    assert_eq!(v["forLater"], json!({ "at": 5, "by": "you" }));
    assert_eq!(v["held"]["turnId"], "t9");
    let plain = serde_json::to_value(summarize(&session(), &RowFacts::default(), BTreeMap::new())).unwrap();
    assert!(plain.get("forLater").is_none());
}

/// TRY-17 #30: a pin (`runtime.pin` writes `ext["wisp.runtime"].pinned`) is on the row; the list wrote it with
/// runtime.setExt, which the summary never read, so the pin went back as the server's row landed.
#[test]
fn the_row_carries_a_pin_from_runtime_pin() {
    let mut s = session();
    s.ext.insert("wisp.runtime".into(), json!({ "pinned": true }));
    let v = serde_json::to_value(summarize(&s, &RowFacts::default(), BTreeMap::new())).unwrap();
    assert_eq!(v["pinned"], json!(true));
    let plain = serde_json::to_value(summarize(&session(), &RowFacts::default(), BTreeMap::new())).unwrap();
    assert!(plain.get("pinned").is_none());
}

#[test]
fn a_full_auto_runs_refusals_are_not_kept_to_allow_the_others_are() {
    use wisp_runtime_api::model::Mode;
    use wisp_runtime_core::activity::{BlockedAction, allowable};
    let refused =
        vec![BlockedAction { tool: "Bash".into(), detail: "cat <<EOF".into(), rule: None, hide: std::collections::BTreeMap::default() }];
    // Full auto: its harness's own safety check refused it; no rule lifts that, so there's nothing to retry (v1 #777)
    assert_eq!(allowable(Mode::Auto, &refused), &[] as &[BlockedAction]);
    // Plan and Edits: wisp can allow it, Allow & retry runs it again with that rule
    assert_eq!(allowable(Mode::Edits, &refused), refused.as_slice());
    assert_eq!(allowable(Mode::Plan, &refused), refused.as_slice());
}

/// v1 #775: subagents still at work mean it isn't done, whatever it said (a full presentation too): the turn waits for
/// their reports and ends on the answer after them. A goal is checked on that one.
#[test]
fn a_result_while_its_subagents_still_work_keeps_the_turn_open_even_with_a_presentation() {
    let mut h = Head::default();
    apply(&mut h, json!({"type":"background","tasks":["Review the diff"]}));
    let full = "```wisp\n{\"blocks\":[{\"type\":\"hero\",\"title\":\"Done\"}]}\n```";
    let e = apply(&mut h, json!({"type":"result","text":full,"isError":false,"background":1,"backgroundAgents":1}));
    assert!(matches!(e, Effect::Waiting(Activity::Tool { tool: ToolKind::Background, .. })), "{e:?}");
    // their report came back: the answer after it ends the turn
    let e = apply(&mut h, json!({"type":"result","text":"reviewed: nothing found","isError":false,"background":0}));
    assert!(matches!(e, Effect::Finish { ref text, .. } if text == "reviewed: nothing found"));
    // an error or a stop ends it at once, subagents or not
    let e = apply(&mut Head::default(), json!({"type":"result","text":"boom","isError":true,"background":1,"backgroundAgents":1}));
    assert!(matches!(e, Effect::Finish { is_error: true, .. }));
}

#[test]
fn two_early_edits_to_one_file_are_both_kept_and_a_repeat_is_not() {
    // QA r2: Claude Code's edits are all `early`; the second edit to a file was dropped
    let edit = |b: &str, a: &str| Edit { before: b.into(), after: a.into() };
    let change = |e: Edit| HarnessEvent::Change {
        file: "src/util.py".into(),
        op: HarnessChangeOp::Edit,
        edits: vec![e],
        early: true,
        before_file: None,
    };
    let mut h = Head::default();
    for ev in [
        change(edit("def f():", "def f():\n    \"\"\"Doc.\"\"\"")),
        change(edit("\"\"\"Doc.\"\"\"", "\"\"\"Better doc.\"\"\"")),
        change(edit("def f():", "def f():\n    \"\"\"Doc.\"\"\"")),
    ] {
        activity::apply(&mut h, &ev);
    }
    assert_eq!(h.changes.len(), 1, "one file");
    assert_eq!(h.changes[0].edits.len(), 2, "both edits, the repeat once");
}

#[test]
fn a_failed_edit_takes_back_the_change_its_input_promised() {
    // QA r3: Claude Code's Edit failed ("Found 2 matches"), the file is unchanged, yet the turn said "+2 −1"
    let tool = |id: &str| HarnessEvent::Tool {
        kind: ToolKind::Edit,
        label: "Editing src/math.py".into(),
        file: Some("src/math.py".into()),
        detail: None,
        id: Some(id.into()),
        output: None,
        parent: None,
        title: None,
    };
    let change = |b: &str, a: &str| HarnessEvent::Change {
        file: "src/math.py".into(),
        op: HarnessChangeOp::Edit,
        edits: vec![Edit { before: b.into(), after: a.into() }],
        early: true,
        before_file: None,
    };
    let mut h = Head::default();
    for ev in [
        tool("ok"),
        change("x = 1", "x = 2"),
        tool("bad"),
        change("def ", "# top\ndef "),
        HarnessEvent::ToolError { name: "Edit".into(), text: "Found 2 matches".into(), id: Some("bad".into()) },
    ] {
        activity::apply(&mut h, &ev);
    }
    assert_eq!(h.changes.len(), 1, "the file keeps the edit that worked");
    assert_eq!(h.changes[0].edits, vec![Edit { before: "x = 1".into(), after: "x = 2".into() }]);
    let mut h = Head::default();
    for ev in [
        tool("bad"),
        change("def ", "# top\ndef "),
        HarnessEvent::ToolError { name: "Edit".into(), text: "no".into(), id: Some("bad".into()) },
    ] {
        activity::apply(&mut h, &ev);
    }
    assert!(h.changes.is_empty(), "a file only the failed call touched isn't changed");
}
