//! A team's sign-in being set up in the guided setup (the team page's Sign-in, `/teams/<t>/sso?step=…`): provider,
//! connect and test, who gets in, turn on. Each step writes the draft (`team_sso_draft`), never the live sign-in; its
//! client secret is sealed apart (`sso:client:draft`). **Turn on** checks the whole of it as `set` does and makes it
//! live, and needs a test sign-in that came back since the connection last changed, so a team can't lock itself out
//! with a typo. Editing a live sign-in starts a draft from it (its secret copied).
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{SECRET, Sso, SsoSettings, TeamSso, issuer_ok};
use crate::auth::{Identity, Kind, Provider};
use crate::error::{Result, bad};
use crate::rows::UserRow;

const DRAFT_SECRET: &str = "sso:client:draft";

/// An identity provider the setup knows, for its words and fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub key: &'static str,
    pub name: &'static str,
    pub saml: bool,
    /// the issuer, when it's always the same (Google's)
    pub fixed_issuer: Option<&'static str>,
    /// what the issuer field asks for
    pub issuer_hint: &'static str,
    /// where to click there, one step a line; `{redirect}` is the redirect URI
    pub steps: &'static [&'static str],
    /// what to do for roles by group, or why they can't be had
    pub groups: &'static str,
}

pub const PRESETS: [Preset; 8] = [
    Preset {
        key: "okta",
        name: "Okta",
        saml: false,
        fixed_issuer: None,
        issuer_hint: "Your Okta domain, like https://acme.okta.com",
        steps: &[
            "Applications → **Create App Integration** → **OIDC**, **Web Application**.",
            "Sign-in redirect URI: paste the one below.",
            "Assignments: the people or groups who use wisp. Copy the client ID and secret.",
        ],
        groups: "Sign On → **Groups claim filter**: `groups`, matches regex `.*`.",
    },
    Preset {
        key: "entra",
        name: "Microsoft Entra ID",
        saml: false,
        fixed_issuer: None,
        issuer_hint: "https://login.microsoftonline.com/<tenant ID>/v2.0",
        steps: &[
            "App registrations → **New registration**; platform **Web**, redirect URI: paste the one below.",
            "Certificates & secrets → **New client secret**. Copy it, and the application (client) ID.",
            "Overview: the directory (tenant) ID goes in the issuer.",
        ],
        groups: "Token configuration → **Add groups claim** (Security groups). Entra sends group IDs: name the IDs below.",
    },
    Preset {
        key: "google",
        name: "Google Workspace",
        saml: false,
        fixed_issuer: Some("https://accounts.google.com"),
        issuer_hint: "",
        steps: &[
            "Google Cloud console → APIs & Services → **Credentials** → Create credentials → **OAuth client ID**, Web application.",
            "Authorized redirect URI: paste the one below. Copy the client ID and secret.",
            "OAuth consent screen: **Internal**, so only your Workspace signs in.",
        ],
        groups: "Google doesn't send groups: everyone gets the default role (or use SCIM groups).",
    },
    Preset {
        key: "keycloak",
        name: "Keycloak",
        saml: false,
        fixed_issuer: None,
        issuer_hint: "https://<host>/realms/<realm>",
        steps: &[
            "Clients → **Create client**: OpenID Connect, client authentication on.",
            "Valid redirect URIs: paste the one below. Credentials: copy the client secret.",
        ],
        groups: "Client scopes → dedicated scope → **Add mapper** → Group Membership, token claim name `groups`, full path off.",
    },
    Preset {
        key: "auth0",
        name: "Auth0",
        saml: false,
        fixed_issuer: None,
        issuer_hint: "https://<tenant>.auth0.com",
        steps: &[
            "Applications → **Create Application** → Regular Web Application.",
            "Allowed Callback URLs: paste the one below. Copy the client ID and secret.",
        ],
        groups: "Add a `groups` claim to the ID token with an Action (post-login).",
    },
    Preset {
        key: "jumpcloud",
        name: "JumpCloud",
        saml: false,
        fixed_issuer: Some("https://oauth.id.jumpcloud.com/"),
        issuer_hint: "",
        steps: &[
            "SSO Applications → **Add New Application** → Custom OIDC App.",
            "Redirect URI: paste the one below; client authentication: client secret basic. Copy the ID and secret.",
        ],
        groups: "Attribute mapping: include the user's groups as `groups`.",
    },
    Preset {
        key: "oidc",
        name: "Another OIDC provider",
        saml: false,
        fixed_issuer: None,
        issuer_hint: "The issuer URL (its /.well-known/openid-configuration is under it)",
        steps: &["Make a web app (authorization code flow) with the redirect URI below. Copy its client ID and secret."],
        groups: "Have it send the person's groups in the ID token, under `groups` (or name the claim below).",
    },
    Preset {
        key: "saml",
        name: "Any SAML 2.0 provider",
        saml: true,
        fixed_issuer: None,
        issuer_hint: "Its metadata URL",
        steps: &[
            "Make a SAML app: single sign-on (ACS) URL and audience (entity ID) below; name ID: the email address.",
            "Sign the assertion or the response with RSA-SHA256; leave assertion encryption off.",
            "Copy its metadata URL (or its metadata XML).",
        ],
        groups: "Send an attribute `groups` with the person's groups (Entra: the groups claim; ADFS: a claim rule).",
    },
];

