//! size-ok: one run from start to its end (start, drive, its view on the task, status, stop) with its tests
//! A run (ADR-0028, ADR-0119): starting it, driving it until every step ended, stopping it, and what it reads back.
//!
//! A run belongs to a task, its owner: the task whose agent started it (an agent's run is always its own task's),
//! the task the user named, or else a held task made for it (`wisp run <name>` from a shell). Its steps are the
//! owner's children; where it stands is written to the owner's `ext["wisp.workflows"].runs` (one view per run, the
//! last few kept), so the task's page shows it live and every frontend reads it the same way. When it ends, the owner
//! is sent every step's result as a follow-up (queued behind a turn that's running): the agent that started it picks
//! up from there, as Claude Code's workflows tell their lead.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Map, Value, json};
use tokio::sync::{Mutex as AsyncMutex, broadcast, mpsc, oneshot};
use wisp_kernel::{Call, Ctx, Result, WireError};
use wisp_runtime_api::commands as r;
use wisp_runtime_api::spec::Lineage;
use wisp_runtime_api::{Mode, Session, SessionId, SessionState, Turn, TurnStatus};
use wisp_store::Store;
use wisp_workflows_api::{EXT, EditArgs, RunArgs, Started, StepState, WorkflowEnded, WorkflowSpec, WorkflowStarted};
use wisp_workflows_core::{Action, Run, check, output_of};

/// How often a run looks at its steps when nothing woke it (timeouts).
const LOOK_MS: u64 = 2_000;
/// How long a step stopped for its timeout is waited on to end (its turn's cost counted) before it's failed anyway.
const STOP_WAIT_MS: i64 = 30_000;
/// The runs a task keeps in its view (the newest).
const KEEP: usize = 8;
/// How much of a step's answer the owner is sent when the run ends (its task holds the rest).
const SAY_CHARS: usize = 700;
/// How much of a step's output the task's view carries.
const VIEW_CHARS: usize = 240;
/// A step's whole output is kept on the view up to this size (JSON).
const OUT_KEPT: usize = 16_384;

/// The task of every turn that ended, for the runs to wake on. What a step cost is read from its task's turns when it
/// ends, not summed from these: a wake missed (a lagged receiver) or one that came after its step was finished (a
/// timeout's stopped turn) went uncounted, and the budget ran past.
pub(crate) type Ended = broadcast::Sender<String>;

/// What a run's driver is told while it goes: stop, or a change (ADR-0121) with who made it, the mode its steps
/// may run at (an agent's: its task's), and where to say whether it took.
pub(crate) enum Ctl {
    Stop,
    Edit(Box<EditArgs>, String, Option<Mode>, oneshot::Sender<std::result::Result<(), String>>),
    /// a copy of the run as it stands now (`workflows.why` and the other read-backs of a run going here)
    Peek(oneshot::Sender<Run>),
}

/// A run that is going: whose it is, and how to reach its driver.
struct Live {
    owner: String,
    ctl: mpsc::UnboundedSender<Ctl>,
}

/// The runs ended here kept to start again (a retry or a step added after the end), the newest few.
const KEEP_ENDED: usize = 16;

pub(crate) struct State {
    pub(crate) ended: Ended,
    live: Mutex<BTreeMap<String, Live>>,
    /// ended runs that a retry or an added step can start again (ADR-0121)
    done: Mutex<Vec<(RunCtx, Run)>>,
    /// one writer of a task's `runs` at a time: each write reads the slot, changes its run, and writes it back
    slots: AsyncMutex<()>,
}

impl State {
    pub(crate) fn new() -> Self {
        Self {
            ended: broadcast::channel(256).0,
            live: Mutex::new(BTreeMap::new()),
            done: Mutex::new(Vec::new()),
            slots: AsyncMutex::new(()),
        }
    }

    /// Whether a run of `task`'s is going here (its task stays in Working on it).
    pub(crate) fn owns_live(&self, task: &str) -> bool {
        self.live.lock().unwrap_or_else(PoisonError::into_inner).values().any(|l| l.owner == task)
    }

    /// Stops every run of `task`'s going here (you stopped the task); true when there was one.
    pub(crate) fn stop_owned(&self, task: &str) -> bool {
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let mut any = false;
        for l in live.values().filter(|l| l.owner == task) {
            let _ = l.ctl.send(Ctl::Stop);
            any = true;
        }
        any
    }

    fn owner_of(&self, run: &str) -> Option<String> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner).get(run).map(|l| l.owner.clone())
    }

    /// A run going here: its task, and how to reach its driver.
    pub(crate) fn live_run(&self, run: &str) -> Option<(String, mpsc::UnboundedSender<Ctl>)> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner).get(run).map(|l| (l.owner.clone(), l.ctl.clone()))
    }

    /// A copy of a run that ended here and is kept to start again (the read-backs of a run, ADR-0204).
    pub(crate) fn ended_copy(&self, run: &str) -> Option<Run> {
        self.done.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(rc, _)| rc.id == run).map(|(_, r)| r.clone())
    }

    /// The task of a run that ended here and is kept to start again.
    pub(crate) fn ended_owner(&self, run: &str) -> Option<String> {
        self.done.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(rc, _)| rc.id == run).map(|(rc, _)| rc.owner.clone())
    }

    fn keep_ended(&self, rc: RunCtx, run: Run) {
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        done.retain(|(x, _)| x.id != rc.id);
        done.push((rc, run));
        if done.len() > KEEP_ENDED {
            done.remove(0);
        }
    }

    fn take_ended(&self, run: &str) -> Option<(RunCtx, Run)> {
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        let at = done.iter().position(|(rc, _)| rc.id == run)?;
        Some(done.remove(at))
    }
}

/// A node's `mode:` as runtime names it (`plan`, `edits`, `auto`); a wrong one fails the step, as runtime's own
/// check of the args did.
pub(crate) fn mode_of(m: &str) -> std::result::Result<Option<Mode>, String> {
    if m.is_empty() {
        return Ok(None);
    }
    serde_json::from_value(json!(m)).map(Some).map_err(|_| format!("{m:?} isn't a mode (plan, edits or auto)"))
}

fn some(v: &str) -> Option<String> {
    (!v.is_empty()).then(|| v.to_owned())
}

