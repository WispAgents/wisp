//! SCIM 2.0 (RFC 7643, 7644) for a team at `/scim/v2/<team>` (ADR-0152, `scim.rs`): what the team's identity provider
//! calls with the team's SCIM token (`Authorization: Bearer wgs_…`), and nothing else reaches.
//!
//! `ServiceProviderConfig`, `ResourceTypes`, `Schemas`; `Users` and `Groups`: list (`filter=attr eq "v"`,
//! `startIndex`, `count`), get, `POST`, `PUT`, `PATCH`, `DELETE`. Answers are `application/scim+json`, errors SCIM's.
use http::{HeaderMap, Method};
use serde_json::{Value, json};

use super::{Grid, query};
use crate::error::{GridError, Result, bad};
use crate::http::Resp;
use crate::scim::{GroupRec, Page, UserRec};
use crate::scim_ops::{GroupChange, UserFields, filter, member_ids, ops};
use crate::team_sso::TeamSso;

const USER: &str = "urn:ietf:params:scim:schemas:core:2.0:User";
const GROUP: &str = "urn:ietf:params:scim:schemas:core:2.0:Group";
const LIST: &str = "urn:ietf:params:scim:api:messages:2.0:ListResponse";
const ERROR: &str = "urn:ietf:params:scim:api:messages:2.0:Error";
/// The most one page lists.
const MAX_COUNT: i64 = 200;

fn scim(status: u16, v: &Value) -> Resp {
    let mut r = crate::http::json(status, v);
    if let Ok(ct) = http::HeaderValue::from_str("application/scim+json") {
        r.headers_mut().insert(http::header::CONTENT_TYPE, ct);
    }
    r
}

/// `204 No Content`: a deleted user or group.
fn gone() -> Resp {
    crate::http::respond(204, "application/scim+json", crate::http::empty(), &[])
}

fn error(e: &GridError) -> Resp {
    let status = e.status();
    let kind = match status {
        409 => Some("uniqueness"),
        400 => Some("invalidValue"),
        _ => None,
    };
    let mut v = json!({ "schemas": [ERROR], "status": status.to_string(), "detail": e.to_string() });
    if let Some(k) = kind {
        v["scimType"] = json!(k);
    }
    scim(status, &v)
}

fn meta(kind: &str, created: i64, modified: i64, at: &str) -> Value {
    json!({ "resourceType": kind, "created": crate::mail::iso_of(created), "lastModified": crate::mail::iso_of(modified), "location": at })
}

fn user_json(u: &UserRec, base: &str) -> Value {
    let mut v = json!({
        "schemas": [USER],
        "id": u.id,
        "userName": u.user_name,
        "active": u.active,
        "groups": u.groups.iter().map(|(id, n)| json!({ "value": id, "display": n, "$ref": format!("{base}/Groups/{id}") })).collect::<Vec<_>>(),
        "meta": meta("User", u.created_at, u.updated_at, &format!("{base}/Users/{}", u.id)),
    });
    if let Some(x) = &u.external_id {
        v["externalId"] = json!(x);
    }
    if let Some(d) = &u.display_name {
        v["displayName"] = json!(d);
        v["name"] = json!({ "formatted": d });
    }
    if let Some(e) = &u.email {
        v["emails"] = json!([{ "value": e, "type": "work", "primary": true }]);
    }
    v
}

fn group_json(g: &GroupRec, base: &str) -> Value {
    let mut v = json!({
        "schemas": [GROUP],
        "id": g.id,
        "displayName": g.display_name,
        "members": g.members.iter().map(|(id, n)| json!({ "value": id, "display": n, "$ref": format!("{base}/Users/{id}") })).collect::<Vec<_>>(),
        "meta": meta("Group", g.created_at, g.updated_at, &format!("{base}/Groups/{}", g.id)),
    });
    if let Some(x) = &g.external_id {
        v["externalId"] = json!(x);
    }
    v
}

