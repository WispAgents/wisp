//! wisp-channels-api: the contract of `wisp.channels`, the hub every way of reaching wisp from outside
//! goes through (ntfy, Telegram, Slack, Discord, GitHub, email, the grid's routed messages). The hub
//! owns the config, the public API, the fan-out and what a message may do; a transport contributes
//! into [`TRANSPORTS`] and owns only its wire. Shared pure code (policy, grammar, lists, the
//! conversation flow) is in `wisp-channels-core`.

/// Pure policy, scrubbing and secret redaction every transport uses (moved from wisp-channels-core so a transport
/// plugin reaches them through this api, as the layers require).
pub mod conversation;
pub mod hub;
pub mod link;
pub mod markup;
pub mod policy;
pub mod scrub;
pub mod secrets;
pub mod setup;
pub mod testing;
pub mod transport;
pub mod views;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisp_kernel::{Command, Event};

pub use hub::{
    AwayEntry, BoxApi, BoxGrid, ChannelHub, ChannelUrl, Exec, ExecOut, HttpRequest, HttpResponse, Later, Net, NetError, Phone, Ws, WsConn,
    WsFrame,
};
pub use setup::{ChannelSetup, NOTIFY_EVENTS, PHONE_ORDER, PHONE_TOPIC, PhoneStatus, SetupArgs, SetupState, TestArgs, TestOutcome, Tested};
pub use transport::{Headers, InboundOpts, InboundResult, Status, TRANSPORTS, Transport, TransportDef, TransportKind, enabled_key, header};
pub use views::*;

pub const PLUGIN: &str = "wisp.channels";
/// The topic Settings → Notifications watches.
pub const TOPIC: &str = "plugin:wisp.channels:remote";
/// v1 `defaults.acceptChannels`: `on` takes tasks the grid routes here.
pub const SETTING_ACCEPT: &str = "channels.acceptChannels";
/// What a tap or typed reply reads when it can't be the linked person's and the question is one only they answer (a
/// setup card, ADR-0113; a guard question, ADR-0115): nothing was done. A transport keeps a refused tap's buttons
/// (audit I: Telegram took the keyboard away, and the linked person could only type).
pub const SETUP_ELSEWHERE: &str =
    "That's a change to your setup: answer it in wisp (or from the chat you linked, yourself). Nothing changed.";
/// What a reply button says when it isn't Full auto's to press: a button can't say which mode, words can (a channel's
/// follow-up runs in Edits at most). Slack, Discord and Telegram all refuse it so.
pub const IN_WORDS: &str = "Say that in words here, so it runs in Edits at most.";
/// What a tap on a button for something that's gone reads (a reply button under a turn that isn't the newest, an
/// option that isn't there any more): nothing was sent.
pub const OUT_OF_DATE: &str = "That button is out of date.";

macro_rules! command {
    ($ty:ident, $id:literal, $args:ty, $out:ty $(, read_only = $ro:literal)?) => {
        #[derive(Debug)]
        pub struct $ty;
        impl Command for $ty {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = $ro;)?
            type Args = $args;
            type Out = $out;
        }
    };
    // with its arguments written out for the generated CLI and MCP tools (audit I, D6: they took only `{args}`)
    ($ty:ident, $id:literal, $args:ty, $out:ty, ts = $ts:expr $(, read_only = $ro:literal)?) => {
        #[derive(Debug)]
        pub struct $ty;
        impl Command for $ty {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = $ro;)?
            type Args = $args;
            type Out = $out;
            fn args_ts() -> Option<String> {
                Some($ts.to_owned())
            }
        }
    };
}

/// [`Update`]'s argument for the generated CLI and the MCP tools.
pub const UPDATE_TS: &str = "/** Change a channel's own settings (email: its sender address, and whether it's on). */ { /** the channel: telegram, slack, discord, email or ntfy */ channel: string, /** email: the address it sends from */ sender?: string, /** switch it on or off */ enabled?: boolean }";
/// [`Extra`]'s argument for the generated CLI and the MCP tools.
pub const EXTRA_TS: &str = "/** What a channel offers beside its setup (Slack: the app manifest to paste). */ { /** the channel: telegram, slack, discord, email or ntfy */ channel: string, /** what to read (Slack: manifest) */ what: string }";

