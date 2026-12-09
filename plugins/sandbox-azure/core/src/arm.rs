//! The one-time setup's Azure Resource Manager calls (ADR-0192 §6.5): the subscription read (is it on?), the
//! `Microsoft.ContainerInstance` resource provider registered (an asynchronous registration, polled), and the resource
//! group made (tagged `wisp-managed`, so teardown only ever deletes a group wisp made, and only when it's empty).

use serde_json::{Value, json};

use crate::{ARM, Req};

const RP: &str = "Microsoft.ContainerInstance";
const RM_API: &str = "2021-04-01";

pub fn subscription(sub: &str) -> Req {
    Req::get(format!("{ARM}/subscriptions/{sub}?api-version=2022-12-01"))
}

/// Its display name and whether it can make things (`Enabled`; `Warned` still can, `Disabled`/`PastDue` can't).
pub fn parse_subscription(v: &Value) -> (String, bool) {
    let name = v.get("displayName").and_then(Value::as_str).unwrap_or_default().to_owned();
    let state = v.get("state").and_then(Value::as_str).unwrap_or_default();
    (name, matches!(state, "Enabled" | "Warned"))
}

pub fn provider(sub: &str) -> Req {
    Req::get(format!("{ARM}/subscriptions/{sub}/providers/{RP}?api-version={RM_API}"))
}

pub fn register(sub: &str) -> Req {
    Req::json("POST", format!("{ARM}/subscriptions/{sub}/providers/{RP}/register?api-version={RM_API}"), &json!({}))
}

/// `Registered`, `Registering`, `NotRegistered`, `Unregistered`.
pub fn registration(v: &Value) -> &str {
    v.get("registrationState").and_then(Value::as_str).unwrap_or_default()
}

fn group_url(sub: &str, group: &str) -> String {
    format!("{ARM}/subscriptions/{sub}/resourcegroups/{group}?api-version={RM_API}")
}

pub fn get_group(sub: &str, group: &str) -> Req {
    Req::get(group_url(sub, group))
}

pub fn make_group(sub: &str, group: &str, location: &str) -> Req {
    Req::json("PUT", group_url(sub, group), &json!({ "location": location, "tags": { "wisp-managed": "true" } }))
}

pub fn delete_group(sub: &str, group: &str) -> Req {
    Req::delete(group_url(sub, group))
}

/// Whether wisp made the group (its tag): only then may teardown delete it.
pub fn group_is_ours(v: &Value) -> bool {
    v.get("tags").and_then(|t| t.get("wisp-managed")).and_then(Value::as_str) == Some("true")
}

/// What else is in the group (one page is enough to know it isn't empty).
pub fn resources(sub: &str, group: &str) -> Req {
    Req::get(format!("{ARM}/subscriptions/{sub}/resourceGroups/{group}/resources?api-version={RM_API}&$top=100"))
}

/// Whether the group holds anything but wisp's own sandboxes (being deleted).
pub fn holds_others(v: &Value) -> bool {
    v.get("value").and_then(Value::as_array).into_iter().flatten().any(|r| {
        let ty = r.get("type").and_then(Value::as_str).unwrap_or_default();
        let name = r.get("name").and_then(Value::as_str).unwrap_or_default();
        !(ty.eq_ignore_ascii_case("Microsoft.ContainerInstance/containerGroups") && name.starts_with(crate::aci::PREFIX))
    }) || v.get("nextLink").and_then(Value::as_str).is_some_and(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_reads_the_subscription_and_registration() {
        assert_eq!(parse_subscription(&json!({"displayName":"Dev","state":"Warned"})), ("Dev".into(), true));
        assert!(!parse_subscription(&json!({"state":"Disabled"})).1);
        assert_eq!(registration(&json!({"registrationState":"Registering"})), "Registering");
        assert_eq!(
            make_group("s", "wisp-sandboxes", "eastus").url,
            "https://management.azure.com/subscriptions/s/resourcegroups/wisp-sandboxes?api-version=2021-04-01"
        );
    }

    #[test]
    fn a_group_is_deleted_only_when_wisp_made_it_and_it_holds_nothing_else() {
        assert!(group_is_ours(&json!({"tags":{"wisp-managed":"true"}})) && !group_is_ours(&json!({"tags":{}})));
        let ours = json!({"value":[{"type":"Microsoft.ContainerInstance/containerGroups","name":"wisp-sb-0123abcd"}]});
        assert!(!holds_others(&ours));
        let mixed = json!({"value":[{"type":"Microsoft.Storage/storageAccounts","name":"data"}]});
        assert!(holds_others(&mixed));
        assert!(holds_others(&json!({"value":[],"nextLink":"https://management.azure.com/x"})));
    }
}
