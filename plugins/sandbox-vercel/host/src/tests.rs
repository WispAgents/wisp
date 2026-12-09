//! The provider against a fake Vercel (a `Net` answering as its REST API does, and recording every request): setup,
//! a sandbox's whole start, one that fails, a missing or moved setup.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::services::{Net, NetRequest, NetResponse};
use wisp_kernel::{BoxFuture, Clock};
use wisp_sandbox_api::provider::{CreateSpec, DestConfig, QuietSetup, RemoteState, SandboxProvider};

use super::*;

const API: &str = "https://api.vercel.com";
const TOKEN: &str = "vcp_secret_token";
const NOW: i64 = 1_796_644_800_000;

#[derive(Default)]
struct Fake {
    seen: Mutex<Vec<NetRequest>>,
    project: Mutex<bool>,
    sandbox: Mutex<Option<Value>>,
    reads: AtomicUsize,
    /// "ok" or "fail" (the session fails as it starts)
    mode: Mutex<&'static str>,
}

fn ok(v: &Value) -> NetResponse {
    NetResponse { status: 200, headers: Vec::new(), body: v.to_string().into_bytes() }
}

fn err(http: u16, code: &str) -> NetResponse {
    NetResponse { status: http, headers: Vec::new(), body: json!({ "error": { "code": code, "message": code } }).to_string().into_bytes() }
}

impl Fake {
    fn answer(&self, r: &NetRequest) -> NetResponse {
        assert!(r.headers.iter().any(|(k, v)| k == "authorization" && v == &format!("Bearer {TOKEN}")), "{} has no bearer", r.url);
        let mode = *self.mode.lock().unwrap();
        let sb = format!("{API}/v2/sandboxes/wisp-sb-0123abcd?projectId=prj_1&teamId=team_1");
        match (r.method.as_str(), r.url.as_str()) {
            ("GET", x) if x == format!("{API}/v2/user") => ok(&json!({ "user": { "username": "ada", "billing": { "plan": "hobby" } } })),
            ("GET", x) if x == format!("{API}/v2/teams/team_1") => ok(&json!({ "id": "team_1", "billing": { "plan": "pro" } })),
            ("GET", x) if x == format!("{API}/v9/projects/wisp-sandboxes?teamId=team_1") => {
                if *self.project.lock().unwrap() {
                    ok(&json!({ "id": "prj_1" }))
                } else {
                    err(404, "not_found")
                }
            }
            ("POST", x) if x == format!("{API}/v11/projects?teamId=team_1") => {
                *self.project.lock().unwrap() = true;
                ok(&json!({ "id": "prj_1", "name": "wisp-sandboxes" }))
            }
            ("POST", x) if x == format!("{API}/v3/sandboxes?teamId=team_1") => {
                let b: Value = serde_json::from_slice(&r.body).unwrap();
                let s = json!({ "name": b["name"], "status": "pending", "currentSessionId": "sess_1", "tags": b["tags"] });
                *self.sandbox.lock().unwrap() = Some(s.clone());
                ok(&json!({
                    "sandbox": s,
                    "session": { "id": "sess_1", "status": "pending" },
                    "routes": [{ "port": 4477, "subdomain": "sb-abc", "url": "https://sb-abc.vercel.run" }],
                }))
            }
            ("GET", x) if x == sb => {
                let Some(mut s) = self.sandbox.lock().unwrap().clone() else { return err(404, "not_found") };
                if self.reads.fetch_add(1, Ordering::SeqCst) > 0 {
                    s["status"] = json!(if mode == "fail" { "failed" } else { "running" });
                }
                *self.sandbox.lock().unwrap() = Some(s.clone());
                let status = s["status"].clone();
                ok(&json!({ "sandbox": s, "session": { "id": "sess_1", "status": status, "stopReason": "image not found" }, "routes": [] }))
            }
            ("POST", x) if x == format!("{API}/v2/sandboxes/sessions/sess_1/cmd?teamId=team_1") => ok(
                &json!({ "command": { "id": "cmd_1", "name": "sh", "args": [], "cwd": "/", "sessionId": "sess_1", "exitCode": null, "startedAt": 1 } }),
            ),
            ("GET", x) if x.starts_with(&format!("{API}/v2/sandboxes?project=prj_1&limit=100&namePrefix=wisp-sb-")) => ok(
                &json!({ "sandboxes": self.sandbox.lock().unwrap().iter().cloned().collect::<Vec<_>>(), "pagination": { "count": 1, "next": null } }),
            ),
            ("DELETE", x) if x == sb => {
                if self.sandbox.lock().unwrap().take().is_some() {
                    ok(&json!({ "sandbox": {} }))
                } else {
                    err(404, "not_found")
                }
            }
            other => panic!("the fake Vercel doesn't know {other:?}"),
        }
    }
}

struct Net0(Arc<Fake>);
impl Net for Net0 {
    fn fetch(&self, req: NetRequest) -> BoxFuture<'static, wisp_kernel::Result<NetResponse>> {
        let a = self.0.answer(&req);
        self.0.seen.lock().unwrap().push(req);
        Box::pin(async move { Ok(a) })
    }
}

