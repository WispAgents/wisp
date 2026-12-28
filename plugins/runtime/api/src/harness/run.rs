//! A run: what a turn hands its harness, what to spawn, and the sans-IO parser seam.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisp_kernel::BoxFuture;

use super::{HarnessEvent, HarnessSys};
use crate::model::{Attachment, Mode};

// ---------- a run ----------

/// Everything a turn hands its harness (v1 `adapter.run({...})`, by the same names). Each optional so a
/// harness with no use for one ignores it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // v1's `adapter.run({...})` options, one for one
pub struct HarnessRun {
    /// the task and turn, for logs and the env (`WISP_TASK`)
    pub session_id: String,
    pub turn_id: String,
    pub prompt: String,
    pub attachments: Vec<Attachment>,
    pub cwd: String,
    pub dirs: Vec<String>,
    pub resume_id: Option<String>,
    pub fork: bool,
    /// with `fork`: the copy is a task's own conversation (a forked task's first run), kept so its next turn resumes
    /// it; without, the copy is thrown away after the run (/btw, a probe). Additive (2026-11-25).
    #[serde(default)]
    pub fork_keep: bool,
    /// with `fork`: the copy ends at this point of the conversation (Claude: an assistant message's uuid), for a
    /// fork from a turn before the latest. Additive (2026-11-25).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_at: Option<String>,
    /// a side discussion's run (`sideOf`): it works in the main task's folder with the main task's access, and only
    /// its file writes go to wisp first (to become proposals on the main task). Additive (2026-11-25).
    #[serde(default)]
    pub side: bool,
    pub mode: Mode,
    pub model: String,
    pub effort: String,
    pub system_prompt: String,
    pub mcp_servers: BTreeMap<String, Value>,
    /// `rule`s from its own blocked events the user allowed, for this turn only
    pub grants: Vec<String>,
    /// what every process of the run inherits (`WISP_TASK`, `WISP_URL`, the agent token)
    pub env: BTreeMap<String, String>,
    /// the account it runs on (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`); empty for the CLI's own
    pub account_env: BTreeMap<String, String>,
    /// the conversation's counters after its last turn, to count this one alone
    pub prior: Option<Value>,
    /// a chat that ran elsewhere (bring-in): the first result is the baseline
    pub unknown_prior: bool,
    /// a lead with a team delegates through wisp: the harness's own subagent tool is off
    pub delegating: bool,
    /// a side run that only answers: no tools, no MCP, the CLI's base prompt swapped
    pub lean: bool,
    /// a repo the user hasn't trusted: none of its hooks or MCP servers
    pub untrusted: bool,
    /// without the CLI's nonessential traffic (v1 lean.js `LEAN_ENV`)
    pub quiet: bool,
    /// the model its subagents run on ('' | 'haiku' | 'sonnet')
    pub subagent_model: String,
    /// "off": without its slash commands and skills
    pub skills: String,
    /// every write and command goes to the approve tool first
    pub gate: bool,
    /// in Plan, this run may run commands with only the file-editing tools off (v1 `planCommands`, #794): a task
    /// you started, not a side discussion, nor one a channel or trigger started or capped (`wisp_runtime_core::plan`).
    /// A harness that can run Plan so does; one that can't stays read-only. Additive (2026-11-15).
    #[serde(default)]
    pub plan_commands: bool,
    /// with `plan_commands`: the harness can hold the run's shell to read-only in the OS (Claude Code's sandbox:
    /// Seatbelt on macOS, bubblewrap and socat on Linux). Its host sets it from the platform it runs on, so the launch
    /// stays plain data; without it a Plan run stays in the harness's own read-only plan mode (ADR-0135). Additive
    /// (2026-11-26).
    #[serde(default)]
    pub plan_sandbox: bool,
    /// started from a channel with a mode cap: the sandbox keeps the shell off wisp's API
    pub capped: bool,
    /// a task's turn: check what the CLI is and what the sign-in bills to (side runs skip it)
    pub probe: bool,
    /// the program detect found (`HarnessFound::bin`), if any
    pub bin: Option<String>,
    /// the browser its agent drives (`runtime.browser`, resolved for this harness: `browser::resolve`); a headless or a
    /// sandbox's comes as the `browser` MCP server, Claude in Chrome by flag (ADR-0128). Additive (2026-11-26).
    #[serde(default)]
    pub browser: super::browser::Browser,
    /// the task's process may stay up after this turn and take its next one (`runtime.keepRunning`, ADR-0183): a
    /// harness that can launches so (Claude Code: stream-json input); one that can't launches as before. Additive
    /// (2026-12-06).
    #[serde(default)]
    pub keep_running: bool,
    /// a follow-up sent while this turn runs may join it (`runtime.followUpJoins`, ADR-0217): a harness that can take
    /// one mid-turn ([`crate::Harness::joins`]) launches with its input open for the turn (Claude Code: stream-json
    /// input, closed at the result unless `keep_running`); one that can't launches as before. Additive (2026-12-13).
    #[serde(default)]
    pub join: bool,
    /// stream the prose and thoughts as they are written (`HarnessEvent::Delta`, ADR-0221 §2; always, since the feed): a
    /// harness that can launches so (Claude Code: `--include-partial-messages`). Additive (2026-12-18).
    #[serde(default)]
    pub stream: bool,
    /// the agent only talks (a call's, ADR-0242): none of the harness's own tools, only those of `mcp_servers`. A harness
    /// that can't take its tools away runs it in Plan, which every talk run is in. Additive (2026-12-25).
    #[serde(default)]
    pub talk: bool,
    /// with `talk`: it has the tools for a short job, in `mode` (ADR-0277). Additive (2026-12-27).
    #[serde(default)]
    pub works: bool,
}

