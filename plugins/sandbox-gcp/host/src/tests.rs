//! The provider against a fake Google Cloud (a `Net` answering as OAuth, Service Usage, IAM and Cloud Run v2 do, and
//! recording every request): setup, a sandbox's whole start, a failed deploy, a missing permission, gcloud's sign-in.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::services::{Net, NetRequest, NetResponse};
use wisp_kernel::{BoxFuture, Clock, Code};
use wisp_sandbox_api::provider::{CreateSpec, DestConfig, QuietSetup, RemoteState, SandboxProvider};

use super::*;

const NAME: &str = "projects/my-proj/locations/europe-west1/services/wisp-sb-0123abcd";
const URI: &str = "https://wisp-sb-0123abcd-ew.a.run.app";

#[derive(Default)]
struct Google {
    seen: Mutex<Vec<NetRequest>>,
    run_on: Mutex<bool>,
    account: Mutex<bool>,
    service: Mutex<Option<Value>>,
    reads: AtomicUsize,
    /// "ok", "fail" (the deploy fails), "noactas" (the caller may not use the account)
    mode: Mutex<&'static str>,
}

fn ok(v: &Value) -> NetResponse {
    NetResponse { status: 200, headers: Vec::new(), body: v.to_string().into_bytes() }
}

fn err(http: u16, status: &str) -> NetResponse {
    NetResponse {
        status: http,
        headers: Vec::new(),
        body: json!({ "error": { "code": http, "status": status, "message": status } }).to_string().into_bytes(),
    }
}

impl Google {
    fn answer(&self, r: &NetRequest) -> NetResponse {
        let mode = *self.mode.lock().unwrap();
        let (method, url) = (r.method.as_str(), r.url.as_str());
        if url == "https://oauth2.googleapis.com/token" {
            return ok(&json!({ "access_token": "ya29.fake", "expires_in": 3600 }));
        }
        assert!(r.headers.iter().any(|(k, v)| k == "authorization" && v == "Bearer ya29.fake"), "{url} has no bearer");
        let sa = "https://iam.googleapis.com/v1/projects/my-proj/serviceAccounts";
        let email = "wisp-sandbox-runtime@my-proj.iam.gserviceaccount.com";
        match (method, url) {
            ("GET", x) if x.ends_with("/services/run.googleapis.com") => {
                ok(&json!({ "state": if *self.run_on.lock().unwrap() { "ENABLED" } else { "DISABLED" } }))
            }
            ("GET", x) if x.ends_with("/services/iam.googleapis.com") => ok(&json!({ "state": "ENABLED" })),
            ("POST", x) if x.ends_with("run.googleapis.com:enable") => ok(&json!({ "name": "operations/op1", "done": false })),
            ("GET", "https://serviceusage.googleapis.com/v1/operations/op1") => {
                *self.run_on.lock().unwrap() = true;
                ok(&json!({ "name": "operations/op1", "done": true }))
            }
            ("GET", x) if x == format!("{sa}/{email}") => {
                if *self.account.lock().unwrap() {
                    ok(&json!({ "email": email }))
                } else {
                    err(404, "NOT_FOUND")
                }
            }
            ("POST", x) if x == sa => {
                *self.account.lock().unwrap() = true;
                ok(&json!({ "email": email }))
            }
            ("POST", x) if x.ends_with(":testIamPermissions") => {
                ok(&if mode == "noactas" { json!({}) } else { json!({ "permissions": ["iam.serviceAccounts.actAs"] }) })
            }
            ("POST", x) if x.starts_with("https://run.googleapis.com/v2/projects/my-proj/locations/europe-west1/services?serviceId=") => {
                let body: Value = serde_json::from_slice(&r.body).unwrap();
                *self.service.lock().unwrap() =
                    Some(json!({ "name": NAME, "labels": body["labels"], "annotations": body["annotations"], "reconciling": true }));
                ok(&json!({ "name": "projects/my-proj/locations/europe-west1/operations/x", "done": false }))
            }
            ("GET", x) if x.starts_with("https://run.googleapis.com/v2/projects/my-proj/locations/europe-west1/services?") => {
                ok(&json!({ "services": self.service.lock().unwrap().iter().cloned().collect::<Vec<_>>() }))
            }
            ("GET", x) if x == format!("https://run.googleapis.com/v2/{NAME}") => {
                let Some(mut s) = self.service.lock().unwrap().clone() else { return err(404, "NOT_FOUND") };
                if self.reads.fetch_add(1, Ordering::SeqCst) > 0 {
                    s["reconciling"] = json!(false);
                    if mode == "fail" {
                        s["terminalCondition"] = json!({ "state": "CONDITION_FAILED", "message": "Image 'docker.io/x' not found." });
                    } else {
                        s["terminalCondition"] = json!({ "state": "CONDITION_SUCCEEDED" });
                        s["uri"] = json!(URI);
                    }
                }
                *self.service.lock().unwrap() = Some(s.clone());
                ok(&s)
            }
            ("DELETE", x) if x == format!("https://run.googleapis.com/v2/{NAME}") => {
                if self.service.lock().unwrap().take().is_some() {
                    ok(&json!({ "done": false }))
                } else {
                    err(404, "NOT_FOUND")
                }
            }
            other => panic!("the fake Google doesn't know {other:?}"),
        }
    }

