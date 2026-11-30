//! A team's own sign-in (ADR-0152): an `OpenID` Connect issuer the team's owners set (Okta, Microsoft Entra, Google
//! Workspace, Keycloak, Auth0…), offered at `/sso/<team>` as the provider `sso:<team>`. Its client secret is sealed on
//! the hub's account (`secrets.rs`); every other setting is a `team_sso` row.
//!
//! Who it lets in, and as what ([`TeamSso::admit`]):
//! - `domains`: the verified email's domain must be one of them (none: anyone the issuer signs in);
//! - with SCIM on (`scim.rs`), only someone the team's provider pushed here, active;
//! - the role: the highest `groupRoles` names for one of the person's groups (the ID token's `groupsClaim`, and their
//!   SCIM groups), else `defaultRole`; `none` refuses anyone no group names. An owner stays owner whatever it says.
//!
//! The issuer is the team's, not the grid's, so it's trusted for that team only: its emails never let anyone in to the
//! grid (`accounts.rs` `allowed`) and never link to an account by address. Someone already here connects it to their
//! account once (signed in, `?link=1`), or it makes an account the team manages (`users.managed_by`).
//!
//! `required`: the team's hub, its API and its shares count a member only while their sign-in with it is younger than
//! `sessionHours` (`teams.rs` `role`); owners always count, so a broken issuer can't lock the team out of this.
use std::collections::BTreeMap;
use std::sync::Arc;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::{Identity, Kind, Provider};
use crate::error::{Result, bad};
use crate::rows::UserRow;
use crate::secrets::Secrets;
use crate::teams::{Role, Teams};

/// The sealed client secret's purpose, on the hub's account.
const SECRET: &str = "sso:client";
/// A required sign-in's default and longest life, in hours.
pub const SESSION_HOURS: i64 = 168;
const MAX_SESSION_HOURS: i64 = 720;

/// A team's sign-in as its owners set it, and as `wisp team sso` and the API show it (never the secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct SsoSettings {
    /// `https://acme.okta.com`, `https://login.microsoftonline.com/<tenant>/v2.0`, …
    pub issuer: String,
    pub client_id: String,
    /// write-only: set on the first `PUT`, kept when a later one leaves it out
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// the sign-in button's words ("Acme SSO")
    pub label: String,
    /// verified email domains it lets in (none: anyone it signs in)
    pub domains: Vec<String>,
    pub required: bool,
    /// owner is never given: `admin`, `member`, `viewer` or `none`
    pub default_role: String,
    pub groups_claim: String,
    /// an identity provider's group name → a role (`admin`, `member`, `viewer`)
    pub group_roles: BTreeMap<String, String>,
    pub session_hours: i64,
    /// SCIM 2.0 decides who's in (`scim.rs`)
    pub scim: bool,
    /// `oidc` (the default) or `saml` (ADR-0154)
    pub protocol: String,
    /// SAML: the identity provider's metadata XML (write-only: kept, shown as its entity ID and sign-on URL)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idp_metadata: Option<String>,
    /// SAML: where its metadata is (fetched when set)
    pub idp_metadata_url: String,
    /// SAML: the attribute the address is under (`email`, `mail`, or the `NameID`, unless said)
    pub email_attribute: String,
}

/// A team's sign-in, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamSso {
    pub team_id: String,
    pub slug: String,
    pub hub_user_id: String,
    pub settings: SsoSettings,
    pub updated_by: String,
    pub updated_at: i64,
}

fn role_word(w: &str, what: &str) -> Result<Option<Role>> {
    match w {
        "none" => Ok(None),
        "admin" | "member" | "viewer" => Ok(Role::parse(w)),
        _ => Err(bad(format!("{what}: admin, member, viewer or none (an owner is made by hand)."), 400)),
    }
}

/// Whether `host` may be an issuer's: a name, or a public address (never this machine, its network or the cloud's
/// metadata address). `http` only for a development grid.
pub fn issuer_ok(issuer: &str, dev: bool) -> Result<String> {
    let u = url::Url::parse(issuer.trim()).map_err(|_| bad("issuer: the provider's URL, like https://acme.okta.com", 400))?;
    if !(u.scheme() == "https" || (dev && u.scheme() == "http")) {
        return Err(bad("issuer: an https URL.", 400));
    }
    if u.query().is_some() || u.fragment().is_some() || !u.username().is_empty() || u.password().is_some() {
        return Err(bad("issuer: no query, fragment or user in it.", 400));
    }
    match u.host() {
        Some(url::Host::Domain(d)) if dev || (d.contains('.') && !d.ends_with(".localhost") && !d.ends_with(".internal")) => {}
        Some(url::Host::Ipv4(ip)) if dev || crate::public_http::public_ip(ip.into()) => {}
        Some(url::Host::Ipv6(ip)) if dev || crate::public_http::public_ip(ip.into()) => {}
        _ => return Err(bad("issuer: a public address.", 400)),
    }
    Ok(u.as_str().trim_end_matches('/').to_owned())
}