/// A wire name (`running`, `done`, …) of a runtime enum.
fn wire_name<T: serde::Serialize>(v: T) -> String {
    serde_json::to_value(v).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Every step at most `cap` (ADR-0112: an agent never raises a mode): a step that says none, or more, runs at `cap`.
pub(crate) fn cap_modes(spec: &mut WorkflowSpec, cap: Mode) {
    for s in spec.tasks.values_mut() {
        cap_step(s, cap);
    }
}

/// One step at most `cap`.
pub(crate) fn cap_step(s: &mut wisp_workflows_api::StepSpec, cap: Mode) {
    let over = match mode_of(&s.mode) {
        Ok(Some(m)) => m.rank() > cap.rank(),
        Ok(None) => true,
        // a wrong one fails its step, as it does in any run
        Err(_) => false,
    };
    if over {
        s.mode = wire_name(cap);
    }
}

/// What a run's steps are made with: its id, the task they go under, and where they run.
#[derive(Debug, Clone)]
pub(crate) struct RunCtx {
    pub(crate) id: String,
    pub(crate) owner: String,
    /// the owner is a held task made for this run (it ends with the run, and nothing is sent to it)
    held: bool,
    pub(crate) name: String,
    project: String,
    notify: bool,
    started_at: i64,
    /// the workflow as it was given (the view's Copy as workflow)
    spec: Value,
    /// the trigger that started the run: its steps carry it, so their events never fire it again
    triggered_by: Option<String>,
    /// breakpoints: the steps (or node ids) whose task is made held (ADR-0204)
    pub(crate) pause: Vec<String>,
    /// the next seq of the run's trace (ADR-0204)
    pub(crate) trace_seq: i64,
}

/// The child task's args for a node (Err: why it can't start).
fn child_args(run: &Run, rc: &RunCtx, node: &str, prompt: String, steps: Vec<String>) -> std::result::Result<r::StartArgs, String> {
    let n = run.nodes.iter().find(|n| n.id == node).map(|n| n.spec.clone()).unwrap_or_default();
    let cwd = if n.project.is_empty() { rc.project.as_str() } else { n.project.as_str() };
    let what = if n.title.is_empty() { node.to_owned() } else { format!("{} · {node}", n.title) };
    Ok(r::StartArgs {
        prompt,
        title: Some(format!("{} · {what}", rc.name)),
        parent_id: Some(SessionId(rc.owner.clone())),
        // the run's task, as runtime reads it: a step made under a task an agent was held to is held to it too
        lineage: Lineage { workflow_run: Some(rc.owner.clone()), triggered_by: rc.triggered_by.clone(), ..Lineage::default() },
        ext: [(EXT.to_owned(), json!({ "run": rc.id, "node": node }))].into(),
        agent: some(&n.agent),
        model: some(&n.model),
        effort: some(&n.effort),
        mode: mode_of(&n.mode)?,
        cwd: some(cwd),
        steps,
        goal: n.goal.clone(),
        worktree: n.worktree,
        // a breakpoint: its prompt waits on its task until you start it (ADR-0204)
        hold: paused(rc, run, node),
        ..r::StartArgs::default()
    })
}

/// Whether node `node` is a breakpoint of the run (named by its step or its id).
fn paused(rc: &RunCtx, run: &Run, node: &str) -> bool {
    let step = run.nodes.iter().find(|n| n.id == node).map(|n| n.step.as_str()).unwrap_or_default();
    rc.pause.iter().any(|p| p == node || p == step)
}

/// At most `n` characters of `s`, with … when it was cut.
fn short(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(n).collect();
    out.push('…');
    out
}

/// A step's output in a line: its text, else its fields as JSON.
pub(crate) fn output_line(output: &Value, n: usize) -> String {
    match output {
        Value::Null => String::new(),
        Value::String(s) => short(s, n),
        // an answer's words (its hero and text); a structured output keeps its fields even with its text beside them (it
        // showed only "All done." once every output carried `text`; workflows QA round 15)
        Value::Object(o) if o.contains_key("text") && o.keys().all(|k| matches!(k.as_str(), "text" | "status" | "title" | "summary")) => {
            let lead = ["title", "summary"].iter().find_map(|k| o.get(*k).and_then(Value::as_str));
            short(lead.unwrap_or_else(|| o.get("text").and_then(Value::as_str).unwrap_or_default()), n)
        }
        // a structured output: its fields in words (`file: one.txt · lines: 3`), a nested value as JSON
        Value::Object(o) => short(
            &o.iter()
                .filter(|(k, _)| *k != "text")
                .map(|(k, v)| match v {
                    Value::String(s) => format!("{k}: {s}"),
                    Value::Array(a) => format!("{k}: {} items", a.len()),
                    other => format!("{k}: {other}"),
                })
                .collect::<Vec<_>>()
                .join(" · "),
            n,
        ),
        other => short(&other.to_string(), n),
    }
}

/// The run as its task's view shows it (`ext["wisp.workflows"].runs[]`): each step with its phase, agent, state, task,
/// times, cost and a line of its output.
/// A step whose turn is held before it starts carries why (`held`): the board shows it waiting, not working.
fn view(run: &Run, rc: &RunCtx, state: &str, notes: &[String], ended_at: Option<i64>, holds: &BTreeMap<String, String>) -> Value {
    let mut steps = run.report();
    for s in steps.as_array_mut().into_iter().flatten() {
        let line = output_line(s.get("output").unwrap_or(&Value::Null), VIEW_CHARS);
        if let Some(o) = s.as_object_mut() {
            // the whole output when it's small, so a run wisp's stop cut picks back up with what its steps said
            let out = o.remove("output").unwrap_or_default();
            if out.to_string().len() <= OUT_KEPT {
                o.insert("out".into(), out);
            }
            o.insert("said".into(), json!(line));
            if let Some(why) = o.get("id").and_then(Value::as_str).and_then(|id| holds.get(id))
                && o.get("state").and_then(Value::as_str) == Some("running")
            {
                o.insert("held".into(), json!(why));
            }
            if let Some(item) = o.get("item").filter(|v| !v.is_null() && !v.is_string()).cloned() {
                o.insert("item".into(), json!(short(&item.to_string(), 80)));
            }
        }
    }
    let total = run.nodes.len();
    let done = run.runs.values().filter(|r| matches!(r.state, StepState::Done | StepState::Failed | StepState::Skipped)).count();
    let mut phases: Vec<String> = Vec::new();
    for n in &run.nodes {
        if !phases.contains(&n.spec.phase) {
            phases.push(n.spec.phase.clone());
        }
    }
    json!({
        "id": rc.id, "workflow": rc.name, "state": state, "cost": run.cost(), "budget": run.spec.budget.as_ref().and_then(|b| b.get("usd")),
        "description": run.spec.description, "steps": steps, "phases": phases, "notes": notes.iter().cloned().chain(run.left_out()).collect::<Vec<_>>(), "done": done, "total": total,
        "startedAt": rc.started_at, "endedAt": ended_at, "held": rc.held, "spec": rc.spec,
        // what picking it back up needs (workflows QA 2026-12-01: a cut run could only start over)
        "inputs": run.inputs, "now": run.spec, "project": rc.project, "notify": rc.notify, "triggeredBy": rc.triggered_by,
        "pause": rc.pause,
        // the task it runs under: `wisp wait <run>` follows it there (workflows QA round 7)
        "owner": rc.owner,
    })
}

/// Writes the run's view into its owner's slot (the other runs kept; a held run task also carries it at the top, as
/// `wisp run --wait` reads it).
async fn write_view(ctx: &Ctx, call: &Call, st: &State, rc: &RunCtx, v: Value) {
    let _one = st.slots.lock().await;
    let id = SessionId(rc.owner.clone());
    // a write over a slot that changed since it was read (another plugin's step slot, a restart's fix) reads it again
    for _ in 0..3 {
        let Ok(t) = ctx.run::<r::Get>(call, r::IdArgs { id: id.clone() }).await else { return };
        let was = t.ext.get(EXT).cloned().unwrap_or(Value::Null);
        let slot = with_run(&was, &v, rc.held);
        let a = r::SetExtArgs { id: id.clone(), plugin: EXT.into(), value: slot, expect: Some(r::ExtExpect { value: was }) };
        match ctx.run::<r::SetExt>(call, a).await {
            Ok(_) => return,
            Err(err) if err.code == wisp_kernel::Code::Conflict => {}
            Err(err) => {
                tracing::warn!(error = %err.message, task = rc.owner, "workflows: runtime.setExt");
                return;
            }
        }
    }
}

/// `was` (a task's slot) with run `v` in its `runs`: replaced, or added (the newest few kept; one still going never
/// dropped). A held run task also carries the view at the top.
fn with_run(was: &Value, v: &Value, held: bool) -> Value {
    let mut slot = Some(was.clone()).filter(Value::is_object).unwrap_or_else(|| json!({}));
    let id = v.get("id").and_then(Value::as_str);
    let mut runs: Vec<Value> = slot.get("runs").and_then(Value::as_array).cloned().unwrap_or_default();
    match runs.iter_mut().find(|x| x.get("id").and_then(Value::as_str) == id) {
        Some(x) => x.clone_from(v),
        None => runs.push(v.clone()),
    }
    while runs.len() > KEEP {
        let Some(i) = runs.iter().position(|x| x.get("state").and_then(Value::as_str) != Some("running")) else { break };
        runs.remove(i);
    }
    if let Some(o) = slot.as_object_mut() {
        o.insert("runs".into(), Value::Array(runs));
        if held {
            for k in ["workflow", "state", "cost", "steps", "notes"] {
                o.insert(k.into(), v.get(k).cloned().unwrap_or(Value::Null));
            }
        }
    }
    slot
}

pub(crate) async fn set_state(ctx: &Ctx, call: &Call, id: &str, state: SessionState) {
    if let Err(err) = ctx.run::<r::SetState>(call, r::SetStateArgs { id: SessionId(id.to_owned()), state }).await {
        tracing::warn!(error = %err.message, task = id, "workflows: runtime.setState");
    }
}

/// How a step's task stands at a look.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Look {
    /// still working, or waiting on you; `held`: its turn waits before it starts (a limit, trust, the plan), and why
    Going {
        held: Option<String>,
    },
    Ended {
        ok: bool,
        output: Value,
        why: String,
    },
    /// it couldn't be read just now: looked at again next time
    Retry,
}

/// How the node's task stands (`goal`: the step has a goal of its own, judged before the step counts as done), and
/// what its turns cost so far (read once it's seen ending; 0 while it goes).
async fn ended(ctx: &Ctx, call: &Call, task: &str, goal: bool) -> (Look, f64, &'static str) {
    let id = SessionId(task.to_owned());
    let t = match ctx.run::<r::Get>(call, r::IdArgs { id: id.clone() }).await {
        Ok(t) => t,
        Err(e) => return (unread(&e), 0.0, "nothing"),
    };
    // a goal that stalled asks you on its task (Waiting): the step has failed all the same, so it's read before busy
    if let Some(going) = busy(&t).filter(|_| !(goal && goal_failed(&t).is_some())) {
        return (going, 0.0, "nothing");
    }
    let turns = match ctx.run::<r::Turns>(call, r::TurnsArgs { id, before: None, limit: None, masked: None }).await {
        Ok(turns) => turns,
        Err(e) => return (unread(&e), 0.0, "nothing"),
    };
    let cost = cost_of(&turns);
    let source =
        turns.last().and_then(|l| serde_json::to_value(l).ok()).map_or("nothing", |l| wisp_workflows_core::trace::output_source(&l));
    let seen = look(&t, turns.last(), goal);
    // nothing judges it (the goal plugin is off): its turn's outcome stands, or the step waited for ever
    if goal && seen == (Look::Going { held: None }) && goal_of(&t).is_none_or(|g| g.state.is_empty()) && !goal_on(ctx, call).await {
        return (look(&t, turns.last(), false), cost, source);
    }
    (seen, cost, source)
}

