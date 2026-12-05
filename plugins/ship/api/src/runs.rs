//! GitHub Actions runs on a task (ADR-0174): a run the agent attached with `wisp_run`, or a person pasted, followed
//! until it ends; the task wakes when one with `wake` does. The shapes the slot keeps, the row carries and the Runs
//! card reads, and the commands that change them.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;

use crate::AgentText;

/// One job of a run, as `gh run view --json jobs` has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "ship/")]
pub struct RunJob {
    #[ts(type = "number")]
    pub id: u64,
    /// `test (22)`: a matrix job's name, whole
    pub name: String,
    /// `queued | in_progress | waiting | completed | …`
    pub status: String,
    /// once completed: `success | failure | cancelled | skipped | timed_out | …`
    #[serde(default)]
    pub conclusion: String,
    #[serde(default)]
    pub started_at: String,
    #[serde(default)]
    pub completed_at: String,
    /// the job's page (`…/actions/runs/<run>/job/<id>`): its log is read from it
    #[serde(default)]
    pub url: String,
    /// the step that failed first, when it failed
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub failed_step: String,
}

/// A GitHub Actions run a task follows (ADR-0174).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "ship/")]
pub struct AttachedRun {
    /// `owner/repo`
    pub repo: String,
    /// GitHub's id for it (`…/actions/runs/<id>`)
    #[ts(type = "number")]
    pub id: u64,
    /// the workflow's run number, as GitHub shows it (`#4821`)
    #[serde(default)]
    #[ts(type = "number")]
    pub number: u64,
    #[serde(default)]
    pub attempt: u32,
    /// `release.yml`'s name as GitHub shows it (`Release`)
    pub workflow: String,
    /// the run's title (the commit's subject, or the dispatch's name)
    #[serde(default)]
    pub title: String,
    /// `push | workflow_dispatch | schedule | pull_request | …`
    #[serde(default)]
    pub event: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub sha: String,
    pub url: String,
    /// `queued | in_progress | waiting | requested | pending | completed`
    pub status: String,
    /// once completed: `success | failure | cancelled | skipped | timed_out | action_required | neutral | stale`
    #[serde(default)]
    pub conclusion: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub started_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub jobs: Vec<RunJob>,
    /// resume the task when this run ends
    #[serde(default)]
    pub wake: bool,
    /// the attempt that already woke the task (0: none): a re-run arms waking again
    #[serde(default)]
    pub woke: u32,
    /// ms since the epoch: when wisp last asked GitHub
    #[serde(default)]
    #[ts(type = "number")]
    pub checked_at: i64,
    /// ms since the epoch: when it was attached (the poll slows down after 10 minutes of running)
    #[serde(default)]
    #[ts(type = "number")]
    pub attached_at: i64,
}

impl AttachedRun {
    pub fn is_done(&self) -> bool {
        self.status == "completed"
    }
}

/// Attach a GitHub Actions run to the task, or detach it, as its agent does: one of `run` (a run's link, or its id with
/// `repo`) or `workflow` (its newest run, on `branch` when given).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct AgentRunArgs {
    pub session: String,
    /// a run's link (`https://github.com/o/r/actions/runs/123`), or its id (a number or a string)
    #[serde(default)]
    #[ts(type = "unknown")]
    pub run: serde_json::Value,
    /// `owner/repo`, for an id or a workflow (default: the task's repo)
    #[serde(default)]
    pub repo: String,
    /// a workflow's file or name (`release.yml`): its newest run
    #[serde(default)]
    pub workflow: String,
    #[serde(default)]
    pub branch: String,
    /// resume the task when it ends (default true)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wake: Option<bool>,
    #[serde(default)]
    pub remove: bool,
}

/// `ship.agent.run`: the `wisp_run` tool. A subagent's run goes on its lead's task, where the user looks.
#[derive(Debug)]
pub struct AgentRun;
impl Command for AgentRun {
    const ID: &'static str = "ship.agent.run";
    type Args = AgentRunArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentRunArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentRunArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// A run of a task, by its link or `owner/repo` + id (the CLI's `wisp ship run`, the Runs card).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
pub struct RunArgs {
    pub session: String,
    /// the run's link, or `owner/repo#id`
    pub run: String,
    /// `ship.run_attach`, `ship.run_wake`: wake the task when it ends (default true)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wake: Option<bool>,
    /// `ship.run_rerun`: only its failed jobs (default true)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failed: Option<bool>,
}

macro_rules! run_command {
    ($(#[$doc:meta])* $name:ident = $id:literal, $out:ty) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            type Args = RunArgs;
            fn args_ts() -> Option<String> {
                Some(format!(
                    "{}{}",
                    <RunArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
                    <RunArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
                ))
            }
            type Out = $out;
        }
    };
}

run_command!(
    /// Attach a GitHub Actions run to a task (`wake`: wake it when the run ends, default true).
    RunAttach = "ship.run_attach",
    AttachedRun
);
run_command!(
    /// Stop following one of a task's runs.
    RunDetach = "ship.run_detach",
    ()
);
run_command!(
    /// Wake the task when the run ends, or not (`wake`).
    RunWake = "ship.run_wake",
    AttachedRun
);
run_command!(
    /// Re-run a task's run on GitHub (`failed`: only its failed jobs); waking is armed again for the new attempt.
    RunRerun = "ship.run_rerun",
    AttachedRun
);
run_command!(
    /// Cancel a task's run on GitHub.
    RunCancel = "ship.run_cancel",
    AttachedRun
);

/// A task's run changed (its status or a job's): the card follows the row; this says it for other listeners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunChanged {
    pub session: String,
    pub run: AttachedRun,
}
impl wisp_kernel::Event for RunChanged {
    const TYPE: &'static str = "ship.run_changed";
}
