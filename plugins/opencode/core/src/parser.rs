//! `opencode run --format json`'s events as wisp events (v1 opencode.js `onJson`, `onStderr`,
//! `onClose`). opencode reports a tool once it ran, output and all. `run` answers every permission
//! prompt itself and says so on stderr ("permission requested: bash (npm publish); auto-rejecting"):
//! those become `blocked`. Rate-limited, it retries and prints nothing: once its error log has said so
//! for the grace, the parser asks for a stop (checked on each input: the parser has no timer).
//!
//! Its context full, opencode compacts: a step that writes a summary, then a prompt of its own ("Continue if you have
//! next steps…"). Neither is the agent's answer, so neither is shown. It does that after a finished answer too, and
//! when the instructions and tools alone fill the window, after every one, for good: a run that had answered is stopped
//! there, its answer kept (ADR-0249).

use serde_json::{Map, Value, json};
use wisp_harness_kit::js::{self, truthy};
use wisp_harness_kit::protocol::exit_text;
use wisp_harness_kit::{Change, Edit, Exit, HarnessEvent, IoStep, LineParser, Out, Re, RunPaths, Stats, TurnResult, json_line, rel_value};

use crate::describe::describe_tool;

pub const RATE_LIMIT_GRACE_MS: i64 = 60_000;