pub fn preset(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.key == key)
}

/// Who a test sign-in came back as.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Tested {
    pub email: String,
    pub email_verified: bool,
    pub groups: Vec<String>,
}

/// A setup on its way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub provider: String,
    pub settings: SsoSettings,
    pub has_metadata: bool,
    pub has_secret: bool,
    pub connected_at: Option<i64>,
    pub tested_at: Option<i64>,
    pub tested_as: Option<Tested>,
}

impl Draft {
    /// The test passed since the connection last changed.
    pub fn tested(&self) -> bool {
        matches!((self.tested_at, self.connected_at), (Some(t), Some(c)) if t >= c)
    }
    pub fn connected(&self) -> bool {
        self.connected_at.is_some() && (self.has_secret || self.has_metadata)
    }
}

/// What the connect step sends.
#[derive(Debug, Clone, Default)]
pub struct Connect {
    pub issuer: String,
    pub client_id: String,
    /// empty: keep the one there is
    pub client_secret: String,
    pub metadata_url: String,
    /// the metadata XML (fetched from the URL by the caller, or pasted)
    pub metadata: Option<String>,
}

/// What the who-gets-in step sends.
#[derive(Debug, Clone, Default)]
pub struct Who {
    pub domains: String,
    /// `group = role`, one a line
    pub group_roles: String,
    pub default_role: String,
    pub groups_claim: String,
    pub email_attribute: String,
    pub required: bool,
    pub session_hours: i64,
    pub scim: bool,
}

impl Sso {
    fn draft_row(&self, team_id: &str) -> Result<Option<Draft>> {
        self.teams.db.with(|c| {
            c.query_row(
                "SELECT provider, settings, saml_metadata IS NOT NULL, has_secret, connected_at, tested_at, tested_as FROM team_sso_draft WHERE team_id = ?1",
                [team_id],
                |r| {
                    let settings: String = r.get(1)?;
                    let tested: Option<String> = r.get(6)?;
                    Ok(Draft {
                        provider: r.get(0)?,
                        settings: serde_json::from_str(&settings).unwrap_or_default(),
                        has_metadata: r.get(2)?,
                        has_secret: r.get::<_, i64>(3)? == 1,
                        connected_at: r.get(4)?,
                        tested_at: r.get(5)?,
                        tested_as: tested.and_then(|t| serde_json::from_str(&t).ok()),
                    })
                },
            )
            .optional()
        })
    }

