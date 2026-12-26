//! Sign-in with a provider on `<domain>` (v1 grid/server.js `/signin`, `/auth/:id/start`, `/auth/:id/callback`):
//! out to the provider with state + PKCE (+ nonce), back with a code, in as a user ([`Accounts::sign_in`]).
//! `?link=1` on start, signed in, adds a second way in to that account instead.
//!
//! The providers and `auth` settings in force are [`AuthLive`], swapped whole by a reload (`wisp-grid auth apply`,
//! SIGHUP; ADR-0152) while sign-ins on their way finish. A team's own sign-in (`sso:<team>`, `edge_team_sso.rs`) is
//! made from its row per sign-in and reached through [`crate::public_http::PublicHttp`].

use std::sync::Arc;

use http::HeaderMap;

use super::{COOKIE, Grid, query};
use crate::auth::{AuthHttp, FLOW_COOKIE, Flows, Provider};
use crate::error::{Result, bad};
use crate::http::{CookieOptions, Resp, add_cookie, cookie, cookies, html, redirect, safe_path};
use crate::pages::{self, MessagePage, SignInPage, Tone};

/// The sign-in settings in force: grid.json's `auth`, and its providers with their secrets.
#[derive(Debug)]
pub struct AuthLive {
    pub cfg: crate::config::AuthConfig,
    pub providers: Vec<Provider>,
}

/// The providers this grid signs in with, the flows on their way, and how they're reached.
pub struct SignIn {
    live: std::sync::RwLock<Arc<AuthLive>>,
    pub flows: Flows,
    /// SAML answers checked at the ACS, until their callback takes them, and the assertions already used
    pub saml: crate::edge::SamlState,
    /// grid.json's providers (GitHub, Google, Apple, OIDC); a test puts a fake here
    http: std::sync::RwLock<Arc<dyn AuthHttp>>,
    /// teams' own issuers: public https only (`public_http.rs`); a test puts a fake here
    team_http: std::sync::RwLock<Arc<dyn AuthHttp>>,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIn")
            .field("providers", &self.live().providers.iter().map(|p| &p.id).collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// The providers' calls, through reqwest (10 s each).
#[derive(Debug)]
pub struct Reqwest(pub reqwest::Client);

impl AuthHttp for Reqwest {
    fn call(
        &self,
        method: &str,
        url: &str,
        headers: Vec<(String, String)>,
        body: Option<(String, Vec<u8>)>,
    ) -> futures::future::BoxFuture<'static, std::result::Result<(u16, Vec<u8>), String>> {
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
        let mut rq = self.0.request(m, url).timeout(std::time::Duration::from_secs(10));
        for (k, v) in headers {
            rq = rq.header(k, v);
        }
        if let Some((ct, b)) = body {
            rq = rq.header("content-type", ct).body(b);
        }
        Box::pin(async move {
            let r = rq.send().await.map_err(|e| e.to_string())?;
            let status = r.status().as_u16();
            let bytes = r.bytes().await.map_err(|e| e.to_string())?;
            Ok((status, bytes.to_vec()))
        })
    }
}

impl SignIn {
    pub fn new(cfg: &crate::config::GridConfig) -> Self {
        let providers = crate::auth::providers(cfg).unwrap_or_else(|e| {
            tracing::warn!("grid: sign-in providers: {e}");
            Vec::new()
        });
        let live = AuthLive { cfg: cfg.auth.clone(), providers };
        let team: Arc<dyn AuthHttp> = Arc::new(crate::public_http::PublicHttp::new(cfg.auth.dev));
        Self {
            live: std::sync::RwLock::new(Arc::new(live)),
            flows: Flows::default(),
            saml: crate::edge::SamlState::default(),
            http: std::sync::RwLock::new(Arc::new(Reqwest(reqwest::Client::new()))),
            team_http: std::sync::RwLock::new(team),
        }
    }

