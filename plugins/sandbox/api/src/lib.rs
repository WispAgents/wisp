//! wisp.sandbox's contract (ADR-0047): a sandbox on the user's wisp Grid for one owner (a task, a delegate, a crew
//! job or member, a goal's judges), made and seeded with the project, deleted with its owner.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisp_kernel::Command;

pub mod provider;

pub const PLUGIN_ID: &str = "wisp.sandbox";
/// Sandboxes on the user's own accounts (ADR-0192): destinations, providers, the claim. Off: the grid only, as before.
pub const BYOC_SETTING: &str = "sandbox.byoc";
/// The destination a sandbox goes to when none is named.
pub const DEFAULT_SETTING: &str = "sandbox.defaultDestination";
/// A sandbox task is kept here when its sandbox goes, and a follow-up reopens it in a new one (ADR-0203). Off: the
/// task goes with its sandbox, as before.
pub const KEEP_SETTING: &str = "sandbox.keepTasks";
/// The task's slot this plugin writes: `kept` once its sandbox went and it's kept here (ADR-0203).
pub const EXT: &str = "wisp.sandbox";
/// A follow-up on a kept task, refused by `BeforeFollowUp` because it reopens in a new sandbox instead (its `then`).
pub const REOPEN_CODE: &str = "sandbox_reopen";

/// `/sandbox <prompt>` in New task: the task runs in a sandbox of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchArgs {
    pub prompt: String,
    /// the project that goes along (none: an empty folder there)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// a goal for it (as `runtime.create` takes one): its judges run in the sandbox too
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub goal: Option<Value>,
    // ADR-0192, additive (2026-12-07)
    /// where it runs (a destination's name); none: the default one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub destination: Option<String>,
    // ADR-0203, additive (2026-12-10)
    /// a kept task (its id here) to reopen: a new sandbox gets its kept work and the task, then `prompt` as its
    /// follow-up; `cwd`, `agent`, `title` and `goal` are the task's own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reopen: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Launched {
    /// the sandbox's machine here
    pub machine: String,
    /// its peer id (the task's key is `<peer>:<task>`)
    pub peer: String,
    pub task: String,
    pub sandbox: String,
    /// how the project's `.wisp/sandbox.sh` went, when it ran
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<SetupRun>,
}

/// A run of the project's `.wisp/sandbox.sh` in a sandbox: whether it exited 0, and the end of what it said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupRun {
    pub ok: bool,
    pub tail: String,
}

// `sandbox.start`: `sandbox.launch` that answers at once. The launch is a row of its own (`sandbox.launch` on
// [`LAUNCHES_TOPIC`], keyed by `id`) from the first frame.
/// A task started in a sandbox of its own, answering at once: its launch shows its steps while the sandbox comes up,
/// the task once it started there, or why it couldn't (kept until dismissed or tried again).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StartArgs {
    /// the client's id for the launch (its row is shown under it at once): 1–64 of `[A-Za-z0-9_-]`
    pub id: String,
    #[serde(flatten)]
    pub launch: LaunchArgs,
}

/// One launch by its id: `sandbox.retry` (start it again), `sandbox.dismiss` (forget it; one still under way is
/// cancelled and the sandbox it made deleted).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct LaunchId {
    pub id: String,
}

/// Where the launches' rows are (`sandbox.launch` entities).
pub const LAUNCHES_TOPIC: &str = "plugin:wisp.sandbox:launches";

/// A seeded sandbox for an owner (a delegate, a crew job or member, a goal's judges): made, or the one it has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PlaceArgs {
    /// `{task}`, `{lead, member}`, `{crew, job}`, `{crew}` or `{judges}` (wisp-sandbox-core `Owner`)
    pub owner: Value,
    /// the folder whose work goes along
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cwd: Option<String>,
    // ADR-0192, additive (2026-12-07)
    /// where a new one runs (a destination's name); none: the default one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub destination: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    pub machine: String,
    pub peer: String,
    pub sandbox: String,
    /// the project's folder in the sandbox
    pub cwd: String,
    /// false: the owner's sandbox from before
    pub made: bool,
    /// how the project's `.wisp/sandbox.sh` went, when it ran
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<SetupRun>,
}