impl SsoSettings {
    /// The settings checked and tidied: refused with a sentence saying what's wrong.
    pub fn checked(mut self, dev: bool) -> Result<Self> {
        self.protocol = match self.protocol.trim() {
            "" | "oidc" => "oidc".into(),
            "saml" => "saml".into(),
            _ => return Err(bad("protocol: oidc or saml.", 400)),
        };
        self.email_attribute = self.email_attribute.trim().chars().take(200).collect();
        if self.protocol == "saml" {
            // the issuer is the metadata's entity ID; no client, no secret (the IdP's certificates sign)
            if let Some(m) = &self.idp_metadata {
                let idp = crate::saml::sp::idp(m)?;
                if !dev && !idp.sso_url.starts_with("https://") {
                    return Err(bad("The metadata's sign-on URL isn't https.", 400));
                }
                self.issuer = idp.entity_id;
            }
            self.client_id.clear();
            self.client_secret = None;
            return self.checked_common();
        }
        self.idp_metadata = None;
        self.idp_metadata_url.clear();
        self.issuer = issuer_ok(&self.issuer, dev)?;
        let id = self.client_id.trim().to_owned();
        self.client_id = id;
        if self.client_id.is_empty() || self.client_id.len() > 200 {
            return Err(bad("clientId: the app's client id at your identity provider.", 400));
        }
        if let Some(s) = &self.client_secret
            && (s.trim().is_empty() || s.len() > 4096)
        {
            return Err(bad("clientSecret: the app's client secret.", 400));
        }
        self.checked_common()
    }

    /// What both protocols check: the label, domains, roles and session length.
    fn checked_common(mut self) -> Result<Self> {
        self.label = self.label.trim().chars().take(40).collect();
        let mut domains = Vec::new();
        for d in &self.domains {
            let d = d.trim().trim_start_matches('@').to_ascii_lowercase();
            if !d.contains('.') || d.len() > 253 || !d.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
                return Err(bad(format!("domains: {d} isn't a domain."), 400));
            }
            if !domains.contains(&d) {
                domains.push(d);
            }
        }
        self.domains = domains;
        if self.default_role.is_empty() {
            "member".clone_into(&mut self.default_role);
        }
        role_word(&self.default_role, "defaultRole")?;
        if self.groups_claim.trim().is_empty() {
            "groups".clone_into(&mut self.groups_claim);
        }
        self.groups_claim = self.groups_claim.trim().chars().take(100).collect();
        for (g, r) in &self.group_roles {
            if g.is_empty() || g.len() > 200 {
                return Err(bad("groupRoles: each group's name, 1 to 200 characters.", 400));
            }
            if role_word(r, &format!("groupRoles.{g}"))?.is_none() {
                return Err(bad(format!("groupRoles.{g}: admin, member or viewer."), 400));
            }
        }
        if self.session_hours == 0 {
            self.session_hours = SESSION_HOURS;
        }
        if !(1..=MAX_SESSION_HOURS).contains(&self.session_hours) {
            return Err(bad(format!("sessionHours: 1 to {MAX_SESSION_HOURS}."), 400));
        }
        Ok(self)
    }
}

/// Teams' sign-ins: kept in `team_sso`, their secrets sealed.
#[derive(Debug, Clone)]
pub struct Sso {
    pub teams: Teams,
    pub secrets: Option<Arc<Secrets>>,
}

impl Sso {
    fn secrets(&self) -> Result<&Secrets> {
        self.secrets.as_deref().ok_or_else(|| bad("This grid has no master key, so teams can't keep a sign-in's secret on it.", 503))
    }