/// A command whose args are typed for the generated CLI and MCP tools (ts-rs `decl`, ADR-0022, ADR-0040).
macro_rules! typed_command {
    ($ty:ident, $id:literal, $args:ty, $out:ty $(, read_only = $ro:literal)?) => {
        #[derive(Debug)]
        pub struct $ty;
        impl Command for $ty {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = $ro;)?
            type Args = $args;
            fn args_ts() -> Option<String> {
                Some(format!("{}{}", <$args as ::ts_rs::TS>::docs().unwrap_or_default(), <$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default())))
            }
            type Out = $out;
        }
    };
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ts_rs::TS)]
pub struct Empty {}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
pub struct SendArgs {
    pub msg: Msg,
    /// the task it's about: its buttons (Stop) act on it. Additive (2026-11-17, TRY-23).
    #[serde(default, rename = "sessionId", skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sent {
    pub sent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct NotifyArgs {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// the task's list row
    #[ts(type = "Record<string, unknown>", optional)]
    pub summary: Option<SummaryView>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Line {
    pub line: String,
}

// (`POST /api/channels/inbound`)
/// A message the grid held for this cloud wisp.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ts_rs::TS)]
pub struct InboundArgs {
    pub channel: String,
    #[serde(default)]
    #[ts(as = "Option<Headers>", optional)]
    pub headers: Headers,
    /// the raw body, base64: the channel's signature is over these exact bytes
    pub body: String,
    /// when the grid took it, ms
    #[serde(default)]
    #[ts(type = "number", optional)]
    pub at: i64,
    /// messages the grid lost for this channel before this one
    #[serde(default)]
    #[ts(as = "Option<u32>", optional)]
    pub dropped: u32,
    /// the grid's delivery mark was present and good
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub verified: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HttpOut {
    pub status: u16,
    pub body: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
pub struct ChannelArg {
    pub channel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtraArgs {
    pub channel: String,
    pub what: String,
}

typed_command!(View, "channels.view", Empty, Value, read_only = true);
command!(Update, "channels.update", Value, Value, ts = UPDATE_TS);
typed_command!(Test, "channels.test", TestArgs, Vec<Tested>);
typed_command!(SendNotice, "channels.send", SendArgs, Sent);
typed_command!(Notify, "channels.notify", NotifyArgs, Empty);
typed_command!(Act, "channels.act", ActArgs, Line);
typed_command!(Inbound, "channels.inbound", InboundArgs, HttpOut);
typed_command!(Routed, "channels.routed", Value, HttpOut);
typed_command!(Rotate, "channels.rotate", ChannelArg, HttpOut);
command!(Extra, "channels.extra", ExtraArgs, Value, ts = EXTRA_TS, read_only = true);
typed_command!(Refresh, "channels.refresh", Empty, Empty);
typed_command!(PhoneView, "channels.status", Empty, PhoneStatus, read_only = true);
typed_command!(SetupChannel, "channels.setup", SetupArgs, ChannelSetup);

/// Settings should look again.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Changed {}
impl Event for Changed {
    const TYPE: &'static str = "channels.changed";
}

/// A task began from a channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartedFrom {
    pub session_id: String,
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}
impl Event for StartedFrom {
    const TYPE: &'static str = "channels.started";
}

/// Every command id this plugin answers, for the manifest test and the capability sets.
pub const COMMANDS: &[&str] = &[
    View::ID,
    Update::ID,
    Test::ID,
    SendNotice::ID,
    Notify::ID,
    Act::ID,
    Inbound::ID,
    Routed::ID,
    Rotate::ID,
    Extra::ID,
    Refresh::ID,
    PhoneView::ID,
    SetupChannel::ID,
];
