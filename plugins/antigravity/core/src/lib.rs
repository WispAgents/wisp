//! wisp.antigravity core (sans-IO): `agy --input-format stream-json --output-format stream-json`'s
//! parser (v1 adapters/antigravity.js: one init, step_update events, one result per turn), its tool
//! sentences, the argv and the stdin `user` event. agy takes no MCP server or system prompt by flag: wisp's MCP
//! servers go in a plugin of the run's own (`--add-dir` a folder holding `.agents/plugins/wisp/`, which agy loads as a
//! workspace plugin), and the protocol goes ahead of the first message.

// Docs quote agy's own JSON keys and PascalCase parameters as prose.
#![allow(clippy::doc_markdown)]

pub mod usage;

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};
pub use usage::usage_limits;
use wisp_harness_kit::js::{self, truthy};
use wisp_harness_kit::protocol::{ASK_TIMEOUT_MS, crew_tool_label, exit_text, wisp_tool_label};
use wisp_harness_kit::{
    Exit, HarnessEvent, IoStep, LineParser, Out, Re, RunPaths, Stats, Tool, ToolKind, TurnResult, clip, clip_value, json_line, rel_value,
};

/// Headless runs give up after --print-timeout (5m by default); wisp tasks routinely take longer.
pub const PRINT_TIMEOUT: &str = "24h";
static EDIT_TOOL: Re = Re::new(r"(?i)write|replace|edit|delete");
static PERMISSION: Re = Re::new(r"(?i)PERMISSION");
static EFFORT_SUFFIX: Re = Re::new(r"^(.+)-(low|medium|high|xhigh|max)$");
/// agy making its own folder (`~/.gemini/antigravity-cli`) at start, and the system's refusal.
static NO_FOLDER: Re = Re::new(r"mkdir (\S.*?): (operation not permitted|read-only file system|permission denied|Access is denied)");
/// agy's levels, lowest first: a folded model lists its own in this order.
const LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
static MODEL_LINE: Re = Re::new(r"^([\w.\-]+)(?:\t|\s{2,})\s*(.+)$");

pub fn args(mode: &str, model: &str, effort: &str, resume_id: Option<&str>, attachment_dirs: &[String]) -> Vec<String> {
    let mut a: Vec<String> =
        ["--input-format", "stream-json", "--output-format", "stream-json", "--print-timeout", PRINT_TIMEOUT].map(str::to_owned).to_vec();
    match mode {
        "plan" => a.extend(["--mode".into(), "plan".into()]),
        "auto" => a.push("--dangerously-skip-permissions".into()),
        _ => a.extend(["--mode".into(), "accept-edits".into()]),
    }
    if !model.is_empty() {
        a.extend(["--model".into(), model.into()]);
    }
    // a slug that holds its level takes no --effort: agy exits with "conflicts with --effort" (grid, 2026-11-24)
    if !effort.is_empty() && !effort_in_id(model) {
        a.extend(["--effort".into(), effort.into()]);
    }
    if let Some(r) = resume_id.filter(|r| !r.is_empty()) {
        a.extend(["--conversation".into(), r.into()]);
    }
    let mut seen = Vec::new();
    for d in attachment_dirs {
        if !seen.contains(d) {
            seen.push(d.clone());
            a.extend(["--add-dir".into(), d.clone()]);
        }
    }
    a
}

/// agy that couldn't make its own folder prints its log and a stack trace that say neither what is wrong nor what to do:
/// this says both. "operation not permitted" is macOS refusing the program (a sandbox wisp itself was started in, a locked
/// folder), not the folder's mode, which answers "permission denied". None: it stopped for something else.
fn cannot_write(stderr: &str) -> Option<String> {
    const FATAL: &str = "CLI failed to start";
    // agy goes on without its log file, so when it says why it stopped, only that line counts
    let fatal = stderr.lines().find(|l| l.contains(FATAL));
    let line = fatal.or_else(|| stderr.lines().find(|l| l.contains("creating log directory") || l.contains("create crash directory")))?;
    let found = NO_FOLDER.captures(line)?;
    let (path, why) = (found.get(1)?.as_str(), found.get(2)?.as_str());
    let todo = if matches!(why, "permission denied" | "Access is denied") {
        "Your user has no write access there: check who owns that folder, then send this again."
    } else {
        "The system blocks it, whatever the folder's permissions are. That happens when wisp was started inside another app's \
         sandbox, such as a coding agent's terminal: quit wisp, start it from the app or your own terminal, then send this \
         again. If it still fails, check that the folder isn't locked."
    };
    Some(format!("Antigravity couldn't start: it needs to write to its own folder and can't make {path} ({why}). {todo}"))
}