/// ADR-0183: whether the process `live` launched can run `next` as its next turn, as far as the launch goes: every
/// field that reaches the argv, env or launch files is the same, and the turn's own (its prompt, attachments, prior
/// counters, probe, ids, resume point) are not compared. A fork, a fresh conversation, a run not meant to stay, or
/// grants the process wasn't started with are never the same process. A harness's `next_turn` starts from this and
/// adds what only it knows (the attachments it can carry on stdin).
#[must_use]
pub fn same_process(live: &HarnessRun, next: &HarnessRun) -> bool {
    let turn_own = |r: &HarnessRun| HarnessRun {
        session_id: String::new(),
        turn_id: String::new(),
        prompt: String::new(),
        attachments: Vec::new(),
        resume_id: None,
        resume_at: None,
        prior: None,
        unknown_prior: false,
        probe: false,
        grants: Vec::new(),
        ..r.clone()
    };
    live.keep_running
        && next.keep_running
        && live.session_id == next.session_id
        && !next.fork
        && next.resume_id.is_some()
        && next.grants.iter().all(|g| live.grants.contains(g))
        && turn_own(live) == turn_own(next)
}

impl HarnessRun {
    /// Its permission prompts go to wisp's `approve` MCP tool (a harness with `HarnessInfo::approve_tool`): Edits asks
    /// before what its mode doesn't cover; a task's turn in Full auto (`probe`) has it for the agent's own questions (ADR-0243)
    /// and what the harness still asks about there (ADR-0301), and any other run there (a /btw's, a look at its context, a side discussion's) has none, so what its
    /// gate asks about stays refused. One predicate for the harness that passes the tool and the runtime that tells wisp.mcp to list it, so
    /// the two never drift apart (a listed-nowhere tool stops Claude Code before its first turn).
    #[must_use]
    pub fn approves(&self) -> bool {
        self.mcp_servers.contains_key("wisp")
            && match self.mode {
                Mode::Edits => true,
                Mode::Auto => self.probe && !(self.gate || self.lean || self.side),
                Mode::Plan => false,
            }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum Stdin {
    /// /dev/null
    #[default]
    Null,
    /// written once, then closed (a prompt too long for argv)
    Bytes(Vec<u8>),
    /// kept open: the parser writes to it (JSON-RPC harnesses, stream-json input)
    Pipe,
    /// written first, then kept open for the parser's writes: a JSON-RPC harness whose agent waits for the client's
    /// first request (ACP's `initialize`, ADR-0158). Additive (2026-12-02).
    Stream(Vec<u8>),
}

/// The launch file a harness's MCP servers go in when its CLI reads them from a file (Claude's `--mcp-config`, Copilot's
/// `--additional-mcp-config @…`): a connector's secret env and the run's wisp token never go on argv, where any local
/// user reads them (`ps`; ADR-0116, audit I IS3).
pub const MCP_CONFIG_FILE: &str = "wisp-mcp.json";

/// A file the runtime writes before spawning and removes after the run (an MCP config, a prompt file). The runtime
/// writes it 0600 in a 0700 folder of the run's own (ADR-0116): it may hold secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchFile {
    /// relative: under the run's private temp folder; the runtime puts `{tmp}` in argv/env for it
    pub path: String,
    pub contents: String,
}

/// What to spawn for a run. Plain data: the runtime spawns it through wisp-proc.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    /// added to the inherited env (run env + account env are merged by the runtime first)
    pub env: BTreeMap<String, String>,
    pub env_remove: Vec<String>,
    pub cwd: String,
    pub stdin: Stdin,
    /// run on a pseudo-terminal (a CLI that only streams on a tty)
    pub pty: bool,
    pub files: Vec<LaunchFile>,
    /// how long Stop waits after `StopHow::Interrupt` before terminating the tree
    pub stop_grace_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopHow {
    /// SIGINT the process (the CLI ends its turn and prints a result)
    Interrupt,
    /// SIGTERM the tree, SIGKILL after the grace
    Terminate,
}

/// How the process ended (v1 spawnJsonl's `onClose`; the same fields as wisp-harness-kit's `Exit`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exit {
    pub code: Option<i32>,
    pub signal: Option<String>,
    /// its last 8000 characters of stderr, trimmed
    pub stderr: String,
    /// killed by `stop()` or a signal
    pub stopped: bool,
    /// killed by `stop()` only (Windows reports a killed child as an ordinary exit code)
    pub stop_requested: bool,
}

