#![allow(clippy::unwrap_used)]

use serde_json::json;

use super::*;

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123ABCD".into(),
        name: "fix\nit".into(),
        claim_hash: format!("sha256:{}", "c".repeat(64)),
        deadline_ms: Some(1_000_000 + 3_600_000),
        ..CreateSpec::default()
    }
}

#[test]
fn a_sandbox_is_made_with_only_wisps_port_its_deadline_and_nothing_secret() {
    let r = create(&Scope(Some("team_1".into())), "prj_1", &spec(), crate::IMAGE, "h0123456789ab", 3_600_000);
    assert_eq!((r.method, r.url.as_str()), ("POST", "https://api.vercel.com/v3/sandboxes?teamId=team_1"));
    let b: Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(b["name"], "wisp-sb-0123abcd");
    assert_eq!(b["ports"], json!([4477]));
    assert_eq!(b["persistent"], false);
    assert_eq!(b["timeout"], 3_600_000);
    assert_eq!(b["resources"], json!({ "vcpus": 2 }));
    assert_eq!(
        b["tags"],
        json!({ "wisp-managed": "true", "wisp-host": "h0123456789ab", "wisp-sandbox": "0123ABCD", "wisp-name": "fixit" })
    );
    assert_eq!(b["tags"].as_object().unwrap().len(), 4, "Vercel takes at most 5 tags");
    let env: Vec<&String> = b["env"].as_object().unwrap().keys().collect();
    assert_eq!(env, ["WISP_HOST", "WISP_SANDBOX", "WISP_SANDBOX_CLAIM", "WISP_SANDBOX_DEADLINE"]);
}

#[test]
fn it_starts_this_exact_wisp_detached() {
    let r = start(&Scope(None), "sess_1", &spec(), "1.0.0-alpha.31");
    assert_eq!(r.url, "https://api.vercel.com/v2/sandboxes/sessions/sess_1/cmd");
    let b: Value = serde_json::from_slice(&r.body).unwrap();
    assert!(b.get("wait").is_none(), "detached: wisp keeps running");
    assert_eq!((b["command"].as_str(), b["sudo"].as_bool()), (Some("sh"), Some(false)));
    let s = b["args"][1].as_str().unwrap();
    assert!(s.contains("wisp-agents@1.0.0-alpha.31") && s.ends_with("exec wisp serve --port 4477\n"), "{s}");
    assert!(script("1.0;rm -rf /").contains("wisp-agents@1.0rm-rf"), "a version can't break out of the script");
}

#[test]
fn sizes_and_timeouts_fit_vercels_limits() {
    assert_eq!(vcpus(None, None), 2);
    assert_eq!(vcpus(Some(1000), Some(6000)), 4, "2 GB a vCPU");
    assert_eq!(vcpus(Some(64_000), None), 8);
    assert_eq!(timeout_ms(Some(10_000_000), 0, 2_700_000), 2_700_000, "the plan's cap");
    assert_eq!(timeout_ms(Some(60_000), 0, 2_700_000), 300_000);
    assert_eq!(timeout_ms(None, 0, 18_000_000), 18_000_000);
}

#[test]
fn a_sandbox_is_read_with_its_route_on_vercel_run_only() {
    let made = json!({
        "sandbox": { "name": "wisp-sb-0123abcd", "status": "pending", "currentSessionId": "s1", "tags": { "wisp-managed": "true", "wisp-host": "h1", "wisp-sandbox": "0123abcd", "wisp-name": "fix" } },
        "session": { "id": "s1", "status": "running" },
        "routes": [{ "port": 3000, "subdomain": "x", "url": "https://x.vercel.run" }, { "port": 4477, "subdomain": "sb-abc", "url": "https://sb-abc.vercel.run" }],
    });
    let s = parse(&made).unwrap();
    assert_eq!((s.session.as_str(), s.state, s.url.as_deref()), ("s1", RemoteState::Running, Some("https://sb-abc.vercel.run")));
    let r = s.remote().unwrap();
    assert_eq!((r.id.as_str(), r.sandbox.as_str(), r.host.as_str()), ("wisp-sb-0123abcd", "0123abcd", "h1"));
    let evil = json!({ "sandbox": { "name": "wisp-sb-1" }, "routes": [{ "port": 4477, "subdomain": "x", "url": "https://evil.example" }] });
    assert_eq!(parse(&evil).unwrap().url, None);
    let by_sub = json!({ "sandbox": { "name": "wisp-sb-1" }, "routes": [{ "port": 4477, "subdomain": "sb-2", "url": "" }] });
    assert_eq!(parse(&by_sub).unwrap().url.as_deref(), Some("https://sb-2.vercel.run"));
    let stopped = json!({ "sandbox": { "name": "wisp-sb-1" }, "session": { "id": "s", "status": "failed", "stopReason": "oom" } });
    let s = parse(&stopped).unwrap();
    assert_eq!((s.state, s.status.as_str()), (RemoteState::Gone, "failed: oom"));
}

#[test]
fn only_wisps_own_sandboxes_are_named_and_listed() {
    assert!(ours("wisp-sb-0123abcd") && !ours("prod-api") && !ours("wisp-sb-") && !ours("wisp-sb-a/../b"));
    let (l, next) = parse_list(&json!({ "sandboxes": [
        { "name": "wisp-sb-1", "status": "running", "tags": { "wisp-managed": "true" } },
        { "name": "other", "status": "running", "tags": { "wisp-managed": "true" } },
    ], "pagination": { "count": 2, "next": "c2" } }));
    assert_eq!(l.iter().filter_map(Sandbox::remote).count(), 1);
    assert_eq!(next.as_deref(), Some("c2"));
    assert!(list(&Scope(None), "prj_1", Some("c2&x=1")).url.ends_with("namePrefix=wisp-sb-"), "a strange cursor isn't sent");
}