    /// Whether team `slug` has a setup on its way.
    pub fn has_draft(&self, slug: &str) -> Result<bool> {
        let Some(hub) = self.teams.hub(slug)? else { return Ok(false) };
        Ok(self.draft_row(&hub.team_id)?.is_some())
    }

    /// Team `slug`'s setup on its way: the one there is, else one started from its live sign-in (or empty).
    pub fn draft(&self, actor: &UserRow, slug: &str) -> Result<Draft> {
        let hub = self.owner_of(actor, slug)?;
        if let Some(d) = self.draft_row(&hub.team_id)? {
            return Ok(d);
        }
        let now = self.teams.clock.now_ms();
        let live = self.get(slug)?;
        let (provider, settings, meta, secret) = match &live {
            Some(t) if t.settings.protocol == "saml" => ("saml".to_owned(), t.settings.clone(), self.saml_metadata(slug)?, None),
            Some(t) => ("oidc".to_owned(), t.settings.clone(), None, self.secrets()?.open_secret(&hub.user_id, SECRET)?),
            None => (String::new(), SsoSettings::default(), None, None),
        };
        if let Some(s) = &secret {
            self.secrets()?.seal(&hub.user_id, DRAFT_SECRET, s)?;
        }
        // a live sign-in was tested when it was turned on: its copy starts connected and tested
        let at = live.as_ref().map(|_| now);
        self.teams.db.with(|c| {
            c.execute(
                "INSERT INTO team_sso_draft (team_id, provider, settings, saml_metadata, has_secret, connected_at, tested_at, updated_by, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7, ?8)",
                params![hub.team_id, provider, js(&settings), meta, i64::from(secret.is_some()), at, actor.handle, now],
            )
        })?;
        self.draft_row(&hub.team_id)?.ok_or_else(|| bad("The setup wasn't kept.", 500))
    }

    fn draft_write(&self, actor: &UserRow, slug: &str, f: impl FnOnce(&mut Draft)) -> Result<Draft> {
        let mut d = self.draft(actor, slug)?;
        let hub = self.owner_of(actor, slug)?;
        f(&mut d);
        let now = self.teams.clock.now_ms();
        let tested = d.tested_as.as_ref().map(|t| serde_json::to_string(t).unwrap_or_default());
        self.teams.db.with(|c| {
            c.execute(
                "UPDATE team_sso_draft SET provider = ?1, settings = ?2, has_secret = ?3, connected_at = ?4, tested_at = ?5, tested_as = ?6,
                   updated_by = ?7, updated_at = ?8 WHERE team_id = ?9",
                params![d.provider, js(&d.settings), i64::from(d.has_secret), d.connected_at, d.tested_at, tested, actor.handle, now, hub.team_id],
            )
        })?;
        Ok(d)
    }

    /// Step 1: the provider (`PRESETS`). Another protocol than before needs connecting again.
    pub fn draft_provider(&self, actor: &UserRow, slug: &str, key: &str) -> Result<Draft> {
        let p = preset(key).ok_or_else(|| bad("Pick one of the providers.", 400))?;
        self.draft_write(actor, slug, |d| {
            let protocol = if p.saml { "saml" } else { "oidc" };
            if d.settings.protocol != protocol {
                d.connected_at = None;
                d.tested_at = None;
                d.tested_as = None;
            }
            d.settings.protocol = protocol.into();
            if let Some(i) = p.fixed_issuer {
                d.settings.issuer = i.into();
            }
            if d.settings.label.is_empty() || PRESETS.iter().any(|q| d.settings.label == q.name) {
                d.settings.label = if p.saml { String::new() } else { p.name.into() };
            }
            d.provider = p.key.into();
        })
    }

