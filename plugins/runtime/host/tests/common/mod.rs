//! A runtime over an in-memory store, a simulated proc service and a fake harness whose CLI prints v1
//! event JSON lines (what the recorded transcripts hold), so turns run end to end without any CLI.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use wisp_kernel::BoxFuture;
use wisp_proc::Exit;
use wisp_proc::sim::{SimIo, SimProc};
use wisp_runtime::{Recorder, Runtime, repo::Repo, schema};
use wisp_runtime_api::harness::{
    HarnessFound, HarnessInfo, HarnessModel, HarnessParser, HarnessRun, HarnessSys, Launch, ParserInput, ParserOutput, RunDriver, Stdin,
    pure,
};
use wisp_runtime_api::{Harness, HarnessEvent};
use wisp_store::{Location, Store, SystemClock};

/// A CLI whose output is v1 event JSON, one per line; the prompt is its first argument.
pub struct Fake {
    info: HarnessInfo,
    /// the program it launches (`fake`; another is one the sim doesn't have, so its spawn fails)
    program: &'static str,
    /// its prompt also written to its stdin (`Stdin::Bytes`, a prompt too long for argv)
    piped: bool,
}

impl Fake {
    /// Another fake harness (a hand-off's), with its own thinking levels.
    pub fn named(id: &str, name: &str, efforts: &[&str]) -> Arc<dyn Harness> {
        Arc::new(Self {
            info: HarnessInfo {
                id: id.into(),
                name: name.into(),
                models: vec![HarnessModel { id: format!("{id}-m"), label: "M".into(), hint: None, efforts: None, resolves: None }],
                efforts: efforts.iter().map(|e| (*e).to_owned()).collect(),
                system_prompt_flag: true,
                ..HarnessInfo::default()
            },
            program: "fake",
            piped: false,
        })
    }

    /// A fake harness that takes wisp's tools (`HarnessInfo::ask_tool`): a lead on it hears about delegating through wisp.
    pub fn leads(id: &str, name: &str) -> Arc<dyn Harness> {
        let mut info = Self::named(id, name, &["low"]).info().clone();
        info.ask_tool = Some("mcp__wisp__ask_user".into());
        Arc::new(Self { info, program: "fake", piped: false })
    }

    /// A fake harness that runs Try it two ways' variants (`HarnessInfo::variants`), as Claude Code does.
    pub fn varies(id: &str, name: &str) -> Arc<dyn Harness> {
        Arc::new(Self {
            info: HarnessInfo {
                id: id.into(),
                name: name.into(),
                models: vec![HarnessModel { id: format!("{id}-m"), label: "M".into(), hint: None, efforts: None, resolves: None }],
                system_prompt_flag: true,
                variants: vec!["subagentModel".into(), "skills".into()],
                ..HarnessInfo::default()
            },
            program: "fake",
            piped: false,
        })
    }

    /// A fake harness that can work on a copy of a conversation (`HarnessInfo::fork`, as Claude Code's /btw).
    pub fn forks(id: &str, name: &str) -> Arc<dyn Harness> {
        let mut info = Self::named(id, name, &["low"]).info().clone();
        info.fork = true;
        Arc::new(Self { info, program: "fake", piped: false })
    }

    /// `varies`, but its CLI isn't installed: every spawn fails (`ProcError::NotFound`).
    pub fn gone(id: &str, name: &str) -> Arc<dyn Harness> {
        let mut info = Self::varies(id, name).info().clone();
        info.id = id.into();
        Arc::new(Self { info, program: "gone-cli", piped: false })
    }

    /// Its prompt goes in on stdin, and its CLI (`deaf`) exits before reading it: the write fails.
    pub fn deaf() -> Arc<dyn Harness> {
        let mut info = Self::harness().info().clone();
        info.id = "deaf".into();
        Arc::new(Self { info, program: "deaf", piped: true })
    }

    pub fn harness() -> Arc<dyn Harness> {
        Arc::new(Self {
            info: HarnessInfo {
                id: "fake".into(),
                name: "Fake CLI".into(),
                models: vec![HarnessModel { id: "m1".into(), label: "M1".into(), hint: None, efforts: None, resolves: None }],
                system_prompt_flag: true,
                ..HarnessInfo::default()
            },
            program: "fake",
            piped: false,
        })
    }
}

