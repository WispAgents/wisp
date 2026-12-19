//! The command line against `wisp serve` with the fake agent (ADR-0022): the real binary, as a user
//! types it. Generated verbs, help, completions, refusals and their exit codes in a pipe; `wisp "task"`
//! attached in a pty (its steps, the answer, a question answered inline, the reply box, Ctrl-C twice).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Api, ended, start, start_with, temp};
use serde_json::{Value, json};

/// `wisp …` at the test's server, its output read whole (stdin closed: not a terminal).
fn wisp(dir: &Path, port: u16, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_wisp"))
        .args(args)
        .env("WISP_HOME", dir.join("home"))
        .env("WISP_PORT", port.to_string())
        .env("NO_COLOR", "1")
        .current_dir(dir.join("proj"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

fn strip(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            match it.next() {
                Some('[') => {
                    for d in it.by_ref() {
                        if ('@'..='~').contains(&d) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(d) = it.next() {
                        if d == '\x07' || (d == '\x1b' && it.next().is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// A terminal's cursor-position query (DSR 6), answered `ESC[row;colR`.
const CURSOR_QUERY: &str = "\x1b[6n";

/// `wisp …` in a pseudo-terminal: what it printed (escapes taken out), keys typed in.
struct Pty {
    out: Arc<Mutex<String>>,
    w: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
}

impl Pty {
    fn spawn(dir: &Path, port: u16, args: &[&str]) -> Self {
        let sys = portable_pty::native_pty_system();
        let pair = sys.openpty(portable_pty::PtySize { rows: 40, cols: 80, pixel_width: 0, pixel_height: 0 }).unwrap();
        let mut cmd = portable_pty::CommandBuilder::new(env!("CARGO_BIN_EXE_wisp"));
        cmd.args(args);
        cmd.env("WISP_HOME", dir.join("home"));
        cmd.env("WISP_PORT", port.to_string());
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLUMNS", "80");
        cmd.cwd(dir.join("proj"));
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut r = pair.master.try_clone_reader().unwrap();
        let w = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let out = Arc::new(Mutex::new(String::new()));
        let o2 = out.clone();
        let w2 = w.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut answered = 0;
            while let Ok(n) = r.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut o = o2.lock().unwrap();
                o.push_str(&String::from_utf8_lossy(&buf[..n]));
                // answer each cursor-position query as a terminal does: Windows' ConPTY (opened with
                // INHERIT_CURSOR) asks once at start and holds back everything the program prints until
                // it hears back, which left the whole output empty on Windows CI
                let asked = o.matches(CURSOR_QUERY).count();
                drop(o);
                while answered < asked {
                    let mut w = w2.lock().unwrap();
                    let _ = w.write_all(b"\x1b[1;1R").and_then(|()| w.flush());
                    answered += 1;
                }
            }
        });
        // the master must outlive the child: keep it in the reader's thread scope
        std::mem::forget(pair.master);
        Self { out, w, child }
    }

    fn text(&self) -> String {
        strip(&self.out.lock().unwrap())
    }

    /// Waits until the output (escapes out) holds `needle` `n` times.
    fn expect_n(&self, needle: &str, n: usize) -> String {
        let at = Instant::now();
        loop {
            let t = self.text();
            if t.matches(needle).count() >= n {
                return t;
            }
            assert!(at.elapsed() < Duration::from_secs(30), "never saw {needle:?} ×{n} in:\n{t}");
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn expect(&self, needle: &str) -> String {
        self.expect_n(needle, 1)
    }

    fn keys(&mut self, s: &str) {
        let mut w = self.w.lock().unwrap();
        w.write_all(s.as_bytes()).unwrap();
        w.flush().unwrap();
    }

    fn exit(&mut self) -> u32 {
        let at = Instant::now();
        loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s.exit_code();
            }
            assert!(at.elapsed() < Duration::from_secs(20), "wisp didn't exit:\n{}", self.text());
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn generated_verbs_help_completions_refusals_and_detached_runs() {
    let dir = temp("serve-cli");
    let (serve, port) = start(&dir);
    let (code, out, _) = wisp(&dir, port, &["help"]);
    assert_eq!(code, 0);
    assert!(out.contains("wisp runtime") && out.contains("wisp settings") && out.contains("wisp crew"), "{out}");
    let (_, out, _) = wisp(&dir, port, &["help", "settings"]);
    assert!(out.contains("set ") && out.contains("Change a setting"), "{out}");
    let (code, out, _) = wisp(&dir, port, &["settings", "set", "--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("usage: wisp settings set <key> <value>") && out.contains("--key TEXT"), "{out}");
    // a write through a generated verb, read back with another, --json for scripts
    let (code, _, err) = wisp(&dir, port, &["settings", "set", "settings.timeZone", "Europe/Zurich"]);
    assert_eq!(code, 0, "{err}");
    let (_, out, _) = wisp(&dir, port, &["settings", "get", "settings.timeZone", "--json"]);
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), json!("Europe/Zurich"));
    // refusals: non-zero with the wire message (a task that isn't there: 4, as every command says it); a command line
    // that doesn't fit: 2
    let (code, _, err) = wisp(&dir, port, &["runtime", "get", "nope"]);
    assert_eq!(code, 4);
    assert!(err.contains("✗") && err.to_lowercase().contains("nope"), "{err}");
    let (code, _, err) = wisp(&dir, port, &["crew", "create", "--colour", "red"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("--name"), "{err}");
    let (code, out, _) = wisp(&dir, port, &["completions", "zsh"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("#compdef wisp") && out.contains("settings)") && out.contains("--key"), "{out}");
    let (_, out, _) = wisp(&dir, port, &["completions", "fish"]);
    assert!(out.contains("complete -c wisp"), "{out}");
    // `wisp "task"` outside a terminal: detached, with its id
    let (code, out, err) = wisp(&dir, port, &["fix the add bug", "--agent", "claude"]);
    assert_eq!(code, 0, "{err}");
    let id = out.split("wisp attach ").nth(1).unwrap().trim().to_owned();
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    api.until(&id, "the run", |t| t.len() == 1 && ended(&t[0])).await;
    // the next command in this terminal says the detached task finished, once
    let (_, _, err) = wisp(&dir, port, &["runtime", "list"]);
    assert!(err.contains("finished · wisp attach") && err.contains(&id), "{err:?}");
    let (_, _, err) = wisp(&dir, port, &["runtime", "list"]);
    assert!(!err.contains("finished"), "said once: {err}");
    let (_, out, _) = wisp(&dir, port, &["ls"]);
    assert!(out.contains(&id) && !out.contains("asks:"), "nothing is asked: {out}");
    // show --watch on a finished task: its answer, then it returns
    let (code, out, _) = wisp(&dir, port, &["show", &id, "--watch"]);
    assert_eq!(code, 0);
    assert!(out.contains("Fake claude finished"), "{out}");
    drop(serve);
}

#[tokio::test(flavor = "multi_thread")]
async fn attached_run_answers_a_question_inline_and_replies_from_the_box() {
    let dir = temp("serve-cli-pty");
    let (serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let mut t = Pty::spawn(&dir, port, &["fix the add bug", "--agent", "claude"]);
    let seen = t.expect("Enter to leave");
    assert!(seen.contains("▸ Read math.js") && seen.contains("✓ Fake claude finished"), "{seen}");
    let id = api.cmd("runtime.list", json!({})).await[0]["id"].as_str().unwrap().to_owned();
    // the agent asks (as its MCP tool does); the terminal asks you and sends your pick
    let api2 = api;
    let ask = api2.cmd("runtime.ask", json!({ "id": id, "question": "Which branch?", "options": ["main", "dev"] })).await;
    // wait for the last option (it can come in a later chunk than the question: Windows' ConPTY), then read them all
    let seen = t.expect("2. dev");
    assert!(seen.contains("Which branch?") && seen.contains("1. main"), "{seen}");
    t.keys("2\r");
    let ask_id = ask["askId"].as_str().unwrap().to_owned();
    let at = Instant::now();
    loop {
        let p = api2.cmd("runtime.pollAnswer", json!({ "askId": ask_id })).await;
        if p["state"] == "answered" {
            assert_eq!(p["answer"], "dev");
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(10), "never answered: {p}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // the reply box: a follow-up runs in the same task, streamed the same way
    t.expect_n("Enter to leave", 2);
    t.keys("now the tests\r");
    let seen = t.expect_n("Enter to leave", 3);
    assert_eq!(seen.matches("✓ Fake claude finished").count(), 2, "{seen}");
    assert_eq!(api2.turns(&id).await.len(), 2);
    t.keys("\r");
    assert_eq!(t.exit(), 0, "{}", t.text());
    let _ = writeln!(std::io::stdout(), "--- transcript ---\n{}", t.text());
    drop(serve);
}

#[tokio::test(flavor = "multi_thread")]
async fn done_in_the_reply_box_marks_the_task_done_and_leaves() {
    let dir = temp("serve-cli-done");
    let (serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let mut t = Pty::spawn(&dir, port, &["fix the add bug", "--agent", "claude"]);
    let seen = t.expect("Enter to leave");
    assert!(seen.contains("/done to finish"), "the box says how: {seen}");
    let id = api.cmd("runtime.list", json!({})).await[0]["id"].as_str().unwrap().to_owned();
    t.keys("/done\r");
    t.expect("marked done");
    assert_eq!(t.exit(), 0, "{}", t.text());
    assert_eq!(api.cmd("runtime.get", json!({ "id": id })).await["state"], "done");
    assert_eq!(api.turns(&id).await.len(), 1, "/done is no follow-up");
    drop(serve);
}

#[tokio::test(flavor = "multi_thread")]
async fn ctrl_c_detaches_and_a_second_ctrl_c_stops() {
    let dir = temp("serve-cli-ctrlc");
    let (serve, port) = start_with(&dir, &[("FAKE_HANG", "1")]);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    // once: detached, still running
    let mut t = Pty::spawn(&dir, port, &["fix the add bug", "--agent", "claude"]);
    t.expect("Reading math.js");
    t.keys("\x03");
    let seen = t.expect("Ctrl-C again");
    assert!(seen.contains("detached") && seen.contains("wisp attach"), "{seen}");
    assert_eq!(t.exit(), 0);
    let id = api.cmd("runtime.list", json!({})).await[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(api.cmd("runtime.get", json!({ "id": id })).await["state"], "running");
    // attach again: twice stops it
    let mut t = Pty::spawn(&dir, port, &["attach", &id]);
    t.expect("Reading math.js");
    t.keys("\x03");
    t.expect("Ctrl-C again");
    t.keys("\x03");
    t.expect("stopped");
    assert_eq!(t.exit(), 130);
    api.until(&id, "the stop", |t| t.last().is_some_and(ended)).await;
    drop(serve);
}

/// Round 255: `wisp tasks` with no flags started a real task with the prompt "tasks". A command word
/// alone prints its usage, a typo of one asks "did you mean", a plugin's name lists its verbs; none
/// of them starts anything. `wisp -- tasks` still does, on purpose.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_word_or_a_typo_of_one_starts_no_task() {
    let dir = temp("serve-cli-words");
    let (serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let (code, _, err) = wisp(&dir, port, &["tasks"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("wisp tasks --touching <path>") && err.contains("wisp -- tasks"), "{err}");
    let (code, _, err) = wisp(&dir, port, &["ship"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("wisp ship <id>"), "{err}");
    let (code, _, err) = wisp(&dir, port, &["tsks", "--json"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("did you mean wisp tasks?"), "{err}");
    let (code, out, err) = wisp(&dir, port, &["runtime"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("wisp runtime <verb>"), "a plugin's name lists its verbs: {out}");
    assert_eq!(api.cmd("runtime.list", json!({})).await.as_array().unwrap().len(), 0, "nothing started");
    // on purpose: `--` first makes any word the task
    let (code, out, err) = wisp(&dir, port, &["--agent", "claude", "--", "tasks"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("wisp attach "), "{out}");
    let list = api.cmd("runtime.list", json!({})).await;
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    drop(serve);
}

/// Round 288: `wisp add /tmp/b/wisp` after `/tmp/a/wisp` replaced the first project (both named `wisp`, a project's
/// key). Now the second is `wisp-2` beside it (ADR-0076), and adding a folder that's a project already changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn wisp_add_of_a_second_folder_with_the_same_name_keeps_both_projects() {
    let dir = temp("serve-cli-add-same-name");
    let (a, b) = (dir.join("a/wisp"), dir.join("b/wisp"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let (serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let projects = || async {
        let mut v: Vec<(String, String)> = api
            .cmd("resources.export", json!({ "kinds": ["project"] }))
            .await
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["name"].as_str().unwrap().to_owned(), r["spec"]["path"].as_str().unwrap().to_owned()))
            .collect();
        v.sort();
        v
    };
    for p in [&a, &b] {
        let (code, out, err) = wisp(&dir, port, &["add", &p.display().to_string()]);
        assert_eq!(code, 0, "{out}{err}");
    }
    let (code, out, err) = wisp(&dir, port, &["add", &format!("{}/.", a.display())]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("already a project: wisp"), "{out}");
    let got = projects().await;
    let canon = |p: &Path| wisp_runtime_api::paths::canonical_project_path(&p.display().to_string(), None);
    assert_eq!(got, vec![("wisp".to_owned(), canon(&a)), ("wisp-2".to_owned(), canon(&b))], "both projects kept");
    drop(serve);
}
