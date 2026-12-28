//! Starting a turn (v1 runner.js `#startTurn`): the turn row, `before:run` (which may hold or veto it),
//! the run's inputs (system prompt, env, resume id), the harness's `Launch`, spawned through the proc
//! service. The process is then driven by `drive.rs`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::mpsc;
use wisp_proc::{Env, SpawnOpts};
use wisp_runtime_api::events::{TurnHeld, TurnStarted};
use wisp_runtime_api::harness::{HarnessRun, Launch, Stdin};
use wisp_runtime_api::hooks::{BeforeRunCtx, RunKind};
use wisp_runtime_api::model::{Mode, Presentation, QueueItem, Session, SessionState, Turn, TurnStatus};
use wisp_runtime_api::{Harness, TurnId};
use wisp_runtime_core::prompt::{SystemOpts, system_prompt};
use wisp_runtime_core::queue::Run;

use crate::claims::Claim;
use crate::error::{Result, RuntimeError};
use crate::host::Emitted;
use crate::runtime::Runtime;

/// What the drive loop is told from outside.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ctl {
    Stop,
    Interrupt,
    /// the result is in and a follow-up waits: let the lingering CLI go
    Release,
    /// ADR-0217: a follow-up for the running turn (it is in `Runtime::joining` until the drive writes it)
    Join(Box<wisp_runtime_api::model::QueueItem>),
}

/// A task's run while its process lives.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // v1's live/stopping/interrupting sets, one per flag
pub(crate) struct Live {
    /// the harness CLI wisp spawned: the root of the run's process tree (This computer lists it from here, on every OS,
    /// before the CLI says anything: audit I IS12)
    pub pid: u32,
    pub resumable: bool,
    /// its conversation's id, once its harness said it: the task has it when the turn ends
    pub talk: Option<String>,
    /// the turn has its result; the CLI is only on its way out
    pub finished: bool,
    pub stopping: bool,
    pub interrupting: bool,
    /// the interrupt was written to the CLI, which ends its turn and stays for the next one (ADR-0183)
    pub in_place: bool,
    /// ADR-0217: the turn was launched so a follow-up can join it (`HarnessRun::join` and a harness with `join`)
    pub joinable: bool,
    /// started in Full auto, its permission prompts wisp's only for the agent's questions (ADR-0243): what else it asks
    /// about is refused, whatever mode the task was switched to since
    pub questions_only: bool,
    /// the running turn's last step that isn't text (the row's live line)
    pub label: Option<String>,
    /// the account the run is on (what `before:run` picked): its usage reports are that account's
    pub account: Option<String>,
    /// the files the running turn changed so far, as its CLI named them: a side discussion's write to one is proposed
    /// to this task before the turn's end writes them on the turn (`Runtime::touched`)
    pub changes: Vec<String>,
    pub ctl: mpsc::UnboundedSender<Ctl>,
    /// closed once the run's drive let go: its CLI exited, its last output parsed (and the git work that does in
    /// the task's folder, `wisp_harness_kit` pin and snapshots) done. `Runtime::stop_and_wait` waits on it.
    pub ended: tokio::sync::watch::Receiver<()>,
}

impl Live {
    pub fn state(&self) -> Run {
        if self.finished { Run::Lingering } else { Run::Running { resumable: self.resumable } }
    }
}

fn opt_str(v: Option<&Value>, k: &str) -> Option<String> {
    v.and_then(|o| o.get(k)).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}

/// A queued item's own mode and harness, from here on (v1 `#startQueued`). `harness`: a harness's plugin by id.
fn apply_opts(s: &mut Session, item: &QueueItem, harness: &dyn Fn(&str) -> Option<Arc<dyn Harness>>) {
    let opts = item.opts.as_ref();
    if let Some(m) = opts.and_then(|o| o.get("mode")).and_then(|m| serde_json::from_value::<Mode>(m.clone()).ok()) {
        s.mode = m;
    }
    let run = opts.and_then(|o| o.get("run"));
    // a model or thinking the run names, '' its harness's default (QA desktop r3 #1: "Default" kept the task's Opus)
    let named = |k: &str| run.and_then(|r| r.get(k)).and_then(Value::as_str).map(str::to_owned);
    let (model, effort) = (named("model"), named("effort"));
    if let Some(m) = &model {
        s.model.clone_from(m);
    }
    // another harness keeps its own conversation and its own default model unless the run names one (a model is one
    // harness's); the user's thinking level carries over, the new harness taking its nearest (v1 handoff: max → xhigh)
    if let Some(agent) = opt_str(run, "agent") {
        crate::handoff::switch_agent(s, &agent, model.is_some(), effort.is_some(), harness(&agent).as_deref());
    }
    if let Some(e) = effort {
        s.effort = e;
    }
}

/// A follow-up that asked for a new conversation (`FollowUpArgs::fresh`): the task resumes nothing from here on, and
/// the turn's mark (`{fresh: true, after: <the conversation it left>}`) for its `ext["wisp.runtime"]`.
fn fresh_start(s: &mut Session, item: &QueueItem) -> Option<Value> {
    (item.opts.as_ref().and_then(|o| o.get("fresh")) == Some(&Value::Bool(true)))
        .then(|| serde_json::json!({ "fresh": true, "after": s.resume_id.take() }))
}

