//! The provider against a fake Cloudflare (a `Net` answering as its v4 API and as the router Worker does, and
//! recording every request): setup in order and once, a sandbox's start through the router, a container that stops as
//! it starts, a changed token, teardown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::services::{Net, NetRequest, NetResponse};
use wisp_kernel::{BoxFuture, Clock};
use wisp_sandbox_api::provider::{CreateSpec, DestConfig, QuietSetup, RemoteState, SandboxProvider};
use wisp_sandbox_cloudflare_core::router_secret;

use super::*;

const API: &str = "https://api.cloudflare.com/client/v4";
const TOKEN: &str = "cf_api_token_value";
const ROUTER: &str = "https://wisp-sandbox-router.acme.workers.dev";

fn acct() -> String {
    "0123456789abcdef0123456789abcdef".into()
}

#[derive(Default)]
struct Fake {
    seen: Mutex<Vec<NetRequest>>,
    /// the router's migration tag, once uploaded
    script: Mutex<Option<String>>,
    /// the secret the router was uploaded with
    secret: Mutex<String>,
    app: Mutex<Option<String>>,
    /// sandboxes the router holds: id → (host, running)
    boxes: Mutex<BTreeMap<String, (String, bool)>>,
    /// "ok", or "stops" (the container stops as it starts)
    mode: Mutex<&'static str>,
}

fn ok(v: &Value) -> NetResponse {
    NetResponse { status: 200, headers: Vec::new(), body: json!({ "success": true, "errors": [], "result": v }).to_string().into_bytes() }
}

fn raw(status: u16, v: &Value) -> NetResponse {
    NetResponse { status, headers: Vec::new(), body: v.to_string().into_bytes() }
}

fn bearer(r: &NetRequest) -> String {
    r.headers.iter().find(|(k, _)| k == "authorization").map(|(_, v)| v.trim_start_matches("Bearer ").to_owned()).unwrap_or_default()
}

