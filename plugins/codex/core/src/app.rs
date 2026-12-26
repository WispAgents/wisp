//! ADR-0217: a Codex turn over `codex app-server`'s stdio (JSON-RPC), the one Codex entry point that takes a follow-up
//! while a turn runs (`turn/steer`). `codex exec` has none.
//!
//! The run is what `exec` would run ([`app_server`] reads its argv): the same `-c` config on the command line, its own
//! flags as the thread's and turn's params. [`AppClient`] answers the server's lines: `initialize` (written with the
//! launch), then `thread/start` (`thread/resume`, `thread/fork`), then `turn/start`; the server's notifications are
//! turned into the `exec --json` lines [`crate::CodexParser`] already reads, so a turn reads the same either way. Its
//! stdin is closed once the turn is over, which ends the server.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// What `exec`'s own flags asked for, as `app-server` takes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppStart {
    pub cwd: String,
    /// the turn's input text (the prompt, wisp's protocol ahead of it when no developer instructions carry it)
    pub prompt: String,
    pub model: Option<String>,
    /// Full auto (`--dangerously-bypass-approvals-and-sandbox`)
    pub full: bool,
    /// hooks given on the command line run (`--dangerously-bypass-hook-trust`)
    pub hook_trust: bool,
    pub images: Vec<String>,
    pub resume: Option<String>,
    pub fork: bool,
    /// with `fork`: the copy ends with this turn (`lastTurnId`)
    pub until: Option<String>,
}

/// `codex app-server` with `exec`'s config (`exec_args`: what [`crate::args`] built), and the rest of what `exec` would
/// have run as the thread's and turn's params. `--add-dir` has no app-server form and needs none: the sandbox reads
/// anywhere, and the task's folders are writable through the config `exec` was given (`writable_roots`).
pub fn app_server(exec_args: &[String], prompt: &str, cwd: &str) -> (Vec<String>, AppStart) {
    let mut args = vec!["app-server".to_owned()];
    let mut s = AppStart { cwd: cwd.to_owned(), prompt: prompt.to_owned(), ..AppStart::default() };
    let mut it = exec_args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-c" => {
                if let Some(kv) = it.next() {
                    args.push("-c".into());
                    args.push(kv.clone());
                }
            }
            "-m" => s.model = it.next().cloned(),
            "-i" => s.images.extend(it.next().cloned()),
            "--add-dir" => {
                it.next();
            }
            "--dangerously-bypass-approvals-and-sandbox" => s.full = true,
            "--dangerously-bypass-hook-trust" => s.hook_trust = true,
            "resume" | "fork" => {
                s.fork = a == "fork";
                s.resume = it.next().cloned();
            }
            _ => {}
        }
    }
    (args, s)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Req {
    Thread,
    Turn,
    /// a follow-up, by the id it was sent with
    Steer(String),
}

/// What one server line (or a follow-up) asks of the run.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AppStep {
    /// to the server's stdin
    pub writes: Vec<Vec<u8>>,
    /// `exec --json` lines for the parser, in order
    pub lines: Vec<String>,
    /// follow-ups the server took into the turn (their text as sent)
    pub took: Vec<String>,
    /// pieces of the prose (`false`) or the thought (`true`) being written now (ADR-0221 §2)
    pub deltas: Vec<(String, bool)>,
    /// the turn is over: close the server's stdin, which ends it
    pub close: bool,
}

/// The app-server client for one run.
#[derive(Debug)]
pub struct AppClient {
    start: AppStart,
    next_id: u64,
    pending: BTreeMap<u64, Req>,
    thread: Option<String>,
    turn: Option<String>,
    /// follow-ups sent, not echoed yet: (their client id, their text)
    joins: Vec<(String, String)>,
    sent: u32,
    /// the thread's token counters, as `exec`'s `turn.completed` carries them
    usage: Option<Value>,
    done: bool,
}

fn request(id: u64, method: &str, params: &Value) -> Vec<u8> {
    format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).into_bytes()
}

fn line(v: &Value) -> String {
    v.to_string()
}

