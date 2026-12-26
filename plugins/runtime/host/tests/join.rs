//! ADR-0217: a follow-up sent while a turn runs joins that turn when its harness can take one mid-turn
//! (`runtime.followUpJoins`, on by default). A CLI that reads lines on an open stdin and echoes each one it takes
//! (`user_message`, as Claude Code's `--replay-user-messages`) is handed the follow-up instead of being interrupted:
//! taken before its result, the turn carries on with it; taken after (as its next turn), the turn waits for that
//! answer; never taken (it exits, or is stopped), the follow-up goes back to the queue, never lost.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::until;
use serde_json::{Value, json};
use wisp_kernel::BoxFuture;
use wisp_proc::Exit;
use wisp_proc::sim::{SimIo, SimProc};
use wisp_runtime::{Recorder, Runtime, repo::Repo, schema};
use wisp_runtime_api::commands::{FollowUpArgs, FollowedUp, StartArgs};
use wisp_runtime_api::harness::{
    HarnessFound, HarnessInfo, HarnessParser, HarnessRun, HarnessSys, Launch, ParserInput, ParserOutput, RunDriver, Stdin, pure,
    same_process,
};
use wisp_runtime_api::model::{Activity, Mode, SessionState, ToolKind, TurnStatus};
use wisp_runtime_api::{Harness, HarnessEvent};
use wisp_store::{Location, Store, SystemClock};

/// A harness whose CLI (`joiny`) keeps its input open for the turn when asked to (`HarnessRun::join`).
struct Joinish {
    info: HarnessInfo,
}

fn line(prompt: &str) -> Vec<u8> {
    format!("{}\n", prompt.replace('\n', " ")).into_bytes()
}

struct Lines;

impl HarnessParser for Lines {
    fn on(&mut self, input: ParserInput<'_>, _now: i64, out: &mut ParserOutput) {
        // ADR-0217: the follow-up as the next line on its open input
        if let ParserInput::Join(text) = input {
            out.write(line(text));
        }
        if let ParserInput::Stdout(l) = input
            && let Ok(e) = serde_json::from_str::<Value>(l).map_err(|_| ()).and_then(|v| HarnessEvent::from_v1(v).map_err(|_| ()))
        {
            out.emit(e);
        }
    }
}

impl Harness for Joinish {
    fn info(&self) -> &HarnessInfo {
        &self.info
    }
    fn detect<'a>(&'a self, _sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async { HarnessFound { available: true, ..HarnessFound::default() } })
    }
    fn launch(&self, run: &HarnessRun) -> wisp_kernel::Result<Launch> {
        let (args, stdin) = if run.join || run.keep_running {
            (vec!["--open".to_owned()], Stdin::Stream(line(&run.prompt)))
        } else {
            (Vec::new(), Stdin::Bytes(line(&run.prompt)))
        };
        Ok(Launch { program: "joiny".into(), args, stdin, ..Launch::default() })
    }
    fn driver(&self, _run: &HarnessRun) -> Box<dyn RunDriver> {
        pure(Lines)
    }
    fn joins(&self, live: &HarnessRun) -> bool {
        live.join
    }
    fn next_turn(&self, live: &HarnessRun, next: &HarnessRun) -> Option<Vec<u8>> {
        same_process(live, next).then(|| line(&next.prompt))
    }
}

async fn say(io: &SimIo, v: &Value) {
    io.print(format!("{v}\n").as_bytes()).await;
}