/// A run's one-off extras (`next`): approveBlocked's grants or Full auto, a fork's first run. `forks`: its harness
/// works on a copy of a conversation.
fn with_next(run: &mut HarnessRun, next: &Value, forks: bool) {
    run.grants = next
        .get("grants")
        .and_then(Value::as_array)
        .map(|g| g.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    run.fork = next.get("fork").and_then(Value::as_bool).unwrap_or(false) && forks;
    // a forked task's first run: its copy of the conversation is the task's own from now on (kept, unlike a /btw's),
    // ending where the turn it was forked at did
    run.fork_keep = run.fork;
    run.resume_at = next.get("at").and_then(Value::as_str).filter(|_| run.fork).map(str::to_owned);
    if next.get("once").and_then(Value::as_str) == Some("auto") {
        run.mode = Mode::Auto;
    }
}

/// The task's team (`ext["wisp.runtime"].subagents`), as its run's MCP servers are asked for it (`McpQuery.team`).
fn team_of(s: &Session) -> Vec<Value> {
    s.ext.get("wisp.runtime").and_then(|o| o.get("subagents")).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// The turn started a new conversation (`fresh_start`'s mark).
pub(crate) fn is_fresh(t: &Turn) -> bool {
    t.ext.get("wisp.runtime").and_then(|r| r.get("fresh")) == Some(&Value::Bool(true))
}

/// The hero title of a turn `before:run` (or its folder) refused: it never started.
pub(crate) const NOT_STARTED: &str = wisp_runtime_core::summary::NOT_STARTED;
/// The turn's `ext["wisp.runtime"]` flag for a CLI that couldn't be spawned: it ended at once, nothing ran.
pub(crate) const SPAWN_FAILED: &str = "spawnFailed";

/// The queue as it is now, over the one `s` was read with before the start's awaits (audit C2): the start took its
/// item out under the task's lock already, and a follow-up queued meanwhile (or a Stop that held them) stays.
/// Its title too: a Rename, or the name written as the task started, landed while its folder was made ready.
fn keep_queue_and_title(s: &mut Session, now: &Session) {
    s.queue.clone_from(&now.queue);
    s.queue_held = now.queue_held;
    s.title.clone_from(&now.title);
}

fn shown(title: &str, summary: &str, status: &str) -> Presentation {
    let hero = serde_json::json!({ "type": "hero", "title": title, "summary": summary, "status": status });
    Presentation { blocks: vec![hero], v: wisp_runtime_core::blocks::PARSER_VERSION, ..Presentation::default() }
}

/// Its project's setup failed in its fresh worktree: the turn waits with why (once: Start now runs it).
fn setup_failed(s: &mut Session) -> Option<wisp_runtime_api::model::Held> {
    let why = s.ext.get_mut("wisp.runtime").and_then(Value::as_object_mut)?.remove("setupFailed")?;
    Some(wisp_runtime_api::model::Held {
        by: "wisp.runtime".into(),
        kind: "setup".into(),
        until: None,
        data: serde_json::json!({ "label": "Its setup", "why": why }),
    })
}

/// ADR-0242: a call's agent talks and nothing else, and its process stays up whatever the setting says: starting one takes
/// longer than a person waits for an answer.
/// What's put on the call is in `uploads` (ADR-0269): its process has that folder from the start, as one more would need
/// a new process, in the middle of the call.
async fn only_talks(s: &Session, run: &mut HarnessRun, uploads: Option<std::path::PathBuf>) {
    if !s.talks() {
        return;
    }
    (run.talk, run.keep_running, run.plan_commands) = (true, true, false);
    // the turn's own mode may be Plan where the task's isn't
    run.works = s.works() && run.mode != Mode::Plan;
    if !run.works {
        run.mode = Mode::Plan;
    }
    if let Some(dir) = uploads {
        if let Err(e) = tokio::fs::create_dir_all(&dir).await {
            tracing::warn!(error = %e, "runtime: no folder for what's put on a call");
        }
        run.dirs.push(dir.to_string_lossy().into_owned());
    }
}

impl Runtime {
    /// Starts `item` as the task's next turn. The turn id, also for one held or refused.
    pub async fn start_turn(self: &Arc<Self>, s: Session, item: QueueItem) -> Result<TurnId> {
        // claimed before its first await: a delete from here on finds it, stops it and waits for it (`claims.rs`)
        let claim = self.claims.claim(s.id.as_str());
        self.start_claimed(s, item, claim).await
    }

    /// `start_turn` on a claim its caller took (the next queued follow-up claims under the task's lock, before its
    /// start is spawned: `finish.rs`).
    pub(crate) async fn start_claimed(self: &Arc<Self>, mut s: Session, item: QueueItem, claim: Claim) -> Result<TurnId> {
        // deleted before it ran at all: not even its folder is made ready (a worktree brought back for a deleted task)
        if claim.cancelled() {
            return Err(RuntimeError::NoTask(s.id.0.clone()));
        }
        // a task that asks (or asked) whether the user's harness may lower a guard runs nothing, ever: its held prompt is
        // the question's own text (audit I IS2: Send now or a reply ran it in Full auto)
        crate::more::no_follow_up_on_guard(&s)?;
        let was = s.agent.clone();
        let was_model = s.model.clone();
        let fresh = fresh_start(&mut s, &item);
        apply_opts(&mut s, &item, &|a| self.harness(a).ok());
        // a capped task's turn never runs above its cap, whatever its queued item asked (F-chan-10)
        let capped = crate::capped::cap_of(&s);
        s.mode = wisp_runtime_core::cap::at_cap(s.mode, capped);
        let mut turn = self.next_turn(&s, &item).await?;
        // another harness taking over: the turn says from what to what, and what it carried (ADR-0125); the Timeline
        // draws it as a divider
        crate::handoff::mark_turn(&mut turn, fresh, (&was, &was_model), (&s.agent, &s.model), item.opts.as_ref());
        // the first message after a rewind says so, and what left can't come back from here (ADR-0256)
        if let Some(r) = crate::more::sent_after(&mut s) {
            crate::finish::keep_in_slot(&mut turn, [("rewound", r)]);
        }
        let ctx = run_ctx(&s, &turn, &item);
        // its folder first (a worktree archiving removed comes back on its branch), before anything reads it
        if let Err(why) = self.folder_ready(&s, Some(&turn.id)).await {
            return self.refused(s, turn, &why, &claim).await;
        }
        if claim.cancelled() {
            return Err(RuntimeError::NoTask(s.id.0.clone()));
        }
        let given = ctx.prompt.clone(); // a hook that changes it (a Make a pane task's guide) is what the harness gets
        let mut ctx = match self.host.before_run(ctx).await {
            Ok(c) => c,
            Err(e) => return self.refused(s, turn, &e.message, &claim).await,
        };
        ctx.once = self.side_once(&s, ctx.once).await.map(|m| wisp_runtime_core::cap::at_cap(m, capped));
        // the account wisp.accounts picked (an account at its limit or signed out is skipped on a run you start):
        // the turn says which, so its end and its usage reports count on that account, not the task's first pick
        if let Some(a) = ctx.account.clone().filter(|a| !a.is_empty()) {
            turn.account = Some(a);
        }
        if ctx.hold.is_none() {
            ctx.hold = setup_failed(&mut s);
        }
        if let Some(h) = ctx.hold.clone() {
            return self.hold_turn(s, turn, h, &claim).await;
        }
        let harness = match self.harness(&s.agent) {
            Ok(h) => h,
            Err(e) => return self.refused(s, turn, &e.to_string(), &claim).await,
        };
        // one-off extras for this run: approveBlocked's grants or Full auto ride on its own queue item, never on the task,
        // where a prompt queued before it took them (audit doc19a); a fork's first run is the task's `next`
        let left = s.ext.get_mut("wisp.runtime").and_then(Value::as_object_mut).and_then(|o| o.remove("next")).unwrap_or(Value::Null);
        let next = item.opts.as_ref().and_then(|o| o.get("next")).filter(|n| n.is_object()).cloned().unwrap_or(left);
        // what other plugins keep on the turn before it runs (git: the checkpoint its rollback goes back to)
        self.kept_before(&s, &mut turn).await;
        // ADR-0217: a follow-up sent while it runs may join it (the reply box then draws no turn of its own for one)
        self.mark_joinable(&s, &mut turn, harness.as_ref(), &next);
        s.state = SessionState::Running;
        s.unread = false;
        if turn.by.as_deref() != Some("compact") {
            s.archived = false;
            if let Some(o) = s.ext.get_mut("wisp.runtime").and_then(Value::as_object_mut) {
                o.remove("forLater");
            }
        }
        // what the user applied from a side discussion since the last turn: its agent hears it first (taken off the task
        // with this start's write)
        let applied = crate::more::take_applied(&mut s);
        // background commands wisp stopped when its last turn ended: it was waiting on them
        let stopped_bg = crate::more::take_stopped_background(&mut s);
        s.updated_at = self.now();
        // from the moment the turn is saved as running until its CLI is in `live`: a run to the queue (B37)
        let _starting = self.mark_starting(s.id.as_str());
        let taken = self.persist_run_start(&mut s, &mut turn, &claim).await?;
        self.host.emit(Emitted::Started(TurnStarted { session_id: s.id.clone(), turn_id: turn.id.clone() }));
        // a task or My Stuff mentioned in the prompt (the turn as saved keeps the user's words)
        let hooked = Box::new(
            // the prompt as `before:run` left it (boxed: in the run's future); the turn keeps the user's
            Turn { prompt: if ctx.prompt == given { turn.prompt.clone() } else { ctx.prompt.clone() }, ..turn.clone() },
        );
        let mut asked = Turn { prompt: self.with_mentions(&s, &hooked, harness.info()).await, ..turn.clone() };
        self.go_on(&s, &turn, (&next, &item), &mut asked.prompt).await?; // forked from a task at work
        // what plugins put right before the user's words (a long thread's Notes, ADR-0079)
        self.turn_notes(&s, &turn, harness.info(), &mut asked.prompt).await;
        crate::more::still_working(&s, &turn, &taken, &mut asked.prompt);
        let resumed = crate::more::as_resumed(&s);
        // a message from another task (ADR-0184): its agent hears who sent it and how to answer
        if let Some(h) = self.message_header(turn.by.as_deref()).await {
            asked.prompt.insert_str(0, &h);
        }
        for note in [&applied, &stopped_bg].into_iter().flatten() {
            asked.prompt.insert_str(0, note);
        }
        // another harness taking over: what it missed goes first, with the user's rules (v1 handoff.js)
        let asked = Turn { prompt: Box::pin(self.with_handoff(&resumed, &asked, asked.prompt.clone())).await, ..asked };
        let mut run = self.harness_run(&resumed, &asked, &ctx, harness.as_ref());
        // the files the turn names by upload id, on disk where the harness can read them (orch #1)
        run.attachments = self.files_for_run(&run.attachments).await;
        // a side discussion runs in the main task's folder, with where it stands before the user's words (orch #5)
        if is_side(&s) {
            self.side_discussion_run(&s, &mut run, &hooked.prompt).await;
        }
        with_next(&mut run, &next, harness.info().fork);
        crate::more::cut_run(&s, &mut run);
        // a resumed conversation's counters are its running total: what its last turn here left comes off
        (run.prior, run.unknown_prior) = self.prior_of(&s, &turn, run.resume_id.as_deref()).await;
        run.mode = wisp_runtime_core::cap::at_cap(run.mode, capped);
        run.capped = capped.is_some();
        // Plan that runs commands (v1 #794 `planRuns`): yours or a side discussion's, not one from a channel or trigger
        let outside = run.mode == Mode::Plan && self.started_outside(&s).await;
        run.plan_commands = wisp_runtime_core::plan::runs_commands(run.mode, is_side(&s), outside);
        // ADR-0183: a task's own turn may leave its process up for the next one (never a side discussion's, a lean run
        // or a fork, whose process is a copy for this run alone)
        run.keep_running = self.keep_running() && !is_side(&s) && !run.lean && !run.fork;
        only_talks(&s, &mut run, self.host.uploads()).await;
        // ADR-0217: and a follow-up may join it while it runs, on the same terms
        run.join = self.follow_up_joins() && !s.talks() && !is_side(&s) && !run.lean && !run.fork;
        // ADR-0221 §2: every harness that can streams its prose and thoughts as they are written
        run.stream = true;
        if turn.idx == 0 && !claim.cancelled() {
            self.record_setup(&s, &run);
            // what went into its first request, for the button under it (ADR-0208, off by default)
            self.peek_context(&s, &turn, &harness, &run);
        }
        self.say_approve(&s, &run, harness.info()).await;
        // boxed: every start comes through here, so its callers' futures stay small
        Box::pin(self.launch_turn(&s, turn, &harness, &run, &claim)).await
    }

    /// The mode this turn runs in when not the task's own (`before:run`'s `once`): a side discussion runs with its main
    /// task's access, the main task's mode, never below Edits (audit user-side-full-access), decided before the run is
    /// made so its MCP servers are that mode's too. One whose mode you picked keeps it (ADR-0302).
    async fn side_once(&self, s: &Session, once: Option<Mode>) -> Option<Mode> {
        if s.talks() {
            // one that works does so in the mode it was given, never raised as a side discussion's is
            return if s.works() { once } else { Some(Mode::Plan) };
        }
        let Some(main) = side_main(s).filter(|_| !crate::side_task::own_mode(s)) else { return once };
        let floor = crate::side_task::side_mode(self.repo.session(main).await.map_or(s.mode, |m| m.mode));
        Some(once.filter(|o| o.rank() > floor.rank()).unwrap_or(floor))
    }

    /// The turn's CLI spawned, or its turn ended at once when it couldn't be; refused when the task was deleted while
    /// it started (its CLI never spawned, and nothing more is written for it).
    async fn launch_turn(
        self: &Arc<Self>,
        s: &Session,
        turn: Turn,
        h: &Arc<dyn Harness>,
        run: &HarnessRun,
        claim: &Claim,
    ) -> Result<TurnId> {
        match self.spawn_run(s, &turn, h, run, claim).await {
            Ok(true) => {}
            Ok(false) => return Err(RuntimeError::NoTask(s.id.0.clone())),
            Err(e) => {
                let text = e.to_string();
                self.finish_now(s.id.as_str(), turn.id.as_str(), &text).await?;
                // its CLI never ran (gone, its folder unmade): read back as not started (a trial's pair goes as one)
                self.mark_unspawned(s.id.as_str(), turn.id.as_str()).await?;
            }
        }
        Ok(turn.id)
    }

    /// The turn's CLI couldn't be spawned: `ext["wisp.runtime"].spawnFailed`, beside what its end kept there.
    async fn mark_unspawned(self: &Arc<Self>, sid: &str, tid: &str) -> Result<()> {
        let _guard = self.task_lock(sid).await;
        let mut s = self.repo.session(sid).await?;
        let mut t = self.repo.turn(tid).await?;
        let own = t.ext.entry("wisp.runtime".to_owned()).or_insert_with(|| serde_json::json!({}));
        if !own.is_object() {
            *own = serde_json::json!({});
        }
        if let Some(o) = own.as_object_mut() {
            o.insert(SPAWN_FAILED.into(), Value::Bool(true));
        }
        self.persist(&mut s, vec![t]).await.map(drop)
    }

    /// The turn `item` starts, as it's saved (running, from now).
    /// The turn `item` starts: a new one after the task's last, or, for a held turn started (Start now, its reset), that
    /// same turn in its place (`release_held`'s `opts.turn`), so the page updates the held card instead of a new one.
    async fn next_turn(&self, s: &Session, item: &QueueItem) -> Result<Turn> {
        let again = item
            .opts
            .as_ref()
            .and_then(|o| o.get("turn"))
            .and_then(|t| Some((TurnId(t.get("id")?.as_str()?.to_owned()), u32::try_from(t.get("idx")?.as_u64()?).ok()?)));
        if let Some((id, idx)) = again {
            return Ok(Turn { id, ..self.new_turn(s, item, idx) });
        }
        let idx = self.repo.turns(s.id.as_str(), None, Some(1)).await?.last().map_or(0, |t| t.idx + 1);
        let turn = self.new_turn(s, item, idx);
        // a follow-up's turn takes its queue item's id when the client drew it (`runtime.followUp`'s `turn_id`, checked
        // unused there) and no turn has it yet, so the card the client showed at once is this turn (B35)
        if crate::runtime::is_task_id(&item.id) && self.repo.turn(&item.id).await.is_err() {
            return Ok(Turn { id: TurnId(item.id.clone()), ..turn });
        }
        Ok(turn)
    }

    fn new_turn(&self, s: &Session, item: &QueueItem, idx: u32) -> Turn {
        Turn {
            id: TurnId::new(),
            session_id: s.id.clone(),
            idx,
            prompt: item.text.clone(),
            agent: s.agent.clone(),
            model: s.model.clone(),
            effort: s.effort.clone(),
            account: s.account.clone(),
            mode: s.mode,
            attachments: item.attachments.clone(),
            by: item.by.clone(),
            surface: item.surface.clone(),
            status: TurnStatus::Running,
            started_at: self.now(),
            ..Turn::default()
        }
    }

    /// Parks a turn a `before_run` interceptor held: the task goes to Review with why, and nothing runs.
    async fn hold_turn(
        self: &Arc<Self>,
        mut s: Session,
        mut turn: Turn,
        h: wisp_runtime_api::model::Held,
        claim: &Claim,
    ) -> Result<TurnId> {
        turn.status = TurnStatus::Held;
        turn.held = Some(h.clone());
        s.state = SessionState::Review;
        s.unread = true;
        // a turn asked for it: the task is back in the list, with why it waits (and its folder stays)
        s.archived = false;
        s.updated_at = self.now();
        self.persist_start(&mut s, vec![turn.clone()], claim).await?;
        self.host.emit(Emitted::Task("task.held", crate::host::fact(&s, Some(&turn.id), "held", &format!("{} ({})", h.kind, h.by), None)));
        self.host.emit(Emitted::Held(TurnHeld { session_id: s.id.clone(), turn_id: turn.id.clone(), by: h.by, kind: h.kind }));
        Ok(turn.id)
    }

    /// What `runtime.run@1` contributors keep on a turn just before it runs (at most [`BEFORE_TURN_MS`] each). One that
    /// runs out of time is said in the log: git's is the turn's rollback, and the turn runs without it.
    ///
    /// [`BEFORE_TURN_MS`]: wisp_runtime_api::points::BEFORE_TURN_MS
    async fn kept_before(&self, s: &Session, turn: &mut Turn) {
        // a talk run changes no files: nothing to go back to, and the user is waiting on the line (ADR-0242)
        if s.talks() {
            return;
        }
        let wait = std::time::Duration::from_millis(wisp_runtime_api::points::BEFORE_TURN_MS);
        for part in self.host.run_parts() {
            match tokio::time::timeout(wait, part.before_turn(s)).await {
                Ok(Some((k, v))) => {
                    turn.ext.insert(k, v);
                }
                Ok(None) => {}
                Err(_) => tracing::warn!(task = %s.id, part = part.id(), "runtime: kept nothing on the turn: {} s ran out", wait.as_secs()),
            }
        }
    }

    /// Every `runtime.run@1` contributor's `ready` (in order, the first refusal wins), then the folders themselves:
    /// a task whose folder, or one of its extra folders (`dirs`), is gone and that nobody brought back is refused,
    /// never run somewhere else or without it. A turn (`turn`: its id), a /btw and `runtime.quick` (None) all come
    /// through here.
    pub(crate) async fn folder_ready(&self, s: &Session, turn: Option<&TurnId>) -> std::result::Result<(), String> {
        let wait = std::time::Duration::from_millis(wisp_runtime_api::points::READY_MS);
        for part in self.host.run_parts() {
            match tokio::time::timeout(wait, part.ready(s, turn)).await {
                Ok(Ok(())) => {}
                Ok(Err(why)) => return Err(why),
                Err(_) => return Err(format!("This task's folder didn't come back in time ({}).", part.id())),
            }
        }
        folder_there(&s.cwd).await?;
        for dir in &s.dirs {
            extra_there(dir).await?;
        }
        Ok(())
    }

    /// What the task had (ADR-0029), at its first run; its MCP servers probed in the background.
    fn record_setup(&self, s: &Session, run: &HarnessRun) {
        let harness = self.harness(&s.agent).ok();
        let dirs = harness.as_ref().map(|h| h.skill_dirs(&run.cwd)).unwrap_or_default();
        let available = crate::setup::available(s, run, &s.agent, &dirs);
        let servers: Vec<(String, Value)> = run.mcp_servers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let host = self.host.clone();
        crate::setup::record(
            self.repo.store.clone(),
            Arc::new(self.proc.clone()),
            self.probes.clone(),
            self.host.net(),
            harness,
            s.id.0.clone(),
            available,
            servers,
            &move |f| host.spawn(f),
        );
    }

    /// `before:run` vetoed it, its folder can't be made ready, or its harness is gone: the turn says why, and the
    /// task lands (out of Archived, where the refusal would go unseen).
    async fn refused(self: &Arc<Self>, mut s: Session, mut turn: Turn, why: &str, claim: &Claim) -> Result<TurnId> {
        turn.status = TurnStatus::Error;
        turn.is_error = true;
        turn.ended_at = Some(self.now());
        turn.presentation = Some(shown(NOT_STARTED, why, "blocked"));
        s.state = SessionState::Review;
        s.unread = true;
        s.archived = false;
        s.updated_at = self.now();
        self.persist_start(&mut s, vec![turn.clone()], claim).await?;
        Ok(turn.id)
    }

    /// A turn's start written over the task as it is now, under its lock: `s` was read before the start's awaits
    /// (folder, `before:run`, run parts), so another plugin's slot written meanwhile (`runtime.setExt`: a goal
    /// dropped) is kept, never put back as `s` had it. Runtime's own slot is the start's.
    /// A task deleted meanwhile (its claim cancelled, or its row gone) is refused: the write would put its row back.
    /// `persist_start` for a turn that runs: a lead's turn takes over the delegations its last one still owes, in
    /// the same write (`more::report_back`). The records it took.
    async fn persist_run_start(self: &Arc<Self>, s: &mut Session, turn: &mut Turn, claim: &Claim) -> Result<Vec<Value>> {
        let _guard = self.task_lock(s.id.as_str()).await;
        if claim.cancelled() {
            return Err(RuntimeError::NoTask(s.id.0.clone()));
        }
        let now = self.repo.session(s.id.as_str()).await?;
        keep_queue_and_title(s, &now);
        carry_others_ext(s, now.ext);
        let (prev, taken) = self.take_over_owed(s, turn).await?;
        self.persist(s, prev.into_iter().chain(std::iter::once(turn.clone())).collect()).await?;
        Ok(taken)
    }

    async fn persist_start(self: &Arc<Self>, s: &mut Session, turns: Vec<Turn>, claim: &Claim) -> Result<()> {
        let _guard = self.task_lock(s.id.as_str()).await;
        if claim.cancelled() {
            return Err(RuntimeError::NoTask(s.id.0.clone()));
        }
        let now = self.repo.session(s.id.as_str()).await?;
        keep_queue_and_title(s, &now);
        carry_others_ext(s, now.ext);
        self.persist(s, turns).await.map(drop)
    }

    /// v1 `outsideTask`: the task, or one of its leads (up to `plan::MAX_LEADS`), was started by a trigger or carries
    /// a mode cap (a channel's).
    async fn started_outside(&self, s: &Session) -> bool {
        let mut leads: Vec<Session> = Vec::new();
        let mut up = s.parent_id.clone();
        while let Some(p) = up.take().filter(|_| leads.len() < wisp_runtime_core::plan::MAX_LEADS) {
            let Ok(x) = self.repo.session(p.as_str()).await else { break };
            up.clone_from(&x.parent_id);
            leads.push(x);
        }
        let origins: Vec<wisp_runtime_core::plan::Origin<'_>> = std::iter::once(s)
            .chain(&leads)
            .map(|x| wisp_runtime_core::plan::Origin {
                capped: crate::capped::cap_of(x).is_some(),
                triggered_by: x.ext.get("wisp.runtime").and_then(|o| o.pointer("/spec/lineage/triggeredBy")).and_then(Value::as_str),
                started_by: x.ext.get("wisp.runtime").and_then(|o| o.get("startedBy")).and_then(Value::as_str),
            })
            .collect();
        wisp_runtime_core::plan::outside(&origins)
    }

    /// v1 `teamNote` for the lead's roster (`ext["wisp.runtime"].subagents`), '' without one or a harness that
    /// can't take wisp's tools.
    fn team_note(&self, s: &Session, ask_tool: Option<&str>) -> String {
        let team: Vec<wisp_runtime_core::prompt::subagents::Member> = s
            .ext
            .get("wisp.runtime")
            .and_then(|o| o.get("subagents"))
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(|m| serde_json::from_value(m.clone()).ok()).collect())
            .unwrap_or_default();
        let tool = ask_tool.map(|a| a.rsplit_once("ask_user").map_or_else(|| "delegate".to_owned(), |(pre, _)| format!("{pre}delegate")));
        let name = |id: &str| self.harness(id).ok().map(|h| h.info().name.clone());
        wisp_runtime_core::prompt::subagents::team_note(&team, &name, tool.as_deref())
    }

    /// How the task's runs are told to answer: `(plain, chat_mode)`, wisp blocks off and Chat mode (`chat_mode`; never for a crew
    /// job or a subagent, whose reader expects reports). The system prompt and the drive read the same pair, so a turn
    /// is judged done by the answer it was asked for.
    fn answer_style(&self, s: &Session) -> (bool, bool) {
        let user_task = s.parent_id.is_none() && !s.ext.contains_key("wisp.crew");
        let plain = !self.on_unless_off("runtime.blocks") && user_task;
        let chat_mode = self.chat_mode(s);
        (plain, chat_mode)
    }

    /// What wisp itself tells an agent, before what its plugins add. One that only talks hears only its rules (ADR-0242).
    fn own_system(&self, s: &Session, info: &wisp_runtime_api::harness::HarnessInfo) -> String {
        if s.talks() {
            return String::new();
        }
        // v1 runner.js:1379: the app block and wisp_watch unless switched off; blocks (`runtime.blocks`) and Chat mode
        // (`settings.transcript`) are independent: Chat mode drops the end-of-turn report while still allowing inline
        // blocks when `runtime.blocks` is enabled (never for a crew job or a subagent, whose reader expects reports)
        let (apps, watch) = (self.on_unless_off("runtime.apps"), self.on_unless_off("runtime.watch"));
        let (plain, chat_mode) = self.answer_style(s);
        // a subagent asks its lead; a side discussion (a task under its main one) is the user's, as its main task is
        let sub = s.lead().is_some();
        let ask = sub.then(|| wisp_runtime_core::prompt::subagents::SUBAGENT_ASK.to_owned());
        let mut system = system_prompt(&SystemOpts {
            ask_tool: info.ask_tool.clone(),
            ask,
            apps,
            watch,
            blocks: !plain,
            chat_mode,
            ..SystemOpts::default()
        });
        // a lead hears about its team (v1 runner.js:1379 `teamNote`: Delegate's rows, a preset, a crew member's linked
        // delegates, or ad-hoc delegation guidance) where `delegate` is offered; see `delegates_through_wisp`
        if self.delegates_through_wisp(s, info) {
            system.push_str(&self.team_note(s, info.ask_tool.as_deref()));
        }
        // a side discussion: what it is and what it may do (v1 sideNote)
        system.push_str(&self.side_system(s, info));
        system
    }

    fn harness_run(&self, s: &Session, t: &Turn, ctx: &BeforeRunCtx, h: &dyn Harness) -> HarnessRun {
        let info = h.info();
        let tools = crate::mentions::tool_prefix(info);
        let parts: Vec<String> =
            self.host.prompt_parts().iter().map(|p| p.part_with(s, tools.as_deref())).filter(|p| !p.is_empty()).collect();
        let mut system = self.own_system(s, info);
        for p in &parts {
            system.push_str("\n\n");
            system.push_str(p);
        }
        let mut prompt = t.prompt.clone();
        // v1 withProtocol: a CLI without a system-prompt flag hears it ahead of the first prompt
        if !info.system_prompt_flag && s.resume_id.is_none() {
            prompt = format!("{}\n\n---\n\n# Task\n\n{prompt}", system.trim());
        }
        let mut env = BTreeMap::from([("WISP_TASK".to_owned(), s.id.0.clone())]);
        for part in self.host.run_parts() {
            env.extend(part.env(s));
        }
        if self.on_unless_off("runtime.watch") && !s.talks() {
            env.insert("WISP_WATCH".into(), "1".into());
        }
        // wisp's own MCP server (ask_user, delegate, wisp_save…), with a token for this task only
        let mut mcp_servers = BTreeMap::new();
        if let Some(acc) = self.host.agent_access() {
            let (url, token) = (acc.url(), acc.token(s.id.as_str()));
            if info.ask_tool.is_some() {
                mcp_servers.insert("wisp".to_owned(), serde_json::json!({ "type": "http", "url": format!("{url}/api/mcp"), "headers": { "x-wisp-token": token, "x-wisp-session": s.id.0 } }));
            }
            env.insert("WISP_URL".into(), url);
            env.insert("WISP_TOKEN".into(), token);
        }
        // a repo that keeps its agent history (ADR-0033): its tools (`wisp mcp`: history, blame, task)
        // (a task with no folder has no repo: `Path::new("")` would find the server's own `.wisp/`, and `$HOME/.wisp`
        // is wisp's own app data directory — never a repo's history folder)
        if let Ok(dir) = wisp_runtime_api::paths::Folder::of(&s.cwd)
            && let Some(repo) = dir.path().ancestors().find(|d| {
                let w = d.join(".wisp");
                w.is_dir()
                    && !w.join("wisp.db").exists()
                    && !w.join("server.json").exists()
                    && !w.join("worktrees").is_dir()
                    && (w.join("wisp.yml").is_file() || w.join("tasks").is_dir())
            })
            && let Ok(exe) = std::env::current_exe()
        {
            mcp_servers.insert("wisp-history".to_owned(), serde_json::json!({ "type": "stdio", "command": exe.display().to_string(), "args": ["mcp", "--repo", repo.display().to_string()] }));
        }
        // the MCP servers other plugins give this run (connectors: a formula's `connectors:`)
        let q = wisp_runtime_api::points::McpQuery {
            mode: ctx.once.unwrap_or(s.mode),
            harness: s.agent.clone(),
            team: team_of(s),
            turn_id: t.id.0.clone(),
            sub: s.lead().is_some(),
        };
        for part in self.host.run_parts() {
            for (k, v) in part.mcp_servers(s, &q) {
                mcp_servers.entry(k).or_insert(v);
            }
        }
        // the browser its agent drives (ADR-0128): a headless one or a sandbox's as the `browser` server (a name no
        // connector can take: `OWN_MCP_SERVERS`, trusted by name); Claude in Chrome goes by flag (`HarnessRun::browser`)
        let (browser, server) = self.run_browser(&s.agent, info);
        if let Some(server) = server {
            mcp_servers.entry(wisp_runtime_api::harness::browser::BROWSER_SERVER.to_owned()).or_insert(server);
        }
        if s.talks() {
            mcp_servers.retain(|name, _| name == "wisp");
        }
        let variant = crate::trial::variant_of(s);
        HarnessRun {
            session_id: s.id.0.clone(),
            turn_id: t.id.0.clone(),
            prompt,
            attachments: t.attachments.clone(),
            cwd: s.cwd.clone(),
            dirs: s.dirs.clone(),
            resume_id: s.resume_id.clone(),
            mode: ctx.once.unwrap_or(s.mode),
            model: s.model.clone(),
            effort: s.effort.clone(),
            system_prompt: system,
            mcp_servers,
            env,
            account_env: ctx.account_env.clone(),
            untrusted: ctx.untrusted,
            // the program `harnesses:` points at (`from: path`)
            bin: s.ext.get("wisp.runtime").and_then(|o| o.pointer("/brief/bin")).and_then(serde_json::Value::as_str).map(str::to_owned),
            probe: true,
            // v1 leanTask: lean when the task asked, or Settings says every run
            quiet: self.lean_task(s),
            // v1 defaults.subagentModel: the model Claude Code's subagents run on ('task' is the task's own); the task's
            // own pick (Try it two ways, `ext["wisp.runtime"].variant`) wins, '' included
            subagent_model: crate::trial::subagents_on(variant.subagent_model.as_deref(), &self.text_setting("runtime.subagentModel")),
            skills: if variant.skills.as_deref() == Some("off") { "off".into() } else { String::new() },
            delegating: self.delegates_through_wisp(s, info),
            browser,
            ..HarnessRun::default()
        }
    }

    /// A lead that delegates through wisp: told so in its system prompt (`team_note`), and its harness's own subagent
    /// tool off (`HarnessRun::delegating`), one predicate so the two never drift apart. A top-level task or a side
    /// discussion (it has its main task's team, ADR-0123); never a subagent, a host without wisp's MCP server, or a
    /// harness that can't take wisp's tools.
    fn delegates_through_wisp(&self, s: &Session, info: &wisp_runtime_api::harness::HarnessInfo) -> bool {
        !s.talks() && s.lead().is_none() && self.host.agent_access().is_some() && info.ask_tool.as_deref().is_some_and(|t| !t.is_empty())
    }

    /// Where the run's usage counters start (`HarnessRun::prior`, `unknown_prior`): Claude Code and Codex report the
    /// conversation's running total, so a resumed turn is told the totals the conversation had after its last turn
    /// here, or, when none is known (a chat brought in, adopted or restored), that its first result is the baseline.
    async fn prior_of(&self, s: &Session, turn: &Turn, resume: Option<&str>) -> (Option<Value>, bool) {
        if resume.is_none() {
            return (None, false);
        }
        let turns = self.repo.turns(s.id.as_str(), Some(turn.idx), Some(PRIOR_LOOKBACK)).await.unwrap_or_default();
        prior_from(&turns, &s.agent, resume)
    }

    /// `Ok(false)`: its claim was cancelled (the task deleted) before the spawn: nothing spawned.
    async fn spawn_run(self: &Arc<Self>, s: &Session, t: &Turn, h: &Arc<dyn Harness>, run: &HarnessRun, claim: &Claim) -> Result<bool> {
        // ADR-0183: the task's process still up from its last turn takes this one when its harness says it can
        if let Some(parked) = self.warm.take(s.id.as_str()) {
            let bytes = (parked.agent == t.agent).then(|| h.next_turn(&parked.run, run)).flatten();
            if let Some(bytes) = bytes {
                match self.resume_parked(s, t, h, run, claim, (parked, bytes)) {
                    Some(true) => return Ok(true),
                    None => return Ok(false),
                    // it ended meanwhile: a new one spawns
                    Some(false) => {}
                }
            } else {
                tracing::debug!(task = %s.id, "runtime: the parked process can't run this turn: a new one spawns");
            }
        }
        h.before_launch(&crate::sys::ProcSys::probing(self.proc.clone(), self.probes.clone(), false), run).await;
        let launch = h.launch(run)?;
        let tmp = write_files(&format!("wisp-run-{}", t.id), &launch).await?;
        // its launch files (an MCP config with the run's token and a connector's secrets, ADR-0116) go on every way out:
        // the run ended, its drive was dropped (wisp.runtime switched off), or it never spawned
        let files = LaunchDir::of(&launch, &tmp);
        let fill = |x: &str| x.replace("{tmp}", &tmp);
        let mut set: Vec<(String, String)> = run.env.iter().chain(&run.account_env).map(|(k, v)| (k.clone(), v.clone())).collect();
        set.extend(launch.env.iter().map(|(k, v)| (k.clone(), fill(v))));
        let cwd = run_folder(&launch.cwd, &s.cwd, &s.id.0).await?;
        let home = cwd.clone();
        let opts = SpawnOpts {
            cwd: Some(cwd),
            env: Env { clear: false, set, remove: launch.env_remove.clone() },
            no_stdin: launch.stdin == Stdin::Null,
            // the CLI's tree goes with the plugin's scope (switching wisp.runtime off), as its drive does
            scope: self.host.scope(),
            ..SpawnOpts::default()
        };
        let args: Vec<String> = launch.args.iter().map(|a| fill(a)).collect();
        // the spawn and its `Live` entry as one step against a delete's cancel: it lands before (nothing spawns) or
        // after (it finds `Live` and stops the run there)
        let spawned = claim.unless_cancelled(|| -> Result<_> {
            let child = self.proc.spawn(&launch.program, &args, opts)?;
            let pid = child.pid();
            let (handle, rx) = child.split();
            let (ended_tx, ended) = tokio::sync::watch::channel(());
            self.warm.spawned(&s.id.0, pid, home, ended.clone());
            let mut all = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let ctl_rx = self.insert_live(&mut all, s, t, (pid, joinable(h.as_ref(), run), questions_only(run)), ended);
            drop(all);
            Ok((handle, rx, ctl_rx, ended_tx, pid))
        });
        let Some(spawned) = spawned else {
            return Ok(false);
        };
        let (handle, rx, ctl_rx, ended_tx, pid) = spawned?;
        if let Stdin::Bytes(b) | Stdin::Stream(b) = &launch.stdin {
            // a CLI that exited before reading its prompt is driven all the same: `Live` is in, and only its drive
            // takes it out (a turn whose write failed here read as running forever, its follow-ups queued unstarted);
            // its exit ends the turn with what it said, and the next queued follow-up starts
            if let Err(err) = handle.write(b.clone()) {
                tracing::warn!(task = %s.id, %err, "runtime: the prompt didn't reach the CLI");
            }
            // a stream stays open: the driver writes the rest (ADR-0158)
            if matches!(launch.stdin, Stdin::Bytes(_)) {
                handle.close_stdin();
            }
        }
        let rt = self.clone();
        let driver = h.driver(run);
        let first = crate::drive::Driven::new(s, t, h.as_ref(), run);
        // parked between turns, it waits on the same `ended` (a delete waits for the process itself to go)
        let process = crate::drive::Process { handle, rx, pid, ended: ended_tx.subscribe() };
        // on the plugin's scope: switching wisp.runtime off ends the drive (and its CLI, through the spawn's scope)
        self.host.spawn(Box::pin(async move {
            rt.drive(first, driver, process, ctl_rx).await;
            drop(files);
            drop(ended_tx);
        }));
        Ok(true)
    }

    /// The task's `Live` entry for a turn on process `pid` (a new one, or a parked one taking its next turn), under
    /// `live`'s lock: a Stop or an interrupt that came while it started reaches it now.
    fn insert_live(
        &self,
        all: &mut HashMap<String, Live>,
        s: &Session,
        t: &Turn,
        (pid, joinable, questions_only): (u32, bool, bool),
        ended: tokio::sync::watch::Receiver<()>,
    ) -> mpsc::UnboundedReceiver<Ctl> {
        let (ctl, ctl_rx) = mpsc::unbounded_channel();
        // a Stop that came while it started: it stops now
        let stopping = self.stops.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(s.id.as_str());
        let resumable = s.resume_id.is_some();
        let interrupting = !stopping
            && resumable
            && self.pending_interrupt.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(s.id.as_str());
        if stopping {
            self.pending_interrupt.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(s.id.as_str());
            let _ = ctl.send(Ctl::Stop);
        } else if interrupting {
            let _ = ctl.send(Ctl::Interrupt);
        }
        let live = Live {
            pid,
            resumable,
            talk: None,
            finished: false,
            stopping,
            interrupting,
            in_place: false,
            joinable,
            questions_only,
            label: None,
            account: t.account.clone(),
            changes: Vec::new(),
            ctl,
            ended,
        };
        all.insert(s.id.0.clone(), live);
        // `live` has it now: no longer starting (cleared here, not when the start returns, so a run that ends at
        // once never reads as starting after its end: B37)
        self.starting.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(s.id.as_str());
        ctl_rx
    }

    /// ADR-0183: the turn handed to the task's parked process, as one step against a delete's cancel (as a spawn is).
    /// `None`: cancelled (the parked process goes); `Some(false)`: it ended before it could take the turn.
    fn resume_parked(
        &self,
        s: &Session,
        t: &Turn,
        h: &Arc<dyn Harness>,
        run: &HarnessRun,
        claim: &Claim,
        (parked, bytes): (crate::warm::Parked, Vec<u8>),
    ) -> Option<bool> {
        let driver = h.driver(run);
        claim.unless_cancelled(move || {
            // a drive still waiting holds its receiver: no room means it ended meanwhile
            let Ok(permit) = parked.tx.try_reserve() else {
                return false;
            };
            let mut all = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let ctl = self.insert_live(&mut all, s, t, (parked.pid, joinable(h.as_ref(), run), questions_only(run)), parked.ended.clone());
            drop(all);
            let run = crate::drive::Driven::new(s, t, h.as_ref(), run);
            permit.send(crate::warm::Resume { run, driver, ctl, bytes });
            tracing::debug!(task = %s.id, pid = parked.pid, "runtime: the parked process takes the next turn");
            true
        })
    }

    /// Each run going now (finishing ones too: their CLI is still alive) as `(task, pid of the CLI wisp spawned)`.
    /// The tasks with a turn under way here: spawned, or saved as running and spawning (`GET /api/status`'s `live`).
    pub fn running_count(&self) -> u32 {
        let live = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let starting = self.starting.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let both = live.len() + starting.keys().filter(|k| !live.contains_key(*k)).count();
        u32::try_from(both).unwrap_or(u32::MAX)
    }

    /// Each CLI wisp keeps for a task, running a turn or parked for its next one (ADR-0183).
    pub fn live_pids(&self) -> Vec<(String, u32)> {
        let mut all: Vec<(String, u32)> = {
            let live = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            live.iter().map(|(id, l)| (id.clone(), l.pid)).collect()
        };
        let parked: Vec<(String, u32)> = self.warm.pids().into_iter().filter(|(id, _)| !all.iter().any(|(a, _)| a == id)).collect();
        all.extend(parked);
        all
    }

    /// ADR-0183 §4: a wake-up was scheduled on the task (`later.added`): it may be days away, so its parked process
    /// goes, and a turn running now isn't parked when it ends.
    pub fn scheduled(&self, id: &str) {
        let running = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains_key(id)
            || self.starting.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains_key(id);
        self.warm.scheduled(id, running);
    }

    /// The conversation the task's run is in, once its harness said it.
    pub(crate) fn live_talk(&self, id: &str) -> Option<String> {
        self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(id).and_then(|l| l.talk.clone())
    }

    pub(crate) fn send(&self, id: &str, c: Ctl) -> bool {
        let mut live = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(l) = live.get_mut(id) else {
            return false;
        };
        match c {
            Ctl::Stop => l.stopping = true,
            Ctl::Interrupt => l.interrupting = true,
            Ctl::Release | Ctl::Join(_) => {}
        }
        l.ctl.send(c).is_ok()
    }

    pub(crate) fn stop_run(&self, id: &str) {
        self.pending_interrupt.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(id);
        let mut live = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(l) = live.get_mut(id) {
            l.stopping = true;
            let _ = l.ctl.send(Ctl::Stop);
            return;
        }
        // its turn is saved as running and its CLI on its way: the spawn stops it (decided under `live`'s lock, as the
        // spawn's entry goes in, so a Stop lands either here or on `Live`)
        let starting = self.starting.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(id).is_some_and(|n| *n > 0);
        if starting {
            self.stops.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(id.to_owned());
        }
        drop(live);
    }
    /// The task's run, stopped, and once it let go (at most `STOP_WAIT`): nothing of it is still at work in the
    /// task's folder after this. A delete waits on it: a deleted delegate's copy is removed right after (ADR-0060),
    /// and a drive still parsing the CLI's last output ran git there meanwhile (its pin's temporary index), so the
    /// copy's removal failed with "Directory not empty" and the copy stayed.
    /// A run still starting (claimed, not spawned yet: its folder made ready, `before:run`) or a /btw is cancelled
    /// first, then `Live` is read: a start that spawned before the cancel has its entry in by then (`claims.rs`).
    pub(crate) async fn stop_and_wait(&self, id: &str) {
        let mut waits = self.claims.cancel(id);
        // its process parked for the next turn goes too, and is waited on (it may hold the folder a delete removes)
        waits.extend(self.warm.cool(id));
        waits.extend(self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(id).map(|l| l.ended.clone()));
        self.stop_run(id);
        let all = async {
            for w in &mut waits {
                let _ = w.changed().await;
            }
        };
        if tokio::time::timeout(STOP_WAIT, all).await.is_err() {
            tracing::warn!(task = id, "runtime: a stopped run didn't let go in {} s", STOP_WAIT.as_secs());
        }
    }

    /// The processes kept for their tasks' next turns in `path`, a folder about to be removed, let go; returns once none
    /// is left there (at most `STOP_WAIT`). Windows refuses to delete a folder a process works in.
    pub async fn let_go(&self, path: &str) {
        if !self.warm.let_go(path, STOP_WAIT).await {
            tracing::warn!(path, "runtime: a process is still in a folder to remove after {} s", STOP_WAIT.as_secs());
        }
    }

    /// ADR-0217: the task's running turn can take a follow-up now: launched for it, its answer not in, not being stopped
    /// or interrupted.
    pub(crate) fn joinable_now(&self, id: &str) -> bool {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)
            .is_some_and(|l| l.joinable && !l.finished && !l.stopping && !l.interrupting)
    }

    pub(crate) fn interrupt(&self, id: &str) {
        self.send(id, Ctl::Interrupt);
    }
    pub(crate) fn release_linger(&self, id: &str) {
        self.send(id, Ctl::Release);
    }
}