fn list(total: i64, page: Page, items: &[Value]) -> Value {
    json!({ "schemas": [LIST], "totalResults": total, "startIndex": page.start, "itemsPerPage": items.len(), "Resources": items })
}

fn page(q: &str) -> Page {
    let n = |k: &str, d: i64| query(q, k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(d);
    Page { start: n("startIndex", 1).max(1), count: n("count", 100).clamp(0, MAX_COUNT) }
}

fn body(bytes: &[u8]) -> Result<Value> {
    if bytes.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(bytes).map_err(|_| bad("The body isn't JSON.", 400))
}

impl Grid {
    /// `/scim/v2/<slug>/…`.
    pub(super) async fn scim_route(&self, method: &Method, slug: &str, rest: &[&str], q: &str, h: &HeaderMap, bytes: &[u8]) -> Resp {
        let out = async {
            let t = self.scim.check(&Self::bearer(h), slug, self.sso.get(slug)?)?;
            self.scim_in(method, &t, rest, q, bytes).await
        }
        .await;
        out.unwrap_or_else(|e| error(&e))
    }

    #[allow(clippy::many_single_char_names)] // t, s, q, b, u, g: the team, the store, the query, a body, its user or group
    async fn scim_in(&self, method: &Method, t: &TeamSso, rest: &[&str], q: &str, bytes: &[u8]) -> Result<Resp> {
        let base = format!("{}/scim/v2/{}", self.cfg.public_url, t.slug);
        let s = &self.scim;
        match (method.as_str(), rest) {
            ("GET", ["ServiceProviderConfig"]) => Ok(scim(200, &service_provider_config(&base))),
            ("GET", ["ResourceTypes"]) => Ok(scim(200, &resource_types(&base))),
            ("GET", ["Schemas"]) => Ok(scim(
                200,
                &json!({ "schemas": [LIST], "totalResults": 2, "Resources": [{ "id": USER, "name": "User" }, { "id": GROUP, "name": "Group" }] }),
            )),
            ("GET", ["Users"]) => {
                let p = page(q);
                let (total, rows) = s.users(&t.team_id, filter(&query(q, "filter").unwrap_or_default())?.as_ref(), p)?;
                Ok(scim(200, &list(total, p, &rows.iter().map(|u| user_json(u, &base)).collect::<Vec<_>>())))
            }
            ("GET", ["Users", id]) => Ok(scim(200, &user_json(&s.user(&t.team_id, id)?, &base))),
            ("POST", ["Users"]) => {
                let b = body(bytes)?;
                let f = UserFields::of(b.as_object().ok_or_else(|| bad("A user is an object.", 400))?);
                let u = s.create_user(t, &f)?;
                if f.active == Some(false) {
                    return Ok(scim(201, &user_json(&s.update_user(t, &u.id, &f)?.0, &base)));
                }
                Ok(scim(201, &user_json(&u, &base)))
            }
            ("PUT", ["Users", id]) => {
                let b = body(bytes)?;
                let mut f = UserFields::of(b.as_object().ok_or_else(|| bad("A user is an object.", 400))?);
                f.active = f.active.or(Some(true));
                let (u, fx) = s.update_user(t, id, &f)?;
                self.scim_effects(fx).await;
                Ok(scim(200, &user_json(&u, &base)))
            }
            ("PATCH", ["Users", id]) => {
                let (u, fx) = s.update_user(t, id, &UserFields::patch(&ops(&body(bytes)?)?))?;
                self.scim_effects(fx).await;
                Ok(scim(200, &user_json(&u, &base)))
            }
            ("DELETE", ["Users", id]) => {
                let fx = s.delete_user(t, id)?;
                self.scim_effects(fx).await;
                Ok(gone())
            }
            ("GET", ["Groups"]) => {
                let p = page(q);
                let (total, rows) = s.groups(&t.team_id, filter(&query(q, "filter").unwrap_or_default())?.as_ref(), p)?;
                // `excludedAttributes=members`: Entra asks for groups without their members
                let lean = query(q, "excludedAttributes").is_some_and(|x| x.contains("members"));
                let items: Vec<Value> = rows
                    .iter()
                    .map(|g| group_json(&GroupRec { members: if lean { Vec::new() } else { g.members.clone() }, ..g.clone() }, &base))
                    .collect();
                Ok(scim(200, &list(total, p, &items)))
            }
            ("GET", ["Groups", id]) => Ok(scim(200, &group_json(&s.group(&t.team_id, id)?, &base))),
            ("POST", ["Groups"]) => {
                let b = body(bytes)?;
                let name = b.get("displayName").and_then(Value::as_str).unwrap_or_default();
                let members = b.get("members").map(member_ids).unwrap_or_default();
                let (g, fx) = s.create_group(t, name, b.get("externalId").and_then(Value::as_str), &members)?;
                self.scim_effects(fx).await;
                Ok(scim(201, &group_json(&g, &base)))
            }
            ("PUT", ["Groups", id]) => {
                let b = body(bytes)?;
                let change = GroupChange {
                    display_name: b.get("displayName").and_then(Value::as_str).map(str::to_owned),
                    set: Some(b.get("members").map(member_ids).unwrap_or_default()),
                    ..GroupChange::default()
                };
                let (g, fx) = s.update_group(t, id, &change)?;
                self.scim_effects(fx).await;
                Ok(scim(200, &group_json(&g, &base)))
            }
            ("PATCH", ["Groups", id]) => {
                let (g, fx) = s.update_group(t, id, &GroupChange::of(&ops(&body(bytes)?)?))?;
                self.scim_effects(fx).await;
                Ok(scim(200, &group_json(&g, &base)))
            }
            ("DELETE", ["Groups", id]) => {
                let fx = s.delete_group(t, id)?;
                self.scim_effects(fx).await;
                Ok(gone())
            }
            _ => Err(bad("Not a SCIM resource here.", 404)),
        }
    }

    /// What a SCIM change took away, finished: tunnels closed, boxes stopped.
    async fn scim_effects(&self, fx: crate::scim::Effects) {
        use crate::boxhost::BoxHost as _;
        for c in &fx.computers {
            self.tunnels.close(c);
        }
        for u in &fx.stop {
            if let Err(e) = self.boxes.stop(u, "turned off by the team's identity provider").await {
                tracing::warn!("grid: stopping a box SCIM turned off: {e}");
            }
        }
    }
}

fn service_provider_config(base: &str) -> Value {
    json!({
        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ServiceProviderConfig"],
        "documentationUri": "https://trywisp.dev/docs/guides/declare/team-sign-in/",
        "patch": { "supported": true },
        "bulk": { "supported": false, "maxOperations": 0, "maxPayloadSize": 0 },
        "filter": { "supported": true, "maxResults": MAX_COUNT },
        "changePassword": { "supported": false },
        "sort": { "supported": false },
        "etag": { "supported": false },
        "authenticationSchemes": [{ "type": "oauthbearertoken", "name": "Bearer token", "description": "The team's SCIM token (wisp team scim token <team>)", "primary": true }],
        "meta": { "resourceType": "ServiceProviderConfig", "location": format!("{base}/ServiceProviderConfig") }
    })
}

fn resource_types(base: &str) -> Value {
    let rt = |id: &str, ep: &str, schema: &str| {
        json!({ "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ResourceType"], "id": id, "name": id, "endpoint": format!("/{ep}"), "schema": schema,
            "meta": { "resourceType": "ResourceType", "location": format!("{base}/ResourceTypes/{id}") } })
    };
    json!({ "schemas": [LIST], "totalResults": 2, "Resources": [rt("User", "Users", USER), rt("Group", "Groups", GROUP)] })
}
