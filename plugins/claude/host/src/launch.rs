//! What to spawn for a Claude Code run (v1 adapters/claude.js `run()`): `claude -p --output-format
//! stream-json …`, the prompt on stdin. Plain data from a [`HarnessRun`]; no I/O.

use std::collections::BTreeSet;

use wisp_harness_kit::protocol::{ASK_TIMEOUT_MS, OWN_MCP_SERVERS};
use wisp_runtime_api::harness::browser::Browser;
use wisp_runtime_api::harness::{HarnessRun, Launch, LaunchFile, MCP_CONFIG_FILE, Stdin};
use wisp_runtime_api::model::{Attachment, Mode};

/// The program when detect found none and `WISP_CLAUDE_BIN` isn't set.
pub const DEFAULT_BIN: &str = "claude";

/// Its own tools wisp's gate always asks about (v1 claude.js:26): a /btw's and a probe's, which only answer.
const GATED: [&str; 5] = ["Edit", "MultiEdit", "Write", "NotebookEdit", "Bash"];
/// What a side discussion runs without asking, in Edits too: it has its main task's access (ADR-0239).
const SIDE_FREE: [&str; 3] = ["Bash", "WebFetch", "WebSearch"];
/// A side run that only answers (v1 claude.js:21).
const LEAN: [&str; 7] =
    ["--tools", "", "--strict-mcp-config", "--setting-sources", "user", "--disable-slash-commands", "--no-session-persistence"];
/// A run that only talks (`HarnessRun::talk`, ADR-0242): no tools but wisp's and Read, which is how it sees what the user
/// puts on the call (ADR-0269); none of the project's hooks, servers or skills. Less to read, too, before its first word.
const TALK: [&str; 6] = ["--tools", "Read", "--strict-mcp-config", "--setting-sources", "user", "--disable-slash-commands"];
/// One that does short jobs too (`HarnessRun::works`, ADR-0277): the tools for that, and the project's own rules and hooks,
/// which hold here as in any task. No agents of its own and no skills: a long job is a helper's.
const WORKS: [&str; 4] = ["--tools", "Read,Edit,Write,Bash,Glob,Grep", "--strict-mcp-config", "--disable-slash-commands"];
/// A repo the user hasn't trusted: none of its hooks or MCP servers (v1 claude.js:25).
const UNTRUSTED: [&str; 3] = ["--setting-sources", "user", "--strict-mcp-config"];
/// A parent Claude Code session must not leak into the child (v1 pty.js:131), nor costly extras (:135).
pub const ENV_REMOVE: [&str; 10] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_PID",
    "CLAUDE_CODE_AGENT_PROGRESS_SUMMARIES",
];
const SUBAGENT_MODELS: [&str; 2] = ["haiku", "sonnet"];
pub const APPROVE_TOOL: &str = "mcp__wisp__approve";
/// Claude Code's own way in and out of Plan mode: a task's mode is the user's to change, in wisp.
const PLAN_TOOLS: [&str; 2] = ["EnterPlanMode", "ExitPlanMode"];
/// Claude Code's own wake-ups and session crons: under `-p` the process ends with the turn, so they never fire. Off
/// where wisp's server gives the agent `resume_later`, wisp's scheduler, which brings it back.
pub const WAKE_TOOLS: [&str; 4] = ["ScheduleWakeup", "CronCreate", "CronDelete", "CronList"];
/// Claude in Chrome's tools (`--chrome`): allowed with the rest of the run's MCP servers, or in Edits every navigate,
/// click and screenshot would wait on wisp's approval card.
pub const CHROME_TOOLS: &str = "mcp__claude-in-chrome";
/// Plan that runs commands (`HarnessRun::plan_commands`, v1 #794): Claude Code's own plan mode refuses any command
/// with a side effect, so the run goes without prompts and only these file-editing tools are off (v1 `EDIT_TOOLS`).
pub const EDIT_TOOLS: [&str; 4] = ["Edit", "MultiEdit", "Write", "NotebookEdit"];
/// What the agent hears in Plan that runs commands (v1 runner.js `PLAN_NOTE`), after wisp's system prompt.
pub const PLAN_NOTE: &str = "\n\n# Plan mode\n\nThis task is in Plan mode: you can't change the project's files. The file-editing tools are off, and your shell runs in a read-only sandbox: a write into the project, the added folders or your home fails by design (\"operation not permitted\"). Don't try to work around it. /tmp is writable, for builds, tests and scratch files. Everything else is yours: run commands, tests, builds and the app, read logs, use wisp's tools and the connectors. Don't hand the user a command to run that you could run yourself: run it and report what it showed. End with the plan: what to change, where, and why.\n";

pub(crate) fn permission_mode(mode: Mode) -> &'static str {
    match mode {
        Mode::Plan => "plan",
        Mode::Edits => "acceptEdits",
        Mode::Auto => "bypassPermissions",
    }
}

/// v1 common.js `attachmentNote`, with Claude Code's own words for how to read them.
fn attachment_note(files: &[Attachment]) -> String {
    let with_path: Vec<&Attachment> = files.iter().filter(|f| f.path.is_some()).collect();
    if with_path.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = with_path
        .iter()
        .map(|f| format!("- {}  ({}, {})", f.path.as_deref().unwrap_or_default(), f.mime, wisp_harness_kit::protocol::size_words(f.size)))
        .collect();
    format!(
        "\n\n<attachments>\nThe user attached these files. Read images and PDFs with the Read tool; for video/audio/other formats use the shell (e.g. ffmpeg, ffprobe) if needed.\n{}\n</attachments>",
        lines.join("\n")
    )
}

fn dir_of(p: &str) -> String {
    match p.rfind(['/', '\\']) {
        Some(0) => "/".to_owned(),
        Some(i) => p[..i].to_owned(),
        None => ".".to_owned(),
    }
}

/// The wisp binary the offload hook runs (this process: the hook is `wisp hook offload`, no Node in v2).
fn wisp_exe() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.display().to_string())
}

