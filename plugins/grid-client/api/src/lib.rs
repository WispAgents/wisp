//! wisp-grid-client-api: the contract of `wisp.grid-client` (plan §7.2.2, ADR-0010, 0038, 0041): signing in
//! to a wisp Grid (RFC 8628) with several accounts, one current (ADR-0061), this computer as a peer others reach through the grid (`computer`), and
//! wisp Cloud as the place shares go (`share.destination@1`'s `wisp-cloud`): links, access, versions,
//! imports and their updates. The ids are the permissions (`grid-client.signin` → `grid-client:signin`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use wisp_kernel::Command;

pub const PLUGIN: &str = "wisp.grid-client";
/// The grid wisp signs in to when none is named.
pub const DEFAULT_GRID: &str = "https://grid.trywisp.dev";
/// The setting "Show local pages from your other devices", on by default (ADR-0244; off: a `p<port>--` request through the tunnel is refused).
pub const PREVIEWS: &str = "grid-client.previews";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct SignInArgs {
    /// the grid's address (`https://grid.trywisp.dev`, `http://wisp.localhost:8080`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<String>,
    /// once signed in, turn this computer on too
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub add_computer: bool,
}

/// A sign-in under way (or done): what to show while the browser approves it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct SignIn {
    pub id: String,
    pub grid: String,
    /// waiting | done | denied | expired | failed | cancelled
    pub state: String,
    pub user_code: String,
    pub verify_url: String,
    pub expires_at: i64,
    #[serde(default)]
    pub error: String,
    /// the handle signed in as, once done
    #[serde(default)]
    pub handle: String,
    /// the machines peer made for the cloud box, once done
    #[serde(default)]
    pub machine: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct IdArgs {
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct NoArgs {}

/// This computer on the grid.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct ComputerState {
    pub on: bool,
    /// off | connecting | online | retrying | gone
    pub state: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub error: String,
    /// the next redial, ms from now (retrying)
    #[serde(default)]
    pub retry_in_ms: Option<u64>,
}

/// `grid-client.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct Status {
    pub signed_in: bool,
    #[serde(default)]
    pub grid: String,
    #[serde(default)]
    pub handle: String,
    /// the cloud box's peer in machines
    #[serde(default)]
    pub machine: String,
    pub computer: ComputerState,
    /// every account signed in to here (several grids, or several accounts on one), the current one marked
    #[serde(default)]
    pub accounts: Vec<AccountInfo>,
    /// ADR-0064: when this wisp runs in a grid box, where a page on its loopback shows (`https://p{port}--ada.grid.example`,
    /// `{port}` literal); "" anywhere else. A `preview` block of this wisp's own task loads `localhost:<port>` there.
    #[serde(default)]
    pub preview: String,
    /// When this wisp runs in a grid box, the grid's own address (`WISP_GRID_URL`, its Home: your machines, keys and
    /// links); "" anywhere else. The account menu links back to it (docs/ux/2026-11-18-grid.md #9), and a box isn't
    /// offered to be put on a grid.
    #[serde(default)]
    pub home: String,
}

/// One (grid, account) signed in to here (ADR-0061). Its token stays in secrets, never here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct AccountInfo {
    /// `<grid>#<handle>`: what `grid-client.accountSwitch` and `accountRemove` name
    pub key: String,
    pub grid: String,
    pub handle: String,
    /// its cloud box's peer in machines
    #[serde(default)]
    pub machine: String,
    /// the one shares, sandboxes, keys and this computer's tunnel go through
    pub current: bool,
}

/// `grid-client.accountSwitch` / `accountRemove`: an account by its key (`<grid>#<handle>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct AccountArgs {
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct ComputerArgs {
    pub on: bool,
    /// its name on the grid (this computer's host name by default)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A change to one of my shares.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct AccessArgs {
    pub id: String,
    /// `{ kind: anyone|people|teams|password, people?, teams?, password? }`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "unknown")]
    pub access: Option<Value>,
    /// ms since the epoch; 0 clears it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish: Option<bool>,
}

/// A link, an id, or `grid://<handle>/<name>[?ref=v2]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct FetchArgs {
    pub link: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// A share as fetched: its card, which version, its content, and whether the signature holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct Fetched {
    #[ts(type = "unknown")]
    pub card: Value,
    pub version: i64,
    pub latest: i64,
    /// the content, as JSON
    #[ts(type = "unknown")]
    pub content: Value,
    /// the signature is the signer's, over these exact bytes
    pub verified: bool,
    pub signer: String,
}

/// I took version `version` of this share in (an import, a module source).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct ImportedArgs {
    pub link: String,
    pub version: i64,
}

/// An import whose share moved on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct Update {
    pub id: String,
    pub url: String,
    pub title: String,
    pub kind: String,
    pub have: i64,
    pub latest: i64,
}

/// `wisp sandbox new [name]`: a box of its own on the grid, kept as a peer (ADR-0041).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct SandboxArgs {
    /// what it's for ("fix the login")
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub name: String,
}