/// What a sandbox's own wisp takes in: the project as a bundle, its uncommitted changes, its origin and author.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct SeedArgs {
    pub name: String,
    // (`POST /api/sandbox/seed/<key>/<part>`, ADR-0060; the lead always sends one, so the project's size isn't bound
    // by a sync message's)
    /// the upload the bundle and patch came in as
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub key: String,
    /// with no `key`: `git bundle create --all`, base64 (a small project; none: an empty folder)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub bundle: String,
    /// with no `key`: what isn't committed, as a binary diff from HEAD
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub patch: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub branch: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub origin: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub author_name: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub author_email: String,
    /// with `key`, a chunked upload (ADR-0192 §3.4): how many chunks each part came in, and each part's SHA-256 (hex),
    /// checked once they're joined; 0: the part came whole (`/<key>/<part>`)
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(as = "Option<u32>", optional)]
    pub bundle_parts: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub bundle_sha256: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(as = "Option<u32>", optional)]
    pub patch_parts: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub patch_sha256: String,
    /// the bundle holds only the commits the origin lacks: clone the origin, add the bundle, check out the head. A
    /// sandbox that can't reach the origin fails the seed, and the whole project is sent instead
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub thin: bool,
    /// the commit to check out (a thin seed)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub head: String,
    // ADR-0202, additive (2026-12-10): an older sandbox ignores it and clones afresh, as before
    /// a thin seed into a folder seeded ahead (a warm sandbox): brought to `head` in place, no clone; anything that
    /// fails there clones afresh
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub refresh: bool,
}

/// The switch for warm sandboxes (ADR-0202, off by default): New task makes one while you type with Sandbox picked.
pub const MAKE_AHEAD_SETTING: &str = "sandbox.makeAhead";

/// `sandbox.warm`: New task's draft is being typed with Sandbox picked (ADR-0202). With [`MAKE_AHEAD_SETTING`] on, one
/// sandbox is made, woken and seeded with the project ahead, and the next launch from the same folder to the same
/// destination takes it. Answers at once; asked again, it keeps the one there is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct WarmArgs {
    /// the project that will go along (none: an empty folder there)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cwd: Option<String>,
    /// where it will run (a destination's name); none: the default one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub destination: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seeded {
    pub cwd: String,
    /// what `.wisp/sandbox.sh` said, when it ran (once it succeeds: a failed run runs again with the next seed)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// that run failed (it exited non-zero, or couldn't start); `setup` says how
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup_failed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DropArgs {
    /// a task: its sandboxes, its judges' and delegates'
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub task: Option<String>,
    /// a crew member: theirs and their jobs'
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub crew: Option<String>,
    /// one sandbox, by its machine
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub machine: Option<String>,
    /// one sandbox, by its grid id: one the grid holds that no machine here keeps (made elsewhere, its machine gone).
    /// Additive (2026-11-26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sandbox: Option<String>,
    /// with `sandbox`: the destination that holds it (none: the grid). Additive (2026-12-07, ADR-0192).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub destination: Option<String>,
}

/// `sandbox.keep` (inside a sandbox): a task and its folder's work, packed under `~/.sandbox/outgoing/<key>/` for the
/// computer that keeps it (ADR-0203): `task` (`runtime.pack`), `bundle` (the commits no remote has), `patch` (what
/// isn't committed, new files too).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct KeepArgs {
    /// the task there (its bare id)
    pub task: String,
}

/// What `sandbox.keep` packed, and how its folder's work goes back into a new sandbox (a seed's fields).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub key: String,
    /// the project's name (`~/code/<name>`)
    pub name: String,
    pub head: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_email: String,
    /// the bundle holds only what no remote has (a seed clones the origin first)
    #[serde(default)]
    pub thin: bool,
}

/// `sandbox.restore` (inside a sandbox): the task uploaded as part `task` under `key`, unpacked here in `cwd`, its
/// harness's conversation put back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct RestoreArgs {
    pub key: String,
    pub cwd: String,
    /// it came in chunks (on a destination of the user's own): how many, and the whole's SHA-256
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(as = "Option<u32>", optional)]
    pub parts: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub sha256: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Restored {
    pub id: String,
    /// its harness took the conversation back (else the next run hears the hand-off note)
    pub resumes: bool,
}