fn status(s: &Value) -> &'static str {
    match s.as_str().unwrap_or_default() {
        "inProgress" => "in_progress",
        "failed" | "declined" => "failed",
        _ => "completed",
    }
}

/// A v2 thread item as `exec --json`'s, or None for one the parser doesn't read.
fn exec_item(i: &Value) -> Option<Value> {
    let id = &i["id"];
    Some(match i["type"].as_str()? {
        "agentMessage" => json!({ "id": id, "type": "agent_message", "text": i["text"] }),
        "reasoning" => json!({ "id": id, "type": "reasoning" }),
        "commandExecution" => json!({
            "id": id, "type": "command_execution", "command": i["command"], "aggregated_output": i["aggregatedOutput"],
            "exit_code": i["exitCode"], "status": status(&i["status"]),
        }),
        "fileChange" => {
            let changes: Vec<Value> =
                i["changes"].as_array().into_iter().flatten().map(|c| json!({ "path": c["path"], "kind": c["kind"]["type"] })).collect();
            json!({ "id": id, "type": "file_change", "changes": changes, "status": status(&i["status"]) })
        }
        "mcpToolCall" => json!({
            "id": id, "type": "mcp_tool_call", "server": i["server"], "tool": i["tool"], "arguments": i["arguments"],
            "result": i["result"], "error": i["error"], "status": status(&i["status"]),
        }),
        "webSearch" => json!({ "id": id, "type": "web_search", "query": i["query"] }),
        _ => return None,
    })
}

impl AppClient {
    pub fn new(start: AppStart) -> Self {
        Self { start, next_id: 1, pending: BTreeMap::new(), thread: None, turn: None, joins: Vec::new(), sent: 0, usage: None, done: false }
    }

    /// The `initialize` request (id 0): what the launch writes before anything else.
    pub fn first() -> Vec<u8> {
        request(0, "initialize", &json!({ "clientInfo": { "name": "wisp", "title": "wisp", "version": env!("CARGO_PKG_VERSION") } }))
    }

