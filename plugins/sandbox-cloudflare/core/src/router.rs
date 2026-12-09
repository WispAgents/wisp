//! The host's calls to the router Worker (`/_wisp/…`, with the router secret as bearer; the host adds it): start a
//! sandbox's container, end it, list them, read one. A sandbox's id is its wisp sandbox id (lowercase hex); its address
//! is `<router>/sb/<id>`.

use serde_json::{Value, json};
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, RemoteState};

use crate::Req;

/// A router id: lowercase letters and digits, ≤ 40 (what the router takes, and nothing else is ever sent).
pub fn id_of(sandbox_id: &str) -> String {
    sandbox_id.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).take(40).collect()
}

pub fn ours(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The sandbox's endpoint behind the router.
pub fn endpoint(router: &str, id: &str) -> String {
    format!("{router}/sb/{id}")
}

pub fn create(router: &str, spec: &CreateSpec, host: &str) -> Req {
    let name: String = spec.name.chars().filter(|c| !c.is_control()).take(60).collect();
    let body = json!({
        "id": id_of(&spec.sandbox_id),
        "host": host,
        "name": name,
        "deadline": spec.deadline_ms.unwrap_or(0),
        "env": spec.env(),
    });
    Req::json("POST", format!("{router}/_wisp/create"), &body)
}

pub fn remove(router: &str, id: &str) -> Req {
    Req::json("POST", format!("{router}/_wisp/remove"), &json!({ "id": id }))
}

pub fn list(router: &str) -> Req {
    Req::get(format!("{router}/_wisp/list"))
}

pub fn state(router: &str, id: &str) -> Req {
    Req::get(format!("{router}/_wisp/state/{id}"))
}

/// A state answer: gone when the router doesn't know it, running while its container is, else starting.
pub fn parse_state(v: &Value) -> RemoteState {
    match (v.get("known").and_then(Value::as_bool), v.get("running").and_then(Value::as_bool)) {
        (_, Some(true)) => RemoteState::Running,
        // not known, or known with its container ended (its wisp exited, or Cloudflare stopped it): nothing to reach
        (Some(_), _) => RemoteState::Gone,
        _ => RemoteState::Starting,
    }
}

/// A list answer's sandboxes.
pub fn parse_list(v: &Value) -> Vec<RemoteSandbox> {
    v.get("sandboxes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let id = s.get("id")?.as_str()?.to_owned();
            let text = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            ours(&id).then(|| RemoteSandbox {
                sandbox: id.clone(),
                name: text("name"),
                host: text("host"),
                state: if s.get("running").and_then(Value::as_bool) == Some(true) { RemoteState::Running } else { RemoteState::Gone },
                id,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_sandbox_is_started_with_only_its_spec_env() {
        let spec = CreateSpec {
            sandbox_id: "0123ABCD".into(),
            name: "fix\nit".into(),
            claim_hash: format!("sha256:{}", "c".repeat(64)),
            deadline_ms: Some(5),
            ..CreateSpec::default()
        };
        let r = create("https://wisp-sandbox-router.acme.workers.dev", &spec, "h1");
        assert_eq!(r.url, "https://wisp-sandbox-router.acme.workers.dev/_wisp/create");
        let b: Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!((b["id"].as_str(), b["name"].as_str(), b["deadline"].as_i64()), (Some("0123abcd"), Some("fixit"), Some(5)));
        let env: Vec<&String> = b["env"].as_object().unwrap().keys().collect();
        assert_eq!(env, ["WISP_HOST", "WISP_SANDBOX", "WISP_SANDBOX_CLAIM", "WISP_SANDBOX_DEADLINE"]);
        assert_eq!(endpoint("https://r.acme.workers.dev", "0123abcd"), "https://r.acme.workers.dev/sb/0123abcd");
    }

    #[test]
    fn states_and_lists_are_read() {
        assert_eq!(parse_state(&json!({"known":false,"running":false})), RemoteState::Gone);
        assert_eq!(parse_state(&json!({"known":true,"running":true})), RemoteState::Running);
        assert_eq!(parse_state(&json!({"known":true,"running":false})), RemoteState::Gone);
        let l = parse_list(&json!({"sandboxes":[{"id":"0123abcd","host":"h1","name":"fix","running":true},{"id":"../x","host":"h1"}]}));
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].id.as_str(), l[0].host.as_str(), l[0].state), ("0123abcd", "h1", RemoteState::Running));
        assert!(ours("0123abcd") && !ours("a/b") && !ours(""));
    }
}
