//! One run of an ACP agent, sans IO (ADR-0158 §6).
//!
//! The launch writes `initialize` first ([`AcpClient::first`]); every later request is written in answer to the
//! agent's lines: `session/load` (a resume the agent can take) or `session/new` once it is initialized, then
//! `session/prompt` once the session is open. The prompt's answer is the turn's `Result`, after which stdin is closed
//! and the agent stopped (an ACP agent serves until it is told to go).
//!
//! ADR-0217: a follow-up for the turn under way is one more `session/prompt` on the same session. ACP has no way to add
//! to a running prompt, so the agent runs it when it can (Grok queues it after the one under way; another may cancel
//! that one first): the turn goes on until the last prompt answers. It counts as taken (`UserMessage`) once the agent
//! works on it (an update after the first prompt's answer) or answers it; one the agent turns down is never echoed, and
//! the runtime runs it as its own turn.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use wisp_harness_kit::clip;
use wisp_runtime_api::harness::{Exit, HarnessChangeOp, HarnessEvent, HarnessParser, ParserInput, ParserOutput, StopHow};
use wisp_runtime_api::model::{Edit, Mode, ToolKind};

use crate::rpc::{self, AUTH_REQUIRED, Incoming, METHOD_NOT_FOUND, RpcError};

/// The ACP protocol version wisp speaks.
pub const PROTOCOL_VERSION: u64 = 1;

/// A tool step's label is cut here; the whole title goes with it.
const LABEL_MAX: usize = 120;

/// What the agent said it can do (`initialize`'s `agentCapabilities`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // ACP's capability flags, one for one
pub struct Caps {
    pub load_session: bool,
    pub mcp_http: bool,
    pub mcp_sse: bool,
    pub image: bool,
    pub embedded_context: bool,
}

impl Caps {
    pub fn of(init: &Value) -> Self {
        let a = &init["agentCapabilities"];
        Self {
            load_session: a["loadSession"].as_bool().unwrap_or(false),
            mcp_http: a["mcpCapabilities"]["http"].as_bool().unwrap_or(false),
            mcp_sse: a["mcpCapabilities"]["sse"].as_bool().unwrap_or(false),
            image: a["promptCapabilities"]["image"].as_bool().unwrap_or(false),
            embedded_context: a["promptCapabilities"]["embeddedContext"].as_bool().unwrap_or(false),
        }
    }
}

/// A file the turn hands the agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
}

/// What one run asks of the agent (from the turn's `HarnessRun`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub cwd: String,
    pub dirs: Vec<String>,
    pub prompt: String,
    pub files: Vec<File>,
    pub resume_id: Option<String>,
    pub mode: Mode,
    /// the run's MCP servers as wisp keeps them (`{type: http, url, headers}` or `{command, args, env}`)
    pub mcp_servers: BTreeMap<String, Value>,
    /// rules the user allowed for this turn (`acp:<kind>`, from a Blocked event's `rule`)
    pub grants: Vec<String>,
    /// a key the agent takes in `authenticate`: sent before the session opens (ADR-0166)
    pub auth: Option<crate::auth::KeyAuth>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Initialize,
    /// `authenticate` with the saved key: the string shape, then (`true`) the object one
    Auth(bool),
    Load,
    New,
    Prompt,
    /// ADR-0217: a follow-up sent on the session while its prompt runs
    Joined,
}

/// ADR-0217: a follow-up sent as its own `session/prompt`, until the agent answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Join {
    id: u64,
    text: String,
    /// echoed as taken (`UserMessage`)
    taken: bool,
}

