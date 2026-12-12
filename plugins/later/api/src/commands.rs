//! wisp.later's commands. Each id is also its permission (`later.add` → `later:add`). Bodies are v1's
//! (routes/sessions.js `/sessions/:id/later`, routes/automations.js `/later`, routes/internal.js
//! `/internal/later`) plus the task id, so the HTTP adapters stay thin.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use wisp_kernel::Command;

use crate::model::{ForLater, LaterEntry, LaterHeld, LimitRef, Plan, PlanKind};

macro_rules! command {
    ($(#[$m:meta])* $name:ident = $id:literal : $args:ty => $out:ty $(, $ro:ident)?) => {
        $(#[$m])*
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = { let _ = stringify!($ro); true };)?
            type Args = $args;
            fn args_ts() -> Option<String> {
                Some(format!("{}{}", <$args as ::ts_rs::TS>::docs().unwrap_or_default(), <$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default())))
            }
            type Out = $out;
        }
    };
}

/// When: `at` (ms since the epoch, or an ISO time) or `in` (minutes from now).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct When {
    /// when: a date and time (2026-12-01T09:00:00Z), a clock time (15:00), or ms since the epoch
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number | string")]
    pub at: Option<Value>,
    /// or in this many minutes from now (or 30s, 10m, 2h, 1d)
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    #[ts(rename = "in", optional, type = "number | string")]
    pub in_min: Option<Value>,
}

impl When {
    /// A time was given (an edit without one keeps the time it had).
    pub fn given(&self) -> bool {
        self.at.as_ref().is_some_and(|v| !v.is_null()) || self.in_min.as_ref().is_some_and(|v| !v.is_null())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "later/")]
pub struct SessionArgs {
    pub session_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct IdArgs {
    /// the plan's id, as wisp later plans prints it
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct Empty {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct Okay {
    pub ok: bool,
}

/// `later.add`: a follow-up (or, with `remind`, a reminder) on a task. `by` defaults to 'user'.
/// `goal` and `limit` are kept only for `by: 'wisp'` (a goal round, the carry-on at a limit).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "later/")]
pub struct AddArgs {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(flatten)]
    #[ts(flatten)]
    pub when: When,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub remind: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, type = "Array<unknown>")]
    pub attachments: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub goal: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub held: Option<LaterHeld>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<LimitRef>,
    /// what the agent waits on, in its words ("CI on #1502", `resume_later`'s `waitingOn`): its check-ins' title on
    /// the task page. Additive (2026-12-12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub waiting_on: Option<String>,
}

/// `later.edit`: another time or text; `now: true` sends it now (Send now); item `reminder` snoozes
/// the reminder that came due.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "later/")]
pub struct EditArgs {
    pub session_id: String,
    pub item: String,
    #[serde(flatten)]
    #[ts(flatten)]
    pub when: When,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub now: bool,
}

/// What an edit came to: the entry, a reminder snoozed back into a plan, or what sending it did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export, export_to = "later/")]
pub enum Edited {
    Entry(LaterEntry),
    Plan(Plan),
    Sent(#[ts(type = "Record<string, unknown>")] Value),
}

/// `later.cancel`: `goal_round` takes back the goal round waiting on the task (wisp.goal's own).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "later/")]
pub struct CancelArgs {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub goal_round: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct Cancelled {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entry: Option<LaterEntry>,
    /// every entry it took (`entry` is the first): a task's whole schedule went and one was named (QA round 60).
    /// Additive (2026-12-01).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<LaterEntry>>", optional)]
    pub entries: Vec<LaterEntry>,
}

/// A task saved For later, or taken out: `forLater` true (or the time it was saved, for Undo) parks it, false
/// unparks it; a `state` (Mark done, Reopen) or Archive takes it out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "later/")]
pub struct ParkArgs {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "boolean | number")]
    pub for_later: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub by: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "later/")]
pub struct Parked {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub for_later: Option<ForLater>,
}

