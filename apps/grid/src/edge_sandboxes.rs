//! Sandboxes on the edge (v1 grid/server.js `/api/sandboxes…` and the `sb-<id>--<handle>` address):
//!
//! - `GET /api/sandboxes`: whether this grid makes them, the sign-ins and env names they start with, and the list;
//! - `POST /api/sandboxes {name}` → 201 `{id, name, url, token}` (the token is said once; wisp keeps it as the peer's);
//! - `DELETE /api/sandboxes/<id>`: its box and home (hostd → boxd), then its row and token;
//! - `PUT|DELETE /api/sandboxes/logins/<agent>`, `PUT /api/sandboxes/env {key, value}`, `DELETE /api/sandboxes/env/<key>`.
//!
//! From wisp on a computer (its device token), an account's own box (its `Box` credential: a hub's, ADR-0148 §8, or a
//! person's with sandboxes on, ADR-0192) or the grid's pages (a session); never from a sandbox.

use http::{HeaderMap, Method};
use hyper::body::Incoming;
use serde_json::{Value, json};

use super::{Grid, Who, no};
use crate::boxhost::BoxHost as _;
use crate::error::{Result, bad};
use crate::http::{Resp, header_str, json, parse_body};
use crate::rows::SandboxRow;
use crate::sandboxes::Sandboxes;
use crate::trust::{Credential, Reach, may};

impl Grid {
    /// `sb-<id>--<handle>.<domain>`: the sandbox's own token, or its owner (their session or device).
    pub(super) async fn sandbox_reach(&self, req: http::Request<Incoming>, sb: &SandboxRow) -> Result<Resp> {
        let auth = header_str(req.headers(), "authorization").to_owned();
        let own = self.sandboxes.by_bearer(&auth).is_some_and(|r| r.id == sb.id);
        if !own {
            let Some(owner) = self.accounts.user_by_id(&sb.user_id)?.filter(|u| u.disabled == 0) else {
                return Ok(self.not_found(&req, "No such sandbox", "Nothing answers at this address."));
            };
            let go = format!("/go?sandbox={}", sb.id);
            let req = match self.address_own(req, &sb.label, &owner, &go, false) {
                super::handoff::Own::Done(r) => return Ok(r),
                super::handoff::Own::Next(r) => r,
            };
            let who = self.who(req.headers());
            let here = matches!(who, Who::Nobody).then(|| self.address_user(req.headers(), &sb.label, &owner)).flatten();
            let cred = match (who.credential(), &here) {
                (Some(c), _) => c,
                (None, Some(_)) => Credential::Cookie,
                (None, None) => {
                    let pq = req.uri().path_and_query().map_or("/", |p| p.as_str()).to_owned();
                    return Ok(self.sign_in_at(req.method(), req.headers(), &pq, &go));
                }
            };
            if let Some(r) = no(&may(cred, Reach::Sandbox)).filter(|_| cred != Credential::Session) {
                return Ok(r);
            }
            if here.is_none() && who.user().is_none_or(|u| u.id != sb.user_id) {
                return Err(bad("That sandbox isn't yours.", 403));
            }
            if cred == Credential::Cookie && self.foreign_origin(req.method(), req.headers(), &sb.label) {
                return Err(bad("forbidden origin", 403));
            }
            return self.proxy(req.map(super::incoming), &Sandboxes::box_user(sb), &sb.label).await;
        }
        self.proxy(req.map(super::incoming), &Sandboxes::box_user(sb), &sb.label).await
    }

    fn sandbox_view(&self, row: &SandboxRow) -> Value {
        Sandboxes::view(row, &self.cfg.instance_url(&row.label))
    }

    /// `/api/sandboxes…`
    pub(super) async fn sandboxes_route(&self, method: &Method, parts: &[&str], h: &HeaderMap, bytes: &[u8], who: &Who) -> Result<Resp> {
        let user = match who {
            // a box makes its own (its `Box` credential, an account's running box only, never a sandbox's): a team's hub
            // (ADR-0148 §8) under the hub's cap, a person's with sandboxes on (ADR-0192) under that person's, the same
            // sandboxes their computer would make, with their sign-ins
            Who::Device(u, _) | Who::Session(u) | Who::Box(u) => u.clone(),
            Who::Nobody => return Err(bad("Sign in first.", 401)),
        };
        let body = || parse_body(h, bytes);
        let s = &self.sandboxes;
        match (method.as_str(), parts) {
            ("GET", ["api", "sandboxes"]) => {
                let list: Vec<Value> = s.list(&user.id)?.iter().map(|r| self.sandbox_view(r)).collect();
                Ok(json(
                    200,
                    &json!({ "enabled": s.enabled && s.secrets.is_some(), "logins": s.logins(&user.id), "env": s.env_keys(&user.id), "sandboxes": list, "limit": s.per_user }),
                ))
            }
            ("POST", ["api", "sandboxes"]) => {
                let b = body()?;
                let taken = |label: &str| {
                    self.accounts.computer_by_label(label).ok().flatten().is_some()
                        || self.accounts.user_by_handle(label).ok().flatten().is_some()
                };
                let (row, token) = s.create(&user, b.get("name").and_then(Value::as_str).unwrap_or_default(), &taken)?;
                tracing::info!("grid: {} made sandbox {}", user.handle, row.id);
                // a hub's sandbox starts with its team's GitHub App token (ADR-0148 §8e): one in hand before it starts
                self.github_warm(&user.id).await;
                let mut v = self.sandbox_view(&row);
                v["token"] = json!(token);
                Ok(json(201, &v))
            }
            ("DELETE", ["api", "sandboxes", id]) => {
                let row = s.get(id)?.filter(|r| r.user_id == user.id).ok_or_else(|| bad("There's no such sandbox of yours.", 404))?;
                self.boxes.remove(&Sandboxes::box_user(&row)).await?;
                s.remove(&row)?;
                Ok(json(200, &json!({ "ok": true })))
            }
            ("PUT", ["api", "sandboxes", "logins", agent]) => {
                let b = body()?;
                s.set_login(&user.id, agent, b.get("token").and_then(Value::as_str).unwrap_or_default())?;
                Ok(json(200, &json!({ "logins": s.logins(&user.id) })))
            }
            ("DELETE", ["api", "sandboxes", "logins", agent]) => {
                s.drop_login(&user.id, agent)?;
                Ok(json(200, &json!({ "logins": s.logins(&user.id) })))
            }
            ("PUT" | "POST", ["api", "sandboxes", "env"]) => {
                let b = body()?;
                let f = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                s.set_env(&user.id, &f("key"), &f("value"))?;
                Ok(json(200, &json!({ "env": s.env_keys(&user.id) })))
            }
            ("DELETE", ["api", "sandboxes", "env", key]) => {
                s.drop_env(&user.id, key)?;
                Ok(json(200, &json!({ "env": s.env_keys(&user.id) })))
            }
            _ => Ok(json(404, &json!({ "error": "not found" }))),
        }
    }
}
