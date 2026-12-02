//! MCP over OAuth 2.1 at the edge (ADR-0156; the store is `mcp_oauth.rs`). The MCP authorization spec, as a harness
//! meets it:
//!
//! 1. `POST https://acme.<domain>/api/mcp` with no token: 401 and `WWW-Authenticate: Bearer resource_metadata=…`.
//! 2. `GET https://acme.<domain>/.well-known/oauth-protected-resource[/api/mcp]` (RFC 9728): the resource and its
//!    authorization server, the grid.
//! 3. `GET https://<domain>/.well-known/oauth-authorization-server` (RFC 8414), then `POST /oauth/register` (RFC 7591).
//! 4. The browser at `/oauth/authorize`: signed in to the grid (or sent to sign in first), the person allows the client
//!    to use that address; it goes back to the client's redirect URI with a one-time code.
//! 5. `POST /oauth/token`: the code and its PKCE verifier for an access token bound to that address, and a refresh
//!    token; later the refresh token for new ones.
//!
//! The metadata, registration and token endpoints read no cookie, so any origin may call them (a browser-based MCP
//! client too); the authorize page is the grid's own, with its CSRF token.
use http::{HeaderMap, Method};
use serde_json::{Map, Value, json};

use super::{COOKIE, Grid, query};
use crate::error::Result;
use crate::http::{Resp, client_ip, cookies, encode_component, html, json_with, parse_body, redirect};
use crate::mcp_oauth::{CodeFor, MCP_PATH, OauthError, SCOPE, label_of};
use crate::pages::{self, ConsentPage, MessagePage, PageUser, Tone};
use crate::rows::UserRow;

/// Registrations an address may make in a minute.
const REGISTER_PER_MINUTE: usize = 20;
/// Token requests an address may make in a minute.
const TOKEN_PER_MINUTE: usize = 120;

fn cors() -> Vec<(&'static str, String)> {
    vec![
        ("access-control-allow-origin", "*".into()),
        ("access-control-allow-methods", "GET, POST, OPTIONS".into()),
        ("access-control-allow-headers", "content-type, authorization, mcp-protocol-version".into()),
        ("cache-control", "no-store".into()),
    ]
}

fn oauth_error(status: u16, e: &OauthError) -> Resp {
    json_with(status, &json!({ "error": e.code, "error_description": e.why }), &cors())
}

/// Where a person may use MCP: their own wisp, or the hub of a team they're in. What the consent page calls it, and
/// their role there ("" for their own).
pub(super) struct Place {
    pub label: String,
    pub name: String,
    pub role: String,
}

impl Grid {
    /// The grid's OAuth routes on its own address; None for any other path.
    #[allow(clippy::too_many_arguments)] // the request's parts
    pub(super) fn oauth_routes(
        &self,
        method: &Method,
        parts: &[&str],
        q: &str,
        h: &HeaderMap,
        peer: Option<std::net::IpAddr>,
        bytes: &[u8],
    ) -> Option<Result<Resp>> {
        let ours = matches!(parts, [".well-known", "oauth-authorization-server"] | ["oauth", "register" | "token" | "authorize"]);
        if !ours {
            return None;
        }
        if *method == Method::OPTIONS && parts != ["oauth", "authorize"] {
            return Some(Ok(json_with(204, &Value::Null, &cors())));
        }
        Some(match (method.as_str(), parts) {
            ("GET", [".well-known", "oauth-authorization-server"]) => Ok(json_with(200, &self.oauth_metadata(), &cors())),
            ("POST", ["oauth", "register"]) => Ok(self.oauth_register(h, peer, bytes)),
            ("POST", ["oauth", "token"]) => Ok(self.oauth_token(h, peer, bytes)),
            ("GET" | "POST", ["oauth", "authorize"]) => self.oauth_authorize(method, q, h, bytes),
            _ => Ok(json_with(405, &json!({ "error": "method not allowed" }), &cors())),
        })
    }

