//! The guided setup of a team's own sign-in on its page (`team_sso_draft.rs`, `pages/teams_sso_setup.rs`):
//!
//! | route | what |
//! |---|---|
//! | `GET /teams/<t>/sso?step=1…4` | a step, for an owner |
//! | `POST /teams/<t>/sso/provider` `{provider}` | step 1 |
//! | `POST /teams/<t>/sso/connect` `{issuer, clientId, clientSecret, metadataUrl, metadata, then}` | step 2; `then=test` tests it |
//! | `GET /teams/<t>/sso/test` | out to the provider as a test: who comes back is kept, nobody is signed in |
//! | `POST /teams/<t>/sso/who` | step 3 |
//! | `POST /teams/<t>/sso/on` | step 4: live |
//! | `POST /teams/<t>/sso/discard`, `…/off` | the setup dropped; the live sign-in turned off |
//!
//! A test comes back through the ordinary callback (or ACS), the same redirect URI the provider has, marked `test` on its
//! flow: `edge_signin.rs` hands it here (`sso_test_back`), and the browser lands on step 2 with the result.
use serde_json::{Map, Value};

use super::Grid;
use crate::auth::{FLOW_COOKIE, Identity, Kind};
use crate::error::{Result, bad};
use crate::http::{CookieOptions, Resp, add_cookie, cookie, encode_component, redirect};
use crate::pages::SsoSetup;
use crate::rows::UserRow;
use crate::team_sso::{Connect, TeamSso, Who};

