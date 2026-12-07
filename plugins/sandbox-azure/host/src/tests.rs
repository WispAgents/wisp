//! The provider against a fake Azure (a `Net` answering as Entra ID and Resource Manager do, and recording every
//! request): setup, a sandbox's whole start with its pin, a group that fails, teardown, the Azure CLI's profile.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::services::{Net, NetRequest, NetResponse};
use wisp_kernel::{BoxFuture, Clock, Code};
use wisp_sandbox_api::provider::{CreateSpec, DestConfig, QuietSetup, RemoteState, SandboxProvider};

use super::*;

const SUB: &str = "00000000-1111-2222-3333-444444444444";
const ARM: &str = "https://management.azure.com";
const SECRET: &str = "s3cr3t~value";

fn group_id() -> String {
    format!("/subscriptions/{SUB}/resourceGroups/wisp-sandboxes/providers/Microsoft.ContainerInstance/containerGroups/wisp-sb-0123abcd")
}

fn pin() -> String {
    format!("sha256:{}", "a".repeat(64))
}

#[derive(Default)]
struct Azure {
    seen: Mutex<Vec<NetRequest>>,
    registered: Mutex<bool>,
    rg: Mutex<Option<Value>>,
    /// something else lives in the resource group
    others: Mutex<bool>,
    group: Mutex<Option<Value>>,
    reads: AtomicUsize,
    logs: AtomicUsize,
    /// "ok", or "fail" (the image doesn't pull)
    mode: Mutex<&'static str>,
}

fn ok(v: &Value) -> NetResponse {
    NetResponse { status: 200, headers: Vec::new(), body: v.to_string().into_bytes() }
}

fn err(http: u16, code: &str) -> NetResponse {
    NetResponse { status: http, headers: Vec::new(), body: json!({ "error": { "code": code, "message": code } }).to_string().into_bytes() }
}

impl Azure {
    fn answer(&self, r: &NetRequest) -> NetResponse {
        let mode = *self.mode.lock().unwrap();
        let (method, url) = (r.method.as_str(), r.url.as_str());
        if url == "https://login.microsoftonline.com/contoso.onmicrosoft.com/oauth2/v2.0/token" {
            return ok(&json!({ "access_token": "eyJ.fake", "expires_in": 3599, "token_type": "Bearer" }));
        }
        assert!(r.headers.iter().any(|(k, v)| k == "authorization" && v == "Bearer eyJ.fake"), "{url} has no bearer");
        let rp = format!("{ARM}/subscriptions/{SUB}/providers/Microsoft.ContainerInstance");
        let rg = format!("{ARM}/subscriptions/{SUB}/resourcegroups/wisp-sandboxes?api-version=2021-04-01");
        let group = format!("{ARM}{}?api-version=2023-05-01", group_id());
        match (method, url) {
            ("GET", x) if x == format!("{ARM}/subscriptions/{SUB}?api-version=2022-12-01") => {
                ok(&json!({ "displayName": "Dev", "state": "Enabled" }))
            }
            ("GET", x) if x == format!("{rp}?api-version=2021-04-01") => {
                let on = *self.registered.lock().unwrap();
                ok(&json!({ "registrationState": if on { "Registered" } else { "NotRegistered" } }))
            }
            ("POST", x) if x == format!("{rp}/register?api-version=2021-04-01") => {
                *self.registered.lock().unwrap() = true;
                ok(&json!({ "registrationState": "Registering" }))
            }
            ("GET", x) if x == rg => self.rg.lock().unwrap().clone().map_or_else(|| err(404, "ResourceGroupNotFound"), |v| ok(&v)),
            ("PUT", x) if x == rg => {
                let b: Value = serde_json::from_slice(&r.body).unwrap();
                *self.rg.lock().unwrap() = Some(b.clone());
                ok(&b)
            }
            ("DELETE", x) if x == rg => {
                *self.rg.lock().unwrap() = None;
                NetResponse { status: 202, headers: Vec::new(), body: Vec::new() }
            }
            ("GET", x) if x.starts_with(&format!("{ARM}/subscriptions/{SUB}/resourceGroups/wisp-sandboxes/resources?")) => {
                let mut v: Vec<Value> = Vec::new();
                if *self.others.lock().unwrap() {
                    v.push(json!({ "type": "Microsoft.Storage/storageAccounts", "name": "data" }));
                }
                ok(&json!({ "value": v }))
            }
            ("PUT", x) if x == group => {
                let mut b: Value = serde_json::from_slice(&r.body).unwrap();
                b["id"] = json!(group_id());
                b["properties"]["provisioningState"] = json!("Creating");
                *self.group.lock().unwrap() = Some(b.clone());
                NetResponse { status: 201, headers: Vec::new(), body: b.to_string().into_bytes() }
            }
            ("GET", x) if x == group => {
                let Some(mut g) = self.group.lock().unwrap().clone() else { return err(404, "ResourceNotFound") };
                if self.reads.fetch_add(1, Ordering::SeqCst) > 0 {
                    if mode == "fail" {
                        g["properties"]["provisioningState"] = json!("Failed");
                        g["properties"]["containers"][0]["properties"]["instanceView"] =
                            json!({ "events": [{ "type": "Warning", "message": "Failed to pull image \"nope:1\"" }] });
                    } else {
                        g["properties"]["provisioningState"] = json!("Succeeded");
                        g["properties"]["ipAddress"]["ip"] = json!("20.1.2.3");
                        g["properties"]["instanceView"] = json!({ "state": "Running" });
                    }
                }
                *self.group.lock().unwrap() = Some(g.clone());
                ok(&g)
            }
            ("GET", x) if x == format!("{ARM}{}/containers/wisp/logs?api-version=2023-05-01", group_id()) => {
                // the first look comes before the box has printed anything
                if self.logs.fetch_add(1, Ordering::SeqCst) == 0 {
                    ok(&json!({ "content": "" }))
                } else {
                    ok(&json!({ "content": format!("WISP_SANDBOX_TLS_PIN={}\nlistening on 4477\n", pin()) }))
                }
            }
            ("DELETE", x) if x == group => {
                if self.group.lock().unwrap().take().is_some() {
                    ok(&json!({}))
                } else {
                    NetResponse { status: 204, headers: Vec::new(), body: Vec::new() }
                }
            }
            ("GET", x)
                if x == format!(
                    "{ARM}/subscriptions/{SUB}/resourceGroups/wisp-sandboxes/providers/Microsoft.ContainerInstance/containerGroups?api-version=2023-05-01"
                ) =>
            {
                ok(&json!({ "value": self.group.lock().unwrap().iter().cloned().collect::<Vec<_>>() }))
            }
            other => panic!("the fake Azure doesn't know {other:?}"),
        }
    }

