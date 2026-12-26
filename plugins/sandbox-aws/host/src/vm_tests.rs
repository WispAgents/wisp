//! The `MicroVM` provider against a fake Lambda, S3, IAM, Logs and STS that keeps what it's asked to make.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::services::{Net, NetRequest, NetResponse};
use wisp_kernel::{BoxFuture, Clock};
use wisp_proc::sim::SimProc;
use wisp_sandbox_api::provider::{CreateSpec, DestConfig, QuietSetup, RemoteState, SandboxProvider};

use super::*;

#[derive(Default)]
struct World {
    seen: Vec<String>,
    role: bool,
    /// looks at the image since it was asked for; None: no image
    image: Option<u32>,
    builds_fail: bool,
    vms: Vec<String>,
    other_code: bool,
    tokens: u32,
}

#[derive(Default)]
struct Lambda(Mutex<World>);

fn said(status: u16, code: &str, body: impl Into<Vec<u8>>) -> NetResponse {
    let headers = if code.is_empty() { Vec::new() } else { vec![("x-amzn-errortype".into(), format!("{code}:http://x/"))] };
    NetResponse { status, headers, body: body.into() }
}

fn ok(v: &Value) -> NetResponse {
    said(200, "", v.to_string())
}

fn xml(status: u16, code: &str) -> NetResponse {
    said(status, "", format!("<Error><Code>{code}</Code><Message>{code}</Message></Error>"))
}

