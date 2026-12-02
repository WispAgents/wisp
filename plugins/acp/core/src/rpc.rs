//! JSON-RPC 2.0 as ACP frames it: one JSON object per line on stdio, in both directions.

use serde_json::{Value, json};

/// Method not found: what a client answers a request it doesn't serve (`fs/*`, `terminal/*`).
pub const METHOD_NOT_FOUND: i64 = -32601;
/// ACP's "authentication required" (`session/new` on a signed-out agent).
pub const AUTH_REQUIRED: i64 = -32000;
/// ACP's "resource not found" (`session/load` of a conversation the agent no longer has).
pub const NOT_FOUND: i64 = -32002;

/// One line the agent wrote.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// an answer to one of ours
    Response { id: u64, result: Result<Value, RpcError> },
    /// a request it wants answered (`session/request_permission`)
    Request { id: Value, method: String, params: Value },
    /// a notification (`session/update`)
    Notification { method: String, params: Value },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// A stdout line as a message; None for anything else (an agent's log line, a blank, an answer to no id of ours).
pub fn parse(line: &str) -> Option<Incoming> {
    let t = line.trim();
    if !t.starts_with('{') {
        return None;
    }
    let v: Value = serde_json::from_str(t).ok()?;
    let method = v.get("method").and_then(Value::as_str).map(str::to_owned);
    let id = v.get("id").filter(|i| !i.is_null()).cloned();
    match (method, id) {
        (Some(method), Some(id)) => Some(Incoming::Request { id, method, params: v.get("params").cloned().unwrap_or(Value::Null) }),
        (Some(method), None) => Some(Incoming::Notification { method, params: v.get("params").cloned().unwrap_or(Value::Null) }),
        (None, Some(id)) => {
            let id = id.as_u64()?;
            let result = match v.get("error").filter(|e| !e.is_null()) {
                Some(e) => Err(RpcError {
                    code: e.get("code").and_then(Value::as_i64).unwrap_or(0),
                    message: e.get("message").and_then(Value::as_str).unwrap_or_default().to_owned(),
                }),
                None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
            };
            Some(Incoming::Response { id, result })
        }
        (None, None) => None,
    }
}

fn line(v: &Value) -> Vec<u8> {
    let mut s = v.to_string();
    s.push('\n');
    s.into_bytes()
}

pub fn request(id: u64, method: &str, params: &Value) -> Vec<u8> {
    line(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
}

pub fn notification(method: &str, params: &Value) -> Vec<u8> {
    line(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
}

pub fn response(id: &Value, result: &Value) -> Vec<u8> {
    line(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

pub fn error(id: &Value, code: i64, message: &str) -> Vec<u8> {
    line(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_kind_and_skips_the_rest() {
        assert!(matches!(parse(r#"{"jsonrpc":"2.0","id":3,"result":{"a":1}}"#), Some(Incoming::Response { id: 3, result: Ok(_) })));
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"auth"}}"#),
            Some(Incoming::Response { id: 1, result: Err(RpcError { code: -32000, .. }) })
        ));
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","id":"p1","method":"session/request_permission","params":{}}"#),
            Some(Incoming::Request { .. })
        ));
        assert!(matches!(parse(r#"{"jsonrpc":"2.0","method":"session/update","params":{}}"#), Some(Incoming::Notification { .. })));
        assert_eq!(parse("[info] starting"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("{not json"), None);
        // an answer to an id that isn't one of ours (a string) is nothing we wait on
        assert_eq!(parse(r#"{"jsonrpc":"2.0","id":"x","result":{}}"#), None);
    }

    #[test]
    fn writes_one_line_each() {
        let r = String::from_utf8(request(1, "initialize", &json!({}))).unwrap_or_default();
        assert!(r.ends_with('\n') && r.matches('\n').count() == 1);
        assert!(r.contains(r#""method":"initialize""#));
    }
}
