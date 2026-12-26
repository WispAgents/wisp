//! The provider against a fake AWS (a `Net` that answers as ECS, EC2, IAM, Logs, STS and the SSO portal do, and
//! records every request): setup, a sandbox's whole start, its failure, keys from `~/.aws`, and what AWS refuses.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_kernel::services::{Net, NetRequest, NetResponse};
use wisp_kernel::{BoxFuture, Clock, Code};
use wisp_proc::Exit;
use wisp_proc::sim::{SimIo, SimProc};
use wisp_sandbox_api::provider::{CreateSpec, DestConfig, QuietSetup, RemoteState, SandboxProvider};

use super::*;

const SECRET: &str = "wJalrXUtnFEMI-very-secret-value";
const PIN: &str = "sha256:abababababababababababababababababababababababababababababababab";
const ARN: &str = "arn:aws:ecs:eu-west-1:111122223333:task/wisp-sandboxes/9f8e7d";

#[derive(Default)]
struct Aws {
    seen: Mutex<Vec<NetRequest>>,
    role: Mutex<bool>,
    group: Mutex<bool>,
    describes: AtomicUsize,
    /// what the task does: "run" (comes up), "stop" (stops at start), "deny" (`RunTask` refused)
    task: Mutex<&'static str>,
    stopped: AtomicUsize,
    /// how many times a stopped task's interface still holds the security group
    held: AtomicUsize,
}

fn ok(body: impl Into<Vec<u8>>) -> NetResponse {
    NetResponse { status: 200, headers: Vec::new(), body: body.into() }
}

fn err(status: u16, ty: &str, msg: &str) -> NetResponse {
    NetResponse { status, headers: Vec::new(), body: json!({ "__type": ty, "message": msg }).to_string().into_bytes() }
}

fn xml_err(code: &str) -> NetResponse {
    NetResponse {
        status: 400,
        headers: Vec::new(),
        body: format!("<Response><Errors><Error><Code>{code}</Code><Message>{code}</Message></Error></Errors></Response>").into_bytes(),
    }
}