/// What a step's task cost: every turn of it, as the store has them.
pub(crate) fn cost_of(turns: &[Turn]) -> f64 {
    turns.iter().filter_map(|t| t.stats.as_ref().and_then(|s| s.cost_usd)).filter(|c| c.is_finite() && *c > 0.0).sum()
}

/// Whether the goal plugin is on to judge a step's goal (`goal.declared` answers; unknown or off says no).
async fn goal_on(ctx: &Ctx, call: &Call) -> bool {
    match ctx.run::<wisp_goal_api::Declared>(call, serde_json::json!({})).await {
        Ok(_) => true,
        Err(e) => !matches!(e.code, wisp_kernel::Code::NotFound | wisp_kernel::Code::PluginOff),
    }
}

/// Whether a step's `goal:` is one the goal plugin judges: text of its own (a string, or `{text}`); `{}`, `""` or only
/// judges is none, never judged, and the step waited on it for ever.
pub(crate) fn has_goal(g: Option<&Value>) -> bool {
    g.and_then(|g| g.as_str().or_else(|| g.get("text").and_then(Value::as_str))).is_some_and(|t| !t.trim().is_empty())
}

/// The task's goal slot as the goal plugin wrote it.
fn goal_of(t: &Session) -> Option<wisp_goal_api::GoalState> {
    t.ext.get(wisp_goal_api::PLUGIN).and_then(|v| serde_json::from_value::<wisp_goal_api::GoalState>(v.clone()).ok())
}

/// Why a step's goal failed (stalled, failed, past its limit), if it did.
fn goal_failed(t: &Session) -> Option<String> {
    let st = goal_of(t)?;
    matches!(st.state.as_str(), "stalled" | "failed" | "limit")
        .then(|| if st.why.is_empty() { format!("its goal ended {}", st.state) } else { format!("its goal wasn't met: {}", st.why) })
}

/// A step's task that couldn't be read: gone (deleted) ends the step failed, or the run waited on it for ever;
/// anything else is looked at again.
pub(crate) fn unread(e: &WireError) -> Look {
    if e.code == wisp_kernel::Code::NotFound {
        Look::Ended { ok: false, output: Value::Null, why: "its task was deleted".into() }
    } else {
        Look::Retry
    }
}

/// Running, waiting on you, or something queued (a held queue waits to be started): still going.
fn busy(t: &Session) -> Option<Look> {
    if matches!(t.state, SessionState::Running | SessionState::Waiting) || (!t.queue.is_empty() && !t.queue_held) {
        return Some(Look::Going { held: None });
    }
    (!t.queue.is_empty()).then(|| Look::Going { held: Some(WAITS_TO_START.into()) })
}

/// Why a held turn waits, in a few words: what its holder said, else its kind.
fn held_why(l: &Turn) -> String {
    let Some(h) = &l.held else { return "it waits before it starts".into() };
    ["why", "line", "label"]
        .iter()
        .find_map(|k| h.data.get(*k).and_then(Value::as_str).filter(|s| !s.trim().is_empty()))
        .map_or_else(|| h.kind.clone(), str::to_owned)
}

/// How a step stands from its task and last turn. A held turn (a limit, trust, the plan) waits, as does a step whose
/// goal its judges haven't met yet (working, judging, another round); met is done, stalled is failed with why.
pub(crate) fn look(t: &Session, last: Option<&Turn>, goal: bool) -> Look {
    // stalled: the goal asks you what next on its task (it waits on you), and the step failed with why
    if goal && let Some(why) = goal_failed(t) {
        let (_, output, _) = outcome(t.state, last);
        return Look::Ended { ok: false, output, why };
    }
    if let Some(going) = busy(t) {
        return going;
    }
    if let Some(l) = last.filter(|l| l.status.is_live()) {
        let held = (l.status == TurnStatus::Held).then(|| held_why(l));
        return Look::Going { held };
    }
    let (ok, output, why) = outcome(t.state, last);
    if !(ok && goal) {
        return Look::Ended { ok, output, why };
    }
    let st = goal_of(t).unwrap_or_default();
    match st.state.as_str() {
        // dropped: the turn's answer stands, as a step without a goal
        "met" | "cleared" => Look::Ended { ok, output, why },
        // paused (by you, or its agent's wake-up didn't go): it waits until it's resumed, and the board says so
        "paused" => Look::Going {
            held: Some(if st.why.is_empty() { "its goal is paused".into() } else { format!("its goal is paused: {}", st.why) }),
        },
        _ => Look::Going { held: None },
    }
}

/// How a step ended, from its task's state and its last turn: done with no error is ok.
pub(crate) fn outcome(state: SessionState, last: Option<&Turn>) -> (bool, Value, String) {
    let ok = last.is_some_and(|l| l.status == TurnStatus::Done && !l.is_error);
    // and why, when its turn said (`no harness gpt5` was only on the step's task; workflows QA round 11)
    // (any turn that didn't end done: a harness that never started ends `error` with its reason as text, not flagged
    // `is_error`; workflows QA round 12)
    let output = last.and_then(|l| serde_json::to_value(l).ok()).map_or(Value::Null, |l| output_of(&l));
    // ...or its answer's summary: one that never started says it there (`Not started: no harness gpt5`, no text;
    // workflows QA round 13)
    let said = last
        .and_then(|l| l.text.as_deref())
        .and_then(|t| t.lines().map(str::trim).find(|x| !x.is_empty()))
        .map(str::to_owned)
        .or_else(|| output.get("summary").and_then(Value::as_str).filter(|x| !x.trim().is_empty()).map(str::to_owned));
    let why = if ok {
        String::new()
    } else {
        let how = format!("it ended {}", last.map_or_else(|| wire_name(state), |l| wire_name(l.status)));
        said.map_or(how.clone(), |s| format!("{how}: {}", short(&s, 160)))
    };
    (ok, output, why)
}

/// What the owner is sent when the run ended: how, then each step with what it gave or why not.
pub(crate) fn ended_message(name: &str, id: &str, state: &str, run: &Run, secs: i64) -> String {
    let mut out = format!(
        "wisp: the workflow {name} ended {state} ({}{} of {} steps done, {}s, ${:.2}). Each step's task holds its whole answer.",
        ended_mark(id),
        run.runs.values().filter(|r| r.state == StepState::Done).count(),
        run.nodes.len(),
        secs.max(0),
        run.cost()
    );
    for n in &run.nodes {
        let r = &run.runs[&n.id];
        let mark = match r.state {
            StepState::Done => "done",
            StepState::Failed => "failed",
            StepState::Skipped => "skipped",
            StepState::Running | StepState::Waiting => "not run",
        };
        // the agent reads a structured output exactly (JSON); a text answer as its line
        let said = match &r.output {
            Value::Object(o) if !o.contains_key("text") => short(&r.output.to_string(), SAY_CHARS),
            other => output_line(other, SAY_CHARS),
        };
        let tail = match (said.is_empty(), r.why.is_empty()) {
            (false, _) if r.state == StepState::Done => format!(": {said}"),
            (_, false) => format!(": {}", r.why),
            _ => String::new(),
        };
        let task = r.task.as_deref().map(|t| format!(" (task {t})")).unwrap_or_default();
        let _ = write!(out, "\n- {} [{mark}]{task}{tail}", n.id);
    }
    out
}

/// Each running step's task looked at: the ones that ended are finished (with what their turns cost), a held one says
/// why. A step stopped for its timeout (`timed_out`: its task, and when) is finished once its stopped turn has ended,
/// so that turn's cost is counted, or after [`STOP_WAIT_MS`] all the same. The steps that failed for good.
async fn look_at_steps(
    ctx: &Ctx,
    call: &Call,
    run: &mut Run,
    timed_out: &mut BTreeMap<String, (String, i64)>,
    holds: &mut BTreeMap<String, String>,
    (now, rc): (i64, &RunCtx),
) -> Vec<String> {
    run.now = run.now.max(now);
    let mut failed = Vec::new();
    let running: Vec<(String, String)> = run
        .runs
        .iter()
        .filter_map(|(id, r)| (r.state == StepState::Running).then(|| r.task.clone().map(|t| (id.clone(), t))).flatten())
        .collect();
    for (node, task) in running {
        let goal = run.nodes.iter().find(|n| n.id == node).is_some_and(|n| has_goal(n.spec.goal.as_ref()));
        let (seen, cost, source) = ended(ctx, call, &task, goal).await;
        let stopped = timed_out.get(&node).filter(|(t, _)| *t == task).map(|(_, at)| *at);
        let (seen, cost) = match (seen, stopped) {
            // its timeout stopped it: failed for that, whatever its stopped turn said
            (Look::Ended { output, .. }, Some(_)) => (Look::Ended { ok: false, output, why: TIMED_OUT.into() }, cost),
            // it hasn't ended since it was stopped: failed all the same after a while, with what it cost by then
            (Look::Going { .. } | Look::Retry, Some(at)) if now - at > STOP_WAIT_MS => {
                (Look::Ended { ok: false, output: Value::Null, why: TIMED_OUT.into() }, last_cost(ctx, call, &task).await)
            }
            (seen, _) => (seen, cost),
        };
        match seen {
            Look::Ended { ok, output, why } => {
                holds.remove(&node);
                timed_out.remove(&node);
                run.finished(&node, ok, output, &why, cost);
                // where its output came from (an output block, the answer's blocks, its text), on its trace entry
                if let Some(e) = run.trace.iter_mut().rev().find(|e| e.node == node && e.kind == wisp_workflows_core::TraceKind::Finished)
                    && let Some(o) = e.data.as_object_mut()
                {
                    o.insert("source".into(), json!(source));
                    o.insert("task".into(), json!(task));
                }
                run.ended_at(&node, now);
                if run.runs.get(&node).is_some_and(|r| r.state == StepState::Failed) {
                    failed.push(node);
                }
            }
            Look::Going { held: Some(why) } => {
                // a breakpoint's task waits to be started: said so, with what to do
                let why = if why == WAITS_TO_START && paused(rc, run, &node) { BREAKPOINT.to_owned() } else { why };
                if holds.get(&node) != Some(&why) {
                    run.note(&node, wisp_workflows_core::TraceKind::Held, &why, json!({ "task": task }));
                }
                holds.insert(node, why);
            }
            Look::Going { held: None } => {
                holds.remove(&node);
            }
            Look::Retry => {}
        }
    }
    failed
}