/// A sandbox's owner, once it's known (a crew job's sandbox, owned by the job's task once it exists).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct OwnArgs {
    pub machine: String,
    pub owner: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dropped {
    pub dropped: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Empty {}

/// A project's changes in a sandbox since it came in (`sandbox.patch`, inside), or brought back here (`sandbox.bring`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct PatchArgs {
    pub cwd: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Patch {
    pub patch: String,
    /// the project's state the patch goes up to (a tree id there): once the patch came back, `sandbox.rebase` makes it
    /// the base, so the next job's patch holds only that job's changes (empty: a sandbox from before it)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tree: String,
    /// files git calls changed or untracked there now (Done's question, what deleting it loses). Additive (2026-12-03):
    /// an older sandbox says 0 and `pushed: false`, so its changes count as unpushed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub uncommitted: u32,
    /// its HEAD is on a remote branch: the commits went up
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pushed: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if passes a reference
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// `sandbox.ofTask`: the sandboxes Mark done asks about for a task (its own, its goal's judges').
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct OfTaskArgs {
    /// the task, as the app keys it (`<peer>:<id>`) or its bare id
    pub task: String,
}

/// One sandbox a task leaves, and what deleting it loses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSandbox {
    pub machine: String,
    pub sandbox: String,
    pub name: String,
    /// `task` (its own) or `judges` (its goal's)
    pub owner: String,
    /// its link (`online`, `asleep`, …)
    pub state: String,
    /// deleting it loses work: uncommitted files, or changes never pushed. None: it couldn't be asked
    pub holds: Option<bool>,
    /// uncommitted files there, when it was asked
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommitted: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSandboxes {
    pub sandboxes: Vec<TaskSandbox>,
}

/// `sandbox.rebase` (inside a sandbox): what a project's changes are counted from is now `tree`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct RebaseArgs {
    pub cwd: String,
    pub tree: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct BringArgs {
    pub machine: String,
    /// the project's folder in the sandbox
    pub from: String,
    /// the folder here it goes into
    pub into: String,
    /// keep the changes in a file and leave `into` as it is (a lead in Plan, a job that didn't finish)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub keep: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brought {
    /// files the changes touched (0: nothing changed there)
    pub files: u32,
    /// why they couldn't go in (they clash with changes here)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// the patch, kept here when it didn't go in (a clash, or `keep`), so the work isn't lost
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
}

/// The grid's code for "you have all the sandboxes you may" (grid/sandboxes.js `SANDBOX_CAP`, in a refusal's details).
pub const CAP_CODE: &str = "sandbox_cap";

/// A full grid (it's full, or the user has all the sandboxes they may): a launch or a delegation fails at once; a crew
/// job waits and tries again (doubling to 30 minutes). Told by the grid's typed code; a grid from before it, by its
/// words. Here, not in wisp-sandbox-core, so other plugins (crew) reach it through this api.
pub fn full(e: &wisp_kernel::WireError) -> bool {
    if e.details.as_ref().and_then(|d| d.get("code")).and_then(Value::as_str) == Some(CAP_CODE) {
        return true;
    }
    let m = e.message.to_lowercase();
    m.contains("is full") || m.contains("sandboxes of yours") || m.contains("at most") || m.contains("the most this grid keeps")
}

/// One sandbox as Settings → Cloud → Sandboxes lists it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxView {
    pub machine: String,
    pub peer: String,
    pub sandbox: String,
    pub name: String,
    pub owner: Value,
    pub state: String,
    /// only the grid holds it: no machine here keeps it (made elsewhere, or its machine gone), so no peer to open; it
    /// still counts against the user's sandboxes, and Delete removes it on the grid by its id. Additive (2026-11-26).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub elsewhere: bool,
    /// the destination it runs on, and its provider (none: the grid). Additive (2026-12-07, ADR-0192).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// this grid makes sandboxes, and this computer is signed in to it
    pub enabled: bool,
    /// why not, when it doesn't
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// sign-ins every sandbox starts with (`claude`)
    pub logins: Vec<String>,
    /// env var names every sandbox gets (values never come back)
    pub env: Vec<String>,
    pub sandboxes: Vec<SandboxView>,
    /// how many the grid holds of the user's, and the most it keeps (`3 of 5`); absent from a grid that doesn't say
    /// (or can't be asked). Additive (2026-11-26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// the user's own destinations, by name (`sandbox.byoc` on). Additive (2026-12-07, ADR-0192).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub destinations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_destination: Option<String>,
}

/// A provider sandboxes can run on, and what it found here already.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderView {
    #[serde(flatten)]
    #[ts(flatten)]
    pub meta: provider::ProviderMeta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detected: Option<provider::DetectedConfig>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct Providers {
    pub providers: Vec<ProviderView>,
}

/// What an agent may do with a destination (ADR-0192 §2): any sandbox there, only when it's the default, or none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum AgentPolicy {
    Allow,
    #[default]
    DefaultOnly,
    Deny,
}