/// The ACP client for one run.
#[derive(Debug)]
pub struct AcpClient {
    plan: Plan,
    caps: Caps,
    next_id: u64,
    pending: BTreeMap<u64, Pending>,
    session: Option<String>,
    /// a `session/load` replays the conversation as updates: shown when it ran, dropped now
    loading: bool,
    /// the message being streamed, and the last one whole (the result's text)
    text: String,
    last: String,
    thought: String,
    /// changes already reported, by (tool call, path)
    changed: BTreeSet<(String, String)>,
    /// tool calls seen, with their title and kind (for an update that names neither)
    calls: BTreeMap<String, (String, ToolKind)>,
    stopped: bool,
    done: bool,
    /// ADR-0217: follow-ups sent on the session, not answered yet, in order
    joins: Vec<Join>,
    /// the first prompt answered (with this stop reason) while follow-ups still ran
    answered: Option<String>,
}

impl AcpClient {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            caps: Caps::default(),
            next_id: 1,
            // `initialize` goes with the launch (`first`, id 0): its answer is the first one we wait on
            pending: BTreeMap::from([(0, Pending::Initialize)]),
            session: None,
            loading: false,
            text: String::new(),
            last: String::new(),
            thought: String::new(),
            changed: BTreeSet::new(),
            calls: BTreeMap::new(),
            stopped: false,
            done: false,
            joins: Vec::new(),
            answered: None,
        }
    }

    /// The `initialize` request: what the launch writes on stdin before anything else (`Stdin::Stream`). Request id 0.
    pub fn first() -> Vec<u8> {
        rpc::request(0, "initialize", &initialize_params())
    }

    fn send(&mut self, out: &mut ParserOutput, what: Pending, method: &str, params: &Value) {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, what);
        out.write(rpc::request(id, method, params));
    }

    fn open_session(&mut self, out: &mut ParserOutput) {
        let servers = mcp_servers(&self.plan.mcp_servers, &self.caps);
        if let Some(id) = self.plan.resume_id.clone().filter(|_| self.caps.load_session) {
            self.loading = true;
            let p = json!({ "sessionId": id, "cwd": self.plan.cwd, "mcpServers": servers, "additionalDirectories": self.plan.dirs });
            self.send(out, Pending::Load, "session/load", &p);
        } else {
            let p = json!({ "cwd": self.plan.cwd, "mcpServers": servers, "additionalDirectories": self.plan.dirs });
            self.send(out, Pending::New, "session/new", &p);
        }
    }

    fn prompt(&mut self, out: &mut ParserOutput) {
        let Some(sid) = self.session.clone() else { return };
        let blocks = prompt_blocks(&self.plan);
        self.send(out, Pending::Prompt, "session/prompt", &json!({ "sessionId": sid, "prompt": blocks }));
    }

    fn on_response(&mut self, id: u64, result: Result<Value, RpcError>, out: &mut ParserOutput) {
        let Some(what) = self.pending.remove(&id) else { return };
        match (what, result) {
            (Pending::Initialize, Ok(v)) => {
                self.caps = Caps::of(&v);
                if let Some(name) = v["agentInfo"]["name"].as_str() {
                    let version = v["agentInfo"]["version"].as_str().map(str::to_owned);
                    out.emit(HarnessEvent::Cli { version, catalog: Some(name.to_owned()), models: BTreeMap::new() });
                }
                match self.plan.auth.clone() {
                    Some(a) => {
                        self.send(out, Pending::Auth(false), "authenticate", &a.params());
                    }
                    None => self.open_session(out),
                }
            }
            (Pending::Auth(_), Ok(_)) => self.open_session(out),
            // not that shape: once more as `{apiKey}` (ADR-0166)
            (Pending::Auth(false), Err(_)) if self.plan.auth.as_ref().and_then(crate::auth::KeyAuth::retry).is_some() => {
                let again = self.plan.auth.as_ref().and_then(crate::auth::KeyAuth::retry).unwrap_or_default();
                self.send(out, Pending::Auth(true), "authenticate", &again);
            }
            (Pending::Load, Ok(_)) => {
                self.loading = false;
                self.session.clone_from(&self.plan.resume_id);
                if let Some(s) = &self.session {
                    out.emit(HarnessEvent::Session { id: s.clone(), at: None });
                }
                self.prompt(out);
            }
            // the conversation is gone (or the load failed): a new one, the prompt as it is
            (Pending::Load, Err(_)) => {
                self.loading = false;
                self.plan.resume_id = None;
                self.open_session(out);
            }
            (Pending::New, Ok(v)) => {
                let Some(sid) = v["sessionId"].as_str().map(str::to_owned) else {
                    self.finish(out, "The agent opened no session (no sessionId).", true, false, None);
                    return;
                };
                out.emit(HarnessEvent::Session { id: sid.clone(), at: None });
                self.session = Some(sid);
                self.prompt(out);
            }
            (Pending::Prompt, Ok(v)) => {
                self.flush(out);
                let reason = v["stopReason"].as_str().unwrap_or("end_turn").to_owned();
                if self.joins.is_empty() {
                    let stopped = reason == "cancelled";
                    let text = self.last.clone();
                    self.finish_with(out, text, false, stopped, Some(reason), false);
                } else {
                    // its answer so far: the runtime holds it while the agent takes the follow-ups (a prompt it
                    // cancelled for them is no stop of yours)
                    self.answered = Some(reason.clone());
                    out.emit(answer(self.last.clone(), false, false, Some(reason), false));
                }
            }
            (Pending::Joined, answer) => {
                self.flush(out);
                let Some(at) = self.joins.iter().position(|j| j.id == id) else { return };
                let j = self.joins.remove(at);
                // turned down (it takes one prompt at a time): never echoed, so the runtime runs it as its own turn
                if answer.is_ok() && !j.taken {
                    out.emit(HarnessEvent::UserMessage { text: j.text });
                }
                let reason = answer.ok().and_then(|v| v["stopReason"].as_str().map(str::to_owned));
                if let Some(r) = reason {
                    self.answered = Some(r);
                }
                if self.joins.is_empty() && !self.pending.values().any(|p| *p == Pending::Prompt) {
                    let reason = self.answered.take().unwrap_or_else(|| "end_turn".to_owned());
                    let stopped = self.stopped && reason == "cancelled";
                    let text = self.last.clone();
                    self.finish_with(out, text, false, stopped, Some(reason), false);
                }
            }
            (Pending::Initialize | Pending::Auth(_) | Pending::New | Pending::Prompt, Err(e)) => {
                self.flush(out);
                // a saved key it turned down is a sign-in to do again
                let auth = e.code == AUTH_REQUIRED || matches!(what, Pending::Auth(_));
                let what = match what {
                    Pending::Initialize => "The agent didn't start an ACP connection",
                    Pending::Auth(_) => "The agent didn't take its saved key",
                    Pending::New => "The agent didn't open a session",
                    _ => "The agent's turn failed",
                };
                let text = if e.message.is_empty() { format!("{what} (error {}).", e.code) } else { format!("{what}: {}", e.message) };
                self.finish_with(out, text, true, false, None, auth);
            }
        }
    }

    fn on_request(&mut self, id: &Value, method: &str, params: &Value, out: &mut ParserOutput) {
        if method != "session/request_permission" {
            out.write(rpc::error(id, METHOD_NOT_FOUND, &format!("wisp doesn't serve {method}")));
            return;
        }
        if self.stopped || self.done {
            out.write(rpc::response(id, &json!({ "outcome": { "outcome": "cancelled" } })));
            return;
        }
        let call = &params["toolCall"];
        let kind = call["kind"]
            .as_str()
            .or_else(|| call["toolCallId"].as_str().and_then(|c| self.calls.get(c)).map(|(_, k)| acp_kind_name(*k)))
            .unwrap_or("other")
            .to_owned();
        let title = call["title"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| call["toolCallId"].as_str().and_then(|c| self.calls.get(c)).map(|(t, _)| t.clone()))
            .unwrap_or_else(|| kind.clone());
        let rule = format!("acp:{kind}");
        let allowed = allows(self.plan.mode, &kind) || self.plan.grants.contains(&rule);
        let options = params["options"].as_array().cloned().unwrap_or_default();
        let pick = |kinds: &[&str]| {
            kinds.iter().find_map(|k| options.iter().find(|o| o["kind"] == *k).and_then(|o| o["optionId"].as_str().map(str::to_owned)))
        };
        let chosen = if allowed { pick(&["allow_once", "allow_always"]) } else { pick(&["reject_once", "reject_always"]) };
        let outcome = match chosen {
            Some(o) => json!({ "outcome": "selected", "optionId": o }),
            None => json!({ "outcome": "cancelled" }),
        };
        out.write(rpc::response(id, &json!({ "outcome": outcome })));
        if !allowed {
            self.flush(out);
            let detail = detail_of(call).unwrap_or_else(|| title.clone());
            out.emit(HarnessEvent::Blocked { tool: clip(&title, LABEL_MAX), detail, rule: Some(rule) });
        }
    }

    fn on_update(&mut self, params: &Value, out: &mut ParserOutput) {
        if self.loading || self.done {
            return;
        }
        // ADR-0217: the first prompt answered, the agent works on the next follow-up sent: it took it
        if self.answered.is_some()
            && let Some(j) = self.joins.iter_mut().find(|j| !j.taken)
        {
            j.taken = true;
            out.emit(HarnessEvent::UserMessage { text: j.text.clone() });
        }
        let u = &params["update"];
        match u["sessionUpdate"].as_str().unwrap_or_default() {
            "agent_message_chunk" => {
                if !self.thought.is_empty() {
                    self.flush_thought(out);
                }
                if let Some(t) = u["content"]["text"].as_str().filter(|_| u["content"]["type"] == "text") {
                    self.text.push_str(t);
                    // ADR-0221 §2: shown as it comes; the whole message is still said when it ends
                    if !t.is_empty() {
                        out.emit(HarnessEvent::Delta { text: t.to_owned(), thinking: false });
                    }
                }
            }
            "agent_thought_chunk" => {
                if !self.text.is_empty() {
                    self.flush_text(out);
                }
                if let Some(t) = u["content"]["text"].as_str() {
                    self.thought.push_str(t);
                    if !t.is_empty() {
                        out.emit(HarnessEvent::Delta { text: t.to_owned(), thinking: true });
                    }
                }
            }
            "tool_call" => {
                self.flush(out);
                let id = u["toolCallId"].as_str().unwrap_or_default().to_owned();
                let title = u["title"].as_str().unwrap_or("tool").to_owned();
                let kind = tool_kind(u["kind"].as_str().unwrap_or("other"));
                self.calls.insert(id.clone(), (title.clone(), kind));
                let label = clip(&title, LABEL_MAX);
                out.emit(HarnessEvent::Tool {
                    kind,
                    file: self.first_path(u),
                    detail: detail_of(u),
                    id: Some(id.clone()).filter(|i| !i.is_empty()),
                    output: None,
                    title: (label != title).then(|| title.clone()),
                    label,
                    parent: None,
                });
                self.tool_content(&id, u, out);
            }
            "tool_call_update" => {
                self.flush(out);
                let id = u["toolCallId"].as_str().unwrap_or_default().to_owned();
                self.tool_content(&id, u, out);
            }
            // plans, slash commands, mode and usage: read, not shown yet (ADR-0158 §6)
            _ => {}
        }
    }

    /// A call's diffs as changes (once each), and its text once it completed or failed.
    fn tool_content(&mut self, id: &str, u: &Value, out: &mut ParserOutput) {
        let content = u["content"].as_array().cloned().unwrap_or_default();
        for c in &content {
            if c["type"] == "diff"
                && let Some(path) = c["path"].as_str()
                && self.changed.insert((id.to_owned(), path.to_owned()))
            {
                let before = c["oldText"].as_str();
                out.emit(HarnessEvent::Change {
                    file: relative(&self.plan.cwd, path),
                    op: if before.is_none() { HarnessChangeOp::Add } else { HarnessChangeOp::Edit },
                    edits: vec![Edit {
                        before: before.unwrap_or_default().to_owned(),
                        after: c["newText"].as_str().unwrap_or_default().to_owned(),
                    }],
                    early: false,
                    before_file: None,
                });
            }
        }
        let status = u["status"].as_str().unwrap_or_default();
        if id.is_empty() || !matches!(status, "completed" | "failed") {
            return;
        }
        let text: String =
            content.iter().filter(|c| c["type"] == "content").filter_map(|c| c["content"]["text"].as_str()).collect::<Vec<_>>().join("\n");
        let text = if text.is_empty() { raw_output(&u["rawOutput"]) } else { text };
        if status == "failed" {
            let name = self.calls.get(id).map(|(t, _)| t.clone()).unwrap_or_default();
            out.emit(HarnessEvent::ToolError { name, text, id: Some(id.to_owned()) });
        } else if !text.is_empty() {
            out.emit(HarnessEvent::ToolOutput { id: id.to_owned(), text });
        }
    }

    fn first_path(&self, u: &Value) -> Option<String> {
        u["locations"].as_array().and_then(|l| l.first()).and_then(|l| l["path"].as_str()).map(|p| relative(&self.plan.cwd, p))
    }

    fn flush_text(&mut self, out: &mut ParserOutput) {
        if self.text.is_empty() {
            return;
        }
        let t = std::mem::take(&mut self.text);
        self.last.clone_from(&t);
        out.emit(HarnessEvent::Text { text: t });
    }

    fn flush_thought(&mut self, out: &mut ParserOutput) {
        if self.thought.is_empty() {
            return;
        }
        out.emit(HarnessEvent::Thinking { text: Some(std::mem::take(&mut self.thought)) });
    }

    fn flush(&mut self, out: &mut ParserOutput) {
        self.flush_thought(out);
        self.flush_text(out);
    }

    fn finish(&mut self, out: &mut ParserOutput, text: &str, is_error: bool, stopped: bool, reason: Option<String>) {
        self.finish_with(out, text.to_owned(), is_error, stopped, reason, false);
    }

    /// The one `Result`, then stdin closed and the agent stopped.
    fn finish_with(&mut self, out: &mut ParserOutput, text: String, is_error: bool, stopped: bool, reason: Option<String>, auth: bool) {
        if self.done {
            return;
        }
        self.done = true;
        out.emit(answer(text, is_error, stopped, reason, auth));
        out.close_stdin = true;
        out.stop = Some(StopHow::Terminate);
    }

    fn on_exit(&mut self, e: &Exit, out: &mut ParserOutput) {
        if self.done {
            return;
        }
        self.flush(out);
        let stopped = self.stopped || e.stop_requested;
        let text = if stopped || !self.last.is_empty() && e.stderr.is_empty() {
            self.last.clone()
        } else if e.stderr.is_empty() {
            format!("The agent exited before it answered (code {}).", e.code.map_or_else(|| "none".to_owned(), |c| c.to_string()))
        } else {
            e.stderr.clone()
        };
        self.done = true;
        out.emit(HarnessEvent::Result {
            text,
            is_error: !stopped,
            stopped,
            stats: None,
            auth_failed: false,
            stop_reason: None,
            background: None,
            background_agents: None,
        });
    }

    /// ADR-0217: a follow-up for the turn under way, as one more prompt on its session. Not once its answers are all in
    /// (or before the session is open): the runtime queues it.
    fn join(&mut self, text: &str, out: &mut ParserOutput) {
        let running = self.pending.values().any(|p| matches!(p, Pending::Prompt | Pending::Joined));
        let Some(sid) = self.session.clone().filter(|_| running && !self.done && !self.stopped) else { return };
        let id = self.next_id;
        self.send(out, Pending::Joined, "session/prompt", &json!({ "sessionId": sid, "prompt": [{ "type": "text", "text": text }] }));
        self.joins.push(Join { id, text: text.to_owned(), taken: false });
    }

    fn on_stop(&mut self, out: &mut ParserOutput) {
        if self.done {
            return;
        }
        self.stopped = true;
        if let Some(sid) = &self.session {
            out.write(rpc::notification("session/cancel", &json!({ "sessionId": sid })));
        }
        self.flush(out);
        let text = self.last.clone();
        self.finish_with(out, text, false, true, Some("cancelled".into()), false);
    }
}