/// Why a step stopped for its timeout failed.
const TIMED_OUT: &str = "it ran past its timeout";
/// Why a step whose task's queue is held waits.
const WAITS_TO_START: &str = "it waits to be started";
/// What a breakpoint's step says while its prompt waits on its task.
const BREAKPOINT: &str = "paused at its breakpoint: read or edit its prompt on its task, then Start now";

/// What a step's task cost when [`ended`] didn't read it (failed while its stopped turn still went): its turns read
/// again, 0 if they can't be.
async fn last_cost(ctx: &Ctx, call: &Call, task: &str) -> f64 {
    let a = r::TurnsArgs { id: SessionId(task.to_owned()), before: None, limit: None, masked: None };
    ctx.run::<r::Turns>(call, a).await.map_or(0.0, |turns| cost_of(&turns))
}

/// Runs the workflow under its owner until every step has ended, or it's stopped.
async fn drive(
    ctx: Ctx,
    st: Arc<State>,
    mut wake: broadcast::Receiver<String>,
    mut ctl: mpsc::UnboundedReceiver<Ctl>,
    mut rc: RunCtx,
    mut run: Run,
) {
    let call = ctx.root_call();
    let Ok(clock) = ctx.clock() else { return };
    let mut notes: Vec<String> = Vec::new();
    for n in &run.nodes {
        // (`on: here` is this computer: no note; workflows QA round 6)
        if !n.spec.on.is_empty() && !matches!(n.spec.on.as_str(), "here" | "local" | "this") && !notes.iter().any(|x| x.contains(&n.step)) {
            notes.push(format!("{} runs on this computer: steps on another machine ({}) aren't wired yet", n.step, n.spec.on));
        }
    }
    // the steps stopped for their timeout, until their stopped turn has ended: (task, when)
    let mut timed_out: BTreeMap<String, (String, i64)> = BTreeMap::new();
    let mut holds: BTreeMap<String, String> = BTreeMap::new();
    let mut last = Value::Null;
    let mut stopped = false;
    loop {
        for a in run.next(clock.now_ms()) {
            match a {
                Action::Start { node, prompt, steps } => match child_args(&run, &rc, &node, prompt, steps) {
                    Ok(args) => match ctx.run::<r::Create>(&call, args).await {
                        Ok(made) => run.started(&node, &made.id.0),
                        Err(e) => run.finished(&node, false, Value::Null, &e.message, 0.0),
                    },
                    Err(why) => run.finished(&node, false, Value::Null, &why, 0.0),
                },
                // stopped once; the step is finished when its stopped turn has ended (look_at_steps), with that turn's cost
                Action::Stop { node, task } => {
                    if timed_out.get(&node).is_some_and(|(t, _)| *t == task) {
                        continue;
                    }
                    if let Err(err) = ctx.run::<r::Stop>(&call, r::StopArgs { id: SessionId(task.clone()), clear_queue: false }).await {
                        tracing::warn!(error = %err.message, task, "workflows: runtime.stop");
                    }
                    timed_out.insert(node, (task, clock.now_ms()));
                }
            }
        }
        // what it decided goes to its trace first: a view that says a step ended has its trace entry there
        crate::debug::flush(&ctx, &mut rc, &mut run).await;
        // written when it changed, not on every look
        let v = view(&run, &rc, "running", &notes, None, &holds);
        if v != last {
            write_view(&ctx, &call, &st, &rc, v.clone()).await;
            last = v;
        }
        if run.over() {
            break;
        }
        // a turn ended somewhere, you stopped it, or it's time to look at the timeouts
        // a wake that lagged behind (missed some) is a wake all the same: each step's cost is read from its task
        tokio::select! {
            _ = wake.recv() => {}
            got = ctl.recv() => match got {
                Some(Ctl::Edit(a, by, cap, reply)) => {
                    // all or nothing: changed on a copy, kept only when every part took
                    let mut next = run.clone();
                    match crate::edit::apply(&mut next, &a, &by, cap, clock.now_ms()) {
                        Ok(stop) => {
                            run = next;
                            run.now = clock.now_ms();
                            run.note("", wisp_workflows_core::TraceKind::Edited, &by, crate::edit::said_value(&a));
                            stop_tasks(&ctx, &call, stop).await;
                            let _ = reply.send(Ok(()));
                        }
                        Err(why) => {
                            let _ = reply.send(Err(why));
                        }
                    }
                    continue;
                }
                Some(Ctl::Peek(reply)) => {
                    let _ = reply.send(run.clone());
                    continue;
                }
                Some(Ctl::Stop) | None => {
                    stop_tasks(&ctx, &call, run.stop(clock.now_ms())).await;
                    stopped = true;
                    break;
                }
            },
            () = clock.sleep(LOOK_MS) => {}
        }
        let failed = look_at_steps(&ctx, &call, &mut run, &mut timed_out, &mut holds, (clock.now_ms(), &rc)).await;
        // a step failed for good while the run goes on: its agent hears now, so it can retry or skip it (the run's end
        // says the rest)
        if !failed.is_empty() && !run.over() && rc.notify && !rc.held {
            crate::edit::tell_failed(&ctx, &call, &rc, &run, &failed).await;
        }
    }
    crate::debug::flush(&ctx, &mut rc, &mut run).await;
    finish(&ctx, &st, &call, &rc, &run, stopped, &notes).await;
    st.keep_ended(rc, run);
}

/// Stops these steps' tasks (skipped, or the run stopped).
async fn stop_tasks(ctx: &Ctx, call: &Call, tasks: Vec<String>) {
    for task in tasks {
        if let Err(err) = ctx.run::<r::Stop>(call, r::StopArgs { id: SessionId(task.clone()), clear_queue: true }).await {
            tracing::warn!(error = %err.message, task, "workflows: runtime.stop");
        }
    }
}

/// Starts an ended run again under its task (a retry, a step added): its driver picks up where it was, and the task
/// is in Working on it again.
pub(crate) fn revive(ctx: &Ctx, st: &Arc<State>, rc: RunCtx, run: Run) {
    let (tx, rx) = mpsc::unbounded_channel();
    st.live.lock().unwrap_or_else(PoisonError::into_inner).insert(rc.id.clone(), Live { owner: rc.owner.clone(), ctl: tx });
    let (c, owner, id) = (ctx.clone(), rc.owner.clone(), rc.id.clone());
    ctx.spawn(async move {
        let call = c.root_call();
        drop_ended(&c, &call, &owner, &id).await;
        set_state(&c, &call, &owner, SessionState::Running).await;
    });
    ctx.spawn(drive(ctx.clone(), st.clone(), st.ended.subscribe(), rx, rc, run));
}

/// How the owner's "ended" message names its run (`run <id>, `), so a run that starts again finds it.
fn ended_mark(id: &str) -> String {
    format!("run {id}, ")
}

/// The run starts again (a retry, an added step): the messages it queued on its owner and not sent yet (it ended, a
/// step failed) go, so the agent hears only how the run ends last (workflows QA round 24: told "ended failed" after a
/// retry finished it).
async fn drop_ended(ctx: &Ctx, call: &Call, owner: &str, id: &str) {
    let Ok(t) = ctx.run::<r::Get>(call, r::IdArgs { id: SessionId(owner.to_owned()) }).await else { return };
    let (ended, failed) = (ended_mark(id), format!("{{\"id\": \"{id}\""));
    let stale = |i: &&wisp_runtime_api::QueueItem| {
        i.by.as_deref() == Some("workflow")
            && (i.text.starts_with("wisp: the workflow ") && i.text.contains(&ended)
                || i.text.starts_with("wisp: in the workflow ") && i.text.contains(&failed))
    };
    for item in t.queue.iter().filter(stale) {
        let a = r::QueueItemArgs { id: SessionId(owner.to_owned()), item_id: item.id.clone() };
        if let Err(err) = ctx.run::<r::QueueCancel>(call, a).await {
            tracing::warn!(error = %err.message, task = owner, "workflows: dropping the run's ended message");
        }
    }
}