impl Aws {
    fn answer(&self, r: &NetRequest) -> NetResponse {
        let host = r.url.split('/').nth(2).unwrap_or_default();
        let op = op_of(r);
        match (host, op.as_str()) {
            ("checkip.amazonaws.com", _) => ok("203.0.113.9\n"),
            ("portal.sso.us-east-1.amazonaws.com", _) => {
                assert_eq!(r.headers.iter().find(|(k, _)| k == "x-amz-sso_bearer_token").map(|(_, v)| v.as_str()), Some("sso-token"));
                ok(json!({ "roleCredentials": { "accessKeyId": "ASIASSO", "secretAccessKey": "sso-secret", "sessionToken": "sso-session", "expiration": 1_900_000_000_000_i64 } }).to_string())
            }
            (_, "GetCallerIdentity") => ok("<GetCallerIdentityResponse><GetCallerIdentityResult><Account>111122223333</Account></GetCallerIdentityResult></GetCallerIdentityResponse>"),
            (_, "CreateCluster" | "PutRetentionPolicy" | "AttachRolePolicy" | "RevokeSecurityGroupIngress" | "ListTaskDefinitions" | "DeleteCluster" | "DeleteLogGroup" | "DetachRolePolicy" | "DeleteRole") => ok("{}"),
            (_, "DeleteSecurityGroup") => {
                if self.held.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
                    return xml_err("DependencyViolation");
                }
                *self.group.lock().unwrap() = false;
                ok("<R/>")
            }
            (_, "GetRole") if !*self.role.lock().unwrap() => NetResponse { status: 404, headers: Vec::new(), body: b"<ErrorResponse><Error><Code>NoSuchEntity</Code><Message>no role</Message></Error></ErrorResponse>".to_vec() },
            (_, "GetRole" | "CreateRole") => {
                *self.role.lock().unwrap() = true;
                ok("<R><Role><Arn>arn:aws:iam::111122223333:role/wisp-sandbox-exec-role</Arn></Role></R>")
            }
            (_, "CreateLogGroup") => err(400, "ResourceAlreadyExistsException", "exists"),
            (_, "DescribeVpcs") => ok("<R><vpcSet><item><vpcId>vpc-1</vpcId></item></vpcSet></R>"),
            (_, "DescribeSubnets") => ok("<R><subnetSet><item><subnetId>subnet-pub</subnetId><vpcId>vpc-1</vpcId></item><item><subnetId>subnet-priv</subnetId><vpcId>vpc-1</vpcId></item></subnetSet></R>"),
            (_, "DescribeRouteTables") => ok("<R><routeTableSet>\
                <item><routeSet><item><destinationCidrBlock>0.0.0.0/0</destinationCidrBlock><gatewayId>igw-1</gatewayId><state>active</state></item></routeSet><associationSet><item><main>true</main></item></associationSet></item>\
                <item><routeSet/><associationSet><item><subnetId>subnet-priv</subnetId></item></associationSet></item></routeTableSet></R>"),
            (_, "DescribeSecurityGroups") if *self.group.lock().unwrap() => ok("<R><securityGroupInfo><item><groupId>sg-1</groupId></item></securityGroupInfo></R>"),
            (_, "DescribeSecurityGroups") => ok("<R><securityGroupInfo/></R>"),
            (_, "CreateSecurityGroup") => {
                *self.group.lock().unwrap() = true;
                ok("<R><groupId>sg-1</groupId></R>")
            }
            (_, "RegisterTaskDefinition") => ok(json!({ "taskDefinition": { "taskDefinitionArn": "arn:aws:ecs:eu-west-1:1:task-definition/wisp-sandbox:4" } }).to_string()),
            (_, "AuthorizeSecurityGroupIngress") => xml_err("InvalidPermission.Duplicate"),
            (_, "DescribeSecurityGroupRules") => ok("<R><securityGroupRuleSet><item><securityGroupRuleId>sgr-old</securityGroupRuleId><isEgress>false</isEgress><cidrIpv4>198.51.100.4/32</cidrIpv4><description>wisp-host=peer-1</description></item></securityGroupRuleSet></R>"),
            (_, "RunTask") if *self.task.lock().unwrap() == "deny" => err(400, "AccessDeniedException", "User is not authorized to perform: iam:PassRole"),
            (_, "RunTask") => ok(json!({ "tasks": [{ "taskArn": ARN, "lastStatus": "PROVISIONING", "desiredStatus": "RUNNING" }], "failures": [] }).to_string()),
            (_, "DescribeTasks") => {
                let n = self.describes.fetch_add(1, Ordering::SeqCst);
                let stop = *self.task.lock().unwrap() == "stop";
                let (last, desired, reason) = match (n, stop) {
                    (0, _) => ("PENDING", "RUNNING", ""),
                    (_, true) => ("STOPPED", "STOPPED", "CannotPullContainerError: pull access denied"),
                    _ => ("RUNNING", "RUNNING", ""),
                };
                if self.stopped.load(Ordering::SeqCst) > 0 && body(r)["tasks"][0] == ARN {
                    return ok(json!({ "tasks": [], "failures": [{ "arn": ARN, "reason": "MISSING" }] }).to_string());
                }
                ok(json!({ "tasks": [{
                    "taskArn": ARN, "lastStatus": last, "desiredStatus": desired, "stoppedReason": reason,
                    "attachments": [{ "type": "ElasticNetworkInterface", "details": [{ "name": "networkInterfaceId", "value": "eni-42" }] }],
                    "tags": [{ "key": "wisp-managed", "value": "true" }, { "key": "wisp-host", "value": "peer-1" }, { "key": "wisp-sandbox", "value": "0123abcd" }],
                }], "failures": [] }).to_string())
            }
            (_, "DescribeNetworkInterfaces") => ok("<R><networkInterfaceSet><item><association><publicIp>54.1.2.3</publicIp></association></item></networkInterfaceSet></R>"),
            (_, "GetLogEvents") if self.describes.load(Ordering::SeqCst) < 3 && *self.task.lock().unwrap() == "run" => {
                err(400, "ResourceNotFoundException", "The specified log stream does not exist.")
            }
            (_, "GetLogEvents") => ok(json!({ "events": [{ "message": "wisp: starting" }, { "message": format!("WISP_SANDBOX_TLS_PIN={PIN}") }, { "message": "fatal: no space" }] }).to_string()),
            (_, "ListTasks") => ok(json!({ "taskArns": [ARN] }).to_string()),
            (_, "StopTask") => {
                self.stopped.fetch_add(1, Ordering::SeqCst);
                ok("{}")
            }
            other => panic!("the fake AWS doesn't know {other:?}"),
        }
    }

    fn ops(&self) -> Vec<String> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| {
                let op = op_of(r);
                if op.is_empty() { r.url.clone() } else { op }
            })
            .collect()
    }

    fn body_of(&self, op: &str) -> Value {
        let seen = self.seen.lock().unwrap();
        let r = seen.iter().find(|r| r.headers.iter().any(|(k, v)| k == "x-amz-target" && v.ends_with(op))).unwrap();
        body(r)
    }
}