/// A harness that keeps every run it was handed (what a test reads its mode, grants, MCP servers and fork from).
pub struct Recording(pub Arc<dyn Harness>, pub Arc<std::sync::Mutex<Vec<HarnessRun>>>);

impl Recording {
    pub fn of(h: Arc<dyn Harness>) -> (Arc<dyn Harness>, Arc<std::sync::Mutex<Vec<HarnessRun>>>) {
        let runs = Arc::new(std::sync::Mutex::new(Vec::new()));
        (Arc::new(Self(h, runs.clone())), runs)
    }
}

impl Harness for Recording {
    fn info(&self) -> &HarnessInfo {
        self.0.info()
    }
    fn detect<'a>(&'a self, sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        self.0.detect(sys)
    }
    fn launch(&self, run: &HarnessRun) -> wisp_kernel::Result<Launch> {
        self.1.lock().unwrap().push(run.clone());
        self.0.launch(run)
    }
    fn driver(&self, run: &HarnessRun) -> Box<dyn RunDriver> {
        self.0.driver(run)
    }
    fn permission(&self, tool: &str, input: &Value, cwd: &str) -> Option<wisp_runtime_api::harness::PermissionAsk> {
        self.0.permission(tool, input, cwd)
    }
    fn file_write(&self, tool: &str, input: &Value) -> Option<wisp_runtime_api::harness::FileWrite> {
        self.0.file_write(tool, input)
    }
}

/// The run whose prompt holds `said`, once it was launched.
pub async fn run_of(runs: &Arc<std::sync::Mutex<Vec<HarnessRun>>>, said: &str) -> HarnessRun {
    until(said, || async { runs.lock().unwrap().iter().any(|r| r.prompt.contains(said)) }).await;
    runs.lock().unwrap().iter().find(|r| r.prompt.contains(said)).cloned().unwrap()
}

struct Lines {
    done: bool,
    /// where its counters start (`HarnessRun::prior`, `unknown_prior`): a result carrying `totals` (a `cumul…` CLI's
    /// running total) counts what's new since, as Claude Code's and Codex's parsers do
    prior: Option<Value>,
    unknown_prior: bool,
}

impl HarnessParser for Lines {
    fn on(&mut self, input: ParserInput<'_>, _now: i64, out: &mut ParserOutput) {
        match input {
            ParserInput::Stdout(line) => {
                if let Ok(mut e) =
                    serde_json::from_str::<Value>(line).map_err(|_| ()).and_then(|v| HarnessEvent::from_v1(v).map_err(|_| ()))
                {
                    self.done |= e.is_result();
                    if let HarnessEvent::Result { stats: Some(st), .. } = &mut e
                        && let Some(totals) = st.extra.get("totals").cloned()
                        && let Some(from) = self.prior.clone().or_else(|| self.unknown_prior.then(|| totals.clone()))
                    {
                        st.cost_usd = st.cost_usd.map(|c| c - from["costUsd"].as_f64().unwrap_or(0.0));
                        st.input_tokens = st.input_tokens.map(|i| i - from["inputTokens"].as_u64().unwrap_or(0));
                    }
                    out.emit(e);
                }
            }
            ParserInput::Exit(x) if !self.done && x.stop_requested => {
                self.done = true;
                out.emit(HarnessEvent::Result {
                    text: String::new(),
                    is_error: false,
                    stopped: true,
                    stats: None,
                    auth_failed: false,
                    stop_reason: None,
                    background: None,
                    background_agents: None,
                });
            }
            _ => {}
        }
    }
}