    fn urls(&self) -> Vec<String> {
        self.seen.lock().unwrap().iter().map(|r| format!("{} {}", r.method, r.url)).collect()
    }
}

struct Fake(Arc<Google>);
impl Net for Fake {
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

fn provider(g: &Arc<Google>, gcloud: Option<std::path::PathBuf>) -> CloudRun {
    let p = CloudRun::default();
    let env = Env { net: Arc::new(Fake(g.clone())), clock: Arc::new(Time(AtomicI64::new(1_796_644_800_000))), gcloud, tick_ms: 3_000 };
    let _ = p.env.set(env);
    p
}

fn key() -> String {
    use rsa::pkcs8::EncodePrivateKey as _;
    let k = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 1024).unwrap();
    let pem = k.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string();
    json!({ "type": "service_account", "project_id": "my-proj", "client_email": "ci@my-proj.iam.gserviceaccount.com", "private_key": pem })
        .to_string()
}

fn dest(key: &str, state: Value) -> DestConfig {
    DestConfig {
        name: "gcp-dev".into(),
        provider: "gcp".into(),
        config: BTreeMap::from([("region".into(), json!("europe-west1"))]),
        secrets: BTreeMap::from([("service_account_json".into(), key.to_owned())]),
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

#[tokio::test]
async fn setup_turns_cloud_run_on_makes_the_account_once_and_finds_it_again() {
    let g = Arc::new(Google::default());
    let p = provider(&g, None);
    let k = key();
    let state = p.bootstrap(&dest(&k, Value::Null), &QuietSetup).await.unwrap().state;
    assert_eq!(
        state,
        json!({ "project": "my-proj", "region": "europe-west1", "runtime": "wisp-sandbox-runtime@my-proj.iam.gserviceaccount.com" })
    );
    let first = g.urls();
    assert!(
        first.iter().any(|u| u.ends_with("run.googleapis.com:enable"))
            && first.iter().any(|u| u == "POST https://iam.googleapis.com/v1/projects/my-proj/serviceAccounts"),
        "{first:?}"
    );
    g.seen.lock().unwrap().clear();
    p.bootstrap(&dest(&k, Value::Null), &QuietSetup).await.unwrap();
    let again = g.urls();
    assert!(
        !again.iter().any(|u| u.contains(":enable") || u == "POST https://iam.googleapis.com/v1/projects/my-proj/serviceAccounts"),
        "{again:?}"
    );
    assert_eq!(again.iter().filter(|u| u.contains("oauth2")).count(), 0, "the token is kept until it expires");
    let s = p.status(&dest(&k, state)).await.unwrap();
    assert!(s.ready && s.message == "Project my-proj in europe-west1.", "{s:?}");
}

/// ADR-0192 §3.2, §6.6: a sandbox is one service made with nothing secret, reached at its run.app address (the web's
/// CAs vouch for it: no pin), listed as this computer's, and deleted with it.
#[tokio::test]
async fn a_sandbox_is_a_service_made_with_nothing_secret_and_reached_at_its_https_address() {
    let g = Arc::new(Google::default());
    let p = provider(&g, None);
    let k = key();
    let state = p.bootstrap(&dest(&k, Value::Null), &QuietSetup).await.unwrap().state;
    g.seen.lock().unwrap().clear();
    let made = p.create(&dest(&k, state.clone()), spec()).await.unwrap();
    assert_eq!((made.id.as_str(), made.endpoint.as_str(), made.tls_pin), (NAME, URI, None));
    for r in g.seen.lock().unwrap().iter() {
        let all = format!("{} {:?} {}", r.url, r.headers, String::from_utf8_lossy(&r.body));
        assert!(!all.contains("PRIVATE KEY"), "the key only signs, never travels: {}", r.url);
    }
    let listed = p.list(&dest(&k, state.clone())).await.unwrap();
    assert_eq!(
        (listed.len(), listed[0].host.as_str(), listed[0].sandbox.as_str(), listed[0].state),
        (1, "h0123456789ab", "0123abcd", RemoteState::Running)
    );
    let e = p.remove(&dest(&k, state.clone()), "projects/my-proj/locations/europe-west1/services/prod-api").await.unwrap_err();
    assert!(e.message.contains("isn't a wisp sandbox"), "only wisp's own services are ever deleted");
    p.remove(&dest(&k, state.clone()), NAME).await.unwrap();
    p.remove(&dest(&k, state.clone()), NAME).await.unwrap();
    assert_eq!(p.probe(&dest(&k, state), NAME).await.unwrap(), RemoteState::Gone);
}

#[tokio::test]
async fn a_service_that_fails_to_deploy_is_deleted_and_said_why() {
    let g = Arc::new(Google::default());
    *g.mode.lock().unwrap() = "fail";
    let p = provider(&g, None);
    let k = key();
    let state = p.bootstrap(&dest(&k, Value::Null), &QuietSetup).await.unwrap().state;
    let e = p.create(&dest(&k, state), spec()).await.unwrap_err();
    assert!(e.message.contains("Image 'docker.io/x' not found."), "{}", e.message);
    assert!(g.service.lock().unwrap().is_none(), "nothing is left running");
}

#[tokio::test]
async fn a_caller_who_cant_use_the_account_is_told_which_role_to_grant() {
    let g = Arc::new(Google::default());
    *g.mode.lock().unwrap() = "noactas";
    let p = provider(&g, None);
    let e = p.bootstrap(&dest(&key(), Value::Null), &QuietSetup).await.unwrap_err();
    assert_eq!(e.code, Code::Forbidden);
    assert!(
        e.message.contains("ci@my-proj.iam.gserviceaccount.com") && e.message.contains("roles/iam.serviceAccountUser"),
        "{}",
        e.message
    );
    let none = DestConfig { secrets: BTreeMap::new(), ..dest("", Value::Null) };
    assert!(p.status(&none).await.unwrap().message.contains("Paste a service account key"));
    let moved = DestConfig {
        config: BTreeMap::from([("region".into(), json!("us-east4"))]),
        ..dest(&key(), json!({ "project": "my-proj", "region": "europe-west1", "runtime": "x" }))
    };
    assert!(p.create(&moved, spec()).await.unwrap_err().message.contains("set it up again"));
}

#[tokio::test]
async fn gclouds_sign_in_is_found_and_bills_the_project() {
    let dir = std::env::temp_dir().join(format!("wisp-gcloud-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("configurations")).unwrap();
    std::fs::write(dir.join("active_config"), "work").unwrap();
    std::fs::write(dir.join("configurations/config_work"), "[core]\nproject = my-proj\n[run]\nregion = europe-west1\n").unwrap();
    std::fs::write(
        dir.join(creds::ADC_FILE),
        r#"{"type":"authorized_user","client_id":"cid","client_secret":"csec","refresh_token":"rt"}"#,
    )
    .unwrap();
    let g = Arc::new(Google::default());
    let p = provider(&g, Some(dir.clone()));
    let found = p.detect().await.unwrap().unwrap();
    assert_eq!(found.found.as_deref(), Some("gcloud sign-in, project my-proj (europe-west1)"));
    let d = DestConfig { config: found.config.clone(), secrets: BTreeMap::new(), ..dest("", Value::Null) };
    p.bootstrap(&d, &QuietSetup).await.unwrap();
    let seen = g.seen.lock().unwrap();
    let token = seen.iter().find(|r| r.url.contains("oauth2")).unwrap();
    assert!(String::from_utf8_lossy(&token.body).contains("grant_type=refresh_token"));
    let api = seen.iter().find(|r| r.url.contains("serviceusage")).unwrap();
    assert!(api.headers.iter().any(|(k, v)| k == "x-goog-user-project" && v == "my-proj"), "a person's calls bill the project");
    drop(seen);
    let _ = std::fs::remove_dir_all(&dir);
}
