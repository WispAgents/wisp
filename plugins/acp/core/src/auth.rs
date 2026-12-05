//! Signing an ACP agent in from wisp (ADR-0164), sans IO.
//!
//! - [`methods`]: the agent's `authMethods` (from `initialize`) as wisp acts on them: `agent` (the default: wisp asks
//!   it to `authenticate`, it opens its own sign-in page), `env_var` (keys the pane asks for; ACP's `vars`, or the
//!   older single `varName`), `terminal` (a login command wisp runs: ACP's `args`/`env` on the agent's own command, or
//!   Zed's `_meta["terminal-auth"]` `{command, args, env}`).
//! - [`SignIn`]: an `agent` method's conversation: `initialize`, `authenticate {methodId}`, then `session/new` in a
//!   temporary folder to prove it took (no prompt, nothing spent).
//! - [`said`]: a link and a one-time code in what a sign-in prints (stderr, a login command's output).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_acp_api::{AuthKind, AuthMethod, AuthVar};

use crate::client::AcpClient;
use crate::rpc::{self, AUTH_REQUIRED, Incoming, METHOD_NOT_FOUND};

/// The ways `init` (an `initialize` answer) says the agent signs in, in its order.
/// A key an agent takes in `authenticate` (`_meta["api-key"]`, as Gemini CLI asks) rather than in its env: sent again
/// before every session, since such an agent keeps it only for the life of its process (ADR-0166).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyAuth {
    pub method: String,
    /// empty: the method is only chosen (`authenticate {methodId}`), its values are in the env (ADR-0167)
    pub key: String,
}

impl KeyAuth {
    /// The first `authenticate`: the key as a string in `_meta`, or the method alone.
    pub fn params(&self) -> Value {
        authenticate_params(&self.method, Some(self.key.as_str()).filter(|k| !k.is_empty()))
    }

    /// The second try after a refusal: the key as `{apiKey}`; none without a key.
    pub fn retry(&self) -> Option<Value> {
        (!self.key.is_empty()).then(|| authenticate_params_object(&self.method, &self.key))
    }
}

/// `authenticate`'s params: the method, and the key in `_meta` when there is one. ACP has no shape for it: Gemini CLI
/// reads `"api-key": "<key>"`, Codex's adapter `"api-key": {"apiKey": "<key>"}`, and each refuses the other's (no key,
/// then none in its env). So the string goes first and, refused, the object once (`second`, ADR-0166).
pub fn authenticate_params(method: &str, key: Option<&str>) -> Value {
    match key {
        Some(k) => json!({ "methodId": method, "_meta": { "api-key": k } }),
        None => json!({ "methodId": method }),
    }
}

/// The second try: the key as `{"apiKey": …}`.
pub fn authenticate_params_object(method: &str, key: &str) -> Value {
    json!({ "methodId": method, "_meta": { "api-key": { "apiKey": key } } })
}

/// The name a method's `authenticate` key is kept under in an agent's secrets (`acp:<id>:` + this).
pub const AUTH_KEY_SECRET: &str = "api-key";

pub fn methods(init: &Value) -> Vec<AuthMethod> {
    init["authMethods"].as_array().map(|a| a.iter().filter_map(method).collect()).unwrap_or_default()
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default()
}

/// An env object (`{"K": "v"}`) or ACP's list (`[{name, value}]`).
fn env_of(v: &Value) -> BTreeMap<String, String> {
    if let Some(o) = v.as_object() {
        return o.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_owned()))).collect();
    }
    v.as_array()
        .map(|a| {
            a.iter().filter_map(|e| Some((e["name"].as_str()?.to_owned(), e["value"].as_str().unwrap_or_default().to_owned()))).collect()
        })
        .unwrap_or_default()
}