    fn send(&mut self, step: &mut AppStep, what: Req, method: &str, params: &Value) {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, what);
        step.writes.push(request(id, method, params));
    }

    /// The turn can't go on: what `exec` prints for a failed turn, and the server ended.
    fn fail(&mut self, step: &mut AppStep, message: &str) {
        self.done = true;
        step.lines.push(line(&json!({ "type": "turn.failed", "error": { "message": message } })));
        step.close = true;
    }

    fn open_thread(&mut self, step: &mut AppStep) {
        step.writes.push(format!("{}\n", json!({ "jsonrpc": "2.0", "method": "initialized" })).into_bytes());
        let s = &self.start;
        let mut p = json!({ "cwd": s.cwd, "approvalPolicy": "never" });
        if let Some(m) = &s.model {
            p["model"] = json!(m);
        }
        if s.full {
            p["sandbox"] = json!("danger-full-access");
        }
        if s.hook_trust {
            p["config"] = json!({ "bypass_hook_trust": true });
        }
        let method = match &s.resume {
            Some(id) => {
                p["threadId"] = json!(id);
                if let Some(t) = s.until.as_ref().filter(|_| s.fork) {
                    p["lastTurnId"] = json!(t);
                }
                if s.fork { "thread/fork" } else { "thread/resume" }
            }
            None => "thread/start",
        };
        self.send(step, Req::Thread, method, &p);
    }

    fn start_turn(&mut self, step: &mut AppStep) {
        let Some(thread) = self.thread.clone() else { return };
        let mut input = vec![json!({ "type": "text", "text": self.start.prompt })];
        input.extend(self.start.images.iter().map(|p| json!({ "type": "localImage", "path": p })));
        self.send(step, Req::Turn, "turn/start", &json!({ "threadId": thread, "input": input }));
    }

    /// One line the server printed.
    pub fn line(&mut self, raw: &str, step: &mut AppStep) {
        let Ok(m) = serde_json::from_str::<Value>(raw) else { return };
        let method = m["method"].as_str();
        match (method, m.get("id")) {
            // a request of the server's: Codex asks nothing of a never-approve run, but one asked is answered (turned
            // down), never left to hang the turn
            (Some(method), Some(id)) => {
                let body = match method {
                    "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => json!({ "decision": "decline" }),
                    "mcpServer/elicitation/request" => json!({ "action": "decline" }),
                    _ => {
                        let e = json!({ "code": -32601, "message": format!("wisp doesn't serve {method}") });
                        step.writes.push(format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "error": e })).into_bytes());
                        return;
                    }
                };
                step.writes.push(format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "result": body })).into_bytes());
            }
            (Some(method), None) => self.notification(method, &m["params"], step),
            (None, Some(id)) => self.response(id.as_u64(), &m, step),
            (None, None) => {}
        }
    }

    fn response(&mut self, id: Option<u64>, m: &Value, step: &mut AppStep) {
        let err = m["error"]["message"].as_str().map(str::to_owned).or_else(|| m.get("error").map(Value::to_string));
        if id == Some(0) {
            match err {
                Some(e) => self.fail(step, &format!("Codex didn't start its app server: {e}")),
                None => self.open_thread(step),
            }
            return;
        }
        let Some(what) = id.and_then(|i| self.pending.remove(&i)) else { return };
        match (what, err) {
            (Req::Thread, None) => {
                let Some(t) = m["result"]["thread"]["id"].as_str().map(str::to_owned) else {
                    return self.fail(step, "Codex opened no thread.");
                };
                step.lines.push(line(&json!({ "type": "thread.started", "thread_id": t })));
                self.thread = Some(t);
                self.start_turn(step);
            }
            (Req::Turn, None) => {
                self.turn = m["result"]["turn"]["id"].as_str().map(str::to_owned);
                if let (Some(thread), Some(turn)) = (&self.thread, &self.turn) {
                    step.lines.push(line(&json!({ "type": "thread.started", "thread_id": thread, "turn_id": turn })));
                }
            }
            (Req::Thread, Some(e)) => self.fail(step, &format!("Codex didn't open the thread: {e}")),
            (Req::Turn, Some(e)) => self.fail(step, &e),
            // turned down (its turn just ended): never echoed, so the runtime runs it as its own turn
            (Req::Steer(cid), Some(_)) => self.joins.retain(|(c, _)| *c != cid),
            (Req::Steer(_), None) => {}
        }
    }

    fn notification(&mut self, method: &str, p: &Value, step: &mut AppStep) {
        // another thread's (a subagent's) events are not this turn's
        if let (Some(mine), Some(theirs)) = (&self.thread, p["threadId"].as_str())
            && mine != theirs
        {
            return;
        }
        match method {
            // ADR-0221 §2: what the agent writes now; the whole message still comes with `item/completed`
            "item/agentMessage/delta" | "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                if let Some(d) = p["delta"].as_str().filter(|d| !d.is_empty()) {
                    step.deltas.push((d.to_owned(), method != "item/agentMessage/delta"));
                }
            }
            "item/started" | "item/completed" => {
                let item = &p["item"];
                if item["type"] == "userMessage" {
                    if method == "item/completed"
                        && let Some(cid) = item["clientId"].as_str()
                        && let Some(at) = self.joins.iter().position(|(c, _)| c == cid)
                    {
                        step.took.push(self.joins.remove(at).1);
                    }
                    return;
                }
                if let Some(i) = exec_item(item) {
                    let phase = if method == "item/started" { "item.started" } else { "item.completed" };
                    step.lines.push(line(&json!({ "type": phase, "item": i })));
                }
            }
            "turn/plan/updated" => {
                let items: Vec<Value> = p["plan"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|s| json!({ "text": s["step"], "completed": s["status"] == "completed" }))
                    .collect();
                step.lines.push(line(&json!({ "type": "item.updated", "item": { "type": "todo_list", "items": items } })));
            }
            "thread/tokenUsage/updated" => {
                let t = &p["tokenUsage"]["total"];
                self.usage = Some(json!({
                    "input_tokens": t["inputTokens"], "cached_input_tokens": t["cachedInputTokens"], "output_tokens": t["outputTokens"],
                }));
            }
            "error" => {
                if let Some(msg) = p["error"]["message"].as_str() {
                    step.lines.push(line(&json!({ "type": "error", "message": msg })));
                }
            }
            "turn/completed" => {
                let t = &p["turn"];
                if self.turn.as_deref().is_some_and(|mine| t["id"].as_str() != Some(mine)) {
                    return;
                }
                self.done = true;
                match t["status"].as_str() {
                    Some("failed") => {
                        let msg = t["error"]["message"].as_str().unwrap_or("The turn failed.");
                        step.lines.push(line(&json!({ "type": "turn.failed", "error": { "message": msg } })));
                    }
                    _ => step.lines.push(line(&json!({ "type": "turn.completed", "usage": self.usage.clone().unwrap_or(Value::Null) }))),
                }
                step.close = true;
            }
            _ => {}
        }
    }

    /// A follow-up for the turn under way, as a `turn/steer` (written now), or nothing when there is no turn to steer:
    /// not started yet, or over.
    pub fn join(&mut self, text: &str, step: &mut AppStep) {
        let (Some(thread), Some(turn)) = (self.thread.clone(), self.turn.clone()) else { return };
        if self.done {
            return;
        }
        self.sent += 1;
        let cid = format!("wisp-join-{}", self.sent);
        let p = json!({
            "threadId": thread, "expectedTurnId": turn, "clientUserMessageId": cid,
            "input": [{ "type": "text", "text": text }],
        });
        self.send(step, Req::Steer(cid.clone()), "turn/steer", &p);
        self.joins.push((cid, text.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn exec_flags_become_params_and_config_stays_on_the_command_line() {
        let exec = v(&[
            "exec",
            "--json",
            "--skip-git-repo-check",
            "-c",
            "developer_instructions=\"x\"",
            "--dangerously-bypass-approvals-and-sandbox",
            "--dangerously-bypass-hook-trust",
            "-m",
            "gpt-5",
            "-i",
            "/a.png",
            "--add-dir",
            "/d",
            "resume",
            "t-1",
        ]);
        let (args, s) = app_server(&exec, "hi", "/r");
        assert_eq!(args, v(&["app-server", "-c", "developer_instructions=\"x\""]));
        assert_eq!(
            s,
            AppStart {
                cwd: "/r".into(),
                prompt: "hi".into(),
                model: Some("gpt-5".into()),
                full: true,
                hook_trust: true,
                images: v(&["/a.png"]),
                resume: Some("t-1".into()),
                fork: false,
                until: None,
            }
        );
    }

    /// ADR-0221 §2: the prose and the thought as they're written (Codex 0.177's `item/agentMessage/delta`,
    /// `item/reasoning/summaryTextDelta`, `item/reasoning/textDelta`), this thread's only.
    #[test]
    fn deltas_are_live_pieces_of_this_threads_text() {
        let mut c = AppClient::new(AppStart::default());
        c.thread = Some("th1".into());
        let mut step = AppStep::default();
        for (method, delta, thread) in [
            ("item/reasoning/summaryTextDelta", "Checking the", "th1"),
            ("item/agentMessage/delta", "Done: it ", "th1"),
            ("item/agentMessage/delta", "works.", "th1"),
            ("item/agentMessage/delta", "a subagent's", "th2"),
            ("item/agentMessage/delta", "", "th1"),
        ] {
            let line = json!({ "jsonrpc": "2.0", "method": method, "params": { "threadId": thread, "turnId": "t", "itemId": "i", "delta": delta } });
            c.line(&line.to_string(), &mut step);
        }
        assert_eq!(step.deltas, [("Checking the".to_owned(), true), ("Done: it ".to_owned(), false), ("works.".to_owned(), false)]);
        assert!(step.lines.is_empty(), "a piece is not an exec line");
    }
}
