//! ADR-0183: a task's harness process kept between its turns (`runtime.keepRunning`). A CLI that reads one prompt per
//! stdin line and answers each with a result stays up after its turn, and the task's next turn is written to it
//! instead of spawning a new one; Done, delete, a scheduled wake, an error and a run it can't take let it go.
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
use wisp_runtime_api::commands::{FollowUpArgs, RunPick, StartArgs};
use wisp_runtime_api::harness::{
    HarnessFound, HarnessInfo, HarnessModel, HarnessParser, HarnessRun, HarnessSys, Launch, ParserInput, ParserOutput, RunDriver, Stdin,
    pure, same_process,
};
use wisp_runtime_api::model::{SessionState, TurnStatus};
use wisp_runtime_api::{Harness, HarnessEvent};
use wisp_store::{Location, Store, SystemClock};

/// A harness whose CLI (`warm`) reads a prompt per stdin line when it is kept running, else one and exits.
struct Warmish {
    info: HarnessInfo,
}

impl Warmish {
    fn harness() -> Arc<dyn Harness> {
        Arc::new(Self {
            info: HarnessInfo {
                id: "warm".into(),
                name: "Warm CLI".into(),
                models: ["m1", "m2"]
                    .iter()
                    .map(|m| HarnessModel { id: (*m).into(), label: (*m).into(), hint: None, efforts: None, resolves: None })
                    .collect(),
                system_prompt_flag: true,
                ..HarnessInfo::default()
            },
        })
    }
}

fn line(prompt: &str) -> Vec<u8> {
    format!("{}\n", prompt.replace('\n', " ")).into_bytes()
}

struct Lines(bool);

impl HarnessParser for Lines {
    fn on(&mut self, input: ParserInput<'_>, _now: i64, out: &mut ParserOutput) {
        if let ParserInput::Stdout(l) = input
            && let Ok(e) = serde_json::from_str::<Value>(l).map_err(|_| ()).and_then(|v| HarnessEvent::from_v1(v).map_err(|_| ()))
        {
            self.0 |= e.is_result();
            out.emit(e);
        }
    }
}

impl Harness for Warmish {
    fn info(&self) -> &HarnessInfo {
        &self.info
    }
    fn detect<'a>(&'a self, _sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async { HarnessFound { available: true, ..HarnessFound::default() } })
    }
    fn launch(&self, run: &HarnessRun) -> wisp_kernel::Result<Launch> {
        let mut args = vec![format!("--model={}", run.model)];
        let stdin = if run.keep_running {
            args.push("--stay".into());
            Stdin::Stream(line(&run.prompt))
        } else {
            Stdin::Bytes(line(&run.prompt))
        };
        Ok(Launch { program: "warm".into(), args, stdin, ..Launch::default() })
    }
    fn driver(&self, _run: &HarnessRun) -> Box<dyn RunDriver> {
        pure(Lines(false))
    }
    fn next_turn(&self, live: &HarnessRun, next: &HarnessRun) -> Option<Vec<u8>> {
        same_process(live, next).then(|| line(&next.prompt))
    }
    fn interrupt(&self, live: &HarnessRun) -> Option<Vec<u8>> {
        live.keep_running.then(|| line("!interrupt"))
    }
}

/// Each line on stdin is a turn: `fail…` errors, `slow…` waits for `!interrupt` (then ends its turn with what it has),
/// anything else is answered. Without `--stay` it ends after one.
async fn warm_cli(mut io: SimIo) -> Exit {
    let stay = io.args.iter().any(|a| a == "--stay");
    let mut buf = Vec::new();
    loop {
        tokio::select! {
            b = io.stdin.recv() => match b {
                Some(b) => buf.extend(b),
                None => return Exit { code: Some(0), signal: None },
            },
            () = io.killed.cancelled() => return Exit { code: None, signal: Some("SIGTERM".into()) },
        }
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let prompt = String::from_utf8_lossy(&buf[..i]).into_owned();
            buf.drain(..=i);
            if prompt == "!interrupt" {
                // as Claude Code does mid-tool: the interrupted turn's result is an error, and the process goes on
                io.print(format!("{}\n", json!({ "type": "result", "text": "cut short", "isError": true })).as_bytes()).await;
                continue;
            }
            io.print(format!("{}\n", json!({ "type": "session", "id": "conv-1" })).as_bytes()).await;
            if prompt.starts_with("slow") {
                continue;
            }
            let failed = prompt.starts_with("fail");
            let result = json!({ "type": "result", "text": format!("did: {prompt}"), "isError": failed });
            io.print(format!("{result}\n").as_bytes()).await;
            if !stay {
                return Exit { code: Some(0), signal: None };
            }
        }
    }
}

