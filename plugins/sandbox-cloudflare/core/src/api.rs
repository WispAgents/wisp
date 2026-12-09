//! The one-time setup's account calls (ADR-0192 §6.2): the account found, its `workers.dev` subdomain, the router's
//! Durable Object namespace, and the container application that holds the sandboxes' containers (its shape as
//! wrangler sends it: the default scheduling policy, which pulls public Docker Hub images).

use serde_json::{Value, json};

use crate::{API, APP, BOX_CLASS, Req, SCRIPT};

/// The accounts the token reaches (to find the one when the destination doesn't name it).
pub fn accounts() -> Req {
    Req::get(format!("{API}/accounts?per_page=50"))
}

/// The only account in a list: its id and name (none, or more than one, and the destination must say).
pub fn only_account(v: &Value) -> Result<(String, String), usize> {
    let list = crate::result(v).as_array().map(Vec::as_slice).unwrap_or_default();
    match list {
        [a] => Ok((
            a.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
            a.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
        )),
        other => Err(other.len()),
    }
}

pub fn subdomain(account: &str) -> Req {
    Req::get(format!("{API}/accounts/{account}/workers/subdomain"))
}

/// The account's `workers.dev` subdomain (`acme` of `acme.workers.dev`), when it has registered one.
pub fn parse_subdomain(v: &Value) -> Option<String> {
    let s = crate::result(v).get("subdomain")?.as_str()?;
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| s.to_ascii_lowercase())
}

/// The router's address: `https://wisp-sandbox-router.<subdomain>.workers.dev`.
pub fn router_url(subdomain: &str) -> String {
    format!("https://{SCRIPT}.{subdomain}.workers.dev")
}

pub fn namespaces(account: &str) -> Req {
    Req::get(format!("{API}/accounts/{account}/workers/durable_objects/namespaces?per_page=1000"))
}

/// The router's `WispBox` namespace id.
pub fn box_namespace(v: &Value) -> Option<String> {
    crate::result(v)
        .as_array()?
        .iter()
        .find(|n| n.get("script").and_then(Value::as_str) == Some(SCRIPT) && n.get("class").and_then(Value::as_str) == Some(BOX_CLASS))
        .and_then(|n| n.get("id")?.as_str().map(str::to_owned))
}

fn apps(account: &str) -> String {
    format!("{API}/accounts/{account}/containers/applications")
}

pub fn list_apps(account: &str) -> Req {
    Req::get(format!("{}?name={APP}", apps(account)))
}

/// The application wisp made: its id and image.
pub fn find_app(v: &Value) -> Option<(String, String)> {
    let a = crate::result(v).as_array()?.iter().find(|a| a.get("name").and_then(Value::as_str) == Some(APP))?;
    let image = a.get("configuration").and_then(|c| c.get("image")).and_then(Value::as_str).unwrap_or_default();
    Some((a.get("id")?.as_str()?.to_owned(), image.to_owned()))
}

pub fn app_id(v: &Value) -> Option<String> {
    crate::result(v).get("id").and_then(Value::as_str).map(str::to_owned)
}

pub fn make_app(account: &str, namespace: &str, image: &str, instance: &str, max: u32) -> Req {
    let body = json!({
        "name": APP,
        "scheduling_policy": "default",
        "instances": 0,
        "max_instances": max,
        "constraints": { "tier": 1 },
        "configuration": { "image": image, "instance_type": instance, "observability": { "logs": { "enabled": true } } },
        "durable_objects": { "namespace_id": namespace },
    });
    Req::json("POST", apps(account), &body)
}

/// A new image or size for the application (setup again with another `image`).
pub fn update_app(account: &str, id: &str, image: &str, instance: &str, max: u32) -> Req {
    let body = json!({ "max_instances": max, "configuration": { "image": image, "instance_type": instance } });
    Req::json("PATCH", format!("{}/{id}", apps(account)), &body)
}

pub fn delete_app(account: &str, id: &str) -> Req {
    Req::delete(format!("{}/{id}", apps(account)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_finds_the_account_subdomain_namespace_and_app() {
        assert_eq!(only_account(&json!({"result":[{"id":"a1","name":"Acme"}]})), Ok(("a1".into(), "Acme".into())));
        assert_eq!(only_account(&json!({"result":[{"id":"a"},{"id":"b"}]})), Err(2));
        assert_eq!(parse_subdomain(&json!({"result":{"subdomain":"Acme-1"}})).as_deref(), Some("acme-1"));
        assert_eq!(parse_subdomain(&json!({"result":{"subdomain":"x.evil"}})), None);
        assert_eq!(router_url("acme"), "https://wisp-sandbox-router.acme.workers.dev");
        let ns =
            json!({"result":[{"id":"n0","script":"other","class":"WispBox"},{"id":"n1","script":"wisp-sandbox-router","class":"WispBox"}]});
        assert_eq!(box_namespace(&ns).as_deref(), Some("n1"));
        let a = json!({"result":[{"id":"app1","name":"wisp-sandbox","configuration":{"image":"docker.io/x:1"}}]});
        assert_eq!(find_app(&a), Some(("app1".into(), "docker.io/x:1".into())));
    }

    #[test]
    fn the_application_holds_the_routers_containers_and_nothing_secret() {
        let r = make_app("acc", "n1", crate::IMAGE, crate::INSTANCE, 20);
        let b: Value = serde_json::from_slice(&r.body).unwrap_or_default();
        assert_eq!(b["durable_objects"], json!({ "namespace_id": "n1" }));
        assert_eq!(b["configuration"]["image"], "docker.io/wispagents/sandbox:slim");
        assert_eq!((b["instances"].as_u64(), b["max_instances"].as_u64()), (Some(0), Some(20)));
        assert!(b["configuration"].get("environment_variables").is_none() && b["configuration"].get("secrets").is_none());
    }
}