impl Fake {
    fn answer(&self, r: &NetRequest) -> NetResponse {
        let base = format!("{API}/accounts/{}", acct());
        let (method, url) = (r.method.as_str(), r.url.as_str());
        if let Some(path) = url.strip_prefix(&format!("{ROUTER}/_wisp/")) {
            return self.router(r, path);
        }
        assert_eq!(bearer(r), TOKEN, "{url} is sent with the token");
        match (method, url) {
            ("GET", x) if x == format!("{API}/accounts?per_page=50") => ok(&json!([{ "id": acct(), "name": "Acme" }])),
            ("GET", x) if x == format!("{base}/workers/subdomain") => ok(&json!({ "subdomain": "acme" })),
            ("GET", x) if x == format!("{base}/workers/scripts") => {
                let s = self.script.lock().unwrap().clone();
                ok(&json!(s.map(|t| vec![json!({ "id": "wisp-sandbox-router", "migration_tag": t })]).unwrap_or_default()))
            }
            ("PUT", x) if x == format!("{base}/workers/scripts/wisp-sandbox-router") => {
                let body = String::from_utf8_lossy(&r.body).into_owned();
                let meta: Value = serde_json::from_str(body.split("\r\n\r\n").nth(1).unwrap().split("\r\n--").next().unwrap()).unwrap();
                *self.secret.lock().unwrap() = meta["bindings"][2]["text"].as_str().unwrap().to_owned();
                let tag = meta["migrations"]["new_tag"].as_str().map(str::to_owned).or_else(|| self.script.lock().unwrap().clone());
                *self.script.lock().unwrap() = tag;
                ok(&json!({ "id": "wisp-sandbox-router" }))
            }
            ("POST", x) if x == format!("{base}/workers/scripts/wisp-sandbox-router/subdomain") => ok(&json!({ "enabled": true })),
            ("GET", x) if x.starts_with(&format!("{base}/workers/durable_objects/namespaces")) => {
                ok(&json!([{ "id": "ns_box", "script": "wisp-sandbox-router", "class": "WispBox" }]))
            }
            ("GET", x) if x == format!("{base}/containers/applications?name=wisp-sandbox") => ok(&json!(
                self.app
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|i| json!({ "id": "app_1", "name": "wisp-sandbox", "configuration": { "image": i } }))
                    .collect::<Vec<_>>()
            )),
            ("POST", x) if x == format!("{base}/containers/applications") => {
                let b: Value = serde_json::from_slice(&r.body).unwrap();
                assert_eq!(b["durable_objects"]["namespace_id"], "ns_box");
                *self.app.lock().unwrap() = Some(b["configuration"]["image"].as_str().unwrap().to_owned());
                ok(&json!({ "id": "app_1" }))
            }
            ("PATCH", x) if x == format!("{base}/containers/applications/app_1") => {
                let b: Value = serde_json::from_slice(&r.body).unwrap();
                *self.app.lock().unwrap() = Some(b["configuration"]["image"].as_str().unwrap().to_owned());
                ok(&json!({ "id": "app_1" }))
            }
            ("DELETE", x) if x == format!("{base}/containers/applications/app_1") => {
                *self.app.lock().unwrap() = None;
                ok(&json!({}))
            }
            ("DELETE", x) if x == format!("{base}/workers/scripts/wisp-sandbox-router?force=true") => {
                *self.script.lock().unwrap() = None;
                ok(&json!({}))
            }
            other => panic!("the fake Cloudflare doesn't know {other:?}"),
        }
    }

    fn router(&self, r: &NetRequest, path: &str) -> NetResponse {
        if bearer(r) != *self.secret.lock().unwrap() {
            return raw(401, &json!({ "error": "unauthorized" }));
        }
        let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
        let mut boxes = self.boxes.lock().unwrap();
        match (r.method.as_str(), path) {
            ("POST", "create") => {
                let id = body["id"].as_str().unwrap().to_owned();
                boxes.insert(id, (body["host"].as_str().unwrap().to_owned(), *self.mode.lock().unwrap() != "stops"));
                raw(200, &json!({ "running": true }))
            }
            ("POST", "remove") => {
                boxes.remove(body["id"].as_str().unwrap());
                raw(200, &json!({ "removed": body["id"] }))
            }
            ("GET", "list") => raw(
                200,
                &json!({ "sandboxes": boxes.iter().map(|(id, (h, run))| json!({ "id": id, "host": h, "name": "fix", "running": run })).collect::<Vec<_>>() }),
            ),
            ("GET", p) if p.starts_with("state/") => {
                let b = boxes.get(&p[6..]);
                raw(200, &json!({ "known": b.is_some(), "running": b.is_some_and(|b| b.1) }))
            }
            other => panic!("the fake router doesn't know {other:?}"),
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

fn provider(f: &Arc<Fake>) -> Containers {
    let p = Containers::default();
    let _ = p.env.set(Env { net: Arc::new(Net0(f.clone())), clock: Arc::new(Time(AtomicI64::new(1_796_644_800_000))), tick_ms: 3_000 });
    p
}

fn dest(state: Value) -> DestConfig {
    DestConfig {
        name: "cf-dev".into(),
        provider: "cloudflare".into(),
        config: BTreeMap::new(),
        secrets: BTreeMap::from([("api_token".into(), TOKEN.to_owned())]),
        bootstrap_state: state,
        host: "h0123456789ab".into(),
    }
}

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123abcd".into(),
        name: "fix".into(),
        claim_hash: format!("sha256:{}", "c".repeat(64)),
        ..CreateSpec::default()
    }
}

async fn set_up(p: &Containers) -> Value {
    p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap().state
}