    fn oauth_metadata(&self) -> Value {
        let iss = &self.cfg.public_url;
        json!({
            "issuer": iss,
            "authorization_endpoint": format!("{iss}/oauth/authorize"),
            "token_endpoint": format!("{iss}/oauth/token"),
            "registration_endpoint": format!("{iss}/oauth/register"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none"],
            "scopes_supported": [SCOPE],
        })
    }

    fn oauth_register(&self, h: &HeaderMap, peer: Option<std::net::IpAddr>, bytes: &[u8]) -> Resp {
        let ip = client_ip(peer, h);
        if self.limits.hit(&format!("oauth-register|{ip}"), REGISTER_PER_MINUTE, self.clock.now_ms()).is_err() {
            return oauth_error(429, &OauthError { code: "slow_down", why: "too many registrations: try again in a minute".into() });
        }
        let b: Map<String, Value> = serde_json::from_slice(bytes).unwrap_or_default();
        match self.mcp.register(&b) {
            Ok(v) => json_with(201, &v, &cors()),
            Err(e) => oauth_error(400, &e),
        }
    }

    fn oauth_token(&self, h: &HeaderMap, peer: Option<std::net::IpAddr>, bytes: &[u8]) -> Resp {
        let ip = client_ip(peer, h);
        if self.limits.hit(&format!("oauth-token|{ip}"), TOKEN_PER_MINUTE, self.clock.now_ms()).is_err() {
            return oauth_error(429, &OauthError { code: "slow_down", why: "too many token requests: try again in a minute".into() });
        }
        let body = parse_body(h, bytes).unwrap_or_default();
        let field = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let client = field("client_id");
        if self.mcp.client(&client).ok().flatten().is_none() {
            return oauth_error(401, &OauthError { code: "invalid_client", why: "unknown client_id: register first".into() });
        }
        let out = match field("grant_type").as_str() {
            "authorization_code" => {
                let label = match field("resource") {
                    given if given.is_empty() => None,
                    given => match label_of(&given, |l| self.cfg.instance_url(l)) {
                        Some(l) => Some(l),
                        None => {
                            return oauth_error(
                                400,
                                &OauthError { code: "invalid_target", why: format!("{given} isn't a wisp on this grid") },
                            );
                        }
                    },
                };
                self.mcp.exchange(&field("code"), &client, &field("redirect_uri"), &field("code_verifier"), label.as_deref())
            }
            "refresh_token" => self.mcp.refresh(&field("refresh_token"), &client),
            other => Err(OauthError { code: "unsupported_grant_type", why: format!("{other:?}: authorization_code or refresh_token") }),
        };
        match out {
            Ok(t) => json_with(200, &t.json(), &cors()),
            Err(e) => oauth_error(if e.code == "server_error" { 500 } else { 400 }, &e),
        }
    }

    /// Whether `u` may use MCP at `label`: their own wisp, or a hub of a team they're in (any role: what they may do
    /// there is their role's, asked again on every request).
    pub(super) fn mcp_place(&self, u: &UserRow, label: &str) -> Result<Option<Place>> {
        if label == u.handle {
            return Ok(Some(Place { label: label.to_owned(), name: "your cloud wisp".into(), role: String::new() }));
        }
        let Some(acct) = self.accounts.user_by_handle(label)? else { return Ok(None) };
        let Some(hub) = self.teams.hub_by_user(&acct.id)? else { return Ok(None) };
        Ok(self.teams.role(&u.id, &hub.slug)?.map(|r| Place {
            label: hub.slug.clone(),
            name: format!("the {} team's hub", if hub.name.is_empty() { &hub.slug } else { &hub.name }),
            role: r.as_str().to_owned(),
        }))
    }

    /// `/oauth/authorize`: the consent page (GET), and its answer (POST).
    fn oauth_authorize(&self, method: &Method, q: &str, h: &HeaderMap, bytes: &[u8]) -> Result<Resp> {
        // the request's parameters: the query on GET, the form (carried from the page) on POST
        let form = if *method == Method::POST { parse_body(h, bytes)? } else { Map::new() };
        let p = |k: &str| -> String {
            if *method == Method::POST {
                form.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
            } else {
                query(q, k).unwrap_or_default()
            }
        };
        // an unknown client or a redirect URI it didn't register: said here, never sent anywhere (RFC 6749 §4.1.2.1)
        let Some(client) = self.mcp.client(&p("client_id"))? else {
            return Ok(self.oauth_page(400, "Unknown app", "This app didn't register with this grid. Connect it again from the app."));
        };
        let back = p("redirect_uri");
        if !client.redirect_uris.contains(&back) {
            return Ok(self.oauth_page(
                400,
                "Wrong return address",
                "This app asked to go back somewhere it didn't register. Connect it again from the app.",
            ));
        }
        let state = p("state");
        let to_client = |pairs: &[(&str, &str)]| -> Resp {
            let mut u = url::Url::parse(&back).unwrap_or_else(|_| url::Url::parse("about:blank").unwrap_or_else(|_| unreachable!()));
            {
                let mut qp = u.query_pairs_mut();
                for (k, v) in pairs {
                    qp.append_pair(k, v);
                }
                if !state.is_empty() {
                    qp.append_pair("state", &state);
                }
                qp.append_pair("iss", &self.cfg.public_url);
            }
            redirect(u.as_str(), &[("cache-control", "no-store".into())])
        };
        if p("response_type") != "code" {
            return Ok(to_client(&[("error", "unsupported_response_type"), ("error_description", "response_type=code")]));
        }
        if p("code_challenge_method") != "S256" || p("code_challenge").len() < 43 {
            return Ok(to_client(&[("error", "invalid_request"), ("error_description", "PKCE with S256 is required")]));
        }
        let resource = p("resource");
        let Some(label) = label_of(&resource, |l| self.cfg.instance_url(l)) else {
            return Ok(to_client(&[("error", "invalid_target"), ("error_description", "resource: a wisp's MCP address on this grid")]));
        };
        // signed in to the grid, or sent to sign in and brought back here
        let cookie = cookies(h).get(COOKIE).cloned().unwrap_or_default();
        let here = format!("/oauth/authorize?{}", if *method == Method::POST { String::new() } else { q.to_owned() });
        let Some(user) = self.accounts.session(&cookie)? else {
            let link = if self.cfg.auth.dev && self.signin.live().providers.is_empty() {
                format!("/auth/dev?next={}", encode_component(&here))
            } else {
                format!("/signin?return={}", encode_component(&here))
            };
            return Ok(redirect(&link, &[]));
        };
        let Some(place) = self.mcp_place(&user, &label)? else {
            return Ok(self.oauth_page(
                403,
                "Not yours to open",
                &format!(
                    "{} isn't your wisp, nor the hub of a team you're in. Ask the team's owners to add you, then connect again.",
                    self.cfg.instance_url(&label)
                ),
            ));
        };
        let csrf = Self::csrf(&cookie);
        if *method == Method::GET {
            let fields =
                ["client_id", "redirect_uri", "state", "code_challenge", "code_challenge_method", "resource", "response_type", "scope"]
                    .iter()
                    .map(|k| ((*k).to_owned(), p(k)))
                    .collect();
            let page = ConsentPage {
                client: client.name.clone(),
                place: place.name,
                address: self.cfg.instance_url(&place.label).split("://").nth(1).unwrap_or_default().to_owned(),
                role: place.role,
                back_to: url::Url::parse(&back)
                    .ok()
                    .map_or_else(String::new, |u| u.host_str().map_or_else(|| format!("{}:", u.scheme()), str::to_owned)),
                fields,
                csrf,
                here,
            };
            let pu = PageUser { handle: user.handle.clone(), name: user.name.clone(), ..PageUser::default() };
            return Ok(html(200, pages::consent_page(&self.page, &pu, &page), &[("cache-control", "no-store".into())]));
        }
        if p("csrf") != csrf {
            return Ok(self.oauth_page(403, "That form is stale", "Go back to the app and connect again."));
        }
        if p("answer") != "allow" {
            return Ok(to_client(&[("error", "access_denied"), ("error_description", "the person didn't allow it")]));
        }
        let code = self.mcp.code(CodeFor {
            client_id: client.id,
            redirect_uri: back.clone(),
            user_id: user.id,
            label: place.label,
            challenge: p("code_challenge"),
        });
        Ok(to_client(&[("code", &code)]))
    }

    fn oauth_page(&self, status: u16, title: &str, text: &str) -> Resp {
        html(
            status,
            pages::message_page(
                &self.page,
                &MessagePage { title: title.into(), text: text.into(), link: None, tone: Tone::Plain, user: None },
            ),
            &[],
        )
    }

    /// RFC 9728 at a wisp's own address: what this resource is and who signs into it. None for any other path.
    pub(super) fn mcp_resource_meta(&self, method: &Method, path: &str, label: &str) -> Option<Resp> {
        let ours = matches!(path, "/.well-known/oauth-protected-resource" | "/.well-known/oauth-protected-resource/api/mcp");
        if !ours || !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
            return None;
        }
        let base = self.cfg.instance_url(label);
        Some(json_with(
            200,
            &json!({
                "resource": format!("{base}{MCP_PATH}"),
                "authorization_servers": [self.cfg.public_url],
                "scopes_supported": [SCOPE],
                "bearer_methods_supported": ["header"],
                "resource_name": format!("wisp at {}", base.split("://").nth(1).unwrap_or_default()),
            }),
            &cors(),
        ))
    }