/// Its first line is the turn's prompt: `slow…` waits for another line (a tool under way), anything else is answered at
/// once. A line written mid-turn: `more…` is taken into the turn (echoed, then one answer for both); `late…` comes after
/// the answer (`anon…` too, echoed with no text) (it answers, then takes it as its next turn); `drop…` is never taken (it answers and exits); `hold…` is
/// never taken either (it keeps working until it is stopped). Without `--open` its input is closed after the prompt.
async fn joiny(mut io: SimIo) -> Exit {
    // the prompt of the turn under way, while one is
    let mut buf = Vec::new();
    let mut first: Option<String> = None;
    loop {
        tokio::select! {
            b = io.stdin.recv() => match b {
                Some(b) => buf.extend(b),
                // its input closed: a turn under way works on until it is stopped, as a CLI given its prompt does
                None if first.as_deref().is_some_and(|p| p.starts_with("slow")) => {
                    io.killed.cancelled().await;
                    return Exit { code: None, signal: Some("SIGTERM".into()) };
                }
                None => return Exit { code: Some(0), signal: None },
            },
            () = io.killed.cancelled() => return Exit { code: None, signal: Some("SIGTERM".into()) },
        }
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let l = String::from_utf8_lossy(&buf[..i]).into_owned();
            buf.drain(..=i);
            // a line with no turn under way is the next turn's prompt
            let Some(prompt) = first.clone() else {
                say(&io, &json!({ "type": "session", "id": "conv-1" })).await;
                if l.starts_with("slow") {
                    first = Some(l.clone());
                } else {
                    say(&io, &json!({ "type": "result", "text": format!("did: {l}"), "isError": false })).await;
                }
                continue;
            };
            if l.starts_with("more") || l.starts_with("late") || l.starts_with("anon") {
                first = None;
            }
            if l.starts_with("more") {
                say(&io, &json!({ "type": "user_message", "text": l })).await;
                say(&io, &json!({ "type": "result", "text": format!("did: {prompt} + {l}"), "isError": false })).await;
            } else if l.starts_with("late") || l.starts_with("anon") {
                say(&io, &json!({ "type": "result", "text": format!("did: {prompt}"), "isError": false })).await;
                // `anon…`: echoed without its text, as agy's `user_input` step is
                let echo = if l.starts_with("anon") { String::new() } else { l.clone() };
                say(&io, &json!({ "type": "user_message", "text": echo })).await;
                say(&io, &json!({ "type": "text", "text": format!("did: {l}") })).await;
                say(&io, &json!({ "type": "result", "text": format!("did: {l}"), "isError": false })).await;
            } else if l.starts_with("drop") {
                say(&io, &json!({ "type": "result", "text": format!("did: {prompt}"), "isError": false })).await;
                return Exit { code: Some(0), signal: None };
            }
        }
    }
}

struct Rig {
    rt: Arc<Runtime>,
    sim: SimProc,
}

async fn rig(settings: &[(&str, Value)]) -> Rig {
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    schema::install(&store).unwrap();
    let sim = SimProc::new().program("joiny", joiny);
    let settings: BTreeMap<String, Value> = settings.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect();
    let harness: Arc<dyn Harness> = Arc::new(Joinish {
        info: HarnessInfo { id: "joiny".into(), name: "Joiny".into(), system_prompt_flag: true, ..HarnessInfo::default() },
    });
    let host = Arc::new(Recorder { harnesses: vec![harness], settings, ..Recorder::default() });
    let rt = Runtime::new(Repo::new(store), host, Arc::new(sim.clone()), Arc::new(SystemClock));
    rt.start().await.unwrap();
    Rig { rt, sim }
}

impl Rig {
    /// A task whose first turn is under way (`slow…`), its CLI up and its conversation id in.
    async fn running(&self, prompt: &str) -> String {
        let start = StartArgs { prompt: prompt.into(), agent: Some("joiny".into()), cwd: Some(common::tmp()), ..StartArgs::default() };
        let id = self.rt.create(start).await.unwrap().id.0;
        until("the turn is under way", || {
            let (rt, id) = (self.rt.clone(), id.clone());
            async move { rt.live_pids().iter().any(|(t, _)| *t == id) }
        })
        .await;
        // its CLI has the prompt and reported its conversation
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        id
    }

    async fn follow(&self, id: &str, text: &str) -> FollowedUp {
        self.rt.follow_up(FollowUpArgs { id: id.into(), text: text.into(), ..FollowUpArgs::default() }).await.unwrap()
    }