fn s(b: &Map<String, Value>, k: &str) -> String {
    b.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

impl Grid {
    /// Step `step` of team `slug`'s setup, for `u` (an owner).
    pub(super) fn sso_setup_view(&self, u: &UserRow, slug: &str, step: u8) -> Result<SsoSetup> {
        let d = self.sso.draft(u, slug)?;
        let base = &self.cfg.public_url;
        let preview = d.tested_as.as_ref().map(|t| {
            // as step 3 shows it before it's saved: member by default, groups under `groups`
            let mut settings = d.settings.clone();
            if settings.default_role.is_empty() {
                "member".clone_into(&mut settings.default_role);
            }
            if settings.groups_claim.is_empty() {
                "groups".clone_into(&mut settings.groups_claim);
            }
            let team = TeamSso {
                team_id: String::new(),
                slug: slug.to_owned(),
                hub_user_id: String::new(),
                settings,
                updated_by: String::new(),
                updated_at: 0,
            };
            let idn = Identity {
                email: t.email.clone(),
                email_verified: t.email_verified,
                claims: serde_json::json!({ team.settings.groups_claim.as_str(): t.groups }),
                ..Identity::default()
            };
            team.admit(&idn, &[]).map_or_else(|e| format!("not let in ({e})"), |r| r.as_str().to_owned())
        });
        let st = &d.settings;
        Ok(SsoSetup {
            step: if d.provider.is_empty() { 1 } else { step },
            provider: d.provider.clone(),
            saml: st.protocol == "saml",
            connected: d.connected(),
            tested: d.tested(),
            tested_as: d.tested_as.clone(),
            preview,
            issuer: st.issuer.clone(),
            client_id: st.client_id.clone(),
            has_secret: d.has_secret,
            metadata_url: st.idp_metadata_url.clone(),
            has_metadata: d.has_metadata,
            domains: st.domains.join(", "),
            group_roles: st.group_roles.iter().map(|(g, r)| format!("{g} = {r}")).collect::<Vec<_>>().join("\n"),
            default_role: if st.default_role.is_empty() { "member".into() } else { st.default_role.clone() },
            groups_claim: if st.groups_claim.is_empty() { "groups".into() } else { st.groups_claim.clone() },
            email_attribute: st.email_attribute.clone(),
            required: st.required,
            session_hours: if st.session_hours == 0 { 168 } else { st.session_hours },
            scim: st.scim,
            live: self.sso.get(slug)?.is_some(),
            redirect_uri: format!("{base}/auth/{}/callback", encode_component(&format!("sso:{slug}"))),
            acs: format!("{base}/saml/{slug}/acs"),
            entity_id: format!("{base}/saml/{slug}"),
            sign_in: format!("{base}/sso/{slug}"),
        })
    }

    /// A setup form (`POST /teams/<t>/sso/<what>`): back to the step it leads to.
    pub(super) async fn sso_setup_form(&self, u: &UserRow, slug: &str, what: &str, b: &Map<String, Value>) -> Result<Resp> {
        let page = |n: u8| format!("/teams/{slug}/sso?step={n}");
        let dev = self.cfg.auth.dev;
        Ok(match what {
            "provider" => {
                let d = self.sso.draft_provider(u, slug, &s(b, "provider"))?;
                self.back(&page(2), &format!("{}: connect it.", crate::team_sso::preset(&d.provider).map_or("", |p| p.name)), false)
            }
            "connect" => {
                let mut c = Connect {
                    issuer: s(b, "issuer"),
                    client_id: s(b, "clientId"),
                    client_secret: s(b, "clientSecret"),
                    metadata_url: s(b, "metadataUrl"),
                    metadata: Some(s(b, "metadata")).filter(|m| !m.is_empty()),
                };
                if c.metadata.is_none() && !c.metadata_url.is_empty() {
                    c.metadata = Some(self.fetch_metadata(&c.metadata_url).await?);
                }
                self.sso.draft_connect(u, slug, &c, dev)?;
                if s(b, "then") == "test" {
                    return Ok(redirect(&format!("/teams/{slug}/sso/test"), &[]));
                }
                self.back(&page(2), "Saved. Test it before going on.", false)
            }
            "who" => {
                let w = Who {
                    domains: s(b, "domains"),
                    group_roles: b.get("groupRoles").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    default_role: s(b, "defaultRole"),
                    groups_claim: s(b, "groupsClaim"),
                    email_attribute: s(b, "emailAttribute"),
                    required: s(b, "required") == "1",
                    session_hours: s(b, "sessionHours").parse().unwrap_or(168),
                    scim: s(b, "scim") == "1",
                };
                self.sso.draft_who(u, slug, &w)?;
                self.back(&page(4), "Check it, then turn it on.", false)
            }
            "on" => {
                let t = self.sso.draft_turn_on(u, slug, dev)?;
                let name = if t.settings.label.is_empty() { "its own sign-in".to_owned() } else { t.settings.label.clone() };
                self.back(&format!("/teams/{slug}/sso"), &format!("{slug} signs in with {name} now."), false)
            }
            "discard" => {
                self.sso.draft_discard(u, slug)?;
                self.back(&format!("/teams/{slug}/sso"), "Setup dropped.", false)
            }
            "off" => {
                self.sso.draft_discard(u, slug)?;
                self.sso.delete(u, slug)?;
                self.back(&format!("/teams/{slug}/sso"), &format!("{slug} signs in the grid's ways again."), false)
            }
            _ => return Err(bad("not found", 404)),
        })
    }

    async fn fetch_metadata(&self, url: &str) -> Result<String> {
        let (status, body) = self
            .signin
            .team_http()
            .call("GET", url, vec![("accept".into(), "application/samlmetadata+xml, application/xml, text/xml".into())], None)
            .await
            .map_err(|e| bad(format!("Its metadata URL: couldn't fetch it ({e})."), 400))?;
        if !(200..300).contains(&status) {
            return Err(bad(format!("Its metadata URL answered HTTP {status}."), 400));
        }
        String::from_utf8(body).map_err(|_| bad("Its metadata URL isn't XML.", 400))
    }

    /// `GET /teams/<t>/sso/test`: out to the provider as the draft says, marked a test.
    pub(super) async fn sso_test_start(&self, u: &UserRow, slug: &str) -> Result<Resp> {
        // an owner's, and a connected draft
        self.sso.draft(u, slug)?;
        let (p, _, meta) = self.sso.draft_for_test(slug)?;
        let f = self.signin.flows.begin_test(&p.id, &format!("/teams/{slug}/sso?step=2"), self.clock.now_ms());
        let to = if matches!(p.kind, Kind::Saml) {
            let idp = crate::saml::sp::idp(&meta.unwrap_or_default())?;
            let base = &self.cfg.public_url;
            crate::saml::sp::request_url(
                &idp,
                &format!("{base}/saml/{slug}"),
                &format!("{base}/saml/{slug}/acs"),
                &format!("_{}", f.nonce),
                &f.state,
                self.clock.now_ms(),
            )?
        } else {
            let redirect_uri = format!("{}/auth/{}/callback", self.cfg.public_url, encode_component(&p.id));
            p.start(self.signin.team_http().as_ref(), &redirect_uri, &f).await?
        };
        let mut r = redirect(&to, &[]);
        add_cookie(
            &mut r,
            &cookie(
                FLOW_COOKIE,
                &f.state,
                CookieOptions { secure: self.cfg.secure, max_age: Some(600), path: Some("/auth"), framed: false },
            ),
        );
        Ok(r)
    }

    /// A test sign-in came back (the callback, after the flow's cookie check): kept, and the browser back at step 2.
    pub(super) async fn sso_test_back(&self, id: &str, q: &str, f: &crate::auth::Flow) -> Resp {
        let slug = id.strip_prefix("sso:").unwrap_or_default().to_owned();
        let out: Result<()> = async {
            if let Some(e) = super::query(q, "error") {
                return Err(bad(super::query(q, "error_description").unwrap_or_else(|| format!("The provider said: {e}")), 400));
            }
            let code = super::query(q, "code").unwrap_or_default();
            let (p, _, _) = self.sso.draft_for_test(&slug)?;
            let idn = if matches!(p.kind, Kind::Saml) {
                self.saml_take(&code, &f.state)?
            } else {
                let redirect_uri = format!("{}/auth/{}/callback", self.cfg.public_url, encode_component(id));
                p.finish(self.signin.team_http().as_ref(), &code, &redirect_uri, f, self.clock.now_ms()).await?
            };
            self.sso.draft_tested(&slug, &idn)?;
            Ok(())
        }
        .await;
        let back = format!("/teams/{slug}/sso?step=2");
        match out {
            Ok(()) => self.back(&back, "The test sign-in came back: check who it says, then go on.", false),
            Err(e) => self.back(&back, &format!("The test sign-in didn't work: {e}"), true),
        }
    }
}

#[cfg(test)]
#[path = "edge_team_sso_setup_tests.rs"]
mod tests;