/// The run's own agy plugin, under its private folder (`{tmp}`): agy reads `.agents/plugins/<name>/` in every workspace
/// folder, and `--add-dir {tmp}` makes that folder one. agy has no per-run MCP flag (`--settings` refuses `mcpServers`)
/// and `agy mcp add` writes the user's global config, which every agy session reads, wisp's or not.
pub const PLUGIN_DIR: &str = ".agents/plugins/wisp";
/// agy names a plugin's server `<plugin>_<server>`: wisp's own is `wisp_wisp` in its stream (`call_mcp_tool`'s `ServerName`).
const PLUGIN_PREFIX: &str = "wisp_";

/// The plugin's manifest (agy skips a plugin folder without one).
pub fn plugin_json() -> String {
    json!({ "name": "wisp", "version": "1.0.0", "description": "wisp's tools for this run" }).to_string()
}

/// How long agy waits on one MCP call: `ask_user` waits on the human. agy's own default ends it after 3 minutes
/// ("context deadline exceeded": the agent carried on with no answer, agy 1.5.25).
const CALL_TIMEOUT_S: u64 = ASK_TIMEOUT_MS / 1000;

/// One MCP server as agy's `mcp_config.json` has it: a URL is `serverUrl` (+ headers), a command stdio.
fn server(srv: &Value) -> Value {
    if let Some(url) = srv["url"].as_str() {
        return json!({
            "serverUrl": url,
            "headers": srv.get("headers").filter(|h| h.is_object()).cloned().unwrap_or_else(|| json!({})),
            "timeoutSeconds": CALL_TIMEOUT_S,
        });
    }
    let mut o = Map::new();
    o.insert("timeoutSeconds".into(), json!(CALL_TIMEOUT_S));
    o.insert("command".into(), srv["command"].clone());
    o.insert("args".into(), srv.get("args").filter(|a| a.is_array()).cloned().unwrap_or_else(|| json!([])));
    if let Some(env) = srv.get("env").filter(|e| e.as_object().is_some_and(|o| !o.is_empty())) {
        o.insert("env".into(), env.clone());
    }
    Value::Object(o)
}

/// The plugin's `mcp_config.json`: the run's MCP servers (wisp's, a connector's, the browser) as agy has them.
pub fn mcp_config(m: &BTreeMap<String, Value>) -> String {
    let servers: Map<String, Value> = m.iter().map(|(k, v)| (k.clone(), server(v))).collect();
    json!({ "mcpServers": servers }).to_string()
}

/// A `call_mcp_tool` step in words: wisp's own tools as the other harnesses say them, any other `server · tool`.
pub fn describe_mcp(p: &Value) -> Tool {
    let full = js::str(&p["ServerName"]);
    let server = full.strip_prefix(PLUGIN_PREFIX).unwrap_or(&full);
    let tool = js::str(&p["ToolName"]);
    let args = &p["Arguments"];
    if server == "wisp" {
        match tool.as_str() {
            "ask_user" => return Tool::new(ToolKind::Wait, "Waiting for your answer"),
            "delegate" | "subagent_results" => return Tool::new(ToolKind::Agent, "Waiting on subagents"),
            _ => {}
        }
        if let Some(t) = wisp_tool_label(&tool, args).or_else(|| crew_tool_label(&tool, args)) {
            return t;
        }
    }
    Tool::new(ToolKind::Tool, format!("Using {server} · {tool}"))
}

/// The prompt as agy's one stdin `user` event.
pub fn stdin_event(content: &str) -> String {
    format!("{}\n", json!({ "event": "user", "message": { "content": content } }))
}

/// Whether `model`'s slug holds its thinking level (`gemini-3-flash-high`, a pick saved before models were folded):
/// it takes no `--effort`.
#[must_use]
pub fn effort_in_id(model: &str) -> bool {
    EFFORT_SUFFIX.is_match(model)
}

