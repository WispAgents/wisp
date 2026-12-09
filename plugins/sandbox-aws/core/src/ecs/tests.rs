use serde_json::{Value, json};
use wisp_sandbox_api::provider::{CreateSpec, RemoteState};

use super::*;

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123abcd".into(),
        name: "fix the login\u{7}".into(),
        claim_hash: format!("sha256:{}", "a".repeat(64)),
        deadline_ms: Some(1_800_000_000_000),
        self_tls: true,
        ..CreateSpec::default()
    }
}

fn placement() -> Placement {
    Placement {
        cluster: "wisp-sandboxes".into(),
        task_definition: "arn:aws:ecs:us-east-1:1:task-definition/wisp-sandbox:3".into(),
        subnets: vec!["subnet-1".into()],
        security_group: "sg-1".into(),
    }
}

fn body(c: &Call) -> Value {
    serde_json::from_slice(&c.body).unwrap()
}

/// ADR-0192 §3.2: `RunTask`'s overrides live in `DescribeTasks` and `CloudTrail`: only the spec's non-secret env goes in.
#[test]
fn secrets_never_appear_in_provider_create_request() {
    let c = run_task("us-east-1", &spec(), &placement(), "peer-1");
    let b = body(&c);
    let env = b.pointer("/overrides/containerOverrides/0/environment").unwrap().as_array().unwrap();
    let names: Vec<&str> = env.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["WISP_HOST", "WISP_SANDBOX", "WISP_SANDBOX_CLAIM", "WISP_SANDBOX_DEADLINE", "WISP_SANDBOX_SELF_TLS"]);
    assert_eq!(b.pointer("/overrides/containerOverrides/0/name"), Some(&json!("wisp")));
    let text = b.to_string();
    for word in ["TOKEN", "OAUTH", "ANTHROPIC", "wsb_", "nonce", "bearer"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
    assert!(c.body.len() < 8192, "well under containerOverrides' cap");
    assert_eq!(b["networkConfiguration"]["awsvpcConfiguration"]["assignPublicIp"], "ENABLED");
    assert_eq!(b["startedBy"], "wisp");
    let tags: Vec<(String, String)> =
        b["tags"].as_array().unwrap().iter().map(|t| (t["key"].as_str().unwrap().into(), t["value"].as_str().unwrap().into())).collect();
    assert!(tags.contains(&("wisp-host".into(), "peer-1".into())) && tags.contains(&("wisp-sandbox".into(), "0123abcd".into())));
    assert!(tags.contains(&("wisp-name".into(), "fix the login".into())), "no control character in a tag: {tags:?}");
    let token = b["clientToken"].as_str().unwrap();
    assert!(token.len() <= 64 && token.starts_with("wisp-0123abcd-"), "{token}");
    assert!(b.pointer("/overrides/cpu").is_none(), "the definition's size unless the spec says");
}

/// ADR-0192 edge case: the box has no AWS identity: no task role in its definition, none overridden at run.
#[test]
fn sandbox_has_no_cloud_identity_inside() {
    let d = TaskDef {
        region: "eu-west-1".into(),
        image: crate::IMAGE.into(),
        exec_role_arn: "arn:aws:iam::1:role/wisp-sandbox-exec-role".into(),
        size: DEFAULT_SIZE,
        arch: "X86_64".into(),
        disk_gib: Some(50),
    };
    let def = body(&register_task_definition(&d));
    let run = body(&run_task("eu-west-1", &spec(), &placement(), "h"));
    for v in [&def, &run] {
        assert!(!v.to_string().contains("taskRoleArn"), "{v}");
    }
    assert_eq!(def["executionRoleArn"], "arn:aws:iam::1:role/wisp-sandbox-exec-role");
    assert_eq!((def["cpu"].as_str(), def["memory"].as_str()), (Some("2048"), Some("4096")));
    assert_eq!(def["ephemeralStorage"]["sizeInGiB"], 50);
    let c = &def["containerDefinitions"][0];
    assert_eq!(c["portMappings"][0]["containerPort"], 4477);
    assert_eq!(c["logConfiguration"]["options"]["awslogs-group"], "/wisp/sandboxes");
    assert!(c.get("user").is_none() && c.get("privileged").is_none() && c.get("linuxParameters").is_none());
    let small = TaskDef { disk_gib: Some(20), ..d };
    assert!(body(&register_task_definition(&small)).get("ephemeralStorage").is_none(), "20 GiB is Fargate's own");
}

