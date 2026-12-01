//! A team's hub (ADR-0148): its people, invite links, deploy keys, secrets and deploys, through this computer's sign-in.
//! Making an invite, a key or a secret is a person's (`uiOnly`: a link, a key or a value through an agent would sit
//! in a transcript); reading, revoking and deploying aren't.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use wisp_kernel::Command;

use crate::NoArgs;

/// `grid-client.hub`: one thing about a hub.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubArgs {
    /// show | create | restart | delete | invites | uninvite | join | keys | unkey | secrets | unset | logout | deploys |
    /// urls | unurl | sso | sso-off | scim-tokens | scim-revoke (ADR-0152)
    pub op: String,
    /// the team (its slug)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub team: String,
    /// an invite's, a key's, a trigger URL's or a SCIM token's id (uninvite, unkey, unurl, scim-revoke)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub id: String,
    /// join: the invite link or its code
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub code: String,
    /// unset: the secret's name; logout: the harness (claude)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub name: String,
    /// delete: the team's slug, typed again
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub confirm: String,
}

/// `grid-client.hubInvite`: an invite link to a team, said once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubInviteArgs {
    pub team: String,
    /// member (the default), viewer, or (an owner's) admin
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub role: String,
    /// how long it lasts, in days (7 unless said; at most 30)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | null")]
    pub days: Option<i64>,
    /// how many people it adds (1 unless said; at most 100)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | null")]
    pub uses: Option<i64>,
}

/// `grid-client.hubKeyCreate`: a deploy key for a team's hub, said once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubKeyArgs {
    pub team: String,
    pub name: String,
    /// deploy (the default: plan and apply) or plan (pull requests)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub rights: String,
}

/// `grid-client.hubHookCreate`: a URL that starts one of the hub's webhook triggers from the internet, said once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubHookArgs {
    pub team: String,
    pub trigger: String,
}

/// `grid-client.hubSecretSet`: one of the hub's secrets (an env var its box and sandboxes start with), or with `login`
/// a harness sign-in (`name: claude`, the token from `claude setup-token`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubSecretArgs {
    pub team: String,
    pub name: String,
    pub value: String,
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub login: bool,
}

/// `grid-client.hubSsoSet`: a team's own sign-in (ADR-0152), set by an owner: its issuer, client and who it lets in
/// as what. `settings` is the grid's shape (`issuer`, `clientId`, `clientSecret` the first time, `domains`, `required`,
/// `defaultRole`, `groupsClaim`, `groupRoles`, `sessionHours`, `scim`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubSsoArgs {
    pub team: String,
    #[ts(type = "Record<string, unknown>")]
    pub settings: Value,
}

/// `grid-client.hubScimToken`: a SCIM token for a team's identity provider, said once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubScimArgs {
    pub team: String,
}

/// `grid-client.gridUsers` / `grid-client.gridUserSet`: the grid's people, for one of its admins (grid.json
/// `auth.admins`): listed, or one turned off, back on, or signed out everywhere (ADR-0152).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct GridUserArgs {
    /// disable | enable | signout (gridUserSet)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub op: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub handle: String,
}

/// `grid-client.gridAudit`: the grid's audit log (one of its admins), or with `team` a team's own lines (its owners and
/// admins), newest first (ADR-0153).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct GridAuditArgs {
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub team: String,
    /// `7d`, `12h`, `30m`, or ms since 1970
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub since: String,
    /// an action, or a prefix ending in `.` (`team.`)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub action: String,
    /// the actor's handle
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub user: String,
    /// older than this id (the page before)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | null")]
    pub before: Option<i64>,
    /// 1 to 1000 (100 unless said)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | null")]
    pub limit: Option<i64>,
}

/// `grid-client.hubCall`: a `resources.*` command run on a team's hub as you (`wisp grid plan|deploy` without a key).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HubCallArgs {
    pub team: String,
    pub cmd: String,
    /// the command's own args (`resources.kinds` takes none)
    #[serde(default)]
    #[ts(type = "unknown", optional)]
    pub args: Value,
    /// where the formula came from (a repo and commit), for the hub's deploy history
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub source: String,
}

/// The commands `hubCall` runs: what deploying needs, nothing else.
pub const HUB_CALLS: [&str; 6] =
    ["resources.kinds", "resources.plan", "resources.apply", "resources.export", "resources.read", "resources.refresh"];

command!(Hubs = "grid-client.hubs" read yes : NoArgs => Value);
command!(Hub = "grid-client.hub" : HubArgs => Value);
command!(HubInvite = "grid-client.hubInvite" : HubInviteArgs => Value);
command!(HubKeyCreate = "grid-client.hubKeyCreate" : HubKeyArgs => Value);
command!(HubSecretSet = "grid-client.hubSecretSet" : HubSecretArgs => Value);
command!(HubCall = "grid-client.hubCall" : HubCallArgs => Value);
command!(HubHookCreate = "grid-client.hubHookCreate" : HubHookArgs => Value);
command!(HubSsoSet = "grid-client.hubSsoSet" : HubSsoArgs => Value);
command!(HubScimToken = "grid-client.hubScimToken" : HubScimArgs => Value);
command!(GridUsers = "grid-client.gridUsers" read yes : NoArgs => Value);
command!(GridUserSet = "grid-client.gridUserSet" : GridUserArgs => Value);
command!(GridAudit = "grid-client.gridAudit" read yes : GridAuditArgs => Value);