/// One model of `agy models`, its levels folded in: `efforts` is the levels agy lists for it, lowest first (empty: none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgyModel {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
}

/// `agy models`: "slug<TAB>Label" (or space-padded) lines, one per model and level (`gemini-4-neon-high`, "Gemini 4
/// Neon (High)"). The levels of one model fold into one row (`gemini-4-neon`, "Gemini 4 Neon", low…xhigh) so the
/// picker reads model + level like every other harness; the launch passes them as `--model` + `--effort` and agy joins
/// them (it refuses a level that model lacks). A slug without a level (`gemini-pro-orchestrator`) takes none.
pub fn list_models(out: &str) -> Vec<AgyModel> {
    let mut models: Vec<AgyModel> = Vec::new();
    for l in out.lines() {
        let Some(c) = MODEL_LINE.captures(js::trim(l)) else { continue };
        let (Some(slug), label) = (c.get(1).map(|m| m.as_str()), js::trim(c.get(2).map_or("", |m| m.as_str()))) else { continue };
        let level = EFFORT_SUFFIX.captures(slug).and_then(|e| Some((e.get(1)?.as_str(), e.get(2)?.as_str())));
        let (id, label, level) = match level {
            Some((base, lv)) => (base, strip_level(label, lv), Some(lv)),
            None => (slug, label.to_owned(), None),
        };
        let at = models.iter().position(|m| m.id == id).unwrap_or_else(|| {
            models.push(AgyModel { id: id.to_owned(), label, efforts: Vec::new() });
            models.len() - 1
        });
        if let (Some(lv), Some(m)) = (level, models.get_mut(at))
            && !m.efforts.iter().any(|e| e == lv)
        {
            m.efforts.push(lv.to_owned());
        }
    }
    for m in &mut models {
        m.efforts.sort_by_key(|e| LEVELS.iter().position(|l| l == e));
    }
    models
}

/// "Gemini 4 Neon (High)" → "Gemini 4 Neon": the level's own parenthesis only.
fn strip_level(label: &str, level: &str) -> String {
    label
        .strip_suffix(')')
        .and_then(|l| l.rsplit_once(" ("))
        .filter(|(_, lv)| lv.eq_ignore_ascii_case(level))
        .map_or_else(|| label.to_owned(), |(base, _)| base.to_owned())
}

/// Tool parameters are PascalCase (TargetFile, AbsolutePath, CommandLine, …).
fn file_of(p: &Value) -> Option<&Value> {
    ["TargetFile", "AbsolutePath", "FilePath", "File", "Path", "path", "file_path"]
        .into_iter()
        .map(|k| &p[k])
        .find(|v| !v.is_null() && v.as_str() != Some(""))
}

