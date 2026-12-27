//! What the runtime needs from the kernel, as one seam: events to publish after commit, the `before:run`
//! interceptors, and the contributions to its points. The plugin wires it to `Ctx` (`plugin.rs`); tests
//! give a recording fake. So the runtime's logic runs, and is tested, without a kernel dispatcher.

use std::sync::{Arc, Mutex, PoisonError};

use wisp_kernel::{BoxFuture, WireError};
use wisp_runtime_api::Harness;
use wisp_runtime_api::events::{
    SessionChanged, SessionCreated, SessionDeleted, SessionRewound, TurnActivity, TurnEnded, TurnFinished, TurnHeld, TurnLimits,
    TurnStarted,
};
use wisp_runtime_api::hooks::BeforeRunCtx;
use wisp_runtime_api::points::{AfterTurn, BlockType, PromptPart, Redact, RunPart, SummaryField, TurnOutcome};

/// An event, published by the kernel after the write that caused it committed.
#[derive(Debug, Clone, PartialEq)]
pub enum Emitted {
    Created(SessionCreated),
    Changed(SessionChanged),
    Deleted(SessionDeleted),
    Rewound(SessionRewound),
    Started(TurnStarted),
    Activity(TurnActivity),
    Finished(TurnFinished),
    Ended(TurnEnded),
    Held(TurnHeld),
    Limits(TurnLimits),
    /// a `task.*` fact (ADR-0043): its type and what it says
    Task(&'static str, wisp_runtime_api::events::TaskFact),
}

impl Emitted {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Created(_) => "session.created",
            Self::Changed(_) => "session.changed",
            Self::Deleted(_) => "session.deleted",
            Self::Rewound(_) => "session.rewound",
            Self::Started(_) => "turn.started",
            Self::Activity(_) => "turn.activity",
            Self::Finished(_) => "turn.finished",
            Self::Ended(_) => "turn.ended",
            Self::Held(_) => "turn.held",
            Self::Limits(_) => "turn.limits",
            Self::Task(ty, _) => ty,
        }
    }
}

pub trait Host: Send + Sync + 'static {
    fn emit(&self, e: Emitted);
    /// The text a task's agent is writing now (ADR-0221 §2), to whoever watches `session:<session>`: never stored.
    fn live(&self, _session: &str, _frames: &[wisp_runtime_core::live::Frame]) {}
    /// The kernel's outbox carrying `events` for the store write that causes them (ADR-0074): they're queued inside
    /// its transaction and go out with its commit, so whoever reads its rows finds them queued. None: the runtime
    /// emits them itself once the write returns (a test's host). Additive (2026-11-15).
    fn outbox(&self, _events: &[Emitted]) -> Option<wisp_kernel::Outbox> {
        None
    }
    /// `before:run`'s interceptors, in order. Err: vetoed (the message reaches the user on the turn).
    fn before_run(&self, c: BeforeRunCtx) -> BoxFuture<'static, Result<BeforeRunCtx, WireError>>;
    fn harnesses(&self) -> Vec<Arc<dyn Harness>>;
    /// Who knows which harnesses are signed out (`runtime.signedOut`); none: nothing is said about it.
    fn signed_out(&self) -> Vec<Arc<dyn wisp_runtime_api::points::SignedOut>> {
        Vec::new()
    }
    /// A setting's value (the kernel's settings store), if set or declared.
    fn setting(&self, _key: &str) -> Option<serde_json::Value> {
        None
    }
    /// Where an answer's pictures are kept (`~/.wisp/shots`, v1 store.shots); none: they aren't copied. Additive.
    fn shots(&self) -> Option<std::path::PathBuf> {
        None
    }
    /// Where the files that go with a message are read from (`~/.wisp/stuff/files`, each in a folder of its own).
    /// None: not known. Additive.
    fn uploads(&self) -> Option<std::path::PathBuf> {
        None
    }
    /// How a task's agent reaches wisp, if the install provides it.
    fn agent_access(&self) -> Option<Arc<dyn wisp_runtime_api::points::AgentAccess>> {
        None
    }
    /// Work that outlives the command (a side run, a turn's drive, the next queued start): on the plugin's scope, so
    /// switching it off ends it.
    fn spawn(&self, fut: wisp_kernel::BoxFuture<'static, ()>) {
        tokio::spawn(fut);
    }
    /// A usage event this plugin owns (wisp.telemetry's catalogue, ADR-0021), off the caller's way. Nothing by
    /// default (a test's host).
    fn track(&self, _event: &'static str, _props: serde_json::Value) {}
    /// The plugin's scope, for the processes it spawns (a turn's CLI): switching it off kills their trees. Additive.
    fn scope(&self) -> Option<wisp_proc::Scope> {
        None
    }
    fn summary_fields(&self) -> Vec<Arc<dyn SummaryField>> {
        Vec::new()
    }
    /// The kernel's net service, for probing a run's HTTP MCP servers (ADR-0029). None in tests.
    fn net(&self) -> Option<wisp_kernel::services::NetService> {
        None
    }
    fn after_steps(&self) -> Vec<Arc<dyn AfterTurn>> {
        Vec::new()
    }
    /// `router.service@1` (Auto) and a call that speaks for wisp.runtime, when a router is on. Additive.
    fn router(&self) -> Option<(Arc<dyn wisp_router_api::service::RouterApi>, wisp_kernel::Call)> {
        None
    }
    fn blocks(&self) -> Vec<Arc<dyn BlockType>> {
        Vec::new()
    }
    fn prompt_parts(&self) -> Vec<Arc<dyn PromptPart>> {
        Vec::new()
    }
    fn run_parts(&self) -> Vec<Arc<dyn RunPart>> {
        Vec::new()
    }
    fn outcomes(&self) -> Vec<Arc<dyn TurnOutcome>> {
        Vec::new()
    }
    /// What hides a task's secrets in its harness's output (`runtime.redact@1`, ADR-0190).
    fn redactors(&self) -> Vec<Arc<dyn Redact>> {
        Vec::new()
    }
    /// Another plugin's command, through its id (a My Stuff mention's `stuff.describe`). Unavailable in tests.
    fn command(&self, cmd: &str, _args: serde_json::Value) -> BoxFuture<'static, Result<serde_json::Value, WireError>> {
        let e = WireError::unavailable(format!("{cmd}: no kernel here"));
        Box::pin(async move { Err(e) })
    }
}

