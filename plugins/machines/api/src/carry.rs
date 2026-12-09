//! A delegate on another machine (ADR-0059): the lead's work carried there into a copy under that wisp's own folder
//! (never the user's checkout there), and the copy's changes brought back into the lead's folder here.
//!
//! - `machines.carry` (here): the lead's folder packed (a bundle of its branch and its uncommitted changes) and sent
//!   over the machine's link; the machine takes it in (`machines.takeIn`) and says where the copy is.
//! - `machines.bring` (here): what changed in that copy since it came in (`machines.changes`, there), applied to the
//!   lead's folder; a patch that clashes is kept in a file and nothing here moves.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The biggest bundle sent (v1 relay `MAX_PATCH`); a far side's upload route takes a little more.
pub const MAX_CARRY: usize = 256 * 1024 * 1024;

/// The biggest chunk a chunked upload sends, and the smallest (ADR-0192 §3.4): a proxy in front of the far side
/// (Cloudflare 100 MB, Cloud Run 32 MiB) refuses one big body, and too many tiny ones would be slow.
pub const MAX_CHUNK: usize = 64 * 1024 * 1024;
pub const MIN_CHUNK: usize = 1024 * 1024;
/// What a sandbox-http machine is sent in (ADR-0192 §3.4).
pub const SANDBOX_CHUNK: usize = 16 * 1024 * 1024;

/// `machines.send` (ADR-0060): the folder `cwd` here packed (as `machines.carry` packs it) and uploaded raw to
/// `/api<to>/<key>/bundle` and `/api<to>/<key>/patch` on machine `id`; nothing is taken in there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SendArgs {
    pub id: String,
    /// a git repo with a commit
    pub cwd: String,
    /// names the upload there (letters, digits, `-`, `_`)
    pub key: String,
    /// the far side's upload route, under `/api` (plain segments: `/sandbox/seed`)
    pub to: String,
    /// every ref in the bundle (a sandbox's project), not only HEAD and its branch
    #[serde(default)]
    pub all: bool,
    /// send each part as numbered chunks of at most this many bytes (`/api<to>/<key>/<part>/<index>`), clamped to
    /// [`MIN_CHUNK`]..[`MAX_CHUNK`]; none: each part in one request (ADR-0192 §3.4)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub chunk_bytes: Option<usize>,
    /// only the commits the folder's origin doesn't have, so the other side clones the origin and adds them; a folder
    /// with no origin sends everything as before
    #[serde(default)]
    pub thin: bool,
    /// pack now and keep it under the key without uploading it (the machine may not exist yet); the next send with
    /// that key uploads it without packing again, so a sandbox's project is packed while the sandbox starts
    #[serde(default)]
    pub prepare: bool,
}

/// What the far side needs to take the upload in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    /// the key it went under (as the far side's route cuts it to one segment)
    pub key: String,
    /// the commit the folder is on
    pub head: String,
    /// its branch (empty: a detached HEAD)
    pub branch: String,
    /// its `origin` remote (empty: none)
    pub origin: String,
    pub author_name: String,
    pub author_email: String,
    /// the bundle holds only what `origin` doesn't have (empty when it has it all): clone the origin, then fetch it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thin: bool,
    /// a chunked send: how many chunks each part went in, and each part's SHA-256 (hex) for the far side to check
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
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if hands a reference
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A delegate's work on another machine, taken back from here: lead `lead`'s delegate on machine `id` goes, its task
/// there and every copy of that lead's there. A machine that can't be reached keeps it for the sweep.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UncarryArgs {
    pub id: String,
    /// the lead task here (its copies there are `copies/<lead>-<member>`)
    pub lead: String,
    /// the delegate's task there (empty: only the copies)
    #[serde(default)]
    pub task: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Uncarried {
    /// false: the machine didn't answer; the sweep tries again
    pub done: bool,
}

/// `machines.dropCopies` (on the machine): every copy and upload a lead's delegates got here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DropCopiesArgs {
    pub lead: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DroppedCopies {
    pub copies: u32,
}

/// `machines.carry`: the lead's folder here, copied onto machine `id` for `key` (the lead and its member).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CarryArgs {
    /// the machine (its local handle)
    pub id: String,
    /// the lead's folder here: a git repo with a commit
    pub cwd: String,
    /// whose copy: one per lead and member, the same folder there each time (letters, digits, `-`, `_`)
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Carried {
    /// the copy's folder on the machine
    pub cwd: String,
    /// the machine's name, as the user named it ("says where")
    pub machine: String,
}

/// `machines.takeIn` (on the machine, called over the link after the upload): the carried work into its copy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TakeInArgs {
    pub key: String,
    /// the project's folder name (the copy is `<wisp>/plugins/wisp.machines/copies/<key>/<name>`)
    pub name: String,
    /// the commit the lead's folder is on (the bundle has it)
    pub head: String,
    /// the branch the lead is on (empty: a detached HEAD, the copy's branch is `wisp/delegate`)
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_email: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TakenIn {
    pub cwd: String,
}

/// `machines.changes` (on the machine): what changed in a carried copy since it came in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangesArgs {
    pub cwd: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Changes {
    /// one binary diff, new files too (empty: nothing changed)
    pub patch: String,
}

/// `machines.bring`: a copy's changes on machine `id`, into the lead's folder here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BringArgs {
    pub id: String,
    /// the copy's folder there (`Carried.cwd`)
    pub from: String,
    /// the lead's folder here
    pub into: String,
    /// keep the changes in a file and leave `into` as it is (a lead in Plan, a job that didn't finish)
    #[serde(default)]
    pub keep: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Brought {
    /// files the changes touched (0: nothing changed there)
    pub files: u32,
    /// why they didn't go in (they clash with changes made here meanwhile)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// the patch kept here when it didn't go in, so the work isn't lost
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kept: Option<String>,
}