/// A sandbox on the grid, and the peer wisp keeps for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct Sandbox {
    pub id: String,
    pub name: String,
    pub url: String,
    /// its peer in machines ("" when there's none here)
    #[serde(default)]
    pub machine: String,
}

/// The grid's sandbox settings (ADR-0047): a sign-in every sandbox starts with (`agent` and its token), or an env var
/// (`key`; an empty `value` takes it out). Values go to the grid sealed and never come back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct SandboxSetArgs {
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub agent: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub token: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub key: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub value: String,
}

/// `wisp team …`: team spaces on the grid (ADR-0041).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct TeamsArgs {
    /// ls | new | show | add | rm (add again with another role changes it)
    pub op: String,
    /// the team: its slug, lowercase letters, digits and - (`acme`); also its hub's name for machine and peer
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub slug: String,
    /// new: the team's display name (default: its slug)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub name: String,
    /// add, rm: the person's handle on the grid (they've signed in to it once)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub handle: String,
    /// owner | admin | member | viewer
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub role: String,
}

/// `grid-client.reply`: a routed task's report, back to the chat it came from (the grid's thread for it).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct ReplyArgs {
    pub thread: String,
    pub text: String,
}

/// What the grid answered (`status` 0: it couldn't be reached).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct Replied {
    pub status: u16,
    #[serde(default)]
    pub error: String,
}

/// `grid-client.keysCreate`: a new API key for scripting the cloud wisp (`Authorization: Bearer wgk_…`, ADR-0058).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct KeyArgs {
    /// what it's for ("deploy script"): 1–60 characters
    pub name: String,
}

/// An API key as wisp shows it: never the key itself, nor its hash.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct ApiKey {
    pub id: String,
    pub name: String,
    /// the key's last four characters, to tell keys apart
    pub hint: String,
    #[ts(type = "number")]
    pub created_at: i64,
    #[serde(default)]
    #[ts(type = "number | null")]
    pub last_used_at: Option<i64>,
}

/// `grid-client.keys`: your live keys, newest first, and where a key is sent (the cloud wisp's address).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct Keys {
    pub keys: Vec<ApiKey>,
    /// `https://<handle>.<domain>`
    pub address: String,
}

/// A key just made: the only answer that carries `key`. wisp keeps it nowhere (no row, no topic, no log).
/// *Add to your phone* through the grid (ADR-0161): a one-time code the phone app scans to sign in as this account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct PhonePair {
    pub grid: String,
    /// `wisp+grid://<host>?pair=wgp_…&name=…`: a credential until it's used or expires
    pub code: String,
    /// when the grid stops taking it (ms since the epoch)
    #[ts(type = "number")]
    pub expires_at: i64,
    /// the QR's modules, a row per string, `1` dark
    pub qr: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct NewKey {
    pub id: String,
    pub name: String,
    pub hint: String,
    #[ts(type = "number")]
    pub created_at: i64,
    #[serde(default)]
    #[ts(type = "number | null")]
    pub last_used_at: Option<i64>,
    /// `wgk_…`: send it as `Authorization: Bearer`
    pub key: String,
}

/// `grid-client.hooks` and `grid-client.hooksCreate`: a webhook trigger on this computer (ADR-0147).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct HookArgs {
    /// the webhook trigger's name; `grid-client.hooks` lists every trigger's when it's empty
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub trigger: String,
}

/// A URL that starts one of this computer's webhook triggers through the grid, as wisp shows it: never its token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct TriggerHook {
    pub id: String,
    pub trigger: String,
    /// the computer it starts work on (its name on the grid)
    #[serde(default)]
    pub computer: String,
    /// the token's last four characters, to tell URLs apart
    pub hint: String,
    #[ts(type = "number")]
    pub created_at: i64,
    #[serde(default)]
    #[ts(type = "number | null")]
    pub last_used_at: Option<i64>,
}

/// A URL just made: the only answer that carries it. wisp keeps it nowhere (no row, no topic, no log).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct NewHook {
    pub id: String,
    pub trigger: String,
    #[serde(default)]
    pub computer: String,
    pub hint: String,
    #[ts(type = "number")]
    pub created_at: i64,
    /// `https://<computer>--<handle>.<domain>/_hook/wgh_…`: POST to it
    pub url: String,
}

/// `grid-client.guestsCreate`: a live guest link to one of this computer's tasks (ADR-0181).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct GuestArgs {
    /// the task's id, as this wisp knows it
    pub task: String,
}

/// A guest link just made: the only answer from the grid that carries its URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct NewGuest {
    pub id: String,
    pub task: String,
    /// the token's last four characters
    pub hint: String,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub expires_at: i64,
    /// `https://<computer>--<handle>.<domain>/_guest/wgg_…`
    pub url: String,
}

/// A live guest link as the grid lists it: never its URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct GuestLink {
    pub id: String,
    pub task: String,
    pub hint: String,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub expires_at: i64,
    /// when a browser first opened it
    #[serde(default)]
    #[ts(type = "number | null")]
    pub opened_at: Option<i64>,
}