#[allow(clippy::many_single_char_names)] // v1 describeTool's own names
pub fn describe_tool(name: &str, p: &Value, paths: &RunPaths) -> Tool {
    let f = file_of(p).map_or_else(String::new, |v| rel_value(v, paths));
    let n = name.to_lowercase();
    let t = |k: ToolKind, l: String| Tool::new(k, l);
    if n == "call_mcp_tool" {
        return describe_mcp(p);
    }
    if n == "run_command" {
        let (label, title) = wisp_harness_kit::run_label(&js::str(&p["CommandLine"]), paths, None);
        let mut x = t(ToolKind::Run, label);
        x.title = title; // the whole one, when the label was cut (v1 #780)
        if !p["CommandLine"].is_null() {
            x.detail = Some(js::string(&p["CommandLine"]));
        }
        return x;
    }
    if EDIT_TOOL.is_match(&n) && !f.is_empty() {
        return t(ToolKind::Edit, format!("{} {f}", if n.contains("delete") { "Deleting" } else { "Editing" })).file(f);
    }
    if (n.starts_with("view_") || n == "read_file" || n == "read") && !f.is_empty() {
        return t(ToolKind::Read, format!("Reading {f}")).file(f);
    }
    let or = |a: &str, b: &str| js::or(&p[a], &p[b]).clone();
    if n == "list_dir" {
        let d = rel_value(&p["DirectoryPath"], paths);
        return t(ToolKind::Search, format!("Listing {}", if d.is_empty() { "." } else { &d }));
    }
    if n == "find_by_name" {
        return t(ToolKind::Search, format!("Finding {}", clip_value(&p["Pattern"], 50)));
    }
    if n.contains("grep") {
        return t(ToolKind::Search, format!("Searching for “{}”", clip_value(&or("Query", "Pattern"), 40)));
    }
    if n.contains("codesearch") || n.contains("code_search") || n.contains("codebase") {
        return t(ToolKind::Search, format!("Searching the codebase: {}", clip_value(&or("Query", "query"), 50)));
    }
    if n.contains("search_web") || n.contains("web_search") {
        return t(ToolKind::Web, format!("Searching the web: {}", clip_value(&or("query", "Query"), 50)));
    }
    if n.contains("url") || n.contains("fetch") {
        return t(ToolKind::Web, format!("Reading {}", clip_value(&or("Url", "url"), 60)));
    }
    if n.contains("browser") {
        let task = or("Task", "TaskName");
        return t(ToolKind::Web, format!("Browsing: {}", if truthy(&task) { clip_value(&task, 60) } else { "browser".into() }));
    }
    if n.contains("task_boundary") || n.contains("todo") {
        let s = or("TaskStatus", "TaskName");
        return t(ToolKind::Plan, if truthy(&s) { clip_value(&s, 80) } else { "Planning".into() });
    }
    t(ToolKind::Tool, format!("Using {}", n.replace('_', " ")))
}

#[derive(Debug, Default)]
pub struct AgyParser {
    paths: RunPaths,
    text: HashMap<String, String>,
    shown: HashSet<String>,
    saw_result: bool,
    session: Option<String>,
    /// the user messages agy read (`user_input` steps): the first is the prompt
    inputs: usize,
}

impl AgyParser {
    pub fn new(paths: RunPaths) -> Self {
        Self { paths, ..Self::default() }
    }

    fn session_from(&mut self, id: &Value, out: &mut Vec<Out>) {
        if let Some(id) = id.as_str().filter(|s| !s.is_empty())
            && self.session.as_deref() != Some(id)
        {
            self.session = Some(id.to_owned());
            out.push(HarnessEvent::session(id).into());
        }
    }

    fn step(&mut self, s: &Value, out: &mut Vec<Out>) {
        self.session_from(&s["conversation_id"], out);
        let done = s["state"] == "DONE";
        let idx = js::string(&s["step_index"]);
        // ADR-0217: a message agy read after the prompt is a follow-up written to its open input (it reads one once its
        // turn is answered, and runs it as the next): its step names no text, so the echo is the oldest one sent
        if s["step_type"] == "user_input" && done {
            self.inputs += 1;
            if self.inputs > 1 {
                out.push(HarnessEvent::UserMessage { text: String::new() }.into());
            }
            return;
        }
        if s["step_type"] == "agent_response" {
            let t = self.text.entry(idx).or_default();
            let piece = js::str(&s["text_delta"]);
            t.push_str(&piece);
            // ADR-0221 §2: shown as it comes; the whole message is said when its step is done
            if !piece.is_empty() {
                out.push(HarnessEvent::Delta { text: piece, thinking: false }.into());
            }
            if done && js::has_text(t) {
                out.push(HarnessEvent::text(t.clone()).into());
            }
            return;
        }
        if truthy(&s["subagent_info"]) && !self.shown.contains(&idx) {
            self.shown.insert(idx);
            let sub = &s["subagent_info"]["subagents"][0];
            let who = if sub.is_object() { format!(" to {}", js::string(js::or(&sub["role"], &sub["type_name"]))) } else { String::new() };
            out.push(HarnessEvent::Tool(Tool::new(ToolKind::Agent, format!("Delegating{who}"))).into());
            return;
        }
        if s["step_type"] != "tool" {
            return;
        }
        let info = &s["tool_info"];
        let name = js::str(js::or(&s["tool_name"], &info["name"]));
        if name.is_empty() {
            return;
        }
        let empty = Value::Object(Map::new());
        let params = if info["parameters"].is_object() { &info["parameters"] } else { &empty };
        let file = file_of(params).map(|v| rel_value(v, &self.paths)).filter(|f| !f.is_empty());
        let editing = file.is_some() && EDIT_TOOL.is_match(&name);
        // announce once the arguments are known: on ACTIVE if it carries them, else on DONE
        let has_args = params.as_object().is_some_and(|o| !o.is_empty());
        if !self.shown.contains(&idx) && (done || has_args) {
            self.shown.insert(idx.clone());
            if editing
                && !done
                && let Some(f) = &file
            {
                out.push(Out::Io(IoStep::Remember { file: f.clone() }));
            }
            out.push(HarnessEvent::Tool(describe_tool(&name, params, &self.paths)).into());
        }
        if !done {
            return;
        }
        if truthy(&info["error"]) {
            let e = &info["error"];
            let why = [&e["message"], &e["type"]].into_iter().find(|v| truthy(v)).map_or_else(|| "failed".to_owned(), js::string);
            out.push(HarnessEvent::ToolError { name: Some(name.clone()), text: clip(&why, 400), id: None }.into());
            if PERMISSION.is_match(&js::str(&e["type"])) {
                let d = [&params["CommandLine"]]
                    .into_iter()
                    .find(|v| !v.is_null())
                    .cloned()
                    .or_else(|| file_of(params).cloned())
                    .or_else(|| Some(params["Url"].clone()).filter(|v| !v.is_null()));
                out.push(HarnessEvent::Blocked { tool: name, detail: d.map_or_else(String::new, |v| js::string(&v)), rule: None }.into());
            }
        } else if editing && let Some(f) = file {
            out.push(Out::Io(IoStep::Changed { file: f }));
        }
    }
}