impl Runtime {
    /// ADR-0217: `ext["wisp.runtime"].joins` on a turn a follow-up may join (Settings, a task's own turn, not a fork's
    /// first, a harness that can), so the reply box draws no turn of its own for one.
    fn mark_joinable(&self, s: &Session, turn: &mut Turn, h: &dyn Harness, next: &Value) {
        let joins = self.follow_up_joins() && !is_side(s) && next.get("fork") != Some(&Value::Bool(true)) && h.joins(&joins_probe());
        if joins && let Some(o) = turn.ext.entry("wisp.runtime".to_owned()).or_insert_with(|| serde_json::json!({})).as_object_mut() {
            o.insert("joins".to_owned(), Value::Bool(true));
        }
    }
}

/// `Live::questions_only` for `run`.
fn questions_only(run: &HarnessRun) -> bool {
    run.mode == Mode::Auto && run.approves()
}

/// ADR-0217: a run that asks to be joinable, to ask a harness whether it can be before the turn's own run is made.
fn joins_probe() -> HarnessRun {
    HarnessRun { join: true, ..HarnessRun::default() }
}

/// ADR-0217: a turn launched so a follow-up can join it: asked for (`HarnessRun::join`) and its harness can.
fn joinable(h: &dyn Harness, run: &HarnessRun) -> bool {
    run.join && h.joins(run)
}