    async fn turns_ended(&self, id: &str, n: usize) {
        until(&format!("{n} turns ended"), || {
            let (rt, id) = (self.rt.clone(), id.to_owned());
            async move {
                let turns = rt.turns(&id, None, None).await.unwrap();
                turns.iter().filter(|t| !t.status.is_live()).count() == n && rt.get(&id).await.unwrap().state != SessionState::Running
            }
        })
        .await;
    }

    async fn texts(&self, id: &str) -> Vec<String> {
        self.rt.turns(id, None, None).await.unwrap().into_iter().map(|t| t.text.unwrap_or_default()).collect()
    }

    /// The follow-ups the turn shows where they joined it.
    async fn joined_steps(&self, id: &str) -> Vec<String> {
        let t = self.rt.turns(id, None, Some(1)).await.unwrap().pop().unwrap();
        let _ = id;
        let steps = self.rt.activity(t.id.as_str(), None).await.unwrap().items;
        steps
            .into_iter()
            .filter_map(|s| match s.activity {
                Activity::Tool { tool: ToolKind::Answer, label, .. } if label.starts_with("You added: ") => Some(label),
                _ => None,
            })
            .collect()
    }
}

/// Taken mid-turn: one turn, one process, its answer the one after the follow-up, the follow-up shown in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_joins_the_running_turn() {
    let r = rig(&[]).await;
    let id = r.running("slow work").await;
    let t = r.rt.turns(&id, None, None).await.unwrap().pop().unwrap();
    assert_eq!(t.ext.get("wisp.runtime").and_then(|o| o.get("joins")), Some(&json!(true)), "the reply box knows it can be joined");
    let out = r.follow(&id, "more: also the tests").await;
    assert!(out.joins && !out.interrupts && out.queued.is_none() && out.turn_id.is_none(), "{out:?}");
    r.turns_ended(&id, 1).await;
    assert_eq!(r.texts(&id).await, ["did: slow work + more: also the tests"]);
    assert_eq!(r.joined_steps(&id).await, ["You added: more: also the tests"]);
    let t = r.rt.turns(&id, None, Some(1)).await.unwrap().pop().unwrap();
    assert_eq!(t.status, TurnStatus::Done);
    assert_eq!(r.sim.spawned().len(), 1);
    assert!(r.sim.spawned()[0].args.iter().any(|a| a == "--open"), "launched with its input open for the turn");
    assert_eq!(r.rt.get(&id).await.unwrap().queue.len(), 0, "nothing left in the queue");
}

/// Taken only after the CLI answered (it runs it as its next turn): this turn waits for that answer and ends with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_taken_after_the_answer_carries_the_turn_on() {
    let r = rig(&[]).await;
    let id = r.running("slow work").await;
    assert!(r.follow(&id, "late: and the docs").await.joins);
    r.turns_ended(&id, 1).await;
    assert_eq!(r.texts(&id).await, ["did: late: and the docs"], "the answer to the follow-up ends the turn, not the one before it");
    assert_eq!(r.sim.spawned().len(), 1);
    assert_eq!(r.rt.get(&id).await.unwrap().queue.len(), 0, "nothing left in the queue");
}

/// An echo that names no text (agy's) takes the oldest follow-up written.
#[tokio::test(flavor = "multi_thread")]
async fn an_echo_with_no_text_takes_the_oldest_follow_up() {
    let r = rig(&[]).await;
    let id = r.running("slow work").await;
    assert!(r.follow(&id, "anon: and the docs").await.joins);
    r.turns_ended(&id, 1).await;
    assert_eq!(r.texts(&id).await, ["did: anon: and the docs"]);
    assert_eq!(r.rt.get(&id).await.unwrap().queue.len(), 0, "taken, not queued again");
}

