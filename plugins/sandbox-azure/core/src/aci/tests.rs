#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use serde_json::json;

use super::*;

const SUB: &str = "00000000-1111-2222-3333-444444444444";

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123ABCD".into(),
        name: "fix\nthe bug".into(),
        claim_hash: format!("sha256:{}", "c".repeat(64)),
        deadline_ms: Some(1_796_700_000_000),
        self_tls: true,
        labels: BTreeMap::new(),
        ..CreateSpec::default()
    }
}

#[test]
fn a_group_runs_wisp_with_nothing_secret_no_identity_and_no_restart() {
    let r = create_group(SUB, "wisp-sandboxes", "westeurope", &spec(), IMAGE_FOR_TEST, "h0123456789ab");
    assert_eq!(r.method, "PUT");
    assert_eq!(
        r.url,
        format!(
            "https://management.azure.com/subscriptions/{SUB}/resourceGroups/wisp-sandboxes/providers/Microsoft.ContainerInstance/containerGroups/wisp-sb-0123abcd?api-version=2023-05-01"
        )
    );
    let b: Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(b["location"], "westeurope");
    assert_eq!(
        b["tags"],
        json!({ "wisp-managed": "true", "wisp-host": "h0123456789ab", "wisp-sandbox": "0123ABCD", "wisp-name": "fixthe bug" })
    );
    let p = &b["properties"];
    assert_eq!((p["osType"].as_str(), p["restartPolicy"].as_str()), (Some("Linux"), Some("Never")));
    assert!(b.get("identity").is_none(), "no managed identity: nothing in the box can act as the subscription");
    assert_eq!(p["ipAddress"], json!({ "type": "Public", "ports": [{ "protocol": "TCP", "port": 4477 }] }));
    let c = &p["containers"][0];
    assert_eq!(c["name"], "wisp");
    assert_eq!(c["properties"]["resources"]["requests"], json!({ "cpu": 2.0, "memoryInGB": 4.0 }));
    let env = c["properties"]["environmentVariables"].as_array().unwrap();
    assert!(env.iter().all(|e| e.get("secureValue").is_none()));
    let names: Vec<&str> = env.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["WISP_HOST", "WISP_SANDBOX", "WISP_SANDBOX_CLAIM", "WISP_SANDBOX_DEADLINE", "WISP_SANDBOX_SELF_TLS"]);
}

const IMAGE_FOR_TEST: &str = crate::IMAGE;

#[test]
fn sizes_round_up_to_what_aci_takes() {
    assert_eq!(size(None, None), (2.0, 4.0));
    assert_eq!(size(Some(1500), Some(3000)), (1.5, 3.0));
    assert_eq!(size(Some(250), Some(100)), (1.0, 1.0));
    assert_eq!(size(Some(16_000), Some(64_000)), (4.0, 16.0));
}

#[test]
fn only_wisps_own_groups_in_this_destination_are_ever_named() {
    let id = group_id(SUB, "wisp-sandboxes", "0123abcd");
    assert!(ours(SUB, "wisp-sandboxes", &id));
    assert!(ours(SUB, "wisp-sandboxes", &id.replace("resourceGroups", "resourcegroups")), "ARM ids are case-insensitive");
    assert!(!ours(SUB, "other", &id));
    assert!(!ours(SUB, "wisp-sandboxes", &id.replace("wisp-sb-0123abcd", "prod-db")));
    assert!(!ours(SUB, "wisp-sandboxes", &format!("{id}/../prod")));
    assert!(next("https://management.azure.com/subscriptions/x?$skiptoken=1").is_some());
    assert!(next("https://evil.example/subscriptions/x").is_none());
}

#[test]
fn a_groups_state_comes_from_provisioning_and_its_container() {
    let g = |prov: &str, state: &str, cur: &str, ip: &str| {
        parse_group(&json!({
            "id": "/x", "tags": {},
            "properties": {
                "provisioningState": prov,
                "ipAddress": { "ip": ip },
                "instanceView": { "state": state },
                "containers": [{ "properties": { "instanceView": {
                    "currentState": { "state": cur, "detailStatus": "Error" },
                    "events": [{ "type": "Warning", "message": "Failed to pull image \"x\"" }],
                } } }],
            },
        }))
        .unwrap()
    };
    assert_eq!(g("Creating", "Pending", "Waiting", "").state, RemoteState::Starting);
    assert_eq!(g("Succeeded", "Running", "Running", "").state, RemoteState::Starting, "no address yet");
    assert_eq!(g("Succeeded", "Running", "Running", "20.1.2.3").state, RemoteState::Running);
    let failed = g("Failed", "", "Waiting", "");
    assert_eq!((failed.state, failed.failure.as_deref()), (RemoteState::Gone, Some("Failed to pull image \"x\"")));
    let stopped = g("Succeeded", "Stopped", "Terminated", "20.1.2.3");
    assert_eq!((stopped.state, stopped.failure.as_deref()), (RemoteState::Gone, Some("it stopped: Error")));
    // a list leaves out the instance view
    let listed = parse_group(&json!({ "id": "/x", "properties": { "provisioningState": "Succeeded", "ipAddress": { "ip": "1.2.3.4" } } }));
    assert_eq!(listed.unwrap().state, RemoteState::Running);
}

#[test]
fn the_pin_is_the_first_pin_line_in_the_log() {
    let pin = format!("sha256:{}", "a".repeat(64));
    let later = format!("sha256:{}", "b".repeat(64));
    let v = json!({ "content": format!("starting\nWISP_SANDBOX_TLS_PIN={pin}\nWISP_SANDBOX_TLS_PIN={later}\nready\n") });
    assert_eq!(parse_pin(&v), Some(pin));
    assert_eq!(parse_pin(&json!({ "content": "WISP_SANDBOX_TLS_PIN=sha256:nothex" })), None);
    assert_eq!(tail(&json!({ "content": "a\nb\nc" }), 2), "b\nc");
}

#[test]
fn a_listed_group_says_whose_sandbox_it_is() {
    let (groups, next) = parse_list(&json!({
        "value": [
            { "id": "/a", "tags": { "wisp-managed": "true", "wisp-host": "h1", "wisp-sandbox": "0123abcd", "wisp-name": "fix" },
              "properties": { "provisioningState": "Succeeded", "ipAddress": { "ip": "1.2.3.4" } } },
            { "id": "/b", "tags": {}, "properties": {} },
        ],
        "nextLink": "https://management.azure.com/subscriptions/x?$skiptoken=1",
    }));
    let r: Vec<_> = groups.iter().filter_map(Group::remote).collect();
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].id.as_str(), r[0].sandbox.as_str(), r[0].host.as_str(), r[0].name.as_str()), ("/a", "0123abcd", "h1", "fix"));
    assert!(next.is_some());
}