/// Plan a new task, or a reminder, for later: a task starts at `--at` (or `--in` minutes), once the task `--after`
/// names is marked done (Done, not only finished: a task in review waits for you), or waits in Drafts (`--draft`); a reminder says `--text` then. `wisp "…"` itself always starts now:
/// in the app, Start later plans it; here, `wisp later plan --kind task --prompt "fix the flaky test" --in 30`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct PlanArgs {
    /// task (a new task starts then) or reminder (you're reminded then)
    #[ts(type = "\"task\" | \"reminder\"")]
    pub kind: PlanKind,
    #[serde(flatten)]
    #[ts(flatten)]
    pub when: When,
    /// no time: the task waits in Drafts until you start it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub draft: bool,
    /// start once this task (its id) is marked done, instead of at a time (one that finished waits in review until you
    /// mark it done: Mark done, or `wisp runtime set-state <id> --state done`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "string | { id: string }")]
    pub after: Option<Value>,
    /// the task to start, as New task sends it: its prompt, folder, agent, model and mode
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "Record<string, unknown>")]
    pub body: Option<Value>,
    /// the task's prompt, when no `body` is given (audit H9: the only way was a JSON body). Additive (2026-11-20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt: Option<String>,
    /// the folder that task runs in, with `prompt`. Additive (2026-11-20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// a reminder's words
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// the task a reminder is about (its id, and title)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "{ id: string, title?: string }")]
    pub from: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct EditPlanArgs {
    pub id: String,
    #[serde(flatten)]
    #[ts(flatten)]
    pub when: When,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub now: bool,
}

/// The task a plan started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct Started {
    pub session: StartedRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct StartedRef {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export, export_to = "later/")]
pub enum PlanEdited {
    Started(Started),
    Plan(Box<Plan>),
}

/// `later.waitAtLimit` (v1 runner.waitAtLimit): at a usage limit with Settings → Wait for the reset on
/// (the caller checks the setting), the task carries on once the window resets. `agent`: the harness of
/// the run that hit it. `None` back: it asks the user (the limit card), as before.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "later/")]
pub struct WaitAtLimitArgs {
    pub session_id: String,
    #[ts(type = "number")]
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct NextAt {
    #[ts(type = "number | null")]
    pub at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct Ticked {
    pub fired: u32,
}

/// `later.agent.schedule`: the `resume_later` MCP tool (v1 POST /internal/later).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct ScheduleArgs {
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub minutes: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cancel: Option<String>,
    /// what it waits on, a few words ("CI on #1502"): its check-ins' title on the task page. Additive (2026-12-12).
    #[serde(default, rename = "waitingOn", skip_serializing_if = "Option::is_none")]
    #[ts(optional, rename = "waitingOn")]
    pub waiting_on: Option<String>,
}

/// What the agent reads back: `text`, or `error` (the route maps it to 400/403/404 as v1 did).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct ScheduleOut {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

command!(Add = "later.add": AddArgs => LaterEntry);
command!(Edit = "later.edit": EditArgs => Edited);
command!(Cancel = "later.cancel": CancelArgs => Cancelled);
command!(
    /// Mark done: the agent's and wisp's wake-ups go, the user's stay.
    Done = "later.done": SessionArgs => Empty
);
command!(Park = "later.park": ParkArgs => Parked);
command!(List = "later.list": SessionArgs => Vec<LaterEntry>, read_only);
command!(Plans = "later.plans": Empty => Vec<Plan>, read_only);
command!(MakePlan = "later.plan": PlanArgs => Plan);
command!(GetPlan = "later.getPlan": IdArgs => Plan, read_only);
command!(EditPlan = "later.editPlan": EditPlanArgs => PlanEdited);
command!(CancelPlan = "later.cancelPlan": IdArgs => Okay);
command!(WaitAtLimit = "later.waitAtLimit": WaitAtLimitArgs => Option<LaterEntry>);
command!(NextAtOf = "later.nextAt": Empty => NextAt, read_only);
command!(Tick = "later.tick": Empty => Ticked);
command!(AgentSchedule = "later.agent.schedule": ScheduleArgs => ScheduleOut);

/// The user's IANA time zone (the client's, sent with settings): what times are written in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "later/")]
pub struct ZoneArgs {
    pub zone: String,
}

command!(Zone = "later.zone": ZoneArgs => ZoneArgs);