#[test]
fn sizes_are_the_smallest_fargate_pair_that_fits() {
    assert_eq!(size(None, None), DEFAULT_SIZE);
    assert_eq!(size(Some(1000), None), Size { cpu: 1024, memory: 2048 });
    assert_eq!(size(Some(500), Some(3000)), Size { cpu: 512, memory: 3072 });
    assert_eq!(size(Some(250), Some(8000)), Size { cpu: 1024, memory: 8192 }, "more memory than the tier holds: a bigger tier");
    assert_eq!(size(Some(4000), Some(1)), Size { cpu: 4096, memory: 8192 });
    assert_eq!(size(Some(64_000), Some(999_999)), Size { cpu: 16384, memory: 122_880 }, "clamped to the largest");
    let c = run_task("us-east-1", &CreateSpec { cpu_millis: Some(1000), ..spec() }, &placement(), "h");
    assert_eq!(body(&c)["overrides"]["cpu"], "1024");
}

#[test]
fn tasks_read_their_state_interface_and_owner() {
    let v = json!({
        "tasks": [{
            "taskArn": "arn:aws:ecs:us-east-1:1:task/wisp-sandboxes/9f8e7d",
            "lastStatus": "PROVISIONING", "desiredStatus": "RUNNING",
            "attachments": [{ "type": "ElasticNetworkInterface", "details": [
                { "name": "subnetId", "value": "subnet-1" }, { "name": "networkInterfaceId", "value": "eni-42" } ] }],
            "tags": [{ "key": "wisp-managed", "value": "true" }, { "key": "wisp-sandbox", "value": "0123abcd" },
                     { "key": "wisp-host", "value": "peer-1" }, { "key": "wisp-name", "value": "fix" }],
        }, {
            "taskArn": "arn:aws:ecs:us-east-1:1:task/wisp-sandboxes/other", "lastStatus": "RUNNING", "desiredStatus": "RUNNING",
        }],
        "failures": [{ "arn": "arn:x", "reason": "MISSING" }, { "reason": "RESOURCE:ENI", "detail": "no address left" }],
    });
    let (tasks, failures) = parse_tasks(&v);
    assert_eq!(failures, ["MISSING", "RESOURCE:ENI: no address left"]);
    let t = &tasks[0];
    assert_eq!((t.id(), t.eni.as_deref(), t.state()), ("9f8e7d", Some("eni-42"), RemoteState::Starting));
    let r = t.remote().unwrap();
    assert_eq!((r.sandbox.as_str(), r.host.as_str(), r.name.as_str()), ("0123abcd", "peer-1", "fix"));
    assert!(tasks[1].remote().is_none(), "not wisp's");
    let stopping = Task { last_status: "RUNNING".into(), desired_status: "STOPPED".into(), ..t.clone() };
    assert_eq!(stopping.state(), RemoteState::Gone);
    assert_eq!(Task { last_status: "RUNNING".into(), ..t.clone() }.state(), RemoteState::Running);
    let (arns, next) = parse_list(&json!({ "taskArns": ["a", "b"], "nextToken": "n" }));
    assert_eq!((arns.len(), next.as_deref()), (2, Some("n")));
    assert!(already_gone("InvalidParameterException", "The referenced task was not found."));
    assert!(!already_gone("AccessDeniedException", "not found"));
}