impl HarnessParser for AcpClient {
    fn on(&mut self, input: ParserInput<'_>, _now_ms: i64, out: &mut ParserOutput) {
        match input {
            ParserInput::Stdout(line) => match rpc::parse(line) {
                Some(Incoming::Response { id, result }) => self.on_response(id, result, out),
                Some(Incoming::Request { id, method, params }) => self.on_request(&id, &method, &params, out),
                Some(Incoming::Notification { method, params }) if method == "session/update" => self.on_update(&params, out),
                Some(Incoming::Notification { .. }) | None => {}
            },
            ParserInput::Stderr(_) | ParserInput::Reply { .. } => {}
            ParserInput::Join(text) => self.join(text, out),
            ParserInput::Stop => self.on_stop(out),
            ParserInput::Exit(e) => self.on_exit(e, out),
        }
    }
}

fn initialize_params() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        // no client fs or terminal: the agent works on the files with its own tools, as every harness does
        "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
        "clientInfo": { "name": "wisp", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// wisp's MCP servers in ACP's shape: stdio ones always, HTTP/SSE ones only when the agent takes them.
pub fn mcp_servers(servers: &BTreeMap<String, Value>, caps: &Caps) -> Vec<Value> {
    let pairs = |v: &Value| -> Vec<Value> {
        v.as_object()
            .map(|o| o.iter().map(|(k, v)| json!({ "name": k, "value": v.as_str().unwrap_or_default() })).collect())
            .unwrap_or_default()
    };
    servers
        .iter()
        .filter_map(|(name, s)| {
            if let Some(url) = s["url"].as_str() {
                let sse = s["type"] == "sse";
                let ok = if sse { caps.mcp_sse } else { caps.mcp_http };
                ok.then(|| json!({ "type": if sse { "sse" } else { "http" }, "name": name, "url": url, "headers": pairs(&s["headers"]) }))
            } else {
                let command = s["command"].as_str()?;
                let args = s["args"].as_array().cloned().unwrap_or_default();
                Some(json!({ "name": name, "command": command, "args": args, "env": pairs(&s["env"]) }))
            }
        })
        .collect()
}

/// The prompt as content blocks: the text, then each file as a link (every agent takes links; inlining an image would
/// read the file here, which is I/O: a later change).
fn prompt_blocks(plan: &Plan) -> Vec<Value> {
    let mut blocks = vec![json!({ "type": "text", "text": plan.prompt })];
    for f in &plan.files {
        let uri = file_uri(&f.path);
        blocks.push(json!({ "type": "resource_link", "uri": uri, "name": f.name, "mimeType": f.mime, "size": f.size }));
    }
    blocks
}

fn file_uri(path: &str) -> String {
    let p = path.replace('\\', "/");
    if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") }
}

/// What a mode lets through without asking (ADR-0158 §6): Full auto everything, Edits reading and editing, Plan reading.
fn allows(mode: Mode, kind: &str) -> bool {
    let reads = matches!(kind, "read" | "search" | "think" | "fetch");
    match mode {
        Mode::Auto => true,
        Mode::Edits => reads || matches!(kind, "edit" | "delete" | "move"),
        Mode::Plan => reads,
    }
}

/// ACP's tool kind as wisp's.
pub fn tool_kind(k: &str) -> ToolKind {
    match k {
        "read" => ToolKind::Read,
        "edit" | "delete" | "move" => ToolKind::Edit,
        "execute" => ToolKind::Run,
        "search" => ToolKind::Search,
        "fetch" => ToolKind::Web,
        "think" => ToolKind::Plan,
        _ => ToolKind::Tool,
    }
}

fn acp_kind_name(k: ToolKind) -> &'static str {
    match k {
        ToolKind::Read => "read",
        ToolKind::Edit => "edit",
        ToolKind::Run => "execute",
        ToolKind::Search => "search",
        ToolKind::Web => "fetch",
        ToolKind::Plan => "think",
        _ => "other",
    }
}