    fn urls(&self) -> Vec<String> {
        self.seen.lock().unwrap().iter().map(|r| format!("{} {}", r.method, r.url)).collect()
    }
}

struct Fake(Arc<Azure>);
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

fn provider(a: &Arc<Azure>, azure: Option<std::path::PathBuf>) -> Aci {
    let p = Aci::default();
    let env = Env { net: Arc::new(Fake(a.clone())), clock: Arc::new(Time(AtomicI64::new(1_796_644_800_000))), azure, tick_ms: 3_000 };
    let _ = p.env.set(env);
    p
}

fn dest(state: Value) -> DestConfig {
    DestConfig {
        name: "azure-dev".into(),
        provider: "azure".into(),
        config: BTreeMap::from([
            ("subscription".into(), json!(SUB)),
            ("tenant".into(), json!("contoso.onmicrosoft.com")),
            ("client_id".into(), json!("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")),
            ("location".into(), json!("westeurope")),
        ]),
        secrets: BTreeMap::from([("client_secret".into(), SECRET.to_owned())]),
        bootstrap_state: state,
        host: "h0123456789ab".into(),
    }
}

fn made() -> Value {
    json!({ "subscription": SUB, "resourceGroup": "wisp-sandboxes", "location": "westeurope" })
}

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123abcd".into(),
        name: "fix".into(),
        claim_hash: format!("sha256:{}", "c".repeat(64)),
        self_tls: true,
        ..CreateSpec::default()
    }
}

#[tokio::test]
async fn setup_registers_container_instances_and_makes_the_group_once() {
    let a = Arc::new(Azure::default());
    let p = provider(&a, None);
    let state = p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap().state;
    assert_eq!(state, made());
    let first = a.urls();
    assert!(first.iter().any(|u| u.starts_with("POST") && u.contains("/register?")), "{first:?}");
    assert_eq!(a.rg.lock().unwrap().as_ref().unwrap()["tags"]["wisp-managed"], "true");
    let token = a.seen.lock().unwrap()[0].clone();
    assert!(String::from_utf8_lossy(&token.body).contains("grant_type=client_credentials"));

    a.seen.lock().unwrap().clear();
    p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap();
    let again = a.urls();
    assert!(!again.iter().any(|u| u.starts_with("PUT") || u.starts_with("POST")), "nothing is made twice: {again:?}");
    assert!(!again.iter().any(|u| u.contains("login.microsoftonline.com")), "the token is kept until it expires");
    let s = p.status(&dest(made())).await.unwrap();
    assert!(s.ready && s.message == "Resource group wisp-sandboxes in westeurope.", "{s:?}");
}

