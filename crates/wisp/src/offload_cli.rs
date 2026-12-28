//! Long command output into a file under the task's folder (ADR-0079). `wisp hook offload` is the harness's `PreToolUse`
//! hook on Bash: Codex's command is rewritten there; Claude Code's is only noted as a foreground one, and wrapped by
//! `wisp hook shell <line>`, which runs what Claude Code runs once it may (ADR-0302). `wisp hook offload-show <file>
//! <min>` prints what the agent sees of the output.
//! All run before the async runtime starts and never fail loudly: a hook that errors would hold the agent's command.
use std::io::{Read as _, Write as _};
use std::path::PathBuf;

use wisp_runtime_api::points::{OFFLOAD_DIR_ENV, OFFLOAD_MIN_ENV};
use wisp_threads_core::offload;

/// Runs `wisp hook offload…` when `argv` is one; false for anything else.
pub fn fast_path(argv: &[String]) -> bool {
    match (argv.first().map(String::as_str), argv.get(1).map(String::as_str)) {
        (Some("hook"), Some("offload")) => {
            let mut input = String::new();
            let _ = std::io::stdin().read_to_string(&mut input);
            let dir = std::env::var(OFFLOAD_DIR_ENV).ok();
            let wisp = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let min = offload::min_of(std::env::var(OFFLOAD_MIN_ENV).ok().as_deref());
            let input: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
            if !argv.iter().any(|a| a == "--codex") {
                note(&input, dir.as_deref());
            } else if let Some(out) = offload::hook_answer(&input, dir.as_deref(), &wisp, min) {
                let _ = writeln!(std::io::stdout(), "{out}");
            }
            true
        }
        (Some("hook"), Some("compacted")) => {
            // Codex's PostCompact hook: its input is read and dropped (it waits on our stdin closing)
            let _ = std::io::stdin().read_to_string(&mut String::new());
            if let Some(dir) = std::env::var(OFFLOAD_DIR_ENV).ok().filter(|d| !d.is_empty()) {
                compacted(std::path::Path::new(&dir));
            }
            true
        }
        #[cfg(unix)]
        (Some("hook"), Some("shell")) => {
            shell(argv.get(2).map_or("", String::as_str));
            true
        }
        (Some("hook"), Some("offload-show")) => {
            let path = argv.get(2).map_or("", String::as_str);
            let min = offload::min_of(argv.get(3).map(String::as_str));
            let _ = std::io::stdout().write_all(&shown(path, min));
            true
        }
        _ => false,
    }
}

/// Where the foreground commands noted by the hook are, and one's file in it.
fn noted(dir: &str, command: &str) -> PathBuf {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::hash::DefaultHasher::new();
    command.trim().hash(&mut h);
    std::path::Path::new(dir).join("foreground").join(format!("{:016x}", h.finish()))
}

/// Claude Code's `PreToolUse` hook: a foreground Bash command is noted for [`shell`], any other call with that command
/// takes the note back. It answers nothing: the command stays the agent's own for Claude Code to judge.
fn note(input: &serde_json::Value, dir: Option<&str>) {
    let (Some(dir), Some(command)) = (dir.filter(|d| !d.is_empty()), input["tool_input"]["command"].as_str()) else { return };
    let file = noted(dir, command);
    if offload::foreground(input).is_some() {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, "");
    } else {
        let _ = std::fs::remove_file(file);
    }
}

/// Runs `line`, a command line of Claude Code's, as it would: a noted Bash command with its long output in a file,
/// anything else (a background command, a Monitor, an MCP server, a hook) as it is. Its place is this process's.
#[cfg(unix)]
fn shell(line: &str) {
    use std::os::unix::process::CommandExt as _;
    let dir = std::env::var(OFFLOAD_DIR_ENV).unwrap_or_default();
    let command = offload::agents_command(line);
    let foreground = !dir.is_empty()
        && command.as_ref().is_some_and(|c| {
            let file = noted(&dir, c);
            let there = file.exists();
            let _ = std::fs::remove_file(file);
            there
        });
    let wisp = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let min = offload::min_of(std::env::var(OFFLOAD_MIN_ENV).ok().as_deref());
    let wrapped = foreground.then(|| offload::wrap(line, &dir, &wisp, min)).flatten();
    let e = std::process::Command::new(shell_of(line, command.is_some()))
        .arg("-c")
        .arg(wrapped.as_deref().unwrap_or(line))
        // a Claude Code this command starts isn't this run's
        .env_remove("CLAUDE_CODE_SHELL_PREFIX")
        .exec();
    let _ = writeln!(std::io::stderr(), "wisp: the shell didn't start: {e}");
    std::process::exit(126)
}