/// Never taken (the CLI answered and exited): the turn ends with its answer and the follow-up runs next, never lost.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_the_cli_never_took_runs_next() {
    let r = rig(&[]).await;
    let id = r.running("slow work").await;
    assert!(r.follow(&id, "drop: then this").await.joins);
    r.turns_ended(&id, 2).await;
    assert_eq!(r.texts(&id).await, ["did: slow work", "did: drop: then this"]);
    assert_eq!(r.sim.spawned().len(), 2, "its own turn, on a new process");
}

/// Stopped before the CLI took it: the follow-up is back in the queue, held as a Stop holds the rest.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_keeps_a_follow_up_the_cli_never_took() {
    let r = rig(&[]).await;
    let id = r.running("slow work").await;
    assert!(r.follow(&id, "hold: this one").await.joins);
    until("the follow-up reached the CLI", || {
        let (rt, id) = (r.rt.clone(), id.clone());
        async move {
            let t = rt.turns(&id, None, Some(1)).await.unwrap().pop().unwrap();
            rt.activity(t.id.as_str(), None)
                .await
                .unwrap()
                .items
                .iter()
                .any(|s| matches!(&s.activity, Activity::Tool { tool: ToolKind::Answer, label, .. } if label.starts_with("You added")))
        }
    })
    .await;
    r.rt.stop(&id, false).await.unwrap();
    r.turns_ended(&id, 1).await;
    until("the follow-up is queued again", || {
        let (rt, id) = (r.rt.clone(), id.clone());
        async move { rt.get(&id).await.unwrap().queue.len() == 1 }
    })
    .await;
    let s = r.rt.get(&id).await.unwrap();
    assert_eq!(s.queue[0].text, "hold: this one");
    assert!(s.queue_held, "nothing goes out by itself after a Stop");
    assert_eq!(r.sim.spawned().len(), 1);
}

/// Switched off (and no process kept between turns): a follow-up interrupts the running turn and runs as its own, as before.
#[tokio::test(flavor = "multi_thread")]
async fn switched_off_a_follow_up_interrupts() {
    let r = rig(&[("runtime.followUpJoins", json!(false)), ("runtime.keepRunning", json!(false))]).await;
    let id = r.running("slow work").await;
    let out = r.follow(&id, "more: also the tests").await;
    assert!(out.interrupts && !out.joins, "{out:?}");
    r.turns_ended(&id, 2).await;
    assert_eq!(r.texts(&id).await.last().map(String::as_str), Some("did: more: also the tests"));
    assert!(!r.sim.spawned()[0].args.iter().any(|a| a == "--open"), "its input closes after the prompt, as before");
}

/// A follow-up with a harness or model of its own, or an attachment, is no plain prompt: it interrupts.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_with_extras_interrupts() {
    let r = rig(&[]).await;
    let id = r.running("slow work").await;
    let args = FollowUpArgs { id: id.clone().into(), text: "more: in plan".into(), mode: Some(Mode::Plan), ..FollowUpArgs::default() };
    let out = r.rt.follow_up(args).await.unwrap();
    assert!(out.interrupts && !out.joins, "{out:?}");
}

/// With `runtime.keepRunning`, a turn a follow-up joined still parks its process, and the next turn reuses it.
#[tokio::test(flavor = "multi_thread")]
async fn a_joined_turn_keeps_its_process_for_the_next() {
    let r = rig(&[("runtime.keepRunning", json!(true))]).await;
    let id = r.running("slow work").await;
    assert!(r.follow(&id, "more: also the tests").await.joins);
    r.turns_ended(&id, 1).await;
    until("its process parked", || std::future::ready(r.rt.is_parked(&id))).await;
    let out = r.follow(&id, "then the docs").await;
    assert!(out.turn_id.is_some(), "{out:?}");
    r.turns_ended(&id, 2).await;
    assert_eq!(r.texts(&id).await, ["did: slow work + more: also the tests", "did: then the docs"]);
    assert_eq!(r.sim.spawned().len(), 1, "one process for both turns");
}
