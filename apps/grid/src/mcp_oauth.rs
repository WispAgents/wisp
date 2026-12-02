//! MCP over OAuth 2.1 (ADR-0156): the grid is the authorization server for the wisps it hosts, so a harness reaches a
//! person's cloud wisp or a team's hub as a remote MCP server (`claude mcp add --transport http acme
//! https://acme.<domain>/api/mcp`) with a browser sign-in and no key to paste. The MCP authorization spec's parts:
//!
//! - clients register themselves (RFC 7591): public clients only (PKCE, no secret), their redirect URIs kept exactly;
//! - a code is one-time, ten minutes, bound to its client, redirect URI, person, address and PKCE S256 challenge
//!   (kept in memory: a grid restart costs a pending sign-in, nothing more);
//! - a grant is one person's MCP access to one address (RFC 8707: the token's audience) from one client: an access
//!   token (`wgm_`, an hour) and a refresh token (`wgr_`, 90 days, rotated on each use; the previous one presented
//!   again revokes the grant, as a stolen token would be). Only their hashes are kept, as every token here.
//!
//! What a token may do is the edge's (`trust`: `Credential::Mcp` reaches `/api/mcp` at its own address only, as the
//! person, by their role in the team today for a hub).
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::clock::SharedClock;
use crate::db::Db;
use crate::error::Result;
use crate::secrets::{safe_equal, sha256, token};

pub const ACCESS_PREFIX: &str = "wgm_";
pub const REFRESH_PREFIX: &str = "wgr_";
pub const ACCESS_MS: i64 = 3_600_000;
pub const REFRESH_MS: i64 = 90 * 24 * 3_600_000;
pub const CODE_MS: i64 = 600_000;
/// The scope a token carries: MCP at its address, nothing else.
pub const SCOPE: &str = "mcp";
/// The path a token opens at its address (wisp.mcp's `MCP_PATH`).
pub const MCP_PATH: &str = "/api/mcp";
const NAME_MAX: usize = 100;
const URIS_MAX: usize = 10;
const URI_MAX: usize = 2000;

/// A token-endpoint refusal, as RFC 6749 §5.2 says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OauthError {
    pub code: &'static str,
    pub why: String,
}

fn oe(code: &'static str, why: impl Into<String>) -> OauthError {
    OauthError { code, why: why.into() }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
}

/// What a code was given for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeFor {
    pub client_id: String,
    pub redirect_uri: String,
    pub user_id: String,
    /// the address's label: a person's handle or a hub's slug
    pub label: String,
    pub challenge: String,
}

/// The tokens a grant answers with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    pub expires_in: i64,
}

impl Tokens {
    pub fn json(&self) -> Value {
        json!({ "access_token": self.access, "token_type": "Bearer", "expires_in": self.expires_in / 1000,
                "refresh_token": self.refresh, "scope": SCOPE })
    }
}

/// A live access token's grant: who, where, which one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub grant_id: String,
    pub user_id: String,
    pub label: String,
}

/// A grant as Account lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantView {
    pub id: String,
    pub client: String,
    pub label: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

/// A redirect URI a native or web client may use (RFC 8252): https, http to this machine (loopback), or the app's
/// own scheme (`cursor://…`). Never http elsewhere, and never a scheme that runs or reads something in the browser.
pub fn redirect_ok(uri: &str) -> bool {
    let Ok(u) = url::Url::parse(uri) else { return false };
    if uri.len() > URI_MAX || u.fragment().is_some() {
        return false;
    }
    match u.scheme() {
        "https" => u.host_str().is_some(),
        "http" => matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
        "javascript" | "data" | "file" | "vbscript" | "about" | "blob" | "ftp" | "ws" | "wss" => false,
        _ => true,
    }
}

/// PKCE S256 (RFC 7636): the verifier's sha256, base64url, is the challenge; a verifier is 43–128 unreserved characters.
pub fn pkce_ok(verifier: &str, challenge: &str) -> bool {
    let shaped = (43..=128).contains(&verifier.len()) && verifier.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b));
    shaped && safe_equal(&sha256(verifier), challenge)
}

pub struct McpAuth {
    pub db: Arc<Db>,
    pub clock: SharedClock,
    codes: Mutex<HashMap<String, (CodeFor, i64)>>,
}

impl std::fmt::Debug for McpAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("McpAuth")
    }
}

impl McpAuth {
    pub fn new(db: Arc<Db>, clock: SharedClock) -> Self {
        Self { db, clock, codes: Mutex::new(HashMap::new()) }
    }

    fn now(&self) -> i64 {
        self.clock.now_ms()
    }

