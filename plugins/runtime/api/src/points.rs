//! wisp.runtime's extension points. v1's runner called other features through `app.*` (goals, the crew,
//! connectors, accounts); each of those calls is a point its owner contributes to, so the runtime never
//! imports the owner (ADR-0003). Everything here runs on the hot path or near it: keep `fields`,
//! `part`, `check` and `wants` pure and fast (no I/O, no locks held across awaits).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use wisp_kernel::{BoxFuture, Point, Result};

use crate::TurnId;
use crate::model::{Activity, FileChange, Mode, Session, Turn};

pub const SUMMARY: Point<dyn SummaryField> = Point::new("runtime.summary", 1);
pub const PROMPT: Point<dyn PromptPart> = Point::new("runtime.prompt", 1);
pub const BLOCK: Point<dyn BlockType> = Point::new("runtime.block", 1);
pub const VIEW: Point<dyn ViewTransform> = Point::new("runtime.view", 1);
pub const AFTER: Point<dyn AfterTurn> = Point::new("runtime.after", 1);
pub const RUN: Point<dyn RunPart> = Point::new("runtime.run", 1);
pub const OUTCOME: Point<dyn TurnOutcome> = Point::new("runtime.outcome", 1);
pub const DELEGATE: Point<dyn DelegateTarget> = Point::new("runtime.delegate", 1);
pub const ACCOUNTS: Point<dyn AccountsProvider> = Point::new("runtime.accounts", 1);
pub const SIGNED_OUT: Point<dyn SignedOut> = Point::new("runtime.signedOut", 1);
pub const REDACT: Point<dyn Redact> = Point::new("runtime.redact", 1);
pub const LIVE: Point<dyn LiveText> = Point::new("runtime.live", 1);

/// `runtime.live@1` (ADR-0242): a turn's prose as its agent writes it, for a plugin that acts on it before the turn ends
/// (a call says it aloud). Masked as the feed's is. Called on the run's own task for every batch of every run: return at
/// once for a task that isn't yours, and hand the rest to a task of your own. Additive (2026-12-25).
pub trait LiveText: Send + Sync + 'static {
    /// More of what `turn` says. `end`: that was the end of one stretch of prose (a tool call or the turn's end follows).
    fn prose(&self, session_id: &str, turn_id: &str, more: &str, end: bool);
}

/// `runtime.signedOut@1`: whether a run you start on `h` now would find it signed out, for `runtime.agents` (each picker
/// then offers Sign in instead of a turn that fails). Asked at every detection, beside the detect: answer from what's
/// known where you can, in a few seconds at most, and only true when sure; `fresh`: a Re-check, ask again. Additive
/// (2026-12-24).
pub trait SignedOut: Send + Sync + 'static {
    fn signed_out(&self, h: std::sync::Arc<dyn crate::Harness>, fresh: bool) -> BoxFuture<'static, bool>;
    /// A turn on `agent` just failed signed out: what's known about its login no longer stands.
    fn turn_failed(&self, _agent: &str) {}
}

/// `runtime.redact@1` (ADR-0190): a line a task's harness wrote (stdout or stderr), before anything in wisp reads it.
/// Returns the line with what must never be kept (a secret the task was given) replaced, or None when it has none.
/// Called for every line of every run: a task with nothing to hide answers None after one map read. Additive
/// (2026-12-06).
pub trait Redact: Send + Sync + 'static {
    fn redact(&self, session_id: &str, line: &str) -> Option<String>;
}

/// `runtime.summary@1`: a plugin adds its fields to the list row from its ext slot. Called once per row
/// *change*, never per list read (the row is cached by the session's rev). A `status` field is the row's status (its
/// pill: `done`, `failed`, `blocked`, …) for a task whose own turns don't say one, as a factory run's task (it has no
/// turns of its own); a turn running or held still says the row's.
pub trait SummaryField: Send + Sync + 'static {
    fn plugin(&self) -> &str;
    fn fields(&self, session: &Session, last: Option<&Turn>, out: &mut BTreeMap<String, Value>);
}

/// `runtime.prompt@1`: text appended to a turn's system prompt (learned preferences, plugin prompts).
pub trait PromptPart: Send + Sync + 'static {
    fn id(&self) -> &str;
    fn part(&self, session: &Session) -> String;
    /// [`part`](Self::part) for a run whose tools it names: `tools` as [`TurnNote::tools`]. What holds for a whole task
    /// goes here, not in `before`: in front of the user's words an agent takes it as part of the ask (ADR-0243).
    /// Additive (2026-12-25).
    fn part_with(&self, session: &Session, _tools: Option<&str>) -> String {
        self.part(session)
    }
    /// text put ahead of one turn's prompt (a scheduled follow-up's note)
    fn prefix(&self, _session: &Session, _turn: &Turn) -> String {
        String::new()
    }
    /// text put after the prompt (what an @-mention of My Stuff points at); `tools`: the agent has MCP
    fn expand(&self, _prompt: &str, _session: &Session, _tools: bool) -> String {
        String::new()
    }
    /// The note in front of one follow-up, right before the user's words (v1 runner.js turn note: a long thread's
    /// Notes, ADR-0079), read when the turn starts; '' adds nothing. Awaited, at most 2 s; a compaction turn gets none.
    /// Additive (2026-11-17).
    fn before(&self, _note: TurnNote) -> BoxFuture<'static, String> {
        Box::pin(async { String::new() })
    }
}