static RATE_LIMITED: Re = Re::new(r"(?i)Rate limit exceeded|Too Many Requests|status(?:Code)?[=: ]+429\b");
/// An answer no retry changes: the model's free use or the account's quota is spent. opencode logs it and goes quiet
/// (with `--log-level ERROR` nothing follows), so the run waited for good: a hub's triage job sat "running" for hours.
static SPENT: Re = Re::new(r"(?i)Free usage limit reached|insufficient_quota|exceeded your current quota|credit balance is too low");
static REJECTED: Re = Re::new(r"permission requested: ([\w.-]+) \((.*?)\); auto-rejecting");
static ANSI: Re = Re::new(r"\x1b\[[0-9;]*m");
static LOGGED: Re = Re::new(r#"error\.error="((?:[^"\\]|\\.)*)""#);
static PATCH_PATH: Re = Re::new(r"(?m)^\*\*\* (?:Add|Update|Delete) File: (.+)$");

#[derive(Debug, Clone)]
pub struct OpencodeOptions {
    pub paths: RunPaths,
    /// the model, for the rate-limit message
    pub model: String,
    pub rate_limit_grace_ms: i64,
}

impl Default for OpencodeOptions {
    fn default() -> Self {
        Self { paths: RunPaths::default(), model: String::new(), rate_limit_grace_ms: RATE_LIMIT_GRACE_MS }
    }
}

#[derive(Debug)]
pub struct OpencodeParser {
    o: OpencodeOptions,
    session: Option<String>,
    /// the messageID of the latest assistant text (`Some(Null)`: one without an id)
    last_msg: Option<Value>,
    text: Vec<String>,
    error: Option<String>,
    tokens: (f64, f64),
    cache: (f64, f64),
    cost: f64,
    limit_at: Option<i64>,
    limited: bool,
    /// the model said its use is spent (`SPENT`): stopped at once, ended with its words
    spent: Option<String>,
    started: Option<i64>,
    /// steps in a row that ended with `stop`: the answer, then (its context full) the compaction's summary
    stops: u32,
    /// texts that may be a compaction's summary, until what follows says so
    held: Vec<Value>,
    /// it had answered when opencode asked itself to go on: stopped there, a turn that went well
    answered: bool,
}

/// How opencode's compaction prompt has the model open its summary.
const SUMMARY: &str = "## Objective";

impl OpencodeParser {
    pub fn new(o: OpencodeOptions) -> Self {
        Self {
            o,
            session: None,
            last_msg: None,
            text: Vec::new(),
            error: None,
            tokens: (0.0, 0.0),
            cache: (0.0, 0.0),
            cost: 0.0,
            limit_at: None,
            limited: false,
            spent: None,
            started: None,
            stops: 0,
            held: Vec::new(),
            answered: false,
        }
    }

    fn say(&mut self, part: &Value, out: &mut Vec<Out>) {
        let text = js::str(&part["text"]);
        if self.last_msg.as_ref() != Some(&part["messageID"]) {
            self.last_msg = Some(part["messageID"].clone());
            self.text.clear();
        }
        self.text.push(text.clone());
        out.push(HarnessEvent::text(text).into());
    }

    /// No compaction followed: what was held is the agent's after all.
    fn release(&mut self, out: &mut Vec<Out>) {
        for part in std::mem::take(&mut self.held) {
            self.say(&part, out);
        }
    }

    /// opencode's own "Continue if you have next steps…". One `stop` before it is the summary's: compacted mid-work, the
    /// agent goes on. Two are an answer's and the summary's: nothing is left to do.
    fn compacted(&mut self, out: &mut Vec<Out>) {
        self.held.clear();
        if self.stops >= 2 {
            self.answered = true;
            out.push(Out::Stop);
        }
        self.stops = 0;
    }

    fn tick(&mut self, now: i64, out: &mut Vec<Out>) {
        self.started.get_or_insert(now);
        if let Some(at) = self.limit_at
            && !self.limited
            && now - at >= self.o.rate_limit_grace_ms
        {
            self.limited = true;
            out.push(Out::Stop);
        }
    }

    fn duration(&self, now: i64) -> Value {
        #[allow(clippy::cast_precision_loss)] // a turn is far shorter than 2^53 ms
        js::json_num((now - self.started.unwrap_or(now)) as f64)
    }

    fn tool_use(&self, part: &Value, out: &mut Vec<Out>) {
        let state = &part["state"];
        let input = if truthy(&state["input"]) { &state["input"] } else { &Value::Null };
        let empty = json!({});
        let input = if input.is_null() { &empty } else { input };
        let tool = js::str(&part["tool"]);
        let id = js::str(&part["callID"]);
        if tool == "execute" && self.script(&id, state, out) {
            return;
        }
        let mut t = describe_tool(&tool, input, &self.o.paths);
        t.id = Some(id.clone());
        let failed = state["status"] == "error";
        if !failed && let Some(o) = state["output"].as_str() {
            t.output = Some(o.to_owned());
        }
        out.push(HarnessEvent::Tool(t).into());
        if failed {
            // whole: the runtime keeps its start and end (`clip_output`), and the end is what says why it failed
            let why = js::or(&state["error"], &state["output"]);
            out.push(HarnessEvent::ToolError { id: Some(id), name: Some(tool), text: js::str(why) }.into());
            return;
        }
        let meta = if truthy(&state["metadata"]) { &state["metadata"] } else { &empty };
        self.changes(&tool, input, meta, out);
        out.push(HarnessEvent::ToolOutput { id, text: String::new() }.into()); // the call is over
    }

    /// Code mode's `execute` (ADR-0249): one row per MCP tool its script called, as if each was called by itself. What the
    /// script returned goes with the last. False when it called none.
    fn script(&self, id: &str, state: &Value, out: &mut Vec<Out>) -> bool {
        let calls = js::arr(&state["metadata"]["toolCalls"]);
        let empty = json!({});
        for (i, c) in calls.iter().enumerate() {
            let name = js::str(&c["tool"]).replace('.', "_");
            let id = format!("{id}/{i}");
            let last = i + 1 == calls.len();
            let mut t = describe_tool(&name, if c["input"].is_object() { &c["input"] } else { &empty }, &self.o.paths);
            t.id = Some(id.clone());
            if last && let Some(o) = state["output"].as_str() {
                t.output = Some(o.to_owned());
            }
            out.push(HarnessEvent::Tool(t).into());
            let whole = last && state["status"] == "error";
            out.push(if whole || c["status"] == "error" {
                let text = if whole { js::str(js::or(&state["error"], &state["output"])) } else { "The call failed.".to_owned() };
                HarnessEvent::ToolError { id: Some(id), name: Some(name), text }.into()
            } else {
                HarnessEvent::ToolOutput { id, text: String::new() }.into()
            });
        }
        !calls.is_empty()
    }

    /// v1 `captureChanges`: edits carry old/new strings; anything else is diffed by the tracker.
    fn changes(&self, tool: &str, input: &Value, meta: &Value, out: &mut Vec<Out>) {
        let file_v = js::or(&input["filePath"], &input["path"]);
        let file = rel_value(file_v, &self.o.paths);
        let before = if input["oldString"].is_null() { &input["old_string"] } else { &input["oldString"] };
        if tool == "edit" && !file.is_empty() && before.is_string() {
            out.push(Out::Io(IoStep::Sync { file: file.clone() })); // keep the tracker current for later writes
            let after_v = if input["newString"].is_null() { &input["new_string"] } else { &input["newString"] };
            let after = after_v.as_str().map_or_else(|| if after_v.is_null() { String::new() } else { js::string(after_v) }, str::to_owned);
            out.push(
                HarnessEvent::Change(Change {
                    file,
                    op: "edit".into(),
                    edits: vec![Edit { before: js::str(before), after }],
                    early: None,
                    before_file: None,
                })
                .into(),
            );
            return;
        }
        let mut paths: Vec<String> = Vec::new();
        if matches!(tool, "write" | "edit" | "multiedit") && !file.is_empty() {
            paths.push(file);
        } else if matches!(tool, "patch" | "apply_patch") {
            let listed = js::arr(&meta["files"]).iter().filter_map(|x| {
                if let Some(s) = x.as_str() { Some(s.to_owned()) } else { js::or(&x["filePath"], &x["file"]).as_str().map(str::to_owned) }
            });
            let text = js::str(js::or(&input["patchText"], &input["patch"]));
            let named = PATCH_PATH
                .get()
                .map(|re| re.captures_iter(&text).filter_map(|c| c.get(1).map(|m| js::trim(m.as_str()).to_owned())).collect::<Vec<_>>())
                .unwrap_or_default();
            for p in listed.chain(named) {
                if !paths.contains(&p) {
                    paths.push(p);
                }
            }
            paths = paths.iter().map(|p| rel_value(&Value::String(p.clone()), &self.o.paths)).collect();
        }
        for file in paths {
            out.push(Out::Io(IoStep::Changed { file }));
        }
    }
}

impl LineParser for OpencodeParser {
    fn line(&mut self, line: &str, now_ms: i64, out: &mut Vec<Out>) {
        self.tick(now_ms, out);
        let Some(msg) = json_line(line) else { return };
        // anything coming through means a retry got an answer
        if msg["type"] != "error" {
            self.limit_at = None;
        }
        if let Some(sid) = msg["sessionID"].as_str().filter(|s| !s.is_empty())
            && self.session.as_deref() != Some(sid)
        {
            self.session = Some(sid.to_owned());
            out.push(HarnessEvent::session(sid).into());
        }
        let part = &msg["part"];
        let kind = js::str_ref(&msg["type"]);
        // stopped at its answer: what the CLI still prints is the next lap's, its tokens spent all the same
        if self.answered && kind != "step_finish" {
            return;
        }
        if !self.held.is_empty() && !matches!(kind, "text" | "step_finish") {
            self.release(out);
        }
        match kind {
            "text" if part["metadata"]["compaction_continue"] == true => self.compacted(out),
            "text" => {
                let text = js::str(&part["text"]);
                if !js::has_text(&text) {
                    return;
                }
                if self.stops > 0 || text.trim_start().starts_with(SUMMARY) {
                    self.held.push(part.clone());
                    return;
                }
                self.say(part, out);
            }
            "reasoning" => out.push(HarnessEvent::Thinking { text: None }.into()),
            "tool_use" => self.tool_use(part, out),
            "step_finish" => {
                self.stops = if part["reason"] == "stop" { self.stops + 1 } else { 0 };
                self.tokens.0 += js::number_or_zero(&part["tokens"]["input"]);
                self.tokens.1 += js::number_or_zero(&part["tokens"]["output"]);
                self.cache.0 += js::number_or_zero(js::or(&part["tokens"]["cache"]["read"], &part["tokens"]["cacheRead"]));
                self.cache.1 += js::number_or_zero(js::or(&part["tokens"]["cache"]["write"], &part["tokens"]["cacheWrite"]));
                self.cost += js::number_or_zero(&part["cost"]);
            }
            "error" => {
                let e = &msg["error"];
                let m = [&e["data"]["message"], &e["message"], &e["name"]].into_iter().find(|v| truthy(v)).map(js::string);
                self.error = Some(m.unwrap_or_else(|| "opencode reported an error.".into()));
            }
            _ => {}
        }
    }

    fn stderr(&mut self, text: &str, now_ms: i64, out: &mut Vec<Out>) {
        self.tick(now_ms, out);
        // the drive hands whole lines, newline off (`take_lines`), and a refusal is one line: matched on what came, as
        // it came (holding back the last part for its newline held back every line, and no refusal ever matched)
        let joined = ANSI.replace_all(text, "").into_owned();
        if let Some(re) = REJECTED.get() {
            for c in re.captures_iter(&joined) {
                let permission = c.get(1).map_or("", |m| m.as_str()).to_owned();
                let patterns: Vec<String> =
                    c.get(2).map_or("", |m| m.as_str()).split(", ").filter(|p| !p.is_empty()).map(str::to_owned).collect();
                out.push(
                    HarnessEvent::Blocked {
                        tool: permission.clone(),
                        detail: patterns.join(", "),
                        rule: Some(json!({ "permission": permission, "patterns": patterns })),
                    }
                    .into(),
                );
            }
        }
        if self.limit_at.is_none() && !self.limited && RATE_LIMITED.is_match(text) {
            self.limit_at = Some(now_ms);
        }
        if self.spent.is_none() && SPENT.is_match(&joined) {
            let said = LOGGED.get().and_then(|re| re.captures_iter(&joined).last()).and_then(|c| c.get(1)).map(|m| m.as_str().to_owned());
            let said = said.unwrap_or_else(|| joined.trim().to_owned());
            self.spent = Some(said.strip_prefix("AI_APICallError: ").unwrap_or(&said).to_owned());
            out.push(Out::Stop);
        }
    }

    fn close(&mut self, exit: &Exit, now_ms: i64, out: &mut Vec<Out>) {
        self.release(out);
        if let Some(said) = self.spent.clone() {
            let which = if self.o.model.is_empty() { "opencode’s default model".to_owned() } else { format!("`{}`", self.o.model) };
            let text = format!("{which} can't answer: {said} Pick another model, or connect your own provider with `opencode auth login`.");
            let mut stats = Map::new();
            stats.insert("durationMs".into(), self.duration(now_ms));
            out.push(
                HarnessEvent::Result(TurnResult {
                    stats: serde_json::from_value(Value::Object(stats)).ok().map(Box::new),
                    ..TurnResult::error(text)
                })
                .into(),
            );
            return;
        }
        if self.limited {
            let which = if self.o.model.is_empty() { "opencode’s default model".to_owned() } else { format!("`{}`", self.o.model) };
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let secs = (self.o.rate_limit_grace_ms as f64 / 1000.0).round() as i64;
            let text = format!(
                "{which} is rate-limited right now: opencode kept retrying for {secs}s without an answer. Try again in a few minutes, pick another model, or connect your own provider with `opencode auth login`."
            );
            let mut stats = Map::new();
            stats.insert("durationMs".into(), self.duration(now_ms));
            out.push(
                HarnessEvent::Result(TurnResult {
                    stats: serde_json::from_value(Value::Object(stats)).ok().map(Box::new),
                    ..TurnResult::error(text)
                })
                .into(),
            );
            return;
        }
        let ok = self.answered || (exit.code == Some(0) && self.error.is_none());
        let text = if ok {
            self.text.join("\n")
        } else {
            let logged = LOGGED
                .get()
                .and_then(|re| re.captures_iter(&exit.stderr).last())
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_owned())
                .filter(|s| !s.is_empty());
            self.error
                .clone()
                .or(logged)
                .or_else(|| Some(exit.stderr.clone()).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| exit_text("opencode", exit.code, exit.signal.as_deref()))
        };
        let mut stats = Map::new();
        stats.insert("durationMs".into(), self.duration(now_ms));
        if self.cost != 0.0 {
            stats.insert("costUsd".into(), js::json_num(self.cost));
        }
        stats.insert("inputTokens".into(), js::json_num(self.tokens.0));
        stats.insert("outputTokens".into(), js::json_num(self.tokens.1));
        if self.cache.0 > 0.0 {
            stats.insert("cacheReadTokens".into(), js::json_num(self.cache.0));
        }
        if self.cache.1 > 0.0 {
            stats.insert("cacheWriteTokens".into(), js::json_num(self.cache.1));
        }
        let stats: Option<Box<Stats>> = serde_json::from_value(Value::Object(stats)).ok().map(Box::new);
        out.push(
            HarnessEvent::Result(TurnResult { text, is_error: !ok, stopped: Some(exit.stopped), stats, ..TurnResult::default() }).into(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_compile() {
        for p in [&RATE_LIMITED, &SPENT, &REJECTED, &ANSI, &LOGGED, &PATCH_PATH] {
            assert!(p.compiles(), "{}", p.pattern());
        }
    }

    fn result(out: &[Out]) -> Option<&TurnResult> {
        out.iter().rev().find_map(|o| if let Out::Event(HarnessEvent::Result(r)) = o { Some(r) } else { None })
    }

    #[test]
    fn a_rate_limited_run_is_stopped_after_the_grace_and_says_what_to_do() {
        // v1 adapters.test.js "opencode: a rate-limited run is stopped and explained"
        let mut p = OpencodeParser::new(OpencodeOptions {
            model: "opencode/big-pickle".into(),
            rate_limit_grace_ms: 300,
            ..OpencodeOptions::default()
        });
        let mut out = Vec::new();
        p.stderr("level=ERROR error.error=\"AI_APICallError: Rate limit exceeded.\"\n", 0, &mut out);
        p.stderr("retrying\n", 100, &mut out);
        assert!(!out.iter().any(|o| matches!(o, Out::Stop)));
        p.stderr("retrying\n", 400, &mut out);
        assert!(out.iter().any(|o| matches!(o, Out::Stop)));
        p.close(&Exit { signal: Some("SIGTERM".into()), stopped: true, ..Exit::default() }, 410, &mut out);
        let r = result(&out).map(|r| r.text.clone()).unwrap_or_default();
        assert!(r.starts_with("`opencode/big-pickle` is rate-limited right now") && r.contains("0s"), "{r}");
    }

    /// A hub's triage job on `opencode/deepseek-v4.1-flash-free` sat "running" for hours: opencode logged the spent free
    /// use and went quiet. It stops at once now, and the turn says why.
    #[test]
    fn a_spent_free_model_stops_the_run_at_once_with_its_words() {
        let mut p =
            OpencodeParser::new(OpencodeOptions { model: "opencode/deepseek-v4.1-flash-free".into(), ..OpencodeOptions::default() });
        let mut out = Vec::new();
        p.stderr(
            "timestamp=2026-11-29T09:45:55.845Z level=ERROR message=\"stream error\" error.error=\"AI_APICallError: Free usage limit reached. Subscribe to keep going: https://opencode.ai/go\"",
            0,
            &mut out,
        );
        assert!(out.iter().any(|o| matches!(o, Out::Stop)), "no wait for a retry that can't help");
        p.close(&Exit { signal: Some("SIGTERM".into()), stopped: true, ..Exit::default() }, 10, &mut out);
        let r = result(&out).unwrap();
        assert!(r.is_error, "{r:?}");
        assert!(
            r.text.starts_with("`opencode/deepseek-v4.1-flash-free` can't answer: Free usage limit reached.")
                && r.text.contains("opencode.ai/go"),
            "{}",
            r.text
        );
    }

    #[test]
    fn a_retry_that_gets_through_clears_the_limit() {
        let mut p = OpencodeParser::new(OpencodeOptions { rate_limit_grace_ms: 300, ..OpencodeOptions::default() });
        let mut out = Vec::new();
        p.stderr("Too Many Requests\n", 0, &mut out);
        p.line(r#"{"sessionID":"s","type":"step_start","part":{}}"#, 100, &mut out);
        p.stderr("x\n", 1000, &mut out);
        assert!(!out.iter().any(|o| matches!(o, Out::Stop)));
    }

    #[test]
    fn refusals_on_stderr_are_blocked_with_their_rule() {
        let mut p = OpencodeParser::new(OpencodeOptions::default());
        let mut out = Vec::new();
        // the drive's `take_lines`: one line per call, its newline off
        for i in 0..1000 {
            p.stderr(&format!("INFO service=bus line {i}"), 0, &mut out);
        }
        assert_eq!(out, Vec::<Out>::new(), "nothing from lines that refuse nothing, and nothing held from them");
        p.stderr("\x1b[93m\x1b[1m! \x1b[0mpermission requested: bash (npm publish, npm test); auto-rejecting", 1, &mut out);
        let [Out::Event(HarnessEvent::Blocked { tool, detail, rule })] = out.as_slice() else { panic!("{out:?}") };
        assert_eq!((tool.as_str(), detail.as_str()), ("bash", "npm publish, npm test"));
        assert_eq!(rule.as_ref().map(|r| r["patterns"][1].clone()), Some(json!("npm test")));
    }

    #[test]
    fn a_failed_call_keeps_its_tail() {
        // audit F2: the error was cut to its first 400 characters
        let mut p = OpencodeParser::new(OpencodeOptions::default());
        let mut out = Vec::new();
        let why = format!("{}assertion failed: TAIL_MARKER", "running test …\n".repeat(350));
        let line = json!({"sessionID":"s","type":"tool_use","part":{"tool":"bash","callID":"c1","state":{"status":"error","input":{"command":"npm test"},"error":why}}});
        p.line(&line.to_string(), 0, &mut out);
        let text =
            out.iter().find_map(|o| if let Out::Event(HarnessEvent::ToolError { text, .. }) = o { Some(text.clone()) } else { None });
        assert!(text.is_some_and(|t| t.len() > 4000 && t.ends_with("TAIL_MARKER")));
    }

    fn feed(p: &mut OpencodeParser, lines: &[Value]) -> Vec<Out> {
        let mut out = Vec::new();
        for (i, l) in (0..).zip(lines) {
            p.line(&l.to_string(), i, &mut out);
        }
        out
    }

    fn step(msg: &str, text: &str, reason: &str) -> [Value; 3] {
        [
            json!({"type":"step_start","sessionID":"s","part":{"messageID":msg}}),
            json!({"type":"text","sessionID":"s","part":{"messageID":msg,"text":text}}),
            json!({"type":"step_finish","sessionID":"s","part":{"messageID":msg,"reason":reason,"tokens":{"input":100}}}),
        ]
    }

    fn go_on(msg: &str) -> Value {
        json!({"type":"text","sessionID":"s","part":{"messageID":msg,"synthetic":true,"metadata":{"compaction_continue":true},
            "text":"Continue if you have next steps, or stop and ask for clarification if you are unsure how to proceed."}})
    }

    fn said(out: &[Out]) -> Vec<&str> {
        out.iter().filter_map(|o| if let Out::Event(HarnessEvent::Text { text, .. }) = o { Some(text.as_str()) } else { None }).collect()
    }

    /// "say oupa" with a big connector on: the tools alone filled the window, so opencode compacted after its answer, asked
    /// itself to continue, answered that, and so on until the user pressed Stop.
    #[test]
    fn a_run_that_answered_ends_there_when_opencode_compacts_and_asks_itself_to_go_on() {
        let mut p = OpencodeParser::new(OpencodeOptions::default());
        let mut lines = step("m1", "oupa", "stop").to_vec();
        lines.extend(step("m2", "## Objective\n- Echo words", "stop"));
        lines.push(go_on("m3"));
        lines.extend(step("m4", "No next steps. What would you like?", "stop"));
        let mut out = feed(&mut p, &lines);
        assert_eq!(said(&out), ["oupa"], "neither the summary, nor opencode's own prompt, nor its answer to that");
        assert_eq!(out.iter().filter(|o| matches!(o, Out::Stop)).count(), 1);
        p.close(&Exit { signal: Some("SIGTERM".into()), ..Exit::default() }, 10, &mut out);
        let r = result(&out).unwrap();
        assert!(!r.is_error && r.text == "oupa" && r.stopped == Some(false), "{r:?}");
    }

    #[test]
    fn a_compaction_mid_work_goes_on_and_shows_only_the_agents_words() {
        let mut p = OpencodeParser::new(OpencodeOptions::default());
        let mut lines = step("m1", "Running the tests", "tool-calls").to_vec();
        lines.extend(step("m2", "## Objective\n- Fix add", "stop"));
        lines.push(go_on("m3"));
        lines.extend(step("m4", "Fixed.", "stop"));
        let mut out = feed(&mut p, &lines);
        p.close(&Exit { code: Some(0), ..Exit::default() }, 10, &mut out);
        assert!(!out.iter().any(|o| matches!(o, Out::Stop)), "it had work left");
        assert_eq!(said(&out), ["Running the tests", "Fixed."]);
        assert_eq!(result(&out).unwrap().text, "Fixed.");
    }

    #[test]
    fn an_answer_that_opens_like_a_summary_is_still_the_answer() {
        let mut p = OpencodeParser::new(OpencodeOptions::default());
        let mut out = feed(&mut p, &step("m1", "## Objective\nShip it", "stop"));
        p.close(&Exit { code: Some(0), ..Exit::default() }, 10, &mut out);
        assert_eq!(said(&out), ["## Objective\nShip it"]);
        assert_eq!(result(&out).unwrap().text, "## Objective\nShip it");
    }

    #[test]
    fn a_code_mode_script_is_a_row_per_tool_it_called() {
        let mut p = OpencodeParser::new(OpencodeOptions::default());
        // as opencode 1.19.6 prints it
        let out = feed(
            &mut p,
            &[json!({"type":"tool_use","sessionID":"s","part":{"tool":"execute","callID":"c1","state":{"status":"completed",
                "input":{"code":"return 1"},"output":"saved","metadata":{"toolCalls":[
                    {"tool":"linear.GetIssue","status":"error","input":{"id":"TRY-1"}},
                    {"tool":"wisp.wisp_save","status":"completed","input":{"path":"/x/report.md"}}]}}}})],
        );
        let rows: Vec<_> = out.iter().filter_map(|o| if let Out::Event(HarnessEvent::Tool(t)) = o { Some(t) } else { None }).collect();
        assert_eq!(rows.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), ["Using linear GetIssue", "Saving report.md to My Stuff"]);
        assert_eq!((rows[0].output.as_deref(), rows[1].output.as_deref()), (None, Some("saved")));
        assert_eq!(rows[1].id.as_deref(), Some("c1/1"));
        assert_eq!(out.iter().filter(|o| matches!(o, Out::Event(HarnessEvent::ToolError { .. }))).count(), 1);
    }
}