/// One of the user's destinations, as Settings → Computers → Sandboxes shows it. Never a secret's value: only which
/// secret fields are set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DestView {
    pub name: String,
    pub provider: String,
    /// the provider's label ("Docker"); its id when it isn't on now
    pub label: String,
    #[ts(type = "Record<string, unknown>")]
    pub config: BTreeMap<String, Value>,
    /// the secret fields that are set (never their values)
    pub secrets: Vec<String>,
    /// when its setup last ran to the end
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub bootstrapped_at: Option<i64>,
    pub agents: AgentPolicy,
    /// its sandboxes now, and the most it keeps
    pub active: u32,
    pub max_sandboxes: u32,
    pub max_lifetime_hours: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub default: bool,
    /// its provider isn't on now (its plugin off or gone)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub missing: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DestList {
    /// `sandbox.byoc` is on
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default: Option<String>,
    pub destinations: Vec<DestView>,
}

/// `sandbox.dest.add`: a destination by name, its non-secret config and its secret fields (kept in secrets.json).
#[derive(Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct DestAddArgs {
    /// 1–32 of `[a-z0-9-]`, starting with a letter: `docker`, `aws-work`
    pub name: String,
    pub provider: String,
    #[serde(default)]
    #[ts(type = "Record<string, unknown> | undefined", optional)]
    pub config: BTreeMap<String, Value>,
    /// its secret fields; one left out keeps what's saved, an empty one takes it out
    #[serde(default)]
    #[ts(type = "Record<string, string> | undefined", optional)]
    pub secrets: BTreeMap<String, String>,
}

impl std::fmt::Debug for DestAddArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DestAddArgs")
            .field("name", &self.name)
            .field("provider", &self.provider)
            .field("config", &self.config)
            .field("secrets", &self.secrets.keys().collect::<Vec<_>>())
            .finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct DestName {
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct DestRemoveArgs {
    pub name: String,
    /// remove it though sandboxes still run there (they're deleted first)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub force: bool,
    /// take away what its setup made there too
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub teardown: bool,
}

/// A setup's steps as they went (`sandbox.dest.setup`, `sandbox.dest.refresh`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct SetupStep {
    pub id: String,
    pub label: String,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct DestSetup {
    pub destination: DestView,
    pub steps: Vec<SetupStep>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct DestTest {
    pub destination: DestView,
    pub status: provider::ProviderStatus,
}

/// `sandbox.default`: the destination sandboxes go to when none is named (empty: none, the grid's or Docker's).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct DefaultArgs {
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub name: String,
}

/// `claude setup-token` on a pty here: its link first, then the code pasted back, then the token goes to the grid.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeSignIn {
    /// waiting (for its link), link (open it, paste the code), done, failed
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct CodeArgs {
    pub code: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct EnvArgs {
    pub key: String,
    /// empty: the variable goes
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct AgentArgs {
    pub agent: String,
}

macro_rules! command {
    ($name:ident = $id:literal : $args:ty => $out:ty $(, $ro:ident)? $(; $typed:ident)?) => {
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = { let _ = stringify!($ro); true };)?
            type Args = $args;
            $(fn args_ts() -> Option<String> {
                // `; typed`: the generated CLI's flags and --help come from the argument type (ADR-0022)
                let _ = stringify!($typed);
                Some(format!("{}{}", <$args as ::ts_rs::TS>::docs().unwrap_or_default(), <$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default())))
            })?
            type Out = $out;
        }
    };
}