    /// The 401 a client signs in from (RFC 9728 §5.1): where the resource's metadata is. `invalid`: a token was sent
    /// and isn't good (expired, revoked), so the client refreshes it or signs in again.
    pub(super) fn mcp_challenge(&self, label: &str, invalid: bool) -> Resp {
        let meta = format!("{}/.well-known/oauth-protected-resource{MCP_PATH}", self.cfg.instance_url(label));
        let err = if invalid { r#", error="invalid_token""# } else { "" };
        let mut headers = cors();
        headers.push(("www-authenticate", format!(r#"Bearer resource_metadata="{meta}", scope="{SCOPE}"{err}"#)));
        headers.push(("access-control-expose-headers", "www-authenticate".into()));
        json_with(
            401,
            &json!({ "error": if invalid { "invalid_token" } else { "unauthorized" }, "error_description": "sign in: this MCP server uses OAuth (the grid)" }),
            &headers,
        )
    }

    /// An MCP token at `label`'s address: its person, if the token is live and was given for this address. Err(401) for
    /// an `wgm_` token that isn't (expired, revoked, another address's): the client refreshes or signs in again.
    pub(super) fn mcp_bearer(&self, h: &HeaderMap, label: &str) -> Result<Option<std::result::Result<UserRow, Resp>>> {
        let auth = crate::http::header_str(h, "authorization");
        if !crate::mcp_oauth::bearer(auth).is_some_and(|t| t.starts_with(crate::mcp_oauth::ACCESS_PREFIX)) {
            return Ok(None);
        }
        let Some(a) = self.mcp.access(auth)? else { return Ok(Some(Err(self.mcp_challenge(label, true)))) };
        if a.label != label {
            return Ok(Some(Err(self.mcp_challenge(label, true))));
        }
        match self.accounts.user_by_id(&a.user_id)?.filter(|u| u.disabled == 0) {
            Some(u) => Ok(Some(Ok(u))),
            None => Ok(Some(Err(self.mcp_challenge(label, true)))),
        }
    }
}