/// Claude Code's `PreToolUse` hook that notes which Bash commands run in the foreground (`wisp hook offload`), for
/// [`with_shell`] to send their long output to a file (ADR-0079, ADR-0302): only when the run names a folder for it (`WISP_OFFLOAD_DIR`, set by wisp.threads), never for a lean side run (it only
/// answers).
fn offload_hook(run: &HarnessRun) -> Option<serde_json::Value> {
    run.env.get(wisp_runtime_api::points::OFFLOAD_DIR_ENV).filter(|d| !d.is_empty() && !run.lean)?;
    let exe = wisp_exe()?;
    let command = format!("\"{}\" hook offload", exe.replace('"', "\\\""));
    Some(
        serde_json::json!({ "PreToolUse": [{ "matcher": "Bash|Monitor", "hooks": [{ "type": "command", "command": command, "timeout": 10 }] }] }),
    )
}

/// The program Claude Code runs each command through once it may run (`CLAUDE_CODE_SHELL_PREFIX`).
pub const SHELL_PREFIX_ENV: &str = "CLAUDE_CODE_SHELL_PREFIX";

/// The script `shell` is: wisp's step, or the line as it is when this wisp is gone (an update moved it).
#[cfg(unix)]
pub(crate) fn shell_script() -> Option<String> {
    let exe = wisp_exe()?.replace('\'', r"'\''");
    Some(format!(
        "#!/bin/sh\nw='{exe}'\n[ -x \"$w\" ] && exec \"$w\" hook shell \"$1\"\ncase \"$SHELL\" in */bash|*/zsh) exec \"$SHELL\" -c \"$1\" ;; esac\nexec bash -c \"$1\"\n"
    ))
}

/// `launch` with its commands run through `shell`, so Claude Code judges each as the agent wrote it (ADR-0302). Not for
/// a run without the offload, nor over a prefix of the user's own. Claude Code reads what follows ` -` in a prefix as its
/// arguments: a path with that in it can't be one.
pub fn with_shell(mut launch: Launch, run: &HarnessRun, shell: Option<&str>) -> Launch {
    let theirs = std::env::var_os(SHELL_PREFIX_ENV).is_some() || run.account_env.contains_key(SHELL_PREFIX_ENV);
    if let Some(shell) = shell.filter(|s| !theirs && !s.contains(" -"))
        && offload_hook(run).is_some()
    {
        launch.env.insert(SHELL_PREFIX_ENV.to_owned(), shell.to_owned());
    }
    launch
}

/// Plan that runs commands holds its shell read-only in the OS (ADR-0135): the prompt alone was all that kept a
/// `sed -i` or a `git commit` out of the project. Claude Code's sandbox writes only to the run's folders and the temp
/// folder; denying the folders leaves /tmp (and the run's `{tmp}`), and $HOME was never writable in it. Unsandboxed
/// retries are off, so a refused write stays refused.
fn plan_sandbox(deny: &[String]) -> serde_json::Value {
    serde_json::json!({
        "enabled": true,
        "autoAllowBashIfSandboxed": true,
        "allowUnsandboxedCommands": false,
        "filesystem": { "denyWrite": deny },
    })
}

/// One --settings: the gate's ask rules, the hook that sends long Bash output to a file (ADR-0079), and Plan's
/// read-only sandbox (`sandbox`: the folders it may not write).
fn settings(run: &HarnessRun, sandbox: Option<&[String]>) -> Option<String> {
    let mut s = serde_json::Map::new();
    if let Some(deny) = sandbox {
        s.insert("sandbox".into(), plan_sandbox(deny));
    }
    if run.gate {
        s.insert("permissions".into(), serde_json::json!({ "ask": GATED }));
    }
    if let Some(hook) = offload_hook(run) {
        s.insert("hooks".into(), hook);
    }
    (!s.is_empty()).then(|| serde_json::Value::Object(s).to_string())
}

/// `--resume`, and for a fork `--fork-session`: a fork from an earlier turn ends its copy where that turn did, and a
/// forked task's copy is its own conversation from now on, saved, or its next turn resumes nothing (a /btw's or a
/// probe's copy is thrown away).
fn resume(run: &HarnessRun, args: &mut Vec<String>) {
    let Some(r) = run.resume_id.as_ref().filter(|r| !r.is_empty()) else { return };
    args.push("--resume".into());
    args.push(r.clone());
    if !run.fork {
        return;
    }
    args.push("--fork-session".into());
    if let Some(at) = run.resume_at.as_ref().filter(|a| !a.is_empty()) {
        args.push("--resume-session-at".into());
        args.push(at.clone());
    }
    if !run.fork_keep {
        args.push("--no-session-persistence".into());
    }
}

/// Claude in Chrome turns itself on only in interactive sessions; `-p` needs `--chrome` (v1 claude.js). A headless or a
/// sandbox's browser is the run's `browser` MCP server instead (ADR-0128); a lean side run has no tools at all. The
/// runtime never hands a sandbox's run Chrome: a sandbox has no Chrome of the user's. True: Claude in Chrome is on.
fn chrome_flag(run: &HarnessRun, args: &mut Vec<String>) -> bool {
    if run.lean {
        return false;
    }
    match run.browser {
        Browser::Chrome => args.push("--chrome".into()),
        Browser::Off => args.push("--no-chrome".into()),
        Browser::Default | Browser::Headless | Browser::Sandbox => {}
    }
    run.browser == Browser::Chrome
}

/// `--add-dir`: the run's folders and each attachment's, once each.
fn add_dirs(run: &HarnessRun) -> Vec<String> {
    let mut seen = BTreeSet::new();
    run.dirs
        .iter()
        .cloned()
        .chain(run.attachments.iter().filter_map(|a| a.path.as_deref().map(dir_of)))
        .filter(|d| seen.insert(d.clone()))
        .collect()
}

/// Its built-in subagents would bypass the user's team; Plan that runs commands has its edit tools off; its own
/// schedulers die with the turn, so it waits with wisp's `resume_later`.
fn blocked_tools(run: &HarnessRun, plan_runs: bool) -> Vec<&'static str> {
    if run.delegating { vec!["Task", "Agent", "Workflow"] } else { Vec::new() }
        .into_iter()
        .chain(EDIT_TOOLS.into_iter().filter(|_| plan_runs))
        // Full auto passes `approve` for its questions (ADR-0243), which offers these too: nobody is there to leave Plan
        .chain(PLAN_TOOLS.into_iter().filter(|_| run.mode == Mode::Auto && run.approves()))
        .chain(WAKE_TOOLS.into_iter().filter(|_| run.mcp_servers.contains_key("wisp")))
        .collect()
}