impl LineParser for AgyParser {
    fn line(&mut self, line: &str, _now_ms: i64, out: &mut Vec<Out>) {
        let Some(msg) = json_line(line) else { return };
        match js::str_ref(&msg["event"]) {
            "init" => self.session_from(&msg["conversation_id"], out),
            "step_update" => {
                let s = if msg["step_update"].is_object() { msg["step_update"].clone() } else { json!({}) };
                self.step(&s, out);
            }
            "result" => {
                let r = &msg["result"];
                self.session_from(&r["conversation_id"], out);
                self.saw_result = true;
                let ok = r["status"] == "SUCCESS";
                let text = if ok {
                    js::str(&r["response"])
                } else {
                    [&r["error"], &r["response"]]
                        .into_iter()
                        .find(|v| truthy(v))
                        .map_or_else(|| format!("Antigravity ended with status {}", js::string(&r["status"])), js::string)
                };
                let mut stats = Map::new();
                if let Some(s) = r["duration_seconds"].as_f64() {
                    stats.insert("durationMs".into(), js::json_num((s * 1000.0).round()));
                }
                for (k, v) in [("inputTokens", &r["usage"]["input_tokens"]), ("outputTokens", &r["usage"]["output_tokens"])] {
                    if !v.is_null() {
                        stats.insert(k.into(), v.clone());
                    }
                }
                if r["usage"]["cache_read_tokens"].as_f64().is_some_and(|n| n > 0.0) {
                    stats.insert("cacheReadTokens".into(), r["usage"]["cache_read_tokens"].clone());
                }
                let stats: Option<Box<Stats>> = serde_json::from_value(Value::Object(stats)).ok().map(Box::new);
                out.push(HarnessEvent::Result(TurnResult { text, is_error: !ok, stats, ..TurnResult::default() }).into());
            }
            _ => {}
        }
    }