    /// The settings in force now (a reload swaps them; a sign-in holds the ones it started with).
    pub fn live(&self) -> Arc<AuthLive> {
        self.live.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// New settings in force from now on.
    pub fn swap(&self, next: AuthLive) {
        *self.live.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(next);
    }

    pub fn http(&self) -> Arc<dyn AuthHttp> {
        self.http.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// For tests: grid.json's providers reached through `http`.
    pub fn set_http(&self, http: Arc<dyn AuthHttp>) {
        *self.http.write().unwrap_or_else(std::sync::PoisonError::into_inner) = http;
    }

    pub fn team_http(&self) -> Arc<dyn AuthHttp> {
        self.team_http.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// For tests: teams' issuers reached through `http`.
    pub fn set_team_http(&self, http: Arc<dyn AuthHttp>) {
        *self.team_http.write().unwrap_or_else(std::sync::PoisonError::into_inner) = http;
    }
}

/// The way this browser signed in last (a provider's id): the sign-in page puts it first.
const LAST_WAY: &str = "wisp_last_way";

impl Grid {
    fn redirect_uri(&self, id: &str) -> String {
        format!("{}/auth/{}/callback", self.cfg.public_url, crate::http::encode_component(id))
    }

    pub(super) fn page_providers(&self) -> Vec<pages::Provider> {
        let mut out: Vec<pages::Provider> =
            self.signin.live().providers.iter().map(|p| pages::Provider { id: p.id.clone(), label: p.label.clone() }).collect();
        if self.cfg.auth.dev {
            out.push(pages::Provider { id: "dev".into(), label: "Dev sign-in (by handle)".into() });
        }
        out
    }

    pub(super) fn sign_in_page(&self, h: &HeaderMap, ret: &str, error: &str, linking: bool, status: u16) -> Resp {
        self.sign_in_page_at(h, ret, error, linking, status, false)
    }

    /// The sign-in page; `focus`: opened as `/signin`, so it lands on the way in.
    pub(super) fn sign_in_page_at(&self, h: &HeaderMap, ret: &str, error: &str, linking: bool, status: u16, focus: bool) -> Resp {
        let live = self.signin.live();
        let a = &live.cfg;
        let seats = pages::Seats {
            left: None,
            invite: !(a.allow.emails.is_empty()
                && a.allow.domains.is_empty()
                && a.allow.github_orgs.is_empty()
                && a.allow.accounts.is_empty()
                && a.allow.teams.is_empty()),
            closed: a.signup == "closed",
        };
        let ua = crate::http::header_str(h, "user-agent").to_owned();
        let p = SignInPage {
            providers: self.page_providers(),
            seats,
            ret: ret.to_owned(),
            error: error.to_owned(),
            linking,
            waitlisted: false,
            // the hosted grid only: its PostHog script, so the funnel reads site → this page → provider
            analytics: self.telemetry.page_key(),
            ua,
            last: cookies(h).get(LAST_WAY).filter(|v| self.page_providers().iter().any(|p| &p.id == *v)).cloned().unwrap_or_default(),
            focus,
            team_sso: self.teams.sso(),
            password: a.reviewer.is_some(),
        };
        html(status, pages::sign_in_page(&self.page, &p), &[])
    }

    /// `GET /signin?return=…`
    pub(super) fn signin_route(&self, h: &HeaderMap, q: &str) -> Resp {
        let ret = query(q, "return").unwrap_or_default();
        let signed_in = cookies(h).get(COOKIE).is_some_and(|c| self.accounts.session(c).ok().flatten().is_some());
        if signed_in && query(q, "link").is_none() {
            return redirect(safe_path(&ret, "/"), &[]);
        }
        self.sign_in_page_at(h, safe_path(&ret, ""), "", false, 200, true)
    }

    /// `GET /auth/<id>/start?return=…[&link=1]`
    #[allow(clippy::many_single_char_names)] // h, q, p, f: the request's parts and the flow
    pub(super) async fn auth_start(&self, h: &HeaderMap, id: &str, q: &str) -> Result<Resp> {
        if id == "dev" && self.cfg.auth.dev {
            return Ok(self.remember_way(
                redirect(
                    &format!("/auth/dev?next={}", crate::http::encode_component(safe_path(&query(q, "return").unwrap_or_default(), "/"))),
                    &[],
                ),
                id,
            ));
        }
        let Some((p, team)) = self.find_provider(id)? else {
            return Ok(html(
                404,
                pages::message_page(
                    &self.page,
                    &MessagePage {
                        title: "Not available".into(),
                        text: "That way of signing in isn't set up on this grid.".into(),
                        link: Some(("/signin".into(), "Back".into())),
                        tone: Tone::Plain,
                        user: None,
                    },
                ),
                &[],
            ));
        };
        let link = query(q, "link").as_deref() == Some("1");
        let me = cookies(h).get(COOKIE).and_then(|c| self.accounts.session(c).ok().flatten());
        if link && me.is_none() {
            return Err(bad("Sign in first.", 401));
        }
        let ret = query(q, "return").unwrap_or_default();
        let f = self.signin.flows.begin(&p.id, safe_path(&ret, "/"), if link { me.map(|u| u.id) } else { None }, self.clock.now_ms());
        let to = if matches!(p.kind, crate::auth::Kind::Saml) {
            // a team's SAML sign-in (edge_team_saml.rs): our AuthnRequest, answered at the ACS
            self.saml_start(id, &f)?
        } else {
            p.start(self.http_for(team.is_some()).as_ref(), &self.redirect_uri(&p.id), &f).await?
        };
        if !link {
            self.telemetry.funnel("grid_auth_started", self.telemetry.visitor(&cookies(h)), serde_json::json!({ "provider": p.id }));
        }
        let mut r = redirect(&to, &[]);
        add_cookie(
            &mut r,
            &cookie(
                FLOW_COOKIE,
                &f.state,
                CookieOptions { secure: self.cfg.secure, max_age: Some(600), path: Some("/auth"), framed: false },
            ),
        );
        // linking a second way isn't how this browser signs in: only a sign-in is remembered
        Ok(if link { r } else { self.remember_way(r, &p.id) })
    }

    /// `POST /auth/<id>/callback`: Apple's answer (`form_post`, ADR-0172), a cross-site POST that carries no
    /// `SameSite=Lax` cookie. Like SAML's ACS, it becomes a redirect to the GET callback, which this browser reaches
    /// with its flow cookie; the name Apple sends the first time is kept on the flow, never put in the URL. Only a
    /// provider that answers this way takes a POST.
    #[allow(clippy::many_single_char_names)] // h, b, s, q: the request, its form, a field, the callback's query
    pub(super) fn auth_form_post(&self, h: &HeaderMap, id: &str, bytes: &[u8]) -> Resp {
        let live = self.signin.live();
        if !live.providers.iter().any(|p| p.id == id && matches!(p.kind, crate::auth::Kind::Apple { .. })) {
            return crate::http::json(405, &serde_json::json!({ "error": "method not allowed" }));
        }
        let b = crate::http::parse_body(h, bytes).unwrap_or_default();
        let s = |k: &str| b.get(k).and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let state = s("state");
        let name = crate::auth::apple_user_name(&s("user"));
        if !name.is_empty() {
            self.signin.flows.note_name(id, &state, &name, self.clock.now_ms());
        }
        let mut q = url::form_urlencoded::Serializer::new(String::new());
        for k in ["code", "state", "error"] {
            let v = s(k);
            if !v.is_empty() {
                q.append_pair(k, &v);
            }
        }
        if s("error") == "user_cancelled_authorize" {
            q.append_pair("error_description", "You cancelled signing in with Apple.");
        }
        redirect(&format!("/auth/{}/callback?{}", crate::http::encode_component(id), q.finish()), &[])
    }

    /// The provider `id` names: one of grid.json's, or a team's own (`sso:<team>`, with its row).
    pub(super) fn find_provider(&self, id: &str) -> Result<Option<(Provider, Option<crate::team_sso::TeamSso>)>> {
        if let Some(slug) = id.strip_prefix("sso:") {
            return Ok(self.sso.provider(slug)?.map(|(p, t)| (p, Some(t))));
        }
        Ok(self.signin.live().providers.iter().find(|p| p.id == id).cloned().map(|p| (p, None)))
    }

    fn http_for(&self, team: bool) -> Arc<dyn AuthHttp> {
        if team { self.signin.team_http() } else { self.signin.http() }
    }

    /// The way in this browser took, for the sign-in page to put first next time (#10): the provider's id only, a
    /// year, readable by nothing but this grid's own pages.
    fn remember_way(&self, mut r: Resp, id: &str) -> Resp {
        let o = CookieOptions { secure: self.cfg.secure, max_age: Some(31_536_000), path: None, framed: false };
        add_cookie(&mut r, &cookie(LAST_WAY, id, o));
        r
    }

    /// `GET /auth/<id>/callback?code=…&state=…`
    #[allow(clippy::many_single_char_names)] // h, q, p, f, t: the request's parts, the flow, the session
    pub(super) async fn auth_callback(&self, h: &HeaderMap, id: &str, q: &str) -> Resp {
        let clear =
            cookie(FLOW_COOKIE, "", CookieOptions { secure: self.cfg.secure, max_age: Some(0), path: Some("/auth"), framed: false });
        let state = query(q, "state").unwrap_or_default();
        let held = cookies(h).get(FLOW_COOKIE).cloned().unwrap_or_default();
        let linking = std::sync::atomic::AtomicBool::new(false);
        // a new account (signed up) or one that was there (signed in), for the funnel
        let signup = std::sync::atomic::AtomicBool::new(false);
        // the provider sent the person back with an error (they said no, or it refused them)
        let declined = std::sync::atomic::AtomicBool::new(false);
        // a team's setup testing its sign-in: who comes back is shown on its setup, nobody is signed in
        if self.signin.flows.peek(id, &state, self.clock.now_ms()).is_some_and(|f| f.test) {
            let mut r = match self.signin.flows.finish(id, &state, &held, self.clock.now_ms()) {
                Ok(f) => self.sso_test_back(id, q, &f).await,
                Err(e) => self.back(&format!("/teams/{}/sso?step=2", id.strip_prefix("sso:").unwrap_or_default()), &e.to_string(), true),
            };
            add_cookie(&mut r, &clear);
            return r;
        }
        // a sign-in that fails keeps where it was going: another way in still lets the waiting phone in
        let ret = self.signin.flows.peek(id, &state, self.clock.now_ms()).map(|f| f.ret).unwrap_or_default();
        let out: Result<Resp> = async {
            let (p, team) = self.find_provider(id)?.ok_or_else(|| bad("That way of signing in isn't set up on this grid.", 404))?;
            let f = self.signin.flows.finish(id, &state, &held, self.clock.now_ms())?;
            linking.store(f.link_to.is_some(), std::sync::atomic::Ordering::Relaxed);
            if let Some(e) = query(q, "error") {
                declined.store(true, std::sync::atomic::Ordering::Relaxed);
                return Err(bad(query(q, "error_description").unwrap_or_else(|| format!("{} said: {e}", p.label)), 400));
            }
            let idn = if matches!(p.kind, crate::auth::Kind::Saml) {
                // checked at the ACS already; handed over here, where this browser's state cookie is seen
                self.saml_take(&query(q, "code").unwrap_or_default(), &f.state)?
            } else {
                let http = self.http_for(team.is_some());
                p.finish(http.as_ref(), &query(q, "code").unwrap_or_default(), &self.redirect_uri(id), &f, self.clock.now_ms()).await?
            };
            // a team's sign-in: who it lets in and as what, before any account is made (edge_team_sso.rs)
            let admit = team.as_ref().map(|t| self.sso_admit(t, &idn)).transpose()?;
            let me = cookies(h).get(COOKIE).and_then(|c| self.accounts.session(c).ok().flatten());
            if f.link_to.is_some() && me.as_ref().map(|u| &u.id) != f.link_to.as_ref() {
                return Err(bad("You were signed out while connecting it. Sign in and try again.", 401));
            }
            let before = self.clock.now_ms();
            let user = self.accounts.sign_in(&self.signin.live().cfg, &idn, f.link_to.as_deref())?;
            signup.store(user.created_at >= before, std::sync::atomic::Ordering::Relaxed);
            if let (Some(t), Some(a)) = (&team, &admit) {
                self.sso_joined(t, &user, a)?;
            }
            if f.link_to.is_some() {
                return Ok(redirect(&format!("/?m={}", crate::http::encode_component(&format!("{} connected.", p.label))), &[]));
            }
            let t = self.accounts.new_session(&user.id)?;
            let mut r = redirect(safe_path(&f.ret, "/"), &[]);
            add_cookie(
                &mut r,
                &cookie(
                    COOKIE,
                    &t,
                    CookieOptions { secure: self.cfg.secure, max_age: Some(self.cfg.session_days * 86_400), path: None, framed: false },
                ),
            );
            Ok(r)
        }
        .await;
        let linked = linking.load(std::sync::atomic::Ordering::Relaxed);
        if !linked {
            let visitor = self.telemetry.visitor(&cookies(h));
            match &out {
                Ok(_) => self.telemetry.funnel(
                    "grid_auth_finished",
                    visitor,
                    serde_json::json!({ "provider": id, "signup": signup.load(std::sync::atomic::Ordering::Relaxed) }),
                ),
                Err(e) => {
                    let reason = if declined.load(std::sync::atomic::Ordering::Relaxed) {
                        "provider"
                    } else {
                        match e.status() {
                            403 => "refused",
                            401 => "signed out",
                            404 => "no provider",
                            s if s >= 500 => "error",
                            _ => "expired",
                        }
                    };
                    self.telemetry.funnel(
                        "grid_auth_failed",
                        visitor,
                        serde_json::json!({ "provider": id, "reason": reason, "status": e.status() }),
                    );
                }
            }
        }
        let mut r = out.unwrap_or_else(|e| {
            tracing::info!("grid: sign-in with {id} failed: {e}");
            self.sign_in_page(
                h,
                safe_path(&ret, ""),
                &e.to_string(),
                linking.load(std::sync::atomic::Ordering::Relaxed),
                Some(e.status()).filter(|s| *s < 500).unwrap_or(400),
            )
        });
        add_cookie(&mut r, &clear);
        r
    }
}

#[cfg(test)]
#[path = "edge_apple_signin_tests.rs"]
mod apple_tests;