/// `grid-client.phoneAppJoin`: ask for the phone app (ADR-0169, ADR-0174): iPhone's or Android's early access.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "grid-client/")]
pub struct PhoneAppArgs {
    /// the address to tell; for Android, the one the phone signs in to Google Play with
    pub email: String,
    /// `ios` or `android`
    pub platform: String,
}

/// Where this wisp's person stands with the phone apps (`grid-client.phoneApp`), kept here so Home and Settings know.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "grid-client/")]
pub struct PhoneApp {
    /// the address last used for it; "" before any
    #[serde(default)]
    pub email: String,
    /// asked for the iPhone app
    #[serde(default)]
    pub ios: bool,
    /// the iPhone's early access (ADR-0174): "" not asked, `added` (the `TestFlight` link works now), `requested` (on the
    /// list: the grid gives no link yet, and emails one when it does)
    #[serde(default)]
    pub ios_access: String,
    /// the `TestFlight` public link, once added
    #[serde(default)]
    pub ios_link: String,
    /// that link as a QR code's rows, for an iPhone to scan off the screen
    #[serde(default)]
    pub ios_qr: Vec<String>,
    /// Android's early access: "" not asked, `added` (the link works now), `requested` (it's added later)
    #[serde(default)]
    pub android: String,
    /// the Play opt-in link, once added
    #[serde(default)]
    pub link: String,
    /// the link as a QR code's rows (`1` dark), for a phone to scan off the screen
    #[serde(default)]
    pub qr: Vec<String>,
    /// an address to offer before any is used: the signed-in grid account's
    #[serde(default)]
    pub suggested: String,
}

macro_rules! command {
    ($name:ident = $id:literal $(read $ro:ident)? : $args:ty => $out:ty) => {
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = { let _ = stringify!($ro); true };)?
            type Args = $args;
            type Out = $out;
            fn args_ts() -> Option<String> {
                Some(<$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default()))
            }
        }
    };
}

command!(SignInCmd = "grid-client.signin" : SignInArgs => SignIn);
command!(SignInGet = "grid-client.signinStatus" read yes : IdArgs => SignIn);
command!(SignInCancel = "grid-client.signinCancel" : IdArgs => SignIn);
command!(StatusCmd = "grid-client.status" read yes : NoArgs => Status);
command!(SignOut = "grid-client.signout" : NoArgs => Status);
command!(AccountList = "grid-client.accounts" read yes : NoArgs => Vec<AccountInfo>);
command!(AccountSwitch = "grid-client.accountSwitch" : AccountArgs => Status);
command!(AccountRemove = "grid-client.accountRemove" : AccountArgs => Status);
command!(Computer = "grid-client.computer" : ComputerArgs => ComputerState);
command!(Shares = "grid-client.shares" read yes : NoArgs => Value);
command!(Access = "grid-client.access" : AccessArgs => Value);
command!(Revoke = "grid-client.revoke" : IdArgs => Value);
command!(Fetch = "grid-client.fetch" read yes : FetchArgs => Fetched);
command!(Imported = "grid-client.imported" : ImportedArgs => Value);
command!(Updates = "grid-client.updates" read yes : NoArgs => Vec<Update>);
command!(SandboxNew = "grid-client.sandbox" : SandboxArgs => Sandbox);
command!(SandboxList = "grid-client.sandboxes" read yes : NoArgs => Vec<Sandbox>);
command!(SandboxRemove = "grid-client.sandboxRemove" : IdArgs => Value);
command!(SandboxInfo = "grid-client.sandboxInfo" read yes : NoArgs => Value);
command!(SandboxLogin = "grid-client.sandboxLogin" : SandboxSetArgs => Value);
command!(SandboxLogout = "grid-client.sandboxLogout" : SandboxSetArgs => Value);
command!(SandboxEnv = "grid-client.sandboxEnv" : SandboxSetArgs => Value);
command!(Teams = "grid-client.teams" : TeamsArgs => Value);
command!(Reply = "grid-client.reply" : ReplyArgs => Replied);
command!(KeyList = "grid-client.keys" read yes : NoArgs => Keys);
command!(KeyCreate = "grid-client.keysCreate" : KeyArgs => NewKey);
command!(PhonePairCmd = "grid-client.phonePair" : NoArgs => PhonePair);
command!(KeyRevoke = "grid-client.keysRevoke" : IdArgs => Value);
command!(HookList = "grid-client.hooks" read yes : HookArgs => Vec<TriggerHook>);
command!(HookCreate = "grid-client.hooksCreate" : HookArgs => NewHook);
command!(HookRevoke = "grid-client.hooksRevoke" : IdArgs => Value);
command!(GuestList = "grid-client.guests" read yes : NoArgs => Vec<GuestLink>);
command!(GuestCreate = "grid-client.guestsCreate" : GuestArgs => NewGuest);
command!(GuestRevoke = "grid-client.guestsRevoke" : IdArgs => Value);
command!(PhoneAppGet = "grid-client.phoneApp" read yes : NoArgs => PhoneApp);
command!(PhoneAppJoin = "grid-client.phoneAppJoin" : PhoneAppArgs => PhoneApp);

mod hubs;
pub use hubs::*;
