//! wisp.terminal in `wisp serve` (v1 test/pty.test.js, the shell panel): a task's shell starts on a PTY,
//! a page watches its event stream (hello, the screen so far, output as it comes), typed keys go in
//! (numbered ones in order) and come back as output, and closing it ends the stream.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};

async fn post(api: &Api, path: &str, body: Value) -> (u16, Value) {
    let r = api
        .http
        .post(format!("http://127.0.0.1:{}/api{path}", api.port))
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .unwrap();
    let st = r.status().as_u16();
    (st, serde_json::from_slice(&r.bytes().await.unwrap()).unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tasks_shell_streams_what_it_is_typed() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-terminal");
    let (serve, port) = start_with(&dir, &[("SHELL", "/bin/sh")]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let (_, task) = run_task(&api, &dir, "claude").await;
    let id = task["id"].as_str().unwrap().to_owned();
    let (st, started) = post(&api, &format!("/sessions/{id}/shell"), json!({ "cols": 80, "rows": 24 })).await;
    assert_eq!((st, started["started"].as_bool()), (200, Some(true)), "{started}");
    assert!(started["dir"].as_str().unwrap().ends_with("proj"), "{started}");
    let (_, again) = post(&api, &format!("/sessions/{id}/shell"), json!({})).await;
    assert_eq!(again["started"], false, "one shell per task");
    // a second one beside it (ADR-0241), in the same folder; closing it leaves the first
    let two = format!("{id}~2");
    let more = api.cmd("terminal.shell.start", json!({ "id": two, "cols": 80, "rows": 24 })).await;
    assert_eq!((more["started"].as_bool(), &more["dir"]), (Some(true), &started["dir"]), "{more}");
    api.cmd("terminal.close", json!({ "kind": "shell", "id": two })).await;
    assert!(api.cmd("terminal.get", json!({ "kind": "shell", "id": two })).await.is_null());
    // it runs from its first output (the prompt), which a busy machine shows a moment later
    let at = Instant::now();
    loop {
        let first = api.cmd("terminal.get", json!({ "kind": "shell", "id": id })).await;
        if first["state"] == "running" {
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(10), "the first shell never ran: {first}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // a page watches it
    let mut stream = api.http.get(format!("http://127.0.0.1:{port}/api/sessions/{id}/shell")).send().await.unwrap();
    assert_eq!(stream.headers()["content-type"], "text/event-stream");
    // numbered keys, sent out of order, go in in order
    post(&api, &format!("/sessions/{id}/shell"), json!({ "data": "40+2))\n", "seq": 1, "from": "page-a" })).await;
    post(&api, &format!("/sessions/{id}/shell"), json!({ "data": "echo wisp-$((", "seq": 0, "from": "page-a" })).await;
    let mut seen = String::new();
    let at = Instant::now();
    while !seen.contains("wisp-42") && at.elapsed() < Duration::from_secs(10) {
        match tokio::time::timeout(Duration::from_secs(5), stream.chunk()).await {
            Ok(Ok(Some(c))) => seen.push_str(&String::from_utf8_lossy(&c)),
            _ => break,
        }
    }
    assert!(seen.starts_with("event: hello\n"), "{seen}");
    assert!(seen.contains("wisp-42"), "the shell answered: {seen}");
    let info = api.cmd("terminal.get", json!({ "kind": "shell", "id": id })).await;
    assert_eq!((info["state"].as_str(), info["clients"].as_u64()), (Some("running"), Some(1)), "{info}");
    // hung up: the page hears the end
    let r = api
        .http
        .delete(format!("http://127.0.0.1:{port}/api/sessions/{id}/shell"))
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let mut rest = String::new();
    while let Ok(Ok(Some(c))) = tokio::time::timeout(Duration::from_secs(5), stream.chunk()).await {
        rest.push_str(&String::from_utf8_lossy(&c));
    }
    assert!(rest.contains("event: exit"), "{rest}");
    assert!(api.cmd("terminal.get", json!({ "kind": "shell", "id": id })).await.is_null());
    drop(serve);
}

/// v1 services/tui.js: `/terminal …` (or Settings → General → Terminal sessions) starts the task in the harness's
/// own CLI in a terminal in wisp, on the prompt, with no headless run; the CLI's conversation is named by wisp
/// (`--session-id`, so it can be resumed); a follow-up opens it again resumed once it ended; and when it ends the
/// task is for review.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_task_runs_in_the_harnesss_own_cli_and_a_follow_up_resumes_it() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-terminal-task");
    let (serve, port) = start_with(&dir, &[]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let made =
        api.cmd("runtime.create", json!({ "prompt": "/terminal fix the add bug", "cwd": dir.join("proj"), "agent": "claude" })).await;
    let id = made["id"].as_str().unwrap().to_owned();
    assert!(made["turnId"].is_null(), "no headless turn: {made}");
    let info = api.cmd("terminal.get", json!({ "kind": "takeover", "id": id })).await;
    assert_eq!(info["tui"], true, "{info}");
    let task = api.cmd("runtime.get", json!({ "id": id })).await;
    let named = task["resumeId"].as_str().unwrap_or_default().to_owned();
    assert_eq!(named.len(), 36, "the conversation named by wisp: {task}");
    assert_eq!(task["ext"]["wisp.runtime"]["terminal"]["prompt"], "fix the add bug", "{task}");
    // the CLI ends (here: its terminal closed; the fake reads its prompt to the end): the task is for review
    api.cmd("terminal.close", json!({ "kind": "takeover", "id": id })).await;
    let at = Instant::now();
    loop {
        let t = api.cmd("runtime.get", json!({ "id": id })).await;
        if t["state"] == "review" {
            break;
        }
        if at.elapsed() > Duration::from_secs(20) {
            let term = api.cmd("terminal.get", json!({ "kind": "takeover", "id": id })).await;
            panic!("it never ended: {t}\n{term}");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // a follow-up opens it again, resumed
    let f = api.cmd("runtime.followUp", json!({ "id": id, "text": "and add a test" })).await;
    assert!(f.get("turnId").is_none_or(Value::is_null), "{f}");
    let again = api.cmd("runtime.get", json!({ "id": id })).await;
    assert_eq!(again["resumeId"].as_str(), Some(named.as_str()), "the same conversation");
    assert!(api.cmd("terminal.get", json!({ "kind": "takeover", "id": id })).await.is_object());
    drop(serve);
}

/// Mark as done on a terminal task whose CLI is still open (owner, 2026-11-25: it did nothing): it goes to Done, its CLI
/// closes with it, and the CLI's end leaves it done (not back for review).
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_task_marked_done_closes_its_cli_and_stays_done() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-terminal-done");
    let (serve, port) = start_with(&dir, &[]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let made = api.cmd("runtime.create", json!({ "prompt": "/terminal say hi", "cwd": dir.join("proj"), "agent": "claude" })).await;
    let id = made["id"].as_str().unwrap().to_owned();
    assert_eq!(api.cmd("runtime.get", json!({ "id": id })).await["state"], "running", "its CLI is open");
    api.cmd("runtime.setState", json!({ "id": id, "state": "done" })).await;
    let at = Instant::now();
    loop {
        let term = api.cmd("terminal.get", json!({ "kind": "takeover", "id": id })).await;
        let t = api.cmd("runtime.get", json!({ "id": id })).await;
        if (term.is_null() || term["state"] == "ended" || term["state"] == "failed")
            && t["ext"]["wisp.runtime"]["terminal"]["live"] == false
        {
            assert_eq!(t["state"], "done", "the CLI's end keeps it done: {t}");
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(20), "its CLI never closed: {t}\n{term}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    drop(serve);
}

/// Terminal tasks on a harness that names no conversation by wisp's id (Codex): its own CLI opens on the prompt
/// (`codex … <prompt>`), the task waits for the conversation the CLI keeps (found by its folder and time when it
/// ends), and the terminal's end leaves it for review.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_task_runs_on_codex_too_through_its_own_resume_command() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-terminal-codex");
    let (serve, port) = start_with(&dir, &[]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let made = api.cmd("runtime.create", json!({ "prompt": "/terminal tidy the readme", "cwd": dir.join("proj"), "agent": "codex" })).await;
    let id = made["id"].as_str().unwrap().to_owned();
    assert!(made["turnId"].is_null(), "no headless turn: {made}");
    let info = api.cmd("terminal.get", json!({ "kind": "takeover", "id": id })).await;
    assert_eq!(info["tui"], true, "{info}");
    let task = api.cmd("runtime.get", json!({ "id": id })).await;
    assert!(task["resumeId"].is_null(), "Codex names its own conversation: {task}");
    assert!(task["ext"]["wisp.runtime"]["terminal"]["openedAt"].as_i64().is_some_and(|t| t > 0), "{task}");
    api.cmd("terminal.close", json!({ "kind": "takeover", "id": id })).await;
    let at = Instant::now();
    loop {
        let t = api.cmd("runtime.get", json!({ "id": id })).await;
        if t["state"] == "review" {
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(20), "it never ended: {t}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    drop(serve);
}

/// Take over (v1 proxy.js; T, *Open in Claude Code*): a task wisp ran opens in its harness's own CLI in a terminal in
/// wisp, its conversation resumed (`--resume <id>`) and told to answer in plain text from now on; it isn't a terminal
/// task, and one that never kept a conversation has nothing to take over.
#[tokio::test(flavor = "multi_thread")]
async fn take_over_resumes_a_tasks_conversation_in_its_own_cli_inside_wisp() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-takeover");
    let (serve, port) = start_with(&dir, &[]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let (_, task) = run_task(&api, &dir, "claude").await;
    let id = task["id"].as_str().unwrap().to_owned();
    let resume = task["resumeId"].as_str().unwrap_or_default().to_owned();
    assert!(!resume.is_empty(), "the run kept a conversation: {task}");
    let opened = api.cmd("runtime.terminal", json!({ "id": id, "cols": 80, "rows": 24 })).await;
    assert_eq!((opened["kind"].as_str(), opened["tui"].as_bool()), (Some("takeover"), Some(false)), "{opened}");
    let mut stream = api.http.get(format!("http://127.0.0.1:{port}/api/sessions/{id}/term")).send().await.unwrap();
    assert_eq!(stream.headers()["content-type"], "text/event-stream");
    let first = tokio::time::timeout(Duration::from_secs(5), stream.chunk()).await.ok().and_then(Result::ok).flatten();
    assert!(first.is_some(), "a page sees it");
    let again = api.cmd("runtime.get", json!({ "id": id })).await;
    assert!(again["ext"]["wisp.runtime"]["terminal"].is_null(), "not a terminal task: {again}");
    api.cmd("terminal.close", json!({ "kind": "takeover", "id": id })).await;
    // a terminal task that never kept a conversation: a new one; a plain task without one: nothing to take over
    let made = api.cmd("runtime.create", json!({ "prompt": "say hi", "cwd": dir.join("proj"), "agent": "claude", "hold": true })).await;
    let none = api.try_cmd("runtime.terminal", json!({ "id": made["id"] })).await;
    assert!(none.to_string().contains("no conversation to take over"), "{none}");
    drop(serve);
}

/// Take over in an app (Settings → General → Take over in, v1's terminal picker): T sends the conversation it would
/// open in wisp to the terminal app Settings names instead, here the custom command, which writes the line it got;
/// wisp's own terminal stays shut, and a task with no conversation is still refused.
#[tokio::test(flavor = "multi_thread")]
async fn take_over_in_an_app_resumes_the_conversation_in_the_terminal_settings_name() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-takeover-app");
    // a desktop here (a Linux runner has no display: no terminal app opens without one)
    let (serve, port) = start_with(&dir, &[("DISPLAY", ":0")]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let (_, task) = run_task(&api, &dir, "claude").await;
    let id = task["id"].as_str().unwrap().to_owned();
    let resume = task["resumeId"].as_str().unwrap_or_default().to_owned();
    assert!(!resume.is_empty(), "the run kept a conversation: {task}");
    let out = dir.join("opened-in.txt");
    api.cmd("settings.set", json!({ "key": "terminal.terminal", "value": "custom" })).await;
    api.cmd("settings.set", json!({ "key": "terminal.command", "value": format!("printf '%s' {{line}} > '{}'", out.display()) })).await;
    let opened = api.cmd("runtime.terminal", json!({ "id": id, "app": true })).await;
    assert_eq!(opened["app"], true, "{opened}");
    let until = Instant::now() + Duration::from_secs(10);
    let line = loop {
        let got = std::fs::read_to_string(&out).unwrap_or_default();
        if !got.is_empty() || Instant::now() > until {
            break got;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(line.contains("--resume") && line.contains(&resume), "the app got the resumed conversation: {line:?}");
    assert!(line.contains("plain text"), "told to answer in plain text, as in wisp: {line:?}");
    let inside = api.cmd("terminal.get", json!({ "kind": "takeover", "id": id })).await;
    assert!(inside.is_null(), "wisp's own terminal stays shut: {inside}");
    let made = api.cmd("runtime.create", json!({ "prompt": "say hi", "cwd": dir.join("proj"), "agent": "claude", "hold": true })).await;
    let none = api.try_cmd("runtime.terminal", json!({ "id": made["id"], "app": true })).await;
    assert!(none.to_string().contains("no conversation to take over"), "{none}");
    drop(serve);
}

/// Run app / Stop app on a task's row (v1 panel.js runLabel): wisp.terminal marks the task while its app runs
/// (`ext["wisp.terminal"].run.running`), and clears it when the app is stopped or exits by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_tasks_running_app_is_marked_on_its_row_until_it_stops_or_exits() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-run-mark");
    let (serve, port) = start_with(&dir, &[("SHELL", "/bin/sh")]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let (_, task) = run_task(&api, &dir, "claude").await;
    let id = task["id"].as_str().unwrap().to_owned();
    let running = |s: &Value| s.pointer("/ext/wisp.terminal/run/running").and_then(Value::as_bool);
    let wait = |want: bool| {
        let api = api.clone();
        let id = id.clone();
        async move {
            let until = Instant::now() + Duration::from_secs(15);
            loop {
                let s = api.cmd("runtime.get", json!({ "id": id })).await;
                if running(&s) == Some(want) || Instant::now() > until {
                    return s;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }
    };
    // a long-running app: marked; Stop clears it
    let started = api.cmd("terminal.run.start", json!({ "id": id, "command": "sleep 30", "cols": 80, "rows": 24 })).await;
    assert_eq!(started["started"], true, "{started}");
    assert_eq!(running(&wait(true).await), Some(true));
    api.cmd("terminal.close", json!({ "kind": "run", "id": id })).await;
    assert_eq!(running(&wait(false).await), Some(false));
    // one that exits by itself (after a beat, then at once): cleared without anyone stopping it, never left marked
    api.cmd("terminal.run.start", json!({ "id": id, "command": "sleep 1", "cols": 80, "rows": 24 })).await;
    assert_eq!(running(&wait(true).await), Some(true));
    assert_eq!(running(&wait(false).await), Some(false), "an app that exited isn't running");
    api.cmd("terminal.run.start", json!({ "id": id, "command": "true", "cols": 80, "rows": 24 })).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(running(&api.cmd("runtime.get", json!({ "id": id })).await), Some(false), "an app that exits at once isn't left marked");
    drop(serve);
}

/// v1 runs.js pickPort for the app (ADR-0086): the task's own app port held by another program (or in a range Windows
/// reserves) doesn't stop Run; the app gets the next free one as PORT, and Run's answer, run.info and the row's mark all
/// say that port, never the one recomputed from the id.
#[tokio::test(flavor = "multi_thread")]
async fn a_taken_app_port_still_runs_the_app_and_every_caller_says_the_real_port() {
    if cfg!(windows) {
        return;
    }
    let dir = temp("serve-run-port");
    let (serve, port) = start_with(&dir, &[("SHELL", "/bin/sh")]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let (_, task) = run_task(&api, &dir, "claude").await;
    let id = task["id"].as_str().unwrap().to_owned();
    // wisp_terminal_core::run::port_for: the app's own port, held here (listening) as another program would
    let h = id.chars().fold(7_u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
    let derived = 41_000 + u16::try_from(h % 900).unwrap();
    // held by this test, or already by another program on the runner: either way the app's own port is taken, which is
    // what this test needs (a bind that fails for that reason isn't a test failure)
    let _held = match std::net::TcpListener::bind(("127.0.0.1", derived)) {
        Ok(l) => Some(l),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => None,
        Err(e) => panic!("holding port {derived}: {e}"),
    };
    let said = dir.join("port.txt");
    let command = format!("echo \"$PORT\" > '{}'; sleep 30", said.display());
    let started = api.cmd("terminal.run.start", json!({ "id": id, "command": command, "cols": 80, "rows": 24 })).await;
    assert_eq!(started["started"], true, "{started}");
    let given = u16::try_from(started["port"].as_u64().unwrap()).unwrap();
    assert_ne!(given, derived, "not the taken port: {started}");
    let until = Instant::now() + Duration::from_secs(15);
    let env = loop {
        if let Ok(s) = std::fs::read_to_string(&said)
            && !s.trim().is_empty()
        {
            break s.trim().to_owned();
        }
        assert!(Instant::now() < until, "the app never started");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(env, given.to_string(), "the app's PORT is the port Run says");
    let info = api.cmd("terminal.run.info", json!({ "id": id })).await;
    assert_eq!((info["open"].as_bool(), info["port"].as_u64()), (Some(true), Some(u64::from(given))), "{info}");
    let again = api.cmd("terminal.run.start", json!({ "id": id, "command": command, "cols": 80, "rows": 24 })).await;
    assert_eq!((again["started"].as_bool(), again["port"].as_u64()), (Some(false), Some(u64::from(given))), "{again}");
    let row = api.cmd("runtime.get", json!({ "id": id })).await;
    assert_eq!(row.pointer("/ext/wisp.terminal/run/port").and_then(Value::as_u64), Some(u64::from(given)), "the row's mark");
    api.cmd("terminal.close", json!({ "kind": "run", "id": id })).await;
    drop(serve);
}

/// v1 runs.js `start` stops the old app before it picks a port, giving it `STOP_GRACE_MS` (3 s) to go before SIGKILL
/// (ADR-0086): a restart waits for the old app's tree to be gone, so an app that takes a while to let go of its port
/// after the signal (2.2 s here: past the 2 s spawns get by default) ends on its own and gets its own port back (the
/// same origin, its storage kept), never the next one.
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_app_slow_to_exit_ends_on_its_own_and_gets_its_own_port_back() {
    if cfg!(windows) || std::process::Command::new("python3").arg("-V").output().is_err() {
        return;
    }
    let dir = temp("serve-run-restart");
    let (serve, port) = start_with(&dir, &[("SHELL", "/bin/sh")]);
    let api = Arc::new(Api { http: reqwest::Client::new(), port, n: 0.into() });
    let (_, task) = run_task(&api, &dir, "claude").await;
    let id = task["id"].as_str().unwrap().to_owned();
    // holds PORT (with SO_REUSEADDR, as dev servers bind); on the hang-up (a PTY's) or a TERM it takes 2.2 s to go, the
    // port still held, and says it ended. It says it listens in `ready.txt`, never probed with a connect: app ports sit
    // in Linux's ephemeral range, so a connect before it listens may be given that port as its source (TCP's
    // simultaneous open joins the socket to itself: "it answers"), and that socket's TIME_WAIT, made without
    // SO_REUSEADDR, then keeps every bind off the port for 60 s (ports.rs tests): the restart got the next port (CI)
    let app = dir.join("slow_app.py");
    let clean = dir.join("clean.txt");
    let ready = dir.join("ready.txt");
    std::fs::write(
        &app,
        "import os, signal, socket, sys, time\n\
         def bye(*_):\n    time.sleep(2.2); open(sys.argv[1], 'a').write('clean\\n'); sys.exit(0)\n\
         signal.signal(signal.SIGHUP, bye); signal.signal(signal.SIGTERM, bye)\n\
         s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)\n\
         s.bind(('127.0.0.1', int(os.environ['PORT']))); s.listen()\n\
         open(sys.argv[2], 'a').write('up\\n')\n\
         while True:\n    c, _ = s.accept(); c.close()\n",
    )
    .unwrap();
    let command = format!("exec python3 '{}' '{}' '{}'", app.display(), clean.display(), ready.display());
    // the `n`th app started listens (on the PORT it was given)
    let up = |n: usize| {
        let ready = ready.clone();
        async move {
            let until = Instant::now() + Duration::from_secs(15);
            while std::fs::read_to_string(&ready).unwrap_or_default().lines().count() < n {
                assert!(Instant::now() < until, "app {n} never listened");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    };
    let first = api.cmd("terminal.run.start", json!({ "id": id, "command": command, "cols": 80, "rows": 24 })).await;
    let own = first["port"].as_u64().unwrap();
    up(1).await;
    let t0 = Instant::now();
    let again = api.cmd("terminal.run.start", json!({ "id": id, "command": command, "cols": 80, "rows": 24, "restart": true })).await;
    assert_eq!((again["started"].as_bool(), again["port"].as_u64()), (Some(true), Some(own)), "its own port back: {again}");
    assert!(t0.elapsed() >= Duration::from_millis(2100), "the old app was waited for ({:?})", t0.elapsed());
    assert_eq!(std::fs::read_to_string(&clean).unwrap_or_default(), "clean\n", "it ended on its own, not cut off by SIGKILL");
    up(2).await;
    api.cmd("terminal.close", json!({ "kind": "run", "id": id })).await;
    drop(serve);
}