/// Where a harness runs, never the server's own folder: the launch's folder, else the task's; with neither
/// (adopted from a share, made before `specs::folder`, a `runtime.quick` with no folder) one empty folder of
/// its own under the temp dir, the same each turn for `scratch` so a resume finds it. A relative folder is
/// refused: it would resolve against the server's folder.
/// Every ext slot but runtime's own as `now` has it (other plugins write theirs under the task's lock).
/// Runtime's own fields the list sets at any time (`runtime.pin`) come from `now` too: a pin made while the turn
/// started was overwritten by the copy read before the start's awaits (TRY-17 #30). So do whose title it has and the
/// team a follow-up gave it (`give_team`).
fn carry_others_ext(s: &mut Session, mut now: wisp_runtime_api::model::Ext) {
    let mut own = s.ext.remove(OWN);
    for key in [PINNED, TITLE_AUTO, SUBAGENTS] {
        let set = now.get(OWN).and_then(|o| o.get(key)).cloned();
        if let Some(o) = own.as_mut().and_then(Value::as_object_mut) {
            match set {
                Some(v) => o.insert(key.to_owned(), v),
                None => o.remove(key),
            };
        } else if let Some(v) = set {
            own = Some(serde_json::json!({ key: v }));
        }
    }
    match own {
        Some(own) => now.insert(OWN.to_owned(), own),
        None => now.remove(OWN),
    };
    s.ext = now;
}