/// A host for tests and tools: records what was emitted, lets every run through, serves fixed harnesses.
#[derive(Default)]
pub struct Recorder {
    pub events: Mutex<Vec<Emitted>>,
    /// each store write's events (ADR-0074: what goes out with its commit), by name, one entry per write
    pub writes: Mutex<Vec<Vec<&'static str>>>,
    pub harnesses: Vec<Arc<dyn Harness>>,
    /// a `before:run` that vetoes with this message, or holds with this kind
    pub veto: Option<String>,
    pub hold: Option<String>,
    /// `runtime.run@1` contributions (a test's checkpoint keeper)
    pub parts: Vec<Arc<dyn RunPart>>,
    /// `runtime.prompt@1` contributions (a test's turn note, or a gate between a turn saved running and its spawn)
    pub prompts: Vec<Arc<dyn PromptPart>>,
    /// a stand-in for `router.service@1` (Auto)
    pub router: Option<Arc<dyn wisp_router_api::service::RouterApi>>,
    /// the settings it answers
    pub settings: std::collections::BTreeMap<String, serde_json::Value>,
    /// what other plugins' commands answer (`budget.resetAt`, `later.waitAtLimit`…); one not here is unavailable. A
    /// command routed to another wisp answers `machines.route <cmd>` first (`machines.route runtime.get`), then
    /// `machines.route`. An answer `{"$error": <WireError>}` is that refusal (`{"$error": {"code": "not_found", …}}`)
    pub answers: std::collections::BTreeMap<String, serde_json::Value>,
    /// answers a test changes as it goes (a job elsewhere that ends): looked up before `answers`, the same way
    pub live: Mutex<std::collections::BTreeMap<String, serde_json::Value>>,
    /// the live text frames it was given to send (ADR-0221 §2), by task, one entry per send
    pub frames: Mutex<Vec<(String, Vec<wisp_runtime_core::live::Frame>)>>,
    /// the commands it was asked, in order
    pub asked: Mutex<Vec<(String, serde_json::Value)>>,
    /// where an answer's pictures are kept (`~/.wisp/shots`); none: not copied
    pub shots: Option<std::path::PathBuf>,
    /// every `before:run` it was asked, in order
    pub ran: Mutex<Vec<BeforeRunCtx>>,
    /// a stand-in for the plugin's scope: cancelled, what was spawned on it (a drive, its CLI) ends, as when the
    /// runtime is switched off
    pub scope: Option<wisp_proc::Scope>,
    /// how a task's agent reaches wisp (its MCP server); none: the install doesn't provide it
    pub access: Option<Arc<dyn wisp_runtime_api::points::AgentAccess>>,
}

impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder").field("events", &self.names()).finish_non_exhaustive()
    }
}

