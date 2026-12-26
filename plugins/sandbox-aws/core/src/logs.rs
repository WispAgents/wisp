//! `CloudWatch` Logs (JSON 1.1): where a task's output goes, and where the host reads its certificate's pin. Only the
//! account (with `logs:GetLogEvents`) reads it, and the box prints it once at start, before anything else runs there,
//! so the first pin line in its stream is its wisp's (§3.3.3).

use serde_json::{Value, json};
use wisp_sandbox_api::provider::pin_from_line;

use crate::{CONTAINER, Call, LOG_GROUP, STREAM_PREFIX};

fn call(region: &str, op: &str, body: &Value) -> Call {
    Call::json("logs", region, &format!("Logs_20140328.{op}"), body)
}

pub fn create_group(region: &str) -> Call {
    call(region, "CreateLogGroup", &json!({ "logGroupName": LOG_GROUP, "tags": { "wisp-managed": "true" } }))
}

/// A week of logs: enough to see why a sandbox failed, no more.
pub fn retention(region: &str) -> Call {
    call(region, "PutRetentionPolicy", &json!({ "logGroupName": LOG_GROUP, "retentionInDays": 7 }))
}

pub fn delete_group(region: &str, group: &str) -> Call {
    call(region, "DeleteLogGroup", &json!({ "logGroupName": group }))
}

/// The newest stream's last lines: why an image didn't build.
pub fn last_stream(region: &str, group: &str) -> Call {
    call(region, "DescribeLogStreams", &json!({ "logGroupName": group, "orderBy": "LastEventTime", "descending": true, "limit": 1 }))
}

pub fn parse_stream(v: &Value) -> Option<String> {
    v.get("logStreams")?.get(0)?.get("logStreamName")?.as_str().map(str::to_owned)
}

pub fn last_events(region: &str, group: &str, stream: &str) -> Call {
    call(region, "GetLogEvents", &json!({ "logGroupName": group, "logStreamName": stream, "limit": 1000 }))
}

/// `sb/wisp/<task id>`: awslogs' stream for the task's container.
pub fn stream(task_id: &str) -> String {
    format!("{STREAM_PREFIX}/{CONTAINER}/{task_id}")
}

/// The stream's first lines.
pub fn first_events(region: &str, task_id: &str) -> Call {
    call(
        region,
        "GetLogEvents",
        &json!({ "logGroupName": LOG_GROUP, "logStreamName": stream(task_id), "startFromHead": true, "limit": 200 }),
    )
}

/// The first pin line's pin, if the box printed it yet.
pub fn parse_pin(v: &Value) -> Option<String> {
    v.get("events")?.as_array()?.iter().filter_map(|e| e.get("message")?.as_str()).flat_map(str::lines).find_map(pin_from_line)
}

/// The stream's last lines, said when a box never came up.
pub fn tail(v: &Value, n: usize) -> String {
    let lines: Vec<&str> =
        v.get("events").and_then(Value::as_array).into_iter().flatten().filter_map(|e| e.get("message")?.as_str()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_pin_line_is_read_and_a_later_or_bad_one_is_not() {
        let pin = format!("sha256:{}", "ab".repeat(32));
        let other = format!("sha256:{}", "cd".repeat(32));
        let v = json!({ "events": [
            { "message": "starting" },
            { "message": "WISP_SANDBOX_TLS_PIN=sha256:nothex" },
            { "message": format!("WISP_SANDBOX_TLS_PIN={pin}") },
            { "message": format!("WISP_SANDBOX_TLS_PIN={other}") },
        ]});
        assert_eq!(parse_pin(&v), Some(pin));
        assert_eq!(parse_pin(&json!({ "events": [] })), None);
        assert_eq!(stream("abc123"), "sb/wisp/abc123");
        assert_eq!(tail(&v, 1), format!("WISP_SANDBOX_TLS_PIN={other}"));
    }
}