    /// Team `slug`'s sign-in, when it has one.
    pub fn get(&self, slug: &str) -> Result<Option<TeamSso>> {
        self.teams.db.with(|c| {
            c.query_row(
                "SELECT s.team_id, t.slug, coalesce(t.hub_user_id, ''), s.issuer, s.client_id, s.label, s.domains, s.required,
                   s.default_role, s.groups_claim, s.group_roles, s.session_hours, s.scim, s.updated_by, s.updated_at,
                   s.protocol, s.saml_metadata_url, s.email_attribute
                 FROM team_sso s JOIN teams t ON t.id = s.team_id WHERE t.slug = ?1",
                [slug],
                |r| {
                    let js = |i: usize| -> rusqlite::Result<String> { r.get(i) };
                    Ok(TeamSso {
                        team_id: r.get(0)?,
                        slug: r.get(1)?,
                        hub_user_id: r.get(2)?,
                        settings: SsoSettings {
                            issuer: r.get(3)?,
                            client_id: r.get(4)?,
                            client_secret: None,
                            label: r.get(5)?,
                            domains: serde_json::from_str(&js(6)?).unwrap_or_default(),
                            required: r.get::<_, i64>(7)? == 1,
                            default_role: r.get(8)?,
                            groups_claim: r.get(9)?,
                            group_roles: serde_json::from_str(&js(10)?).unwrap_or_default(),
                            session_hours: r.get(11)?,
                            scim: r.get::<_, i64>(12)? == 1,
                            protocol: r.get(15)?,
                            idp_metadata: None,
                            idp_metadata_url: r.get(16)?,
                            email_attribute: r.get(17)?,
                        },
                        updated_by: r.get(13)?,
                        updated_at: r.get(14)?,
                    })
                },
            )
            .optional()
        })
    }

    fn owner_of(&self, actor: &UserRow, slug: &str) -> Result<crate::hubs::Hub> {
        if !self.teams.sso() {
            return Err(bad("Teams' own sign-in is off on this grid (grid.json auth.teamSso).", 403));
        }
        if self.teams.role(&actor.id, slug)? != Some(Role::Owner) {
            return Err(bad(format!("Only an owner of {slug} sets its sign-in."), 403));
        }
        self.teams.hub(slug)?.ok_or_else(|| bad(format!("{slug} has no hub yet: wisp team hub {slug}"), 409))
    }

    /// `actor` (an owner) sets team `slug`'s sign-in. The secret is needed the first time, kept after.
    pub fn set(&self, actor: &UserRow, slug: &str, s: SsoSettings, dev: bool) -> Result<TeamSso> {
        let hub = self.owner_of(actor, slug)?;
        let mut s = s.checked(dev)?;
        let had = self.get(slug)?;
        if s.protocol == "saml" {
            // the metadata is needed the first time it's SAML, and kept when a later change leaves it out
            if s.idp_metadata.is_none() {
                let kept = self.saml_metadata(slug)?.filter(|_| had.as_ref().is_some_and(|h| h.settings.protocol == "saml"));
                let kept = kept.ok_or_else(|| {
                    bad("idpMetadata or idpMetadataUrl: needed the first time (your identity provider's SAML metadata).", 400)
                })?;
                s.issuer = crate::saml::sp::idp(&kept)?.entity_id;
                s.idp_metadata = Some(kept);
            }
        } else {
            match &s.client_secret {
                Some(secret) => self.secrets()?.seal(&hub.user_id, SECRET, secret.trim())?,
                None if had.as_ref().is_none_or(|h| h.settings.protocol != "oidc") => {
                    return Err(bad("clientSecret: needed the first time (from your identity provider's app).", 400));
                }
                None => {}
            }
        }
        let now = self.teams.clock.now_ms();
        self.teams.db.with(|c| {
            c.execute(
                "INSERT INTO team_sso (team_id, issuer, client_id, label, domains, required, default_role, groups_claim, group_roles,
                   session_hours, scim, updated_by, updated_at, protocol, saml_metadata, saml_metadata_url, email_attribute)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                 ON CONFLICT (team_id) DO UPDATE SET issuer = excluded.issuer, client_id = excluded.client_id, label = excluded.label,
                   domains = excluded.domains, required = excluded.required, default_role = excluded.default_role,
                   groups_claim = excluded.groups_claim, group_roles = excluded.group_roles, session_hours = excluded.session_hours,
                   scim = excluded.scim, updated_by = excluded.updated_by, updated_at = excluded.updated_at,
                   protocol = excluded.protocol, saml_metadata = excluded.saml_metadata,
                   saml_metadata_url = excluded.saml_metadata_url, email_attribute = excluded.email_attribute",
                params![
                    hub.team_id,
                    s.issuer,
                    s.client_id,
                    s.label,
                    js(&s.domains),
                    i64::from(s.required),
                    s.default_role,
                    s.groups_claim,
                    js(&s.group_roles),
                    s.session_hours,
                    i64::from(s.scim),
                    actor.handle,
                    now,
                    s.protocol,
                    s.idp_metadata,
                    s.idp_metadata_url,
                    s.email_attribute
                ],
            )?;
            crate::rows::find::audit(
                c,
                Some(&actor.id),
                "team.sso.set",
                Some(&serde_json::json!({ "team": slug, "issuer": s.issuer, "protocol": s.protocol })),
                now,
            )
        })?;
        self.get(slug)?.ok_or_else(|| bad("The sign-in wasn't kept.", 500))
    }

    /// `actor` (an owner) takes team `slug`'s sign-in out: its members sign in as they did before.
    pub fn delete(&self, actor: &UserRow, slug: &str) -> Result<bool> {
        let hub = self.owner_of(actor, slug)?;
        let now = self.teams.clock.now_ms();
        let n = self.teams.db.with(|c| {
            let n = c.execute("DELETE FROM team_sso WHERE team_id = ?1", [&hub.team_id])?;
            crate::rows::find::audit(c, Some(&actor.id), "team.sso.delete", Some(&serde_json::json!({ "team": slug })), now)?;
            Ok(n)
        })?;
        if let Ok(s) = self.secrets() {
            s.drop_secret(&hub.user_id, SECRET)?;
        }
        Ok(n > 0)
    }

    /// Team `slug`'s SAML identity provider's metadata, as kept.
    pub fn saml_metadata(&self, slug: &str) -> Result<Option<String>> {
        self.teams.db.with(|c| {
            c.query_row("SELECT s.saml_metadata FROM team_sso s JOIN teams t ON t.id = s.team_id WHERE t.slug = ?1", [slug], |r| r.get(0))
                .optional()
                .map(Option::flatten)
        })
    }

    /// Team `slug`'s SAML identity provider (ADR-0154), when its sign-in is SAML and on.
    pub fn saml_idp(&self, slug: &str) -> Result<Option<(crate::saml::sp::Idp, TeamSso)>> {
        if !self.teams.sso() {
            return Ok(None);
        }
        let Some(t) = self.get(slug)?.filter(|t| t.settings.protocol == "saml") else { return Ok(None) };
        let m = self.saml_metadata(slug)?.ok_or_else(|| bad(format!("{slug}'s SAML sign-in has no metadata: set it again."), 409))?;
        Ok(Some((crate::saml::sp::idp(&m)?, t)))
    }

    /// Team `slug`'s sign-in as a provider (`sso:<slug>`), its secret opened; None when it has none, or it's off here.
    pub fn provider(&self, slug: &str) -> Result<Option<(Provider, TeamSso)>> {
        if !self.teams.sso() {
            return Ok(None);
        }
        let Some(t) = self.get(slug)? else { return Ok(None) };
        let label = if t.settings.label.is_empty() { format!("{slug} SSO") } else { t.settings.label.clone() };
        if t.settings.protocol == "saml" {
            let p = Provider { id: format!("sso:{slug}"), label, client_id: String::new(), client_secret: String::new(), kind: Kind::Saml };
            return Ok(Some((p, t)));
        }
        let secret = self
            .secrets()?
            .open_secret(&t.hub_user_id, SECRET)?
            .ok_or_else(|| bad(format!("{slug}'s sign-in has no secret: set it again."), 409))?;
        let p = Provider {
            id: format!("sso:{slug}"),
            label,
            client_id: t.settings.client_id.clone(),
            client_secret: secret,
            kind: Kind::Oidc { issuer: t.settings.issuer.clone(), scope: "openid email profile".into() },
        };
        Ok(Some((p, t)))
    }
}