/// A call's command line or input, when it has one worth showing.
fn detail_of(call: &Value) -> Option<String> {
    let raw = &call["rawInput"];
    let cmd = raw["command"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| raw["command"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")));
    cmd.filter(|c| !c.is_empty()).or_else(|| raw["url"].as_str().map(str::to_owned)).or_else(|| raw["pattern"].as_str().map(str::to_owned))
}

fn raw_output(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v["output"].as_str().or_else(|| v["stdout"].as_str()).map_or_else(|| v.to_string(), str::to_owned),
    }
}

/// A path under the run's folder as relative to it; anything else as it is.
fn relative(cwd: &str, path: &str) -> String {
    let base = cwd.trim_end_matches(['/', '\\']);
    if base.is_empty() {
        return path.to_owned();
    }
    path.strip_prefix(base)
        .and_then(|r| r.strip_prefix(['/', '\\']))
        .filter(|r| !r.is_empty())
        .map_or_else(|| path.to_owned(), str::to_owned)
}

fn answer(text: String, is_error: bool, stopped: bool, reason: Option<String>, auth_failed: bool) -> HarnessEvent {
    HarnessEvent::Result {
        text,
        is_error,
        stopped,
        stats: None,
        auth_failed,
        stop_reason: reason,
        background: None,
        background_agents: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_let_through_what_they_say() {
        assert!(allows(Mode::Auto, "execute"));
        assert!(allows(Mode::Edits, "edit") && !allows(Mode::Edits, "execute"));
        assert!(allows(Mode::Plan, "read") && !allows(Mode::Plan, "edit"));
    }

    #[test]
    fn paths_under_the_folder_are_relative() {
        assert_eq!(relative("/r/app", "/r/app/src/a.ts"), "src/a.ts");
        assert_eq!(relative("/r/app/", "/r/app/src/a.ts"), "src/a.ts");
        assert_eq!(relative("/r/app", "/r/apple/a.ts"), "/r/apple/a.ts");
        assert_eq!(relative("/r/app", "/etc/hosts"), "/etc/hosts");
    }

    #[test]
    fn http_servers_go_only_to_an_agent_that_takes_them() {
        let s = BTreeMap::from([
            ("wisp".to_owned(), json!({ "type": "http", "url": "http://127.0.0.1:4477/api/mcp", "headers": { "x-wisp-token": "t" } })),
            ("hist".to_owned(), json!({ "type": "stdio", "command": "/bin/wisp", "args": ["mcp"], "env": { "A": "1" } })),
        ]);
        let none = mcp_servers(&s, &Caps::default());
        assert_eq!(none, vec![json!({ "name": "hist", "command": "/bin/wisp", "args": ["mcp"], "env": [{ "name": "A", "value": "1" }] })]);
        let both = mcp_servers(&s, &Caps { mcp_http: true, ..Caps::default() });
        assert_eq!(both.len(), 2);
        assert_eq!(both[1]["headers"], json!([{ "name": "x-wisp-token", "value": "t" }]));
    }
}
