//! The router Worker's upload (`PUT /accounts/<a>/workers/scripts/wisp-sandbox-router`, multipart as wrangler sends
//! it): the module ([`ROUTER_JS`]), its two Durable Object classes (a `new_sqlite_classes` migration the first time
//! only), `containers: [{class_name: WispBox}]`, and its control secret as a `secret_text` binding.

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::{API, BOX_CLASS, LIST_CLASS, Req, SCRIPT};

/// The router Worker, as it runs in the user's account.
pub const ROUTER_JS: &str = include_str!("router.js");
/// The migration tag that made its classes: an upload sends the migration only while the script doesn't have it.
pub const MIGRATION: &str = "wisp-v1";
const MODULE: &str = "router.js";
/// Workers RPC to Durable Objects and `ctx.container` need a recent date.
const COMPAT_DATE: &str = "2025-10-01";
const BOUNDARY: &str = "wisp-sandbox-router-0f9e8d7c6b5a";

fn scripts(account: &str) -> String {
    format!("{API}/accounts/{account}/workers/scripts")
}

/// The account's scripts (to read the router's migration tag, when it's there).
pub fn list(account: &str) -> Req {
    Req::get(scripts(account))
}

/// The router's migration tag in a scripts list, when the router is there (`Some("")` with no tag).
pub fn migration_tag(v: &Value) -> Option<String> {
    crate::result(v)
        .as_array()?
        .iter()
        .find(|s| s.get("id").and_then(Value::as_str) == Some(SCRIPT))
        .map(|s| s.get("migration_tag").and_then(Value::as_str).unwrap_or_default().to_owned())
}

pub fn metadata(secret: &str, current_tag: Option<&str>) -> Value {
    let mut m = json!({
        "main_module": MODULE,
        "compatibility_date": COMPAT_DATE,
        "bindings": [
            { "type": "durable_object_namespace", "name": "BOX", "class_name": BOX_CLASS },
            { "type": "durable_object_namespace", "name": "LIST", "class_name": LIST_CLASS },
            { "type": "secret_text", "name": "WISP_ROUTER_SECRET", "text": secret },
        ],
        "containers": [{ "class_name": BOX_CLASS }],
    });
    if current_tag != Some(MIGRATION) {
        let mut mig = json!({ "new_tag": MIGRATION, "new_sqlite_classes": [BOX_CLASS, LIST_CLASS] });
        if let Some(t) = current_tag.filter(|t| !t.is_empty()) {
            mig["old_tag"] = json!(t);
        }
        m["migrations"] = mig;
    }
    m
}

/// The multipart upload.
pub fn upload(account: &str, secret: &str, current_tag: Option<&str>) -> Req {
    let meta = metadata(secret, current_tag).to_string();
    let mut body = String::new();
    for (name, file, ctype, content) in
        [("metadata", None, "application/json", meta.as_str()), (MODULE, Some(MODULE), "application/javascript+module", ROUTER_JS)]
    {
        let _ = write!(body, "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"");
        if let Some(f) = file {
            let _ = write!(body, "; filename=\"{f}\"");
        }
        let _ = write!(body, "\r\nContent-Type: {ctype}\r\n\r\n{content}\r\n");
    }
    let _ = write!(body, "--{BOUNDARY}--\r\n");
    Req {
        method: "PUT",
        url: format!("{}/{SCRIPT}", scripts(account)),
        headers: vec![("content-type".into(), format!("multipart/form-data; boundary={BOUNDARY}"))],
        body: body.into_bytes(),
    }
}

/// Its `workers.dev` route on.
pub fn enable_subdomain(account: &str) -> Req {
    Req::json("POST", format!("{}/{SCRIPT}/subdomain", scripts(account)), &json!({ "enabled": true, "previews_enabled": false }))
}

/// The router gone, its Durable Objects with it (teardown, when no computer's sandboxes are left).
pub fn delete(account: &str) -> Req {
    Req::delete(format!("{}/{SCRIPT}?force=true", scripts(account)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_first_upload_makes_the_classes_and_later_ones_dont() {
        let first = metadata("s", None);
        assert_eq!(first["migrations"], json!({ "new_tag": "wisp-v1", "new_sqlite_classes": ["WispBox", "WispList"] }));
        assert_eq!(first["containers"], json!([{ "class_name": "WispBox" }]));
        assert!(metadata("s", Some("wisp-v1")).get("migrations").is_none());
        assert_eq!(metadata("s", Some("v0"))["migrations"]["old_tag"], "v0");
    }

    #[test]
    fn the_upload_is_multipart_with_the_module_and_its_metadata() {
        let r = upload(&"a".repeat(32), "sec", None);
        assert_eq!(r.method, "PUT");
        assert!(r.url.ends_with("/workers/scripts/wisp-sandbox-router"));
        let b = String::from_utf8(r.body).unwrap();
        assert!(!ROUTER_JS.contains(BOUNDARY), "the boundary never occurs in the module");
        assert!(b.contains("name=\"router.js\"; filename=\"router.js\"\r\nContent-Type: application/javascript+module"));
        assert!(b.contains("export class WispBox") && b.ends_with(&format!("--{BOUNDARY}--\r\n")));
        assert_eq!(migration_tag(&json!({"result":[{"id":"wisp-sandbox-router","migration_tag":"wisp-v1"}]})).as_deref(), Some("wisp-v1"));
        assert_eq!(migration_tag(&json!({"result":[{"id":"other"}]})), None);
    }
}