    fn close(&mut self, exit: &Exit, _now_ms: i64, out: &mut Vec<Out>) {
        if self.saw_result {
            return;
        }
        let text = if exit.stderr.is_empty() {
            exit_text("agy", exit.code, exit.signal.as_deref())
        } else {
            cannot_write(&exit.stderr).unwrap_or_else(|| exit.stderr.clone())
        };
        out.push(HarnessEvent::Result(TurnResult { stopped: Some(exit.stopped), ..TurnResult::error(text) }).into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_words_and_models() {
        for p in [&EDIT_TOOL, &PERMISSION, &EFFORT_SUFFIX, &MODEL_LINE] {
            assert!(p.compiles(), "{}", p.pattern());
        }
        let p = RunPaths::same("/w");
        assert_eq!(describe_tool("grep_search", &json!({ "Query": "add" }), &p).label, "Searching for “add”");
        assert_eq!(describe_tool("write_to_file", &json!({ "TargetFile": "/w/a.js" }), &p).label, "Editing a.js");
        let read = describe_tool("read_file", &json!({ "Path": "/w/src/a.ts" }), &p);
        assert_eq!(read.kind, ToolKind::Read);
        assert_eq!(read.label, "Reading src/a.ts");
        assert_eq!(read.file.as_deref(), Some("src/a.ts"));
        assert_eq!(describe_tool("read_url_content", &json!({ "Url": "https://x.dev" }), &p).label, "Reading https://x.dev");
        // v1 adapters.test.js "antigravity: detect lists agy models"
        let m = list_models("Fetching models…\ngemini-3-pro-high\tGemini 3 Pro (High)\nclaude-sonnet-4-5   Claude Sonnet 4.5\n");
        let lv = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            m,
            [
                AgyModel { id: "gemini-3-pro".into(), label: "Gemini 3 Pro".into(), efforts: lv(&["high"]) },
                AgyModel { id: "claude-sonnet-4-5".into(), label: "Claude Sonnet 4.5".into(), efforts: vec![] }
            ]
        );
        assert_eq!(stdin_event("hi"), "{\"event\":\"user\",\"message\":{\"content\":\"hi\"}}\n");
    }

    /// agy has no per-run MCP flag: wisp's servers go in a plugin's `mcp_config.json`, in agy's own shape (an http server
    /// is `serverUrl` + headers, a stdio one command/args/env), or agy skips them and the agent has no `delegate`.
    #[test]
    fn the_runs_mcp_servers_are_a_plugin_in_agys_shape() {
        let mut m = BTreeMap::new();
        m.insert(
            "wisp".to_owned(),
            json!({ "type": "http", "url": "http://127.0.0.1:1/api/mcp", "headers": { "x-wisp-token": "t", "x-wisp-session": "s1" } }),
        );
        m.insert("docs".to_owned(), json!({ "type": "stdio", "command": "docs-mcp", "args": ["--x"], "env": { "K": "v" } }));
        m.insert("bare".to_owned(), json!({ "command": "bare-mcp" }));
        let c: Value = serde_json::from_str(&mcp_config(&m)).unwrap();
        assert_eq!(
            c["mcpServers"]["wisp"],
            json!({ "serverUrl": "http://127.0.0.1:1/api/mcp", "headers": { "x-wisp-token": "t", "x-wisp-session": "s1" }, "timeoutSeconds": 604_800 })
        );
        assert_eq!(
            c["mcpServers"]["docs"],
            json!({ "command": "docs-mcp", "args": ["--x"], "env": { "K": "v" }, "timeoutSeconds": 604_800 })
        );
        assert_eq!(c["mcpServers"]["bare"], json!({ "command": "bare-mcp", "args": [], "timeoutSeconds": 604_800 }));
        let p: Value = serde_json::from_str(&plugin_json()).unwrap();
        assert_eq!(p["name"], "wisp", "the folder's name: agy calls its servers wisp_<server>");
    }

    /// What agy's stream says for an MCP call (recorded from agy 1.5.25: `call_mcp_tool`, `ServerName` `wisp_wisp`).
    #[test]
    fn mcp_calls_in_words() {
        let p = RunPaths::same("/w");
        let call = |server: &str, tool: &str, args: Value| {
            describe_tool("call_mcp_tool", &json!({ "ServerName": server, "ToolName": tool, "Arguments": args }), &p)
        };
        let ask = call("wisp_wisp", "ask_user", json!({ "question": "?" }));
        assert_eq!((ask.kind, ask.label.as_str()), (ToolKind::Wait, "Waiting for your answer"));
        assert_eq!(call("wisp_wisp", "delegate", json!({})).kind, ToolKind::Agent);
        assert_eq!(call("wisp_wisp", "wisp_blocks", json!({ "types": ["app"] })).label, "Reading block formats");
        assert_eq!(call("wisp_docs", "search", json!({})).label, "Using docs · search");
    }

    /// What a run that ends without a result says, from its stderr.
    fn ends_with(stderr: &str) -> String {
        let mut out = Vec::new();
        AgyParser::new(RunPaths::same("/w")).close(&Exit { code: Some(1), stderr: stderr.into(), ..Exit::default() }, 0, &mut out);
        match out.pop() {
            Some(Out::Event(HarnessEvent::Result(r))) if r.is_error => r.text,
            o => format!("not an error result: {o:?}"),
        }
    }

    #[test]
    fn a_folder_agy_cannot_write_says_what_to_do_not_its_log() {
        // agy 1.6.4 run where writes to ~/.gemini are refused by a macOS sandbox (2026-12-24)
        let log = |why: &str| {
            format!(
                "ERROR: logging before google.Init: E1224 13:56:11.907994       1 main.go:903] Failed to redirect output for CLI: \
                 creating log file: creating log directory: mkdir /Users/me/.gemini/antigravity-cli: {why}\n\
                 I1224 13:56:11.909811      21 server.go:4119] Starting language server process with pid 8053\n\
                 E1224 13:56:11.911190      21 server.go:3749] Failed to initialize crash reporter: failed to create crash directory: \
                 mkdir /Users/me/.gemini/antigravity-cli: {why}"
            )
        };
        let fatal = |why: &str| {
            format!(
                "{}\nE1224 13:56:11.911792      21 main.go:1134] CLI failed to start - {why}\n(1) attached stack trace",
                log("operation not permitted")
            )
        };

        for stderr in [log("operation not permitted"), fatal("mkdir /Users/me/.gemini/antigravity-cli: operation not permitted")] {
            let said = ends_with(&stderr);
            assert!(said.starts_with("Antigravity couldn't start") && said.contains("/Users/me/.gemini/antigravity-cli"), "{said}");
            assert!(said.contains("sandbox") && !said.contains("main.go") && !said.contains("stack trace"), "{said}");
        }
        // the folder's own permissions are another cause, with another way out
        let mode = ends_with(&log("permission denied"));
        assert!(mode.contains("who owns that folder") && !mode.contains("sandbox"), "{mode}");
        // stopped for something else: its own words, whatever its log file did
        let other = fatal("listen tcp 127.0.0.1:0: address in use");
        assert_eq!(ends_with(&other), other);
    }

    #[test]
    fn a_model_whose_id_holds_its_level_gets_no_effort_flag() {
        // grid 2026-11-24: `--model gemini-3.8-flash-high --effort max` made agy exit with "conflicts with --effort"
        let has = |a: &[String], f: &str| a.iter().any(|x| x == f);
        let baked = args("auto", "gemini-3.8-flash-high", "max", None, &[]);
        assert!(has(&baked, "gemini-3.8-flash-high") && !has(&baked, "--effort"), "{baked:?}");
        let plain = args("auto", "claude-sonnet-4-5", "high", None, &[]);
        assert!(plain.windows(2).any(|w| w[0] == "--effort" && w[1] == "high"), "{plain:?}");
        // the Default (no model) keeps the picked level
        assert!(args("auto", "", "low", None, &[]).windows(2).any(|w| w[0] == "--effort" && w[1] == "low"));
        assert!(effort_in_id("gemini-3-pro-low") && effort_in_id("gemini-3-flash-medium") && effort_in_id("gemini-4-neon-xhigh"));
        // a saved xhigh slug took --effort too and agy refused it
        assert!(!has(&args("auto", "gemini-4-neon-xhigh", "high", None, &[]), "--effort"));
        // a folded model: agy joins --model and --effort itself
        let folded = args("auto", "gemini-4-neon", "xhigh", None, &[]);
        assert!(folded.windows(4).any(|w| w == ["--model", "gemini-4-neon", "--effort", "xhigh"]), "{folded:?}");
        assert!(!effort_in_id("gemini-3-pro") && !effort_in_id("gemini-3-pro-xhighway") && !effort_in_id(""));
    }

    #[test]
    fn agy_models_fold_one_row_per_model_with_its_own_levels() {
        // `agy models` 2026-11-26: one slug per model and level, in no order; the orchestrators have no level
        let out = "Fetching available models...\n\
            gemini-4-neon-high\tGemini 4 Neon (High)\n\
            gemini-4-neon-xhigh\tGemini 4 Neon (XHigh)\n\
            gemini-4-neon-medium\tGemini 4 Neon (Medium)\n\
            gemini-4-neon-low\tGemini 4 Neon (Low)\n\
            gemini-4-carbon-medium\tGemini 4 Carbon (Medium)\n\
            gemini-4-carbon-high\tGemini 4 Carbon (High)\n\
            gemini-4-carbon-low\tGemini 4 Carbon (Low)\n\
            gemini-pro-orchestrator-neon\tOrchestrator (Neon)\n\
            gemini-pro-orchestrator\tOrchestrator (Carbon)\n\
            claude-opus-5-5-low\tClaude Opus 5.5 (Low)\n\
            claude-opus-5-5-high\tClaude Opus 5.5 (High)\n\
            gpt-oss-120b-medium\tGPT-OSS 120B (Medium)\n";
        let got: Vec<(String, String, String)> = list_models(out).into_iter().map(|m| (m.id, m.label, m.efforts.join(","))).collect();
        let want = [
            ("gemini-4-neon", "Gemini 4 Neon", "low,medium,high,xhigh"),
            ("gemini-4-carbon", "Gemini 4 Carbon", "low,medium,high"),
            ("gemini-pro-orchestrator-neon", "Orchestrator (Neon)", ""),
            ("gemini-pro-orchestrator", "Orchestrator (Carbon)", ""),
            ("claude-opus-5-5", "Claude Opus 5.5", "low,high"),
            ("gpt-oss-120b", "GPT-OSS 120B", "medium"),
        ]
        .map(|(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned()));
        assert_eq!(got, want);
        // a label without the level's parenthesis stays whole
        assert_eq!(list_models("x-high\tX")[0].label, "X");
        assert_eq!(strip_level("Orchestrator (Neon)", "high"), "Orchestrator (Neon)");
    }

    #[test]
    fn text_is_the_steps_deltas() {
        let mut p = AgyParser::new(RunPaths::same("/w"));
        let mut out = Vec::new();
        p.line(
            r#"{"event":"step_update","step_update":{"step_index":4,"state":"ACTIVE","step_type":"agent_response","text_delta":"Fixed "}}"#,
            0,
            &mut out,
        );
        assert_eq!(out, vec![Out::Event(HarnessEvent::Delta { text: "Fixed ".into(), thinking: false })], "a live piece, nothing kept yet");
        p.line(
            r#"{"event":"step_update","step_update":{"step_index":4,"state":"DONE","step_type":"agent_response","text_delta":"it."}}"#,
            1,
            &mut out,
        );
        assert!(matches!(out.last(), Some(Out::Event(HarnessEvent::Text { text })) if text == "Fixed it."));
    }

    #[test]
    fn cache_read_tokens_reported_when_nonzero_and_omitted_when_zero() {
        let mut p = AgyParser::new(RunPaths::same("/w"));
        let mut out = Vec::new();
        p.line(
            r#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"ok","duration_seconds":1.2,"usage":{"input_tokens":100,"output_tokens":20,"cache_read_tokens":60}}}"#,
            0,
            &mut out,
        );
        let Some(Out::Event(HarnessEvent::Result(r))) = out.last() else { panic!("expected result") };
        let st = r.stats.as_ref().expect("stats");
        assert_eq!(st.input_tokens, Some(json!(100)));
        assert_eq!(st.output_tokens, Some(json!(20)));
        assert_eq!(st.cache_read_tokens, Some(json!(60)));

        let mut p0 = AgyParser::new(RunPaths::same("/w"));
        let mut out0 = Vec::new();
        p0.line(
            r#"{"event":"result","result":{"conversation_id":"c2","status":"SUCCESS","response":"ok","usage":{"input_tokens":10,"output_tokens":5,"cache_read_tokens":0}}}"#,
            0,
            &mut out0,
        );
        let Some(Out::Event(HarnessEvent::Result(r0))) = out0.last() else { panic!("expected result") };
        assert_eq!(r0.stats.as_ref().and_then(|s| s.cache_read_tokens.as_ref()), None);
    }
}