struct Rig {
    rt: Arc<Runtime>,
    sim: SimProc,
}

async fn rig(keep: bool) -> Rig {
    rig_with(Some(keep)).await
}

/// `keep`: the switch as the user set it, None untouched.
async fn rig_with(keep: Option<bool>) -> Rig {
    rig_on(keep, None, Arc::new(SystemClock)).await
}

/// `minutes`: `runtime.keepRunningFor` as the user set it.
async fn rig_on(keep: Option<bool>, minutes: Option<i64>, clock: Arc<dyn wisp_kernel::Clock>) -> Rig {
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    schema::install(&store).unwrap();
    let sim = SimProc::new().program("warm", warm_cli);
    let mut settings = BTreeMap::from([("runtime.keepRunningMax".to_owned(), json!(2))]);
    settings.extend(keep.map(|k| ("runtime.keepRunning".to_owned(), json!(k))));
    settings.extend(minutes.map(|m| ("runtime.keepRunningFor".to_owned(), json!(m))));
    let host = Arc::new(Recorder { harnesses: vec![Warmish::harness()], settings, ..Recorder::default() });
    let rt = Runtime::new(Repo::new(store), host, Arc::new(sim.clone()), clock);
    rt.start().await.unwrap();
    Rig { rt, sim }
}

impl Rig {
    async fn task(&self, prompt: &str) -> String {
        let start = StartArgs { prompt: prompt.into(), agent: Some("warm".into()), cwd: Some(common::tmp()), ..StartArgs::default() };
        let id = self.rt.create(start).await.unwrap().id.0;
        self.turns_ended(&id, 1).await;
        id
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

    async fn follow(&self, id: &str, text: &str, run: Option<RunPick>) {
        let n = self.rt.turns(id, None, None).await.unwrap().len();
        self.rt.follow_up(FollowUpArgs { id: id.into(), text: text.into(), run, ..FollowUpArgs::default() }).await.unwrap();
        self.turns_ended(id, n + 1).await;
    }

    fn parked(&self, id: &str) -> bool {
        self.rt.is_parked(id)
    }

    async fn parked_soon(&self, id: &str) {
        until("its process parked", || std::future::ready(self.parked(id))).await;
    }

    async fn gone_soon(&self, id: &str) {
        until("its process gone", || std::future::ready(!self.parked(id))).await;
    }

    async fn last_text(&self, id: &str) -> String {
        let t = self.rt.turns(id, None, Some(1)).await.unwrap().pop().unwrap();
        assert_eq!(t.status, TurnStatus::Done, "{t:?}");
        t.text.unwrap_or_default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_reuses_the_parked_process() {
    let r = rig(true).await;
    let id = r.task("fix the login").await;
    r.parked_soon(&id).await;
    r.follow(&id, "now the tests", None).await;
    r.follow(&id, "and the docs", None).await;
    assert_eq!(r.sim.spawned().len(), 1, "one process for three turns");
    assert_eq!(r.last_text(&id).await, "did: and the docs", "the third turn's own answer");
    r.parked_soon(&id).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn switched_off_every_turn_spawns() {
    let r = rig(false).await;
    let id = r.task("fix the login").await;
    r.follow(&id, "now the tests", None).await;
    assert_eq!(r.sim.spawned().len(), 2);
    assert!(!r.sim.spawned()[0].args.iter().any(|a| a == "--stay"));
    assert!(!r.parked(&id));
}

#[tokio::test(flavor = "multi_thread")]
async fn on_by_default_a_follow_up_reuses_the_process() {
    let r = rig_with(None).await;
    let id = r.task("fix the login").await;
    r.parked_soon(&id).await;
    r.follow(&id, "now the tests", None).await;
    assert_eq!(r.sim.spawned().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_run_lets_the_parked_process_go() {
    let r = rig(true).await;
    let id = r.task("fix the login").await;
    r.parked_soon(&id).await;
    let other = RunPick { model: Some("m2".into()), ..RunPick::default() };
    r.follow(&id, "on the other model", Some(other)).await;
    let spawned = r.sim.spawned();
    assert_eq!(spawned.len(), 2, "a new process for the new model");
    assert!(spawned[1].args.iter().any(|a| a == "--model=m2"), "{:?}", spawned[1].args);
    assert_eq!(r.last_text(&id).await, "did: on the other model");
}

#[tokio::test(flavor = "multi_thread")]
async fn done_delete_and_a_scheduled_wake_let_it_go() {
    let r = rig(true).await;
    let done = r.task("one").await;
    r.parked_soon(&done).await;
    r.rt.set_state(&done, SessionState::Done).await.unwrap();
    r.gone_soon(&done).await;

    let deleted = r.task("two").await;
    r.parked_soon(&deleted).await;
    r.rt.delete(&deleted).await.unwrap();
    assert!(!r.parked(&deleted), "a delete waits for it to go");

    let woken = r.task("three").await;
    r.parked_soon(&woken).await;
    r.rt.scheduled(&woken);
    r.gone_soon(&woken).await;
    // its next turn (the wake) starts a new process
    r.follow(&woken, "woke up", None).await;
    assert_eq!(r.sim.spawned().len(), 4);
}

/// A worktree about to be removed: Windows refuses to delete a folder a process works in.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_to_remove_lets_its_process_go() {
    let r = rig(true).await;
    let id = r.task("one").await;
    r.parked_soon(&id).await;
    r.rt.let_go(&std::path::Path::new(&common::tmp()).join("elsewhere").to_string_lossy()).await;
    assert!(r.parked(&id), "another folder's removal leaves it");
    r.rt.let_go(&common::tmp()).await;
    assert!(!r.parked(&id));
    // the task goes on in a new process
    r.follow(&id, "and the docs", None).await;
    assert_eq!(r.sim.spawned().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_or_stop_is_not_parked() {
    let r = rig(true).await;
    let id = r.task("fail at once").await;
    // the failed turn's process isn't kept: the next turn is a new one
    r.follow(&id, "try again", None).await;
    assert_eq!(r.sim.spawned().len(), 2);
    r.parked_soon(&id).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_idlest_goes_past_the_cap() {
    let r = rig(true).await;
    let a = r.task("a").await;
    r.parked_soon(&a).await;
    let b = r.task("b").await;
    r.parked_soon(&b).await;
    let c = r.task("c").await;
    r.parked_soon(&c).await;
    r.gone_soon(&a).await;
    assert!(r.parked(&b) && r.parked(&c), "keepRunningMax 2: the oldest went");
}

/// Ten minutes without a follow-up unless the user says, and the next one starts a new process on the same session.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_waited_too_long_goes() {
    let clock = wisp_testkit::FakeClock::at(1_700_000_000_000);
    let r = rig_on(None, None, clock.service()).await;
    let id = r.task("a").await;
    r.parked_soon(&id).await;
    minutes(&clock, 9).await;
    assert!(r.parked(&id), "not before its ten minutes");
    minutes(&clock, 1).await;
    r.gone_soon(&id).await;
    r.follow(&id, "still there?", None).await;
    assert_eq!(r.sim.spawned().len(), 2);
    assert_eq!(r.last_text(&id).await, "did: still there?");
}

#[tokio::test(flavor = "multi_thread")]
async fn zero_minutes_is_no_limit_and_a_call_has_none() {
    let clock = wisp_testkit::FakeClock::at(1_700_000_000_000);
    let r = rig_on(None, Some(0), clock.service()).await;
    let id = r.task("a").await;
    r.parked_soon(&id).await;
    minutes(&clock, 30).await;
    assert!(r.parked(&id));
    let r = rig_on(None, Some(1), clock.service()).await;
    let call = StartArgs {
        prompt: "[the call starts]".into(),
        agent: Some("warm".into()),
        cwd: Some(common::tmp()),
        talk: true,
        ..StartArgs::default()
    };
    let id = r.rt.create(call).await.unwrap().id.0;
    r.turns_ended(&id, 1).await;
    r.parked_soon(&id).await;
    minutes(&clock, 5).await;
    assert!(r.parked(&id));
}

/// A minute at a time, as the parked process looks at its limit.
async fn minutes(clock: &wisp_testkit::FakeClock, n: u32) {
    for _ in 0..n {
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        clock.advance(60_000);
    }
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
}

/// A follow-up that interrupts a running turn (the default) ends that turn in place: the same process takes it.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupting_follow_up_keeps_the_process() {
    let r = rig(true).await;
    let start = StartArgs { prompt: "slow work".into(), agent: Some("warm".into()), cwd: Some(common::tmp()), ..StartArgs::default() };
    let id = r.rt.create(start).await.unwrap().id.0;
    until("the slow turn is under way and resumable", || {
        let (rt, id) = (r.rt.clone(), id.clone());
        async move { rt.get(&id).await.unwrap().resume_id.is_some() || rt.live_pids().iter().any(|(t, _)| *t == id) }
    })
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    r.rt.follow_up(FollowUpArgs { id: id.clone().into(), text: "faster".into(), ..FollowUpArgs::default() }).await.unwrap();
    r.turns_ended(&id, 2).await;
    assert_eq!(r.sim.spawned().len(), 1, "the interrupted process took the follow-up");
    assert_eq!(r.last_text(&id).await, "did: faster");
    r.parked_soon(&id).await;
}

/// ADR-0277: one that does short jobs too keeps its task's mode, only the argument makes it one, and in Plan it only talks.
#[tokio::test(flavor = "multi_thread")]
async fn a_talking_run_that_works_keeps_its_mode() {
    use wisp_runtime_api::model::Mode;
    let r = rig(false).await;
    let start = |mode, works| StartArgs {
        prompt: "[the call starts]".into(),
        agent: Some("warm".into()),
        cwd: Some(common::tmp()),
        mode: Some(mode),
        talk: true,
        works,
        ext: BTreeMap::from([("wisp.runtime".to_owned(), json!({ "works": true }))]),
        ..StartArgs::default()
    };
    for (mode, works, runs, does) in
        [(Mode::Edits, true, Mode::Edits, true), (Mode::Plan, true, Mode::Plan, false), (Mode::Edits, false, Mode::Plan, false)]
    {
        let id = r.rt.create(start(mode, works)).await.unwrap().id.0;
        r.turns_ended(&id, 1).await;
        let s = r.rt.get(&id).await.unwrap();
        assert!(s.talks());
        assert_eq!((s.mode, s.works()), (runs, does), "{mode:?} {works}");
    }
}

/// ADR-0242: the agent on a call keeps its process from answer to answer though the setting is off and it reads, and lets
/// it go once the call hangs up (Done). It hears its call's rules, not wisp's, and never leaves Plan.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_only_talks_stays_up_until_it_is_done() {
    let r = rig(false).await;
    let start = StartArgs {
        prompt: "[the call starts]".into(),
        agent: Some("warm".into()),
        cwd: Some(common::tmp()),
        mode: Some(wisp_runtime_api::model::Mode::Auto),
        talk: true,
        ..StartArgs::default()
    };
    let id = r.rt.create(start).await.unwrap().id.0;
    r.turns_ended(&id, 1).await;
    r.parked_soon(&id).await;
    r.follow(&id, "how is it going", None).await;
    assert_eq!(r.sim.spawned().len(), 1, "one process for the whole call");
    let s = r.rt.get(&id).await.unwrap();
    assert!(s.talks());
    assert_eq!(s.mode, wisp_runtime_api::model::Mode::Plan);
    r.parked_soon(&id).await;
    r.rt.set_state(&id, SessionState::Done).await.unwrap();
    r.gone_soon(&id).await;
    // a task can't make itself one by writing the slot
    let ext = BTreeMap::from([("wisp.runtime".to_owned(), json!({ "talk": true }))]);
    let plain = StartArgs { prompt: "x".into(), agent: Some("warm".into()), cwd: Some(common::tmp()), ext, ..StartArgs::default() };
    let id = r.rt.create(plain).await.unwrap().id.0;
    assert!(!r.rt.get(&id).await.unwrap().talks());
    r.turns_ended(&id, 1).await;
}

/// A call's agent runs none of the repo's own programs, so trust has nothing to ask about: held for it, the call rang and
/// nobody ever answered. A plain task in Plan is still asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_only_talks_is_never_held_for_the_repos_programs() {
    let sim = SimProc::new().program("warm", warm_cli);
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    schema::install(&store).unwrap();
    let host = Arc::new(Recorder { harnesses: vec![Warmish::harness()], hold: Some("trust".into()), ..Recorder::default() });
    let rt = Runtime::new(Repo::new(store), host, Arc::new(sim.clone()), Arc::new(SystemClock));
    rt.start().await.unwrap();
    let r = Rig { rt, sim };
    let start = |talk| StartArgs {
        prompt: "[the call starts]".into(),
        agent: Some("warm".into()),
        cwd: Some(common::tmp()),
        mode: Some(wisp_runtime_api::model::Mode::Plan),
        talk,
        ..StartArgs::default()
    };
    let plain = r.rt.create(start(false)).await.unwrap().id.0;
    assert_eq!(r.rt.turns(&plain, None, None).await.unwrap()[0].status, TurnStatus::Held);
    let id = r.rt.create(start(true)).await.unwrap().id.0;
    r.turns_ended(&id, 1).await;
    assert_eq!(r.last_text(&id).await, "did: [the call starts]");
}

/// ADR-0267: a call that is over works from the next message on: New task's mode, a new conversation told what was said, and
/// wisp's rules again.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_that_is_over_is_put_to_work() {
    let r = rig(false).await;
    let call = StartArgs {
        prompt: "[the call starts]".into(),
        agent: Some("warm".into()),
        effort: Some("low".into()),
        cwd: Some(common::tmp()),
        talk: true,
        ..StartArgs::default()
    };
    let id = r.rt.create(call).await.unwrap().id;
    r.turns_ended(id.as_str(), 1).await;
    r.rt.set_state(id.as_str(), wisp_runtime_api::model::SessionState::Done).await.unwrap();
    let work = || wisp_runtime_api::commands::PutToWorkArgs { id: id.clone(), ..Default::default() };
    r.rt.put_to_work(work()).await.unwrap();
    let s = r.rt.get(id.as_str()).await.unwrap();
    assert!(!s.talks() && s.resume_id.is_none() && s.effort != "low");
    assert_eq!(s.mode, wisp_runtime_api::model::Mode::Auto);
    // what you pick stays: put to work once
    r.rt.set_mode(id.as_str(), wisp_runtime_api::model::Mode::Edits).await.unwrap();
    r.rt.put_to_work(work()).await.unwrap();
    assert_eq!(r.rt.get(id.as_str()).await.unwrap().mode, wisp_runtime_api::model::Mode::Edits);
    r.rt.follow_up(FollowUpArgs { id: id.clone(), text: "fix it".into(), ..FollowUpArgs::default() }).await.unwrap();
    r.turns_ended(id.as_str(), 2).await;
    assert_eq!(r.sim.spawned().len(), 2, "not the process that only talked");
}

/// ADR-0270: hanging up stops the answer being said; the task says that, not that you stopped a run you can pick back up.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_the_hang_up_cut_isnt_a_run_you_stopped() {
    let r = rig(false).await;
    let call =
        StartArgs { prompt: "slow words".into(), agent: Some("warm".into()), cwd: Some(common::tmp()), talk: true, ..StartArgs::default() };
    let id = r.rt.create(call).await.unwrap().id;
    until("it is speaking", || {
        let (rt, id) = (r.rt.clone(), id.clone());
        async move { rt.get(id.as_str()).await.unwrap().resume_id.is_some() }
    })
    .await;
    r.rt.stop(id.as_str(), true).await.unwrap();
    r.turns_ended(id.as_str(), 1).await;
    let said = r.rt.turns(id.as_str(), None, None).await.unwrap()[0].presentation.clone().unwrap();
    assert_eq!(said.blocks[0]["title"], "Cut short", "{:?}", said.blocks);
}