const PINNED: &str = "pinned";
const TITLE_AUTO: &str = "titleAuto";
const SUBAGENTS: &str = "subagents";

const OWN: &str = "wisp.runtime";
/// How long `stop_and_wait` waits for a stopped run (its CLI's kill grace and tree sweep are 2 s each).
const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// How many turns back `prior_of` looks for the conversation's last counters (turns that left none, a stop before its
/// result, are passed over).
const PRIOR_LOOKBACK: u32 = 20;

/// `(prior, unknown_prior)` for a run on `agent` resuming `resume`, from the task's turns before it (oldest first): the
/// totals of the newest one that left any, when it ran on the same harness in the same conversation. Anything else
/// (another harness's, another conversation's, none at all: a chat brought in) leaves the counters' start unknown.
/// Nothing to resume: a fresh conversation, counted from zero.
pub(crate) fn prior_from(turns: &[Turn], agent: &str, resume: Option<&str>) -> (Option<Value>, bool) {
    let Some(resume) = resume else { return (None, false) };
    let last = turns.iter().rev().filter(|t| t.ended_at.is_some()).find_map(|t| Some((t, t.stats.as_ref()?.totals.as_ref()?)));
    match last {
        Some((t, totals)) if t.agent == agent && t.resume_id.as_deref() == Some(resume) => (Some(totals.clone()), false),
        _ => (None, true),
    }
}

