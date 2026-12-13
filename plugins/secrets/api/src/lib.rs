//! wisp-secrets-api: the contract of `wisp.secrets` (ADR-0190), behind `secrets.enabled` (off by default).
//!
//! - **Providers** (`secrets.provider@1`): a vault wisp reads references from. 1Password, through its own CLI `op`,
//!   is the first; another vault is one more contribution.
//! - **References**: a secret in secrets.json whose value is `op://vault/item/field` is read from the vault when a
//!   process starts (`kernel.secrets.resolve@1`), never stored as a value.
//! - **Secret requests**: an agent asks for a secret by name with a reason (`secret_request`); the task shows a card,
//!   the user types it or picks a vault item, and the value reaches the agent's process only (a 0600 file, then its
//!   environment). The request row says waiting, provided or declined: never the value.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::{BoxFuture, Command, Point, Result};

pub const PLUGIN_ID: &str = "wisp.secrets";
/// `secrets.enabled`: off, nothing here runs (no tool, no `op`, references read as stored).
pub const ENABLED: &str = "secrets.enabled";
pub const PERM_READ: &str = "secrets:read";
pub const PERM_WRITE: &str = "secrets:write";
/// An agent asking the user for a secret (agent sets allow `ask:*`; they are denied every `secrets:*`).
pub const PERM_ASK: &str = "ask:secret";
/// The agent's tool.
pub const TOOL: &str = "secret_request";
/// The kind of a request row, published on its task's topic.
pub const REQUEST_KIND: &str = "secrets_request";
/// secrets.json's namespace for what this plugin keeps (`secrets/<key>`).
pub const NS: &str = "secrets";

/// Where a task's requests are published: the task's own topic, so whoever has it open sees the card.
pub fn topic(task: &str) -> String {
    format!("session:{task}")
}

/// One vault provider's state, as Settings shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct ProviderStatus {
    pub id: String,
    pub label: String,
    /// `ok` · `missing` (its CLI isn't installed) · `locked` (signed out, or the app is locked) · `waiting` (an approval
    /// in the vault's app) · `failing` (it answered with an error) · `off` (secrets are off)
    pub state: String,
    /// how it is connected: `desktop` (the vault's app on this computer) or `service` (a service-account token)
    pub how: String,
    /// a service-account token is saved for it
    pub has_token: bool,
    /// the account it reads, when known (`my.1password.com`)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// its CLI's version, when installed
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// what went wrong, in words (its own message, masked)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    /// where to get its CLI
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub install_url: String,
}

/// `secrets.status`: the switch and every provider.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Status {
    pub enabled: bool,
    pub providers: Vec<ProviderStatus>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Vault {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Item {
    pub id: String,
    pub title: String,
    pub vault: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
}

/// A field of an item: its label and its reference, never its value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Field {
    pub id: String,
    pub label: String,
    pub reference: String,
    /// a password or key (1Password's CONCEALED), not plain text
    pub concealed: bool,
}

/// `secrets.provider@1`: one vault. `resolve` reads one reference's value (never cached or logged by the caller);
/// the picker's reads give labels and references only.
pub trait Provider: Send + Sync + 'static {
    fn id(&self) -> &str;
    fn label(&self) -> &str;
    /// The reference scheme it reads (`op` for `op://…`).
    fn scheme(&self) -> &str;
    fn status(&self) -> BoxFuture<'static, ProviderStatus>;
    fn resolve(&self, reference: &str) -> BoxFuture<'static, Result<String>>;
    fn vaults(&self) -> BoxFuture<'static, Result<Vec<Vault>>>;
    fn items(&self, vault: &str) -> BoxFuture<'static, Result<Vec<Item>>>;
    fn fields(&self, vault: &str, item: &str) -> BoxFuture<'static, Result<Vec<Field>>>;
}

pub const PROVIDER: Point<dyn Provider> = Point::new("secrets.provider", 1);