impl Harness for Fake {
    fn info(&self) -> &HarnessInfo {
        &self.info
    }
    fn auth_failed(&self, text: &str) -> bool {
        // a LEGACY error is one an older wisp didn't know as signed out: known only once a test says so
        text.contains("401 Unauthorized") && (!text.contains("LEGACY") || LEGACY_KNOWN.load(std::sync::atomic::Ordering::SeqCst))
    }
    fn detect<'a>(&'a self, _sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async { HarnessFound { available: true, ..HarnessFound::default() } })
    }
    fn launch(&self, run: &HarnessRun) -> wisp_kernel::Result<Launch> {
        let mut args = vec![run.prompt.clone()];
        if let Some(r) = &run.resume_id {
            args.push(format!("--resume={r}"));
        }
        if run.quiet {
            args.push("--quiet".into());
        }
        // what the run was told, as flags a test can read
        if run.system_prompt.contains("\"type\":\"app\"") {
            args.push("--app".into());
        }
        if run.system_prompt.contains("no `wisp` block") {
            args.push("--plain".into());
        }
        if run.system_prompt.contains("Chat mode") {
            args.push("--chat".into());
        }
        if run.system_prompt.contains("You are a subagent:") {
            args.push("--subagent-ask".into());
        }
        if run.system_prompt.contains("## Subagents") {
            args.push("--subagents-note".into());
        }
        if run.env.contains_key("WISP_WATCH") {
            args.push("--watch".into());
        }
        if !run.subagent_model.is_empty() {
            args.push(format!("--sub={}", run.subagent_model));
        }
        if !run.skills.is_empty() {
            args.push(format!("--skills={}", run.skills));
        }
        if run.plan_commands {
            args.push("--plan-commands".into());
        }
        if let Some(p) = &run.prior {
            args.push(format!("--prior={p}"));
        }
        if run.unknown_prior {
            args.push("--unknown-prior".into());
        }
        if run.delegating {
            args.push("--delegating".into());
        }
        let stdin = if self.piped { Stdin::Bytes(run.prompt.clone().into_bytes()) } else { Stdin::Null };
        Ok(Launch { program: self.program.into(), args, stdin, ..Launch::default() })
    }
    fn driver(&self, run: &HarnessRun) -> Box<dyn RunDriver> {
        pure(Lines { done: false, prior: run.prior.clone(), unknown_prior: run.unknown_prior })
    }
    /// Its file tools, as Claude Code's are named: `Write` (`file_path`, `content`) and `Edit` (`old_string`, `new_string`).
    fn file_write(&self, tool: &str, input: &Value) -> Option<wisp_runtime_api::harness::FileWrite> {
        use wisp_runtime_api::harness::{FileChangeOf, FileWrite, TextEdit};
        let s = |k: &str| input.get(k).and_then(Value::as_str).map(str::to_owned);
        let change = match tool {
            "Write" => FileChangeOf::Whole { text: s("content")? },
            "Edit" => FileChangeOf::Edits { edits: vec![TextEdit { old: s("old_string")?, new: s("new_string")?, all: false }] },
            _ => return None,
        };
        Some(FileWrite { path: s("file_path")?, change })
    }
}

/// Whether the harness's own sign-in check knows a `LEGACY` 401 (a turn an older wisp saved without saying signed out).
pub static LEGACY_KNOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the fake CLI is signed in: a `signedout…` prompt fails signed out until a test sets it.
pub static SIGNED_IN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The chat feed's scripts (ADR-0221): `livetext…` and `takeback…`.
fn feed_script(prompt: &str) -> Option<Vec<Value>> {
    // `livetext…`: the prose comes as live pieces first (a streaming harness's deltas, ADR-0221 §2), then whole
    if prompt.starts_with("livetext") {
        return Some(vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"delta","text":"Let me th","thinking":true}),
            json!({"type":"delta","text":"ink. ","thinking":true}),
            json!({"type":"thinking","text":"Let me think."}),
            json!({"type":"delta","text":"Hello wor"}),
            json!({"type":"delta","text":"ld, all done"}),
            json!({"type":"text","text":"Hello world, all done"}),
            json!({"type":"result","text":"Hello world, all done","isError":false}),
        ]);
    }
    // `takeback…`: an Edit whose early change is taken back when it fails (QA r4: the drive panicked on it)
    if prompt.starts_with("takeback") {
        return Some(vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"tool","kind":"edit","label":"Editing a.ts","file":"a.ts","id":"e1"}),
            json!({"type":"change","file":"a.ts","op":"edit","edits":[{"before":"def ","after":"# top\ndef "}],"early":true}),
            json!({"type":"tool_error","name":"Edit","text":"Found 2 matches","id":"e1"}),
            json!({"type":"text","text":"It failed."}),
            json!({"type":"result","text":"It failed.","isError":false}),
        ]);
    }
    None
}

