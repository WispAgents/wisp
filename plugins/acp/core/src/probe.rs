//! Test (ADR-0158 §5): the ACP handshake alone, sans IO. `initialize`, then `session/new` in a folder of the
//! caller's (a temporary one), then done: no prompt is sent, so nothing is spent. What the agent answered says what it
//! can do; an "auth required" refusal says it needs a sign-in first.

use serde_json::{Value, json};
use wisp_acp_api::TestResult;

use crate::client::{AcpClient, Caps};
use crate::rpc::{self, AUTH_REQUIRED, Incoming, METHOD_NOT_FOUND};

#[derive(Debug, Default)]
pub struct Probe {
    cwd: String,
    result: TestResult,
    caps: Caps,
    sent_new: bool,
    done: bool,
    /// what it printed on stdout that isn't ACP (a usage line, a chat prompt), for the fix
    noise: String,
}

/// What one line asks of the caller.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub send: Vec<Vec<u8>>,
    /// the probe is over: stop the agent
    pub done: bool,
}

impl Probe {
    pub fn new(cwd: &str, at: i64) -> Self {
        Self { cwd: cwd.to_owned(), result: TestResult { at, ..TestResult::default() }, ..Self::default() }
    }

    /// What goes on stdin first (`initialize`, id 0).
    pub fn first() -> Vec<u8> {
        AcpClient::first()
    }

    pub fn on_line(&mut self, line: &str) -> Step {
        let mut step = Step::default();
        if self.done {
            step.done = true;
            return step;
        }
        match rpc::parse(line) {
            Some(Incoming::Response { id: 0, result: Ok(v) }) => {
                self.caps = Caps::of(&v);
                v["agentInfo"]["name"].as_str().unwrap_or_default().clone_into(&mut self.result.agent);
                v["agentInfo"]["version"].as_str().unwrap_or_default().clone_into(&mut self.result.version);
                self.result.resume = self.caps.load_session;
                self.result.mcp = self.caps.mcp_http;
                self.result.images = self.caps.image;
                self.result.methods = crate::auth::methods(&v);
                self.result.auth = self.result.methods.iter().map(|m| m.name.clone()).collect();
                self.sent_new = true;
                step.send.push(rpc::request(1, "session/new", &json!({ "cwd": self.cwd, "mcpServers": [] })));
            }
            Some(Incoming::Response { id: 0, result: Err(e) }) => {
                self.fail(format!("It answered initialize with an error: {}", e.message));
                step.done = true;
            }
            Some(Incoming::Response { id: 1, result }) if self.sent_new => {
                match result {
                    Ok(v) if v["sessionId"].is_string() => self.result.ok = true,
                    Ok(_) => self.fail("It opened no session (no sessionId).".into()),
                    Err(e) if e.code == AUTH_REQUIRED => {
                        self.result.ok = true;
                        self.result.signed_out = true;
                    }
                    Err(e) => self.fail(format!("It didn't open a session: {}", e.message)),
                }
                self.done = true;
                step.done = true;
            }
            Some(Incoming::Request { id, method, .. }) => {
                step.send.push(if method == "session/request_permission" {
                    rpc::response(&id, &json!({ "outcome": { "outcome": "cancelled" } }))
                } else {
                    rpc::error(&id, METHOD_NOT_FOUND, &format!("wisp doesn't serve {method}"))
                });
            }
            None if self.noise.len() < 2_000 && !line.trim().is_empty() => {
                self.noise.push_str(line.trim());
                self.noise.push('\n');
            }
            _ => {}
        }
        step
    }

    /// What it printed on stdout that wasn't ACP.
    pub fn noise(&self) -> &str {
        &self.noise
    }

    fn fail(&mut self, why: String) {
        self.result.ok = false;
        self.result.error = Some(why);
        self.done = true;
    }

    /// The probe's answer. `exit`: it ended before it was done (`Some(stderr)`), or ran out of time (`None` with
    /// `timed_out`).
    pub fn finish(mut self, ended: Option<(&str, Option<i32>)>, timed_out: bool) -> TestResult {
        if !self.done {
            let why = if timed_out {
                "It didn't answer the ACP handshake in time: is it an ACP agent, started in its ACP mode (often --acp or acp)?".to_owned()
            } else if let Some((stderr, code)) = ended {
                let tail: String = stderr.trim().chars().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect();
                if tail.is_empty() {
                    format!("It exited (code {}) before the ACP handshake.", code.map_or_else(|| "none".to_owned(), |c| c.to_string()))
                } else {
                    tail
                }
            } else {
                "It stopped before the ACP handshake.".to_owned()
            };
            self.fail(why);
        }
        self.result
    }
}

/// The first non-ACP line an agent wrote, for a test that failed: "Unknown argument --acp" says more than a timeout.
pub fn is_protocol(line: &str) -> bool {
    serde_json::from_str::<Value>(line.trim()).is_ok_and(|v| v.get("jsonrpc").is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_line(v: &Value) -> String {
        v.to_string()
    }

    #[test]
    fn a_good_agent_answers_and_opens_a_session() {
        let mut p = Probe::new("/tmp/x", 5);
        let s = p.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 0, "result": {
            "protocolVersion": 1, "agentInfo": { "name": "goose", "version": "1.61.1" },
            "agentCapabilities": { "loadSession": true, "mcpCapabilities": { "http": true }, "promptCapabilities": { "image": false } },
            "authMethods": [{ "id": "oauth", "name": "Sign in with Google" }] } })));
        let sent: Value = serde_json::from_slice(&s.send[0]).unwrap_or(Value::Null);
        assert_eq!(sent["method"], "session/new");
        assert_eq!(sent["params"]["cwd"], "/tmp/x");
        let s = p.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 1, "result": { "sessionId": "abc" } })));
        assert!(s.done);
        let r = p.finish(None, false);
        assert!(r.ok && r.resume && r.mcp && !r.images && !r.signed_out);
        assert_eq!((r.agent.as_str(), r.version.as_str(), r.at), ("goose", "1.61.1", 5));
        assert_eq!(r.auth, vec!["Sign in with Google"]);
    }

    #[test]
    fn signed_out_is_a_pass_that_asks_for_a_sign_in() {
        let mut p = Probe::new("/tmp/x", 0);
        let _ = p.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 0, "result": { "protocolVersion": 1 } })));
        let s = p.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": "auth" } })));
        assert!(s.done);
        let r = p.finish(None, false);
        assert!(r.ok && r.signed_out);
    }

    #[test]
    fn not_an_acp_agent() {
        let mut p = Probe::new("/tmp/x", 0);
        assert_eq!(p.on_line("Usage: tool [options]").send, Vec::<Vec<u8>>::new());
        let r = p.finish(Some(("error: unknown option '--acp'\n", Some(2))), false);
        assert!(!r.ok);
        assert_eq!(r.error.as_deref(), Some("error: unknown option '--acp'"));
        let r = Probe::new("/tmp/x", 0).finish(None, true);
        assert!(r.error.is_some_and(|e| e.contains("in time")));
        assert!(!is_protocol("hello") && is_protocol(r#"{"jsonrpc":"2.0","id":0}"#));
    }
}