/// One secret in secrets.json, as Settings lists it: never a value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Entry {
    /// what `${secret:NAME}` names (for a task's: the variable)
    pub name: String,
    /// `value` (stored here) · `reference` (read from a vault) · `task` (given to a task when its agent asked) · `wisp`
    /// (wisp's own: a connector's sign-in, a machine's key; read-only, managed where it's used)
    pub kind: String,
    /// the vault reference, for a reference (or a task's picked item)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reference: String,
    /// the provider that reads it
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider: String,
    /// for a task's: the task
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task_id: String,
}

/// A request's state.
pub mod state {
    pub const WAITING: &str = "waiting";
    pub const PROVIDED: &str = "provided";
    pub const DECLINED: &str = "declined";
    /// the agent's call ended before an answer (the task stopped, wisp restarted)
    pub const GONE: &str = "gone";
}

/// An agent's secret request, as its row and the card read it. No value, ever.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Request {
    pub id: String,
    pub task_id: String,
    /// the environment variable's name
    pub name: String,
    /// why the agent asks, in its words
    pub reason: String,
    pub state: String,
    /// `typed` or the provider's id (`1password`)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// the picked item's title, for a vault item (`Vercel (Work)`)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub item: String,
    #[ts(type = "number")]
    pub at: i64,
    #[serde(default)]
    #[ts(type = "number")]
    pub answered_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Empty {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct AskArgs {
    /// the task asking (an agent may only name its own)
    pub task_id: String,
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct Asked {
    pub id: String,
}

/// The answer to a request: a typed `value`, or a vault `reference` (read now, and at each launch).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct ProvideArgs {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// the picked item's title, shown on the card
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

impl std::fmt::Debug for ProvideArgs {
    // the value never reaches a log, even through a `{:?}`
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProvideArgs").field("id", &self.id).field("reference", &self.reference).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct IdArgs {
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct TaskArgs {
    pub task_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct RefArgs {
    /// what `${secret:NAME}` names
    pub name: String,
    /// `op://vault/item/field`
    pub reference: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct NameArgs {
    pub name: String,
    /// for a task's: the task
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct ProviderArgs {
    /// the provider (`1password`); none: the first
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

/// `secrets.set`: a value typed in Settings → Secrets' *Add secret*, kept in secrets.json as `${secret:NAME}`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct SetArgs {
    /// what `${secret:NAME}` names: letters, digits, `_` and `-`
    pub name: String,
    pub value: String,
}

impl std::fmt::Debug for SetArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetArgs").field("name", &self.name).field("value", &"…").finish()
    }
}

/// A service-account token for a provider; none clears it (back to the desktop app).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "secrets/")]
pub struct TokenArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl std::fmt::Debug for TokenArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenArgs").field("provider", &self.provider).field("token", &self.token.as_ref().map(|_| "…")).finish()
    }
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

command!(StatusCmd, "secrets.status", PERM_READ, true, Empty, Status);
command!(ListCmd, "secrets.list", PERM_READ, true, Empty, Vec<Entry>);
command!(VaultsCmd, "secrets.vaults", PERM_READ, true, ProviderArgs, Vec<Vault>);
command!(ItemsCmd, "secrets.items", PERM_READ, true, ProviderArgs, Vec<Item>);
command!(FieldsCmd, "secrets.fields", PERM_READ, true, ProviderArgs, Vec<Field>);
command!(RequestsCmd, "secrets.requests", PERM_READ, true, TaskArgs, Vec<Request>);
command!(SetRefCmd, "secrets.setRef", PERM_WRITE, false, RefArgs, Entry);
command!(SetCmd, "secrets.set", PERM_WRITE, false, SetArgs, Entry);
command!(RemoveCmd, "secrets.remove", PERM_WRITE, false, NameArgs, Empty);
command!(TokenCmd, "secrets.token", PERM_WRITE, false, TokenArgs, ProviderStatus);
command!(AskCmd, "secrets.ask", PERM_ASK, false, AskArgs, Asked);
command!(ProvideCmd, "secrets.provide", PERM_WRITE, false, ProvideArgs, Request);
command!(DeclineCmd, "secrets.decline", PERM_WRITE, false, IdArgs, Request);