#[tokio::test]
async fn a_sandbox_starts_and_is_trusted_by_the_pin_in_its_log() {
    let a = Arc::new(Azure::default());
    let p = provider(&a, None);
    let made = p.create(&dest(made()), spec()).await.unwrap();
    assert_eq!(made.id, group_id());
    assert_eq!(made.endpoint, "https://20.1.2.3:4477");
    assert_eq!(made.tls_pin, Some(pin()));
    for r in a.seen.lock().unwrap().iter().filter(|r| !r.url.contains("login.microsoftonline.com")) {
        assert!(!String::from_utf8_lossy(&r.body).contains(SECRET), "the secret only signs in: {}", r.url);
    }
    let put = a.seen.lock().unwrap().iter().find(|r| r.method == "PUT").cloned().unwrap();
    let body: Value = serde_json::from_slice(&put.body).unwrap();
    assert!(body["properties"]["containers"][0]["properties"]["environmentVariables"].to_string().contains("WISP_SANDBOX_SELF_TLS"));

    let listed = p.list(&dest(self::made())).await.unwrap();
    assert_eq!(
        listed.iter().map(|r| (r.id.as_str(), r.sandbox.as_str(), r.host.as_str(), r.state)).collect::<Vec<_>>(),
        [(group_id().as_str(), "0123abcd", "h0123456789ab", RemoteState::Running)]
    );
    let foreign = format!("/subscriptions/{SUB}/resourceGroups/wisp-sandboxes/providers/Microsoft.Sql/servers/prod");
    let e = p.remove(&dest(self::made()), &foreign).await.unwrap_err();
    assert!(e.message.contains("isn't a wisp sandbox"), "only wisp's own groups are ever deleted");
    p.remove(&dest(self::made()), &group_id()).await.unwrap();
    assert_eq!(p.probe(&dest(self::made()), &group_id()).await.unwrap(), RemoteState::Gone);
    p.remove(&dest(self::made()), &group_id()).await.unwrap();
}

#[tokio::test]
async fn a_group_that_fails_is_deleted_and_said_why() {
    let a = Arc::new(Azure::default());
    *a.mode.lock().unwrap() = "fail";
    let p = provider(&a, None);
    let e = p.create(&dest(made()), spec()).await.unwrap_err();
    assert!(e.message.contains("Failed to pull image \"nope:1\""), "{}", e.message);
    assert!(a.group.lock().unwrap().is_none(), "nothing is left running");
}

#[tokio::test]
async fn a_destination_not_set_up_or_moved_says_so() {
    let a = Arc::new(Azure::default());
    let p = provider(&a, None);
    let s = p.status(&dest(Value::Null)).await.unwrap();
    assert!(!s.ready && s.message.contains("Set up azure-dev first"), "{s:?}");
    let mut moved = dest(made());
    moved.config.insert("resource_group".into(), json!("other-rg"));
    assert!(p.create(&moved, spec()).await.unwrap_err().message.contains("set it up again"));
    let mut bad = dest(made());
    bad.config.insert("subscription".into(), json!("../x"));
    assert!(!p.status(&bad).await.unwrap().ready);
    assert_eq!(p.create(&bad, spec()).await.unwrap_err().code, Code::Invalid);
    let mut no_secret = dest(made());
    no_secret.secrets.clear();
    assert!(p.status(&no_secret).await.unwrap().message.contains("client secret"));
}

#[tokio::test]
async fn teardown_deletes_this_computers_groups_and_an_empty_group_wisp_made() {
    let a = Arc::new(Azure::default());
    let p = provider(&a, None);
    p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap();
    p.create(&dest(made()), spec()).await.unwrap();
    *a.others.lock().unwrap() = true;
    p.teardown(&dest(made())).await.unwrap();
    assert!(a.group.lock().unwrap().is_none());
    assert!(a.rg.lock().unwrap().is_some(), "a group holding something else stays");
    *a.others.lock().unwrap() = false;
    p.teardown(&dest(made())).await.unwrap();
    assert!(a.rg.lock().unwrap().is_none(), "an empty group wisp made goes");
}

#[tokio::test]
async fn the_azure_clis_subscription_is_found() {
    let dir = std::env::temp_dir().join(format!("wisp-azure-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("azureProfile.json"),
        format!("\u{feff}{{\"subscriptions\":[{{\"id\":\"{SUB}\",\"name\":\"Dev\",\"tenantId\":\"t1\",\"isDefault\":true,\"environmentName\":\"AzureCloud\"}}]}}"),
    )
    .unwrap();
    let a = Arc::new(Azure::default());
    let found = provider(&a, Some(dir.clone())).detect().await.unwrap().unwrap();
    assert_eq!(found.found.as_deref(), Some("Azure CLI, subscription Dev"));
    assert_eq!(found.config.get("subscription"), Some(&json!(SUB)));
    assert_eq!(found.config.get("tenant"), Some(&json!("t1")));
    assert!(provider(&a, None).detect().await.unwrap().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