/// The launch for `run`, with `bin` the program to start.
pub fn launch(run: &HarnessRun, bin: &str) -> Launch {
    // Plan that runs commands: a task you started (the runtime says), never past a /btw's gate, and only
    // where the OS holds its shell read-only (else Claude Code's own plan mode: never an unsandboxed bypass)
    let plan_runs = run.plan_commands && run.plan_sandbox && run.mode == Mode::Plan && !run.gate;
    let dirs = add_dirs(run);
    let deny: Vec<String> = std::iter::once(run.cwd.clone()).chain(dirs.iter().filter(|d| **d != run.cwd).cloned()).collect();
    let mut args: Vec<String> = vec!["-p".into(), "--output-format".into(), "stream-json".into()];
    args.push(if run.lean || run.talk { "--system-prompt" } else { "--append-system-prompt" }.into());
    args.push(if plan_runs { format!("{}{PLAN_NOTE}", run.system_prompt) } else { run.system_prompt.clone() });
    args.push("--permission-mode".into());
    args.push(
        // one that only talks has no tool to hold back, and plan mode would tell it to write a plan
        if run.gate || (run.talk && !run.works) {
            "default"
        } else if plan_runs {
            "bypassPermissions"
        } else {
            permission_mode(run.mode)
        }
        .into(),
    );
    if let Some(s) = settings(run, plan_runs.then_some(deny.as_slice())) {
        args.push("--settings".into());
        args.push(s);
    }
    if run.lean {
        args.extend(LEAN.iter().map(|s| (*s).to_owned()));
    } else if run.talk && run.works {
        let theirs = UNTRUSTED[..2].iter().filter(|_| run.untrusted);
        args.extend(WORKS.iter().chain(theirs).map(|s| (*s).to_owned()));
    } else if run.talk {
        args.extend(TALK.iter().map(|s| (*s).to_owned()));
    } else if run.untrusted {
        args.extend(UNTRUSTED.iter().map(|s| (*s).to_owned()));
    } else if plan_runs {
        // a project's own MCP servers write outside the sandbox: only the run's (`--mcp-config`) start
        args.push("--strict-mcp-config".into());
    }
    let chrome = chrome_flag(run, &mut args);
    let compact = run.prompt.trim().strip_prefix("/compact").is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace));
    if run.skills == "off" && !run.lean && !run.talk && !compact {
        args.push("--disable-slash-commands".into());
    }
    for (flag, v) in [("--model", &run.model), ("--effort", &run.effort)] {
        if !v.is_empty() {
            args.push(flag.into());
            args.push(v.clone());
        }
    }
    resume(run, &mut args);
    // as a file of the run's own (0600), never inline: a connector's secret env and the run's wisp token on argv are
    // anyone's to read with `ps` (ADR-0116, audit I IS3)
    let mut files = Vec::new();
    if !run.mcp_servers.is_empty() {
        args.push("--mcp-config".into());
        args.push(format!("{{tmp}}/{MCP_CONFIG_FILE}"));
        files.push(LaunchFile { path: MCP_CONFIG_FILE.into(), contents: serde_json::json!({ "mcpServers": run.mcp_servers }).to_string() });
    }
    if run.approves() {
        args.extend(["--permission-prompt-tool".into(), APPROVE_TOOL.into()]);
    }
    let free = SIDE_FREE.iter().filter(|_| run.side && !run.talk).map(|t| (*t).to_owned());
    // wisp's own servers run without a card; a connector's tools ask through the approval tool in Edits (allowed, every
    // one of a user's servers ran unasked there), and Full auto asks nothing anyway
    let allowed: Vec<String> = run
        .mcp_servers
        .keys()
        .filter(|n| OWN_MCP_SERVERS.contains(&n.as_str()))
        .map(|n| format!("mcp__{n}"))
        .chain(chrome.then(|| CHROME_TOOLS.to_owned()))
        .chain(run.grants.iter().cloned())
        .chain(free)
        .collect();
    if !allowed.is_empty() {
        args.push("--allowedTools".into());
        args.extend(allowed);
    }
    let off = blocked_tools(run, plan_runs);
    if !off.is_empty() {
        args.push("--disallowedTools".into());
        args.extend(off.into_iter().map(str::to_owned));
    }
    if !dirs.is_empty() {
        args.push("--add-dir".into());
        args.extend(dirs);
    }
    // `--verbose` ends the variadic flags above; ADR-0221 §2: a streaming run also gets the prose and thoughts as
    // they're written (`stream_event` lines), not only each whole message
    args.extend(std::iter::once("--verbose").chain(run.stream.then_some("--include-partial-messages")).map(str::to_owned));
    let mut env = std::collections::BTreeMap::new();
    // Claude Code gives up on an HTTP MCP call after 60 s ("The operation timed out."): `ask_user`, `delegate` and a
    // waiting `wisp_launch` wait far longer, and an answer sent after that reached no one (v1 claude.js set it too)
    env.insert("MCP_TOOL_TIMEOUT".to_owned(), ASK_TIMEOUT_MS.to_string());
    if SUBAGENT_MODELS.contains(&run.subagent_model.as_str()) {
        env.insert("CLAUDE_CODE_SUBAGENT_MODEL".to_owned(), run.subagent_model.clone());
        env.insert("CLAUDE_CODE_WORKFLOW_SUBAGENT_MODEL".to_owned(), run.subagent_model.clone());
    }
    // without the CLI's nonessential traffic (v1 lean.js: a lean side run, or a task Settings or the task made lean)
    if run.quiet {
        env.insert("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".to_owned(), "1".to_owned());
    }
    let prompt = format!("{}{}", run.prompt, attachment_note(&run.attachments));
    let stdin = turn_input(run, &mut args, prompt);
    Launch {
        program: bin.to_owned(),
        args,
        env,
        env_remove: ENV_REMOVE.iter().map(|s| (*s).to_owned()).collect(),
        cwd: run.cwd.clone(),
        stdin,
        files,
        ..Launch::default()
    }
}

/// ADR-0183: a process that stays for the next turn reads its turns as stream-json user lines on an open stdin;
/// otherwise the prompt is written once and stdin closed. ADR-0217: a turn a follow-up may join reads stream-json too,
/// and echoes each user line it takes (`--replay-user-messages`), so the runtime knows when the CLI read one.
fn turn_input(run: &HarnessRun, args: &mut Vec<String>, prompt: String) -> Stdin {
    if run.keep_running || run.join {
        let mut flags = vec!["--input-format".to_owned(), "stream-json".to_owned()];
        if run.join {
            flags.push("--replay-user-messages".to_owned());
        }
        args.splice(1..1, flags);
        Stdin::Stream(user_line(&prompt))
    } else {
        Stdin::Bytes(prompt.into_bytes())
    }
}

