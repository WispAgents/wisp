//! wisp-pad-api: the contract of `wisp.pad` (ADR-0278). A project's Pad is a list of lines in markdown: thoughts, notes
//! and things to do, in your order, with parts under a line. A line runs as a task and says where that task stands.
//! Agents only propose: what they suggest waits for you, and nothing they answer changes a line by itself.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;

pub const PLUGIN: &str = "wisp.pad";
pub const PERM_READ: &str = "pad:read";
pub const PERM_WRITE: &str = "pad:write";
/// What an agent may do: put a suggestion beside your lines.
pub const PERM_SUGGEST: &str = "pad:suggest";
/// Every project's lines are published here.
pub const TOPIC: &str = "plugin:wisp.pad:lines";
/// The kind of a line's row on the topic.
pub const KIND: &str = "pad_line";
/// Shows the Pad in the sidebar.
pub const SETTING_SHOW: &str = "pad.show";

/// How far a line can be indented.
pub const DEPTH: u8 = 3;
/// The most one line holds, in characters.
pub const TEXT_MAX: usize = 20_000;
/// The most lines one project keeps.
pub const LINES_MAX: usize = 2_000;

/// A line of the Pad.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Line {
    /// '' for a new line that goes last: the wisp gives it one
    #[serde(default)]
    pub id: String,
    /// the project's folder; '' for no project
    #[serde(default)]
    pub project: String,
    /// its place among the project's lines, lowest first
    #[serde(default)]
    pub ord: f64,
    /// markdown, as it was typed; it may hold line breaks
    pub text: String,
    /// 0..3: it is a part of the nearest line above with a lower one
    #[serde(default)]
    pub depth: u8,
    /// only a thought: never offered to run
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub note: bool,
    /// the task it runs as
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub done: Option<Done>,
    /// an agent suggests it, and you haven't kept it yet
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<Source>,
    /// pictures and files kept with it, sent along when it runs
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<File>>", optional)]
    pub files: Vec<File>,
    /// when it was written
    #[serde(default)]
    #[ts(type = "number")]
    pub at: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "pad/")]
pub enum By {
    #[default]
    You,
    /// its task's pull request was merged
    Task,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Done {
    pub by: By,
    #[ts(type = "number")]
    pub at: i64,
    /// the pull request that finished it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub pr: Option<i64>,
}

/// The task whose agent suggested a line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Source {
    pub task: String,
    pub title: String,
}

/// An upload kept with a line, as `runtime.create` takes one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct File {
    pub id: String,
    pub name: String,
    pub mime: String,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct ListArgs {
    /// one project's lines; every project's without it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub project: Option<String>,
}

/// Lines as they should be from now on, and the ones that go.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct PutArgs {
    #[serde(default)]
    pub lines: Vec<Line>,
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "pad/")]
pub struct Ack {
    pub ok: bool,
}

/// Which agent works or answers; the one wisp would pick without it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Pick {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<String>,
    /// 'plan', 'edits' or 'auto'
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct RunArgs {
    pub ids: Vec<String>,
    /// one task for all of them, instead of one each
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub together: bool,
    #[serde(default)]
    pub pick: Pick,
}

/// A line and the task it runs as now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Ran {
    pub line: String,
    pub task: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct SendArgs {
    pub id: String,
    /// the task it goes to as a follow-up
    pub to: String,
}

/// What an agent is asked about words of a line. It reads the project and changes nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "pad/")]
pub enum Question {
    /// your own question, in `q`
    #[default]
    Ask,
    /// into parts that can each be a task: `parts`
    Split,
    /// the same words, clearer: `text`
    Clear,
    /// is it already in the code?
    Done,
    /// which files would it change?
    Touch,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct AskArgs {
    pub project: String,
    /// the words it's about
    pub text: String,
    pub what: Question,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub q: Option<String>,
    #[serde(default)]
    pub pick: Pick,
    /// your own id for it: `runtime.quickCancel` with it stops it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Answer {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub parts: Vec<String>,
}

/// Where a pasted line would go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "pad/")]
pub enum Goes {
    /// a task of its own
    #[default]
    New,
    /// a follow-up to `task`
    Task,
    /// you have it already: `line`
    Same,
    /// it was done by `task`
    Merged,
    /// only a thought
    Note,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct SortArgs {
    pub ids: Vec<String>,
    #[serde(default)]
    pub pick: Pick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Sorted {
    pub id: String,
    pub goes: Goes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub line: Option<String>,
    /// that task's or line's own words, and its pull request
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub pr: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct SuggestArgs {
    /// the task whose agent suggests it
    pub task: String,
    pub texts: Vec<String>,
}

macro_rules! command {
    ($ty:ident, $id:literal, $perm:expr, $ro:literal, $args:ty, $out:ty) => {
        #[derive(Debug)]
        pub struct $ty;
        impl Command for $ty {
            const ID: &'static str = $id;
            const PERMISSION: Option<&'static str> = Some($perm);
            const READ_ONLY: bool = $ro;
            type Args = $args;
            type Out = $out;
            fn args_ts() -> Option<String> {
                Some(<$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default()))
            }
        }
    };
}

command!(ListCmd, "pad.list", PERM_READ, true, ListArgs, Vec<Line>);
command!(PutCmd, "pad.put", PERM_WRITE, false, PutArgs, Ack);
command!(RunCmd, "pad.run", PERM_WRITE, false, RunArgs, Vec<Ran>);
command!(SendCmd, "pad.send", PERM_WRITE, false, SendArgs, Ran);
command!(AskCmd, "pad.ask", PERM_WRITE, false, AskArgs, Answer);
command!(SortCmd, "pad.sort", PERM_WRITE, false, SortArgs, Vec<Sorted>);
command!(SuggestCmd, "pad.suggest", PERM_SUGGEST, false, SuggestArgs, Vec<Line>);