/// An identity's groups, from the claim the team named (a list of names, or one), never lower-cased: providers' group names
/// are compared as written.
pub fn groups(claims: &Value, claim: &str) -> Vec<String> {
    match claims.get(claim) {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

impl TeamSso {
    /// The role `groups` give: the highest any names, else the default; None: nobody let them in.
    pub fn role_for(&self, groups: &[String]) -> Option<Role> {
        let named = groups.iter().filter_map(|g| self.settings.group_roles.get(g)).filter_map(|r| Role::parse(r)).max();
        named.or_else(|| role_word(&self.settings.default_role, "").ok().flatten())
    }

    /// Whether this identity may come in through the team's sign-in, and as what. `extra` are their SCIM groups.
    pub fn admit(&self, idn: &Identity, extra: &[String]) -> Result<Role> {
        if !self.settings.domains.is_empty() {
            let domain = idn.email.rsplit_once('@').map(|(_, d)| d.to_ascii_lowercase()).unwrap_or_default();
            if !idn.email_verified || !self.settings.domains.contains(&domain) {
                return Err(bad(format!("{}'s sign-in lets in addresses at {} only.", self.slug, self.settings.domains.join(", ")), 403));
            }
        }
        let mut gs = groups(&idn.claims, &self.settings.groups_claim);
        gs.extend(extra.iter().cloned());
        self.role_for(&gs).ok_or_else(|| bad(format!("None of your groups is let in to {}. Ask its owners.", self.slug), 403))
    }
}

/// A value as its JSON text, for a column.
fn js<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

#[path = "team_sso_draft.rs"]
mod draft;
pub use draft::{Connect, Draft, PRESETS, Preset, Tested, Who, preset};

#[cfg(test)]
#[path = "team_sso_tests.rs"]
pub(crate) mod tests;