/// A run wisp's stop cut, rebuilt from its view on `owner`'s task (None: no such run there, or it wasn't cut).
pub(crate) async fn cut_run(ctx: &Ctx, call: &Call, owner: &str, id: &str) -> Option<(RunCtx, Run)> {
    let t = ctx.run::<r::Get>(call, r::IdArgs { id: SessionId(owner.to_owned()) }).await.ok()?;
    let runs = t.ext.get(EXT)?.get("runs")?.as_array()?.clone();
    let v = runs.into_iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id))?;
    let cut = v
        .get("steps")
        .and_then(Value::as_array)?
        .iter()
        .any(|s| s.get("why").and_then(Value::as_str) == Some(wisp_workflows_core::STOPPED));
    if v.get("state").and_then(Value::as_str) != Some("stopped") || !cut {
        return None;
    }
    let spec: WorkflowSpec = serde_json::from_value(v.get("now").or_else(|| v.get("spec")).cloned()?).ok()?;
    let inputs: BTreeMap<String, Value> = serde_json::from_value(v.get("inputs").cloned().unwrap_or_default()).unwrap_or_default();
    let steps = v.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    let run = Run::restore(spec, &inputs, &steps);
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let rc = RunCtx {
        id: id.to_owned(),
        owner: owner.to_owned(),
        held: v.get("held").and_then(Value::as_bool).unwrap_or(false),
        name: text("workflow"),
        project: if text("project").is_empty() { t.cwd.clone() } else { text("project") },
        notify: v.get("notify").and_then(Value::as_bool).unwrap_or(!v.get("held").and_then(Value::as_bool).unwrap_or(false)),
        started_at: v.get("startedAt").and_then(Value::as_i64).unwrap_or(0),
        spec: v.get("spec").cloned().unwrap_or_default(),
        triggered_by: v.get("triggeredBy").and_then(Value::as_str).map(str::to_owned),
        pause: serde_json::from_value(v.get("pause").cloned().unwrap_or_default()).unwrap_or_default(),
        trace_seq: crate::debug::next_seq(ctx, id).await,
    };
    Some((rc, run))
}

/// An ended run kept here, taken to change and start again (`None`: none by that id; put it back with `keep_ended`
/// when the change is refused).
pub(crate) fn take_ended(st: &State, id: &str) -> Option<(RunCtx, Run)> {
    st.take_ended(id)
}

pub(crate) fn put_back(st: &State, rc: RunCtx, run: Run) {
    st.keep_ended(rc, run);
}

/// The run ended (or you stopped it): its view says how, `workflow.ended` tells, and its task lands or hears.
async fn finish(ctx: &Ctx, st: &State, call: &Call, rc: &RunCtx, run: &Run, stopped: bool, notes: &[String]) {
    let Ok(clock) = ctx.clock() else { return };
    let state = if stopped {
        "stopped"
    } else if run.ok() {
        "done"
    } else {
        "failed"
    };
    let now = clock.now_ms();
    // the owner was held in Working on this run (Hold): wisp's message with the results starts its agent's next turn.
    // It is queued before the view says the run ended, so nobody (the agent polling workflows.status, a test) sees
    // a run done whose message isn't in the queue yet
    let tell = rc.notify && !stopped && !rc.held;
    if tell {
        let text = ended_message(&rc.name, &rc.id, state, run, (now - rc.started_at) / 1000);
        let a = r::FollowUpArgs {
            id: SessionId(rc.owner.clone()),
            text,
            queue: Some(true),
            by: Some("workflow".into()),
            ..r::FollowUpArgs::default()
        };
        if let Err(err) = ctx.run::<r::FollowUp>(call, a).await {
            tracing::warn!(error = %err.message, task = rc.owner, "workflows: runtime.followUp");
        }
    }
    write_view(ctx, call, st, rc, view(run, rc, state, notes, Some(now), &BTreeMap::new())).await;
    st.live.lock().unwrap_or_else(PoisonError::into_inner).remove(&rc.id);
    let total = u32::try_from(run.nodes.len()).unwrap_or(u32::MAX);
    let done = u32::try_from(run.runs.values().filter(|r| r.state == StepState::Done).count()).unwrap_or(u32::MAX);
    let ended = WorkflowEnded {
        session_id: rc.owner.clone(),
        run: rc.id.clone(),
        workflow: rc.name.clone(),
        state: state.to_owned(),
        done,
        total,
        cost_usd: run.cost(),
    };
    ctx.emit(call, &ended);
    if rc.held {
        set_state(ctx, call, &rc.owner, if run.ok() && !stopped { SessionState::Review } else { SessionState::Error }).await;
        return;
    }
    // with no message to send (stopped, notify off), the owner lands, unless another of its runs still goes
    if !tell && !st.owns_live(&rc.owner) {
        settle(ctx, call, &rc.owner).await;
    }
}

/// `runtime.settle`: the task the runs held in Working lands (a turn of it running is left to its own end).
pub(crate) async fn settle(ctx: &Ctx, call: &Call, task: &str) {
    if let Err(err) = ctx.run::<r::Settle>(call, r::SettleArgs { id: SessionId(task.to_owned()), quiet: false }).await {
        tracing::warn!(error = %err.message, task, "workflows: runtime.settle");
    }
}

/// The workflow a run runs: the one it was given, else the saved one by name.
async fn resolve(store: &Store, a: &RunArgs) -> Result<(String, WorkflowSpec)> {
    if let Some(spec) = a.spec.clone() {
        let name = if a.name.trim().is_empty() { "workflow".to_owned() } else { a.name.trim().to_owned() };
        let problems = check(&spec);
        if !problems.is_empty() {
            return Err(WireError::invalid(format!("the workflow can't run: {}", problems.join("; "))));
        }
        return Ok((name, spec));
    }
    let all = crate::runnable(store).await?;
    let Some(w) = all.into_iter().find(|w| w.name == a.name) else {
        return Err(WireError::not_found(format!(
            "no workflow named {} (pass `spec` to run one written now; workflows.list has yours, workflows.starters the prebuilt ones)",
            a.name
        )));
    };
    Ok((w.name, w.spec))
}

/// `workflows.run`.
/// The inputs a run is given against what its workflow declares: none missing, none it doesn't declare (a trigger's
/// `event` aside), each of the type it declares.
fn check_inputs(name: &str, spec: &WorkflowSpec, a: &RunArgs) -> Result<()> {
    let missing: Vec<&String> = spec
        .inputs
        .iter()
        // (an empty value is none: `pr=` ran with no PR; workflows QA round 16)
        .filter(|(k, v)| {
            wisp_workflows_core::input_default(v).is_null()
                && a.inputs.get(*k).is_none_or(|g| g.is_null() || g.as_str().is_some_and(|t| t.trim().is_empty()))
        })
        .map(|(k, _)| k)
        .collect();
    // a value of the type an input declares (`n=abc` for `{ type: number }` went in; workflows QA round 13)
    for (k, v) in &a.inputs {
        let Some(want) = spec.inputs.get(k).and_then(wisp_workflows_core::input_type) else { continue };
        let fits = match want {
            // (an integer is whole: `n=7.5` went in; workflows QA round 18)
            "integer" => {
                v.is_i64()
                    || v.is_u64()
                    || v.as_f64().is_some_and(|f| f.fract() == 0.0)
                    || v.as_str().is_some_and(|t| t.trim().parse::<f64>().is_ok_and(|f| f.fract() == 0.0))
            }
            "number" => v.is_number() || v.as_str().is_some_and(|t| t.trim().parse::<f64>().is_ok()),
            "boolean" => v.is_boolean() || matches!(v.as_str(), Some("true" | "false")),
            // (`a,b` too: it becomes the list; workflows QA round 16)
            "array" => v.is_array() || v.is_string(),
            // (JSON text too, as `Run::new` reads it)
            "object" => v.is_object() || v.as_str().is_some_and(|t| serde_json::from_str::<Value>(t.trim()).is_ok_and(|j| j.is_object())),
            _ => true,
        };
        if !fits {
            let article = if want.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
            return Err(WireError::invalid(format!("{name}: input {k} is {article} {want}, not {v}")));
        }
    }
    // within the range an input declares (`n=-5` for `minimum: 1` went in; workflows QA round 19)
    for (k, v) in &a.inputs {
        let Some(d) = spec.inputs.get(k) else { continue };
        let (lo, hi) = wisp_workflows_core::input_range(d);
        let n = v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse::<f64>().ok()));
        if let Some(n) = n
            && (lo.is_some_and(|l| n < l) || hi.is_some_and(|h| n > h))
        {
            let range = format!("{}…{}", lo.map_or(String::new(), |l| l.to_string()), hi.map_or(String::new(), |h| h.to_string()));
            return Err(WireError::invalid(format!("{name}: input {k} is within {range}, not {v}")));
        }
    }
    // one of the values an input lists (`env=qa` for `options: [dev, staging]` went in; workflows QA round 14)
    for (k, v) in &a.inputs {
        let Some(opts) = spec.inputs.get(k).and_then(wisp_workflows_core::input_options) else { continue };
        if !opts.contains(v) {
            let list: Vec<String> = opts.iter().map(|o| o.as_str().map_or_else(|| o.to_string(), str::to_owned)).collect();
            return Err(WireError::invalid(format!("{name}: input {k} is one of {}, not {v}", list.join(", "))));
        }
    }
    // an input it doesn't declare is a slip, said first (`PR=7` was told it needs `pr=…`; workflows QA round 16) (`isue=9` was dropped and the run went on; workflows QA 2026-12-01);
    // a trigger's run gets its `event` whatever the workflow declares
    let unknown: Vec<&String> =
        a.inputs.keys().filter(|k| !spec.inputs.contains_key(*k) && (a.triggered_by.is_none() || *k != "event")).collect();
    if let Some(k) = unknown.first() {
        let takes: Vec<&String> = spec.inputs.keys().collect();
        let takes =
            if takes.is_empty() { "no inputs".to_owned() } else { takes.iter().map(|t| format!("{t}=…")).collect::<Vec<_>>().join(" ") };
        return Err(WireError::invalid(format!("{name} has no input {k}: it takes {takes}")));
    }
    if !missing.is_empty() {
        return Err(WireError::invalid(format!("{name} needs {}", missing.iter().map(|m| format!("{m}=…")).collect::<Vec<_>>().join(" "))));
    }
    Ok(())
}

