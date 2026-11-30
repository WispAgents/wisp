//! A team's own sign-in at the edge (ADR-0152, `team_sso.rs`, `scim.rs`).
//!
//! | route | who | what |
//! |---|---|---|
//! | `GET /sso?team=<t>`, `GET /sso/<t>[?return=…&link=1]` | anyone | out to team `t`'s identity provider |
//! | `GET /api/teams/<t>/sso` | owner, admin | its sign-in (never the secret), its callback and SCIM URLs |
//! | `PUT /api/teams/<t>/sso` `{issuer, clientId, clientSecret?, …}` | owner | set it |
//! | `DELETE /api/teams/<t>/sso` | owner | take it out |
//! | `GET·POST /api/teams/<t>/scim/tokens`, `DELETE …/tokens/<id>` | owner | SCIM tokens (a new one said once) |
//!
//! The callback is `edge_signin.rs`'s, with `sso:<t>` as the provider: [`Grid::sso_admit`] decides who it lets in and
//! as what before any account is made, [`Grid::sso_joined`] puts them in the team after.
use http::{HeaderMap, Method};
use rusqlite::params;
use serde_json::{Map, Value, json};

use super::{Grid, query};
use crate::auth::Identity;
use crate::error::{Result, bad};
use crate::http::{Resp, encode_component, html, json, redirect, safe_path};
use crate::pages::{self, MessagePage, Tone};
use crate::rows::UserRow;
use crate::team_sso::{SsoSettings, TeamSso};
use crate::teams::Role;

/// Who a team's sign-in lets in, decided before their account is made or found.
#[derive(Debug, Clone)]
pub(super) struct Admit {
    role: Role,
    /// their SCIM user, when the team's provider keeps them here
    scim: Option<String>,
}

impl Grid {
    /// `/sso…`; None for any other path.
    pub(super) fn sso_pages(&self, method: &Method, parts: &[&str], q: &str) -> Option<Resp> {
        if *method != Method::GET {
            return None;
        }
        let ret = safe_path(&query(q, "return").unwrap_or_default(), "/").to_owned();
        match parts {
            ["sso"] => {
                let team = query(q, "team").unwrap_or_default().trim().to_ascii_lowercase();
                if team.is_empty() {
                    return Some(redirect("/signin#sso", &[]));
                }
                Some(redirect(&format!("/sso/{}?return={}", encode_component(&team), encode_component(&ret)), &[]))
            }
            ["sso", slug] => Some(self.sso_go(slug, &ret, query(q, "link").as_deref() == Some("1"))),
            _ => None,
        }
    }

    fn sso_go(&self, slug: &str, ret: &str, link: bool) -> Resp {
        match self.sso.provider(slug) {
            Ok(Some(_)) => {
                let link = if link { "&link=1" } else { "" };
                redirect(&format!("/auth/{}/start?return={}{link}", encode_component(&format!("sso:{slug}")), encode_component(ret)), &[])
            }
            Ok(None) | Err(_) => html(
                404,
                pages::message_page(
                    &self.page,
                    &MessagePage {
                        title: "No SSO for that team".into(),
                        text: format!("{slug} doesn't sign in with its own SSO on this grid. Check its name, or sign in another way."),
                        link: Some(("/signin".into(), "Back".into())),
                        tone: Tone::Plain,
                        user: None,
                    },
                ),
                &[],
            ),
        }
    }

    /// Whether `idn`, back from team `t`'s provider, may come in, and as what: its SCIM user active (when SCIM is on),
    /// its address in the team's domains, a role its groups (or the default) give.
    pub(super) fn sso_admit(&self, t: &TeamSso, idn: &Identity) -> Result<Admit> {
        let (scim, extra) = if t.settings.scim {
            match self.scim.active_for(t, idn)? {
                Some((id, groups)) => (Some(id), groups),
                None => return Err(bad(format!("{}'s identity provider hasn't given you wisp. Ask its admins.", t.slug), 403)),
            }
        } else {
            (None, Vec::new())
        };
        Ok(Admit { role: t.admit(idn, &extra)?, scim })
    }

    /// `user` came in through team `t`'s sign-in: in the team with the role it gave (an owner stays owner), and linked to
    /// their SCIM user.
    pub(super) fn sso_joined(&self, t: &TeamSso, user: &UserRow, a: &Admit) -> Result<()> {
        if let Some(s) = &a.scim {
            self.scim.link(s, &user.id)?;
        }
        let now = self.clock.now_ms();
        self.db.with(|c| {
            c.execute(
                "INSERT INTO team_members (team_id, user_id, role, created_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (team_id, user_id) DO UPDATE SET role = CASE WHEN team_members.role = 'owner' THEN 'owner' ELSE excluded.role END",
                params![t.team_id, user.id, a.role.as_str(), now],
            )?;
            crate::rows::find::audit(c, Some(&user.id), "team.sso.join", Some(&json!({ "team": t.slug, "role": a.role.as_str() })), now)
        })?;
        Ok(())
    }