/// A side discussion (`ext["wisp.runtime"].sideOf`, set by `runtime.create` for a task the user starts under another).
pub(crate) fn is_side(s: &Session) -> bool {
    side_main(s).is_some()
}

/// The main task a side discussion is about.
pub(crate) fn side_main(s: &Session) -> Option<&str> {
    s.side_of()
}

/// A run's folder of launch files, removed when this goes (ADR-0116: they may hold the run's token and a connector's
/// secrets). Held by the run's drive, so it goes when the run ends, when the drive is dropped (wisp.runtime switched
/// off), or at once when the run never spawned.
pub(crate) struct LaunchDir(Option<std::path::PathBuf>);

fn uses_tmp(launch: &Launch) -> bool {
    !launch.files.is_empty() || launch.args.iter().any(|a| a.contains("{tmp}")) || launch.env.values().any(|v| v.contains("{tmp}"))
}

impl LaunchDir {
    pub(crate) fn of(launch: &Launch, dir: &str) -> Self {
        Self(uses_tmp(launch).then(|| std::path::PathBuf::from(dir)))
    }
}

impl Drop for LaunchDir {
    fn drop(&mut self) {
        // a few small files: removed where the run lets go, whatever runtime is (or isn't) still up
        if let Some(d) = self.0.take() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// Launch folders a crash left (`wisp-run-*`, `wisp-side-*` under the temp folder) older than a week: removed at
/// start (ADR-0116). A newer one may be another wisp's running run on this computer, so it stays.
pub(crate) async fn sweep_launch_dirs() {
    const WEEK: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);
    let Ok(mut rd) = tokio::fs::read_dir(std::env::temp_dir()).await else { return };
    while let Ok(Some(e)) = rd.next_entry().await {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("wisp-run-") || name.starts_with("wisp-side-")) {
            continue;
        }
        let Ok(m) = tokio::fs::symlink_metadata(e.path()).await else { continue };
        let old = m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > WEEK);
        if m.is_dir() && old {
            let _ = tokio::fs::remove_dir_all(e.path()).await;
        }
    }
}