pub(crate) async fn start(ctx: &Ctx, call: &Call, st: &Arc<State>, a: RunArgs) -> Result<Started> {
    start_with(ctx, call, st, a, None).await
}

/// A breakpoint names a step there is (a typo held nothing and the run went on).
fn check_pause(name: &str, spec: &WorkflowSpec, pause: &[String]) -> Result<()> {
    match pause.iter().find(|p| !spec.tasks.contains_key(p.split('[').next().unwrap_or(p))) {
        Some(p) => Err(WireError::invalid(format!(
            "pause: no step {p} in {name} (its steps: {})",
            spec.tasks.keys().cloned().collect::<Vec<_>>().join(", ")
        ))),
        None => Ok(()),
    }
}

/// What a run's own task is called. One without a name says what it's for, not `workflow (workflow)`.
fn run_title(name: &str, spec: &WorkflowSpec, again: Option<&str>) -> String {
    let what = spec.description.trim();
    let called = match (name, what) {
        ("workflow", "") => format!("Workflow of {} step{}", spec.tasks.len(), if spec.tasks.len() == 1 { "" } else { "s" }),
        ("workflow", d) => d.chars().take(80).collect(),
        (n, _) => match again {
            None => return format!("{n} (workflow)"),
            Some(_) => n.to_owned(),
        },
    };
    again.map_or(called.clone(), |words| format!("{called} ({words})"))
}

/// `workflows.run`, or a rerun (`seed`: the run made from an earlier one, its kept steps done, and a title's words
/// for its task: `again from …`).
pub(crate) async fn start_with(ctx: &Ctx, call: &Call, st: &Arc<State>, a: RunArgs, seed: Option<(Run, String)>) -> Result<Started> {
    let store = ctx.service::<Store>()?;
    let (name, mut spec) = resolve(&store, &a).await?;
    check_pause(&name, &spec, &a.pause)?;
    // (a given null is none given: MCP's `{"title": null}` got past a required input; workflows QA round 6)
    check_inputs(&name, &spec, &a)?;
    // an agent's run is its own task's, in its folder, at its mode or lower (ADR-0112)
    let agent = call.caller().session.clone();
    if let Some(own) = &agent {
        if a.task.as_ref().is_some_and(|t| t != own) {
            return Err(WireError::forbidden("an agent's workflow runs under its own task: leave out task"));
        }
        if a.project.is_some() || spec.tasks.values().any(|s| !s.project.is_empty() || !s.on.is_empty()) || !spec.project.is_empty() {
            return Err(WireError::invalid("an agent's workflow runs in its task's folder on this computer: leave out project and on"));
        }
    }
    let owner = agent.clone().or_else(|| a.task.clone());
    let owner_task = match &owner {
        Some(o) => Some(ctx.run::<r::Get>(call, r::IdArgs { id: SessionId(o.clone()) }).await?),
        None => None,
    };
    if let (Some(_), Some(t)) = (&agent, &owner_task) {
        cap_modes(&mut spec, t.mode);
    }
    let project = a
        .project
        .clone()
        .or_else(|| some(&spec.project))
        .or_else(|| owner_task.as_ref().map(|t| t.cwd.clone()))
        .or_else(|| a.cwd.clone())
        .unwrap_or_default();
    let clock = ctx.clock()?;
    let (id, owner, held) = if let Some(o) = owner {
        (wisp_kernel::ids::uuid7(), o, false)
    } else {
        {
            let steps: Vec<String> = spec.tasks.keys().cloned().collect();
            let made = r::StartArgs {
                prompt: format!("Run the workflow {name}: {}", steps.join(", ")),
                title: Some(run_title(&name, &spec, seed.as_ref().map(|(_, words)| words.as_str()))),
                hold: true,
                cwd: some(&project),
                lineage: Lineage { triggered_by: a.triggered_by.clone(), ..Lineage::default() },
                ext: [(EXT.to_owned(), json!({ "workflow": name, "state": "starting" }))].into(),
                ..r::StartArgs::default()
            };
            let id = ctx.run::<r::Create>(call, made).await?.id.0;
            set_state(ctx, call, &id, SessionState::Running).await;
            (id.clone(), id, true)
        }
    };
    let total = spec.tasks.len();
    let rc = RunCtx {
        id: id.clone(),
        owner: owner.clone(),
        held,
        name: name.clone(),
        project,
        notify: a.notify.unwrap_or(true),
        started_at: clock.now_ms(),
        spec: serde_json::to_value(&spec).unwrap_or(Value::Null),
        // a trigger names itself; an agent names none (its steps are its own task's)
        triggered_by: a.triggered_by.clone().filter(|_| agent.is_none()),
        pause: a.pause.clone(),
        trace_seq: 0,
    };
    let (tx, rx) = mpsc::unbounded_channel();
    st.live.lock().unwrap_or_else(PoisonError::into_inner).insert(id.clone(), Live { owner, ctl: tx });
    let mut run = match seed {
        // the seeded run with the workflow as it starts here (an agent's run capped to its task's mode)
        Some((mut seeded, _)) => {
            seeded.spec = spec;
            for n in &mut seeded.nodes {
                if let Some(s) = seeded.spec.tasks.get(&n.step) {
                    s.mode.clone_into(&mut n.spec.mode);
                }
            }
            seeded
        }
        None => Run::new(spec, &a.inputs),
    };
    run.now = clock.now_ms();
    run.note(
        "",
        wisp_workflows_core::TraceKind::Edited,
        "started",
        json!({ "inputs": run.inputs, "pause": a.pause, "by": call.caller().session }),
    );
    let started = WorkflowStarted {
        session_id: rc.owner.clone(),
        run: id.clone(),
        workflow: name.clone(),
        steps: u32::try_from(run.nodes.len()).unwrap_or(u32::MAX),
    };
    ctx.emit(call, &started);
    // its first view is written before the answer: a `reply`, `rerun` or `wait` right after found a run with no view
    // (a held task without its `runs[].held`, an agent's run with no owner) and took it for a plain task (workflows QA
    // round 11)
    write_view(ctx, call, st, &rc, view(&run, &rc, "running", &[], None, &BTreeMap::new())).await;
    // what it reads that it can't get, said as it starts (ADR-0204: a fan-out over a step with no output schema made
    // nothing, and the run ended done)
    let warnings = wisp_workflows_core::debug::lint(&run.spec);
    ctx.spawn(drive(ctx.clone(), st.clone(), st.ended.subscribe(), rx, rc, run));
    let mut said = started_words(&name, total, &id, held, a.notify);
    if !warnings.is_empty() {
        said = format!("{said} Heads-up: {}.", warnings.join("; "));
    }
    Ok(Started { id, said })
}

/// What `workflows.run` answers: where the run is, and (an agent) that it will be told when it ends.
fn started_words(name: &str, total: usize, id: &str, held: bool, notify: Option<bool>) -> String {
    // "1 step", not "1 steps" (workflows QA round 2)
    let total = if total == 1 { "1 step".to_owned() } else { format!("{total} steps") };
    if held {
        format!("Started the workflow {name} ({total}) as task {id}.")
    } else if notify == Some(false) {
        // it promised a message that `notify: false` never sends (workflows QA round 13)
        format!(
            "Started the workflow {name} ({total}), run {id}. It runs in the background; you asked not to be told when it ends, \
             so read it with workflows_status {{\"id\":\"{id}\"}} (workflows_stop stops it)."
        )
    } else {
        format!(
            "Started the workflow {name} ({total}), run {id}. It runs in the background and the user watches it live on this task. \
             Don't do its steps yourself: end your turn, and wisp sends you every step's result as a message when the run ends. \
             wisp also tells you if a step fails, so you can retry or skip it with workflows_edit. \
             workflows_status {{\"id\":\"{id}\"}} says where it is; workflows_stop stops it."
        )
    }
}

