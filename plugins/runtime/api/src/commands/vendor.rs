//! A vendor not answering (ADR-0168, TRY-39): `runtime.vendorDown` lists the harnesses failing the same way on
//! several tasks (the model at capacity, the vendor's 5xx, the account turned away), and `runtime.moveStuck` hands
//! every task stuck on one of them to a harness on another vendor, each through the same follow-up Continue on… sends
//! (ADR-0125). Only when the user asks: wisp never moves a task by itself, and never to the same vendor.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::RunPick;
use crate::SessionId;

/// `runtime.vendorDown`: nothing to ask.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct VendorDownArgs {}

/// One harness that isn't answering.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "runtime/")]
pub struct OutageView {
    pub agent: String,
    /// the harness's name ("Codex")
    pub name: String,
    /// what most of its tasks say: `capacity` | `server` | `auth`
    pub class: String,
    /// the stuck tasks, oldest first
    pub tasks: Vec<SessionId>,
    /// the first and the latest failure in the window (ms)
    #[ts(type = "number")]
    pub since: i64,
    #[ts(type = "number")]
    pub last: i64,
}

/// Every harness that isn't answering, the most stuck tasks first. Empty while Settings → Vendor down is off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct VendorDownView {
    pub outages: Vec<OutageView>,
}

/// `runtime.moveStuck`: hand the tasks stuck on `agent` to `to` (another vendor's harness, its model pinned or its
/// default), each carrying its latest turn (Continue on…'s `summary`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct MoveStuckArgs {
    /// the harness that isn't answering
    pub agent: String,
    pub to: RunPick,
    /// only these of its stuck tasks; absent: every one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ids: Option<Vec<SessionId>>,
    /// you said yes to going past Ask near the limit's line on `to`'s plan. Additive (2026-12-22).
    #[serde(default, alias = "confirmLimit", skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub confirm_limit: bool,
}

/// One task left where it was, and why.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct MoveSkipped {
    pub id: SessionId,
    pub why: String,
    /// `to`'s plan is past Ask near the limit's line: `confirm_limit` moves it all the same. Additive (2026-12-22).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub held: bool,
}

/// What moved and what didn't.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct MovedStuck {
    pub moved: Vec<SessionId>,
    pub skipped: Vec<MoveSkipped>,
}