/// The JSON target's operation, else the Query API's `Action`; empty for a plain GET.
fn op_of(r: &NetRequest) -> String {
    r.headers.iter().find(|(k, _)| k == "x-amz-target").map_or_else(
        || url::form_urlencoded::parse(&r.body).find(|(k, _)| k == "Action").map(|(_, v)| v.into_owned()).unwrap_or_default(),
        |(_, v)| v.rsplit('.').next().unwrap_or_default().to_owned(),
    )
}

fn body(r: &NetRequest) -> Value {
    serde_json::from_slice(&r.body).unwrap_or(Value::Null)
}

struct Fake(Arc<Aws>);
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

fn provider(aws: &Arc<Aws>, home: Option<std::path::PathBuf>) -> Fargate {
    provider_with(aws, home, SimProc::new())
}

fn provider_with(aws: &Arc<Aws>, home: Option<std::path::PathBuf>, proc: SimProc) -> Fargate {
    let p = Fargate::default();
    let env = Env {
        net: Arc::new(Fake(aws.clone())),
        clock: Arc::new(Time(AtomicI64::new(1_796_644_800_000))),
        proc: Arc::new(proc),
        home,
        tick_ms: 2_000,
    };
    let _ = p.env.set(env);
    p
}

fn dest(state: Value) -> DestConfig {
    DestConfig {
        name: "aws-work".into(),
        provider: "aws".into(),
        config: BTreeMap::from([("region".into(), json!("eu-west-1"))]),
        secrets: BTreeMap::from([("access_key_id".into(), "AKIATEST".into()), ("secret_access_key".into(), SECRET.into())]),
        bootstrap_state: state,
        host: "peer-1".into(),
    }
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

async fn set_up(p: &Fargate) -> Value {
    p.bootstrap(&dest(Value::Null), &QuietSetup).await.unwrap().state
}

#[tokio::test]
async fn setup_makes_what_is_missing_once_and_finds_it_the_second_time() {
    let aws = Arc::new(Aws::default());
    let p = provider(&aws, None);
    let state = set_up(&p).await;
    assert_eq!(state["subnets"], json!(["subnet-pub"]), "the subnet with no gateway route is left out: {state}");
    assert_eq!((state["securityGroup"].as_str(), state["region"].as_str()), (Some("sg-1"), Some("eu-west-1")));
    assert!(state["taskDefinition"].as_str().unwrap().ends_with("wisp-sandbox:4"));
    let first = aws.ops();
    assert!(first.contains(&"CreateRole".into()) && first.contains(&"CreateSecurityGroup".into()), "{first:?}");
    assert!(!aws.body_of("RegisterTaskDefinition").to_string().contains("taskRoleArn"));
    aws.seen.lock().unwrap().clear();
    set_up(&p).await;
    let again = aws.ops();
    assert!(!again.contains(&"CreateRole".into()) && !again.contains(&"CreateSecurityGroup".into()), "{again:?}");
    let status = p.status(&dest(state)).await.unwrap();
    assert!(status.ready && status.message.contains("111122223333"), "{status:?}");
    assert!(status.note.unwrap().contains("bills by the second"));
}

/// ADR-0192 §3.2, §3.3.3, §6.4: the box starts with nothing secret, is reached at its public IP, and is trusted by the
/// pin its wisp logged, read through the account's signed API; the port opens to this computer only.
#[tokio::test]
async fn a_sandbox_runs_with_nothing_secret_and_is_reached_by_its_logged_pin() {
    let aws = Arc::new(Aws::default());
    let p = provider(&aws, None);
    let state = set_up(&p).await;
    aws.seen.lock().unwrap().clear();
    let made = p.create(&dest(state.clone()), spec()).await.unwrap();
    assert_eq!((made.id.as_str(), made.endpoint.as_str(), made.tls_pin.as_deref()), (ARN, "https://54.1.2.3:4477", Some(PIN)));
    let ops = aws.ops();
    let at = |op: &str| ops.iter().position(|o| o == op).unwrap_or_else(|| panic!("no {op} in {ops:?}"));
    assert!(at("AuthorizeSecurityGroupIngress") < at("RunTask"), "the port opens before the task: {ops:?}");
    assert!(ops.contains(&"RevokeSecurityGroupIngress".into()), "this computer's old address is closed");
    {
        let seen = aws.seen.lock().unwrap();
        let auth =
            seen.iter().find(|r| r.url.contains("ec2.")).unwrap().headers.iter().find(|(k, _)| k == "authorization").unwrap().1.clone();
        assert!(auth.contains("Credential=AKIATEST/") && auth.contains("/eu-west-1/ec2/aws4_request"), "{auth}");
        for r in seen.iter() {
            let all = format!("{} {:?} {}", r.url, r.headers, String::from_utf8_lossy(&r.body));
            assert!(!all.contains(SECRET), "the secret key is only ever a signature's key: {all}");
        }
        let ingress = seen.iter().find(|r| String::from_utf8_lossy(&r.body).contains("AuthorizeSecurityGroupIngress")).unwrap();
        assert!(String::from_utf8_lossy(&ingress.body).contains("CidrIp=203.0.113.9%2F32"), "only this computer's address");
    }
    let run = aws.body_of("RunTask");
    assert!(
        !run.to_string().contains("taskRoleArn")
            && run["overrides"]["containerOverrides"][0]["environment"].to_string().contains("WISP_SANDBOX_SELF_TLS")
    );

    // listed as this computer's; deleted; then it's gone, and deleting it again is no error
    let listed = p.list(&dest(state.clone())).await.unwrap();
    assert_eq!((listed.len(), listed[0].host.as_str(), listed[0].sandbox.as_str()), (1, "peer-1", "0123abcd"));
    p.remove(&dest(state.clone()), ARN).await.unwrap();
    assert_eq!(p.probe(&dest(state.clone()), ARN).await.unwrap(), RemoteState::Gone);
}

#[tokio::test]
async fn a_task_that_stops_at_start_is_stopped_and_said_why_with_its_last_lines() {
    let aws = Arc::new(Aws::default());
    *aws.task.lock().unwrap() = "stop";
    let p = provider(&aws, None);
    let state = set_up(&p).await;
    let e = p.create(&dest(state), spec()).await.unwrap_err();
    assert!(e.message.contains("CannotPullContainerError") && e.message.contains("fatal: no space"), "{}", e.message);
    assert_eq!(aws.stopped.load(Ordering::SeqCst), 1, "a failed start leaves nothing running");
}

#[tokio::test]
async fn what_aws_refuses_is_said_in_its_words_and_isnt_retried() {
    let aws = Arc::new(Aws::default());
    *aws.task.lock().unwrap() = "deny";
    let p = provider(&aws, None);
    let state = set_up(&p).await;
    let e = p.create(&dest(state), spec()).await.unwrap_err();
    assert_eq!(e.code, Code::Forbidden, "{e:?}");
    assert!(e.message.contains("RunTask") && e.message.contains("iam:PassRole"), "{}", e.message);
    let none = DestConfig { secrets: BTreeMap::new(), ..dest(Value::Null) };
    let e = p.create(&none, spec()).await.unwrap_err();
    assert!(e.message.contains("Paste an AWS access key"), "{}", e.message);
    let bad = DestConfig { config: BTreeMap::from([("region".into(), json!("cn-north-1"))]), ..dest(Value::Null) };
    assert!(p.create(&bad, spec()).await.unwrap_err().message.contains("commercial"));
    let moved = DestConfig {
        config: BTreeMap::from([("region".into(), json!("eu-west-1"))]),
        ..dest(json!({ "region": "us-east-1", "taskDefinition": "x", "subnets": ["s"], "securityGroup": "g" }))
    };
    assert!(p.create(&moved, spec()).await.unwrap_err().message.contains("set it up again"));
}

#[tokio::test]
async fn keys_come_from_a_profile_and_an_sso_sign_in() {
    let home = std::env::temp_dir().join(format!("wisp-aws-{}", std::process::id()));
    let aws_dir = home.join(".aws");
    std::fs::create_dir_all(aws_dir.join("sso/cache")).unwrap();
    std::fs::write(aws_dir.join("config"), "[profile work]\nsso_session = corp\nsso_account_id = 111122223333\nsso_role_name = Dev\nregion = eu-west-1\n[sso-session corp]\nsso_start_url = https://corp.awsapps.com/start\nsso_region = us-east-1\n").unwrap();
    std::fs::write(aws_dir.join("credentials"), "[ci]\naws_access_key_id = AKIACI\naws_secret_access_key = ci-secret\n").unwrap();
    std::fs::write(
        aws_dir.join("sso/cache/abc.json"),
        r#"{"startUrl":"https://corp.awsapps.com/start","accessToken":"sso-token","expiresAt":"2099-01-01T00:00:00Z"}"#,
    )
    .unwrap();
    let aws = Arc::new(Aws::default());
    let p = provider(&aws, Some(home.clone()));
    let found = p.detect().await.unwrap().unwrap();
    assert_eq!(found.found.as_deref(), Some("AWS profile ci (us-east-1)"), "the first profile with keys or SSO");
    let with = |profile: &str| DestConfig {
        secrets: BTreeMap::new(),
        config: BTreeMap::from([("region".into(), json!("eu-west-1")), ("profile".into(), json!(profile))]),
        ..dest(Value::Null)
    };
    for (profile, key) in [("work", "ASIASSO"), ("ci", "AKIACI")] {
        aws.seen.lock().unwrap().clear();
        assert!(p.status(&with(profile)).await.unwrap().message.contains("Set up aws-work first"));
        let seen = aws.seen.lock().unwrap();
        let sts = seen.iter().find(|r| r.url.contains("sts.")).unwrap();
        let auth = &sts.headers.iter().find(|(k, _)| k == "authorization").unwrap().1;
        assert!(auth.contains(&format!("Credential={key}/")), "{profile}: {auth}");
    }
    // the SSO role's keys are kept until they expire: one portal call
    p.status(&with("work")).await.unwrap();
    assert_eq!(aws.ops().iter().filter(|o| o.contains("portal.sso")).count(), 0);
    let _ = std::fs::remove_dir_all(&home);
}

/// `aws login` leaves no keys in `~/.aws`: the CLI gives them, and says when the sign-in is over.
#[tokio::test]
async fn keys_come_from_an_aws_login() {
    let home = std::env::temp_dir().join(format!("wisp-aws-login-{}", std::process::id()));
    let cache = home.join(".aws/login/cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(home.join(".aws/config"), "[default]\nlogin_session = arn:aws:sts::111122223333:assumed-role/Dev/me\n").unwrap();
    // named by the sha256 of its session, as the CLI does; another sign-in's isn't read
    let file = "76658e151655f29d9f2f9d49e88a1a94bf408e503589df95b742524a584b9dd3.json";
    std::fs::write(cache.join(file), r#"{"signInRegion":"eu-north-1"}"#).unwrap();
    std::fs::write(cache.join("other.json"), r#"{"signInRegion":"us-west-2"}"#).unwrap();

    let (runs, over) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(false)));
    let (r, o) = (runs.clone(), over.clone());
    let cli = SimProc::new().program("aws", move |io: SimIo| {
        r.lock().unwrap().push(io.args.join(" "));
        let over = *o.lock().unwrap();
        async move {
            if over {
                io.eprint(b"\naws: [ERROR]: Your session has expired. Please reauthenticate using 'aws login'.\n").await;
                return Exit { code: Some(255), signal: None };
            }
            let keys = json!({ "Version": 1, "AccessKeyId": "ASIALOGIN", "SecretAccessKey": "s", "SessionToken": "t", "Expiration": "2026-12-07T12:15:00+00:00" });
            io.print(keys.to_string().as_bytes()).await;
            Exit { code: Some(0), signal: None }
        }
    });
    let aws = Arc::new(Aws::default());
    let p = provider_with(&aws, Some(home.clone()), cli.clone());
    let found = p.detect().await.unwrap().unwrap();
    assert_eq!(found.found.as_deref(), Some("AWS profile default (eu-north-1)"));
    let dest = DestConfig { secrets: BTreeMap::new(), config: found.config, ..dest(Value::Null) };
    for _ in 0..2 {
        assert!(p.status(&dest).await.unwrap().message.contains("Set up aws-work first"));
    }
    let auth = aws.seen.lock().unwrap().iter().flat_map(|r| r.headers.clone()).find(|(k, _)| k == "authorization").unwrap().1;
    assert!(auth.contains("Credential=ASIALOGIN/"), "{auth}");
    assert_eq!(*runs.lock().unwrap(), ["configure export-credentials --profile default --format process"], "asked once, then kept");

    // an expired sign-in is still offered, and says what to run
    *over.lock().unwrap() = true;
    let p = provider_with(&aws, Some(home.clone()), cli);
    assert!(p.detect().await.unwrap().is_some());
    let said = p.status(&dest).await.unwrap();
    assert!(!said.ready && said.message.contains("run `aws login --profile default`"), "{}", said.message);
    // no CLI here any more
    let said = provider(&aws, Some(home.clone())).status(&dest).await.unwrap();
    assert!(said.message.contains("needs the AWS CLI"), "{}", said.message);
    let _ = std::fs::remove_dir_all(&home);
}

/// A task stopped a moment ago still holds the security group: it's waited for, and one that stays is said.
#[tokio::test]
async fn teardown_takes_the_security_group_or_says_it_could_not() {
    let aws = Arc::new(Aws { stopped: AtomicUsize::new(1), ..Aws::default() });
    let p = provider(&aws, None);
    let state = set_up(&p).await;
    aws.held.store(3, Ordering::SeqCst);
    p.teardown(&dest(state.clone())).await.unwrap();
    assert!(!*aws.group.lock().unwrap(), "it went once the task let go of it");

    aws.held.store(usize::MAX, Ordering::SeqCst);
    let e = p.teardown(&dest(state)).await.unwrap_err();
    assert!(e.message.contains("DeleteSecurityGroup") && e.message.contains("DependencyViolation"), "{}", e.message);
}