/// Files the launch asked for (an MCP config, a prompt file), in a temp folder of the run's own (`name`, under the
/// OS temp folder). Returns the folder, which the launch's `{tmp}` stands for.
pub(crate) async fn write_files(name: &str, launch: &Launch) -> Result<String> {
    let dir = std::env::temp_dir().join(name);
    if !uses_tmp(launch) {
        return Ok(dir.to_string_lossy().into_owned());
    }
    tokio::fs::create_dir_all(&dir).await.map_err(|e| RuntimeError::Invalid(e.to_string()))?;
    // the files may hold secrets (an MCP config with the run's wisp token and a connector's env, ADR-0116): the folder is
    // this user's only (0700), each file 0600; a folder someone else made there is refused, not written into
    if let Err(e) = private_dir(&dir).await {
        return Err(RuntimeError::Invalid(format!("the run's own folder {} isn't private: {e}", dir.display())));
    }
    for f in &launch.files {
        let wrote = if f.path.contains("..") {
            Err(RuntimeError::Invalid(format!("launch file {} leaves its folder", f.path)))
        } else {
            write_private(&dir.join(&f.path), f.contents.as_bytes()).await.map_err(|e| RuntimeError::Invalid(e.to_string()))
        };
        // nothing it wrote (a prompt, instructions) is left behind when it can't spawn
        if let Err(e) = wrote {
            let _ = tokio::fs::remove_dir_all(&dir).await;
            return Err(e);
        }
    }
    Ok(dir.to_string_lossy().into_owned())
}

/// `dir`, made this user's only (0700). A link at its name is refused, and so is a folder another user made there:
/// only a file's owner may change its mode, so the chmod is the ownership check. Not on Unix: the temp folder is the
/// user's own already.
async fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    let m = tokio::fs::symlink_metadata(dir).await?;
    if !m.is_dir() {
        return Err(std::io::Error::other("not a folder"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        tokio::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).await?;
    }
    Ok(())
}

/// `bytes` to `path`, readable by this user only (0600 on Unix), made fresh: an earlier file of the name is replaced.
async fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt as _;
    // a file in a folder of its own (Antigravity's plugin, `.agents/plugins/wisp/mcp_config.json`): inside the run's
    // private folder, so its subfolders are this user's only through it
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let _ = tokio::fs::remove_file(path).await;
    let mut o = tokio::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    o.mode(0o600);
    let mut f = o.open(path).await?;
    f.write_all(bytes).await?;
    f.flush().await
}

pub(crate) async fn run_folder(launch: &str, task: &str, scratch: &str) -> Result<std::path::PathBuf> {
    let named = if launch.trim().is_empty() { task } else { launch };
    if !named.trim().is_empty() {
        return wisp_runtime_api::paths::Folder::of(named)
            .map(wisp_runtime_api::paths::Folder::into_path)
            .map_err(|e| RuntimeError::Invalid(format!("Not a project folder: {e}")));
    }
    let dir = std::env::temp_dir().join(format!("wisp-scratch-{scratch}"));
    tokio::fs::create_dir_all(&dir).await.map_err(|e| RuntimeError::Invalid(format!("couldn't make a folder for the task: {e}")))?;
    Ok(dir)
}

/// A task with a folder runs only there: Err (the reason, as the turn says it) when it's gone or not a folder.
/// No folder at all, or a relative one, is left to `run_folder` (its own scratch folder, or refused).
pub(crate) async fn folder_there(cwd: &str) -> std::result::Result<(), String> {
    if wisp_runtime_api::paths::Folder::of(cwd).is_err() {
        return Ok(());
    }
    match tokio::fs::metadata(cwd).await {
        Ok(m) if m.is_dir() => Ok(()),
        _ => Err(format!("This task's folder is gone: {cwd}. It runs only there, so nothing was started.")),
    }
}

/// One of a task's extra folders (`dirs`): Err, with its name, when it's gone or not a folder (it's never dropped
/// from the run silently). A relative one is left as it is: the harness is given it as named.
pub(crate) async fn extra_there(dir: &str) -> std::result::Result<(), String> {
    if wisp_runtime_api::paths::Folder::of(dir).is_err() {
        return Ok(());
    }
    match tokio::fs::metadata(dir).await {
        Ok(m) if m.is_dir() => Ok(()),
        _ => Err(format!("One of this task's extra folders is gone: {dir}. It runs only with all of them, so nothing was started.")),
    }
}

