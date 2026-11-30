//! A team's SAML sign-in at the edge (ADR-0154, `saml/`): the same flow as OIDC's (`/sso/<t>` → `/auth/sso:<t>/start`
//! → the identity provider → `/auth/sso:<t>/callback`), with the provider's answer posted to an ACS in between.
//!
//! - **start**: the flow's state goes in a cookie as for OIDC; the `AuthnRequest`'s ID is `_` + the flow's nonce, and
//!   the flow's state is the `RelayState`.
//! - **ACS** (`POST /saml/<t>/acs`, from the identity provider's page, so cross-site: the browser's `SameSite` cookie isn't sent):
//!   the response is checked against the flow its `RelayState` names (`sp.rs`: signed, ours, in time, answering that
//!   request), its assertion ID is used once, and the identity is held under a one-use code for 2 minutes.
//! - **callback** (a top-level GET the ACS redirects to, so the state cookie is sent): the usual flow check takes the
//!   flow, binding the sign-in to the browser that started it (no login CSRF), then the held identity is taken.
//! - `GET /saml/<t>`: our metadata (entity ID, ACS), for the team's identity provider.
use std::collections::HashMap;
use std::sync::Mutex;

use http::HeaderMap;
use serde_json::Value;

use super::Grid;
use crate::auth::{Flow, Identity, random};
use crate::error::{Result, bad};
use crate::http::{Resp, encode_component, parse_body, redirect};
use crate::saml::sp::{Expect, request_url, response, sp_metadata};

/// How long an answer checked at the ACS waits for its callback.
const HELD_MS: i64 = 120_000;

/// SAML answers between the ACS and the callback, and the assertions already used.
#[derive(Debug, Default)]
pub struct SamlState {
    /// code → (the flow's state, the identity, when)
    held: Mutex<HashMap<String, (String, Identity, i64)>>,
    /// assertion ID → until when it's remembered
    used: Mutex<HashMap<String, i64>>,
}

fn slug_of(id: &str) -> Result<&str> {
    id.strip_prefix("sso:").ok_or_else(|| bad("Only a team's sign-in is SAML.", 404))
}

impl Grid {
    fn sp_entity(&self, slug: &str) -> String {
        format!("{}/saml/{slug}", self.cfg.public_url)
    }

    /// Nothing in it to encode: some identity providers encode a `%` again when they post (mocksaml did).
    fn acs(&self, slug: &str) -> String {
        format!("{}/saml/{slug}/acs", self.cfg.public_url)
    }

    /// Where the browser goes for provider `id`'s flow `f`.
    pub(super) fn saml_start(&self, id: &str, f: &Flow) -> Result<String> {
        let slug = slug_of(id)?;
        let (idp, _) = self.sso.saml_idp(slug)?.ok_or_else(|| bad("That way of signing in isn't set up on this grid.", 404))?;
        request_url(&idp, &self.sp_entity(slug), &self.acs(slug), &format!("_{}", f.nonce), &f.state, self.clock.now_ms())
    }

    /// `POST /saml/<t>/acs`: the identity provider's answer, checked and held for the callback; a redirect there.
    pub(super) fn saml_acs(&self, h: &HeaderMap, id: &str, bytes: &[u8]) -> Resp {
        match self.saml_check(h, id, bytes) {
            Ok((code, state)) => redirect(
                &format!("/auth/{}/callback?code={}&state={}", encode_component(id), encode_component(&code), encode_component(&state)),
                &[],
            ),
            Err(e) => {
                tracing::info!("grid: a SAML answer for {id} wasn't taken: {e}");
                let status = e.status();
                self.sign_in_page(h, "", &e.to_string(), false, if status < 500 { status } else { 400 })
            }
        }
    }

    fn saml_check(&self, h: &HeaderMap, id: &str, bytes: &[u8]) -> Result<(String, String)> {
        let slug = slug_of(id)?;
        let b = parse_body(h, bytes)?;
        let s = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let (resp, state) = (s("SAMLResponse"), s("RelayState"));
        let now = self.clock.now_ms();
        let f = self
            .signin
            .flows
            .peek(id, &state, now)
            .ok_or_else(|| bad("This sign-in timed out or wasn't started here (wisp doesn't take sign-ins started at the identity provider). Start again from wisp.", 400))?;
        // a setup's test reads the draft's provider; a sign-in, the live one
        let (idp, team) = if f.test {
            let (_, team, meta) = self.sso.draft_for_test(slug)?;
            (crate::saml::sp::idp(&meta.unwrap_or_default())?, team)
        } else {
            self.sso.saml_idp(slug)?.ok_or_else(|| bad("That way of signing in isn't set up on this grid.", 404))?
        };
        let (sp, acs, request) = (self.sp_entity(slug), self.acs(slug), format!("_{}", f.nonce));
        let said = response(&resp, Expect { idp: &idp, sp_entity: &sp, acs: &acs, request_id: &request, now })?;
        {
            let mut used = self.signin.saml.used.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            used.retain(|_, until| *until > now);
            if used.len() > 50_000 {
                return Err(bad("Too many sign-ins at once. Try again in a minute.", 503));
            }
            if used.insert(format!("{slug}|{}", said.id), said.until.max(now + HELD_MS)).is_some() {
                return Err(bad("That SAML answer was used already. Start again.", 400));
            }
        }
        let idn = said.identity(slug, &team.settings.email_attribute, &team.settings.groups_claim)?;
        let code = random(24);
        let mut held = self.signin.saml.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        held.retain(|_, (_, _, at)| now - *at <= HELD_MS);
        held.insert(code.clone(), (state.clone(), idn, now));
        Ok((code, state))
    }

    /// The identity the ACS held under `code`, for the flow `state` (taken: a second callback finds nothing).
    pub(super) fn saml_take(&self, code: &str, state: &str) -> Result<Identity> {
        let now = self.clock.now_ms();
        let got = self.signin.saml.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(code);
        match got {
            Some((s, idn, at)) if crate::secrets::safe_equal(&s, state) && now - at <= HELD_MS => Ok(idn),
            _ => Err(bad("This sign-in timed out or was started elsewhere. Start again.", 400)),
        }
    }

    /// `GET /saml/<t>`: our SP metadata, for team `t`'s identity provider.
    pub(super) fn saml_metadata(&self, slug: &str) -> Result<Resp> {
        if self.sso.get(slug)?.is_none() || !self.teams.sso() {
            return Err(bad(format!("{slug} has no sign-in of its own here."), 404));
        }
        let xml = sp_metadata(&self.sp_entity(slug), &self.acs(slug));
        Ok(crate::http::respond(200, "application/samlmetadata+xml", crate::http::full(xml), &[]))
    }
}

#[cfg(test)]
#[path = "edge_team_saml_tests.rs"]
mod tests;
