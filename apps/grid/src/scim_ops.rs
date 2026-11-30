//! SCIM 2.0's request shapes (RFC 7644), read into plain changes: the list filter, a user's and a group's fields, and
//! `PATCH` operations, as Okta and Microsoft Entra send them. Pure: no store, no clock.
//!
//! Each provider has its habits, all taken: `op` in any case (`Replace`), `active` as a string (`"False"`), a patch
//! with no `path` whose value is an object of fields, `members[value eq "…"]` as a path, and `emails[type eq
//! "work"].value`.
use serde_json::{Map, Value};

use crate::error::{Result, bad};

/// `attr eq "value"`: the only filter the providers send (`userName`, `externalId`, `displayName`, `id`,
/// `emails.value`); attribute names compared in any case, as RFC 7644 §3.4.2.2 says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub attr: String,
    pub value: String,
}

pub fn filter(f: &str) -> Result<Option<Filter>> {
    let f = f.trim();
    if f.is_empty() {
        return Ok(None);
    }
    let refuse = || bad(format!("filter: only `attribute eq \"value\"` is understood here, not {f}"), 400);
    let (attr, rest) = f.split_once(char::is_whitespace).ok_or_else(refuse)?;
    let (op, value) = rest.trim().split_once(char::is_whitespace).ok_or_else(refuse)?;
    if !op.eq_ignore_ascii_case("eq") {
        return Err(refuse());
    }
    let value = value.trim();
    let value = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).ok_or_else(refuse)?.replace("\\\"", "\"");
    let attr = match attr.to_ascii_lowercase().as_str() {
        "username" => "userName",
        "externalid" => "externalId",
        "displayname" => "displayName",
        "id" => "id",
        "emails.value" | "emails[type eq \"work\"].value" => "email",
        _ => return Err(refuse()),
    };
    Ok(Some(Filter { attr: attr.to_owned(), value }))
}

/// A boolean as the providers write it: `true`, `"True"`, `"false"`.
pub fn truthy(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::String(s) if s.eq_ignore_ascii_case("true") => Some(true),
        Value::String(s) if s.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    }
}

/// A user's fields as SCIM sends them; None where it said nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserFields {
    pub user_name: Option<String>,
    pub external_id: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub active: Option<bool>,
}

/// The work (or primary, or first) address of an `emails` list.
fn email_of(v: &Value) -> Option<String> {
    let list = v.as_array()?;
    let pick = list
        .iter()
        .find(|e| e.get("primary").and_then(truthy) == Some(true))
        .or_else(|| list.iter().find(|e| e.get("type").and_then(Value::as_str) == Some("work")))
        .or_else(|| list.first())?;
    pick.get("value").and_then(Value::as_str).map(|s| s.trim().to_lowercase())
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(|s| s.trim().to_owned())
}

impl UserFields {
    /// From a full user (`POST`, `PUT`).
    pub fn of(o: &Map<String, Value>) -> Self {
        let mut f = Self::default();
        for (k, v) in o {
            f.set(k, v);
        }
        f
    }

    /// One field by its SCIM path; an unknown one is left alone (providers send `name`, `title`, `locale`…).
    fn set(&mut self, path: &str, v: &Value) {
        match path.to_ascii_lowercase().as_str() {
            "username" => self.user_name = text(v),
            "externalid" => self.external_id = text(v),
            "displayname" => self.display_name = text(v),
            "name.formatted" => self.display_name = self.display_name.take().or_else(|| text(v)),
            "name" => {
                if self.display_name.is_none() {
                    self.display_name = v.get("formatted").and_then(text);
                }
            }
            "emails" => self.email = email_of(v),
            "emails[type eq \"work\"].value" | "emails.value" => self.email = text(v).map(|s| s.to_lowercase()),
            "active" => self.active = truthy(v),
            _ => {}
        }
    }