/// What a parser hears. Lines arrive without their trailing newline, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParserInput<'a> {
    Stdout(&'a str),
    Stderr(&'a str),
    /// the user pressed Stop (the parser may answer with a stdin write or a `StopHow`)
    Stop,
    /// a live approval or an ask came back, for harnesses that take it on stdin
    Reply {
        id: &'a str,
        body: &'a Value,
    },
    /// the process exited; the parser emits its final `Result` now if it hasn't
    Exit(&'a Exit),
    /// ADR-0217: a follow-up for the turn under way, on a run whose harness [`crate::Harness::joins`]: the driver writes
    /// what hands it to the CLI (a user line, a steer request), or nothing when it can't now (the follow-up then waits
    /// for the turn to end). The CLI's echo of it is a [`crate::HarnessEvent::UserMessage`]. Additive (2026-12-13).
    Join(&'a str),
}

/// What a parser asks for in answer to one input.
#[derive(Debug, Default, PartialEq)]
pub struct ParserOutput {
    pub events: Vec<HarnessEvent>,
    /// bytes to write to stdin (with `Stdin::Pipe`), in order
    pub writes: Vec<Vec<u8>>,
    pub close_stdin: bool,
    pub stop: Option<StopHow>,
}

impl ParserOutput {
    pub fn emit(&mut self, e: HarnessEvent) {
        self.events.push(e);
    }
    pub fn write(&mut self, bytes: impl Into<Vec<u8>>) {
        self.writes.push(bytes.into());
    }
}

/// A sans-IO parser for one run: no clock, no files, no sockets. Must emit exactly one `Result`, by
/// `Exit` at the latest (the runtime makes one up from stderr if it doesn't, and logs that).
pub trait HarnessParser: Send {
    fn on(&mut self, input: ParserInput<'_>, now_ms: i64, out: &mut ParserOutput);
}

/// What the runtime drives for one run. Async only so a harness can run its parser's disk steps (through
/// `sys`, never directly) in order; it must not block, and must not hold `sys` calls across inputs.
pub trait RunDriver: Send {
    fn on<'a>(&'a mut self, input: ParserInput<'a>, now_ms: i64, sys: &'a dyn HarnessSys, out: &'a mut ParserOutput) -> BoxFuture<'a, ()>;
}

/// A pure parser as a driver (no disk steps).
pub fn pure(parser: impl HarnessParser + 'static) -> Box<dyn RunDriver> {
    Box::new(Pure(parser))
}

struct Pure<P>(P);

impl<P: HarnessParser> RunDriver for Pure<P> {
    fn on<'a>(&'a mut self, input: ParserInput<'a>, now_ms: i64, _sys: &'a dyn HarnessSys, out: &'a mut ParserOutput) -> BoxFuture<'a, ()> {
        self.0.on(input, now_ms, out);
        Box::pin(std::future::ready(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live() -> HarnessRun {
        HarnessRun {
            session_id: "t1".into(),
            turn_id: "u1".into(),
            prompt: "first".into(),
            cwd: "/p".into(),
            model: "opus".into(),
            keep_running: true,
            ..HarnessRun::default()
        }
    }

    fn next() -> HarnessRun {
        HarnessRun {
            turn_id: "u2".into(),
            prompt: "second".into(),
            resume_id: Some("c1".into()),
            prior: Some(serde_json::json!({ "costUsd": 1 })),
            probe: true,
            ..live()
        }
    }

    /// ADR-0183: the next turn's own fields (prompt, ids, prior counters, probe) never start a new process.
    #[test]
    fn same_process_ignores_the_turns_own_fields() {
        assert!(same_process(&live(), &next()));
        let with_grant = HarnessRun { grants: vec!["Bash(npm test)".into()], ..live() };
        assert!(same_process(&with_grant, &next()), "fewer grants than the process has is fine");
    }

    /// Anything that reaches the argv, env or files, a fork, a fresh conversation or a new grant is a new process.
    #[test]
    fn same_process_refuses_what_the_launch_reads() {
        let l = live();
        for (why, n) in [
            ("model", HarnessRun { model: "sonnet".into(), ..next() }),
            ("mode", HarnessRun { mode: Mode::Plan, ..next() }),
            ("folder", HarnessRun { cwd: "/q".into(), ..next() }),
            ("system prompt", HarnessRun { system_prompt: "new".into(), ..next() }),
            ("account", HarnessRun { account_env: BTreeMap::from([("CLAUDE_CONFIG_DIR".into(), "/a".into())]), ..next() }),
            ("fork", HarnessRun { fork: true, ..next() }),
            ("fresh thread", HarnessRun { resume_id: None, ..next() }),
            ("new grant", HarnessRun { grants: vec!["Bash(rm x)".into()], ..next() }),
            ("not kept", HarnessRun { keep_running: false, ..next() }),
            ("other task", HarnessRun { session_id: "t2".into(), ..next() }),
        ] {
            assert!(!same_process(&l, &n), "{why}");
        }
        assert!(!same_process(&HarnessRun { keep_running: false, ..live() }, &next()), "a process not launched to stay");
    }
}