    /// `POST /oauth/register` (RFC 7591): a public client, its answer as the RFC says it.
    pub fn register(&self, b: &serde_json::Map<String, Value>) -> std::result::Result<Value, OauthError> {
        let uris: Vec<String> =
            b.get("redirect_uris").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        if uris.is_empty() || uris.len() > URIS_MAX {
            return Err(oe("invalid_redirect_uri", format!("redirect_uris: one to {URIS_MAX} of them")));
        }
        if let Some(u) = uris.iter().find(|u| !redirect_ok(u)) {
            return Err(oe("invalid_redirect_uri", format!("{u}: an https address, http to localhost, or the app's own scheme")));
        }
        let auth = b.get("token_endpoint_auth_method").and_then(Value::as_str).unwrap_or("none");
        if auth != "none" {
            return Err(oe("invalid_client_metadata", "token_endpoint_auth_method: none (a public client, with PKCE)"));
        }
        let name: String = b
            .get("client_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or("An MCP client")
            .chars()
            .filter(|c| !c.is_control())
            .take(NAME_MAX)
            .collect();
        let id = token("mcpc_", 16);
        let now = self.now();
        let list = serde_json::to_string(&uris).unwrap_or_default();
        self.db
            .with(|c| {
                c.execute(
                    "INSERT INTO oauth_clients (id, name, redirect_uris, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![id, name, list, now],
                )
            })
            .map_err(|e| oe("server_error", e.to_string()))?;
        Ok(json!({
            "client_id": id, "client_name": name, "redirect_uris": uris, "client_id_issued_at": now / 1000,
            "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"], "token_endpoint_auth_method": "none",
        }))
    }

    pub fn client(&self, id: &str) -> Result<Option<Client>> {
        self.db.with(|c| {
            c.query_row("SELECT id, name, redirect_uris FROM oauth_clients WHERE id = ?1", [id], |r| {
                let uris: String = r.get(2)?;
                Ok(Client { id: r.get(0)?, name: r.get(1)?, redirect_uris: serde_json::from_str(&uris).unwrap_or_default() })
            })
            .optional()
        })
    }

    /// A one-time code for what the person allowed.
    pub fn code(&self, f: CodeFor) -> String {
        let code = token("", 32);
        let now = self.now();
        let mut codes = self.codes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        codes.retain(|_, (_, exp)| *exp > now);
        codes.insert(sha256(&code), (f, now + CODE_MS));
        code
    }

