//! The runtime service: every command's behaviour, over the store, the proc service and the host seam.
//! A task's commands run one at a time (a per-task lock), each in one store transaction; events go out
//! after it commits. The list is served from memory: one cached row per task, rebuilt when the task's row
//! is written, never per read (plan §4.1: only open or running sessions are kept whole in memory).
//!
//! size-ok: the runtime service's per-task lock and transaction wrap every command here

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use wisp_kernel::{Clock, WireError};
use wisp_proc::Proc;
use wisp_runtime_api::commands::{Created, FollowUpArgs, FollowedUp, StartArgs};
use wisp_runtime_api::events::{SessionChanged, SessionCreated};
use wisp_runtime_api::model::{Mode, QueueItem, Session, SessionState, Summary, Turn, TurnStatus, replies};
use wisp_runtime_api::{Harness, SessionId};
use wisp_runtime_core::queue::{self, Incoming, Plan, Queue, Run};
use wisp_runtime_core::summary::{RowFacts, open_question, summarize};
use wisp_runtime_core::{cap, land, prompt};

use crate::error::{Result, RuntimeError};

/// Auto's one switch (a setting, default off) and New task's last pick (v1 config.defaults: harness, models, efforts).
pub const AUTO_SETTING: &str = "runtime.auto";
pub const LAUNCH_SETTING: &str = "runtime.launch";
/// How many turns the row looks back over for an open question, when only wisp woke the agent lately.
const WAKES_READ: u32 = 50;
use crate::host::{Emitted, Host};
use crate::repo::{self, Repo};
use crate::run::Live;

pub struct Runtime {
    pub repo: Repo,
    pub host: Arc<dyn Host>,
    pub proc: Proc,
    pub clock: Arc<dyn Clock>,
    pub(crate) list: Mutex<BTreeMap<String, Arc<Summary>>>,
    /// the harnesses whose outage the phone already heard of, and when (ADR-0168: once per outage)
    pub(crate) outage_told: Mutex<HashMap<String, i64>>,
    pub(crate) live: Mutex<HashMap<String, Live>>,
    /// tasks whose turn is saved as running but whose CLI isn't spawned yet (`Starting`): the queue reads them as
    /// running, so a follow-up sent then waits instead of starting a second turn beside it (B37)
    pub(crate) starting: Arc<Mutex<HashMap<String, u32>>>,
    /// tasks a Stop reached while their turn was starting (no `Live` yet): the spawn stops its run at once (Windows CI:
    /// a slow spawn came after the Stop and ran on); cleared when the start ends without a spawn
    pub(crate) stops: Arc<Mutex<std::collections::HashSet<String>>>,
    /// tasks with a waiting direct/interrupting follow-up or Send Now that arrived while the turn was starting or not
    /// yet resumable: once `resumable` becomes true, the run is interrupted immediately.
    pub(crate) pending_interrupt: Arc<Mutex<std::collections::HashSet<String>>>,
    /// ADR-0217: follow-ups handed to the running turn (`Ctl::Join`) that its CLI hasn't taken yet, per task. The drive
    /// takes one out as it writes it; whatever is left when the run lets go goes back to the front of the queue
    /// (`release_run`), so a follow-up is never lost to a turn that ended first.
    pub(crate) joining: Arc<Mutex<HashMap<String, Vec<wisp_runtime_api::model::QueueItem>>>>,
    /// first turns whose harness events add to their context (ADR-0208, `runtime.contextPeek`), while they run
    pub(crate) context_turns: Mutex<std::collections::HashSet<String>>,
    /// a first turn's context pieces waiting for their one write (turn id → its task, the pieces merged): pieces that
    /// come close together (wisp's view, Claude's init, the first usage) cost one row write, not one each (ADR-0215)
    pub(crate) context_pending: Mutex<HashMap<String, crate::context::PendingContext>>,
    /// first turns whose early context write is done or on its way: their later pieces wait for the turn's end
    pub(crate) context_written: Mutex<std::collections::HashSet<String>>,
    /// The tasks whose running turn the queue started (a queued follow-up's own): a later follow-up waits behind it,
    /// never interrupts it (audit I3, `queue::run_for_follow_up`). Cleared when a turn starts otherwise, when the start
    /// fails, and when the task is deleted.
    pub(crate) from_queue: Arc<Mutex<std::collections::HashSet<String>>>,
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// open questions: ask id → its task (rebuilt at start from the tasks that wait on one)
    asks: Arc<Mutex<HashMap<String, String>>>,
    /// each task's asks waiting behind its open one (`ext.ask`, the card), oldest first: a second live approval waits
    /// its turn instead of taking the first one's place (more/ask.rs). In memory only: the agent calls that wait on
    /// them live in this process, and end with it.
    behind: Mutex<HashMap<String, std::collections::VecDeque<serde_json::Value>>>,
    /// questions answered or taken back: ask id → when (review r194 of GS5: a write from an older copy never brings one
    /// back, and a second Allow on one is refused); pruned after `CLOSED_KEEP_MS` (more/ask.rs)
    closed: Arc<Mutex<HashMap<String, i64>>>,
    /// answers not read yet by `pollAnswer`: ask id → (the answer, when); one unread after
    /// `ANSWER_KEEP_MS` (more/ask.rs) goes
    answers: Mutex<HashMap<String, (String, i64)>>,
    /// each task's next activity seq: a turn's drive and wisp's own rows share it
    seqs: Mutex<HashMap<String, u64>>,
    sign_ins: Mutex<HashMap<String, crate::more::SignIn>>,
    /// each task's turns' usage, folded once per turn (`usage_row.rs`)
    pub(crate) usage: crate::usage_row::UsageCache,
    /// each task's .env values its turns read, in memory only (`env_known.rs`, ADR-0050)
    pub(crate) env: crate::env_known::EnvKnown,
    /// the capped tasks' caps, kept as each task's row is written: the edge reads them without waiting, to give a
    /// capped task's agent `agent:capped` (`Runtime::agent_set`)
    pub(crate) caps: Mutex<HashMap<String, Mode>>,
    /// the `runtime.quick` runs under way that a caller named (`runId`), for `runtime.quickCancel` (`more/quick.rs`)
    pub(crate) quick_runs: crate::more::QuickRuns,
    /// each task's runs that are starting (a turn before its spawn, a /btw): a delete cancels them (`claims.rs`)
    pub(crate) claims: crate::claims::Claims,
    /// the new tasks being made under their client's id: a Stop then holds the first turn (`creating.rs`)
    pub(crate) creating: crate::creating::Creating,
    /// the harness probes, run once and kept while their CLI is the same file (`probes.rs`, ADR-0011)
    pub(crate) probes: Arc<crate::probes::Probes>,
    /// which detection round last settled each harness's row on the `harnesses` topic (`more/agents.rs`, ADR-0066)
    pub(crate) harness_rounds: crate::more::Rounds,
    /// the lead's delegates elsewhere being watched, as `<lead> <job key>` (`more/far_watch.rs`): one watch each; the
    /// store's owed records are what it watches, and a restart arms them again
    pub(crate) far_watch: Mutex<std::collections::HashSet<String>>,
    /// every running turn's activity buffer: one commit for all of them per window (`drive.rs`, ADR-0083), made on
    /// the first turn's drive so its timer has the server's tokio runtime
    pub(crate) coal: std::sync::OnceLock<wisp_store::Coalescer>,
    /// each task's harness process kept between its turns (`warm.rs`, ADR-0183)
    pub(crate) warm: crate::warm::Warm,
}

impl std::fmt::Debug for Runtime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime").field("tasks", &self.lock_list().len()).finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Only the argument makes a task talk (ADR-0242): one a caller wrote in the slot itself is dropped.
/// With `works` it keeps its mode, and does short jobs in it (ADR-0277).
fn only_talks(talk: bool, works: bool, s: &mut Session, own: &mut serde_json::Map<String, serde_json::Value>) {
    own.remove("talk");
    own.remove("works");
    if talk {
        own.insert("talk".into(), true.into());
        if works {
            own.insert("works".into(), true.into());
        } else {
            s.mode = wisp_runtime_api::model::Mode::Plan;
        }
    }
}