fn method(m: &Value) -> Option<AuthMethod> {
    let id = s(&m["id"]);
    // a gateway (`_meta.gateway`: Gemini CLI's and Codex's) needs its URL and headers, which wisp has no box for: a
    // Sign in that can only fail isn't offered (ADR-0166)
    if id.is_empty() || !m["_meta"]["gateway"].is_null() {
        return None;
    }
    let mut out = AuthMethod {
        name: m["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| id.clone(), str::to_owned),
        description: s(&m["description"]),
        id,
        ..AuthMethod::default()
    };
    let meta = &m["_meta"]["terminal-auth"];
    match m["type"].as_str().unwrap_or_default() {
        "env_var" => {
            out.kind = AuthKind::Key;
            out.link = s(&m["link"]);
            out.vars = m["vars"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| {
                            let name = v["name"].as_str().filter(|n| !n.is_empty())?.to_owned();
                            Some(AuthVar {
                                name,
                                label: s(&v["label"]),
                                secret: v["secret"].as_bool().unwrap_or(true),
                                optional: v["optional"].as_bool().unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            // the first draft of the RFD: one variable
            if out.vars.is_empty()
                && let Some(n) = m["varName"].as_str().filter(|n| !n.is_empty())
            {
                out.vars.push(AuthVar { name: n.to_owned(), secret: true, ..AuthVar::default() });
            }
            if out.vars.is_empty() {
                return None;
            }
        }
        "terminal" => {
            out.kind = AuthKind::Terminal;
            out.args = strings(&m["args"]);
            out.env = env_of(&m["env"]);
        }
        // a key it takes in `authenticate` (Gemini CLI's "Gemini API key"): asked for like an env key, sent in `_meta`
        _ if !m["_meta"]["api-key"].is_null() => {
            out.kind = AuthKind::Key;
            out.in_authenticate = true;
            out.vars = vec![AuthVar { name: AUTH_KEY_SECRET.to_owned(), label: "API key".into(), secret: true, optional: false }];
        }
        _ if meta.is_object() => {
            out.kind = AuthKind::Terminal;
            out.command = s(&meta["command"]);
            out.args = strings(&meta["args"]);
            out.env = env_of(&meta["env"]);
        }
        _ if out.id == VERTEX_AI => vertex_ai(&mut out),
        _ => out.kind = AuthKind::Agent,
    }
    Some(out)
}

/// Gemini CLI's Vertex AI method id: an `agent` method by its shape, that reads only its env.
pub const VERTEX_AI: &str = "vertex-ai";

/// Gemini CLI's *Vertex AI* (ADR-0167): its `authenticate` takes no key and always says yes, and the first prompt fails
/// unless its env has an express-mode key (`GOOGLE_API_KEY`), or a project and a location with Google Cloud's sign-in
/// on the computer. Asked for like an env key method; `authenticate {vertex-ai}` before every session picks it.
fn vertex_ai(out: &mut AuthMethod) {
    let var = |name: &str, label: &str, secret: bool| AuthVar { name: name.to_owned(), label: label.to_owned(), secret, optional: true };
    out.kind = AuthKind::Key;
    out.vars = vec![
        var("GOOGLE_API_KEY", "API key (express mode)", true),
        var("GOOGLE_CLOUD_PROJECT", "Project", false),
        var("GOOGLE_CLOUD_LOCATION", "Location (like us-central1)", false),
    ];
    out.one_of = vec![vec!["GOOGLE_API_KEY".to_owned()], vec!["GOOGLE_CLOUD_PROJECT".to_owned(), "GOOGLE_CLOUD_LOCATION".to_owned()]];
    out.select = true;
    out.gcloud = true;
    "https://cloud.google.com/vertex-ai/generative-ai/docs/start/express-mode/overview".clone_into(&mut out.link);
}

/// A method's `one_of` (ADR-0167): the groups as their boxes' labels ("API key, or Project and Location") when no
/// group is filled in `given` (the names with a value), else none.
pub fn unfilled(m: &AuthMethod, given: &[&str]) -> Option<String> {
    if m.one_of.is_empty() || m.one_of.iter().any(|g| g.iter().all(|n| given.contains(&n.as_str()))) {
        return None;
    }
    let label = |n: &String| {
        m.vars
            .iter()
            .find(|v| &v.name == n)
            .map_or_else(|| n.clone(), |v| if v.label.is_empty() { v.name.clone() } else { v.label.clone() })
    };
    let groups: Vec<String> = m.one_of.iter().map(|g| g.iter().map(label).collect::<Vec<_>>().join(" and ")).collect();
    Some(groups.join(", or "))
}

/// How an `agent` sign-in ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// signed in: a session opened after `authenticate`
    SignedIn,
    /// it said no, or still asks for a sign-in: why, in its words
    Failed(String),
}

/// What one line asks of the caller.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub send: Vec<Vec<u8>>,
    /// over: stop the agent
    pub done: Option<Outcome>,
}

/// One `agent` sign-in's conversation (ids: 0 initialize, 1 authenticate, 2 session/new).
#[derive(Debug)]
pub struct SignIn {
    method: String,
    cwd: String,
    authed: bool,
    /// the key sent in `authenticate` (a method that takes one there)
    key: Option<String>,
}

impl SignIn {
    pub fn new(method: &str, cwd: &str) -> Self {
        Self { method: method.to_owned(), cwd: cwd.to_owned(), authed: false, key: None }
    }

    /// The same, sending `key` in `authenticate`'s `_meta["api-key"]`.
    #[must_use]
    pub fn with_key(mut self, key: &str) -> Self {
        self.key = Some(key.to_owned());
        self
    }

    /// What goes on stdin first (`initialize`, id 0).
    pub fn first() -> Vec<u8> {
        AcpClient::first()
    }

    pub fn on_line(&mut self, line: &str) -> Step {
        let mut step = Step::default();
        match rpc::parse(line) {
            Some(Incoming::Response { id: 0, result: Ok(v) }) => {
                if methods(&v).iter().any(|m| m.id == self.method) {
                    step.send.push(rpc::request(1, "authenticate", &authenticate_params(&self.method, self.key.as_deref())));
                } else {
                    step.done = Some(Outcome::Failed(format!("It no longer offers {} to sign in.", self.method)));
                }
            }
            Some(Incoming::Response { id: 0, result: Err(e) }) => {
                step.done = Some(Outcome::Failed(format!("It answered initialize with an error: {}", e.message)));
            }
            Some(Incoming::Response { id: 1 | 3, result: Ok(_) }) => {
                self.authed = true;
                step.send.push(rpc::request(2, "session/new", &json!({ "cwd": self.cwd, "mcpServers": [] })));
            }
            // a key in the shape it didn't take: once more as `{apiKey}` (id 3)
            Some(Incoming::Response { id: 1, result: Err(_) }) if self.key.is_some() => {
                let k = self.key.take().unwrap_or_default();
                step.send.push(rpc::request(3, "authenticate", &authenticate_params_object(&self.method, &k)));
            }
            Some(Incoming::Response { id: 1 | 3, result: Err(e) }) => {
                step.done = Some(Outcome::Failed(if e.message.is_empty() { "It didn't sign in.".to_owned() } else { e.message }));
            }
            Some(Incoming::Response { id: 2, result }) if self.authed => {
                // signed in even when a session wouldn't open for another reason: the Test that follows says why
                step.done = Some(match result {
                    Err(e) if e.code == AUTH_REQUIRED => Outcome::Failed("It still asks for a sign-in.".into()),
                    _ => Outcome::SignedIn,
                });
            }
            Some(Incoming::Request { id, method, .. }) => {
                step.send.push(if method == "session/request_permission" {
                    rpc::response(&id, &json!({ "outcome": { "outcome": "cancelled" } }))
                } else {
                    rpc::error(&id, METHOD_NOT_FOUND, &format!("wisp doesn't serve {method}"))
                });
            }
            _ => {}
        }
        step
    }
}

/// A link and a one-time code in what a sign-in printed (terminal escapes left out).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub link: String,
    pub code: String,
}

/// The first `https://` link (`http://` only for this computer) and a code like `ABCD-1234` near "code".
pub fn said(text: &str) -> Said {
    let t = strip_escapes(text);
    let mut out = Said::default();
    for w in t.split(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == '>' || c == '(' || c == ')') {
        let w = w.trim_end_matches(['.', ',', ';']);
        if w.starts_with("https://") || w.starts_with("http://localhost") || w.starts_with("http://127.0.0.1") {
            w.clone_into(&mut out.link);
            break;
        }
    }
    let lower = t.to_lowercase();
    if let Some(at) = lower.find("code") {
        let after = &t[at + 4..];
        if let Some(code) = after
            .split(|c: char| c.is_whitespace() || c == ':')
            .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-'))
            .find(|w| looks_code(w))
        {
            code.clone_into(&mut out.code);
        }
    }
    out
}

/// `ABCD-1234` / `WXYZ12`: letters and digits (a dash between), 6 to 12, at least one digit or a dash.
fn looks_code(w: &str) -> bool {
    let n = w.chars().filter(char::is_ascii_alphanumeric).count();
    (6..=12).contains(&n)
        && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
        && w.chars().any(|c| c.is_ascii_digit() || c == '-')
        && !w.starts_with('-')
}

/// Text without ANSI escapes (a pty's colours).
pub fn strip_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match it.peek() {
            Some('[') => {
                it.next();
                for d in it.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
            Some(']') => {
                // OSC: up to BEL or ESC \ (a terminal hyperlink keeps its text)
                it.next();
                while let Some(d) = it.next() {
                    if d == '\u{7}' {
                        break;
                    }
                    if d == '\u{1b}' {
                        it.next();
                        break;
                    }
                }
            }
            _ => {
                it.next();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_line(v: &Value) -> String {
        v.to_string()
    }

    #[test]
    fn every_shape_of_auth_method_reads() {
        let init = json!({ "authMethods": [
            { "id": "oauth-personal", "name": "Log in with Google", "description": null },
            { "id": "gemini-api-key", "name": "Use Gemini API key", "type": "env_var",
              "vars": [{ "name": "GEMINI_API_KEY", "label": "API key" }, { "name": "REGION", "secret": false, "optional": true }],
              "link": "https://aistudio.google.com/apikey" },
            { "id": "old-key", "name": "Key", "type": "env_var", "varName": "OPENAI_API_KEY" },
            { "id": "login", "name": "Log in", "type": "terminal", "args": ["--login"], "env": { "MODE": "x" } },
            { "id": "claude-login", "name": "Log in with Claude Code",
              "_meta": { "terminal-auth": { "command": "/usr/bin/node", "args": ["cli.js", "/login"], "label": "Claude Login" } } },
            { "name": "no id is skipped" },
            { "id": "empty-key", "type": "env_var" }
        ]});
        let m = methods(&init);
        assert_eq!(
            m.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["oauth-personal", "gemini-api-key", "old-key", "login", "claude-login"]
        );
        assert_eq!(m[0].kind, AuthKind::Agent);
        assert_eq!(m[1].kind, AuthKind::Key);
        assert_eq!(m[1].link, "https://aistudio.google.com/apikey");
        assert!(m[1].vars[0].secret && !m[1].vars[0].optional);
        assert!(!m[1].vars[1].secret && m[1].vars[1].optional);
        assert_eq!(m[2].vars[0].name, "OPENAI_API_KEY");
        assert_eq!((m[3].kind, m[3].args.clone(), m[3].env["MODE"].as_str()), (AuthKind::Terminal, vec!["--login".to_owned()], "x"));
        assert_eq!(m[3].command, "", "ACP's terminal method runs the agent's own command");
        assert_eq!((m[4].kind, m[4].command.as_str()), (AuthKind::Terminal, "/usr/bin/node"));
        assert_eq!(m[4].args, ["cli.js", "/login"]);
        assert_eq!(methods(&json!({})), Vec::<AuthMethod>::new());
    }

    #[test]
    fn a_key_taken_in_authenticate_is_a_key_method_sent_in_meta() {
        // Gemini CLI 0.72.0's "Gemini API key", as it answers initialize
        let init = json!({ "authMethods": [{ "id": "gemini-api-key", "name": "Gemini API key",
            "description": "Use an API key with Gemini Developer API", "_meta": { "api-key": { "provider": "google" } } }] });
        let m = &methods(&init)[0];
        assert_eq!((m.kind, m.in_authenticate), (AuthKind::Key, true));
        let gateway =
            json!({ "authMethods": [{ "id": "gateway", "name": "AI API Gateway", "_meta": { "gateway": { "protocol": "google" } } }] });
        assert_eq!(methods(&gateway), Vec::<AuthMethod>::new());
        assert_eq!(m.vars.iter().map(|v| (v.name.as_str(), v.secret)).collect::<Vec<_>>(), [(AUTH_KEY_SECRET, true)]);
        let mut s = SignIn::new("gemini-api-key", "/tmp/x").with_key("k");
        let step = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 0, "result": init })));
        let sent: Value = serde_json::from_slice(&step.send[0]).unwrap_or(Value::Null);
        assert_eq!(sent["params"], json!({ "methodId": "gemini-api-key", "_meta": { "api-key": "k" } }));
        assert_eq!(authenticate_params("oauth", None), json!({ "methodId": "oauth" }));
        // Codex's adapter (2.13.0) reads `{apiKey}`: the string refused, the object once, then the session
        let refused =
            json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32603, "message": "CODEX_API_KEY or OPENAI_API_KEY is not set" } });
        let step = s.on_line(&json_line(&refused));
        let sent: Value = serde_json::from_slice(&step.send[0]).unwrap_or(Value::Null);
        assert_eq!((sent["id"].as_u64(), sent["params"]["_meta"]["api-key"]["apiKey"].as_str()), (Some(3), Some("k")));
        let step = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 3, "result": {} })));
        let sent: Value = serde_json::from_slice(&step.send[0]).unwrap_or(Value::Null);
        assert_eq!(sent["method"], "session/new");
        let step = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "s" } })));
        assert_eq!(step.done, Some(Outcome::SignedIn));
    }

    /// Gemini CLI 0.72.0's "Vertex AI" says nothing of what it needs: its `authenticate` and `session/new` say yes with
    /// no env, and the first prompt fails. Read as a key method: the express-mode key, or the project and location.
    #[test]
    fn vertex_ai_asks_for_its_key_or_its_project_and_location() {
        let init = json!({ "authMethods": [{ "id": "vertex-ai", "name": "Vertex AI",
            "description": "Use an API key with Vertex AI GenAI API" }] });
        let m = &methods(&init)[0];
        assert_eq!((m.kind, m.select, m.gcloud, m.in_authenticate), (AuthKind::Key, true, true, false));
        assert_eq!(
            m.vars.iter().map(|v| (v.name.as_str(), v.secret, v.optional)).collect::<Vec<_>>(),
            [("GOOGLE_API_KEY", true, true), ("GOOGLE_CLOUD_PROJECT", false, true), ("GOOGLE_CLOUD_LOCATION", false, true)]
        );
        assert_eq!(unfilled(m, &["GOOGLE_API_KEY"]), None);
        assert_eq!(unfilled(m, &["GOOGLE_CLOUD_PROJECT", "GOOGLE_CLOUD_LOCATION"]), None);
        assert_eq!(
            unfilled(m, &["GOOGLE_CLOUD_PROJECT"]).as_deref(),
            Some("API key (express mode), or Project and Location (like us-central1)")
        );
        assert_eq!(unfilled(&AuthMethod::default(), &[]), None, "a method with no groups is never short of one");
        // another agent's method that happens to have no type stays an agent method
        let other = json!({ "authMethods": [{ "id": "vertex", "name": "Vertex" }] });
        assert_eq!(methods(&other)[0].kind, AuthKind::Agent);
        // chosen before every session, with no key and no second try
        let chosen = KeyAuth { method: VERTEX_AI.into(), key: String::new() };
        assert_eq!(chosen.params(), json!({ "methodId": "vertex-ai" }));
        assert_eq!(chosen.retry(), None);
        let keyed = KeyAuth { method: "m".into(), key: "k".into() };
        assert_eq!(keyed.retry(), Some(json!({ "methodId": "m", "_meta": { "api-key": { "apiKey": "k" } } })));
    }

    #[test]
    fn an_agent_sign_in_authenticates_then_proves_it_with_a_session() {
        let mut s = SignIn::new("oauth", "/tmp/x");
        assert!(String::from_utf8_lossy(&SignIn::first()).contains("\"initialize\""));
        let st =
            s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 0, "result": { "authMethods": [{ "id": "oauth", "name": "G" }] } })));
        let sent = String::from_utf8_lossy(&st.send[0]).into_owned();
        assert!(sent.contains("\"authenticate\"") && sent.contains("\"methodId\":\"oauth\""), "{sent}");
        // the browser part: a log line is no message
        assert_eq!(s.on_line("Opening https://accounts.google.com/o/oauth2 ..."), Step::default());
        let st = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 1, "result": {} })));
        assert!(String::from_utf8_lossy(&st.send[0]).contains("session/new"));
        let st = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "s" } })));
        assert_eq!(st.done, Some(Outcome::SignedIn));
    }

    #[test]
    fn a_refused_or_unoffered_sign_in_says_why() {
        let mut s = SignIn::new("oauth", "/tmp/x");
        let st = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 0, "result": { "authMethods": [] } })));
        assert!(matches!(st.done, Some(Outcome::Failed(ref w)) if w.contains("no longer offers")));
        let mut s = SignIn::new("oauth", "/tmp/x");
        s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 0, "result": { "authMethods": [{ "id": "oauth" }] } })));
        let st = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32603, "message": "browser closed" } })));
        assert_eq!(st.done, Some(Outcome::Failed("browser closed".into())));
        let mut s = SignIn::new("oauth", "/tmp/x");
        s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 0, "result": { "authMethods": [{ "id": "oauth" }] } })));
        s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 1, "result": null })));
        let st = s.on_line(&json_line(&json!({ "jsonrpc": "2.0", "id": 2, "error": { "code": -32000, "message": "auth" } })));
        assert!(matches!(st.done, Some(Outcome::Failed(ref w)) if w.contains("still")));
    }

    #[test]
    fn an_agents_own_request_during_a_sign_in_is_answered() {
        let mut s = SignIn::new("oauth", "/tmp/x");
        let st = s.on_line(r#"{"jsonrpc":"2.0","id":"r1","method":"fs/read_text_file","params":{}}"#);
        assert!(String::from_utf8_lossy(&st.send[0]).contains("-32601"));
    }

    #[test]
    fn a_link_and_a_code_are_read_from_what_it_printed() {
        let s = said("\u{1b}[1mOpen\u{1b}[0m https://github.com/login/device. and enter code: WDJB-MJHT\n");
        assert_eq!(s, Said { link: "https://github.com/login/device".into(), code: "WDJB-MJHT".into() });
        let s = said("Visit (https://auth.openai.com/x?y=1) to continue");
        assert_eq!(s.link, "https://auth.openai.com/x?y=1");
        assert_eq!(s.code, "");
        assert_eq!(said("listening on http://localhost:8085/cb").link, "http://localhost:8085/cb");
        assert_eq!(said("see http://example.com").link, "", "plain http only for this computer");
        // a word after "code" that isn't one
        assert_eq!(said("Paste the code here").code, "");
        // OSC 8 hyperlinks keep their text
        assert_eq!(strip_escapes("\u{1b}]8;;https://a.b\u{7}click\u{1b}]8;;\u{7}"), "click");
    }
}