    /// The changes a user's `PATCH` makes.
    pub fn patch(ops: &[Op]) -> Self {
        let mut f = Self::default();
        for op in ops {
            match (&op.path, &op.value) {
                (Some(p), v) if op.kind != OpKind::Remove => f.set(p, v),
                (None, Value::Object(o)) => {
                    for (k, v) in o {
                        f.set(k, v);
                    }
                }
                (Some(p), _) if p.eq_ignore_ascii_case("externalId") => f.external_id = Some(String::new()),
                _ => {}
            }
        }
        f
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    Add,
    Replace,
    Remove,
}

/// One `PATCH` operation.
#[derive(Debug, Clone, PartialEq)]
pub struct Op {
    pub kind: OpKind,
    pub path: Option<String>,
    pub value: Value,
}

/// A `PATCH` body's operations (`urn:ietf:params:scim:api:messages:2.0:PatchOp`).
pub fn ops(body: &Value) -> Result<Vec<Op>> {
    let list = body
        .get("Operations")
        .or_else(|| body.get("operations"))
        .and_then(Value::as_array)
        .ok_or_else(|| bad("A PATCH has its Operations.", 400))?;
    list.iter()
        .map(|o| {
            let kind = match o.get("op").and_then(Value::as_str).unwrap_or_default().to_ascii_lowercase().as_str() {
                "add" => OpKind::Add,
                "replace" => OpKind::Replace,
                "remove" => OpKind::Remove,
                other => return Err(bad(format!("op: add, replace or remove, not {other:?}"), 400)),
            };
            let path = o.get("path").and_then(Value::as_str).map(str::to_owned).filter(|p| !p.is_empty());
            Ok(Op { kind, path, value: o.get("value").cloned().unwrap_or(Value::Null) })
        })
        .collect()
}

/// What a group's `PATCH` does to it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupChange {
    pub display_name: Option<String>,
    /// all its members, when the change says them all
    pub set: Option<Vec<String>>,
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

/// The ids in a `members` value (`[{ "value": "id" }]`, or one of them).
pub fn member_ids(v: &Value) -> Vec<String> {
    let one = |m: &Value| m.get("value").and_then(Value::as_str).map(str::to_owned);
    match v {
        Value::Array(a) => a.iter().filter_map(one).collect(),
        Value::Object(_) => one(v).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// `members[value eq "id"]` → `id`.
fn member_path(p: &str) -> Option<String> {
    let inner = p.get(..8).filter(|h| h.eq_ignore_ascii_case("members["))?;
    let inner = p[inner.len()..].strip_suffix(']')?;
    let (a, rest) = inner.trim().split_once(char::is_whitespace)?;
    let (op, v) = rest.trim().split_once(char::is_whitespace)?;
    (a.eq_ignore_ascii_case("value") && op.eq_ignore_ascii_case("eq")).then(|| v.trim().trim_matches('"').to_owned())
}

impl GroupChange {
    pub fn of(ops: &[Op]) -> Self {
        let mut g = Self::default();
        for op in ops {
            let path = op.path.as_deref().unwrap_or_default();
            let lower = path.to_ascii_lowercase();
            match (op.kind, lower.as_str()) {
                (OpKind::Add, "members") => g.add.extend(member_ids(&op.value)),
                (OpKind::Replace, "members") => g.set = Some(member_ids(&op.value)),
                (OpKind::Remove, "members") if op.value.is_null() => g.set = Some(Vec::new()),
                (OpKind::Remove, "members") => g.remove.extend(member_ids(&op.value)),
                (OpKind::Remove, p) if p.starts_with("members[") => g.remove.extend(member_path(path)),
                (OpKind::Add | OpKind::Replace, "displayname") => g.display_name = text(&op.value),
                (OpKind::Add | OpKind::Replace, "") => {
                    if let Some(n) = op.value.get("displayName").and_then(text) {
                        g.display_name = Some(n);
                    }
                    if let Some(m) = op.value.get("members") {
                        if op.kind == OpKind::Add { g.add.extend(member_ids(m)) } else { g.set = Some(member_ids(m)) }
                    }
                }
                _ => {}
            }
        }
        g
    }
}

#[cfg(test)]
#[path = "scim_ops_tests.rs"]
mod tests;