    /// `grant_type=authorization_code`: the code (once), checked against its client, redirect URI, PKCE verifier and
    /// (when sent) the resource's label; then the grant, replacing that client's earlier one for the same address.
    pub fn exchange(
        &self,
        code: &str,
        client_id: &str,
        redirect_uri: &str,
        verifier: &str,
        label: Option<&str>,
    ) -> std::result::Result<Tokens, OauthError> {
        let now = self.now();
        let taken = self.codes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&sha256(code));
        let Some((f, _)) = taken.filter(|(_, exp)| *exp > now) else {
            return Err(oe("invalid_grant", "that code expired or was used already: sign in again"));
        };
        if f.client_id != client_id || f.redirect_uri != redirect_uri {
            return Err(oe("invalid_grant", "that code was given to another client or redirect_uri"));
        }
        if !pkce_ok(verifier, &f.challenge) {
            return Err(oe("invalid_grant", "code_verifier doesn't match the code_challenge"));
        }
        if label.is_some_and(|l| l != f.label) {
            return Err(oe("invalid_target", "resource isn't the address the code was given for"));
        }
        let t = new_tokens();
        let id = crate::secrets::hex(&rand::random::<[u8; 6]>());
        self.db
            .tx(|tx| {
                // one grant per client and address: signing in again replaces it
                tx.execute(
                    "DELETE FROM mcp_grants WHERE user_id = ?1 AND client_id = ?2 AND label = ?3",
                    params![f.user_id, f.client_id, f.label],
                )?;
                tx.execute(
                    "INSERT INTO mcp_grants (id, user_id, client_id, label, access_hash, access_expires_at, refresh_hash, refresh_expires_at, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![id, f.user_id, f.client_id, f.label, sha256(&t.access), now + ACCESS_MS, sha256(&t.refresh), now + REFRESH_MS, now],
                )?;
                crate::rows::find::audit(tx, Some(&f.user_id), "mcp.grant", Some(&json!({ "id": id, "address": f.label })), now)?;
                Ok(())
            })
            .map_err(|e| oe("server_error", e.to_string()))?;
        Ok(t)
    }

    /// `grant_type=refresh_token`: new tokens for the grant, the refresh token rotated. The one before it, presented
    /// again, revokes the grant (RFC 9700 §4.14: only a copy of it would still be using it).
    pub fn refresh(&self, refresh: &str, client_id: &str) -> std::result::Result<Tokens, OauthError> {
        let now = self.now();
        let h = sha256(refresh);
        let t = new_tokens();
        self.db
            .tx(|tx| {
                let row: Option<(String, String, i64)> = tx
                    .query_row("SELECT id, client_id, refresh_expires_at FROM mcp_grants WHERE refresh_hash = ?1", [&h], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })
                    .optional()?;
                let Some((id, client, exp)) = row else {
                    let gone = tx.execute("DELETE FROM mcp_grants WHERE prev_refresh_hash = ?1", [&h])?;
                    return Ok(Err(if gone > 0 {
                        oe("invalid_grant", "that refresh token was used already, so its grant is revoked: sign in again")
                    } else {
                        oe("invalid_grant", "unknown or revoked refresh token: sign in again")
                    }));
                };
                if client != client_id {
                    return Ok(Err(oe("invalid_grant", "that refresh token is another client's")));
                }
                if exp <= now {
                    tx.execute("DELETE FROM mcp_grants WHERE id = ?1", [&id])?;
                    return Ok(Err(oe("invalid_grant", "that refresh token expired: sign in again")));
                }
                tx.execute(
                    "UPDATE mcp_grants SET access_hash = ?1, access_expires_at = ?2, refresh_hash = ?3, refresh_expires_at = ?4, prev_refresh_hash = ?5 WHERE id = ?6",
                    params![sha256(&t.access), now + ACCESS_MS, sha256(&t.refresh), now + REFRESH_MS, h, id],
                )?;
                Ok(Ok(()))
            })
            .map_err(|e| oe("server_error", e.to_string()))??;
        Ok(t)
    }

    /// A live access token (`Bearer wgm_…`): its grant. None for anything else, an expired one included (the client
    /// refreshes it on the 401).
    pub fn access(&self, auth: &str) -> Result<Option<Access>> {
        let Some(t) = bearer(auth).filter(|t| t.starts_with(ACCESS_PREFIX)) else { return Ok(None) };
        let now = self.now();
        let row: Option<(Access, i64, Option<i64>)> = self.db.with(|c| {
            c.query_row(
                "SELECT id, user_id, label, access_expires_at, last_used_at FROM mcp_grants WHERE access_hash = ?1",
                [sha256(t)],
                |r| Ok((Access { grant_id: r.get(0)?, user_id: r.get(1)?, label: r.get(2)? }, r.get(3)?, r.get(4)?)),
            )
            .optional()
        })?;
        let Some((a, _, used)) = row.filter(|(_, exp, _)| *exp > now) else { return Ok(None) };
        if used.is_none_or(|u| now - u > 60_000) {
            self.db.with(|c| c.execute("UPDATE mcp_grants SET last_used_at = ?1 WHERE id = ?2", params![now, a.grant_id]))?;
        }
        Ok(Some(a))
    }

    /// The person's grants, newest first.
    pub fn list(&self, user_id: &str) -> Result<Vec<GrantView>> {
        self.db.with(|c| {
            let mut s = c.prepare(
                "SELECT g.id, coalesce(o.name, ''), g.label, g.created_at, g.last_used_at FROM mcp_grants g
                 LEFT JOIN oauth_clients o ON o.id = g.client_id WHERE g.user_id = ?1 ORDER BY g.created_at DESC",
            )?;
            s.query_map([user_id], |r| {
                Ok(GrantView { id: r.get(0)?, client: r.get(1)?, label: r.get(2)?, created_at: r.get(3)?, last_used_at: r.get(4)? })
            })?
            .collect()
        })
    }

    /// Takes one of the person's grants away: whether it was there.
    pub fn revoke(&self, user_id: &str, id: &str) -> Result<bool> {
        let now = self.now();
        self.db.tx(|tx| {
            let n = tx.execute("DELETE FROM mcp_grants WHERE id = ?1 AND user_id = ?2", params![id, user_id])?;
            if n > 0 {
                crate::rows::find::audit(tx, Some(user_id), "mcp.revoke", Some(&json!({ "id": id })), now)?;
            }
            Ok(n > 0)
        })
    }
}

fn new_tokens() -> Tokens {
    Tokens { access: token(ACCESS_PREFIX, 32), refresh: token(REFRESH_PREFIX, 32), expires_in: ACCESS_MS }
}

/// The token a `Bearer …` header carries (any case of `Bearer`).
pub fn bearer(auth: &str) -> Option<&str> {
    let (scheme, rest) = auth.trim().split_once(char::is_whitespace)?;
    scheme.eq_ignore_ascii_case("bearer").then(|| rest.trim())
}

/// A `resource` (RFC 8707) as the client sent it, read as one of this grid's addresses: its label. The MCP endpoint
/// (`<address>/api/mcp`) or the address itself, a trailing `/` either way.
pub fn label_of(resource: &str, instance_url: impl Fn(&str) -> String) -> Option<String> {
    let r = resource.trim().trim_end_matches('/');
    let r = r.strip_suffix(MCP_PATH).unwrap_or(r);
    let host = r.split_once("://")?.1;
    let label = host.split('.').next()?;
    let ok = !label.is_empty() && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    (ok && instance_url(label) == r).then(|| label.to_owned())
}

#[cfg(test)]
#[path = "mcp_oauth_tests.rs"]
mod tests;
