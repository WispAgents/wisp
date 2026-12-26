//! IAM (Query API, global): the execution role ECS pulls the image and writes the logs with. It's the task's
//! *execution* role only: no task role is ever made or named, so nothing in the box can act as the user's AWS account.

use crate::microvm::BUILD_ROLE;
use crate::{Call, EXEC_ROLE, xml};

const VERSION: &str = "2010-05-08";
/// What the execution role may do: pull from ECR and write to `CloudWatch` Logs, AWS's own managed policy.
pub const EXEC_POLICY: &str = "arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy";

fn call(action: &str, params: &[(String, String)]) -> Call {
    // IAM is global: one endpoint, signed for us-east-1
    Call::query("iam", "us-east-1", "https://iam.amazonaws.com/".into(), action, VERSION, params)
}

fn role() -> (String, String) {
    ("RoleName".into(), EXEC_ROLE.into())
}

pub fn get_role() -> Call {
    call("GetRole", &[role()])
}

/// Only ECS tasks may take it on.
pub fn create_role() -> Call {
    let trust = serde_json::json!({
        "Version": "2012-10-17",
        "Statement": [{ "Effect": "Allow", "Principal": { "Service": "ecs-tasks.amazonaws.com" }, "Action": "sts:AssumeRole" }],
    });
    call(
        "CreateRole",
        &[
            role(),
            ("AssumeRolePolicyDocument".into(), trust.to_string()),
            ("Description".into(), "wisp sandboxes: lets ECS pull the sandbox image and write its logs".into()),
            ("Tags.member.1.Key".into(), "wisp-managed".into()),
            ("Tags.member.1.Value".into(), "true".into()),
        ],
    )
}

pub fn attach_policy() -> Call {
    call("AttachRolePolicy", &[role(), ("PolicyArn".into(), EXEC_POLICY.into())])
}

pub fn detach_policy() -> Call {
    call("DetachRolePolicy", &[role(), ("PolicyArn".into(), EXEC_POLICY.into())])
}

pub fn delete_role() -> Call {
    call("DeleteRole", &[role()])
}

fn build_role() -> (String, String) {
    ("RoleName".into(), BUILD_ROLE.into())
}

pub fn get_build_role() -> Call {
    call("GetRole", &[build_role()])
}

/// The role Lambda builds a `MicroVM`'s image with: only this account's Lambda may take it on.
pub fn create_build_role(account: &str) -> Call {
    let trust = serde_json::json!({
        "Version": "2012-10-17",
        "Statement": [{
            "Effect": "Allow", "Principal": { "Service": "lambda.amazonaws.com" }, "Action": ["sts:AssumeRole", "sts:TagSession"],
            "Condition": { "StringEquals": { "aws:SourceAccount": account } },
        }],
    });
    call(
        "CreateRole",
        &[
            build_role(),
            ("AssumeRolePolicyDocument".into(), trust.to_string()),
            ("Description".into(), "wisp sandboxes: lets Lambda build the MicroVM image and write its build log".into()),
            ("Tags.member.1.Key".into(), "wisp-managed".into()),
            ("Tags.member.1.Value".into(), "true".into()),
        ],
    )
}

/// It reads wisp's own buckets and writes its builds' logs, nothing else.
pub fn put_build_policy(account: &str) -> Call {
    let policy = serde_json::json!({
        "Version": "2012-10-17",
        "Statement": [
            { "Effect": "Allow", "Action": "s3:GetObject", "Resource": format!("arn:aws:s3:::wisp-sandbox-{account}-*/*") },
            {
                "Effect": "Allow", "Action": ["logs:CreateLogGroup", "logs:CreateLogStream", "logs:PutLogEvents"],
                "Resource": format!("arn:aws:logs:*:{account}:log-group:/aws/lambda-microvms/wisp-sandbox-*"),
            },
        ],
    });
    call("PutRolePolicy", &[build_role(), build_policy(), ("PolicyDocument".into(), policy.to_string())])
}

fn build_policy() -> (String, String) {
    ("PolicyName".into(), "build".into())
}

pub fn delete_build_policy() -> Call {
    call("DeleteRolePolicy", &[build_role(), build_policy()])
}

pub fn delete_build_role() -> Call {
    call("DeleteRole", &[build_role()])
}

/// `GetRole`'s or `CreateRole`'s role ARN.
pub fn parse_role_arn(body: &str) -> Option<String> {
    xml::parse(body)?.find("Arn").map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_role_is_for_ecs_tasks_only_with_awss_execution_policy() {
        let c = create_role();
        assert_eq!((c.url.as_str(), c.region.as_str(), c.service), ("https://iam.amazonaws.com/", "us-east-1", "iam"));
        let body = String::from_utf8(c.body).unwrap();
        let trust: String =
            url::form_urlencoded::parse(body.as_bytes()).find(|(k, _)| k == "AssumeRolePolicyDocument").unwrap().1.into_owned();
        let v: serde_json::Value = serde_json::from_str(&trust).unwrap();
        assert_eq!(v["Statement"][0]["Principal"]["Service"], "ecs-tasks.amazonaws.com");
        assert!(String::from_utf8(attach_policy().body).unwrap().contains("AmazonECSTaskExecutionRolePolicy"));
        let r = "<GetRoleResponse><GetRoleResult><Role><Arn>arn:aws:iam::1:role/wisp-sandbox-exec-role</Arn></Role></GetRoleResult></GetRoleResponse>";
        assert_eq!(parse_role_arn(r).as_deref(), Some("arn:aws:iam::1:role/wisp-sandbox-exec-role"));
    }
}
