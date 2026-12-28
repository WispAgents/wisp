//! `wisp hook shell` (ADR-0302): the program Claude Code runs each command line through. A Bash command the hook noted
//! has its long output in a file; everything else runs as if wisp weren't there.
#![allow(clippy::unwrap_used)]
#![cfg(unix)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const LONG: &str = "i=0; while [ $i -lt 4000 ]; do echo line $i; i=$((i+1)); done; echo \"it'\"'\"'s over\"; exit 3";

fn wisp(dir: &Path, args: &[&str], stdin: &str) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_wisp"))
        .args(args)
        .env("WISP_OFFLOAD_DIR", dir)
        .env("SHELL", "/bin/bash")
        .env_remove("CLAUDE_CODE_SHELL")
        .env("CLAUDE_CODE_SHELL_PREFIX", "/x/shell")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    c.wait_with_output().unwrap()
}

/// Claude Code's line for `quoted`, a command inside its single quotes.
fn line(quoted: &str, cwd: &Path) -> String {
    format!("source /none 2>/dev/null || true && eval '{quoted}' < /dev/null && pwd -P >| {}", cwd.display())
}

#[test]
fn a_noted_commands_long_output_goes_to_a_file_and_anything_else_runs_as_it_is() {
    let dir = std::env::temp_dir().join(format!("wisp-hook-shell-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cwd = dir.join("cwd");
    let note = |bg: bool| {
        let command = LONG.replace("'\"'\"'", "'");
        let input = serde_json::json!({ "tool_name": "Bash", "tool_input": { "command": command, "run_in_background": bg } });
        let out = wisp(&dir, &["hook", "offload"], &input.to_string());
        assert!(out.stdout.is_empty(), "the hook leaves the command to Claude Code: {out:?}");
    };
    note(false);
    let r = wisp(&dir, &["hook", "shell", &line(LONG, &cwd)], "");
    let said = String::from_utf8_lossy(&r.stdout);
    assert!(said.contains("the whole output is in ") && said.contains("it's over") && said.len() < 9000, "{} bytes", said.len());
    assert_eq!(r.status.code(), Some(3), "the command's own status");

    note(true);
    let r = wisp(&dir, &["hook", "shell", &line(LONG, &cwd)], "");
    assert_eq!(String::from_utf8_lossy(&r.stdout).lines().count(), 4001, "in the background it prints as it goes");
    assert_eq!(r.status.code(), Some(3));

    let r = wisp(&dir, &["hook", "shell", &line("cd / && echo ok", &cwd)], "");
    assert_eq!(
        (String::from_utf8_lossy(&r.stdout).as_ref(), std::fs::read_to_string(&cwd).unwrap().as_str()),
        ("ok\n", "/\n"),
        "the folder is kept"
    );

    // an MCP server or a hook: its input, its output, and no prefix for a Claude Code it starts
    let r = wisp(&dir, &["hook", "shell", "cat; echo \"[$CLAUDE_CODE_SHELL_PREFIX]\""], "{\"id\":1}\n");
    assert_eq!(String::from_utf8_lossy(&r.stdout), "{\"id\":1}\n[]\n");
    std::fs::remove_dir_all(&dir).unwrap();
}