/// What `PromptPart::before` sees: the task, the turn about to run (its prompt as the user wrote it), and how this
/// harness names wisp's tools (`mcp__wisp__`; None: the run can't take wisp's tools).
#[derive(Debug, Clone)]
pub struct TurnNote {
    pub session: Session,
    pub turn: Turn,
    pub tools: Option<String>,
}

/// The run env naming the folder long command output goes to (ADR-0079, `wisp hook offload`): a plugin sets it through
/// `RunPart::env`, a harness that can rewrite its commands (Claude Code's `PreToolUse` hook) acts on it.
pub const OFFLOAD_DIR_ENV: &str = "WISP_OFFLOAD_DIR";
/// From how many bytes output goes to the file (default 8000).
pub const OFFLOAD_MIN_ENV: &str = "WISP_OFFLOAD_MIN";

/// `runtime.block@1`: an answer block type the parser accepts and the UI renders.
pub trait BlockType: Send + Sync + 'static {
    fn type_name(&self) -> &str;
    /// validates and normalises one block in place; Err: drop it, with the reason
    fn check(&self, block: &mut Map<String, Value>) -> std::result::Result<(), String>;
    /// how the agent is told to use it, appended to the protocol's block list
    fn doc(&self) -> Option<&str> {
        None
    }
    /// who adds it, as the agent is told ("From the user's plugin <from>.")
    fn from(&self) -> Option<&str> {
        None
    }
}

/// `runtime.view@1`: what a *client* sees of a task (never what is stored or what the agent reads).
/// v1's .env masking is one. Return None for "unchanged" so the runtime skips the copy.
pub trait ViewTransform: Send + Sync + 'static {
    fn id(&self) -> &str;
    fn activity(&self, _a: &Activity, _turn_id: &str) -> Option<Activity> {
        None
    }
    fn change(&self, _c: &FileChange, _turn_id: &str) -> Option<FileChange> {
        None
    }
    fn block(&self, _b: &Value, _turn_id: &str, _index: usize) -> Option<Value> {
        None
    }
    fn text(&self, _text: &str) -> Option<String> {
        None
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnEnd {
    pub stopped: bool,
    pub is_error: bool,
}

/// `runtime.after@1`: a step after a turn ends, before the task lands (Auto's check, a goal round).
pub trait AfterTurn: Send + Sync + 'static {
    fn id(&self) -> &str;
    /// lower asks first; the first that wants a turn holds the task in Working
    fn order(&self) -> i32;
    fn wants(&self, session: &Session, turn: &Turn, end: TurnEnd) -> bool;
    /// does the step; ends with `runtime.settle` (or a follow-up) on the task
    fn run(&self, session: Session, turn: Turn) -> BoxFuture<'static, Result<()>>;
    /// someone else moved the task on: drop what it was about to do. `by`: who sent the follow-up.
    fn cancel(&self, session: &Session, stop: bool, by: Option<&str>) -> bool;
    /// what it is doing with the task now, for the row's live line
    fn busy(&self, _session: &Session) -> Option<String> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpQuery {
    pub mode: Mode,
    pub harness: String,
    pub team: Vec<Value>,
    pub turn_id: String,
    pub sub: bool,
}

/// What putting a task's folder back to where it was before a turn loses (ADR-0256).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "runtime/")]
pub struct GoingBack {
    /// the files that differ now, whoever changed them
    pub files: Vec<String>,
    /// how many commits made since leave the branch
    pub commits: u32,
}

/// `runtime.run@1`: what a run gets besides its prompt: folders, env, MCP servers.
pub trait RunPart: Send + Sync + 'static {
    fn id(&self) -> &str;
    fn dirs(&self, _session: &Session) -> Vec<String> {
        Vec::new()
    }
    fn env(&self, _session: &Session) -> BTreeMap<String, String> {
        BTreeMap::new()
    }
    fn mcp_servers(&self, _session: &Session, _q: &McpQuery) -> BTreeMap<String, Value> {
        BTreeMap::new()
    }
    /// Just before a turn runs (not a held one): an ext slot to keep on the turn, `(plugin id, value)`.
    /// git's checkpoint (what the folder was, for the turn's rollback). Awaited, at most [`BEFORE_TURN_MS`]. Additive.
    fn before_turn(&self, _session: &Session) -> BoxFuture<'static, Option<(String, Value)>> {
        Box::pin(async { None })
    }
    /// What [`RunPart::go_back`] to `kept` would lose, or why it can't; None: this part keeps no folder. `kept` is what
    /// its `before_turn` left on a turn. Additive (2026-12-26, ADR-0256).
    fn going_back(&self, _session: &Session, _kept: &Value) -> BoxFuture<'static, Option<std::result::Result<GoingBack, String>>> {
        Box::pin(async { None })
    }
    /// The task's folder back as it was when `kept` was made. Additive (2026-12-26, ADR-0256).
    fn go_back(&self, _session: &Session, _kept: &Value) -> BoxFuture<'static, std::result::Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
    /// Before anything else about a turn (`before:run` included), for every turn (a follow-up, a rerun, a
    /// held one released, a crew wake): the task's folder made ready to run in (worktrees brings back one
    /// archiving removed). Err: the turn is refused with that reason; it never runs anywhere else. Awaited,
    /// at most [`READY_MS`]. `turn`: the turn about to start (its `turn.started` or `turn.held` follows, with that id);
    /// None for a side run (a /btw, `runtime.quick`), which has no turn and no such event. Additive (2026-11-14,
    /// ADR-0053).
    fn ready(&self, _session: &Session, _turn: Option<&TurnId>) -> BoxFuture<'static, std::result::Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