    /// Step 2: the connection, checked as `set` will check it. It needs testing again after.
    pub fn draft_connect(&self, actor: &UserRow, slug: &str, c: &Connect, dev: bool) -> Result<Draft> {
        let hub = self.owner_of(actor, slug)?;
        let d = self.draft(actor, slug)?;
        let now = self.teams.clock.now_ms();
        if d.settings.protocol == "saml" {
            let meta = c.metadata.clone().filter(|m| !m.trim().is_empty());
            let issuer = match &meta {
                Some(m) => crate::saml::sp::idp(m)?.entity_id,
                None if d.has_metadata => d.settings.issuer.clone(),
                None => return Err(bad("Its metadata URL (or its metadata XML) is needed.", 400)),
            };
            if let Some(m) = &meta {
                self.teams
                    .db
                    .with(|cn| cn.execute("UPDATE team_sso_draft SET saml_metadata = ?1 WHERE team_id = ?2", params![m, hub.team_id]))?;
            }
            return self.draft_write(actor, slug, |d| {
                d.settings.issuer = issuer;
                d.settings.idp_metadata_url = c.metadata_url.trim().into();
                d.has_metadata = true;
                d.connected_at = Some(now);
                // a new connection needs a new test
                d.tested_at = None;
                d.tested_as = None;
            });
        }
        let issuer = issuer_ok(if c.issuer.trim().is_empty() { &d.settings.issuer } else { &c.issuer }, dev)?;
        let id = c.client_id.trim();
        if id.is_empty() || id.len() > 200 {
            return Err(bad("Its client ID is needed.", 400));
        }
        let secret = c.client_secret.trim();
        if secret.is_empty() && !d.has_secret {
            return Err(bad("Its client secret is needed.", 400));
        }
        if !secret.is_empty() {
            self.secrets()?.seal(&hub.user_id, DRAFT_SECRET, secret)?;
        }
        self.draft_write(actor, slug, |d| {
            d.settings.issuer = issuer;
            d.settings.client_id = id.into();
            d.has_secret = true;
            d.connected_at = Some(now);
            // a new connection needs a new test
            d.tested_at = None;
            d.tested_as = None;
        })
    }

    /// The draft as a provider (and its sign-in as a team's, for `admit`), for a test sign-in.
    pub fn draft_for_test(&self, slug: &str) -> Result<(Provider, TeamSso, Option<String>)> {
        let hub = self.teams.hub(slug)?.ok_or_else(|| bad(format!("{slug} has no hub."), 404))?;
        let d = self.draft_row(&hub.team_id)?.filter(Draft::connected).ok_or_else(|| bad("Connect a provider first (step 2).", 409))?;
        let t = TeamSso {
            team_id: hub.team_id.clone(),
            slug: slug.to_owned(),
            hub_user_id: hub.user_id.clone(),
            settings: d.settings.clone(),
            updated_by: String::new(),
            updated_at: 0,
        };
        let id = format!("sso:{slug}");
        if d.settings.protocol == "saml" {
            let meta: Option<String> = self
                .teams
                .db
                .with(|c| c.query_row("SELECT saml_metadata FROM team_sso_draft WHERE team_id = ?1", [&hub.team_id], |r| r.get(0)))?;
            let p = Provider { id, label: "test".into(), client_id: String::new(), client_secret: String::new(), kind: Kind::Saml };
            return Ok((p, t, meta));
        }
        let secret =
            self.secrets()?.open_secret(&hub.user_id, DRAFT_SECRET)?.ok_or_else(|| bad("Its client secret is needed (step 2).", 409))?;
        let p = Provider {
            id,
            label: "test".into(),
            client_id: d.settings.client_id.clone(),
            client_secret: secret,
            kind: Kind::Oidc { issuer: d.settings.issuer.clone(), scope: "openid email profile".into() },
        };
        Ok((p, t, None))
    }