struct Time(AtomicI64);
impl Clock for Time {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
    fn sleep(&self, ms: u64) -> BoxFuture<'static, ()> {
        self.0.fetch_add(i64::try_from(ms).unwrap(), Ordering::SeqCst);
        Box::pin(async {})
    }
}

fn provider(f: &Arc<Fake>) -> VercelSandbox {
    let p = VercelSandbox::default();
    let _ = p.env.set(Env { net: Arc::new(Net0(f.clone())), clock: Arc::new(Time(AtomicI64::new(NOW))), tick_ms: 3_000 });
    p
}

fn dest(state: Value) -> DestConfig {
    DestConfig {
        name: "vercel-dev".into(),
        provider: "vercel".into(),
        config: BTreeMap::from([("team".into(), json!("team_1"))]),
        secrets: BTreeMap::from([("token".into(), TOKEN.to_owned())]),
        bootstrap_state: state,
        host: "h0123456789ab".into(),
    }
}

fn made() -> Value {
    json!({ "team": "team_1", "project": "wisp-sandboxes", "projectId": "prj_1", "plan": "pro" })
}

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123abcd".into(),
        name: "fix".into(),
        claim_hash: format!("sha256:{}", "c".repeat(64)),
        deadline_ms: Some(NOW + 2 * 3_600_000),
        ..CreateSpec::default()
    }
}

#[tokio::test]
async fn setup_reads_the_plan_and_makes_the_project_once() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    assert_eq!(p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap().state, made());
    f.seen.lock().unwrap().clear();
    p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap();
    assert!(!f.seen.lock().unwrap().iter().any(|r| r.method == "POST"), "nothing is made twice");
    let s = p.status(&dest(made())).await.unwrap();
    assert!(s.ready && s.message == "Project wisp-sandboxes; sandboxes run at most 300 min.", "{s:?}");
}

#[tokio::test]
async fn a_sandbox_starts_wisp_and_is_reached_on_vercel_run() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    let c = p.create(&dest(made()), spec()).await.unwrap();
    assert_eq!((c.id.as_str(), c.endpoint.as_str(), c.tls_pin), ("wisp-sb-0123abcd", "https://sb-abc.vercel.run", None));
    let seen = f.seen.lock().unwrap().clone();
    let create = seen.iter().find(|r| r.url.contains("/v3/sandboxes")).unwrap();
    let b: Value = serde_json::from_slice(&create.body).unwrap();
    assert_eq!(b["timeout"], 2 * 3_600_000, "Vercel ends it at its deadline");
    let cmd = seen.iter().position(|r| r.url.contains("/cmd")).expect("wisp is started");
    let running = seen.iter().rposition(|r| r.method == "GET" && r.url.contains("/v2/sandboxes/wisp-sb")).unwrap();
    assert!(cmd > running, "wisp starts once the session runs");
    assert!(String::from_utf8_lossy(&seen[cmd].body).contains(&format!("wisp-agents@{VERSION}")));
    for r in &seen {
        assert!(!String::from_utf8_lossy(&r.body).contains(TOKEN), "the token is only a header: {}", r.url);
    }
    let listed = p.list(&dest(made())).await.unwrap();
    assert_eq!(
        listed.iter().map(|r| (r.id.as_str(), r.host.as_str(), r.state)).collect::<Vec<_>>(),
        [("wisp-sb-0123abcd", "h0123456789ab", RemoteState::Running)]
    );
    assert!(p.remove(&dest(made()), "prod-api").await.unwrap_err().message.contains("isn't a wisp sandbox"));
    p.teardown(&dest(made())).await.unwrap();
    assert!(f.sandbox.lock().unwrap().is_none());
    assert_eq!(p.probe(&dest(made()), "wisp-sb-0123abcd").await.unwrap(), RemoteState::Gone);
    p.remove(&dest(made()), "wisp-sb-0123abcd").await.unwrap();
}

#[tokio::test]
async fn a_sandbox_that_fails_is_deleted_and_said_why() {
    let f = Arc::new(Fake::default());
    *f.mode.lock().unwrap() = "fail";
    let e = provider(&f).create(&dest(made()), spec()).await.unwrap_err();
    assert!(e.message.contains("failed: image not found"), "{}", e.message);
    assert!(f.sandbox.lock().unwrap().is_none(), "nothing is left running");
    assert!(!f.seen.lock().unwrap().iter().any(|r| r.url.contains("/cmd")));
}

#[tokio::test]
async fn a_destination_not_set_up_or_moved_says_so() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    assert!(p.status(&dest(Value::Null)).await.unwrap().message.contains("Set up vercel-dev first"));
    let mut moved = dest(made());
    moved.config.insert("team".into(), json!("acme"));
    assert!(p.create(&moved, spec()).await.unwrap_err().message.contains("set it up again"));
    let mut none = dest(made());
    none.secrets.clear();
    assert!(p.status(&none).await.unwrap().message.contains("Paste a Vercel access token"));
    let hobby = json!({ "team": "team_1", "project": "wisp-sandboxes", "projectId": "prj_1", "plan": "hobby" });
    p.create(&dest(hobby), spec()).await.unwrap();
    let b: Value = serde_json::from_slice(&f.seen.lock().unwrap().iter().find(|r| r.url.contains("/v3/")).unwrap().body).unwrap();
    assert_eq!(b["timeout"], 45 * 60_000, "Hobby's cap");
}