/// The answer a turn prints, by its prompt: `slow…` waits to be killed, `fail…` errors, `refuse…` turns it down,
/// else a hero.
pub fn script(prompt: &str) -> Vec<Value> {
    // `shot <path>`: the answer shows that picture too
    // built as JSON, so a Windows path stays a valid string (spliced in raw, `C:\Users` was no wisp block)
    let mut blocks = vec![
        json!({"type":"hero","title":"Did it","topic":format!("Topic of {prompt}"),"summary":format!("done: {prompt}"),"status":"done"}),
    ];
    if let Some(p) = prompt.strip_prefix("shot ") {
        blocks.push(json!({"type":"image","path":p}));
    }
    if let Some(p) = prompt.strip_prefix("doc ") {
        blocks.push(json!({"type":"doc","path":p}));
    }
    let hero = format!("```wisp\n{}\n```", json!({ "blocks": blocks }));
    if prompt.starts_with("fail") {
        return vec![json!({"type":"session","id":"conv-1"}), json!({"type":"result","text":"Error: boom\nmore","isError":true})];
    }
    // signed out on its first run, then fine once it runs again (the sign-in landed)
    if prompt.starts_with("signedout") && !SIGNED_IN.load(std::sync::atomic::Ordering::SeqCst) {
        return vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"result","text":"Not logged in · Please run /login","isError":true,"authFailed":true}),
        ];
    }
    // the vendor's model is full (ADR-0168's outage): not a usage limit, the plan has room
    if prompt.starts_with("capacity") {
        return vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"result","text":"ERROR: Selected model is at capacity. Please try a different model.","isError":true}),
        ];
    }
    if prompt.starts_with("limit") {
        return vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"result","text":"Claude AI usage limit reached|1767225600","isError":true}),
        ];
    }
    // `untitled…`: a plain answer with no wisp block, so no topic names the task
    if prompt.starts_with("untitled") {
        return vec![json!({"type":"session","id":"conv-1"}), json!({"type":"result","text":"Which login page?","isError":false})];
    }
    // a title asked for (`land::retitle_prompt`): the name of its ask
    if prompt.starts_with("Name this coding task") {
        let said = if prompt.contains("nameless") { "" } else { "Title: \"Login fix\"" };
        return vec![json!({"type":"session","id":"conv-1"}), json!({"type":"result","text":said,"isError":false})];
    }
    if let Some(steps) = feed_script(prompt) {
        return steps;
    }
    if prompt.starts_with("refuse") {
        return vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"result","text":"I can't help with that.","isError":false,"stopReason":"refusal"}),
        ];
    }
    // `blocked…`: its permissions refused `npm publish` (a rule Allow & retry can grant), then it answers;
    // `blockedwide…`: the refusal names no rule (only Full auto lets it through)
    // (a side discussion's user words come after its main task's state)
    let said = prompt.rsplit_once("## The user, in this side discussion\n\n").map_or(prompt, |(_, q)| q);
    if said.starts_with("blocked") {
        let refused = if said.starts_with("blockedwide") {
            json!({"type":"blocked","tool":"Bash","detail":"npm publish"})
        } else {
            json!({"type":"blocked","tool":"Bash","detail":"npm publish","rule":"Bash(npm publish)"})
        };
        return vec![
            json!({"type":"session","id":"conv-1"}),
            refused,
            json!({"type":"text","text":hero}),
            json!({"type":"result","text":hero,"isError":false}),
        ];
    }
    // `cumul <cost> <input>`: the conversation's running total, as Claude Code's `total_cost_usd` and Codex's usage are
    // (or its paragraph after a hand-off note wisp put ahead of it)
    if let Some(rest) = prompt.strip_prefix("cumul ").or_else(|| prompt.rsplit_once("\n\ncumul ").map(|(_, r)| r)) {
        let mut n = rest.split_whitespace();
        let cost: f64 = n.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        let input: u64 = n.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        return vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"result","text":hero,"isError":false,"stats":{"costUsd":cost,"inputTokens":input,"totals":{"costUsd":cost,"inputTokens":input}}}),
        ];
    }
    // `envread…`: it prints a .env file, then quotes its value in its answer (ADR-0050)
    if prompt.starts_with("envread") {
        let text = format!("The key is sk-live-handoff.\n{hero}");
        return vec![
            json!({"type":"session","id":"conv-1"}),
            json!({"type":"tool","kind":"run","label":"cat .env","detail":"cat .env","id":"e1"}),
            json!({"type":"tool_output","id":"e1","text":"API_KEY=sk-live-handoff\nPORT=3000"}),
            json!({"type":"text","text":text}),
            json!({"type":"result","text":text,"isError":false}),
        ];
    }
    let cli = prompt.strip_prefix("cli ").map(|v| json!({"type":"cli","version":v}));
    let mut lines = vec![json!({"type":"session","id":"conv-1"})];
    // `mark:<point>` in the prompt: the conversation says where it is (`Session.at`), as Claude Code's messages do
    if let Some(at) = prompt.split_whitespace().find_map(|w| w.strip_prefix("mark:")) {
        lines[0]["at"] = json!(at);
    }
    lines.extend(cli);
    lines.extend([
        json!({"type":"tool","kind":"run","label":"Run tests","id":"c1"}),
        json!({"type":"tool_output","id":"c1","text":"ok"}),
        json!({"type":"change","file":"a.ts","op":"edit","edits":[{"before":"a","after":"b"}]}),
        json!({"type":"text","text":hero}),
        json!({"type":"result","text":hero,"isError":false,"stats":{"costUsd":0.01,"durationMs":5}}),
    ]);
    lines
}

