//! wisp.browser contract (ADR-0191): wisp for Chrome. A browser extension points at something on any page and
//! starts a task from it. A browser is paired once (the person at wisp says yes) and then speaks with its own
//! capability set, `custom:browser-<id>`, which opens only `browser:compose`, `browser:start`, `browser:task` and
//! the screenshot's upload. Off with the `browser.enabled` setting (off by default).

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;

pub const PLUGIN_ID: &str = "wisp.browser";
/// The switch (D-0023: off by default).
pub const SETTING_ON: &str = "browser.enabled";
/// The rows Settings → Chrome and the pairing card read: one per browser paired or asking.
pub const TOPIC: &str = "plugin:wisp.browser:pairs";
pub const KIND: &str = "browser.pair";

pub const PERM_COMPOSE: &str = "browser:compose";
pub const PERM_START: &str = "browser:start";
pub const PERM_TASK: &str = "browser:task";
pub const PERM_PAIRS: &str = "browser:pairs";
pub const PERM_ALLOW: &str = "browser:allow";
pub const PERM_REVOKE: &str = "browser:revoke";

/// What a paired browser may do, and nothing else (ADR-0191 §2): the composer's one read, Start, its task's card,
/// and the screenshot's upload (wisp.stuff's `POST /uploads`).
/// A browser may also remove itself (Disconnect in Chrome): `browser.revoke` refuses any other id from a browser's set.
pub const BROWSER_ALLOW: [&str; 5] = [PERM_COMPOSE, PERM_START, PERM_TASK, PERM_REVOKE, "stuff:save"];

/// The capability set a paired browser speaks with.
pub fn set_id(pair: &str) -> String {
    format!("custom:browser-{pair}")
}

/// Where a pairing stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "browser/")]
pub enum PairState {
    /// asked; waiting for Allow or Deny at wisp
    #[default]
    Pending,
    /// allowed; its key not fetched yet
    Allowed,
    /// allowed, and the browser has its key
    Paired,
    Denied,
}

/// One browser, paired or asking (the row on [`TOPIC`]). Never its key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "browser/")]
pub struct PairRow {
    pub id: String,
    /// what the browser calls itself ("Chrome on a laptop")
    pub name: String,
    /// the extension's origin (`chrome-extension://<id>`)
    pub origin: String,
    pub state: PairState,
    /// the four digits both sides show while it asks
    pub code: String,
    #[ts(type = "number")]
    pub created_at: i64,
    /// its last call (0: none yet)
    #[serde(default)]
    #[ts(type = "number")]
    pub last_used: i64,
}

/// A thing picked on the page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "browser/")]
pub struct Pick {
    /// `element`, `area`, `page` or `text` (a selection, right-clicked)
    #[serde(default)]
    pub kind: String,
    /// `div.card.pro`, or the area's size
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub selector: String,
    #[serde(default)]
    pub html: String,
    #[serde(default)]
    pub styles: String,
    /// its box on the page, CSS px: x, y, width, height
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rect: Option<[f64; 4]>,
    /// the name of its screenshot among the attachments
    #[serde(default)]
    pub shot: String,
}

/// A file sent with the prompt: what wisp.stuff's upload answered (runtime's Attachment).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub mime: String,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct ComposeArgs {
    /// the page's address
    pub url: String,
}

/// A project New task offers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct ProjectChoice {
    pub name: String,
    pub path: String,
    pub color: String,
}

/// Why the page's project is the one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "browser/")]
pub enum MatchWhy {
    /// the page is on GitHub, in this project's repo
    Repo,
    /// you started a task from this site in this project last time
    Site,
    /// it's the only project
    Only,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct Matched {
    pub path: String,
    pub why: MatchWhy,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct ModelChoice {
    pub id: String,
    pub label: String,
}

/// A harness that can run here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "browser/")]
pub struct HarnessChoice {
    pub id: String,
    pub name: String,
    pub models: Vec<ModelChoice>,
    pub efforts: Vec<String>,
    /// false: installed but signed out
    pub signed_in: bool,
}

/// New task's own pick: what the composer starts with (`runtime.launch`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct DefaultPick {
    pub agent: String,
    pub model: String,
    pub effort: String,
    /// `plan`, `edits` or `auto`
    pub mode: String,
}

/// `browser.compose`: everything the composer shows, in one call.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct Compose {
    pub projects: Vec<ProjectChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub matched: Option<Matched>,
    pub harnesses: Vec<HarnessChoice>,
    pub pick: DefaultPick,
    /// the theme wisp wears (`settings.theme`), for wisp for Chrome to wear too
    #[serde(default)]
    pub theme: String,
}

/// `browser.start`: the prompt and the picks; the screenshots already uploaded.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct StartArgs {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub picks: Vec<Pick>,
    /// the project's folder; none: no folder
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
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct Started {
    pub id: String,
    /// where it opens in wisp: `/task/<id>`
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct TaskArgs {
    pub id: String,
    /// answer when the card's words change from these (the `key` of the card it last got), or after 25 s; none: at once
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub after: Option<String>,
}

/// The corner card of a task started from the page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct TaskCard {
    pub id: String,
    pub title: String,
    /// `starting`, `working`, `asks`, `done`, `failed` or `stopped`
    pub state: String,
    /// what it's doing now ("Editing src/pricing/Card.tsx"), or how it ended
    pub doing: String,
    pub agent: String,
    pub project: String,
    /// changes whenever what the card shows does
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct PairArgs {
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct Empty {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "browser/")]
pub struct Pairs {
    /// `browser.enabled`
    pub enabled: bool,
    pub pairs: Vec<PairRow>,
}

macro_rules! command {
    ($(#[$m:meta])* $name:ident = $id:literal [$perm:expr] : $args:ty => $out:ty $(, $ro:ident)? $(; $typed:ident)?) => {
        $(#[$m])*
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            const PERMISSION: Option<&'static str> = Some($perm);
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

command!(
    /// What the composer shows for a page: projects, harnesses, the default pick and the page's project.
    ComposeCmd = "browser.compose" [PERM_COMPOSE] : ComposeArgs => Compose, read_only
; typed);
command!(
    /// Start a task from a page: the prompt, then what was picked on it, with its screenshots.
    Start = "browser.start" [PERM_START] : StartArgs => Started; typed
);
command!(
    /// A task's card: its title, state and what it's doing; with `after`, when that changes (25 s at most).
    Task = "browser.task" [PERM_TASK] : TaskArgs => TaskCard, read_only
; typed);
command!(
    /// The browsers paired with wisp, and those asking.
    PairsCmd = "browser.pairs" [PERM_PAIRS] : Empty => Pairs, read_only
; typed);
command!(
    /// Let a browser that asks start tasks (only from wisp's own screen).
    Allow = "browser.allow" [PERM_ALLOW] : PairArgs => PairRow; typed
);
command!(
    /// Refuse a browser that asks.
    Deny = "browser.deny" [PERM_ALLOW] : PairArgs => Empty; typed
);
command!(
    /// Remove a paired browser: its key stops working at once.
    Revoke = "browser.revoke" [PERM_REVOKE] : PairArgs => Empty; typed
);

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_set_is_custom_and_opens_only_its_four_permissions() {
        assert_eq!(set_id("ab12"), "custom:browser-ab12");
        assert_eq!(BROWSER_ALLOW.len(), 5);
        assert!(!BROWSER_ALLOW.iter().any(|p| p.starts_with("runtime:") || p.starts_with("settings:") || p.contains('*')));
        assert_eq!(serde_json::to_value(PairState::Paired).unwrap(), "paired");
    }
}
