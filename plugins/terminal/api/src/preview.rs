//! Design mode's preview (ADR-0182): what an agent may do to the task's preview (`wisp_preview`), the page's address
//! a task's preview shows when the app isn't one wisp runs (`terminal.preview.attach`: a server the agent started, a
//! My Stuff app), and what the task's row carries so every open page follows (`ext["wisp.terminal"].preview`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;

/// The switch for Design mode (off by default, D-0023): the Design button, the preview's tools and `wisp_preview`.
pub const DESIGN_SETTING: &str = "terminal.design";

/// A page size the preview shows the app at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct Viewport {
    /// CSS pixels; 0: as wide as the preview is (responsive)
    pub width: u32,
    /// CSS pixels; 0: as tall as the preview is
    pub height: u32,
}

/// What the agent asked the user to look at (`wisp_preview` `open`): a card over the reply box with Open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct PreviewSuggest {
    /// bumps with each ask, so a card dismissed for one ask shows again for the next
    #[ts(type = "number")]
    pub seq: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// the user opened it, said not now, or wrote back: no app shows this ask again, on any of their devices
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub answered: bool,
}

/// The task's preview as its agent (or a My Stuff app) left it, on the task's row: every page showing the preview
/// follows a change of `seq` (the path, the size), and a change of `reload` reloads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct PreviewState {
    /// bumps with every change the pages should follow (path or size)
    #[ts(type = "number")]
    pub seq: u64,
    /// the page to show, from the app's root (`/pricing?tab=2`); empty: where the page is
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub viewport: Option<Viewport>,
    /// bumps with every reload asked for
    #[serde(default)]
    #[ts(type = "number")]
    pub reload: u64,
    /// bumps when the pages should go to `path` (the agent's `go` and `open`, an attach): a change of size alone
    /// (`seq`) leaves the page where the user took it
    #[serde(default)]
    #[ts(type = "number")]
    pub go: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub suggest: Option<PreviewSuggest>,
    /// the preview shows a server already running on this port (one the agent started, a My Stuff app), not an app
    /// wisp runs for the task
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attached: Option<u16>,
    /// what's attached, for the preview's bar ("Standup board" for a My Stuff app)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// what's attached is this My Stuff app (its id): notes on it tell the agent to save it with `wisp_save id=`
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stuff: String,
}

/// What the agent asks of its own task's preview in Design mode: status, open, go, reload, size, logs, run, stop or attach.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct AgentPreviewArgs {
    pub session: String,
    /// `status` (default), `open`, `go`, `reload`, `size`, `logs`, `run`, `stop` or `attach`
    #[serde(default)]
    pub action: String,
    /// `open`, `go`: the page (`/pricing`), or a full local address (`http://localhost:5173/pricing`: shown through
    /// the preview, attached to that port when it isn't the app's)
    #[serde(default)]
    pub path: String,
    /// `open`: one line saying what to look at
    #[serde(default)]
    pub note: String,
    /// `size`, `open`: `desktop`, `laptop`, `tablet`, `phone`, `full`, or `<width>x<height>`
    #[serde(default)]
    pub size: String,
    /// `run`: the command (default: the folder's, as Preview guesses it)
    #[serde(default)]
    pub command: String,
    /// `attach`: the port of a server already running on this computer
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub port: Option<u16>,
    /// `logs`: `error` (errors and failed requests only, the default) or `all`
    #[serde(default)]
    pub level: String,
}

/// What the agent reads back: `{ text }`, or `{ error }` for a refusal it can act on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct AgentText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

/// Show a server already running on this computer in task `id`'s preview (a My Stuff app, a dev server started
/// elsewhere), at `path`; `port: 0` lets it go (the preview shows the task's own app again).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct PreviewAttachArgs {
    pub id: String,
    pub port: u16,
    #[serde(default)]
    pub path: String,
    /// what it is, for the preview's bar
    #[serde(default)]
    pub label: String,
    /// a My Stuff app's id, when that's what it is
    #[serde(default)]
    pub stuff: String,
}

/// The preview's proxy for it, once attached (`None` when `port` was 0).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct PreviewAttached {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub proxy: Option<u16>,
}

/// `terminal.agent.preview`: the `wisp_preview` tool (ADR-0182). Answers in the agent's words.
#[derive(Debug)]
pub struct AgentPreview;
impl Command for AgentPreview {
    const ID: &'static str = "terminal.agent.preview";
    type Args = AgentPreviewArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentPreviewArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentPreviewArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `terminal.preview.attach`: a running server in the task's preview (My Stuff's Edit in Design mode).
#[derive(Debug)]
pub struct PreviewAttach;
impl Command for PreviewAttach {
    const ID: &'static str = "terminal.preview.attach";
    type Args = PreviewAttachArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <PreviewAttachArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <PreviewAttachArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = PreviewAttached;
}

/// The agent's ask to look at the page, answered (`seq`: which one, so a newer ask stays).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "terminal/")]
pub struct PreviewAnsweredArgs {
    pub id: String,
    #[ts(type = "number")]
    pub seq: u64,
}

/// `terminal.preview.answered`: the user opened the page, said not now, or wrote back.
#[derive(Debug)]
pub struct PreviewAnswered;
impl Command for PreviewAnswered {
    const ID: &'static str = "terminal.preview.answered";
    type Args = PreviewAnsweredArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <PreviewAnsweredArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <PreviewAnsweredArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = ();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_row_s_preview_reads_back_as_it_was_written_and_an_empty_one_is_small() {
        let s = PreviewState {
            seq: 2,
            path: "/a".into(),
            viewport: Some(Viewport { width: 390, height: 844 }),
            reload: 1,
            ..PreviewState::default()
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v, json!({"seq": 2, "path": "/a", "viewport": {"width": 390, "height": 844}, "reload": 1, "go": 0}));
        assert_eq!(serde_json::from_value::<PreviewState>(v).unwrap(), s);
        assert_eq!(serde_json::to_value(PreviewState::default()).unwrap(), json!({"seq": 0, "reload": 0, "go": 0}));
    }

    #[test]
    fn a_bare_call_is_a_status() {
        let a: AgentPreviewArgs = serde_json::from_value(json!({"session": "s"})).unwrap();
        assert_eq!((a.action.as_str(), a.port), ("", None));
        assert_eq!(AgentPreview::ID, "terminal.agent.preview");
    }
}
