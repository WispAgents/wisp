//! A whole task, packed to go to another wisp and unpacked there (ADR-0203): a sandbox task kept here when its sandbox
//! goes, and sent into a new sandbox when a follow-up reopens it. wisp's own plumbing between two wisps.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::model::{Session, Turn};

/// `runtime.pack`: the task to pack.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct PackArgs {
    pub id: String,
}

/// A task as one value: its row (with its queue), its turns, its event log and its harness's own conversation log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "runtime/")]
pub struct TaskPack {
    pub session: Session,
    pub turns: Vec<Turn>,
    /// the event rows, oldest first: `{session_id, seq, turn_id, t, kind, body, v}` (no row id: the store gives one)
    #[ts(type = "unknown[]")]
    pub events: Vec<Value>,
    /// the harness's conversation log (`harness.sessions@1` `raw` of the task's resume id), base64; none when the
    /// harness keeps none it can give
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation: Option<String>,
    /// the turns an "Edit from here" took out (ADR-0256): `{id, session_id, batch, idx, started_at, body}`. Additive (2026-12-26).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(type = "unknown[]", optional)]
    pub removed: Vec<Value>,
}

/// `runtime.unpack`: a packed task written here under its own id (one already here is replaced whole).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "runtime/")]
pub struct UnpackArgs {
    pub pack: TaskPack,
    /// its folder here (a new sandbox's seeded project); none: as packed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cwd: Option<String>,
    /// slots set on the task (`{"wisp.sandbox": {...}}`); a `null` one is taken off
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    #[ts(type = "Record<string, unknown>", optional)]
    pub ext: serde_json::Map<String, Value>,
    /// put the conversation log back for the harness, so its next run resumes it; one that can't come back clears the
    /// resume id and marks the turns moved (`where`), so the next run hears the hand-off note instead
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub restore: bool,
    /// where the turns ran, for the hand-off note ("a sandbox")
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub moved_from: String,
}

/// What `runtime.unpack` did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "runtime/")]
pub struct Unpacked {
    pub id: String,
    /// the harness took the conversation back: the next run resumes it
    pub resumes: bool,
}
