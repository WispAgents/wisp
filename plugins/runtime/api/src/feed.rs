//! The chat feed's items (ADR-0221): what a turn's event log means, one item per thing the agent said or did, each
//! with a status it only moves forward. Derived from the steps by `wisp_runtime_core::feed::Reducer`; never stored.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::{FullOutput, Tone, ToolKind};

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "runtime/")]
pub enum ItemKind {
    /// the agent's prose (its commentary, or the answer)
    Text,
    Thinking,
    Tool,
    /// a subagent: the harness's own (its call) or wisp's hand-off to delegate tasks
    Subagent,
    /// the agent asked you something, or you answered it
    Ask,
    /// a call wisp refused (a guard rule)
    Blocked,
    /// an error that names no call of the turn
    Error,
    Notice,
}

impl ItemKind {
    /// An action the agent took: a call or a subagent (what "58 actions" counts).
    pub const fn is_call(self) -> bool {
        matches!(self, Self::Tool | Self::Subagent)
    }
}

/// Where an item stands. Monotonic: `Streaming | Running` → `Done` → `Failed`; `Interrupted` only from `Streaming` or
/// `Running`. A terminal item never reopens; the reducer lets a call's real end, arriving after its turn was cut,
/// replace `Interrupted` (a guess) with `Done` or `Failed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "runtime/")]
pub enum ItemStatus {
    /// its text is arriving as live frames (ADR-0221 §2)
    Streaming,
    Running,
    Done,
    Failed,
    /// its turn ended (stopped or failed) before it did
    Interrupted,
}

impl ItemStatus {
    /// Its place in the merge order; `Interrupted` sits with `Done` (a terminal state reached only from open).
    const fn rank(self) -> u8 {
        match self {
            Self::Streaming => 0,
            Self::Running => 1,
            Self::Done | Self::Interrupted => 2,
            Self::Failed => 3,
        }
    }

    /// Still open: nothing has ended it yet.
    pub const fn open(self) -> bool {
        matches!(self, Self::Streaming | Self::Running)
    }

    /// The status after `next` arrives: never backwards, `Interrupted` only from open, nothing out of `Failed` or
    /// `Interrupted`.
    #[must_use]
    pub const fn merge(self, next: Self) -> Self {
        match (self, next) {
            (Self::Failed | Self::Interrupted, _) => self,
            (_, Self::Interrupted) if !self.open() => self,
            _ if next.rank() >= self.rank() => next,
            _ => self,
        }
    }
}

/// Who ran a subagent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "runtime/")]
pub enum Via {
    /// the harness's own subagent (Claude Code's Task tool): its steps name its call as `parent`
    Harness,
    /// wisp's hand-off to delegate tasks ("Delegated to …"): its children are those tasks
    Wisp,
}

/// What a call printed, or its error: the step that carried it (what Reveal and Show all ask for).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct ItemOut {
    pub text: String,
    pub seq: u64,
    /// the call read a .env file: the text left the server masked (ADR-0050)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub env: bool,
    /// its whole text, when `text` is its start and end
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub full: Option<FullOutput>,
}

/// One item of a turn's feed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct Item {
    /// the `seq` of the step that opened it: stable everywhere
    pub id: u64,
    pub kind: ItemKind,
    pub status: ItemStatus,
    /// when it opened (ms)
    pub t: i64,
    /// when it ended, when something ended it (ms)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end: Option<i64>,
    /// a call's action kind (read, run, edit, …): the normalised detail every frontend switches on
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tool: Option<ToolKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    /// the whole title when `label` was cut
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// a command line, a query, a URL
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<String>,
    /// the harness's call id
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub call: Option<String>,
    /// the call id of the harness subagent it ran inside
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent: Option<String>,
    /// a subagent's runner
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub via: Option<Via>,
    /// prose, a thought, a notice's words
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// what a call printed, or its error
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub out: Option<ItemOut>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tone: Option<Tone>,
}

impl Item {
    /// A bare item: `id`, `kind`, `status` and `t`, nothing else.
    pub const fn new(id: u64, kind: ItemKind, status: ItemStatus, t: i64) -> Self {
        Self {
            id,
            kind,
            status,
            t,
            end: None,
            tool: None,
            label: None,
            title: None,
            detail: None,
            file: None,
            call: None,
            parent: None,
            via: None,
            text: None,
            out: None,
            tone: None,
        }
    }
}

/// How much of the work a feed shows (ADR-0221 §3, Settings → Chat → Feed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "runtime/")]
pub enum Density {
    /// the answer first: the work between two messages is one line of counts, a finished turn folds it into one
    /// "Worked…" line (mock A)
    #[default]
    Quiet,
    /// every command and edit on its own row, reads and searches grouped, nothing folded (mock B)
    Detailed,
}

/// What a projection is asked for, besides the items.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct Prefs {
    #[serde(default)]
    pub density: Density,
    /// a finished turn keeps its thoughts as rows (Settings → Chat → Show thinking); a running one always shows them
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub thinking: bool,
    /// the items the reader opened in this turn: a turn with one never folds under them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<u64>>")]
    pub opened: Vec<u64>,
}

/// What a row draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "runtime/")]
pub enum RowKind {
    /// the agent's prose while it works, or a finished turn's commentary when nothing folds
    Prose,
    /// a finished, folded turn's prose after its last call
    Answer,
    /// one line, "Thinking 12s", that opens to the thought
    Thinking,
    /// calls in a row (reads, searches; commands too when Quiet): one line of counts, the newest named
    Group,
    /// one call on its own: a command (Detailed), an edit, anything that failed or was cut
    Tool,
    /// a folded turn's edits, one line ("Edited 3 files")
    Edits,
    /// a subagent: its own rows one level deep in `children`
    Subagent,
    Ask,
    Blocked,
    Error,
    Notice,
    /// a finished turn's work and commentary, folded into one line ("Worked 21m · 58 actions")
    Worked,
    /// a running turn's last line: what it does now, its count and time (Quiet)
    Now,
}

/// How many calls of one kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct Count {
    pub tool: ToolKind,
    pub n: u32,
}

/// One row of a feed: what every frontend draws, the same from the same items (ADR-0221 §3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct Row {
    /// the id of its first item, so a row that grows (a call that becomes a group) keeps its key; `worked`: its first
    /// folded item's; `0` for `now` and a `worked` that folds nothing
    pub id: u64,
    pub kind: RowKind,
    /// open while any of its items is; `interrupted` when its turn was cut; `failed` when one of its items failed and
    /// shows on it
    pub status: ItemStatus,
    /// its items, oldest first (`now`: the newest call)
    pub items: Vec<u64>,
    /// its calls by kind, in the order each kind first came (`group`, `edits`, `worked`, `now`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Count>>")]
    pub counts: Vec<Count>,
    /// how many of its calls failed (`worked`)
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(optional, as = "Option<u32>")]
    pub failed: u32,
    /// when it began (ms)
    pub t: i64,
    /// when it ended (ms): a thought's end is the next item's start
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end: Option<i64>,
    /// a subagent's own rows
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Row>>")]
    pub children: Vec<Row>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_zero(n: &u32) -> bool {
    *n == 0
}
