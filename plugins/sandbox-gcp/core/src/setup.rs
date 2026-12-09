//! The one-time setup in the user's project (ADR-0192 §6.6): the Cloud Run and IAM APIs on (Service Usage, a
//! long-running operation when it has to turn one on), and [`RUNTIME_SA`] made with no role, then the caller checked
//! for `iam.serviceAccounts.actAs` on it (Cloud Run refuses to run a service as an account the caller can't act as).

use serde_json::{Value, json};

use crate::{RUNTIME_SA, Req};

/// The APIs a sandbox needs on.
pub const APIS: [&str; 2] = ["run.googleapis.com", "iam.googleapis.com"];

fn usage(project: &str, api: &str) -> String {
    format!("https://serviceusage.googleapis.com/v1/projects/{project}/services/{api}")
}

pub fn api_state(project: &str, api: &str) -> Req {
    Req::get(usage(project, api))
}

pub fn api_enabled(v: &Value) -> bool {
    v.get("state").and_then(Value::as_str) == Some("ENABLED")
}

pub fn enable_api(project: &str, api: &str) -> Req {
    Req::json("POST", format!("{}:enable", usage(project, api)), &json!({}))
}

/// A long-running operation's name and whether it's done (and its error, if it failed).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Op {
    pub name: String,
    pub done: bool,
    pub error: Option<String>,
}

pub fn parse_op(v: &Value) -> Op {
    Op {
        name: v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
        done: v.get("done").and_then(Value::as_bool).unwrap_or(false),
        error: v.get("error").map(|e| e.get("message").and_then(Value::as_str).map_or_else(|| e.to_string(), str::to_owned)),
    }
}

/// Service Usage's operation, polled until done.
pub fn operation(name: &str) -> Req {
    Req::get(format!("https://serviceusage.googleapis.com/v1/{name}"))
}

/// The runtime account's email in `project` (a domain-scoped `example.com:proj` puts the domain after the name).
pub fn runtime_email(project: &str) -> String {
    match project.split_once(':') {
        Some((domain, name)) => format!("{RUNTIME_SA}@{name}.{domain}.iam.gserviceaccount.com"),
        None => format!("{RUNTIME_SA}@{project}.iam.gserviceaccount.com"),
    }
}

fn accounts(project: &str) -> String {
    format!("https://iam.googleapis.com/v1/projects/{project}/serviceAccounts")
}

pub fn get_runtime(project: &str) -> Req {
    Req::get(format!("{}/{}", accounts(project), runtime_email(project)))
}

/// Made with no role: it only names who the box runs as, so the metadata server gives the box nothing to use.
pub fn create_runtime(project: &str) -> Req {
    Req::json(
        "POST",
        accounts(project),
        &json!({
            "accountId": RUNTIME_SA,
            "serviceAccount": {
                "displayName": "wisp sandboxes",
                "description": "What wisp sandboxes run as. Grant it nothing: the sandbox must hold no access to this project.",
            },
        }),
    )
}

pub fn delete_runtime(project: &str) -> Req {
    Req::delete(format!("{}/{}", accounts(project), runtime_email(project)))
}

pub const ACT_AS: &str = "iam.serviceAccounts.actAs";

/// Whether the caller may run services as the runtime account.
pub fn test_act_as(project: &str) -> Req {
    Req::json("POST", format!("{}/{}:testIamPermissions", accounts(project), runtime_email(project)), &json!({ "permissions": [ACT_AS] }))
}

pub fn may_act_as(v: &Value) -> bool {
    v.get("permissions").and_then(Value::as_array).is_some_and(|p| p.iter().any(|x| x == ACT_AS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_turns_apis_on_and_makes_a_role_less_runtime_account() {
        assert_eq!(
            enable_api("p1x", "run.googleapis.com").url,
            "https://serviceusage.googleapis.com/v1/projects/p1x/services/run.googleapis.com:enable"
        );
        assert!(api_enabled(&json!({ "state": "ENABLED" })) && !api_enabled(&json!({ "state": "DISABLED" })));
        let op = parse_op(&json!({ "name": "operations/acf.1", "done": true, "error": { "code": 7, "message": "billing is off" } }));
        assert_eq!((op.done, op.error.as_deref()), (true, Some("billing is off")));
        assert_eq!(operation(&op.name).url, "https://serviceusage.googleapis.com/v1/operations/acf.1");
        assert_eq!(runtime_email("my-proj"), "wisp-sandbox-runtime@my-proj.iam.gserviceaccount.com");
        assert_eq!(runtime_email("example.com:proj"), "wisp-sandbox-runtime@proj.example.com.iam.gserviceaccount.com");
        let c: Value = serde_json::from_slice(&create_runtime("my-proj").body).unwrap();
        assert_eq!(c["accountId"], "wisp-sandbox-runtime");
        assert!(!c.to_string().contains("role"), "no role is ever granted to it: {c}");
        assert!(may_act_as(&json!({ "permissions": [ACT_AS] })) && !may_act_as(&json!({})));
    }
}