command!(Launch = "sandbox.launch" : LaunchArgs => Launched; typed);
command!(Start = "sandbox.start" : StartArgs => Empty; typed);
command!(Retry = "sandbox.retry" : LaunchId => Empty; typed);
command!(Dismiss = "sandbox.dismiss" : LaunchId => Empty; typed);
// ADR-0202
command!(Warm = "sandbox.warm" : WarmArgs => Empty; typed);
command!(Place = "sandbox.place" : PlaceArgs => Placed; typed);
command!(Seed = "sandbox.seed" : SeedArgs => Seeded; typed);
command!(Drop = "sandbox.drop" : DropArgs => Dropped; typed);
command!(Own = "sandbox.own" : OwnArgs => Empty; typed);
command!(PatchCmd = "sandbox.patch" : PatchArgs => Patch, ro; typed);
command!(Rebase = "sandbox.rebase" : RebaseArgs => Empty; typed);
command!(Bring = "sandbox.bring" : BringArgs => Brought; typed);
command!(Keep = "sandbox.keep" : KeepArgs => Kept; typed);
command!(Restore = "sandbox.restore" : RestoreArgs => Restored; typed);
command!(InfoCmd = "sandbox.info" : Empty => Info, ro; typed);
command!(OfTask = "sandbox.ofTask" : OfTaskArgs => TaskSandboxes, ro; typed);
// typed: it takes nothing, so `wisp sandbox claude begin --x` is a usage error, not a 30 s sign-in run with --x as a field
command!(ClaudeBegin = "sandbox.claude.begin" : Empty => ClaudeSignIn; typed);
command!(ClaudeCode = "sandbox.claude.code" : CodeArgs => ClaudeSignIn; typed);
command!(ClaudeState = "sandbox.claude.state" : Empty => ClaudeSignIn, ro; typed);
command!(Logout = "sandbox.logout" : AgentArgs => Info; typed);
command!(Env = "sandbox.env" : EnvArgs => Info; typed);
// ADR-0192: the user's own destinations
command!(ProvidersCmd = "sandbox.providers" : Empty => Providers, ro; typed);
command!(DestListCmd = "sandbox.dest.list" : Empty => DestList, ro; typed);
command!(DestAdd = "sandbox.dest.add" : DestAddArgs => DestView; typed);
command!(DestSetupCmd = "sandbox.dest.setup" : DestName => DestSetup; typed);
command!(DestRefresh = "sandbox.dest.refresh" : DestName => DestSetup; typed);
command!(DestTestCmd = "sandbox.dest.test" : DestName => DestTest, ro; typed);
command!(DestRemove = "sandbox.dest.remove" : DestRemoveArgs => DestList; typed);
command!(DefaultCmd = "sandbox.default" : DefaultArgs => DestList; typed);

#[cfg(test)]
mod tests {
    use super::*;
    use wisp_kernel::WireError;

    /// The grid's real cap refusal (grid/sandboxes.js) is "full" by its code, and by its words from a grid before the
    /// code; before, "the most this grid keeps" matched nothing, and a crew job that met it was lost.
    #[test]
    fn a_full_grid_is_told_by_its_code_and_by_its_words() {
        let cap = "You have 10 sandboxes, the most this grid keeps. Free one in Settings → Computers → Sandboxes first.";
        assert!(full(&WireError::invalid(cap)));
        assert!(full(&WireError::invalid("no").with_details(serde_json::json!({ "code": CAP_CODE, "have": 10, "max": 10 }))));
        assert!(full(&WireError::invalid("This grid is full right now. Try again in a few minutes.")));
        assert!(full(&WireError::invalid("You have 5 sandboxes of yours already: at most 5.")));
        assert!(!full(&WireError::invalid("Sign in first.")));
        assert!(!full(&WireError::invalid("Sign in first.").with_details(serde_json::json!({ "code": "other" }))));
    }
}