/// What `before:run` hooks are handed for this turn: the task, the queued item and what it asked.
fn run_ctx(s: &Session, turn: &Turn, item: &QueueItem) -> BeforeRunCtx {
    BeforeRunCtx {
        session_id: s.id.clone(),
        turn_id: turn.id.clone(),
        agent: s.agent.clone(),
        account: s.account.clone(),
        model: s.model.clone(),
        effort: s.effort.clone(),
        mode: s.mode,
        cwd: s.cwd.clone(),
        prompt: item.text.clone(),
        by: item.by.clone(),
        hold: None,
        account_env: BTreeMap::new(),
        once: None,
        // a project declared without trusting its hooks or MCP servers (crate::kinds), or Run without them on a hold; an
        // agent that only talks (ADR-0242) never runs them, so nobody on a call is kept waiting to be asked about them. One
        // that works too is held by the project's rules as any other
        untrusted: (s.talks() && !s.works())
            || s.ext.get("wisp.runtime").and_then(|o| o.pointer("/brief/untrusted")).and_then(serde_json::Value::as_bool).unwrap_or(false)
            || item.opts.as_ref().and_then(|o| o.get("untrusted")).and_then(serde_json::Value::as_bool).unwrap_or(false),
        kind: if turn.idx == 0 { RunKind::First } else { RunKind::FollowUp },
        parent_id: s.parent_id.clone(),
        confirm_limit: item.opts.as_ref().and_then(|o| o.get("confirmLimit")).and_then(serde_json::Value::as_bool).unwrap_or(false),
        together: crate::trial::together(s, turn.idx),
        // the hold Start now released, boxed (the context rides in every run's future)
        released: item.opts.as_ref().and_then(|o| o.get("released")).and_then(|v| serde_json::from_value(v.clone()).ok()).map(Box::new),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod folder_tests {
    /// A harness (a turn, a /btw, `runtime.quick`) never spawns with no cwd, which is the server's own folder.
    #[tokio::test]
    async fn a_harness_runs_in_the_launchs_folder_else_the_tasks_else_its_own_scratch_never_the_servers() {
        let at = |p: &str| std::path::PathBuf::from(p);
        assert_eq!(super::run_folder("/launch", "/task", "t1").await.unwrap(), at("/launch"));
        assert_eq!(super::run_folder("", "/task", "t1").await.unwrap(), at("/task"));
        let scratch = super::run_folder(" ", "", "folder-test").await.unwrap();
        assert_eq!(scratch, std::env::temp_dir().join("wisp-scratch-folder-test"));
        assert!(scratch.is_dir(), "made, so the spawn finds it");
        for (launch, task) in [("relative", "/task"), ("", "src"), ("", ".")] {
            let e = super::run_folder(launch, task, "t1").await.unwrap_err();
            assert!(e.to_string().contains("Not a project folder"), "{launch:?} {task:?}: {e}");
        }
        std::fs::remove_dir_all(scratch).ok();
    }

    /// Audit I IS3 / ADR-0116: a launch file may hold the run's wisp token and a connector's secrets (the MCP config):
    /// it's written 0600 in a folder only this user may enter (0700), and a link at the folder's name is refused.
    #[cfg(unix)]
    #[tokio::test]
    async fn launch_files_are_this_users_only_audit_i_is3() {
        use std::os::unix::fs::PermissionsExt as _;
        let launch = wisp_runtime_api::harness::Launch {
            files: vec![wisp_runtime_api::harness::LaunchFile { path: "wisp-mcp.json".into(), contents: "{\"secret\":1}".into() }],
            ..wisp_runtime_api::harness::Launch::default()
        };
        let name = format!("wisp-run-perm-test-{}", std::process::id());
        let dir = std::path::PathBuf::from(super::write_files(&name, &launch).await.unwrap());
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(dir.join("wisp-mcp.json")).unwrap().permissions().mode() & 0o777, 0o600);
        // written again (a retry of the same turn): still 0600, its new contents
        super::write_files(&name, &launch).await.unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("wisp-mcp.json")).unwrap(), "{\"secret\":1}");
        std::fs::remove_dir_all(&dir).ok();
        // a link at the run's name (someone else's folder, or anywhere) is never written through
        let elsewhere = std::env::temp_dir().join(format!("{name}-elsewhere"));
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &dir).unwrap();
        assert!(super::write_files(&name, &launch).await.is_err());
        assert!(!elsewhere.join("wisp-mcp.json").exists());
        std::fs::remove_file(&dir).ok();
        std::fs::remove_dir_all(&elsewhere).ok();
    }

    /// The review of audit I IS3: a run that never spawned (its folder gone, a spawn error) or whose drive was dropped
    /// (wisp.runtime switched off) left its launch folder, with the run's token, behind. It goes with its guard.
    #[tokio::test]
    async fn a_runs_launch_folder_goes_however_the_run_ends_audit_i_is3() {
        let launch = wisp_runtime_api::harness::Launch {
            files: vec![wisp_runtime_api::harness::LaunchFile { path: "wisp-mcp.json".into(), contents: "{}".into() }],
            ..wisp_runtime_api::harness::Launch::default()
        };
        let dir = super::write_files(&format!("wisp-run-drop-test-{}", std::process::id()), &launch).await.unwrap();
        let guard = super::LaunchDir::of(&launch, &dir);
        assert!(std::path::Path::new(&dir).join("wisp-mcp.json").exists());
        let dropped = tokio::spawn(async move {
            let _held = guard;
            std::future::pending::<()>().await;
        });
        dropped.abort();
        let _ = dropped.await;
        assert!(!std::path::Path::new(&dir).exists(), "the folder went with the dropped drive");
        // a launch with no files has no folder to remove
        assert!(super::LaunchDir::of(&wisp_runtime_api::harness::Launch::default(), "/nonexistent").0.is_none());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;
    use wisp_runtime_api::model::Session;

    /// TRY-17 #30 (review): a pin (`runtime.pin`) made while a turn starts was overwritten by the start's write of
    /// runtime's own slot, read before the start's awaits: the pill showed, then went. The start keeps the pin as the
    /// task has it now, and keeps its own fields (a cap) as it read them.
    #[test]
    fn a_pin_made_while_a_turn_starts_survives_the_starts_write() {
        let mut s = Session::default();
        s.ext.insert("wisp.runtime".into(), json!({ "cap": "plan" }));
        let mut now = s.ext.clone();
        now.insert("wisp.runtime".into(), json!({ "cap": "plan", "pinned": true }));
        now.insert("wisp.goal".into(), json!({ "text": "x" }));
        super::carry_others_ext(&mut s, now.clone());
        assert_eq!(s.ext["wisp.runtime"], json!({ "cap": "plan", "pinned": true }));
        assert_eq!(s.ext["wisp.goal"], json!({ "text": "x" }));
        // unpinned meanwhile: it stays unpinned
        let mut s = Session::default();
        s.ext.insert("wisp.runtime".into(), json!({ "pinned": true }));
        let mut now = s.ext.clone();
        now.insert("wisp.runtime".into(), json!({}));
        super::carry_others_ext(&mut s, now);
        assert_eq!(s.ext["wisp.runtime"], json!({}));
    }

    /// A follow-up's team sent while a queued follow-up's turn starts was overwritten by the start's older copy: the
    /// removed team came back (`tests/team.rs` failed on CI when the start was slow).
    #[test]
    fn a_team_given_while_a_turn_starts_survives_the_starts_write() {
        for (read, set) in [(json!([{ "name": "tester" }]), json!([])), (json!([]), json!([{ "name": "tester" }]))] {
            let mut s = Session::default();
            s.ext.insert("wisp.runtime".into(), json!({ "cap": "plan", "subagents": read }));
            let mut now = s.ext.clone();
            now.insert("wisp.runtime".into(), json!({ "cap": "plan", "subagents": set }));
            super::carry_others_ext(&mut s, now);
            assert_eq!(s.ext["wisp.runtime"], json!({ "cap": "plan", "subagents": set }));
        }
    }

    fn item(opts: &serde_json::Value) -> wisp_runtime_api::model::QueueItem {
        serde_json::from_value(json!({ "id": "q1", "text": "go on", "at": 1, "opts": opts })).unwrap_or_else(|e| panic!("item: {e}"))
    }

    fn on_opus() -> Session {
        Session { agent: "claude".into(), model: "opus".into(), effort: "high".into(), ..Session::default() }
    }

    /// QA desktop r3 #1: a follow-up runs on the task's own model unless the reply box picks another, and a pick is what
    /// it says: "Default" is the harness's default (an empty model was dropped, so it kept Opus), and another harness
    /// never takes the old one's model.
    #[test]
    fn a_follow_ups_pick_is_its_run_default_included_and_none_keeps_the_tasks_own() {
        // nothing picked: the task's own
        let mut s = on_opus();
        super::apply_opts(&mut s, &item(&json!({ "mode": "auto" })), &|_| None);
        assert_eq!((s.agent.as_str(), s.model.as_str(), s.effort.as_str()), ("claude", "opus", "high"));
        // Default picked on the same harness: the harness's default model and thinking
        let mut s = on_opus();
        super::apply_opts(&mut s, &item(&json!({ "run": { "agent": "claude", "model": "", "effort": "" } })), &|_| None);
        assert_eq!((s.model.as_str(), s.effort.as_str()), ("", ""));
        // a model picked: that one, the thinking as it was unless named
        let mut s = on_opus();
        super::apply_opts(&mut s, &item(&json!({ "run": { "agent": "claude", "model": "sonnet" } })), &|_| None);
        assert_eq!((s.model.as_str(), s.effort.as_str()), ("sonnet", "high"));
        // another harness named alone: its own default model, not Opus; the thinking level carries (v1 handoff)
        let mut s = on_opus();
        super::apply_opts(&mut s, &item(&json!({ "run": { "agent": "codex" } })), &|_| None);
        assert_eq!((s.agent.as_str(), s.model.as_str(), s.effort.as_str()), ("codex", "", "high"));
        assert!(s.resume_id.is_none());
    }
}