impl Runtime {
    pub fn new(repo: Repo, host: Arc<dyn Host>, proc: Proc, clock: Arc<dyn Clock>) -> Arc<Self> {
        Arc::new(Self {
            repo,
            host,
            proc,
            list: Mutex::default(),
            outage_told: Mutex::default(),
            live: Mutex::default(),
            starting: Arc::default(),
            stops: Arc::default(),
            pending_interrupt: Arc::default(),
            joining: Arc::default(),
            context_turns: Mutex::default(),
            context_pending: Mutex::default(),
            context_written: Mutex::default(),
            from_queue: Arc::default(),
            locks: Mutex::default(),
            asks: Arc::default(),
            behind: Mutex::default(),
            closed: Arc::default(),
            answers: Mutex::default(),
            seqs: Mutex::default(),
            sign_ins: Mutex::default(),
            usage: crate::usage_row::UsageCache::default(),
            env: crate::env_known::EnvKnown::default(),
            caps: Mutex::default(),
            quick_runs: crate::more::QuickRuns::default(),
            claims: crate::claims::Claims::default(),
            creating: crate::creating::Creating::default(),
            probes: Arc::new(crate::probes::Probes::new(clock.clone())),
            harness_rounds: crate::more::Rounds::default(),
            warm: crate::warm::Warm::default(),
            far_watch: Mutex::default(),
            coal: std::sync::OnceLock::new(),
            clock,
        })
    }

    /// Fills the list cache from the store and marks turns a crash left running as stopped.
    pub async fn start(self: &Arc<Self>) -> Result<()> {
        let rows = self.repo.summaries().await?;
        {
            let mut list = self.lock_list();
            for s in rows {
                list.insert(s.id.0.clone(), Arc::new(s));
            }
        }
        // every capped task's cap, from its list row: its agent speaks as agent:capped before the row is written again
        self.load_caps();
        // a task an older wisp saved failed with its harness's raw sign-in error: it says signed out now (QA desktop r3)
        let failed: Vec<String> = self
            .lock_list()
            .values()
            .filter(|s| s.fields.get("halt").and_then(serde_json::Value::as_str) == Some("failed"))
            .map(|s| s.id.0.clone())
            .collect();
        // off the start's way (perf audit 2026-11-18 #8: it re-read every failed task's last turn before the first
        // response, on every start): the plugin's scope runs it once start is done; a repaired turn reaches clients as
        // any change does
        if !failed.is_empty() {
            let rt = self.clone();
            self.host.spawn(Box::pin(async move {
                for id in failed {
                    if let Err(e) = rt.repair_signed_out(&id).await {
                        tracing::warn!(task = %id, error = %e, "the signed-out repair");
                    }
                }
            }));
        }
        // launch folders a crash left behind (they may hold secrets, ADR-0116): off the start's way
        self.host.spawn(Box::pin(crate::run::sweep_launch_dirs()));
        // questions open when wisp stopped stay answerable: the ask is on the task (v1 `session.ask`)
        let waiting: Vec<String> = self.lock_list().values().filter(|s| s.state == SessionState::Waiting).map(|s| s.id.0.clone()).collect();
        let mut leads: Vec<String> = Vec::new();
        for t in self.repo.running_turns().await? {
            let s = self.repo.session(t.session_id.as_str()).await?;
            // a delegate wisp's restart stopped (a child, a crew job): its lead hears of it
            leads.extend(crate::more::lead_of(&s));
            self.end_unfinished(s, t).await?;
        }
        // a task whose worktree was being made when wisp stopped: nothing makes it now, its prompt waits, held
        let unmade: Vec<String> = self
            .lock_list()
            .values()
            .filter(|s| s.state == SessionState::Running && s.turn_count == 0 && s.queued > 0)
            .map(|s| s.id.0.clone())
            .collect();
        for id in unmade {
            let mut s = self.repo.session(&id).await?;
            if s.queue_held {
                s.state = SessionState::Review;
                self.persist(&mut s, Vec::new()).await?;
            }
        }
        // a lead still in Working on its delegates, or with their report queued: it goes on from where it was
        let working: Vec<String> = self
            .lock_list()
            .values()
            .filter(|s| s.state == SessionState::Running && s.parent_id.is_none())
            .map(|s| s.id.0.clone())
            .collect();
        for id in working {
            self.take_up_rewind(&id).await?;
            if let Ok(s) = self.repo.session(&id).await
                && (!s.ext_of("wisp.runtime")[wisp_runtime_core::owed::WAITS_ON].is_null() || s.queue.iter().any(|q| q.reports))
            {
                leads.push(id);
            }
        }
        leads.sort();
        leads.dedup();
        for id in leads {
            self.spawn_check_lead(&id);
        }
        for id in waiting {
            let mut s = self.repo.session(&id).await?;
            // a guard question (ADR-0115) is answered for the harness call that waited on it, which ended with wisp: it
            // settles, saying so, instead of staying in Needs you for good (audit I IS2)
            if crate::more::open_guard(&s) {
                let _g = self.task_lock(&id).await;
                self.guard_gone(&mut s).await?;
                continue;
            }
            let Some(ask) = crate::more::ask_id(&s) else { continue };
            self.asks().insert(ask, id);
            if s.state != SessionState::Waiting {
                // the turn that asked ended with wisp; the task still waits on the user
                s.state = SessionState::Waiting;
                self.persist(&mut s, Vec::new()).await?;
            }
        }
        Ok(())
    }

    pub(crate) fn lock_list(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Arc<Summary>>> {
        lock(&self.list)
    }

    pub(crate) fn asks(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        lock(&self.asks)
    }

    pub(crate) fn behind(&self) -> std::sync::MutexGuard<'_, HashMap<String, std::collections::VecDeque<serde_json::Value>>> {
        lock(&self.behind)
    }