/// "no workflow run": and when `id` is a workflow's name, typed for a run, what to type instead (`workflows status long`
/// said no run; workflows QA round 13).
async fn no_run(ctx: &Ctx, id: &str, why: &str) -> WireError {
    let mut named = crate::starters().iter().any(|w| w.name == id);
    if let Ok(store) = ctx.service::<Store>() {
        named |= crate::list(&store).await.unwrap_or_default().iter().any(|w| w.name == id);
    }
    if named {
        return WireError::not_found(format!(
            "no workflow run {id}: {id} is a workflow's name; its runs are tasks (wisp ls --workflow {id}), each run's id is its task's"
        ));
    }
    WireError::not_found(format!("no workflow run {id} ({why})"))
}

/// The task whose view keeps run `id` (any task's, through `runtime.slots`). Read as this plugin (its own
/// `runtime:slots`/`runtime:get`): `runtime.slots` is the UI's and the plugins' read, refused to an agent, so an agent
/// asking about a run another task keeps was told "no task keeps it" (Debug this run, ADR-0204). What it hands back is
/// only that run's view, which the command the agent may call (`workflows.status`, the read-backs) is there to show.
async fn run_holder(ctx: &Ctx, id: &str) -> Option<wisp_runtime_api::model::Session> {
    let call = &ctx.root_call();
    let a = r::SlotsArgs { plugins: vec![EXT.into()], all: false, having: vec!["runs".into()] };
    let found = ctx.run::<r::Slots>(call, a).await.ok()?;
    let holder = found.into_iter().find(|t| {
        t.ext
            .get(EXT)
            .and_then(|v| v.get("runs"))
            .and_then(Value::as_array)
            .is_some_and(|runs| runs.iter().any(|r| r.get("id").and_then(Value::as_str) == Some(id)))
    })?;
    ctx.run::<r::Get>(call, r::IdArgs { id: holder.id }).await.ok()
}

/// Whether task `t`'s view keeps run `id`.
fn keeps(t: &wisp_runtime_api::model::Session, id: &str) -> bool {
    t.ext
        .get(EXT)
        .and_then(|v| v.get("runs"))
        .and_then(Value::as_array)
        .is_some_and(|runs| runs.iter().any(|r| r.get("id").and_then(Value::as_str) == Some(id)))
}

/// The run's owner, for status: a run going here; else the run's own task when its view keeps it (a run started from
/// wisp keeps its view on its task, whose id is the run's); else the agent's own task (an agent's ended run's view stays
/// there); else the id as a task's (whose view holds its runs). The run's own task before the agent's: an agent asked
/// to debug a run it didn't start read its own task and said "no workflow run" (Debug this run, ADR-0204).
async fn owner_for(ctx: &Ctx, call: &Call, st: &State, id: &str) -> String {
    if let Some(o) = st.owner_of(id) {
        return o;
    }
    if let Some(mine) = call.caller().session.clone().filter(|s| s != id)
        // read as this plugin: an agent may not read another task, but may be told where a run is kept
        && !ctx.run::<r::Get>(&ctx.root_call(), r::IdArgs { id: SessionId(id.to_owned()) }).await.is_ok_and(|t| keeps(&t, id))
    {
        return mine;
    }
    id.to_owned()
}

/// A run's whole view, its workflow included (the read-backs of a run, ADR-0204): `None` when it's starting.
pub(crate) async fn full_view(ctx: &Ctx, call: &Call, st: &State, id: &str) -> Result<Option<Value>> {
    let going = st.live.lock().unwrap_or_else(PoisonError::into_inner).contains_key(id);
    let t = match ctx.run::<r::Get>(call, r::IdArgs { id: SessionId(owner_for(ctx, call, st, id).await) }).await {
        Ok(t) => Some(t),
        Err(_) if going => None,
        Err(e) => match run_holder(ctx, id).await {
            Some(t) => Some(t),
            None => return Err(no_run(ctx, id, &e.message).await),
        },
    };
    let found = t.and_then(|t| {
        let runs = t.ext.get(EXT)?.get("runs")?.as_array()?.clone();
        runs.into_iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id))
    });
    match found {
        Some(v) => Ok(Some(v)),
        None if going => Ok(None),
        // the id of a task whose view isn't this run (another task's run asked from inside it): found where it's kept
        None => match run_holder(ctx, id).await.and_then(|t| {
            t.ext.get(EXT)?.get("runs")?.as_array()?.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id)).cloned()
        }) {
            Some(v) => Ok(Some(v)),
            None => Err(no_run(ctx, id, "no task keeps it").await),
        },
    }
}

/// `workflows.status`: the run's view (or, given a task, every run it keeps).
pub(crate) async fn status(ctx: &Ctx, call: &Call, st: &State, id: &str) -> Result<Value> {
    let owner = owner_for(ctx, call, st, id).await;
    let going = st.live.lock().unwrap_or_else(PoisonError::into_inner).contains_key(id);
    let t = match ctx.run::<r::Get>(call, r::IdArgs { id: SessionId(owner.clone()) }).await {
        Ok(t) => t,
        Err(_) if going => return Ok(json!({ "id": id, "state": "starting", "steps": [], "owner": st.owner_of(id) })),
        // an agent's run that ended, asked by its id from elsewhere (`wisp workflows status <run>`): found on the task
        // whose view keeps it (it said "no task"; workflows QA round 6)
        Err(e) => {
            if let Some(t) = run_holder(ctx, id).await {
                t
            } else {
                return Err(no_run(ctx, id, &e.message).await);
            }
        }
    };
    let slot = t.ext.get(EXT).cloned().unwrap_or(Value::Null);
    let runs = slot.get("runs").and_then(Value::as_array).cloned().unwrap_or_default();
    // what an agent reads: where the run stands, not the spec it was given (it wrote it)
    let lean = |v: &Value| {
        let mut v = v.clone();
        if let Some(o) = v.as_object_mut() {
            o.remove("spec");
            o.remove("now");
        }
        v
    };
    if let Some(v) = runs.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id)) {
        return Ok(lean(v));
    }
    // a run another task keeps, asked from an agent's task (its own runs came back): found where it's kept
    if !going
        && owner != id
        && let Some(v) = run_holder(ctx, id).await.and_then(|t| {
            t.ext.get(EXT)?.get("runs")?.as_array()?.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id)).cloned()
        })
    {
        return Ok(lean(&v));
    }
    // started, its first view not written yet: starting, not "no run" (an agent's `workflows_status` right after
    // `workflows_run` was refused; workflows QA 2026-12-01)
    if going {
        return Ok(json!({ "id": id, "state": "starting", "steps": [], "owner": st.owner_of(id) }));
    }
    let runs: Vec<Value> = runs.iter().map(lean).collect();
    if runs.is_empty() {
        return Err(WireError::not_found(format!("no workflow run {id}")));
    }
    let mut m = Map::new();
    m.insert("runs".into(), Value::Array(runs));
    Ok(Value::Object(m))
}