impl Recorder {
    pub fn names(&self) -> Vec<&'static str> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner).iter().map(Emitted::name).collect()
    }
    pub fn taken(&self) -> Vec<Emitted> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Host for Recorder {
    fn command(&self, cmd: &str, args: serde_json::Value) -> BoxFuture<'static, Result<serde_json::Value, WireError>> {
        let routed = (cmd == "machines.route").then(|| args.get("cmd").and_then(serde_json::Value::as_str)).flatten();
        let keys: Vec<String> = routed.map(|c| format!("{cmd} {c}")).into_iter().chain([cmd.to_owned()]).collect();
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).push((cmd.to_owned(), args));
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let out = keys
            .iter()
            .find_map(|k| live.get(k).or_else(|| self.answers.get(k)))
            .cloned()
            .ok_or_else(|| WireError::unavailable(format!("{cmd}: no kernel here")))
            .and_then(|v| match v.get("$error").map(|e| serde_json::from_value::<WireError>(e.clone())) {
                Some(Ok(e)) => Err(e),
                _ => Ok(v),
            });
        drop(live);
        Box::pin(async move { out })
    }
    fn setting(&self, key: &str) -> Option<serde_json::Value> {
        // a new task's naming run is off unless a test asks for it: the runs a test counts are the ones it started
        self.settings.get(key).cloned().or_else(|| (key == crate::more::NAME_TASKS).then(|| false.into()))
    }
    fn run_parts(&self) -> Vec<Arc<dyn RunPart>> {
        self.parts.clone()
    }
    fn prompt_parts(&self) -> Vec<Arc<dyn PromptPart>> {
        self.prompts.clone()
    }
    fn shots(&self) -> Option<std::path::PathBuf> {
        self.shots.clone()
    }
    fn live(&self, session: &str, frames: &[wisp_runtime_core::live::Frame]) {
        self.frames.lock().unwrap_or_else(PoisonError::into_inner).push((session.to_owned(), frames.to_vec()));
    }
    fn emit(&self, e: Emitted) {
        self.events.lock().unwrap_or_else(PoisonError::into_inner).push(e);
    }
    fn outbox(&self, events: &[Emitted]) -> Option<wisp_kernel::Outbox> {
        self.writes.lock().unwrap_or_else(PoisonError::into_inner).push(events.iter().map(Emitted::name).collect());
        None
    }
    fn before_run(&self, mut c: BeforeRunCtx) -> BoxFuture<'static, Result<BeforeRunCtx, WireError>> {
        self.ran.lock().unwrap_or_else(PoisonError::into_inner).push(c.clone());
        if let Some(m) = &self.veto {
            let e = WireError::new(wisp_kernel::Code::Vetoed, m.clone());
            return Box::pin(async move { Err(e) });
        }
        // a yes to its own hold (Start now) goes through, as a real hook trusts a yes to its own hold
        let yes_to_mine = c.released.as_ref().is_some_and(|h| h.by == "test");
        // and trust asks nothing of a run without the repo's own programs
        let passes = yes_to_mine || (c.untrusted && self.hold.as_deref() == Some("trust"));
        if let Some(kind) = self.hold.as_ref().filter(|_| !passes) {
            c.hold =
                Some(wisp_runtime_api::model::Held { by: "test".into(), kind: kind.clone(), until: None, data: serde_json::Value::Null });
        }
        Box::pin(async move { Ok(c) })
    }
    fn harnesses(&self) -> Vec<Arc<dyn Harness>> {
        self.harnesses.clone()
    }
    fn router(&self) -> Option<(Arc<dyn wisp_router_api::service::RouterApi>, wisp_kernel::Call)> {
        self.router.clone().map(|r| (r, wisp_kernel::Call::new_root(wisp_kernel::Caller::user())))
    }
    fn spawn(&self, fut: BoxFuture<'static, ()>) {
        let Some(scope) = self.scope.clone() else {
            tokio::spawn(fut);
            return;
        };
        tokio::spawn(async move {
            tokio::select! {
                () = scope.cancelled() => {}
                () = fut => {}
            }
        });
    }
    fn scope(&self) -> Option<wisp_proc::Scope> {
        self.scope.clone()
    }
    fn agent_access(&self) -> Option<Arc<dyn wisp_runtime_api::points::AgentAccess>> {
        self.access.clone()
    }
}

/// The folder a task in a wisp worktree stands for: the repo's root with the subfolder it runs in (`<root>/sub` for
/// `<worktree>/sub`). A trigger declared on the project matched only `cwd`, the worktree's own path, so it never heard a
/// task that ran in one, the default (QA 2026-12-02). None outside a worktree: `cwd` is the folder.
fn project_of(s: &wisp_runtime_api::model::Session) -> Option<String> {
    let wt = s.ext_of("wisp.worktrees");
    let (root, path) = (wt.get("root")?.as_str()?, wt.get("path")?.as_str()?);
    let sub = std::path::Path::new(&s.cwd).strip_prefix(path).ok()?;
    let folder = if sub.as_os_str().is_empty() { std::path::PathBuf::from(root) } else { std::path::Path::new(root).join(sub) };
    Some(folder.display().to_string())
}

/// A `task.*` fact about `s` (ADR-0043).
pub fn fact(
    s: &wisp_runtime_api::model::Session,
    turn: Option<&wisp_runtime_api::TurnId>,
    status: &str,
    text: &str,
    cost: Option<f64>,
) -> wisp_runtime_api::events::TaskFact {
    wisp_runtime_api::events::TaskFact {
        session_id: s.id.clone(),
        turn_id: turn.cloned(),
        title: s.title.clone(),
        cwd: s.cwd.clone(),
        project: project_of(s),
        agent: s.agent.clone(),
        crew: s.ext_of("wisp.crew").get("id").and_then(serde_json::Value::as_str).map(str::to_owned),
        tags: s.tags.clone(),
        status: status.to_owned(),
        text: text.chars().take(500).collect(),
        cost_usd: cost,
    }
}