#[tokio::test]
async fn setup_uploads_the_router_and_makes_the_application_once() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    let state = set_up(&p).await;
    assert_eq!(
        state,
        json!({ "account": acct(), "router": ROUTER, "namespace": "ns_box", "app": "app_1", "image": "docker.io/wispagents/sandbox:slim" })
    );
    assert_eq!(*f.secret.lock().unwrap(), router_secret(TOKEN, &acct()), "the router's secret is made from the token");
    assert!(!state.to_string().contains(&router_secret(TOKEN, &acct())), "and is never kept");
    let order: Vec<String> = f.seen.lock().unwrap().iter().map(|r| format!("{} {}", r.method, r.url.rsplit('/').next().unwrap())).collect();
    let at = |s: &str| order.iter().position(|o| o.contains(s)).unwrap_or_else(|| panic!("{s} in {order:?}"));
    assert!(at("PUT wisp-sandbox-router") < at("namespaces") && at("namespaces") < at("POST applications"), "{order:?}");

    f.seen.lock().unwrap().clear();
    set_up(&p).await;
    let again = f.seen.lock().unwrap().clone();
    assert!(!again.iter().any(|r| r.method == "POST" && r.url.ends_with("/applications")), "the application isn't made twice");
    let up = again.iter().find(|r| r.method == "PUT").unwrap();
    assert!(!String::from_utf8_lossy(&up.body).contains("new_sqlite_classes"), "the classes migrate once");
}

#[tokio::test]
async fn a_sandbox_starts_through_the_router_with_nothing_secret() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    let state = set_up(&p).await;
    f.seen.lock().unwrap().clear();
    let c = p.create(&dest(state.clone()), spec()).await.unwrap();
    assert_eq!(
        (c.id.as_str(), c.endpoint.as_str(), c.tls_pin),
        ("0123abcd", "https://wisp-sandbox-router.acme.workers.dev/sb/0123abcd", None)
    );
    for r in f.seen.lock().unwrap().iter() {
        assert!(!String::from_utf8_lossy(&r.body).contains(TOKEN), "the token is only a header: {}", r.url);
        assert!(r.url.starts_with(ROUTER), "a sandbox only talks to the router: {}", r.url);
    }
    let l = p.list(&dest(state.clone())).await.unwrap();
    assert_eq!(
        l.iter().map(|r| (r.id.as_str(), r.host.as_str(), r.state)).collect::<Vec<_>>(),
        [("0123abcd", "h0123456789ab", RemoteState::Running)]
    );
    assert!(p.remove(&dest(state.clone()), "../x").await.unwrap_err().message.contains("isn't a wisp sandbox"));
    p.remove(&dest(state.clone()), "0123abcd").await.unwrap();
    assert_eq!(p.probe(&dest(state), "0123abcd").await.unwrap(), RemoteState::Gone);
}

#[tokio::test]
async fn a_container_that_stops_as_it_starts_is_ended_and_said() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    let state = set_up(&p).await;
    *f.mode.lock().unwrap() = "stops";
    let e = p.create(&dest(state), spec()).await.unwrap_err();
    assert!(e.message.contains("stopped as it started"), "{}", e.message);
    assert!(f.boxes.lock().unwrap().is_empty(), "nothing is left");
}

#[tokio::test]
async fn a_changed_token_or_no_setup_says_set_it_up_again() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    assert!(p.status(&dest(Value::Null)).await.unwrap().message.contains("Set up cf-dev first"));
    let state = set_up(&p).await;
    let mut other = dest(state.clone());
    other.secrets.insert("api_token".into(), "another_token".into());
    assert!(p.list(&other).await.unwrap_err().message.contains("set the destination up again"));
    let mut forged = dest(json!({ "account": acct(), "router": "https://evil.example", "app": "app_1" }));
    forged.secrets.insert("api_token".into(), TOKEN.into());
    assert!(p.status(&forged).await.unwrap().message.contains("didn't make"));
}

#[tokio::test]
async fn teardown_ends_this_computers_sandboxes_then_the_app_and_router_when_none_are_left() {
    let f = Arc::new(Fake::default());
    let p = provider(&f);
    let state = set_up(&p).await;
    p.create(&dest(state.clone()), spec()).await.unwrap();
    f.boxes.lock().unwrap().insert("feedbeef".into(), ("hother".into(), true));
    p.teardown(&dest(state.clone())).await.unwrap();
    assert_eq!(f.boxes.lock().unwrap().keys().collect::<Vec<_>>(), ["feedbeef"]);
    assert!(f.app.lock().unwrap().is_some(), "another computer's sandbox keeps the application");
    f.boxes.lock().unwrap().clear();
    p.teardown(&dest(state)).await.unwrap();
    assert!(f.app.lock().unwrap().is_none() && f.script.lock().unwrap().is_none());
}