/// One turn's prompt as Claude Code's stream-json input reads it: a `user` message on its own line.
fn user_line(prompt: &str) -> Vec<u8> {
    let msg = serde_json::json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "text", "text": prompt }] } });
    format!("{msg}\n").into_bytes()
}

/// ADR-0217: a follow-up for the turn running on a process launched with `join`: the next user line, which Claude Code
/// reads into the running turn (after the tool call under way) or, the turn's answer already on its way, as its next turn.
pub fn join_line(text: &str) -> Vec<u8> {
    user_line(text)
}

/// ADR-0183: Claude Code's stream-json `interrupt` control request: the turn ends with its result (what it said so far)
/// and the process reads the next user line.
pub fn interrupt_line() -> Vec<u8> {
    let msg = serde_json::json!({ "type": "control_request", "request_id": "wisp-interrupt", "request": { "subtype": "interrupt" } });
    format!("{msg}\n").into_bytes()
}

/// ADR-0183: `next` as the next user line of the process `live` launched, when that process can run it: the same
/// launch (`same_process`), its attachments' folders among those the process was given or inside one, and not a slash command
/// (`/compact` changes the flags, and Claude Code reads a command on stdin as text).
pub fn next_turn(live: &HarnessRun, next: &HarnessRun) -> Option<Vec<u8>> {
    let had = add_dirs(live);
    let given = |d: &String| had.iter().any(|h| std::path::Path::new(d).starts_with(h));
    let fits = wisp_runtime_api::harness::same_process(live, next)
        && !next.lean
        && !next.prompt.trim_start().starts_with('/')
        && add_dirs(next).iter().all(given);
    fits.then(|| user_line(&format!("{}{}", next.prompt, attachment_note(&next.attachments))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> HarnessRun {
        HarnessRun { prompt: "fix the login".into(), cwd: "/w".into(), system_prompt: "SYS".into(), ..HarnessRun::default() }
    }

    #[test]
    fn a_plain_run_is_v1s_argv_with_the_prompt_on_stdin() {
        let l = launch(&run(), "claude");
        assert_eq!(l.program, "claude");
        assert_eq!(
            l.args,
            [
                "-p",
                "--output-format",
                "stream-json",
                "--append-system-prompt",
                "SYS",
                "--permission-mode",
                "bypassPermissions",
                "--verbose"
            ]
        );
        assert_eq!(l.stdin, Stdin::Bytes(b"fix the login".to_vec()));
        assert_eq!(l.cwd, "/w");
        assert!(l.env_remove.iter().any(|k| k == "CLAUDECODE"));
    }

    #[test]
    fn a_streaming_run_asks_for_partial_messages() {
        let l = launch(&HarnessRun { stream: true, ..run() }, "claude");
        assert_eq!(l.args.last().map(String::as_str), Some("--include-partial-messages"));
        assert!(!launch(&run(), "claude").args.iter().any(|a| a == "--include-partial-messages"));
    }

    #[test]
    fn flags_follow_the_run() {
        let mut r = run();
        r.mode = Mode::Edits;
        r.model = "opus".into();
        r.effort = "high".into();
        r.resume_id = Some("c1".into());
        r.fork = true;
        r.mcp_servers.insert("wisp".into(), serde_json::json!({"command": "x"}));
        r.delegating = true;
        r.dirs = vec!["/a".into()];
        r.attachments =
            vec![Attachment { path: Some("/up/pic.png".into()), mime: "image/png".into(), size: 3000, ..Attachment::default() }];
        let a = launch(&r, "/bin/claude").args.join(" ");
        assert!(a.contains(
            "--permission-mode acceptEdits --model opus --effort high --resume c1 --fork-session --no-session-persistence --mcp-config"
        ));
        assert!(a.contains("--permission-prompt-tool mcp__wisp__approve --allowedTools mcp__wisp --disallowedTools Task Agent Workflow ScheduleWakeup CronCreate CronDelete CronList --add-dir /a /up --verbose"));
        assert!(a.contains("--mcp-config {tmp}/wisp-mcp.json --permission-prompt-tool"), "a file of the run's own: {a}");
        // a forked task's first run keeps its copy (audit fork-claude-session-lost: its next turn resumed a session
        // that was never written); a /btw's copy (above) is thrown away
        let kept = launch(&HarnessRun { fork_keep: true, ..r.clone() }, "claude").args.join(" ");
        assert!(kept.contains("--resume c1 --fork-session --mcp-config"), "{kept}");
        assert!(!kept.contains("--no-session-persistence"), "{kept}");
        let Stdin::Bytes(b) = launch(&r, "claude").stdin else { panic!("stdin") };
        assert!(String::from_utf8_lossy(&b).contains("- /up/pic.png  (image/png, 3 KB)"));
        // a 13-byte file is 13 B, not "1 KB" (audit B #19)
        r.attachments = vec![Attachment { path: Some("/up/a.txt".into()), mime: "text/plain".into(), size: 13, ..Attachment::default() }];
        let Stdin::Bytes(b) = launch(&r, "claude").stdin else { panic!("stdin") };
        assert!(String::from_utf8_lossy(&b).contains("- /up/a.txt  (text/plain, 13 B)"));
    }

    /// Audit fork-turn-includes-later: a fork from a turn before the latest ends its copy where that turn did
    /// (`--resume-session-at`, with `--fork-session`); a fork from the latest turn names no point.
    #[test]
    fn a_fork_at_an_earlier_turn_resumes_the_conversation_at_that_turn() {
        let at = HarnessRun { resume_id: Some("c1".into()), fork: true, fork_keep: true, resume_at: Some("msg-7".into()), ..run() };
        let a = launch(&at, "claude").args.join(" ");
        assert!(a.contains("--resume c1 --fork-session --resume-session-at msg-7"), "{a}");
        let latest = launch(&HarnessRun { resume_at: None, ..at.clone() }, "claude").args;
        assert!(!latest.iter().any(|x| x == "--resume-session-at"));
        let plain = launch(&HarnessRun { fork: false, ..at }, "claude").args;
        assert!(!plain.iter().any(|x| x == "--resume-session-at"), "only a fork ends its copy early");
    }

    /// ADR-0302: the prefix comes with the offload, and only where Claude Code takes the path as one program.
    #[test]
    fn a_run_with_an_offload_folder_runs_its_commands_through_wisps_shell() {
        let prefix = |r: &HarnessRun, shell| super::with_shell(launch(r, "claude"), r, shell).env.get(super::SHELL_PREFIX_ENV).cloned();
        let mut r = run();
        assert_eq!(prefix(&r, Some("/h/shell")), None, "no folder");
        r.env.insert(wisp_runtime_api::points::OFFLOAD_DIR_ENV.into(), "/h/out/t1".into());
        assert_eq!(prefix(&r, Some("/h o/shell")).as_deref(), Some("/h o/shell"));
        assert_eq!(prefix(&r, Some("/h -o/shell")), None);
        assert_eq!(prefix(&r, None), None);
        r.account_env.insert(super::SHELL_PREFIX_ENV.into(), "/mine".into());
        assert_eq!(prefix(&r, Some("/h/shell")), None, "the user's own stays");
    }

    /// ADR-0079: a run that names an offload folder gets the `PreToolUse` hook on Bash, beside the gate's rules in the
    /// one --settings; a lean run and a run without the folder get none.
    #[test]
    fn a_run_with_an_offload_folder_gets_the_bash_hook() {
        let settings = |r: &HarnessRun| {
            launch(r, "claude")
                .args
                .windows(2)
                .find(|w| w[0] == "--settings")
                .map(|w| serde_json::from_str::<serde_json::Value>(&w[1]).unwrap())
        };
        assert_eq!(settings(&run()), None);
        let mut r = run();
        r.env.insert(wisp_runtime_api::points::OFFLOAD_DIR_ENV.into(), "/home/.wisp/threads/out/t1".into());
        r.gate = true;
        let s = settings(&r).unwrap();
        let hook = &s["hooks"]["PreToolUse"][0];
        assert_eq!(hook["matcher"], "Bash|Monitor", "a Monitor's command looks like Bash to a hook on Bash alone");
        assert!(hook["hooks"][0]["command"].as_str().unwrap().ends_with("\" hook offload"));
        assert!(s["permissions"]["ask"].is_array(), "the gate's rules stay in the same --settings");
        assert_eq!(launch(&r, "claude").args.iter().filter(|a| *a == "--settings").count(), 1);
        r.lean = true;
        r.gate = false;
        assert_eq!(settings(&r), None, "a lean run only answers");
    }

    #[test]
    fn gate_lean_and_skills() {
        let mut r = run();
        r.gate = true;
        r.skills = "off".into();
        let a = launch(&r, "claude").args;
        assert!(a.windows(2).any(|w| w == ["--permission-mode", "default"]));
        assert!(a.iter().any(|x| x == "--disable-slash-commands"));
        r.prompt = "/compact".into();
        assert!(!launch(&r, "claude").args.iter().any(|x| x == "--disable-slash-commands"));
        let mut l = run();
        l.lean = true;
        let a = launch(&l, "claude").args;
        assert_eq!(a[3], "--system-prompt");
        assert!(a.iter().any(|x| x == "--strict-mcp-config"));
    }

    /// ADR-0239: nothing a side discussion does waits on wisp: no ask rules on its writes, its commands and web tools
    /// allowed in Edits too. A /btw's gate still asks about everything (it only answers).
    #[test]
    fn a_side_discussion_writes_and_runs_commands_without_asking() {
        let mut side = HarnessRun { side: true, mode: Mode::Edits, ..run() };
        side.mcp_servers.insert("wisp".into(), serde_json::json!({"command": "x"}));
        let a = launch(&side, "claude").args;
        assert!(!flag(&a, "--settings").contains("\"ask\""), "no ask rules: {a:?}");
        assert_eq!(flag(&a, "--permission-mode"), "acceptEdits");
        let allowed = after(&a, "--allowedTools");
        for t in ["Bash", "WebFetch", "WebSearch"] {
            assert!(allowed.iter().any(|x| x == t), "{t} runs without a card: {allowed:?}");
        }
        let full = launch(&HarnessRun { mode: Mode::Auto, ..side.clone() }, "claude").args;
        assert_eq!(flag(&full, "--permission-mode"), "bypassPermissions");
        assert!(!full.iter().any(|x| x == "--permission-prompt-tool"), "Full auto asks nothing");
        let btw = launch(&HarnessRun { side: false, gate: true, mode: Mode::Plan, ..side }, "claude").args;
        let s: serde_json::Value = serde_json::from_str(flag(&btw, "--settings")).unwrap();
        assert_eq!(s["permissions"]["ask"], serde_json::json!(GATED), "a /btw's gate is as it was");
        assert!(!after(&btw, "--allowedTools").iter().any(|x| x == "Bash"));
    }

    fn flag<'a>(a: &'a [String], f: &str) -> &'a str {
        a.iter().position(|x| x == f).and_then(|i| a.get(i + 1)).map_or("", String::as_str)
    }

    fn after(a: &[String], f: &str) -> Vec<String> {
        let Some(i) = a.iter().position(|x| x == f) else { return Vec::new() };
        a[i + 1..].iter().take_while(|x| !x.starts_with("--")).cloned().collect()
    }

    /// v1 #794 test/plan-mode.test.js: Plan with `plan_commands` runs without prompts, its edit tools off and the Plan
    /// note told; without it, Claude Code's own read-only plan mode; a /btw's gate wins; only Plan.
    #[test]
    fn plan_that_runs_commands_has_no_prompts_its_edit_tools_off_and_the_plan_note_v1_794() {
        let strict = launch(&HarnessRun { mode: Mode::Plan, plan_sandbox: true, ..run() }, "claude").args;
        assert_eq!(flag(&strict, "--permission-mode"), "plan");
        assert!(!strict.iter().any(|x| x == "--disallowedTools" || x == "--settings" || x == "--strict-mcp-config"));
        assert!(!flag(&strict, "--append-system-prompt").contains("# Plan mode"));

        let mut open = HarnessRun { mode: Mode::Plan, plan_commands: true, plan_sandbox: true, delegating: true, ..run() };
        open.mcp_servers.insert("wisp".into(), serde_json::json!({ "type": "http", "url": "http://x/api/mcp" }));
        open.dirs = vec!["/a".into(), "/w".into()];
        open.attachments =
            vec![Attachment { path: Some("/up/pic.png".into()), mime: "image/png".into(), size: 3, ..Attachment::default() }];
        let open = launch(&open, "claude").args;
        assert_eq!(flag(&open, "--permission-mode"), "bypassPermissions", "Claude Code's plan mode refuses commands with side effects");
        assert_eq!(
            after(&open, "--disallowedTools"),
            [
                "Task",
                "Agent",
                "Workflow",
                "Edit",
                "MultiEdit",
                "Write",
                "NotebookEdit",
                "ScheduleWakeup",
                "CronCreate",
                "CronDelete",
                "CronList"
            ]
        );
        let sys = flag(&open, "--append-system-prompt");
        assert!(sys.starts_with("SYS\n\n# Plan mode\n\n"), "{sys}");
        assert!(sys.contains("can't change the project's files") && sys.contains("run commands, tests, builds and the app"));
        assert!(sys.contains("operation not permitted") && sys.contains("/tmp is writable"), "{sys}");
        // ADR-0135: the shell can't write the project, an added folder or an attachment's; /tmp stays writable
        assert_eq!(open.iter().filter(|a| *a == "--settings").count(), 1);
        let sb = serde_json::from_str::<serde_json::Value>(flag(&open, "--settings")).unwrap()["sandbox"].clone();
        assert_eq!(sb["enabled"], true);
        assert_eq!(sb["allowUnsandboxedCommands"], false);
        assert_eq!(sb["autoAllowBashIfSandboxed"], true);
        assert_eq!(sb["filesystem"]["denyWrite"], serde_json::json!(["/w", "/a", "/up"]));
        assert!(!sb.to_string().contains("/tmp"), "{sb}");
        assert_eq!(open.iter().filter(|a| *a == "--strict-mcp-config").count(), 1);
        assert!(after(&open, "--allowedTools").iter().any(|x| x == "mcp__wisp"), "wisp's own tools still run");

        let alone = launch(&HarnessRun { mode: Mode::Plan, plan_commands: true, plan_sandbox: true, ..run() }, "claude").args;
        assert_eq!(after(&alone, "--disallowedTools"), EDIT_TOOLS);
        let shy =
            launch(&HarnessRun { mode: Mode::Plan, plan_commands: true, plan_sandbox: true, untrusted: true, ..run() }, "claude").args;
        assert_eq!(shy.iter().filter(|a| *a == "--strict-mcp-config").count(), 1, "never twice: {shy:?}");

        let gated = launch(&HarnessRun { mode: Mode::Plan, plan_commands: true, plan_sandbox: true, gate: true, ..run() }, "claude").args;
        assert_eq!(flag(&gated, "--permission-mode"), "default", "a /btw's gate wins");
        assert!(!gated.iter().any(|x| x == "--disallowedTools" || x == "--strict-mcp-config"));
        assert!(!flag(&gated, "--settings").contains("sandbox"));

        let edits = launch(&HarnessRun { mode: Mode::Edits, plan_commands: true, plan_sandbox: true, ..run() }, "claude").args;
        assert_eq!(flag(&edits, "--permission-mode"), "acceptEdits", "only Plan");
        assert!(!edits.iter().any(|x| x == "--disallowedTools"));
        assert!(!flag(&edits, "--append-system-prompt").contains("# Plan mode"));
    }

    /// ADR-0135: the same conversation resumed in Edits or Full auto after Plan has no sandbox and no strict MCP list:
    /// they belonged to the Plan turn alone.
    #[test]
    fn a_session_resumed_after_plan_drops_the_sandbox() {
        for mode in [Mode::Edits, Mode::Auto] {
            let r = HarnessRun { mode, plan_commands: true, plan_sandbox: true, resume_id: Some("c1".into()), ..run() };
            let a = launch(&r, "claude").args;
            assert!(a.windows(2).any(|w| w == ["--resume", "c1"]), "{a:?}");
            assert!(!a.iter().any(|x| x == "--strict-mcp-config" || x.contains("sandbox")), "{mode:?}: {a:?}");
            let shy = launch(&HarnessRun { untrusted: true, ..r }, "claude").args;
            assert_eq!(shy.iter().filter(|a| *a == "--strict-mcp-config").count(), 1, "an untrusted repo's own");
        }
    }

    /// ADR-0135: where the OS can't sandbox the shell (Linux without bwrap and socat, Windows) Plan is Claude Code's own
    /// plan mode, and the agent isn't told its commands run: never a bypass with nothing holding the writes back.
    #[test]
    fn plan_without_a_sandbox_is_claude_codes_own_plan_mode_never_a_bypass() {
        let a = launch(&HarnessRun { mode: Mode::Plan, plan_commands: true, plan_sandbox: false, ..run() }, "claude").args;
        assert_eq!(flag(&a, "--permission-mode"), "plan");
        assert!(!a.iter().any(|x| x == "bypassPermissions" || x == "--settings" || x == "--disallowedTools"), "{a:?}");
        assert!(!flag(&a, "--append-system-prompt").contains("# Plan mode"));
    }

    fn mcp_config(l: &Launch) -> serde_json::Value {
        l.files.iter().find(|f| f.path == MCP_CONFIG_FILE).map(|f| serde_json::from_str(&f.contents).unwrap()).unwrap_or_default()
    }

    /// ADR-0128: `runtime.browser` reaches Claude Code. Chrome is Claude in Chrome (`--chrome`, which `-p` needs), off says
    /// `--no-chrome`, and headless takes neither: its browser is the run's `browser` MCP server. Unset says nothing (the
    /// host resolves it from the user's `/chrome` choice first), and a lean side run has no tools at all.
    #[test]
    fn the_browser_setting_is_chrome_by_flag_or_the_browser_mcp_server() {
        let with = |b: Browser| HarnessRun { browser: b, ..run() };
        let a = launch(&with(Browser::Chrome), "claude").args;
        assert!(a.iter().any(|x| x == "--chrome") && !a.iter().any(|x| x == "--no-chrome"), "{a:?}");
        let a = launch(&with(Browser::Off), "claude").args;
        assert!(a.iter().any(|x| x == "--no-chrome") && !a.iter().any(|x| x == "--chrome"), "{a:?}");
        let a = launch(&with(Browser::Default), "claude").args;
        assert!(!a.iter().any(|x| x == "--chrome" || x == "--no-chrome"), "{a:?}");
        let mut h = with(Browser::Headless);
        let server = wisp_runtime_api::harness::browser::mcp_server(Browser::Headless, true, None, false).unwrap();
        h.mcp_servers.insert("browser".into(), server);
        let l = launch(&h, "claude");
        assert!(!l.args.iter().any(|x| x == "--chrome" || x == "--no-chrome"), "{:?}", l.args);
        assert_eq!(mcp_config(&l)["mcpServers"]["browser"]["command"], "npx", "the browser server in the run's MCP file");
        assert!(after(&l.args, "--allowedTools").iter().any(|x| x == "mcp__browser"), "its tools run without a card");
        let lean = launch(&HarnessRun { lean: true, ..with(Browser::Chrome) }, "claude").args;
        assert!(!lean.iter().any(|x| x == "--chrome"));
    }

    /// Audit browser-chrome-tools-each-need-approval: in Edits, Claude in Chrome's tools are allowed with the run's other
    /// MCP servers, so a navigate, a click or a screenshot never waits on wisp's card; everything else still asks.
    #[test]
    fn in_edits_claude_in_chrome_is_allowed_and_the_rest_still_asks_wisp() {
        let mut r = HarnessRun { mode: Mode::Edits, browser: Browser::Chrome, ..run() };
        r.mcp_servers.insert("wisp".into(), serde_json::json!({ "type": "http", "url": "http://x/api/mcp" }));
        let a = launch(&r, "claude").args;
        let allowed = after(&a, "--allowedTools");
        assert!(allowed.iter().any(|x| x == CHROME_TOOLS), "{allowed:?}");
        assert_eq!(flag(&a, "--permission-prompt-tool"), APPROVE_TOOL);
        for b in [Browser::Off, Browser::Default] {
            let a = launch(&HarnessRun { browser: b, ..r.clone() }, "claude").args;
            let allowed = after(&a, "--allowedTools");
            assert!(!allowed.iter().any(|x| x == CHROME_TOOLS || x == "mcp__browser"), "{b:?}: {allowed:?}");
        }
    }

    /// In a sandbox the Chrome setting is the box's browser: no `--chrome` (there's no Chrome of the user's there), and
    /// the `browser` MCP server on the box's `wisp-browser-mcp`.
    #[test]
    fn in_a_sandbox_chrome_is_the_boxs_browser_not_claude_in_chrome() {
        use wisp_runtime_api::harness::browser::{BrowserSupport, mcp_server, resolve};
        let can = BrowserSupport { mcp: true, own_chrome: true, sandbox: true };
        let b = resolve(Browser::Chrome, can);
        let mut r = HarnessRun { browser: b, ..run() };
        r.mcp_servers.insert("browser".into(), mcp_server(b, true, Some("/usr/local/bin/wisp-browser-mcp"), false).unwrap());
        let l = launch(&r, "claude");
        assert!(!l.args.iter().any(|x| x == "--chrome"), "{:?}", l.args);
        assert_eq!(mcp_config(&l)["mcpServers"]["browser"]["command"], "/usr/local/bin/wisp-browser-mcp");
        assert!(!after(&l.args, "--allowedTools").iter().any(|x| x == CHROME_TOOLS));
    }

    /// A connector's tools ran unasked in Edits: every `mcp_servers` key went into `--allowedTools`. Only wisp's own
    /// servers do; a connector's calls go through wisp's approval card.
    #[test]
    fn in_edits_a_connectors_tools_ask_and_wisps_own_run_unasked() {
        let mut r = HarnessRun { mode: Mode::Edits, ..run() };
        r.mcp_servers.insert("wisp".into(), serde_json::json!({ "type": "http", "url": "http://x/api/mcp" }));
        r.mcp_servers.insert("linear".into(), serde_json::json!({ "type": "http", "url": "https://mcp.linear.app/mcp" }));
        let a = launch(&r, "claude").args;
        let allowed = after(&a, "--allowedTools");
        assert!(allowed.iter().any(|x| x == "mcp__wisp"), "{allowed:?}");
        assert!(!allowed.iter().any(|x| x == "mcp__linear"), "{allowed:?}");
        assert_eq!(flag(&a, "--permission-prompt-tool"), APPROVE_TOOL);
        assert_eq!(
            mcp_config(&launch(&r, "claude"))["mcpServers"]["linear"]["url"],
            "https://mcp.linear.app/mcp",
            "it still gets the server"
        );
    }

    /// An agent's `ask_user` waits for the user: Claude Code's 60 s HTTP MCP timeout ended it before the answer came,
    /// and the answer reached no one.
    #[test]
    fn wisps_mcp_calls_wait_as_long_as_a_question_does() {
        assert_eq!(launch(&run(), "claude").env.get("MCP_TOOL_TIMEOUT").map(String::as_str), Some("604800000"));
    }

    /// v1 lean.js `LEAN_ENV`: a quiet run goes without Claude Code's nonessential traffic.
    #[test]
    fn a_quiet_run_turns_the_nonessential_traffic_off() {
        assert!(!launch(&run(), "claude").env.contains_key("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"));
        let q = HarnessRun { quiet: true, ..run() };
        assert_eq!(launch(&q, "claude").env.get("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC").map(String::as_str), Some("1"));
    }

    /// Audit I IS3: a connector's secret env and the run's wisp token were on Claude's argv (`--mcp-config '{…}'`), where
    /// any local user reads them with `ps`. They go in the run's own MCP config file; argv names only its path.
    #[test]
    fn mcp_servers_go_in_a_file_never_on_argv_audit_i_is3() {
        let mut r = run();
        r.mcp_servers.insert(
            "wisp".into(),
            serde_json::json!({ "type": "http", "url": "http://127.0.0.1:1/api/mcp", "headers": { "x-wisp-token": "tok-SECRET-1" } }),
        );
        r.mcp_servers.insert("docs".into(), serde_json::json!({ "command": "docs-mcp", "env": { "DOCS_TOKEN": "env-SECRET-2" } }));
        let l = launch(&r, "claude");
        let argv = l.args.join(" ");
        assert!(!argv.contains("SECRET") && !argv.contains("x-wisp-token"), "{argv}");
        let at = l.args.iter().position(|a| a == "--mcp-config").unwrap();
        assert_eq!(l.args[at + 1], "{tmp}/wisp-mcp.json");
        assert_eq!(l.files.len(), 1);
        let cfg: serde_json::Value = serde_json::from_str(&l.files[0].contents).unwrap();
        assert_eq!(cfg["mcpServers"]["wisp"]["headers"]["x-wisp-token"], "tok-SECRET-1");
        assert_eq!(cfg["mcpServers"]["docs"]["env"]["DOCS_TOKEN"], "env-SECRET-2");
        assert!(l.env.values().all(|v| !v.contains("SECRET")));
    }

    /// ADR-0183: kept running, the CLI reads its turns as stream-json user lines on an open stdin.
    #[test]
    fn keep_running_reads_turns_as_stream_json_lines() {
        let kept = launch(&HarnessRun { keep_running: true, ..run() }, "claude");
        assert_eq!(kept.args[..5], ["-p", "--input-format", "stream-json", "--output-format", "stream-json"]);
        let Stdin::Stream(first) = &kept.stdin else { panic!("an open stdin: {:?}", kept.stdin) };
        let msg: serde_json::Value = serde_json::from_slice(first).unwrap();
        assert_eq!(msg["type"], "user");
        assert_eq!(msg["message"]["content"][0]["text"], "fix the login");
        assert!(first.ends_with(b"\n"), "one line");
        assert!(!launch(&run(), "claude").args.iter().any(|a| a == "--input-format"), "not kept: as before");
    }

    /// ADR-0217: a turn a follow-up may join reads stream-json on an open stdin and echoes what it takes; the follow-up
    /// is a user line, only for a process launched so.
    #[test]
    fn join_keeps_the_input_open_and_echoes_what_it_takes() {
        let joined = launch(&HarnessRun { join: true, ..run() }, "claude");
        assert_eq!(joined.args[..6], ["-p", "--input-format", "stream-json", "--replay-user-messages", "--output-format", "stream-json"]);
        assert!(matches!(joined.stdin, Stdin::Stream(_)), "{:?}", joined.stdin);
        let both = launch(&HarnessRun { join: true, keep_running: true, ..run() }, "claude");
        assert_eq!(both.args.iter().filter(|a| *a == "--input-format").count(), 1);
        assert!(both.args.iter().any(|a| a == "--replay-user-messages"));
        let kept = launch(&HarnessRun { keep_running: true, ..run() }, "claude");
        assert!(!kept.args.iter().any(|a| a == "--replay-user-messages"), "kept only: as before");
        let line = join_line("also the tests");
        let msg: serde_json::Value = serde_json::from_slice(&line).unwrap();
        assert_eq!((msg["type"].as_str(), msg["message"]["content"][0]["text"].as_str()), (Some("user"), Some("also the tests")));
        assert!(line.ends_with(b"\n"));
    }

    /// ADR-0242: a call's agent has wisp's tools and no other, and its process stays for the next thing said.
    #[test]
    fn a_talk_run_has_wisps_tools_and_read_and_stays_up() {
        let r = HarnessRun {
            talk: true,
            side: true,
            keep_running: true,
            mode: Mode::Plan,
            system_prompt: "ON A CALL".into(),
            mcp_servers: [("wisp".to_owned(), serde_json::json!({}))].into(),
            ..run()
        };
        let a = launch(&r, "claude").args;
        assert_eq!(flag(&a, "--tools"), "Read");
        assert_eq!(flag(&a, "--system-prompt"), "ON A CALL");
        assert_eq!(flag(&a, "--permission-mode"), "default", "plan mode would have it write a plan");
        assert_eq!(flag(&a, "--allowedTools"), "mcp__wisp");
        assert!(a.iter().any(|x| x == "--strict-mcp-config"));
        assert!(!a.iter().any(|x| x == "--permission-prompt-tool"));
        assert_eq!(flag(&a, "--input-format"), "stream-json");
    }

    /// ADR-0277: one that does short jobs has the tools for them, in its task's mode, and asks as any task does.
    #[test]
    fn a_talk_run_that_works_has_the_tools_and_asks() {
        let r = HarnessRun {
            talk: true,
            works: true,
            keep_running: true,
            mode: Mode::Edits,
            mcp_servers: [("wisp".to_owned(), serde_json::json!({}))].into(),
            ..run()
        };
        let a = launch(&r, "claude").args;
        assert_eq!(flag(&a, "--tools"), "Read,Edit,Write,Bash,Glob,Grep");
        assert_eq!(flag(&a, "--permission-mode"), "acceptEdits");
        assert_eq!(flag(&a, "--permission-prompt-tool"), APPROVE_TOOL);
        assert!(!a.iter().any(|x| x == "--setting-sources"), "the project's own rules hold");
        let a = launch(&HarnessRun { untrusted: true, ..r.clone() }, "claude").args;
        assert_eq!(flag(&a, "--setting-sources"), "user");
        let a = launch(&HarnessRun { mode: Mode::Auto, ..r }, "claude").args;
        assert_eq!(flag(&a, "--permission-mode"), "bypassPermissions");
    }

    /// The next turn is a user line when the process can run it; a new launch, a slash command or an attachment in a
    /// folder the process wasn't given is a new process.
    #[test]
    fn keep_running_next_turn_only_on_the_same_process() {
        let live = HarnessRun { keep_running: true, session_id: "t".into(), ..run() };
        let next = HarnessRun { prompt: "now the tests".into(), resume_id: Some("c1".into()), ..live.clone() };
        let line = next_turn(&live, &next).expect("the same process");
        let msg: serde_json::Value = serde_json::from_slice(&line).unwrap();
        assert_eq!(msg["message"]["content"][0]["text"], "now the tests");
        assert!(next_turn(&live, &HarnessRun { model: "sonnet".into(), ..next.clone() }).is_none(), "another model");
        assert!(next_turn(&live, &HarnessRun { prompt: "/compact".into(), ..next.clone() }).is_none(), "a slash command");
        let far = Attachment { path: Some("/elsewhere/a.png".into()), ..Attachment::default() };
        assert!(next_turn(&live, &HarnessRun { attachments: vec![far], ..next.clone() }).is_none(), "a folder it can't read");
        let live = HarnessRun { dirs: vec!["/up".into()], ..live };
        let put = |path: &str| HarnessRun {
            attachments: vec![Attachment { path: Some(path.into()), ..Attachment::default() }],
            dirs: live.dirs.clone(),
            ..next.clone()
        };
        assert!(next_turn(&live, &put("/up/ab12/a.png")).is_some(), "inside one it was given");
        assert!(next_turn(&live, &put("/upper/a.png")).is_none(), "only its name starts the same");
    }
}