    /// A test sign-in came back as `idn`: kept for the setup to show (nothing else happens).
    pub fn draft_tested(&self, slug: &str, idn: &Identity) -> Result<Tested> {
        let hub = self.teams.hub(slug)?.ok_or_else(|| bad(format!("{slug} has no hub."), 404))?;
        let d = self.draft_row(&hub.team_id)?.ok_or_else(|| bad("The setup is gone: start again.", 409))?;
        let claim = if d.settings.groups_claim.is_empty() { "groups" } else { d.settings.groups_claim.as_str() };
        let t = Tested { email: idn.email.clone(), email_verified: idn.email_verified, groups: super::groups(&idn.claims, claim) };
        let now = self.teams.clock.now_ms();
        let tj = serde_json::to_string(&t).unwrap_or_default();
        self.teams.db.with(|c| {
            c.execute("UPDATE team_sso_draft SET tested_at = ?1, tested_as = ?2 WHERE team_id = ?3", params![now, tj, hub.team_id])
        })?;
        Ok(t)
    }

    /// Step 3: who gets in, as what.
    pub fn draft_who(&self, actor: &UserRow, slug: &str, w: &Who) -> Result<Draft> {
        let mut roles = std::collections::BTreeMap::new();
        for line in w.group_roles.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (g, r) = line
                .rsplit_once('=')
                .or_else(|| line.rsplit_once(':'))
                .ok_or_else(|| bad(format!("“{line}”: a group = a role, like wisp-admins = admin"), 400))?;
            roles.insert(g.trim().to_owned(), r.trim().to_lowercase());
        }
        let d = self.draft(actor, slug)?;
        let mut s = d.settings.clone();
        s.domains = w.domains.split([',', ' ', '\n']).map(str::trim).filter(|x| !x.is_empty()).map(str::to_owned).collect();
        s.group_roles = roles;
        s.default_role.clone_from(&w.default_role);
        if !w.groups_claim.trim().is_empty() {
            s.groups_claim = w.groups_claim.trim().into();
        }
        s.email_attribute = w.email_attribute.trim().into();
        s.required = w.required;
        s.session_hours = w.session_hours;
        s.scim = w.scim;
        // checked now, so step 4 can't fail on it
        let mut probe = s.clone();
        probe.idp_metadata = None;
        probe.issuer = if probe.protocol == "saml" { String::new() } else { "https://probe.example.com".into() };
        probe.client_id = "probe".into();
        let n = probe.checked(true)?;
        s.domains = n.domains;
        s.default_role = n.default_role;
        s.groups_claim = n.groups_claim;
        s.session_hours = n.session_hours;
        s.email_attribute = n.email_attribute;
        self.draft_write(actor, slug, |d| d.settings = s)
    }

    /// Step 4: the setup made live, checked whole; the draft gone.
    pub fn draft_turn_on(&self, actor: &UserRow, slug: &str, dev: bool) -> Result<TeamSso> {
        let hub = self.owner_of(actor, slug)?;
        let d = self.draft_row(&hub.team_id)?.ok_or_else(|| bad("Nothing is being set up.", 409))?;
        if !d.tested() {
            return Err(bad("Test the sign-in first (step 2): it shows who comes back, before anyone depends on it.", 409));
        }
        let mut s = d.settings.clone();
        if s.protocol == "saml" {
            s.idp_metadata = self
                .teams
                .db
                .with(|c| c.query_row("SELECT saml_metadata FROM team_sso_draft WHERE team_id = ?1", [&hub.team_id], |r| r.get(0)))?;
        } else {
            s.client_secret = self.secrets()?.open_secret(&hub.user_id, DRAFT_SECRET)?;
        }
        let t = self.set(actor, slug, s, dev)?;
        self.draft_discard(actor, slug)?;
        Ok(t)
    }

    /// The setup dropped (the live sign-in, if any, untouched).
    pub fn draft_discard(&self, actor: &UserRow, slug: &str) -> Result<()> {
        let hub = self.owner_of(actor, slug)?;
        self.teams.db.with(|c| c.execute("DELETE FROM team_sso_draft WHERE team_id = ?1", [&hub.team_id]))?;
        if let Ok(s) = self.secrets() {
            s.drop_secret(&hub.user_id, DRAFT_SECRET)?;
        }
        Ok(())
    }
}

fn js<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

#[cfg(test)]
#[path = "team_sso_draft_tests.rs"]
mod tests;