    pub(crate) fn answers(&self) -> std::sync::MutexGuard<'_, HashMap<String, (String, i64)>> {
        lock(&self.answers)
    }

    pub(crate) fn closed(&self) -> std::sync::MutexGuard<'_, HashMap<String, i64>> {
        lock(&self.closed)
    }

    /// The next activity seq of task `sid` (read from the store the first time).
    pub(crate) async fn alloc_seq(&self, sid: &str) -> Result<u64> {
        if let Some(n) = lock(&self.seqs).get_mut(sid) {
            *n += 1;
            return Ok(*n - 1);
        }
        let first = self.repo.next_seq(sid).await?;
        let mut m = lock(&self.seqs);
        let n = m.entry(sid.to_owned()).or_insert(first);
        *n += 1;
        Ok(*n - 1)
    }

    /// The drive's own allocation: synchronous, from a counter its start seeded.
    pub(crate) fn alloc_seq_now(&self, sid: &str, seed: u64) -> u64 {
        let mut m = lock(&self.seqs);
        let n = m.entry(sid.to_owned()).or_insert(seed);
        *n = (*n).max(seed);
        *n += 1;
        *n - 1
    }

    pub(crate) fn sign_ins(&self) -> std::sync::MutexGuard<'_, HashMap<String, crate::more::SignIn>> {
        lock(&self.sign_ins)
    }

    pub(crate) fn now(&self) -> i64 {
        self.clock.now_ms()
    }

    /// The task's lock: its commands run one at a time.
    pub(crate) async fn task_lock(&self, id: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let m = lock(&self.locks).entry(id.to_owned()).or_default().clone();
        m.lock_owned().await
    }

    pub(crate) fn harness(&self, id: &str) -> Result<Arc<dyn Harness>> {
        self.host.harnesses().into_iter().find(|h| h.info().id == id).ok_or_else(|| RuntimeError::NoHarness(id.to_owned()))
    }

    /// A switch in Settings (on unless switched off), v1's `defaults.<x> !== 'off'`.
    pub(crate) fn on_unless_off(&self, key: &str) -> bool {
        self.host.setting(key).and_then(|v| v.as_bool()).unwrap_or(true)
    }

    /// A switch in Settings that is on unless switched off (`false` or `"off"`), whichever form it was written in.
    pub(crate) fn on_unless_switched_off(&self, key: &str) -> bool {
        match self.host.setting(key) {
            Some(serde_json::Value::Bool(b)) => b,
            Some(serde_json::Value::String(s)) => s != "off",
            _ => true,
        }
    }

    /// Whether a user's task answers as a chat (no end-of-turn report) or as the Ledger's cards (with one): the task's
    /// own view first (`ext["wisp.view"]`: `chat` | `ledger`, More → Ledger mode, ⌃.), else Settings → Chat → Ledger
    /// mode (`settings.transcript`: Chat unless `off`). Never for a crew job or a subagent, whose reader expects reports.
    pub(crate) fn chat_mode(&self, s: &Session) -> bool {
        let user_task = s.parent_id.is_none() && !s.ext.contains_key("wisp.crew");
        user_task
            && match s.ext.get("wisp.view").and_then(serde_json::Value::as_str) {
                Some("ledger") => false,
                Some("chat") => true,
                _ => self.on_unless_switched_off("settings.transcript"),
            }
    }

    /// `runtime.backgroundWait` (minutes, at least 1) in ms: how long a turn waits on the background commands its agent
    /// left running when it answered.
    pub(crate) fn background_wait_ms(&self) -> i64 {
        self.host
            .setting("runtime.backgroundWait")
            .and_then(|v| v.as_i64())
            .filter(|m| *m >= 1)
            .map_or(wisp_runtime_core::activity::BACKGROUND_WAIT_MS, |m| m.saturating_mul(60_000))
    }

    /// ADR-0217: `runtime.followUpJoins` (on unless turned off): a follow-up joins a running turn that can take it.
    pub(crate) fn follow_up_joins(&self) -> bool {
        self.on_unless_off("runtime.followUpJoins")
    }

    /// `runtime.keepRunning` (ADR-0183): a task's harness process stays up for its next turn. On unless switched off (ADR-0243).
    pub(crate) fn keep_running(&self) -> bool {
        self.on_unless_off(crate::warm::KEEP_RUNNING)
    }

    /// ADR-0183: whether the task's process is parked for its next turn: in the warm pool and its run let go, so a
    /// follow-up sent now starts that turn on it. `park` pools the process before it releases the run (a queued
    /// follow-up the release starts must find it), and a follow-up in between still finds the turn running and queues.
    pub fn is_parked(&self, id: &str) -> bool {
        self.warm.pids().iter().any(|(t, _)| t == id) && !lock(&self.live).contains_key(id)
    }

    /// `runtime.keepRunningMax`: how many processes may wait for their task's next turn at once.
    pub(crate) fn keep_running_max(&self) -> usize {
        self.host
            .setting(crate::warm::KEEP_RUNNING_MAX)
            .and_then(|v| v.as_u64())
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n >= 1)
            .unwrap_or_else(|| crate::warm::max_for(wisp_proc::total_memory()))
    }

    /// `runtime.keepRunningFor` in ms: how long a process waits for its task's next turn (None: no limit).
    pub(crate) fn keep_running_ms(&self) -> Option<i64> {
        let minutes = self.host.setting(crate::warm::KEEP_RUNNING_FOR).and_then(|v| v.as_i64()).filter(|m| *m >= 0);
        Some(minutes.unwrap_or(crate::warm::DEFAULT_MINUTES).saturating_mul(60_000)).filter(|ms| *ms > 0)
    }

    /// A setting's text value ('' when unset).
    pub(crate) fn text_setting(&self, key: &str) -> String {
        self.host.setting(key).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
    }

    /// `runtime.leanRuns` (v1 defaults.leanRuns).
    fn lean_setting(&self) -> Option<String> {
        self.host.setting("runtime.leanRuns").and_then(|v| v.as_str().map(str::to_owned))
    }

    /// A task's run is lean (v1 `leanTask`): the task's own choice, else Settings' 'all'.
    pub(crate) fn lean_task(&self, s: &Session) -> bool {
        wisp_runtime_core::prompt::lean::lean_task(s.lean.as_deref(), self.lean_setting().as_deref())
    }

    /// A side run wisp makes for itself is lean unless Settings says off (v1 `leanOn`).
    pub(crate) fn lean_side(&self) -> bool {
        wisp_runtime_core::prompt::lean::lean_on(self.lean_setting().as_deref())
    }

    /// What the task's run is doing, for the queue decider.
    pub(crate) fn run_state(&self, id: &str) -> Run {
        if let Some(l) = lock(&self.live).get(id) {
            return l.state();
        }
        // its turn is saved as running and its CLI on its way: a run, not resumable yet (B37)
        if lock(&self.starting).get(id).is_some_and(|n| *n > 0) { Run::Running { resumable: false } } else { Run::Idle }
    }

    /// `id`'s turn is starting until the returned guard drops (its CLI spawned and in `live`, or the start gave up).
    /// Taken under the task's lock where a start is decided (audit C2), so a follow-up deciding next finds it running
    /// and queues behind it, never starting a second turn on the same index.
    pub(crate) fn mark_starting(&self, id: &str) -> Starting {
        *lock(&self.starting).entry(id.to_owned()).or_insert(0) += 1;
        Starting { counts: self.starting.clone(), stops: self.stops.clone(), id: id.to_owned() }
    }

    /// `mark_starting` for a turn the user started (not the queue): a later follow-up may interrupt it (audit I3).
    pub(crate) fn mark_starting_by_hand(&self, id: &str) -> Starting {
        lock(&self.from_queue).remove(id);
        self.mark_starting(id)
    }

    /// Writes the task (and the turns given), rebuilds its list row, emits `session.changed`.
    pub(crate) async fn persist(self: &Arc<Self>, s: &mut Session, turns: Vec<Turn>) -> Result<Arc<Summary>> {
        self.persist_with(s, turns, |_| Ok(())).await
    }

    /// `persist`, with more rows of runtime's own written in the same transaction (a task's watch page).
    pub(crate) async fn persist_with(
        self: &Arc<Self>,
        s: &mut Session,
        turns: Vec<Turn>,
        extra: impl FnOnce(&mut wisp_store::Writer<'_>) -> wisp_store::Result<()> + Send + 'static,
    ) -> Result<Arc<Summary>> {
        // boxed: every write of a task goes through here, so its callers' futures stay small
        Box::pin(self.write_session(s, turns, extra, |_| Vec::new())).await
    }

    /// `persist`, and the events `also` names (from the row it writes) go out with the write's commit, after
    /// `session.changed` (ADR-0074): a turn's end, so whoever sees the turn ended finds `runtime.turn.ended` queued.
    pub(crate) async fn persist_emitting(
        self: &Arc<Self>,
        s: &mut Session,
        turns: Vec<Turn>,
        also: impl FnOnce(&Summary) -> Vec<Emitted> + Send,
    ) -> Result<Arc<Summary>> {
        Box::pin(self.write_session(s, turns, |_| Ok(()), also)).await
    }

    async fn write_session(
        self: &Arc<Self>,
        s: &mut Session,
        turns: Vec<Turn>,
        extra: impl FnOnce(&mut wisp_store::Writer<'_>) -> wisp_store::Result<()> + Send + 'static,
        also: impl FnOnce(&Summary) -> Vec<Emitted> + Send,
    ) -> Result<Arc<Summary>> {
        if s.state != SessionState::Running
            && let Some(c) = self.coal.get().filter(|c| !c.is_empty())
        {
            c.flush().await;
        }
        self.keep_open_ask(s).await;
        s.rev += 1;
        // what the task read, in memory from here on: its row keeps where its text quotes it (ADR-0050)
        let known = self.env_known(s.id.as_str()).await.ok().map(|v| v.0);
        let hide = crate::env_row::session_hide(s, known.as_deref());
        let mut summary = self.summary_of(s, turns.last()).await?;
        self.usage_into(s, &turns, &mut summary).await?;
        crate::env_row::summary_hide(&mut summary, known.as_deref());
        let summary = Arc::new(summary);
        for t in &turns {
            self.env.note_turn(t.id.as_str(), s.id.as_str()); // its patches on the stream find its task's values
        }
        // the write's events ride on its commit (ADR-0074): queued before its rows can be read
        let mut events = vec![Emitted::Changed(SessionChanged { id: s.id.clone() })];
        events.extend(also(&summary));
        let outbox = self.host.outbox(&events);
        let (mut row, mut sum, ts, k) = (s.clone(), (*summary).clone(), turns, known);
        let (asks, closed) = (self.asks.clone(), self.closed.clone());
        let job = move |w: &mut wisp_store::Writer<'_>| {
            // the open question as the stored row has it, settled in this transaction (review r194 of GS5): an older
            // copy never drops an open card nor brings back one answered or taken back meanwhile
            let stored = w.get("session", row.id.as_str())?.and_then(|r| crate::rows::session_of(r, Vec::new()).ok());
            let stored_ask = stored.as_ref().and_then(|x| x.ext.get("wisp.runtime")).and_then(|r| r.get("ask")).cloned();
            if crate::more::reconcile_ask(&mut row, stored_ask.as_ref(), |a| lock(&asks).contains_key(a), |a| lock(&closed).contains_key(a))
            {
                sum.state = row.state;
                let open = row.ext.get("wisp.runtime").and_then(|r| r.get("ask"));
                if let Some(a) = open {
                    let q = a
                        .get("setup")
                        .and_then(|c| c.get("headline"))
                        .or_else(|| a.get("question"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default();
                    sum.fields.insert("question".into(), serde_json::Value::String(q.to_owned()));
                    if let Some(opts) = a.get("options").filter(|_| a.get("clash").is_none()) {
                        sum.fields.insert("options".into(), opts.clone());
                    } else {
                        sum.fields.remove("options");
                    }
                    if a.get("permission").is_some() {
                        sum.fields.insert("approval".into(), serde_json::Value::Bool(true));
                    } else {
                        sum.fields.remove("approval");
                    }
                } else {
                    sum.fields.remove("question");
                    sum.fields.remove("options");
                    sum.fields.remove("approval");
                }
            }
            // the session first: a new task's turns point at it (a fork's, an adopted share's)
            repo::save_session(w, &row, &sum, Some(&hide)).map_err(|e| wisp_store::StoreError::Internal(e.to_string()))?;
            for t in &ts {
                repo::save_turn(w, t, k.as_deref()).map_err(|e| wisp_store::StoreError::Internal(e.to_string()))?;
            }
            extra(w)?;
            Ok(sum)
        };
        let sent = outbox.is_some();
        let written = match outbox {
            Some(ob) => self.repo.store.write_with(ob, job).await?,
            None => self.repo.store.write(job).await?,
        };
        let summary = Arc::new(written);
        // ADR-0183 §4: a task marked Done or archived lets its parked process go, once that is stored (a turn parking
        // meanwhile reads the task after it parked: one of the two lets it go)
        // a call's agent is Done after every answer: marking it Done (`set_state`: hanging up) lets it go, a save doesn't
        if (s.state == SessionState::Done && !s.talks()) || s.archived {
            self.warm.cool(s.id.as_str());
        }
        self.note_cap(s);
        let before = self.lock_list().insert(s.id.0.clone(), summary.clone());
        if !sent {
            for e in events {
                self.host.emit(e);
            }
        }
        self.lead_follows(before.as_deref(), &summary);
        Ok(summary)
    }

    /// The list row: runtime's fields, then each `runtime.summary@1` contributor's.
    pub(crate) async fn summary_of(&self, s: &Session, written: Option<&Turn>) -> Result<Summary> {
        let mut tail = self.repo.turns(s.id.as_str(), None, Some(2)).await?;
        // check-ins, checks that ended: a question asked before them may still wait
        if tail.len() == 2 && tail.iter().chain(written).all(|t| !replies(t.by.as_deref().unwrap_or_default())) {
            tail = self.repo.turns(s.id.as_str(), None, Some(WAKES_READ)).await?;
        }
        let mut tail: Vec<Turn> = tail.into_iter().filter(|t| written.is_none_or(|w| w.id != t.id)).collect();
        if let Some(w) = written {
            tail.push(w.clone());
            tail.sort_by_key(|t| t.idx);
        }
        let last = tail.last();
        let report = match last {
            Some(t) if t.by.as_deref() == Some("compact") && t.status == TurnStatus::Done => tail.iter().rev().nth(1),
            other => other,
        };
        let followups =
            self.lock_list().get(s.id.as_str()).and_then(|r| r.fields.get("followups").and_then(serde_json::Value::as_u64)).unwrap_or(0);
        let live_step = self.live_label(s.id.as_str());
        // the open question: the row reads "Asks: …" and carries it (v1 `live`, `question`, `options`, `approval`); never
        // given, an asking task's row read its last answer ("No question asked.", audit G GS12)
        let open = s.ext.get("wisp.runtime").and_then(|r| r.get("ask"));
        let question = open.map(|a| {
            let setup = a.get("setup");
            // a setup card says its headline (the question is the headline and every line)
            let q = setup.and_then(|c| c.get("headline")).or_else(|| a.get("question")).and_then(serde_json::Value::as_str);
            q.unwrap_or_default().to_owned()
        });
        let options: Vec<String> = open
            .filter(|a| a.get("clash").is_none())
            .and_then(|a| a.get("options"))
            .and_then(|o| serde_json::from_value(o.clone()).ok())
            .unwrap_or_default();
        let approval = open.is_some_and(|a| a.get("permission").is_some());
        let facts = RowFacts {
            last,
            report,
            turn_count: last.map_or(0, |t| t.idx + 1),
            followups: u32::try_from(followups).unwrap_or(0),
            live_step: live_step.as_deref(),
            still_asks: open_question(&tail),
            ask: question.as_deref().map(|q| (q, options.as_slice(), approval)),
            ..RowFacts::default()
        };
        let mut fields = BTreeMap::new();
        for f in self.host.summary_fields() {
            f.fields(s, last, &mut fields);
        }
        let mut row = summarize(s, &facts, fields);
        // a follow-up of yours just started (not wisp's repair rounds or a compaction)
        if written.is_some_and(|t| t.idx > 0 && t.status == TurnStatus::Running && !matches!(t.by.as_deref(), Some("wisp" | "compact"))) {
            row.fields.insert("followups".into(), (followups + 1).into());
        }
        Ok(row)
    }

    pub(crate) fn live_label(&self, id: &str) -> Option<String> {
        lock(&self.live).get(id).and_then(|l| l.label.clone())
    }

    /// The one switch for Auto (`runtime.auto`, default off: the owner, 2026-11-17, docs/v2-plan.md §3): off, nothing
    /// asks the router for a pick; every client reads the same setting to hide Auto.
    pub(crate) fn auto_on(&self) -> bool {
        self.host.setting(AUTO_SETTING).is_some_and(|v| v == serde_json::Value::Bool(true))
    }

    /// The harness New task last picked (`runtime.launch`'s `agent`, v1 config.defaults.agent), while it's installed.
    fn last_pick(&self) -> Option<Arc<dyn Harness>> {
        let id = self.host.setting(LAUNCH_SETTING)?.get("agent")?.as_str()?.to_owned();
        self.host.harnesses().into_iter().find(|h| h.info().id == id)
    }

    /// The harness a task that names none runs on: New task's last pick, else the first here that isn't signed out, as
    /// the last look found them; else the first.
    pub(crate) async fn default_agent(&self) -> String {
        if let Some(h) = self.last_pick() {
            return h.info().id.clone();
        }
        let ids: Vec<String> = self.host.harnesses().iter().map(|h| h.info().id.clone()).collect();
        let seen = self.harness_rows().await;
        let out = |id: &String| seen.get(id).and_then(Option::as_ref).is_some_and(|a| a.signed_in == Some(false));
        let ready = |id: &String| seen.get(id).and_then(Option::as_ref).is_some_and(|a| a.available && a.signed_in != Some(false));
        let first = ids.first().filter(|id| !out(id)).or_else(|| ids.iter().find(|id| ready(id))).or_else(|| ids.first());
        first.cloned().unwrap_or_default()
    }

    /// Auto's pick for a new task, or `None` (no router on, or nothing allowed can run now: the first
    /// harness then, as before).
    fn auto_pick(&self, a: &StartArgs) -> Option<wisp_router_api::Pick> {
        let (router, call) = self.host.router()?;
        let choose = wisp_router_api::ChooseArgs {
            prompt: a.prompt.clone(),
            attachments: u32::try_from(a.attachments.len()).unwrap_or(u32::MAX),
            need_delegate: a.team.is_some(),
            ..wisp_router_api::ChooseArgs::default()
        };
        match router.pick(&call, wisp_router_api::service::PickRequest { choose, level_up: None }) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(error = %e.message, "Auto couldn't pick: the first harness runs it");
                None
            }
        }
    }

    /// What the launch teaches Auto (v1 index.js:315): its route, your own pick of a top-level task (your
    /// taste), and a pick that overrode Auto's preview. Subagents, crew and channel jobs teach nothing.
    fn auto_learn(&self, s: &Session, a: &StartArgs, pick: Option<&wisp_router_api::Pick>) {
        use wisp_router_api::service::Outcome;
        let Some((router, call)) = self.host.router() else { return };
        let id = s.id.0.clone();
        let mut out = Vec::new();
        if let Some(p) = pick {
            out.push(Outcome::Launched { id, route: wisp_router_api::StoredRoute::from_route(&p.route) });
        } else if a.parent_id.is_none() && a.by.is_none() {
            let attachments = u32::try_from(a.attachments.len()).unwrap_or(u32::MAX);
            out.push(Outcome::Manual {
                id,
                agent: s.agent.clone(),
                model: s.model.clone(),
                effort: s.effort.clone(),
                prompt: a.prompt.clone(),
                attachments,
            });
            if let Some(o) = &a.auto_override {
                out.push(Outcome::Override {
                    kind: o.kind.clone(),
                    auto: o.key.clone(),
                    chose: wisp_router_api::arm_key(&s.agent, &s.model, &s.effort),
                    prompt: a.prompt.clone(),
                });
            }
        }
        for o in out {
            if let Err(e) = router.report(&call, o) {
                tracing::warn!(error = %e.message, "Auto didn't hear of a launch");
            }
        }
    }

    /// The id a new task goes under: the one the client already shows its row and page by (ADR-0017), checked, or a
    /// new one. A client's id is wisp's own shape (32 lowercase hex) and names no task yet: a peer prefix (`local:…`),
    /// a dashed UUID or a path is refused, and so is taking over a task that exists.
    pub(crate) async fn new_task_id(&self, asked: Option<SessionId>) -> Result<SessionId> {
        let Some(id) = asked else { return Ok(SessionId::new()) };
        if self.claimed(&id).await? {
            return Err(RuntimeError::Conflict(format!("a task {id} exists already")));
        }
        Ok(id)
    }

    /// Whether a client's id for a new task names one that exists: a resend of the create that made it (the client
    /// sends a pending create again after a restart, when the server's idempotency cache is gone). An id not in wisp's
    /// shape is refused. Checked before anything is made, so a refused id leaves nothing behind.
    pub(crate) async fn claimed(&self, id: &SessionId) -> Result<bool> {
        if !is_task_id(id.as_str()) {
            return Err(RuntimeError::Invalid(format!("a new task's id is 32 lowercase hex characters, not {:?}", id.as_str())));
        }
        Ok(self.lock_list().contains_key(id.as_str()) || self.repo.session(id.as_str()).await.is_ok())
    }

    /// A new task's model and level: Auto's pick, else what the caller names, else what New task keeps for that harness
    /// (`runtime.launch`'s `models` / `efforts`: the CLI, MCP, crew and channels get the user's Opus · max as New task
    /// does, audit H HS5), else the harness's first model and no level.
    pub(crate) fn model_and_effort(&self, pick: Option<&wisp_router_api::Pick>, a: &StartArgs, agent: &str) -> (String, String) {
        let saved = |k: &str| -> Option<String> {
            pick.is_none()
                .then(|| self.host.setting(LAUNCH_SETTING))
                .flatten()
                .and_then(|v| v.get(k)?.get(agent)?.as_str().map(str::to_owned))
                .filter(|x| !x.is_empty())
        };
        let (named, saved_model) = (a.model.clone().filter(|m| !m.is_empty()), saved("models"));
        let model = pick
            .map(|p| p.model.clone())
            .filter(|m| !m.is_empty())
            .or_else(|| named.clone())
            .or_else(|| saved_model.clone())
            .or_else(|| self.harness(agent).ok().and_then(|h| h.info().models.first().map(|m| m.id.clone())))
            .unwrap_or_default();
        // the saved level goes with its model: not with another one the caller named, and only a level that model has
        let level_ok = |e: &String| {
            named.as_ref().is_none_or(|m| Some(m) == saved_model.as_ref())
                && self.harness(agent).ok().is_none_or(|h| {
                    let lv = crate::handoff::levels_of(h.as_ref(), &model);
                    lv.is_empty() || lv.contains(e)
                })
        };
        let effort = pick
            .map(|p| p.effort.clone())
            .filter(|e| !e.is_empty())
            .or_else(|| a.effort.clone().filter(|e| !e.is_empty()))
            .or_else(|| saved("efforts").filter(level_ok))
            .unwrap_or_default();
        (model, effort)
    }

    /// `runtime.create`: a new task, and its first turn starts.
    pub async fn create(self: &Arc<Self>, a: StartArgs) -> Result<Created> {
        self.make(a, false).await
    }

    /// A new task whose first turn waits for its worktree (`worktree_ready` starts it). It's in Working meanwhile: it
    /// read as finished for the seconds that took, and phones said so.
    pub(crate) async fn create_for_worktree(self: &Arc<Self>, a: StartArgs) -> Result<Created> {
        self.make(StartArgs { hold: true, ..a }, true).await
    }

    async fn make(self: &Arc<Self>, a: StartArgs, for_worktree: bool) -> Result<Created> {
        if a.prompt.trim().is_empty() {
            return Err(RuntimeError::Invalid("a task needs a prompt".into()));
        }
        // Auto (v1 router.js): nothing named, or `auto`: the router picks harness, model and level, while Auto is on
        let pick = if self.auto_on() && a.agent.as_deref().is_none_or(|x| x.is_empty() || x == "auto") { self.auto_pick(&a) } else { None };
        let named = pick.as_ref().map(|p| p.agent.clone()).or_else(|| a.agent.clone().filter(|x| !x.is_empty() && x != "auto"));
        // nothing named (or `auto`), Auto off: the default (v1 config.defaults.agent)
        let agent = match named {
            Some(id) => id,
            None => self.default_agent().await,
        };
        let (model, effort) = self.model_and_effort(pick.as_ref(), &a, &agent);
        // under its client's id: a Stop before its row is in finds it (the create handler took it first; a trial's run now)
        let _made = a.id.as_ref().and_then(|id| self.creating.begin(id.as_str()));
        let id = self.new_task_id(a.id.clone()).await?;
        let now = self.now();
        let mut s = Session {
            id,
            title: a
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| land::auto_title(&prompt::mentions::plain_mentions(&a.prompt))),
            agent,
            model,
            effort,
            account: a.account.clone(),
            mode: a.mode.unwrap_or(Mode::Auto),
            cwd: a.cwd.clone().unwrap_or_default(),
            dirs: a.dirs.clone(),
            fallbacks: a.fallbacks.clone(),
            state: SessionState::Running,
            parent_id: a.parent_id.clone(),
            created_at: now,
            updated_at: now,
            ext: a.ext.clone(),
            ..Session::default()
        };
        // the caller's own fields in runtime's slot (a lead's team, a cap) stay
        let mut own = match s.ext.remove("wisp.runtime") {
            Some(serde_json::Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        // a cap (a channel's, a capped lead's): the tighter of the one asked and one the caller's slot carries
        let cap = cap::tighter(a.cap, cap::of(Some(&serde_json::Value::Object(own.clone()))));
        if let Some(c) = cap {
            if a.mode.is_some_and(|m| m.rank() > c.rank()) {
                let m = a.mode.unwrap_or_default();
                return Err(RuntimeError::Wire(WireError::forbidden(wisp_runtime_core::agent_task::over_cap(m, c))));
            }
            s.mode = cap::at_cap(s.mode, Some(c));
            match cap::stored(c) {
                Some(v) => own.insert("capped".into(), v),
                None => own.remove("capped"),
            };
        }
        own.entry("titleAuto").or_insert_with(|| a.title.is_none().into());
        self.own_team(&a, &mut own)?;
        // a channel's task stays one after its cap is lifted: its Plan only reads (v1 #794 `origin`, `plan::outside`)
        if let Some(by) = a.by.as_deref().filter(|b| b.starts_with(wisp_runtime_core::plan::CHANNEL)) {
            own.insert("startedBy".into(), by.into());
        }
        // Try it two ways' variant (ADR-0056): kept for every turn, refused when it can't run
        if let Some(v) = self.variant_slot(&a, &s.agent)? {
            own.insert("variant".into(), v);
        }
        only_talks(a.talk, a.works, &mut s, &mut own);
        if a.terminal {
            own.insert("terminal".into(), serde_json::json!({ "prompt": a.prompt, "opened": false }));
        }
        s.ext.insert("wisp.runtime".into(), serde_json::Value::Object(own));
        if let Some(p) = &pick {
            s.ext.insert(wisp_router_api::PLUGIN_ID.into(), serde_json::json!({ "route": p.route }));
        }
        // its first turn is starting from the moment the task can be seen (as `kick`'s and a follow-up's are): its folder
        // and `before:run` take a while, and a Stop then reached nothing while a follow-up started a second turn 0
        // beside it. Held until the start returns (the run is in `live` by then, or the start gave up).
        let _starting = (!a.terminal && !a.hold).then(|| self.mark_starting_by_hand(s.id.as_str()));
        let summary = self.persist(&mut s, Vec::new()).await?;
        self.host.emit(Emitted::Created(SessionCreated { session: (*summary).clone() }));
        self.auto_learn(&s, &a, pick.as_ref());
        self.name_new(&s, &a);
        let item = QueueItem {
            id: wisp_kernel::ids::uuid7(),
            text: a.prompt,
            attachments: a.attachments,
            at: now,
            by: a.by,
            surface: a.surface,
            opts: a.confirm_limit.then(|| serde_json::json!({ "confirmLimit": true })),
            ..QueueItem::default()
        };
        if a.terminal {
            // no headless run: the CLI in its terminal is the task's run (`terminal_argv`)
            self.persist(&mut s, Vec::new()).await?;
            return Ok(Created { id: s.id, turn_id: None });
        }
        if a.hold {
            s.queue.push(item);
            s.queue_held = true;
            if !for_worktree {
                s.state = SessionState::Review;
            }
            self.persist(&mut s, Vec::new()).await?;
            return Ok(Created { id: s.id, turn_id: None });
        }
        self.start_first(s, item).await
    }

    /// A new task's first turn starts, unless a Stop reached it while it was made (checked after its save: a later Stop
    /// read it saved, and stops its start as any): its first prompt then waits, held.
    async fn start_first(self: &Arc<Self>, s: Session, item: QueueItem) -> Result<Created> {
        if self.creating.stopped(s.id.as_str()) {
            return self.hold_first(s.id, item).await;
        }
        // starting (marked before its save): a follow-up that waited for it queues or steers
        self.creating.saved(s.id.as_str());
        // boxed: the start's future is large, and every create's caller awaits this one (clippy large_futures)
        let turn_id = Box::pin(self.start_turn(s.clone(), item)).await?;
        Ok(Created { id: s.id, turn_id: Some(turn_id) })
    }

    /// A new task a Stop reached while it was made: its first prompt waits at the front of its queue, held.
    async fn hold_first(self: &Arc<Self>, id: SessionId, item: QueueItem) -> Result<Created> {
        let _guard = self.task_lock(id.as_str()).await;
        let mut s = self.repo.session(id.as_str()).await?;
        s.queue.insert(0, item);
        s.queue_held = true;
        s.state = SessionState::Review;
        self.persist(&mut s, Vec::new()).await?;
        self.creating.saved(id.as_str());
        Ok(Created { id, turn_id: None })
    }

    /// A task created held for its worktree: it moves into `wt` (`ext["wisp.worktrees"]`, its cwd), and its
    /// first turn starts, or is held with the setup's error when the project's setup failed there
    /// (v1's held-turn card: Start now runs it anyway, Skip stops it).
    pub async fn worktree_ready(
        self: &Arc<Self>,
        id: &str,
        wt: Option<serde_json::Value>,
        setup_failed: Option<String>,
    ) -> Result<Option<wisp_runtime_api::TurnId>> {
        let guard = self.task_lock(id).await;
        let mut s = self.repo.session(id).await?;
        if let Some(w) = wt {
            if let Some(cwd) = w.get("cwd").and_then(serde_json::Value::as_str).filter(|c| !c.is_empty()) {
                cwd.clone_into(&mut s.cwd);
            }
            s.ext.insert("wisp.worktrees".into(), w);
        }
        // kept in runtime's slot, made when the task has none yet (a plain task has none: the failure was lost)
        if let Some(why) = setup_failed {
            let own = s.ext.entry("wisp.runtime".to_owned()).or_insert_with(|| serde_json::json!({}));
            if !own.is_object() {
                *own = serde_json::json!({});
            }
            if let Some(o) = own.as_object_mut() {
                o.insert("setupFailed".into(), serde_json::json!(why));
            }
        }
        // a Stop while its worktree was made: the first turn stays held (the Stop held the queue; this lifted it)
        s.queue_held = self.creating.stopped(id) && !s.queue.is_empty();
        if s.queue.is_empty() || s.queue_held {
            if s.state == SessionState::Running {
                s.state = SessionState::Review;
            }
            self.persist(&mut s, Vec::new()).await?;
            return Ok(None);
        }
        let item = s.queue.remove(0);
        self.persist(&mut s, Vec::new()).await?;
        let _starting = self.mark_starting(id);
        drop(guard);
        Ok(Some(self.start_turn(s, item).await?))
    }

    /// `runtime.followUp` (v1 `reply`): starts a turn, queues, interrupts, answers an open question, or
    /// holds, as the queue decider says.
    pub async fn follow_up(self: &Arc<Self>, a: FollowUpArgs) -> Result<FollowedUp> {
        self.follow_up_with_next(a, None).await
    }

    /// `follow_up` with one-off run extras (`next`: approveBlocked's `grants` or `once`) on its own queue item, put in
    /// under the same lock as the item: `start_turn` reads them from the item it starts, so a prompt queued before it
    /// never runs with them (audit doc19a: a task-level `next` went to whichever item started first).
    #[allow(clippy::too_many_lines)] // one pass: lock, decide, then act on the plan
    pub(crate) async fn follow_up_with_next(self: &Arc<Self>, a: FollowUpArgs, next: Option<serde_json::Value>) -> Result<FollowedUp> {
        // sent to a task still being made: it goes once the task is saved, not "no task" (`creating.rs`)
        self.creating.until_saved(a.id.as_str()).await;
        let guard = self.task_lock(a.id.as_str()).await;
        let mut s = self.repo.session(a.id.as_str()).await?;
        if a.text.trim().is_empty() && a.attachments.is_empty() {
            return Err(RuntimeError::Invalid("a follow-up needs text".into()));
        }
        // the reply box's Delegate: the lead's team from this follow-up on, checked before anything is queued
        if let Some(team) = &a.team {
            self.give_team(&mut s, team)?;
        }
        // a new conversation starts from an idle task (a CLI only lingering is let go): not behind a running turn, follow-ups waiting or a question
        // (a follow-up then would answer it with the brief)
        if a.fresh
            && (matches!(self.run_state(a.id.as_str()), Run::Running { .. }) || !s.queue.is_empty() || crate::more::ask_id(&s).is_some())
        {
            return Err(RuntimeError::Conflict(
                "It’s still running, has follow-ups waiting or waits on your answer: start a fresh thread once it’s idle.".into(),
            ));
        }
        // the client's id for the turn, when it's in wisp's shape and no turn or queued item has it (B35)
        let mine = match a.turn_id.as_ref().filter(|t| is_task_id(t.as_str())) {
            Some(t) if self.repo.turn(t.as_str()).await.is_err() && !s.queue.iter().any(|q| q.id == t.as_str()) => Some(t.0.clone()),
            _ => None,
        };
        let opts =
            serde_json::to_value(serde_json::json!({ "mode": a.mode, "run": a.run, "confirmLimit": a.confirm_limit.then_some(true), "fresh": a.fresh.then_some(true), "handoff": a.handoff, "next": next }))
                .ok()
                .filter(|v| v.as_object().is_some_and(|o| o.values().any(|x| !x.is_null())));
        let has_extras = opts.is_some() || a.by.is_some();
        let item = QueueItem {
            id: mine.unwrap_or_else(wisp_kernel::ids::uuid7),
            text: a.text,
            attachments: a.attachments,
            at: self.now(),
            by: a.by,
            surface: a.surface,
            opts,
            ..QueueItem::default()
        };
        // a guard question (ADR-0115) is answered by the user's own hands only: never by a follow-up, from anyone (review:
        // `later.add` fired one that answered "Allow")
        crate::more::no_follow_up_on_guard(&s)?;
        // a setup card waits on the user's own answer (ADR-0113): a follow-up queues behind it, the card stays; but a
        // card's answer (Allow, Deny, yes, no) is never queued as a prompt, from any client (audit G4: "Allow" ran as the
        // agent's next turn)
        if crate::more::open_setup(&s).is_some() {
            if !item.text.trim().is_empty() && wisp_runtime_core::setup::allowed(&item.text).1.is_none() {
                return Err(RuntimeError::Conflict(format!(
                    "This task waits on its setup card: answer the card (wisp reply {} Allow, or Deny), not with a follow-up.",
                    a.id.as_str()
                )));
            }
            let id = item.id.clone();
            s.queue.push(item);
            self.persist(&mut s, Vec::new()).await?;
            return Ok(FollowedUp { turn_id: None, queued: Some(id), interrupts: false, joins: false });
        }
        let last_held = self.repo.turns(a.id.as_str(), None, Some(1)).await?.last().is_some_and(|t| t.status == TurnStatus::Held);
        let item_id = item.id.clone();
        // v1 launch.js: a follow-up sent without saying queues when Settings → follow-ups say queue
        let want_queue = a.queue.unwrap_or_else(|| self.text_setting("runtime.followUp") == "queue");
        // An explicit direct follow-up (`queue: Some(false)`) interrupts even a turn started from the queue;
        // an implicit one (`queue: None`, e.g. rapid-fire `wisp reply`) still respects `from_queue` (audit I3).
        let from_queue = a.queue.is_none() && lock(&self.from_queue).contains(a.id.as_str());
        let raw_run = self.run_state(a.id.as_str());
        let run = queue::run_for_follow_up(raw_run, from_queue);
        // ADR-0217: a plain prompt of yours (no mode, harness, attachments or slash command) may join a turn you started
        let join = !has_extras
            && !from_queue
            && item.attachments.is_empty()
            && !item.text.trim_start().starts_with('/')
            && self.follow_up_joins()
            && self.joinable_now(a.id.as_str());
        let mut held = s.queue_held;
        let mut items = std::mem::take(&mut s.queue);
        let d = queue::follow_up(
            &mut Queue { items: &mut items, held: &mut held },
            run,
            crate::more::ask_id(&s).is_some(),
            last_held,
            Incoming { item, queue: want_queue, has_extras, hold: false, join },
        );
        s.queue = items;
        s.queue_held = held;
        if d.cancel_after {
            for step in self.host.after_steps() {
                step.cancel(&s, false, None);
            }
        }
        if d.release_held {
            self.release_held(&mut s, false, false).await?;
        }
        if d.release_linger {
            self.release_linger(a.id.as_str());
        }
        let out = match d.plan {
            Plan::Start(item) => {
                // decided under the task's lock, and marked starting before it is let go (audit C2): the next
                // follow-up queues behind this turn, and the queue as decided is the one stored
                self.persist(&mut s, Vec::new()).await?;
                // a turn started now is yours to steer: a later follow-up may interrupt it (v1's interrupt setting)
                let _starting = self.mark_starting_by_hand(a.id.as_str());
                drop(guard);
                // boxed: a follow-up's future stays small for its callers
                return Ok(FollowedUp {
                    turn_id: Some(Box::pin(self.start_turn(s, item)).await?),
                    queued: None,
                    interrupts: false,
                    joins: false,
                });
            }
            Plan::Queued { .. } => {
                // Direct follow-up arrived while the turn was starting or hadn't reported its harness session id yet:
                // arm a deferred interrupt so it fires as soon as `resumable` becomes true.
                if !want_queue && !last_held && !from_queue && matches!(raw_run, Run::Running { resumable: false }) {
                    lock(&self.pending_interrupt).insert(a.id.0.clone());
                }
                FollowedUp { turn_id: None, queued: Some(item_id), interrupts: false, joins: false }
            }
            Plan::Interrupt => {
                self.interrupt(a.id.as_str());
                FollowedUp { turn_id: None, queued: Some(item_id), interrupts: true, joins: false }
            }
            Plan::Join(item) => {
                // in `joining` before the drive can read it, under the task's lock as `release_run` reads it: whatever
                // the drive doesn't take goes back to the queue when the run lets go
                lock(&self.joining).entry(a.id.0.clone()).or_default().push(item.clone());
                if self.send(a.id.as_str(), crate::run::Ctl::Join(Box::new(item))) {
                    FollowedUp { turn_id: None, queued: None, interrupts: false, joins: true }
                } else {
                    // no run to take it after all: it goes first in the queue
                    let back = lock(&self.joining).get_mut(a.id.as_str()).and_then(Vec::pop);
                    if let Some(item) = back {
                        s.queue.insert(0, QueueItem { now: true, ..item });
                    }
                    FollowedUp { turn_id: None, queued: Some(item_id), interrupts: false, joins: false }
                }
            }
            Plan::Answer(item) => {
                self.persist(&mut s, Vec::new()).await?;
                self.answer_locked(&a.id, &item.text).await?;
                return Ok(FollowedUp { turn_id: None, queued: None, interrupts: false, joins: false });
            }
            Plan::Hold(_) => FollowedUp { turn_id: None, queued: None, interrupts: false, joins: false },
        };
        self.persist(&mut s, Vec::new()).await?;
        drop(guard);
        Box::pin(self.kick(s)).await?;
        Ok(out)
    }

    /// New task's own team (Delegate, a list of rows; a formula's team by name is specs.rs's): the lead's subagents.
    /// Crew members the prompt tags (`fix it with @Bo`) join it too (v1 sessions.js `asDelegates`), but not on a crew job
    /// (wisp.crew builds its team itself, and a delegated job gets no members) nor on a subagent.
    fn own_team(&self, a: &StartArgs, own: &mut serde_json::Map<String, serde_json::Value>) -> Result<()> {
        let picked = match &a.team {
            Some(serde_json::Value::Array(list)) => Some(list.as_slice()),
            _ => None,
        };
        let crew_job = a.crew.is_some() || a.ext.contains_key("wisp.crew") || a.parent_id.is_some();
        let tagged: Vec<(String, String)> =
            if crew_job { Vec::new() } else { prompt::mentions::crew_in(&a.prompt).into_iter().map(|m| (m.id, m.title)).collect() };
        if picked.is_none() && tagged.is_empty() {
            return Ok(());
        }
        let list = wisp_runtime_core::team::with_tagged(picked.unwrap_or_default(), &tagged);
        own.insert("subagents".into(), serde_json::Value::Array(self.roster(&list)?));
        Ok(())
    }

    /// A team's rows made the roster `wisp_delegate` reads (v1 normalizeTeam): an unknown harness refuses it.
    pub(crate) fn roster(&self, list: &[serde_json::Value]) -> Result<Vec<serde_json::Value>> {
        wisp_runtime_core::team::normalize_team(list, |agent| self.harness(agent).is_ok()).map_err(|e| {
            // the harnesses there are, as `--agent frob` says them (audit H HS11)
            match e.strip_prefix("unknown subagent harness: ") {
                Some(agent) => {
                    let ids: Vec<String> = self.host.harnesses().iter().map(|h| h.info().id.clone()).collect();
                    RuntimeError::Invalid(format!("no harness {agent}: name one of {}", ids.join(", ")))
                }
                None => RuntimeError::Invalid(e),
            }
        })
    }

    /// A follow-up's team (v1 sessions.js followUpTeam): the task's subagents from now on, `[]` none; a subagent can't
    /// have subagents of its own. Stored with the follow-up's own write.
    fn give_team(&self, s: &mut Session, team: &serde_json::Value) -> Result<()> {
        let list = team.as_array().ok_or_else(|| RuntimeError::Invalid("a team is a list of subagents".into()))?;
        if s.lead().is_some() && !list.is_empty() {
            return Err(RuntimeError::Invalid("A subagent can’t have subagents of its own.".into()));
        }
        let roster = self.roster(list)?;
        let mut own = match s.ext.remove("wisp.runtime") {
            Some(serde_json::Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        own.insert("subagents".into(), serde_json::Value::Array(roster));
        s.ext.insert("wisp.runtime".into(), serde_json::Value::Object(own));
        Ok(())
    }

    /// Nothing runs and the queue isn't held: its first item goes (a released held turn, a release). Decided under the
    /// task's lock on the task as stored (audit C2): `s` was read before the lock, so a follow-up queued since is kept,
    /// and a start already under way (`starting`) is waited for in the queue. A held turn `s` released in memory (Start
    /// now: `opts.turn`, never written to the queue) goes first.
    pub(crate) async fn kick(self: &Arc<Self>, s: Session) -> Result<Option<wisp_runtime_api::TurnId>> {
        let id = s.id.0.clone();
        let guard = self.task_lock(&id).await;
        let mut now = self.repo.session(&id).await?;
        let mut released = None;
        if let Some(front) =
            s.queue.first().filter(|q| q.opts.as_ref().is_some_and(|o| o.get("turn").is_some()) && !now.queue.iter().any(|x| x.id == q.id))
        {
            now.queue.insert(0, front.clone());
            released = Some(front.id.clone());
        }
        // nothing starts past an open setup card: the queue goes on once the user has answered it (ADR-0113)
        if self.run_state(&id) != Run::Idle || crate::more::open_setup(&now).is_some() {
            return Ok(None);
        }
        let mut held = now.queue_held;
        // a held turn released by hand goes even past a Stop's hold (Start now was a silent no-op then); what's queued
        // behind it stays held
        let Some(next) = queue::next_after_release_of(&mut Queue { items: &mut now.queue, held: &mut held }, released.as_deref()) else {
            return Ok(None);
        };
        self.persist(&mut now, Vec::new()).await?;
        let _starting = self.mark_starting(&id);
        drop(guard);
        Ok(Some(self.start_turn(now, next).await?))
    }

    /// `runtime.stop`: a Stop never discards queued follow-ups, it holds them.
    /// One on a task still being made (its row not in yet) holds its first turn instead (`creating.rs`).
    pub async fn stop(self: &Arc<Self>, id: &str, clear_queue: bool) -> Result<()> {
        let being_made = self.creating.stop(id);
        let guard = self.task_lock(id).await;
        let mut s = match self.repo.session(id).await {
            Err(RuntimeError::NoTask(_)) if being_made => return Ok(()),
            r => r?,
        };
        let mut held = s.queue_held;
        let run = self.run_state(id);
        let plan = queue::stop(&mut Queue { items: &mut s.queue, held: &mut held }, run);
        s.queue_held = held;
        if clear_queue {
            s.queue.clear();
            s.queue_held = false;
        }
        for step in self.host.after_steps() {
            step.cancel(&s, true, None);
        }
        self.cancel_asks(&mut s);
        if plan.stop_run {
            self.stop_run(id);
        }
        // a run still going lands itself once stopped; a lingering one (its turn landed, its CLI not let go yet) lands
        // nothing again, so a lead it left waiting on a delegate would stay Running for good: land it here
        if !matches!(run, Run::Running { .. }) && s.state == SessionState::Running {
            s.state = SessionState::Review;
        }
        // a lead is owed nothing once stopped, and its delegates stop with it (v1)
        let (marked, kids) = self.stop_owed(&mut s).await?;
        self.persist(&mut s, marked.into_iter().collect()).await?;
        drop(guard);
        let (far, here): (Vec<String>, Vec<String>) = kids.into_iter().partition(|k| k.contains('|'));
        for kid in here {
            self.stop_run(&kid);
        }
        self.stop_far(&far);
        Ok(())
    }

    /// The held turn goes now: it is dropped from the log and its prompt runs (or queues, if a run is on).
    /// Whether task `id` is `root` or under it (a delegation's parent chain, at most 16 up).
    pub(crate) async fn under(&self, id: &str, root: &str) -> bool {
        let mut at = id.to_owned();
        for _ in 0..16 {
            if at == root {
                return true;
            }
            match self.repo.session(&at).await.ok().and_then(|s| s.parent_id) {
                Some(p) => at = p.0,
                None => return false,
            }
        }
        false
    }

    /// The task's held turn goes back to the front of its queue, to start next. It starts as that same turn (its id and
    /// place: `opts.turn`), so the page updates the held card in place rather than dropping it and drawing a new one.
    /// `yes`: you pressed Start now: a yes to what held it (Ask near the limit's `confirmLimit`, as Send anyway).
    /// `without`: Run without them: the run goes without the repo's own programs (`untrusted`), trusting nothing.
    pub(crate) async fn release_held(self: &Arc<Self>, s: &mut Session, yes: bool, without: bool) -> Result<()> {
        let Some(t) = self.repo.turns(s.id.as_str(), None, Some(1)).await?.pop().filter(|t| t.status == TurnStatus::Held) else {
            return Ok(());
        };
        let mut opts = serde_json::json!({ "turn": { "id": t.id.as_str(), "idx": t.idx } });
        if without {
            opts["untrusted"] = serde_json::Value::Bool(true);
        } else if yes {
            opts["confirmLimit"] = serde_json::Value::Bool(true);
        }
        // what the yes was to: the hold it released (a hook trusts only a yes to its own hold)
        if yes
            && !without
            && let Some(h) = &t.held
        {
            opts["released"] = serde_json::to_value(h).unwrap_or_default();
        }
        let item = QueueItem {
            id: wisp_kernel::ids::uuid7(),
            text: t.prompt.clone(),
            attachments: t.attachments.clone(),
            at: self.now(),
            by: t.by.clone(),
            opts: Some(opts),
            ..QueueItem::default()
        };
        s.queue.insert(0, item);
        Ok(())
    }
}

/// wisp's own task id shape (`Uuid::simple`): what a client may name a new task by.
pub(crate) fn is_task_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A turn starting (`Runtime::mark_starting`); dropped once its CLI is in `live` or the start ended.
pub(crate) struct Starting {
    counts: Arc<Mutex<HashMap<String, u32>>>,
    stops: Arc<Mutex<std::collections::HashSet<String>>>,
    id: String,
}

impl Drop for Starting {
    fn drop(&mut self) {
        let mut m = lock(&self.counts);
        if let Some(n) = m.get_mut(&self.id) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                m.remove(&self.id);
            }
        }
        // no start under way any more (held, refused, or spawned and its stop taken): a Stop asked for it is spent
        let gone = !m.contains_key(&self.id);
        drop(m);
        if gone {
            lock(&self.stops).remove(&self.id);
        }
    }
}