/// Set once a `slowexit…` CLI has exited: told to stop, it takes 300 ms to go (a real CLI's exit, its drive's last git work).
pub static SLOW_EXIT_GONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set once a `hang…` CLI was killed (a /btw a delete must stop).
pub static HANG_GONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Gates a `gate <name> …` CLI waits on (after its conversation's line) before it answers: `open(name)` lets it go.
static GATES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Arc<tokio::sync::Notify>>>> =
    std::sync::LazyLock::new(Default::default);

fn gate(name: &str) -> Arc<tokio::sync::Notify> {
    GATES.lock().unwrap().entry(name.to_owned()).or_default().clone()
}

/// Lets the `gate <name> …` CLI answer (now, or as soon as it gets there).
pub fn open(name: &str) {
    gate(name).notify_one();
}

/// The `devserver…` CLI (see `fake_cli`).
async fn dev_server(io: &SimIo, prompt: &str) -> Exit {
    for l in [json!({"type":"session","id":"conv-1"}), json!({"type":"background","tasks":["npm run dev"]})] {
        io.print(format!("{l}\n").as_bytes()).await;
    }
    if let Some(name) = prompt.strip_prefix("devserver hold ").and_then(|r| r.split_whitespace().next()) {
        let g = gate(name);
        tokio::select! {
            () = g.notified() => {}
            () = io.killed.cancelled() => return Exit { code: None, signal: Some("SIGTERM".into()) },
        }
    }
    let answer = json!({"type":"result","text":"The dev server is up on http://localhost:3000.","isError":false,"background":1});
    io.print(format!("{answer}\n").as_bytes()).await;
    io.killed.cancelled().await;
    Exit { code: None, signal: Some("SIGTERM".into()) }
}

/// Prints `lines` up to `at`, waits at gate `name` (or its kill), then prints the rest.
async fn at_gate(io: &mut SimIo, lines: &[Value], at: usize, name: &str) -> Exit {
    for l in &lines[..at] {
        io.print(format!("{l}\n").as_bytes()).await;
    }
    let g = gate(name);
    tokio::select! {
        () = g.notified() => {}
        () = io.killed.cancelled() => return Exit { code: None, signal: Some("SIGTERM".into()) },
    }
    for l in &lines[at..] {
        io.print(format!("{l}\n").as_bytes()).await;
    }
    Exit { code: Some(0), signal: None }
}

async fn fake_cli(mut io: SimIo) -> Exit {
    let prompt = io.args.first().cloned().unwrap_or_default();
    // `gate <name> …` as the prompt, or its paragraph after a note wisp put ahead of it: it waits to be let go, then
    // answers (a report quoting it, `done: gate …`, is no gate)
    let gated = prompt.strip_prefix("gate ").or_else(|| prompt.split("\n\ngate ").nth(1));
    if let Some(name) = gated.and_then(|r| r.split_whitespace().next()) {
        return at_gate(&mut io, &script(&prompt), 1, name).await;
    }
    // `editing <name>`: its conversation's line, a test run and its change to a.ts, then it waits at gate <name>
    // before its answer (a turn still running that already changed a file)
    if let Some(name) = prompt.strip_prefix("editing ").and_then(|r| r.split_whitespace().next()) {
        let lines = script(&prompt);
        let at = lines.iter().position(|l| l["type"] == "change").map_or(1, |i| i + 1);
        return at_gate(&mut io, &lines, at, name).await;
    }
    // `stream <name>`: its conversation's line; at gate <name>, three text lines; at <name>.tool, a tool and its
    // result; at <name>.end, its answer (ADR-0083: what the shared coalescer commits when)
    if let Some(name) = prompt.strip_prefix("stream ").and_then(|r| r.split_whitespace().next()) {
        io.print(format!("{}\n", json!({"type":"session","id":"conv-1"})).as_bytes()).await;
        let phases = [
            (name.to_owned(), (1..=3).map(|i| json!({"type":"text","text":format!("{name} line {i}")})).collect::<Vec<_>>()),
            (
                format!("{name}.tool"),
                vec![
                    json!({"type":"tool","kind":"run","label":"Run tests","id":"c1"}),
                    json!({"type":"tool_output","id":"c1","text":"ok"}),
                ],
            ),
            (format!("{name}.end"), vec![json!({"type":"result","text":"done","isError":false})]),
        ];
        for (g, lines) in phases {
            let g = gate(&g);
            tokio::select! {
                () = g.notified() => {}
                () = io.killed.cancelled() => return Exit { code: None, signal: Some("SIGTERM".into()) },
            }
            for l in lines {
                io.print(format!("{l}\n").as_bytes()).await;
            }
        }
        return Exit { code: Some(0), signal: None };
    }
    // `devserver…`: it starts a dev server in the background, answers in prose with it still up, and stays (the CLI
    // keeps running while its background task does) until it is killed; `devserver hold <name>` waits at gate <name>
    // before its answer (the turn still running with the dev server starting)
    if prompt.starts_with("devserver") {
        return dev_server(&io, &prompt).await;
    }
    // a /btw's prompt is its rules and the task so far, then its question (v1 btwPrompt): the question is what it asks
    let asked = prompt.rsplit_once("## Side question\n\n").map_or(prompt.as_str(), |(_, q)| q);
    if prompt.starts_with("hang") || asked.starts_with("hang") {
        // set as it goes, however: the sim's kill may end it by dropping it (its own `killed` branch wins the
        // select) before a store after this await ran, and a delete that waited for it read it as still running
        struct Gone;
        impl Drop for Gone {
            fn drop(&mut self) {
                HANG_GONE.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _gone = Gone;
        io.killed.cancelled().await;
        return Exit { code: None, signal: Some("SIGKILL".into()) };
    }

    // `expired…`: its sign-in expired: the CLI dies before any result, a 401 on stderr, exit 1 (Codex's own words)
    if prompt.starts_with("expired") {
        io.print(format!("{}\n", json!({"type":"session","id":"conv-1"})).as_bytes()).await;
        let legacy = if prompt.contains("legacy") { " LEGACY" } else { "" };
        io.eprint(format!("unexpected status 401 Unauthorized: Missing bearer or basic authentication in header, url: https://api.example/v1/responses{legacy}\n").as_bytes()).await;
        return Exit { code: Some(1), signal: None };
    }
    // `errtail…`: it dies with its last words on stderr, no newline after them
    if prompt.starts_with("errtail") {
        io.print(format!("{}\n", json!({"type":"session","id":"conv-1"})).as_bytes()).await;
        io.eprint(b"fatal: the last words").await;
        return Exit { code: Some(1), signal: None };
    }
    if prompt.starts_with("slowexit") {
        for l in &script(&prompt)[..2] {
            io.print(format!("{l}\n").as_bytes()).await;
        }
        // its SIGTERM, then 300 ms to go (inside the kill's grace)
        let _ = io.signals.recv().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        SLOW_EXIT_GONE.store(true, std::sync::atomic::Ordering::SeqCst);
        return Exit { code: None, signal: Some("SIGTERM".into()) };
    }
    let slow = prompt.starts_with("slow");
    let lines = script(&prompt);
    let (head, tail) = if slow { lines.split_at(2) } else { lines.split_at(lines.len()) };
    for l in head {
        io.print(format!("{l}\n").as_bytes()).await;
    }
    if slow {
        io.killed.cancelled().await;
        return Exit { code: None, signal: Some("SIGTERM".into()) };
    }
    for l in tail {
        io.print(format!("{l}\n").as_bytes()).await;
    }
    Exit { code: Some(0), signal: None }
}

/// `sh -c <command>` for `runtime.exec`: says it ran, exit 0.
async fn sh_cli(io: SimIo) -> Exit {
    io.print(b"ran\n").await;
    Exit { code: Some(0), signal: None }
}

/// A CLI that's gone before it reads its input: a line on stderr, exit 1.
async fn deaf_cli(io: SimIo) -> Exit {
    io.eprint(b"error: it went before reading its prompt\n").await;
    Exit { code: Some(1), signal: None }
}

pub struct Rig {
    pub rt: Arc<Runtime>,
    pub host: Arc<Recorder>,
    pub store: Store,
    pub sim: SimProc,
}

pub async fn rig_with(host: Recorder) -> Rig {
    rig_on(host, vec![Fake::harness()]).await
}

/// A rig with these harnesses (each runs the fake CLI).
pub async fn rig_on(host: Recorder, harnesses: Vec<Arc<dyn Harness>>) -> Rig {
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    schema::install(&store).unwrap();
    let sim = SimProc::new().program("fake", fake_cli).program("deaf", deaf_cli).program("sh", sh_cli).closed_stdin("deaf");
    let host = Arc::new(Recorder { harnesses, ..host });
    let rt = Runtime::new(Repo::new(store.clone()), host.clone(), Arc::new(sim.clone()), Arc::new(SystemClock));
    rt.start().await.unwrap();
    Rig { rt, host, store, sim }
}

/// A rig whose store runs on a clock the test moves (the coalescer's window waits on it); the runtime's own is real.
pub async fn rig_clocked(clock: Arc<wisp_store::ManualClock>) -> Rig {
    let store = Store::open(Location::Memory, clock).unwrap();
    schema::install(&store).unwrap();
    let sim = SimProc::new().program("fake", fake_cli);
    let host = Arc::new(Recorder { harnesses: vec![Fake::harness()], ..Recorder::default() });
    let rt = Runtime::new(Repo::new(store.clone()), host.clone(), Arc::new(sim.clone()), Arc::new(SystemClock));
    rt.start().await.unwrap();
    Rig { rt, host, store, sim }
}

/// A rig whose runtime runs on `clock` (a test's `FakeClock`: deadlines, an ask's timeout); its store's clock is real.
/// Its harness is the fake one unless `host` names its own (a `Recording` of it).
pub async fn rig_timed(host: Recorder, clock: Arc<dyn wisp_kernel::Clock>) -> Rig {
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    schema::install(&store).unwrap();
    let sim = SimProc::new().program("fake", fake_cli);
    let harnesses = if host.harnesses.is_empty() { vec![Fake::harness()] } else { host.harnesses.clone() };
    let host = Arc::new(Recorder { harnesses, ..host });
    let rt = Runtime::new(Repo::new(store.clone()), host.clone(), Arc::new(sim.clone()), clock);
    rt.start().await.unwrap();
    Rig { rt, host, store, sim }
}

pub async fn rig() -> Rig {
    rig_with(Recorder::default()).await
}

/// A folder a task may run in on this OS (it must exist: a task whose folder is gone never starts): `/tmp`, and
/// Windows' temp folder there (`/tmp` there is `C:\tmp`, which is no folder), spelled as runtime stores a task's
/// folder (ADR-0071: `C:\Users\RUNNER~1\…` is `C:\Users\runneradmin\…`).
pub fn tmp() -> String {
    if cfg!(windows) {
        wisp_proc::plain_str_blocking(std::env::temp_dir().display().to_string().trim_end_matches('\\'))
    } else {
        "/tmp".to_owned()
    }
}

/// Waits (up to 5 s) until `f` holds.
pub async fn until<F, Fut>(what: &str, mut f: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..1000 {
        if f().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("timed out waiting for {what}");
}
