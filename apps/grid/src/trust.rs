//! Who may reach what on the grid, as data (plan §7.2.4, ADR-0014). v1 wrote these rules as comments in
//! grid/route.js, grid/inbox.js, grid/server.js and server/http/trust.js; here each is a row the edge
//! asks (`may`) and a test reads (`tests/trust.rs`). Default deny: a credential reaches only what its
//! set allows, and a deny names why, in the words v1's comments used.
//!
//! The one rule everything else serves: **a box never gets a token for a laptop.** Anything on a box
//! can read its Box secret (hostd gives it to the box's wisp), so a prompt injection in a box holds it.
//! That secret therefore reaches the box's own channel and publishing API and nothing past them: never
//! a computer, never a computer's report, never a key or a sign-in link.
use serde::Serialize;

/// How a caller proved who it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Credential {
    /// the grid's own cookie, on the grid's own origin: its pages and CSRF forms
    Session,
    /// `i:<box id>`: a sign-in at one box's or computer's own address, set from a one-time ticket
    Cookie,
    /// `p:<label>`: a preview's sign-in, for that label's preview addresses only
    Preview,
    /// a device token (`wgd_…`, RFC 8628): wisp on a computer or a phone
    Device,
    /// an API key (`wgk_…`): a script, for its user's own wisp
    Key,
    /// a team's deploy key (`wgt_…`, ADR-0148): CI, for its own team's hub
    HubKey,
    /// an MCP access token (`wgm_…`, OAuth 2.1, ADR-0156): a harness, for one address's `/api/mcp` as the person who
    /// allowed it (their role in the team, for a hub)
    Mcp,
    /// `Box <handle> <secret>`: the cloud wisp asking for itself
    Box,
    /// a sandbox's own bearer, for that sandbox's address
    Sandbox,
    /// an unguessable delivery path into a box (`POST /api/connectors/events/<token>`, an MCP server's webhook,
    /// ADR-0146): the box's wisp checks its signature, and sees the caller as `public`
    Hook,
    /// an unguessable webhook path (/_in/<token>, /_route/<token>) or a provider's signature (/_mail/)
    Webhook,
}

impl Credential {
    pub const ALL: [Self; 11] = [
        Self::Session,
        Self::Cookie,
        Self::Preview,
        Self::Device,
        Self::Key,
        Self::HubKey,
        Self::Mcp,
        Self::Box,
        Self::Sandbox,
        Self::Hook,
        Self::Webhook,
    ];
}

/// Where a request goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Reach {
    /// the grid's pages and their CSRF forms: account, devices, API keys and shared links (made, revoked, stopped:
    /// docs/ux/2026-11-18-grid.md #5, #6), delete, sign out
    #[serde(rename = "grid:pages")]
    GridPages,
    /// /channels/route: giving the grid a bot to own (only here, never at <handle>/_grid/*)
    #[serde(rename = "grid:route-page")]
    GridRoutePage,
    /// the device API: /api/me, /api/device/link, /api/computers, /api/device/revoke
    #[serde(rename = "grid:device")]
    GridDevice,
    /// /api/keys: list, make and revoke API keys from a device
    #[serde(rename = "grid:keys")]
    GridKeys,
    /// /_grid/keys at the box's own address: the same, from the person's browser
    #[serde(rename = "edge:keys")]
    EdgeKeys,
    /// /api/channels/url, …/rotate, …/key: a channel's webhook for the box's own address
    #[serde(rename = "grid:channels")]
    GridChannels,
    /// /api/channels/mail/reply: answering a message the box accepted
    #[serde(rename = "grid:mail-reply")]
    GridMailReply,
    /// /api/channels/reply: a computer's report on a routed message
    #[serde(rename = "grid:report")]
    GridReport,
    /// /api/sites, /api/shares, /api/sandboxes: publishing from My Stuff, sharing, sandboxes
    #[serde(rename = "grid:publish")]
    GridPublish,
    /// /api/teams: making a team, its members and their roles
    #[serde(rename = "grid:teams")]
    GridTeams,
    /// GET /api/computers/<id>/tunnel: a computer holding its tunnel open
    #[serde(rename = "grid:tunnel")]
    GridTunnel,
    /// <handle>: the user's own wisp in its box
    #[serde(rename = "box")]
    Box,
    /// <name>--<handle>: a computer the user added, through its tunnel
    #[serde(rename = "computer")]
    Computer,
    /// sb-<id>--<handle>: a sandbox's box
    #[serde(rename = "sandbox")]
    Sandbox,
    /// p<port>--<label>: a page in a box or on a computer
    #[serde(rename = "preview")]
    Preview,
    /// /_in/<token>, /_mail/<provider>: held by the grid for the box
    #[serde(rename = "inbox")]
    Inbox,
    /// /_route/<token>: `on laptop`, read by the grid and sent to a computer
    #[serde(rename = "route")]
    Route,
    /// /api/hooks: making, listing and revoking a computer's webhook trigger URLs (ADR-0147)
    #[serde(rename = "grid:hooks")]
    GridHooks,
    /// <computer>--<handle>/_hook/<token>: a webhook trigger's call, through that computer's tunnel (ADR-0147)
    #[serde(rename = "trigger")]
    Trigger,
    /// /api/guests: make, list and revoke a computer's live guest links (ADR-0181), from wisp on that computer
    #[serde(rename = "grid:guests")]
    GridGuests,
    /// <computer>--<handle>/_guest/<token>: a guest watching one task, by the link's token alone (ADR-0181)
    #[serde(rename = "guest")]
    Guest,
}