impl Lambda {
    fn answer(&self, r: &NetRequest) -> NetResponse {
        let mut w = self.0.lock().unwrap();
        let form: BTreeMap<String, String> = url::form_urlencoded::parse(&r.body).into_owned().collect();
        let target = r.headers.iter().find(|(k, _)| k == "x-amz-target").map(|(_, v)| v.rsplit('.').next().unwrap().to_owned());
        let path = r.url.splitn(4, '/').nth(3).unwrap_or_default().split('?').next().unwrap().replace("2025-09-09/", "");
        let op = target.or_else(|| form.get("Action").cloned()).unwrap_or_else(|| {
            let kind = path.split('/').next().unwrap();
            let kind = if r.url.contains(".s3.") { if path.is_empty() { "bucket" } else { "object" } } else { kind };
            format!("{} {kind}{}", r.method, if path.ends_with("auth-token") { " token" } else { "" })
        });
        w.seen.push(op.clone());
        match op.as_str() {
            "GetCallerIdentity" => said(200, "", "<R><Account>111122223333</Account></R>"),
            "GetRole" if !w.role => xml(404, "NoSuchEntity"),
            "GetRole" | "CreateRole" => {
                w.role = true;
                said(200, "", "<R><Role><Arn>arn:aws:iam::111122223333:role/wisp-sandbox-build-role</Arn></Role></R>")
            }
            "DeleteRole" => {
                w.role = false;
                ok(&json!({}))
            }
            "PUT bucket" if w.image.is_some() => xml(409, "BucketAlreadyOwnedByYou"),
            "DELETE bucket" if w.other_code => xml(409, "BucketNotEmpty"),
            "PutRolePolicy" | "DeleteRolePolicy" | "PUT bucket" | "PUT object" | "DELETE object" | "DELETE bucket" | "DeleteLogGroup" => {
                said(200, "", "")
            }
            "GET microvm-images" => match w.image {
                None => said(404, "ResourceNotFoundException", r#"{"message":"no image"}"#),
                Some(n) => {
                    w.image = Some(n + 1);
                    let state = if n < 2 {
                        "CREATING"
                    } else if w.builds_fail {
                        "CREATE_FAILED"
                    } else {
                        "CREATED"
                    };
                    ok(&json!({ "state": state }))
                }
            },
            "POST microvm-images" | "PUT microvm-images" => {
                w.image = Some(0);
                ok(&json!({ "state": "CREATING" }))
            }
            "DELETE microvm-images" => {
                w.image = None;
                ok(&json!({}))
            }
            "DescribeLogStreams" => ok(&json!({ "logStreams": [{ "logStreamName": "1.0/x" }] })),
            "GetLogEvents" => ok(&json!({ "events": [{ "message": "wisp did not start" }] })),
            "POST microvms" => {
                let id = format!("mvm-{}", w.vms.len() + 1);
                w.vms.push(id.clone());
                ok(&json!({ "microvmId": id, "endpoint": format!("{id}.example.on.aws"), "state": "PENDING" }))
            }
            "POST microvms token" => {
                w.tokens += 1;
                ok(&json!({ "authToken": { "X-aws-proxy-auth": format!("tok-{}", w.tokens) } }))
            }
            "GET microvms" if path == "microvms" => {
                let items: Vec<Value> = w.vms.iter().map(|id| json!({ "microvmId": id, "state": "RUNNING" })).collect();
                ok(&json!({ "items": items }))
            }
            "GET microvms" | "DELETE microvms" => {
                let id = path.rsplit('/').next().unwrap().to_owned();
                if !w.vms.contains(&id) {
                    return said(404, "ResourceNotFoundException", r#"{"message":"gone"}"#);
                }
                if op.starts_with("DELETE") {
                    w.vms.retain(|v| *v != id);
                }
                ok(&json!({ "state": "RUNNING" }))
            }
            other => panic!("the fake AWS doesn't know {other}"),
        }
    }
}

struct Fake(Arc<Lambda>);
impl Net for Fake {
    fn fetch(&self, req: NetRequest) -> BoxFuture<'static, wisp_kernel::Result<NetResponse>> {
        let a = self.0.answer(&req);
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

fn provider(aws: &Arc<Lambda>) -> (MicroVms, Arc<Time>) {
    let clock = Arc::new(Time(AtomicI64::new(1_796_644_800_000)));
    let p = MicroVms::default();
    let _ = p.env.set(Env {
        net: Arc::new(Fake(aws.clone())),
        clock: clock.clone(),
        proc: Arc::new(SimProc::new()),
        home: None,
        tick_ms: 2_000,
    });
    (p, clock)
}

fn dest(state: Value) -> DestConfig {
    DestConfig {
        name: "work".into(),
        provider: "aws-microvm".into(),
        config: BTreeMap::from([("region".into(), json!("eu-west-1"))]),
        secrets: BTreeMap::from([("access_key_id".into(), "AKIATEST".into()), ("secret_access_key".into(), "s".into())]),
        bootstrap_state: state,
        host: "peer-1".into(),
    }
}

#[tokio::test]
async fn setup_builds_the_image_once_and_the_next_one_updates_it() {
    let aws = Arc::new(Lambda::default());
    let (p, _) = provider(&aws);
    assert!(p.status(&dest(Value::Null)).await.unwrap().message.contains("Set up work first"));
    let state = p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap().state;
    assert!(state["imageArn"].as_str().unwrap().starts_with("arn:aws:lambda:eu-west-1:111122223333:microvm-image:wisp-sandbox-"));
    assert!(p.status(&dest(state.clone())).await.unwrap().ready);
    aws.0.lock().unwrap().seen.clear();
    p.bootstrap(&dest(state), &QuietSetup).await.unwrap();
    let again = aws.0.lock().unwrap().seen.clone();
    assert!(again.contains(&"PUT microvm-images".into()) && !again.contains(&"POST microvm-images".into()), "{again:?}");
    assert!(!again.contains(&"CreateRole".into()), "{again:?}");
}

#[tokio::test]
async fn a_failed_build_says_why() {
    let aws = Arc::new(Lambda::default());
    aws.0.lock().unwrap().builds_fail = true;
    let e = provider(&aws).0.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap_err();
    assert!(e.message.contains("wisp did not start"), "{}", e.message);
}

#[tokio::test]
async fn a_sandbox_is_reached_with_a_token_renewed_before_it_ends() {
    let aws = Arc::new(Lambda::default());
    let (p, clock) = provider(&aws);
    let d = dest(p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap().state);
    let made = p.create(&d, CreateSpec { claim_hash: "sha256:cc".into(), ..CreateSpec::default() }).await.unwrap();
    assert_eq!((made.id.as_str(), made.endpoint.as_str(), made.tls_pin), ("mvm-1", "https://mvm-1.example.on.aws", None));
    let first = p.access(&d, "mvm-1").await.unwrap();
    assert_eq!(first.headers, [("X-aws-proxy-auth".to_owned(), "tok-1".to_owned())]);
    assert!(!format!("{first:?}").contains("tok-1"), "a token is never logged");
    assert_eq!(p.access(&d, "mvm-1").await.unwrap(), first, "one token, not one per request");
    clock.0.fetch_add(56 * 60_000, Ordering::SeqCst);
    assert_eq!(p.access(&d, "mvm-1").await.unwrap().headers[0].1, "tok-2");

    let listed = p.list(&d).await.unwrap();
    assert_eq!((listed.len(), listed[0].id.as_str(), listed[0].host.as_str()), (1, "mvm-1", "peer-1"));
    assert_eq!(p.probe(&d, "mvm-1").await.unwrap(), RemoteState::Running);
    p.remove(&d, "mvm-1").await.unwrap();
    assert_eq!(p.probe(&d, "mvm-1").await.unwrap(), RemoteState::Gone);
    p.remove(&d, "mvm-1").await.unwrap();
}

#[tokio::test]
async fn teardown_keeps_what_another_destination_still_uses() {
    let aws = Arc::new(Lambda::default());
    let (p, _) = provider(&aws);
    for other_code in [true, false] {
        let d = dest(p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap().state);
        p.create(&d, CreateSpec::default()).await.unwrap();
        aws.0.lock().unwrap().other_code = other_code;
        p.teardown(&d).await.unwrap();
        let w = aws.0.lock().unwrap();
        assert!(w.vms.is_empty() && w.image.is_none());
        assert_eq!(w.role, other_code, "the role goes with the last bucket");
    }
}
