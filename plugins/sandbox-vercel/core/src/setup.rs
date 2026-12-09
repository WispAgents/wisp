//! The one-time setup's Vercel calls (ADR-0192 §6.3): who the token is and on which plan (Hobby caps a sandbox at
//! 45 minutes), and the project sandboxes belong to, made when it isn't there.

use serde_json::{Value, json};

use crate::{API, Req, Scope};

/// The longest a sandbox may run on Hobby, and on any other plan (Vercel's own caps).
pub const HOBBY_MAX_MS: i64 = 45 * 60_000;
pub const PLAN_MAX_MS: i64 = 5 * 60 * 60_000;

pub fn user() -> Req {
    Req::get(format!("{API}/v2/user"))
}

/// The token's username (said in setup).
pub fn parse_user(v: &Value) -> String {
    let u = v.get("user").unwrap_or(v);
    u.get("username").or_else(|| u.get("email")).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// The team, read by its id or slug (`/v2/teams/<id>`, or `?slug=`).
pub fn team(scope: &Scope) -> Option<Req> {
    let t = scope.0.as_ref()?;
    Some(Req::get(if t.starts_with("team_") { format!("{API}/v2/teams/{t}") } else { format!("{API}/v2/teams?slug={t}") }))
}

/// The plan an account or team answer says (`hobby`, `pro`, `enterprise`), when it says.
pub fn parse_plan(v: &Value) -> Option<String> {
    let o = v.get("user").or_else(|| v.get("team")).unwrap_or(v);
    o.get("billing").and_then(|b| b.get("plan")).and_then(Value::as_str).map(str::to_owned)
}

/// The longest a sandbox may run on `plan` (unknown plans get the general cap: Vercel refuses past theirs, said).
pub fn max_ms(plan: Option<&str>) -> i64 {
    if plan == Some("hobby") { HOBBY_MAX_MS } else { PLAN_MAX_MS }
}

pub fn get_project(scope: &Scope, name: &str) -> Req {
    Req::get(scope.on(&format!("{API}/v9/projects/{name}")))
}

pub fn make_project(scope: &Scope, name: &str) -> Req {
    Req::json("POST", scope.on(&format!("{API}/v11/projects")), &json!({ "name": name }))
}

/// A project answer's id.
pub fn project_id(v: &Value) -> Option<String> {
    v.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_and_project_are_read() {
        assert_eq!(parse_plan(&json!({"user":{"billing":{"plan":"hobby"}}})).as_deref(), Some("hobby"));
        assert_eq!(parse_plan(&json!({"billing":{"plan":"pro"}})).as_deref(), Some("pro"));
        assert_eq!(max_ms(Some("hobby")), 45 * 60_000);
        assert_eq!(max_ms(None), 5 * 60 * 60_000);
        assert_eq!(parse_user(&json!({"user":{"username":"ada"}})), "ada");
        assert_eq!(project_id(&json!({"id":"prj_1"})).as_deref(), Some("prj_1"));
        assert_eq!(team(&Scope(Some("acme".into()))).unwrap().url, "https://api.vercel.com/v2/teams?slug=acme");
        assert!(team(&Scope(None)).is_none());
        assert_eq!(make_project(&Scope(Some("team_1".into())), "wisp-sandboxes").url, "https://api.vercel.com/v11/projects?teamId=team_1");
    }
}