/// `workflows.stop`: the run's working steps stop and nothing new starts (an agent stops only its own task's runs).
pub(crate) fn stop(call: &Call, st: &State, id: &str) -> Result<Value> {
    let live = st.live.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(l) = live.get(id) else {
        return Err(WireError::not_found(format!("no workflow run {id} is going")));
    };
    if call.caller().session.as_ref().is_some_and(|s| *s != l.owner) {
        return Err(WireError::forbidden("an agent stops only its own task's workflow runs"));
    }
    let _ = l.ctl.send(Ctl::Stop);
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, clippy::float_cmp)]
#[path = "run_tests.rs"]
mod driven;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use wisp_workflows_api::StepSpec;

    #[test]
    fn a_run_without_a_name_says_what_it_is_for() {
        let mut w = WorkflowSpec { tasks: [("a".to_owned(), wisp_workflows_api::StepSpec::default())].into(), ..WorkflowSpec::default() };
        assert_eq!(run_title("audit", &w, None), "audit (workflow)");
        assert_eq!(run_title("audit", &w, Some("again from a")), "audit (again from a)");
        assert_eq!(run_title("workflow", &w, None), "Workflow of 1 step");
        w.description = "Fix the links".to_owned();
        assert_eq!(run_title("workflow", &w, None), "Fix the links");
        assert_eq!(run_title("workflow", &w, Some("again from a")), "Fix the links (again from a)");
    }

    #[test]
    fn an_agents_steps_never_run_above_its_mode() {
        let step = |mode: &str| StepSpec { prompt: "p".into(), mode: mode.into(), ..StepSpec::default() };
        let mut w = WorkflowSpec {
            tasks: [("a".to_owned(), step("")), ("b".to_owned(), step("auto")), ("c".to_owned(), step("plan"))].into(),
            ..WorkflowSpec::default()
        };
        cap_modes(&mut w, Mode::Edits);
        assert_eq!(w.tasks["a"].mode, "edits", "none said: the task's own");
        assert_eq!(w.tasks["b"].mode, "edits", "above: down to the task's");
        assert_eq!(w.tasks["c"].mode, "plan", "lower stays");
    }

    #[test]
    fn the_owner_is_told_each_steps_result() {
        let w = WorkflowSpec {
            tasks: [
                ("a".to_owned(), StepSpec { prompt: "a".into(), ..StepSpec::default() }),
                ("b".to_owned(), StepSpec { prompt: "b".into(), needs: vec!["a".into()], ..StepSpec::default() }),
            ]
            .into(),
            ..WorkflowSpec::default()
        };
        let mut run = Run::new(w, &BTreeMap::new());
        run.next(0);
        run.started("a", "T1");
        run.finished("a", true, json!({ "text": "found 3 bugs" }), "", 0.25);
        run.ended_at("a", 1);
        run.next(1);
        run.finished("b", false, Value::Null, "it ended error", 0.0);
        let m = ended_message("audit", "r1", "failed", &run, 42);
        assert!(m.starts_with("wisp: the workflow audit ended failed (run r1, 1 of 2 steps done, 42s, $0.25)"), "{m}");
        assert!(m.contains("- a [done] (task T1): found 3 bugs"), "{m}");
        assert!(m.contains("- b [failed]: it ended error"), "{m}");
    }

    #[test]
    fn a_run_is_put_in_its_tasks_slot_beside_whats_there() {
        let was = json!({ "run": "r0", "node": "a", "runs": [{ "id": "r1", "state": "done" }] });
        let s = with_run(&was, &json!({ "id": "r2", "state": "running", "workflow": "w" }), false);
        assert_eq!(s["node"], "a", "a step's own fields stay");
        assert_eq!(s["runs"].as_array().map(Vec::len), Some(2));
        let s = with_run(&s, &json!({ "id": "r2", "state": "done" }), true);
        assert_eq!(s["runs"][1]["state"], "done");
        assert_eq!(s["state"], "done", "a held run task carries it at the top");
        let mut many = Value::Null;
        for i in 0..12 {
            many = with_run(&many, &json!({ "id": format!("r{i}"), "state": if i == 0 { "running" } else { "done" } }), false);
        }
        let runs = many["runs"].as_array().cloned().unwrap_or_default();
        assert_eq!(runs.len(), KEEP);
        assert_eq!(runs[0]["id"], "r0", "the one still going stays");
    }

    fn turn(status: TurnStatus) -> Turn {
        Turn { id: "u1".into(), session_id: "s1".into(), status, text: Some("done".into()), ..Turn::default() }
    }

    fn task(state: SessionState) -> Session {
        Session { id: "s1".into(), state, ..Session::default() }
    }

    /// A step whose turn waits for a limit's reset (or trust, or the plan) failed with "it ended held"; the board now
    /// shows it waiting, with why.
    #[test]
    fn a_held_turn_is_still_going_and_says_why() {
        let mut held = turn(TurnStatus::Held);
        held.held = Some(wisp_runtime_api::model::Held {
            by: "wisp.accounts".into(),
            kind: "limit".into(),
            until: None,
            data: json!({ "line": "claude's limit resets at 14:00" }),
        });
        assert_eq!(
            look(&task(SessionState::Review), Some(&held), false),
            Look::Going { held: Some("claude's limit resets at 14:00".into()) }
        );
        held.held = None;
        assert!(matches!(look(&task(SessionState::Review), Some(&held), false), Look::Going { held: Some(_) }));
        let mut queued = task(SessionState::Review);
        queued.queue.push(wisp_runtime_api::QueueItem::default());
        queued.queue_held = true;
        assert_eq!(look(&queued, None, false), Look::Going { held: Some("it waits to be started".into()) }, "a held queue waits");
        assert!(matches!(look(&task(SessionState::Review), Some(&turn(TurnStatus::Done)), false), Look::Ended { ok: true, .. }));
    }

    /// A deleted step's task was read as "can't be read" forever: the run never ended.
    #[test]
    fn a_deleted_steps_task_fails_it_and_a_passing_error_looks_again() {
        assert_eq!(
            unread(&WireError::not_found("no task s1")),
            Look::Ended { ok: false, output: Value::Null, why: "its task was deleted".into() }
        );
        assert_eq!(unread(&WireError::unavailable("busy")), Look::Retry);
    }

    /// A step with a goal of its own counts as done once its judges met it, not when its first turn ended.
    #[test]
    fn a_steps_goal_is_judged_before_it_counts_as_done() {
        let with_goal = |state: &str, why: &str| {
            let mut t = task(SessionState::Review);
            t.ext.insert(wisp_goal_api::PLUGIN.into(), json!({ "state": state, "rounds": 1, "why": why }));
            t
        };
        let done = turn(TurnStatus::Done);
        for going in ["", "judging", "again"] {
            assert_eq!(look(&with_goal(going, ""), Some(&done), true), Look::Going { held: None }, "{going:?}");
        }
        assert_eq!(look(&task(SessionState::Review), Some(&done), true), Look::Going { held: None }, "not judged yet");
        assert!(matches!(look(&with_goal("met", ""), Some(&done), true), Look::Ended { ok: true, .. }));
        let Look::Ended { ok, why, .. } = look(&with_goal("stalled", "3 rounds and still no test"), Some(&done), true) else { panic!() };
        assert!(!ok);
        assert_eq!(why, "its goal wasn't met: 3 rounds and still no test");
        assert!(matches!(look(&with_goal("judging", ""), Some(&done), false), Look::Ended { ok: true, .. }), "a step without a goal");
        assert!(matches!(look(&with_goal("judging", ""), Some(&turn(TurnStatus::Error)), true), Look::Ended { ok: false, .. }));
    }

    /// A stalled goal asks you what next on its task, which sets it Waiting: the step read as "still working" and
    /// waited on you, and never failed. It fails, with the goal's reason; a goal still being worked on waits as before.
    #[test]
    fn a_stalled_goal_fails_its_step_while_its_question_waits() {
        let waiting = |state: &str, why: &str| {
            let mut t = task(SessionState::Waiting);
            t.ext.insert(wisp_goal_api::PLUGIN.into(), json!({ "state": state, "rounds": 3, "why": why }));
            t
        };
        let done = turn(TurnStatus::Done);
        let Look::Ended { ok, why, .. } = look(&waiting("stalled", "no test yet"), Some(&done), true) else { panic!() };
        assert!(!ok);
        assert_eq!(why, "its goal wasn't met: no test yet");
        assert_eq!(look(&waiting("again", ""), Some(&done), true), Look::Going { held: None }, "another round runs");
        assert_eq!(look(&waiting("stalled", ""), Some(&done), false), Look::Going { held: None }, "a step without a goal waits on you");
    }

    /// A paused goal holds its step, and says why; a `goal:` with no text is no goal (never judged, it waited for ever).
    #[test]
    fn a_paused_goal_holds_its_step_and_a_textless_goal_is_none() {
        let mut t = task(SessionState::Review);
        t.ext.insert(wisp_goal_api::PLUGIN.into(), json!({ "state": "paused", "rounds": 1, "why": "waiting on the API" }));
        assert_eq!(
            look(&t, Some(&turn(TurnStatus::Done)), true),
            Look::Going { held: Some("its goal is paused: waiting on the API".into()) }
        );
        assert!(has_goal(Some(&json!("tests pass"))));
        assert!(has_goal(Some(&json!({ "text": "tests pass", "judges": ["codex"] }))));
        for none in [json!(null), json!(""), json!({}), json!({ "judges": ["codex"] }), json!({ "text": "  " })] {
            assert!(!has_goal(Some(&none)), "{none}");
        }
        assert!(!has_goal(None));
    }

    /// A trigger's workflow run: its steps carry the trigger as their lineage, so their own `task.finished` never fires it.
    #[test]
    fn a_step_carries_the_trigger_that_started_its_run() {
        let w = WorkflowSpec {
            tasks: [("a".to_owned(), StepSpec { prompt: "a".into(), ..StepSpec::default() })].into(),
            ..WorkflowSpec::default()
        };
        let run = Run::new(w, &BTreeMap::new());
        let rc = RunCtx {
            id: "r1".into(),
            owner: "o1".into(),
            held: true,
            name: "w".into(),
            project: "/repo".into(),
            notify: false,
            started_at: 0,
            spec: Value::Null,
            triggered_by: Some("trigger:nightly".into()),
            pause: vec!["b".into()],
            trace_seq: 0,
        };
        let a = child_args(&run, &rc, "a", "a".into(), Vec::new()).unwrap();
        assert_eq!((a.lineage.workflow_run.as_deref(), a.lineage.triggered_by.as_deref()), (Some("o1"), Some("trigger:nightly")));
        assert!(!a.hold, "a step that isn't a breakpoint starts at once");
        let rc = RunCtx { pause: vec!["a".into()], ..rc };
        assert!(child_args(&run, &rc, "a", "a".into(), Vec::new()).unwrap().hold, "a breakpoint's task is made held");
    }

    #[test]
    fn an_output_line_is_its_text_or_its_fields() {
        assert_eq!(output_line(&json!({ "text": "ok", "status": "done" }), 10), "ok");
        assert_eq!(output_line(&json!({ "text": "long", "title": "Tests pass" }), 40), "Tests pass");
        assert_eq!(output_line(&json!({ "file": "one.txt", "lines": 3 }), 40), "file: one.txt · lines: 3");
        assert_eq!(output_line(&json!({ "files": ["a", "b"] }), 40), "files: 2 items");
        assert_eq!(output_line(&json!("abcdef"), 3), "abc…");
    }
}
