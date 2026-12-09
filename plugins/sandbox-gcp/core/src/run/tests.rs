use serde_json::{Value, json};
use wisp_sandbox_api::provider::{CreateSpec, RemoteState};

use super::*;

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123abcd".into(),
        name: "fix the login\u{7}".into(),
        claim_hash: format!("sha256:{}", "a".repeat(64)),
        deadline_ms: Some(1_800_000_000_000),
        ..CreateSpec::default()
    }
}

fn body(r: &Req) -> Value {
    serde_json::from_slice(&r.body).unwrap()
}

/// ADR-0192 §3.2: a service's env is readable by any project viewer (`services.get`): only the spec's non-secret env.
#[test]
fn secrets_never_appear_in_provider_create_request() {
    let r = create_service("my-proj", "europe-west1", &spec(), crate::IMAGE, "h0123456789ab");
    assert_eq!(r.url, "https://run.googleapis.com/v2/projects/my-proj/locations/europe-west1/services?serviceId=wisp-sb-0123abcd");
    let b = body(&r);
    let c = &b["template"]["containers"][0];
    let names: Vec<&str> = c["env"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["WISP_HOST", "WISP_SANDBOX", "WISP_SANDBOX_CLAIM", "WISP_SANDBOX_DEADLINE"],
        "no self-TLS: Google's edge serves HTTPS"
    );
    let text = b.to_string();
    for word in ["TOKEN", "OAUTH", "ANTHROPIC", "wsb_", "nonce", "bearer", "secret"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
    assert!(!names.contains(&"PORT"), "Cloud Run sets PORT itself");
    assert_eq!(c["ports"][0]["containerPort"], 4477);
    assert_eq!(b["template"]["scaling"], json!({ "minInstanceCount": 1, "maxInstanceCount": 1 }));
    assert_eq!((c["resources"]["cpuIdle"].as_bool(), b["template"]["timeout"].as_str()), (Some(false), Some("3600s")));
    assert_eq!(b["labels"]["wisp-host"], "h0123456789ab");
    assert_eq!(b["annotations"]["wisp-name"], "fix the login", "no control character");
}

/// ADR-0192 edge case: the box runs as an account with no role, never the project's default compute account.
#[test]
fn sandbox_has_no_cloud_identity_inside() {
    let b = body(&create_service("my-proj", "us-central1", &spec(), crate::IMAGE, "h"));
    assert_eq!(b["template"]["serviceAccount"], "wisp-sandbox-runtime@my-proj.iam.gserviceaccount.com");
    assert!(!b.to_string().contains("compute@developer"));
}

#[test]
fn sizes_labels_and_names_are_what_cloud_run_takes() {
    assert_eq!(size(None, None), (2, 4096));
    assert_eq!(size(Some(500), Some(256)), (1, 512));
    assert_eq!(size(Some(3000), None), (4, 4096));
    assert_eq!(size(Some(7000), Some(1024)), (8, 4096), "8 CPUs need 4 GiB");
    assert_eq!(size(Some(99_000), Some(99_999)), (8, 32_768));
    assert_eq!(label("Peer:One/Two"), "peeronetwo");
    assert_eq!(service_id("0123ABCD"), "wisp-sb-0123abcd");
    assert!(ours("p1", "r1", "projects/p1/locations/r1/services/wisp-sb-0123abcd"));
    for bad in [
        "projects/p1/locations/r1/services/prod-api",
        "projects/p2/locations/r1/services/wisp-sb-1",
        "projects/p1/locations/r1/services/wisp-sb-",
        "projects/p1/locations/r1/services/wisp-sb-1/../x",
    ] {
        assert!(!ours("p1", "r1", bad), "{bad}");
    }
    let l = list("p1", "r1", Some("a b/c"));
    assert!(l.url.ends_with("services?pageSize=100&pageToken=a+b%2Fc"), "{}", l.url);
}

#[test]
fn services_read_their_state_url_and_owner() {
    let up = json!({
        "name": "projects/p1/locations/r1/services/wisp-sb-0123abcd", "uri": "https://wisp-sb-0123abcd-uc.a.run.app",
        "reconciling": false, "terminalCondition": { "type": "Ready", "state": "CONDITION_SUCCEEDED" },
        "labels": { "wisp-managed": "true", "wisp-sandbox": "0123abcd", "wisp-host": "h1" },
        "annotations": { "wisp-host": "h1", "wisp-name": "fix it" },
    });
    let s = parse_service(&up).unwrap();
    assert_eq!((s.state, s.uri.as_str()), (RemoteState::Running, "https://wisp-sb-0123abcd-uc.a.run.app"));
    let r = s.remote().unwrap();
    assert_eq!((r.sandbox.as_str(), r.host.as_str(), r.name.as_str()), ("0123abcd", "h1", "fix it"));
    let mut starting = up.clone();
    starting["reconciling"] = json!(true);
    assert_eq!(parse_service(&starting).unwrap().state, RemoteState::Starting);
    let failed = json!({ "name": "n", "terminalCondition": { "state": "CONDITION_FAILED", "message": "Image 'x' not found." } });
    let f = parse_service(&failed).unwrap();
    assert_eq!((f.state, f.failure.as_deref()), (RemoteState::Gone, Some("Image 'x' not found.")));
    assert!(f.remote().is_none(), "not wisp's");
    let (all, next) = parse_list(&json!({ "services": [up, failed], "nextPageToken": "t" }));
    assert_eq!((all.len(), next.as_deref()), (2, Some("t")));
}