/// The shell for `line`: the one whose snapshot it loads, else the user's for a tool's command; `sh` for the rest.
#[cfg(unix)]
fn shell_of(line: &str, tool: bool) -> String {
    let theirs = |want: &[&str]| {
        ["CLAUDE_CODE_SHELL", "SHELL"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|s| std::path::Path::new(s).file_name().and_then(|n| n.to_str()).is_some_and(|n| want.contains(&n)))
    };
    match ["zsh", "bash"].into_iter().find(|s| line.contains(&format!("/snapshot-{s}-"))) {
        Some(s) => theirs(&[s]).unwrap_or_else(|| s.to_owned()),
        None if tool => theirs(&["zsh", "bash"]).unwrap_or_else(|| "bash".to_owned()),
        None => "sh".to_owned(),
    }
}

/// One more compaction this turn: a line in the folder's `compactions` (wisp.threads counts and removes it).
fn compacted(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(offload::COMPACTIONS_FILE)) {
        let _ = writeln!(f, "compacted");
    }
}

/// What the agent sees of the output in `path`: all of it when short (and the file goes), else its start, its
/// error-looking lines, its end and where the rest is.
fn shown(path: &str, min: usize) -> Vec<u8> {
    let Ok(out) = std::fs::read(path) else { return Vec::new() };
    if let Some(s) = offload::show(&out, path, min) {
        s.into_bytes()
    } else {
        let _ = std::fs::remove_file(path);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_foreground_bash_command_is_noted() {
        let dir = std::env::temp_dir().join(format!("wisp-noted-{}", std::process::id()));
        let d = dir.display().to_string();
        let call = |v: serde_json::Value| note(&v, Some(&d));
        let there = || noted(&d, "tail -f x").exists();
        call(serde_json::json!({ "tool_name": "Bash", "tool_input": { "command": "tail -f x" } }));
        assert!(there());
        call(serde_json::json!({ "tool_name": "Monitor", "tool_input": { "command": "tail -f x" } }));
        assert!(!there(), "a Monitor's prints as it goes");
        call(serde_json::json!({ "tool_name": "Bash", "tool_input": { "command": "tail -f x" } }));
        call(serde_json::json!({ "tool_name": "Bash", "tool_input": { "command": "tail -f x", "run_in_background": true } }));
        assert!(!there(), "so does one in the background");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_compaction_adds_a_line_wisp_threads_counts() {
        let dir = std::env::temp_dir().join(format!("wisp-compacted-{}", std::process::id())).join("t1");
        compacted(&dir);
        compacted(&dir);
        assert_eq!(std::fs::read_to_string(dir.join(offload::COMPACTIONS_FILE)).unwrap().lines().count(), 2);
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn short_output_is_shown_whole_and_its_file_removed_long_output_stays() {
        let dir = std::env::temp_dir().join(format!("wisp-offload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let short = dir.join("short.txt");
        std::fs::write(&short, "ok\n").unwrap();
        assert_eq!(shown(&short.display().to_string(), 2000), b"ok\n");
        assert!(!short.exists());
        let long = dir.join("long.txt");
        std::fs::write(&long, "line\n".repeat(2000)).unwrap();
        let s = String::from_utf8(shown(&long.display().to_string(), 2000)).unwrap();
        assert!(s.contains(&long.display().to_string()) && s.len() < 10_000);
        assert!(long.exists(), "the agent reads the rest from the file");
        assert_eq!(shown("/no/such/file", 2000), Vec::<u8>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
