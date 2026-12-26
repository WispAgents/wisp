//! wisp-ship-api: wisp.ship's contract. Ship it commits what a worktree task left, pushes its branch
//! and opens (or updates) its PR; then it follows the PR (checks, reviews, conflicts) and squash-merges
//! the exact head that was reviewed. It runs git only through `git.service@^1` and gh through the
//! kernel's proc service. Commands are its whole surface: the v1 routes are thin adapters over them.

pub mod forge;
pub mod model;
pub mod runs;
pub mod time;

use serde::{Deserialize, Serialize};
use wisp_kernel::{Command, Event};

pub use forge::*;
pub use model::*;
pub use runs::*;

/// The plugin id.
pub const PLUGIN: &str = "wisp.ship";

/// Starts tracking a task's repos (called when a worktree task is made, and by the importer).
#[derive(Debug)]
pub struct Track;
impl Command for Track {
    const ID: &'static str = "ship.track";
    type Args = ShipTask;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <ShipTask as ::ts_rs::TS>::docs().unwrap_or_default(),
            <ShipTask as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = ();
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct SessionArgs {
    pub session: String,
}

/// What would ship: each repo's branch and status, and the draft message.
#[derive(Debug)]
pub struct View;
impl Command for View {
    const ID: &'static str = "ship.view";
    const READ_ONLY: bool = true;
    type Args = ViewArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <ViewArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <ViewArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = serde_json::Value;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct ViewArgs {
    pub session: String,
    /// from the task's latest presentation (runtime renders it): the default title and body
    #[serde(default)]
    pub draft: Draft,
}

/// Commit, push, open or update the PR in each repo with something new.
#[derive(Debug)]
pub struct ShipIt;
impl Command for ShipIt {
    const ID: &'static str = "ship.ship";
    type Args = ShipArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <ShipArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <ShipArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Shipped;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct ShipArgs {
    pub session: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub draft: bool,
    /// save the task into the repo's `.wisp/` before committing (when ticked in Ship it). Additive (2026-11-21).
    #[serde(default, rename = "saveTask", skip_serializing_if = "std::ops::Not::not")]
    #[ts(rename = "saveTask", type = "boolean | undefined")]
    pub save_task: bool,
    /// the Steward for this task's PR (ADR-0132): "" leaves it as it is, `fix`, `review` (fix + another vendor's
    /// review) or `off`. Additive (2026-11-26).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(type = "string | undefined")]
    pub steward: String,
}

/// Refreshes the task's PRs from GitHub (POST /sessions/:id/pr).
#[derive(Debug)]
pub struct Refresh;
impl Command for Refresh {
    const ID: &'static str = "ship.refresh";
    type Args = SessionArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <SessionArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <SessionArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Option<PrSummary>;
}

/// TRY-13: the task's own agent writes its PR's title and description (a quick side run in its worktree, in Plan: it
/// reads the diff itself, following the repo's pull request template when there is one). Additive (2026-11-17).
#[derive(Debug)]
pub struct Write;
impl Command for Write {
    const ID: &'static str = "ship.write";
    type Args = SessionArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <SessionArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <SessionArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Draft;
}

/// Every PR of the task in full, its own first (GET /sessions/:id/prs).
#[derive(Debug)]
pub struct Details;
impl Command for Details {
    const ID: &'static str = "ship.details";
    const READ_ONLY: bool = true;
    type Args = SessionArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <SessionArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <SessionArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Vec<PrPanel>;
}

/// Squash-merges each open PR of the task, syncs the user's base, cleans up wisp's worktrees. Refused with
/// [`MERGE_BLOCKED`] when the base branch's rules (required checks or reviews) hold the merge; `admin` bypasses them.
#[derive(Debug)]
pub struct Merge;
impl Command for Merge {
    const ID: &'static str = "ship.merge";
    type Args = MergeArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <MergeArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <MergeArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Merged;
}

/// `ship.merge`'s refusal reason (the wire reject's `reason`) when the base branch's rules hold the merge: the
/// UI asks to bypass them (`admin`) or wait.
pub const MERGE_BLOCKED: &str = "merge_blocked";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct MergeArgs {
    pub session: String,
    /// `gh pr merge --admin`: merge even though the base branch's rules (required checks, reviews) aren't met.
    /// Added 2026-11-28 (additive).
    #[serde(default)]
    pub admin: bool,
}

/// `wisp_pr`: attach (or detach) a PR by URL or number.
#[derive(Debug)]
pub struct Attach;
impl Command for Attach {
    const ID: &'static str = "ship.attach";
    type Args = AttachArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AttachArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AttachArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Attached;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct AttachArgs {
    pub session: String,
    pub pr: String,
    #[serde(default)]
    pub remove: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attached {
    #[serde(flatten)]
    pub pr: PrSummary,
    /// it is the PR of the task's own branch: Ship it pushes to it
    #[serde(default)]
    pub own: bool,
    /// what the agent is told
    pub text: String,
}

/// `ship.agent.pr`: the `wisp_pr` tool (v1 POST /internal/prs). The caller's task, the PR (a URL, or a number in the
/// task's repo) and whether to detach it. A subagent's PR goes on its lead's task, where the user looks.
#[derive(Debug)]
pub struct AgentPr;
impl Command for AgentPr {
    const ID: &'static str = "ship.agent.pr";
    type Args = AgentPrArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentPrArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentPrArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct AgentPrArgs {
    pub session: String,
    /// a string, or the number an agent gave as one
    #[serde(default)]
    pub pr: serde_json::Value,
    #[serde(default)]
    pub remove: bool,
    /// resume the task when the PR's checks finish (the agent asks; nothing waits unasked)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wait: bool,
}

/// What an agent tool answers: `text`, or `error` (a refusal the agent reads).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Fix conflicts: send the task a follow-up to merge its base in (the PR row's button, or Auto-fix).
#[derive(Debug)]
pub struct FixConflicts;
impl Command for FixConflicts {
    const ID: &'static str = "ship.fix_conflicts";
    type Args = SessionArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <SessionArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <SessionArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = ConflictFix;
}

/// The Steward of a task's PR on or off (ADR-0132): the ship dialog's toggle, the PR row's Stop, `wisp_ship_steward`.
#[derive(Debug)]
pub struct SetSteward;
impl Command for SetSteward {
    const ID: &'static str = "ship.steward";
    type Args = StewardArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <StewardArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <StewardArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Option<Steward>;
}

/// `ship.steward`'s arguments: the task, and `fix`, `review` (fix + another vendor's review) or `off`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct StewardArgs {
    pub session: String,
    pub mode: String,
    /// which of the task's PRs, by its URL or number (ADR-0228); empty: its own branch's, else the first open one
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub pr: String,
}

/// Recheck what the task has to ship (a turn ended, a card opened).
#[derive(Debug)]
pub struct Recheck;
impl Command for Recheck {
    const ID: &'static str = "ship.recheck";
    type Args = RecheckArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <RecheckArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <RecheckArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = Option<ToShip>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct RecheckArgs {
    pub session: String,
    /// a card fetching its session: skipped while it runs, at most every 5 s
    #[serde(default)]
    pub lazy: bool,
}

/// A failing GitHub Actions job's log, its last 80 lines ("" for anything else).
#[derive(Debug)]
pub struct CheckLog;
impl Command for CheckLog {
    const ID: &'static str = "ship.check_log";
    const READ_ONLY: bool = true;
    type Args = CheckLogArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <CheckLogArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <CheckLogArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = String;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct CheckLogArgs {
    pub session: String,
    pub url: String,
}

/// `ship.pr_diff`: one of the task's PRs' diff as GitHub has it (`gh pr diff`), for merge risk (wisp.risk). Only a
/// PR the task has (shipped or attached); refused for any other link.
#[derive(Debug)]
pub struct PrDiff;
impl Command for PrDiff {
    const ID: &'static str = "ship.pr_diff";
    const READ_ONLY: bool = true;
    type Args = PrDiffArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <PrDiffArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <PrDiffArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = String;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct PrDiffArgs {
    pub session: String,
    /// the PR's URL, as the task's slot has it
    pub url: String,
}

// ---------- events ----------

/// A ship moved to its next stage (the card follows it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShipStep {
    pub session: String,
    /// None: the ship ended
    pub shipping: Option<Shipping>,
}
impl Event for ShipStep {
    const TYPE: &'static str = "ship.step";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrOpened {
    pub session: String,
    pub repo: String,
    pub pr: PrSummary,
}
impl Event for PrOpened {
    const TYPE: &'static str = "pr.opened";
    const DURABLE: bool = true;
    fn subject(&self) -> Option<String> {
        Some(self.session.clone())
    }
    fn key(&self) -> Option<String> {
        Some(format!("{}#{}", self.repo, self.pr.number))
    }
}

/// A PR changed in a way worth coming back for (state, review, CI settled): the task goes unread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrChanged {
    pub session: String,
    pub pr: PrSummary,
    pub news: bool,
}
impl Event for PrChanged {
    const TYPE: &'static str = "pr.changed";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrMerged {
    pub session: String,
    pub prs: Vec<PrRef>,
    pub sync: Synced,
}
impl Event for PrMerged {
    const TYPE: &'static str = "pr.merged";
    const DURABLE: bool = true;
    fn subject(&self) -> Option<String> {
        Some(self.session.clone())
    }
    fn key(&self) -> Option<String> {
        Some(format!("{}:{}", self.session, self.prs.len()))
    }
}

/// The task has a new value for "something to ship".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToShipChanged {
    pub session: String,
    pub to_ship: ToShip,
}
impl Event for ToShipChanged {
    const TYPE: &'static str = "ship.to_ship";
}

/// Ask the runtime to send the task a follow-up (the conflict fix prompt). runtime answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpWanted {
    pub session: String,
    pub prompt: String,
}
impl Event for FollowUpWanted {
    const TYPE: &'static str = "ship.follow_up";
}