impl Reach {
    pub const ALL: [Self; 21] = [
        Self::GridPages,
        Self::GridRoutePage,
        Self::GridDevice,
        Self::GridKeys,
        Self::EdgeKeys,
        Self::GridChannels,
        Self::GridMailReply,
        Self::GridReport,
        Self::GridPublish,
        Self::GridTeams,
        Self::GridTunnel,
        Self::Box,
        Self::Computer,
        Self::Sandbox,
        Self::Preview,
        Self::Inbox,
        Self::Route,
        Self::GridHooks,
        Self::Trigger,
        Self::GridGuests,
        Self::Guest,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::GridPages => "grid:pages",
            Self::GridRoutePage => "grid:route-page",
            Self::GridDevice => "grid:device",
            Self::GridKeys => "grid:keys",
            Self::EdgeKeys => "edge:keys",
            Self::GridChannels => "grid:channels",
            Self::GridMailReply => "grid:mail-reply",
            Self::GridReport => "grid:report",
            Self::GridPublish => "grid:publish",
            Self::GridTeams => "grid:teams",
            Self::GridTunnel => "grid:tunnel",
            Self::Box => "box",
            Self::Computer => "computer",
            Self::Sandbox => "sandbox",
            Self::Preview => "preview",
            Self::Inbox => "inbox",
            Self::Route => "route",
            Self::GridHooks => "grid:hooks",
            Self::Trigger => "trigger",
            Self::GridGuests => "grid:guests",
            Self::Guest => "guest",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Deny {
    pub reach: Reach,
    pub why: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CapabilitySet {
    pub credential: Credential,
    pub allow: &'static [Reach],
    pub deny: &'static [Deny],
}

const fn deny(reach: Reach, why: &'static str) -> Deny {
    Deny { reach, why }
}

const PREVIEW_ONLY: &str = "a preview cookie is good for its own label’s preview addresses only";
const KEY_OWN: &str = "a key reaches none of the grid’s own API";
const KEYS_IN_BROWSER: &str = "API keys are made from Settings, in a browser";
const HUB_KEY_OWN: &str = "a deploy key opens its own team’s hub, nothing else";
const MCP_OWN: &str = "an MCP token opens the MCP server of the one address it was given for, nothing else";

use Reach as R;

/// The table. Changing a row is a deliberate act in the PR (`tests/trust.rs` pins it).
pub const CAPABILITIES: [CapabilitySet; 11] = [
    CapabilitySet { credential: Credential::Session, allow: &[R::GridPages, R::GridRoutePage, R::GridTeams], deny: &[] },
    CapabilitySet {
        credential: Credential::Cookie,
        allow: &[R::Box, R::Computer, R::Sandbox, R::EdgeKeys],
        deny: &[deny(
            R::Preview,
            "a preview link, which anything on a box can ask for, must never become a session anywhere else, and the reverse",
        )],
    },
    CapabilitySet {
        credential: Credential::Preview,
        allow: &[R::Preview],
        deny: &[deny(R::Box, PREVIEW_ONLY), deny(R::Computer, PREVIEW_ONLY), deny(R::Sandbox, PREVIEW_ONLY)],
    },
    CapabilitySet {
        credential: Credential::Device,
        allow: &[
            R::GridDevice,
            R::GridKeys,
            R::GridHooks,
            R::GridGuests,
            R::GridReport,
            R::GridPublish,
            R::GridTeams,
            R::GridTunnel,
            R::Box,
            R::Computer,
            R::Sandbox,
        ],
        deny: &[
            deny(R::GridChannels, "a channel’s URL and key are the box’s own word, for its own address"),
            deny(R::EdgeKeys, KEYS_IN_BROWSER),
        ],
    },
    CapabilitySet {
        credential: Credential::Key,
        allow: &[R::Box],
        deny: &[
            deny(R::Computer, "a key opens its user’s own wisp, never a computer"),
            deny(R::Sandbox, "a key opens its user’s own wisp, never a sandbox"),
            deny(R::Preview, "a key opens its user’s own wisp, never a preview"),
            deny(R::GridTunnel, "a key opens its user’s own wisp, never a tunnel"),
            deny(R::GridDevice, KEY_OWN),
            deny(R::GridKeys, "a key can’t manage keys"),
            deny(R::EdgeKeys, KEYS_IN_BROWSER),
            deny(R::GridPublish, KEY_OWN),
            deny(R::GridTeams, KEY_OWN),
            deny(R::GridHooks, "a key opens its user’s own wisp, never a computer’s trigger"),
            deny(R::GridGuests, "a key opens its user’s own wisp, never a link into a computer"),
        ],
    },
    CapabilitySet {
        credential: Credential::HubKey,
        allow: &[R::Box],
        deny: &[
            deny(R::Computer, HUB_KEY_OWN),
            deny(R::Sandbox, HUB_KEY_OWN),
            deny(R::Preview, HUB_KEY_OWN),
            deny(R::GridTunnel, HUB_KEY_OWN),
            deny(R::GridDevice, HUB_KEY_OWN),
            deny(R::GridKeys, "a key can’t manage keys"),
            deny(R::EdgeKeys, HUB_KEY_OWN),
            deny(R::GridPublish, HUB_KEY_OWN),
            deny(R::GridTeams, "a deploy key can’t change who is in a team, or make keys"),
        ],
    },
    // ADR-0156: the edge narrows it further, to `/api/mcp` at the address the token names
    CapabilitySet {
        credential: Credential::Mcp,
        allow: &[R::Box],
        deny: &[
            deny(R::Computer, MCP_OWN),
            deny(R::Sandbox, MCP_OWN),
            deny(R::Preview, MCP_OWN),
            deny(R::GridTunnel, MCP_OWN),
            deny(R::GridDevice, MCP_OWN),
            deny(R::GridKeys, MCP_OWN),
            deny(R::EdgeKeys, MCP_OWN),
            deny(R::GridPublish, MCP_OWN),
            deny(R::GridTeams, MCP_OWN),
            deny(R::GridHooks, MCP_OWN),
            deny(R::GridGuests, MCP_OWN),
        ],
    },
    CapabilitySet {
        credential: Credential::Box,
        allow: &[R::GridChannels, R::GridMailReply, R::GridPublish],
        deny: &[
            deny(
                R::Computer,
                "a box never gets a token for a laptop: anything on a box can read its Box secret, and a prompt injection in a box must never reach a laptop",
            ),
            deny(R::GridReport, "anything on a box can read its Box secret, so it never gets as far as a computer’s report"),
            deny(R::GridTunnel, "anything on a box can read its Box secret, so it can never be a computer"),
            deny(R::GridKeys, "anything on a box can read its Box secret: a cloud wisp’s person makes keys at its edge (/_grid/keys)"),
            deny(R::GridDevice, "anything on a box can read its Box secret: no sign-in links, no computers"),
            deny(R::GridHooks, "anything on a box can read its Box secret, so it never makes a URL that starts work on a laptop"),
            deny(R::GridGuests, "anything on a box can read its Box secret, so it never makes a link into a laptop"),
            deny(R::GridRoutePage, "the bot for `on laptop` is given on the grid’s own origin, out of a box page’s reach"),
            deny(
                R::GridTeams,
                "anything on a box can read its Box secret: who is in a team, and as what, is the person’s to say, from wisp or the grid’s pages",
            ),
        ],
    },
    CapabilitySet {
        credential: Credential::Sandbox,
        allow: &[R::Sandbox],
        deny: &[
            deny(R::GridPublish, "a sandbox has neither a device token nor a Box secret"),
            deny(R::Box, "a sandbox’s token opens that sandbox only"),
            deny(R::Computer, "a sandbox’s token opens that sandbox only"),
        ],
    },
    CapabilitySet { credential: Credential::Hook, allow: &[R::Box], deny: &[] },
    CapabilitySet {
        credential: Credential::Webhook,
        allow: &[R::Inbox, R::Route, R::Trigger, R::Guest],
        deny: &[deny(R::Box, "a channel’s message is held by the grid and delivered; it never signs in to the box")],
    },
];

pub fn capabilities(c: Credential) -> &'static CapabilitySet {
    // CAPABILITIES is in Credential's order; the fallback is unreachable but keeps this panic-free.
    CAPABILITIES.iter().find(|s| s.credential == c).unwrap_or(&CAPABILITIES[0])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    No(String),
}

impl Verdict {
    pub fn ok(&self) -> bool {
        matches!(self, Self::Ok)
    }
}

/// Whether a caller holding `credential` may reach `reach`. Deny beats allow; anything unnamed is denied.
pub fn may(credential: Credential, reach: Reach) -> Verdict {
    let set = capabilities(credential);
    if let Some(d) = set.deny.iter().find(|d| d.reach == reach) {
        return Verdict::No(d.why.to_owned());
    }
    if set.allow.contains(&reach) {
        return Verdict::Ok;
    }
    let name = serde_json::to_value(credential).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    Verdict::No(format!("{name} doesn’t reach {}", reach.name()))
}

mod marks;
pub use marks::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every credential's word on /api/teams: a person's (device, session) only. A box's secret is readable by
    /// anything on the box, so it never adds a member or makes an admin.
    #[test]
    fn teams_are_a_persons_never_a_boxs_or_a_keys() {
        let got: Vec<(Credential, bool)> = Credential::ALL.iter().map(|c| (*c, may(*c, Reach::GridTeams).ok())).collect();
        let want = [
            (Credential::Session, true),
            (Credential::Cookie, false),
            (Credential::Preview, false),
            (Credential::Device, true),
            (Credential::Key, false),
            (Credential::HubKey, false),
            (Credential::Mcp, false),
            (Credential::Box, false),
            (Credential::Sandbox, false),
            (Credential::Hook, false),
            (Credential::Webhook, false),
        ];
        assert_eq!(got, want);
        let why = may(Credential::Box, Reach::GridTeams);
        assert!(matches!(&why, Verdict::No(w) if w.contains("Box secret")), "{why:?}");
        assert!(Reach::ALL.contains(&Reach::GridTeams));
    }

    /// ADR-0156: an MCP token reaches a box's (or hub's) address and nothing of the grid's own, never a computer.
    #[test]
    fn an_mcp_token_reaches_one_address_and_nothing_else() {
        let reached: Vec<Reach> = Reach::ALL.iter().copied().filter(|r| may(Credential::Mcp, *r).ok()).collect();
        assert_eq!(reached, [Reach::Box]);
        assert!(matches!(may(Credential::Mcp, Reach::Computer), Verdict::No(w) if w.contains("MCP token")));
    }

    /// ADR-0147: a computer's trigger URLs are made by wisp on that computer (its device token) only, and a call
    /// reaches a trigger by its URL's token alone: never a box's secret, a key or a sign-in.
    #[test]
    fn trigger_urls_are_made_by_a_device_and_called_by_their_token_only() {
        let made: Vec<Credential> = Credential::ALL.iter().copied().filter(|c| may(*c, Reach::GridHooks).ok()).collect();
        assert_eq!(made, [Credential::Device]);
        let called: Vec<Credential> = Credential::ALL.iter().copied().filter(|c| may(*c, Reach::Trigger).ok()).collect();
        assert_eq!(called, [Credential::Webhook]);
        assert!(matches!(may(Credential::Box, Reach::GridHooks), Verdict::No(w) if w.contains("Box secret")));
        assert!(Reach::ALL.contains(&Reach::GridHooks) && Reach::ALL.contains(&Reach::Trigger));
    }

    /// ADR-0181: a guest link is made by wisp on its computer (its device token) only, and a guest reaches the task by
    /// the link's token alone: never with a box's secret, a key, an MCP token or a sign-in.
    #[test]
    fn guest_links_are_made_by_a_device_and_opened_by_their_token_only() {
        let made: Vec<Credential> = Credential::ALL.iter().copied().filter(|c| may(*c, Reach::GridGuests).ok()).collect();
        assert_eq!(made, [Credential::Device]);
        let opened: Vec<Credential> = Credential::ALL.iter().copied().filter(|c| may(*c, Reach::Guest).ok()).collect();
        assert_eq!(opened, [Credential::Webhook]);
        assert!(matches!(may(Credential::Box, Reach::GridGuests), Verdict::No(w) if w.contains("Box secret")));
    }
}
