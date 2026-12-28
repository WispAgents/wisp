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

/// Puts Listen on the Pad (ADR-0299).
pub const SETTING_LISTEN: &str = "pad.listen";
/// Offers to listen when another app is on a call.
pub const SETTING_OFFER: &str = "pad.offer";

/// The most `pad.hear` takes at once, how long one note listens, and the most one thing said holds, in characters.
pub const HEAR_MAX: usize = 500;
pub const LISTEN_MAX_MS: i64 = 12 * 3_600_000;
pub const SAID_TEXT_MAX: usize = 8_000;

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
    /// it was spoken, not typed: a voice note or a meeting note. Only the wisp writes it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub heard: Option<Heard>,
    /// when it was written
    #[serde(default)]
    #[ts(type = "number")]
    pub at: i64,
}

/// What a note listens to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "pad/")]
pub enum Hears {
    /// your microphone
    #[default]
    Voice,
    /// your microphone and what the computer plays: a call in any app
    Meeting,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "pad/")]
pub enum Stage {
    #[default]
    Listening,
    /// an agent reads what was said
    Reading,
    Ready,
    /// it couldn't be read (`why`): what was said is kept
    Unread,
}

/// Who said it: the microphone's side, or the call's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "pad/")]
pub enum Who {
    #[default]
    You,
    Them,
}

/// A line that was spoken: what an agent made of it. What was said is read with `pad.said`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Heard {
    pub hears: Hears,
    pub stage: Stage,
    /// how long it listened, in ms
    #[serde(default)]
    #[ts(type = "number")]
    pub ms: i64,
    /// what it came to, in a sentence or two
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub about: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub decided: Vec<String>,
    /// what was said is to do. Nothing of it runs or is a line before you say so
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Todo>>", optional)]
    pub todo: Vec<Todo>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Todo {
    pub text: String,
    pub who: Who,
    /// when it was said, in ms from the note's start
    #[ts(type = "number")]
    pub at: i64,
    /// you kept it as a line, or dropped it: the one thing here a client may change
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub taken: bool,
}

/// One thing that was said, `at` to `to` in ms from the note's start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct Said {
    #[ts(type = "number")]
    pub at: i64,
    #[ts(type = "number")]
    pub to: i64,
    pub who: Who,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct ListenArgs {
    /// the new line's id
    pub id: String,
    #[serde(default)]
    pub project: String,
    pub hears: Hears,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct HearArgs {
    pub id: String,
    /// what was said since the last time; nothing says only that it still listens
    #[serde(default)]
    pub said: Vec<Said>,
    /// how long it has listened, in ms
    #[ts(type = "number")]
    pub ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct HeardArgs {
    pub id: String,
    #[serde(default)]
    pub pick: Pick,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct SaidArgs {
    pub id: String,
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
    /// a note that was heard, as one task of its own with all that was said; without it only its parts run
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub whole: bool,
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
    /// the message to send everyone who was there, from a note that was heard
    Message,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "pad/")]
pub struct AskArgs {
    pub project: String,
    /// the words it's about
    pub text: String,
    pub what: Question,
    /// the note it's about, by its line: what was said there goes along
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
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
command!(ListenCmd, "pad.listen", PERM_WRITE, false, ListenArgs, Line);
command!(HearCmd, "pad.hear", PERM_WRITE, false, HearArgs, Ack);
command!(HeardCmd, "pad.heard", PERM_WRITE, false, HeardArgs, Ack);
command!(SaidCmd, "pad.said", PERM_READ, true, SaidArgs, Vec<Said>);
command!(SuggestCmd, "pad.suggest", PERM_SUGGEST, false, SuggestArgs, Vec<Line>);