    fn sso_view(&self, slug: &str, t: Option<&TeamSso>) -> Value {
        let base = &self.cfg.public_url;
        json!({
            "team": slug,
            "enabled": self.teams.sso(),
            "settings": t.map(|t| serde_json::to_value(&t.settings).unwrap_or_default()),
            "updatedBy": t.map(|t| t.updated_by.clone()),
            "updatedAt": t.map(|t| t.updated_at),
            "callback": format!("{base}/auth/{}/callback", encode_component(&format!("sso:{slug}"))),
            "signIn": format!("{base}/sso/{slug}"),
            "scimUrl": format!("{base}/scim/v2/{slug}"),
            // SAML (ADR-0154): what the team's identity provider is given
            "saml": {
                "entityId": format!("{base}/saml/{slug}"),
                "acsUrl": format!("{base}/saml/{slug}/acs"),
                "metadataUrl": format!("{base}/saml/{slug}"),
            },
        })
    }

    /// SAML settings with an `idpMetadataUrl` and no `idpMetadata`: the metadata fetched now (public https only, as an
    /// issuer is: `public_http.rs`), 1 MB at most.
    async fn saml_metadata_fetched(&self, mut s: SsoSettings) -> Result<SsoSettings> {
        if s.protocol != "saml" || s.idp_metadata.is_some() || s.idp_metadata_url.trim().is_empty() {
            return Ok(s);
        }
        let url = s.idp_metadata_url.trim().to_owned();
        let (status, body) = self
            .signin
            .team_http()
            .call("GET", &url, vec![("accept".into(), "application/samlmetadata+xml, application/xml, text/xml".into())], None)
            .await
            .map_err(|e| bad(format!("idpMetadataUrl: couldn't fetch it ({e})."), 400))?;
        if !(200..300).contains(&status) {
            return Err(bad(format!("idpMetadataUrl: it answered HTTP {status}."), 400));
        }
        s.idp_metadata = Some(String::from_utf8(body).map_err(|_| bad("idpMetadataUrl: that isn't XML.", 400))?);
        Ok(s)
    }

    /// `/api/teams/<slug>/sso` and `…/scim/tokens…`, for `me` (a person's credential, checked by the caller).
    pub(super) async fn team_sso_api(
        &self,
        method: &Method,
        me: &UserRow,
        slug: &str,
        rest: &[&str],
        b: &Map<String, Value>,
    ) -> Result<Resp> {
        match (method.as_str(), rest) {
            ("GET", ["sso"]) => {
                if !self.teams.role(&me.id, slug)?.is_some_and(Role::manages) {
                    return Err(bad(format!("Only an owner or admin of {slug} sees its sign-in."), 403));
                }
                Ok(json(200, &self.sso_view(slug, self.sso.get(slug)?.as_ref())))
            }
            ("PUT", ["sso"]) => {
                let s: SsoSettings =
                    serde_json::from_value(Value::Object(b.clone())).map_err(|e| bad(format!("Team sign-in: {e}"), 400))?;
                let s = self.saml_metadata_fetched(s).await?;
                let t = self.sso.set(me, slug, s, self.cfg.auth.dev)?;
                if let Ok(Some(hub)) = self.teams.hub(slug) {
                    self.telemetry.team(
                        "grid_team_sso_set",
                        Some(&me.id),
                        &hub.team_id,
                        json!({ "required": t.settings.required, "scim": t.settings.scim }),
                    );
                }
                Ok(json(200, &self.sso_view(slug, Some(&t))))
            }
            ("DELETE", ["sso"]) => Ok(json(200, &json!({ "removed": self.sso.delete(me, slug)? }))),
            ("GET", ["scim", "tokens"]) => {
                Ok(json(200, &json!({ "tokens": self.scim.tokens(me, slug)?, "url": format!("{}/scim/v2/{slug}", self.cfg.public_url) })))
            }
            ("POST", ["scim", "tokens"]) => {
                let (mut v, token) = self.scim.token_create(me, slug)?;
                v["token"] = json!(token);
                v["url"] = json!(format!("{}/scim/v2/{slug}", self.cfg.public_url));
                Ok(json(201, &v))
            }
            ("DELETE", ["scim", "tokens", id]) => Ok(json(200, &json!({ "revoked": self.scim.token_revoke(me, slug, id)? }))),
            _ => Ok(json(404, &json!({ "error": "not found" }))),
        }
    }

    /// What the team's page says about its sign-in.
    pub(super) fn sso_row(&self, slug: &str) -> Result<crate::pages::SsoRow> {
        let v = self.sso_view(slug, self.sso.get(slug)?.as_ref());
        let t = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
        let c = &v["settings"];
        Ok(crate::pages::SsoRow {
            on: self.teams.sso(),
            issuer: c["issuer"].as_str().map(str::to_owned),
            domains: c["domains"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
            required: c["required"] == true,
            scim: c["scim"] == true,
            callback: t("callback"),
            saml: (c["protocol"] == "saml").then(|| {
                let s = |k: &str| v["saml"][k].as_str().unwrap_or_default().to_owned();
                (s("acsUrl"), s("entityId"))
            }),
            scim_url: t("scimUrl"),
            sign_in: t("signIn"),
        })
    }

    /// The headers' bearer, for SCIM.
    pub(super) fn bearer(h: &HeaderMap) -> String {
        let a = crate::http::header_str(h, "authorization");
        a.strip_prefix("Bearer ").or_else(|| a.strip_prefix("bearer ")).unwrap_or_default().trim().to_owned()
    }
}

#[cfg(test)]
#[path = "edge_team_sso_tests.rs"]
pub(crate) mod tests;