/// How long the runtime waits for one [`RunPart::ready`] (a `git worktree add` plus the ignored files' copy).
pub const READY_MS: u64 = 120_000;

/// How long the runtime waits for one [`RunPart::before_turn`] before the turn runs without its slot. git's checkpoint
/// is about seven git processes (a snapshot through a temporary index); 3 s dropped it on a busy Windows runner, and a
/// turn without one can't be rolled back. Only a slow folder waits this long.
pub const BEFORE_TURN_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// land without marking the task unread or notifying
    pub quiet: bool,
    /// it filed itself (a crew check-in that found nothing)
    pub filed: bool,
    pub later: bool,
}

/// `runtime.outcome@1`: how a finished turn lands.
pub trait TurnOutcome: Send + Sync + 'static {
    fn id(&self) -> &str;
    fn outcome(&self, session: &Session, turn: &Turn) -> Option<Outcome>;
    /// Called once a turn finished (`Done`, non-compaction), before title auto-naming, media keep,
    /// `outcome()` and persisting (and when an older turn's presentation is lazily rebuilt): a plugin
    /// may strip internal blocks from `turn.presentation` and keep their extracted metadata in its own
    /// `turn.ext` slot (v1 `crewTurn` / `takeCrewBlock`). Additive (2026-11-22).
    fn prepare(&self, _session: &Session, _turn: &mut Turn) {}
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub id: String,
    pub agent: String,
    pub model: String,
    pub effort: String,
    pub turn_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
}

/// `runtime.delegate@1`: delegation to a team member that isn't a plain harness (a crew member).
pub trait DelegateTarget: Send + Sync + 'static {
    fn id(&self) -> &str;
    fn handles(&self, member: &Value) -> bool;
    fn start(&self, lead: Session, member: Value, prompt: String) -> BoxFuture<'static, Result<Started>>;
    /// a job it started elsewhere, as last fetched, for the lead's reports
    fn child(&self, _id: &str) -> Option<Session> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

/// `runtime.accounts@1`: a harness's several accounts. Without one, a harness runs on the CLI's login.
pub trait AccountsProvider: Send + Sync + 'static {
    fn agent(&self) -> &str;
    fn multi(&self) -> bool;
    fn get(&self, id: &str) -> Option<AccountInfo>;
    fn list(&self) -> Vec<AccountInfo>;
    /// the account a run gets: `want` when it has it, else the last pick (by hand skips one at its limit)
    fn pick(&self, want: &str, by_hand: bool) -> String;
    /// conversations stay with the login: another account starts a fresh one
    fn per_login(&self) -> bool {
        false
    }
    /// the provider's own way past a limit ('' when none)
    fn extra(&self) -> String {
        String::new()
    }
    fn cool(&self, _id: &str, _ms: i64, _why: &str) {}
    fn reset_at(&self, _id: &str) -> Option<i64> {
        None
    }
    fn signed_out(&self, _text: &str) -> bool {
        false
    }
    fn key_login(&self) -> bool {
        false
    }
}

/// How a task's agent reaches this wisp (v1 `WISP_URL` / `WISP_TOKEN` and the `mcp-ask.js` server): the
/// edge's address and a token that speaks for that one task (`agent:session`). The install provides
/// it as a kernel service (`Arc<dyn AgentAccess>`); without one, runs get no wisp MCP server.
pub trait AgentAccess: Send + Sync + 'static {
    /// `http://127.0.0.1:<port>`, no trailing slash
    fn url(&self) -> String;
    fn token(&self, session: &str) -> String;
}
