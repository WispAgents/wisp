//! A live guest link's state on its task (ADR-0181): `ext["wisp.share.guest"]` ([`Slot`]), the live link (never its
//! URL or token) and the guest's Requests. Every client reads it as the task changes; wisp.share alone writes it.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisp_kernel::Command;

/// The task's slot for its guest link.
pub const SLOT: &str = "wisp.share.guest";
/// A link lives a day (the grid's `LIFE_MS`).
pub const LIFE_MS: i64 = 86_400_000;
/// A guest's message: 1–4 000 characters once trimmed.
pub const TEXT_MAX: usize = 4_000;
/// Waiting Requests one link may have at once.
pub const WAITING_MAX: usize = 20;
/// Messages one link may send in a minute.
pub const SENDS_PER_MINUTE: usize = 10;

/// Why a link ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "share/")]
pub enum Ended {
    /// Stop sharing, the switch turned off, signed out of the grid
    Stopped,
    /// a new link for the task
    Replaced,
    Archived,
    Deleted,
    Expired,
}

/// A guest's message, waiting for the owner or decided.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "share/")]
pub struct Request {
    pub id: String,
    /// the link it came through
    pub link: String,
    pub text: String,
    #[ts(type = "number")]
    pub at: i64,
    /// `waiting | sent | dismissed`
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub decided_at: Option<i64>,
}

/// The live link, as the task carries it: never its URL or its token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "share/")]
pub struct Link {
    /// the grid's id
    pub id: String,
    /// the token's SHA-256 (base64url): the key its URL is kept under in secrets.json
    pub hash: String,
    #[ts(type = "number")]
    pub made_at: i64,
    #[ts(type = "number")]
    pub expires_at: i64,
    /// when a guest's browser first opened it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub opened_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub ended_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ended: Option<Ended>,
}

impl Link {
    /// Live at `now`: not ended and not past its day.
    pub fn live(&self, now: i64) -> bool {
        self.ended.is_none() && now < self.expires_at
    }
}

/// `ext["wisp.share.guest"]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "share/")]
pub struct Slot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<Link>,
    #[serde(default)]
    pub requests: Vec<Request>,
}

impl Slot {
    pub fn of(v: &Value) -> Self {
        serde_json::from_value(v.clone()).unwrap_or_default()
    }

    /// The live link whose token hashes to `hash`.
    pub fn live_link(&self, hash: &str, now: i64) -> Option<&Link> {
        self.link.as_ref().filter(|l| l.hash == hash && l.live(now))
    }

    /// Ends the live link, if there is one: true when it did.
    pub fn end(&mut self, why: Ended, now: i64) -> bool {
        match self.link.as_mut() {
            Some(l) if l.ended.is_none() => {
                l.ended = Some(if now >= l.expires_at { Ended::Expired } else { why });
                l.ended_at = Some(now);
                true
            }
            _ => false,
        }
    }

    pub fn waiting(&self) -> usize {
        self.requests.iter().filter(|r| r.state == "waiting").count()
    }

    /// Records a guest's message on link `link`; refused when it isn't one (`Err` with what to tell the guest).
    pub fn ask(&mut self, link: &str, text: &str, id: String, now: i64) -> Result<Request, (u16, &'static str)> {
        let text = text.trim();
        if text.is_empty() {
            return Err((400, "Write a message first."));
        }
        if text.chars().count() > TEXT_MAX {
            return Err((400, "That message is over 4,000 characters."));
        }
        if self.requests.iter().filter(|r| r.state == "waiting" && r.link == link).count() >= WAITING_MAX {
            return Err((429, "20 messages are already waiting. Wait for the owner to answer them."));
        }
        let r = Request { id, link: link.to_owned(), text: text.to_owned(), at: now, state: "waiting".into(), decided_at: None };
        self.requests.push(r.clone());
        Ok(r)
    }

    /// Decides a waiting Request (`sent` or `dismissed`): its text, or None when there's no such waiting one (decided
    /// already: nothing runs twice).
    pub fn decide(&mut self, id: &str, to: &str, now: i64) -> Option<String> {
        let r = self.requests.iter_mut().find(|r| r.id == id && r.state == "waiting")?;
        to.clone_into(&mut r.state);
        r.decided_at = Some(now);
        Some(r.text.clone())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
#[ts(export, export_to = "share/")]
pub struct GuestArgs {
    /// the task
    pub session: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
#[ts(export, export_to = "share/")]
pub struct RequestArgs {
    /// the task
    pub session: String,
    /// the Request
    pub id: String,
}

/// A live link, as the owner sees it: with its URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "share/")]
pub struct GuestShared {
    pub id: String,
    /// `https://<computer>--<handle>.<domain>/_guest/wgg_…`
    pub url: String,
    #[ts(type = "number")]
    pub made_at: i64,
    #[ts(type = "number")]
    pub expires_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub opened_at: Option<i64>,
}

/// The task's guest link and Requests (`share.guestOf`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ::ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "share/")]
pub struct GuestOf {
    /// the live link, if there is one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<GuestShared>,
    pub requests: Vec<Request>,
    /// what's missing before a link can be made ('' when nothing is): the switch, a grid sign-in, this computer on it
    pub needs: String,
}

// The owner's commands (ADR-0181): typed, so the generated CLI's flags come from their arguments (ADR-0022).
command!(GuestCmd = "share.guest" ["share:make"] : GuestArgs => GuestShared; typed);
command!(GuestStop = "share.guestStop" ["share:make"] : GuestArgs => Value; typed);
command!(GuestOfCmd = "share.guestOf" ["share:make"] read yes : GuestArgs => GuestOf; typed);
command!(RequestSend = "share.requestSend" ["share:make"] : RequestArgs => Value; typed);
command!(RequestDismiss = "share.requestDismiss" ["share:make"] : RequestArgs => Value; typed);
