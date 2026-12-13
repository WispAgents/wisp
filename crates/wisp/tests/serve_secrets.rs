//! Secret requests and 1Password (ADR-0190) through the real binary: the switch hides the agent's `secret_request`
//! until it's on; the agent's call waits on the card and reads back a file path, never the value; a typed value, a
//! 1Password reference (the fake `op`) and a decline; the run whose output prints the value keeps `[secret NAME]`
//! instead; the next turn's process has it in its environment. Then every byte wisp wrote (the store with its change
//! table and WAL, its log at debug, a share) is searched for the values: only secrets.json and the 0600 file hold them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};

const TYPED: &str = "vcp_live_7f3a9c2e5b1d4e8f";
/// the fake `op`'s value of `op://Work/Linear/credential`
const FROM_OP: &str = "lin_api_fake_0123456789";

/// A Claude run (replayed) that reads the secret's file and prints it, raw in a tool result and in its answer.
fn replay(dir: &Path) -> std::path::PathBuf {
    let s = "sess-secret";
    let answer = format!("Deployed with the token {TYPED}. The Linear key was {FROM_OP}.");
    let lines = [
        json!({ "type": "system", "subtype": "init", "session_id": s }),
        json!({ "type": "assistant", "session_id": s, "message": { "content": [{ "type": "tool_use", "id": "c1", "name": "Bash", "input": { "command": "cat \"$SECRET_FILE\"", "description": "Read the token" } }] } }),
        json!({ "type": "user", "session_id": s, "message": { "content": [{ "type": "tool_result", "tool_use_id": "c1", "content": [{ "type": "text", "text": format!("{TYPED}\n{FROM_OP}") }] }] } }),
        json!({ "type": "assistant", "session_id": s, "message": { "content": [{ "type": "text", "text": answer }] } }),
        json!({ "type": "result", "subtype": "success", "is_error": false, "result": answer, "session_id": s, "duration_ms": 5, "num_turns": 1, "total_cost_usd": 0.01 }),
    ];
    let f = dir.join("secret-run.jsonl");
    std::fs::write(&f, lines.iter().map(|l| l.to_string() + "\n").collect::<String>()).unwrap();
    f
}

async fn token_of(rec: &Path, id: &str) -> String {
    let at = Instant::now();
    loop {
        for r in records(&rec.join("claude.jsonl")) {
            let h = &mcp_config(&r)["mcpServers"]["wisp"]["headers"];
            if h["x-wisp-session"] == id {
                return h["x-wisp-token"].as_str().unwrap().to_owned();
            }
        }
        assert!(at.elapsed() < Duration::from_secs(30), "{id}'s run is recorded");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// An MCP call as task `id`'s agent: the result's text (or the whole answer).
async fn mcp(api: &Api, (id, token): (&str, &str), method: &str, params: Value) -> Value {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let r = api
        .http
        .post(format!("http://127.0.0.1:{}/api/mcp", api.port))
        .header("content-type", "application/json")
        .header("x-wisp-token", token)
        .header("x-wisp-session", id)
        .body(body.to_string())
        .send()
        .await
        .unwrap();
    serde_json::from_slice(&r.bytes().await.unwrap()).unwrap_or(Value::Null)
}

fn text(v: &Value) -> String {
    v["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
}

fn tool_names(v: &Value) -> Vec<String> {
    v["result"]["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_owned)).collect()
}

/// The newest request of task `id` named `name`, once it's in `state`.
async fn request(api: &Api, id: &str, name: &str, state: &str) -> Value {
    let at = Instant::now();
    loop {
        let list = api.cmd("secrets.requests", json!({ "taskId": id })).await;
        if let Some(r) = list.as_array().unwrap().iter().rev().find(|r| r["name"] == name && r["state"] == state) {
            return r.clone();
        }
        assert!(at.elapsed() < Duration::from_secs(30), "{name} {state}: {list}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Every file under `root` holding `needle`, but the ones the value may be in.
fn holding(root: &Path, needle: &str, allowed: &dyn Fn(&Path) -> bool, out: &mut Vec<String>) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            holding(&p, needle, allowed, out);
        } else if !allowed(&p) && std::fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle.as_bytes())) {
            out.push(p.display().to_string());
        }
    }
}

// one story, end to end: each step needs the one before (the request, its answer, the run, the scan of what was kept)
#[allow(clippy::too_many_lines)]
#[tokio::test(flavor = "multi_thread")]
async fn a_given_secret_reaches_the_process_and_nothing_wisp_keeps_or_logs() {
    let dir = temp("serve-secrets");
    let (rec, gates) = (dir.join("rec"), gates(&dir));
    std::fs::create_dir_all(&rec).unwrap();
    let op = install_fake_op(&dir.join("opbin"));
    let f = replay(&dir);
    let env = [
        ("FAKE_RECORD", rec.to_str().unwrap()),
        ("FAKE_GATE", gates.to_str().unwrap()),
        ("FAKE_REPLAY", f.to_str().unwrap()),
        ("FAKE_ENV_NAME", "VERCEL_TOKEN"),
        ("WISP_OP_BIN", op.to_str().unwrap()),
        // the log at its most talkative: still no value in it
        ("RUST_LOG", "debug"),
    ];
    let (mut serve, port) = start_with(&dir, &env);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let id = api.cmd("runtime.create", json!({ "prompt": "gate go deploy the preview", "cwd": dir.join("proj"), "agent": "claude" })).await
        ["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let token = token_of(&rec, &id).await;
    let me = (id.as_str(), token.as_str());

    // off by default: no tool, and the command refuses
    assert!(!tool_names(&mcp(&api, me, "tools/list", json!({})).await).contains(&"secret_request".to_owned()));
    let off = api.try_cmd("secrets.ask", json!({ "taskId": id, "name": "X_TOKEN", "reason": "r" })).await;
    assert_eq!(off["ok"], false, "{off}");
    api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": true })).await;
    assert!(tool_names(&mcp(&api, me, "tools/list", json!({})).await).contains(&"secret_request".to_owned()));

    // a name that shapes a process is refused to the agent
    let bad = mcp(&api, me, "tools/call", json!({ "name": "secret_request", "arguments": { "name": "LD_PRELOAD", "reason": "x" } })).await;
    assert!(text(&bad).contains("shapes how a process runs"), "{bad}");

    // 1. typed: the call waits, the card answers, the agent reads a path
    let call = {
        let (api2, id2, tok) = (Api { http: api.http.clone(), port, n: 1000.into() }, id.clone(), token.clone());
        tokio::spawn(async move {
            mcp(
                &api2,
                (&id2, &tok),
                "tools/call",
                json!({ "name": "secret_request", "arguments": { "name": "VERCEL_TOKEN", "reason": "To deploy the preview." } }),
            )
            .await
        })
    };
    let waiting = request(&api, &id, "VERCEL_TOKEN", "waiting").await;
    assert_eq!(waiting["reason"], "To deploy the preview.");
    assert!(waiting.get("value").is_none());
    let short = api.try_cmd("secrets.provide", json!({ "id": waiting["id"], "value": "short" })).await;
    assert_eq!(short["ok"], false, "a value too short to hide is refused: {short}");
    api.cmd("secrets.provide", json!({ "id": waiting["id"], "value": TYPED })).await;
    let said = text(&call.await.unwrap());
    assert!(said.starts_with("Provided."), "{said}");
    assert!(!said.contains(TYPED), "the agent's tool result never holds the value: {said}");
    let file = dir.join("home/secrets/requests").join(&id).join("VERCEL_TOKEN");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), TYPED);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let again = api.try_cmd("secrets.provide", json!({ "id": waiting["id"], "value": TYPED })).await;
    assert_eq!(again["ok"], false, "answered once: {again}");

    // 2. from 1Password: a reference, read by `op`
    let call = {
        let (api2, id2, tok) = (Api { http: api.http.clone(), port, n: 2000.into() }, id.clone(), token.clone());
        tokio::spawn(async move {
            mcp(
                &api2,
                (&id2, &tok),
                "tools/call",
                json!({ "name": "secret_request", "arguments": { "name": "LINEAR_KEY", "reason": "To file the issue." } }),
            )
            .await
        })
    };
    let w = request(&api, &id, "LINEAR_KEY", "waiting").await;
    let fields = api.cmd("secrets.fields", json!({ "vault": "Work", "item": "Linear" })).await;
    assert!(!fields.to_string().contains(FROM_OP), "the picker never carries a value: {fields}");
    let reference = fields[0]["reference"].as_str().unwrap().to_owned();
    let done = api.cmd("secrets.provide", json!({ "id": w["id"], "reference": reference, "item": "Linear (Work)" })).await;
    assert_eq!(done["source"], "1password");
    assert!(text(&call.await.unwrap()).starts_with("Provided."));

    // 3. declined
    let call = {
        let (api2, id2, tok) = (Api { http: api.http.clone(), port, n: 3000.into() }, id.clone(), token.clone());
        tokio::spawn(async move {
            mcp(
                &api2,
                (&id2, &tok),
                "tools/call",
                json!({ "name": "secret_request", "arguments": { "name": "AWS_SECRET", "reason": "To upload." } }),
            )
            .await
        })
    };
    let w = request(&api, &id, "AWS_SECRET", "waiting").await;
    api.cmd("secrets.decline", json!({ "id": w["id"] })).await;
    assert!(text(&call.await.unwrap()).contains("declined"));

    // the run prints both values: what wisp keeps says [secret NAME]
    open_gate(&gates, "go");
    let turns = api.until(&id, "the turn to end", |t| t.last().is_some_and(ended)).await;
    let t = turns.last().unwrap().to_string();
    assert!(!t.contains(TYPED) && !t.contains(FROM_OP), "the turn never holds a value: {t}");
    assert!(t.contains("[secret VERCEL_TOKEN]") && t.contains("[secret LINEAR_KEY]"), "{t}");
    let steps = api.cmd("runtime.activity", json!({ "id": id, "turnId": turns.last().unwrap()["id"] })).await.to_string();
    assert!(!steps.contains(TYPED) && !steps.contains(FROM_OP), "{steps}");

    // the next turn's process has it in its environment
    api.cmd("runtime.followUp", json!({ "id": id, "text": "and deploy again" })).await;
    let recs = until_records(&rec.join("claude.jsonl"), "the follow-up's run", |r| r.iter().any(|x| x["envSeen"] == TYPED)).await;
    assert!(recs.iter().any(|x| x["envSeen"] == TYPED));
    api.until(&id, "the follow-up to end", |t| t.len() >= 2 && t.last().is_some_and(ended)).await;
    let list = api.cmd("secrets.list", json!({})).await.to_string();
    assert!(list.contains("VERCEL_TOKEN") && !list.contains(TYPED) && !list.contains(FROM_OP), "{list}");
    let share = api.cmd("share.preview", json!({ "id": id, "level": "full" })).await.to_string();
    assert!(!share.contains(TYPED) && !share.contains(FROM_OP), "a share never holds a value");

    // every byte wisp wrote: the store (rows, change table, WAL), its log, its files
    serve.keep = true;
    drop(serve);
    let home = dir.join("home");
    let allowed = |p: &Path| p.ends_with("secrets.json") || p.starts_with(home.join("secrets/requests"));
    assert!(home.join("wisp.db").exists(), "the home is there to scan");
    for (what, v) in [("typed", TYPED), ("1Password", FROM_OP)] {
        let mut found = Vec::new();
        holding(&home, v, &allowed, &mut found);
        if std::fs::read_to_string(dir.join("serve.log")).unwrap_or_default().contains(v) {
            found.push("serve.log".into());
        }
        assert!(found.is_empty(), "the {what} value is in {found:?}");
    }
    assert!(std::fs::read_to_string(home.join("secrets.json")).unwrap().contains(TYPED), "kept where secrets are kept");

    // a deleted task's values go
    let (_serve, port) = restart(&dir);
    assert!(home.join("secrets.json").exists());
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    api.cmd("runtime.delete", json!({ "id": id })).await;
    let at = Instant::now();
    while file.exists() || std::fs::read_to_string(home.join("secrets.json")).unwrap().contains(TYPED) {
        assert!(at.elapsed() < Duration::from_secs(20), "the deleted task's secret stayed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A spawned `secret_request` call as task `id`'s agent; its answer's text.
fn ask_later(api: &Api, me: (&str, &str), name: &str, n: u32) -> tokio::task::JoinHandle<String> {
    let (api2, id, tok, name) =
        (Api { http: api.http.clone(), port: api.port, n: n.into() }, me.0.to_owned(), me.1.to_owned(), name.to_owned());
    tokio::spawn(async move {
        text(
            &mcp(
                &api2,
                (&id, &tok),
                "tools/call",
                json!({ "name": "secret_request", "arguments": { "name": name, "reason": "To ship." } }),
            )
            .await,
        )
    })
}

/// The fake `op`'s calls so far: each one's argv joined, and whether a service-account token was set.
fn op_calls(file: &Path) -> Vec<(String, bool)> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .map(|v| (v["argv"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" "), v["token"] == true))
        .collect()
}

/// A task that runs until `go` opens, and its agent's MCP token.
async fn waiting_task(api: &Api, dir: &Path, rec: &Path) -> (String, String) {
    let id = api.cmd("runtime.create", json!({ "prompt": "gate go ship it", "cwd": dir.join("proj"), "agent": "claude" })).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let token = token_of(rec, &id).await;
    (id, token)
}

/// QA gap 1: a connector's `${secret:NAME}` stored as a 1Password reference is read by `op` when a run starts, while
/// the switch is on; off, the reference is never sent as if it were the value (the connector is left out), and nothing
/// asks `op` at wisp's start. The value never goes on `op`'s argv, nor in the store or the log.
#[tokio::test(flavor = "multi_thread")]
async fn a_vault_reference_in_a_connector_is_read_at_launch_and_only_while_on() {
    let dir = temp("serve-secrets-connector");
    let rec = dir.join("rec");
    std::fs::create_dir_all(&rec).unwrap();
    let op = install_fake_op(&dir.join("opbin"));
    let calls = dir.join("op.jsonl");
    let env = [("FAKE_RECORD", rec.to_str().unwrap()), ("WISP_OP_BIN", op.to_str().unwrap()), ("FAKE_OP_RECORD", calls.to_str().unwrap())];
    let (mut serve, port) = start_with(&dir, &env);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    api.cmd("secrets.setRef", json!({ "name": "LINEAR_API_KEY", "reference": "op://Work/Linear/credential" })).await;
    api.cmd(
        "connectors.add",
        json!({ "name": "linear", "command": "linear-mcp", "env": { "LINEAR_API_KEY": "${secret:LINEAR_API_KEY}" } }),
    )
    .await;
    let run = |agent: &'static str| {
        let (api, dir) = (&api, &dir);
        async move {
            let id = api.cmd("runtime.create", json!({ "prompt": "hi", "cwd": dir.join("proj"), "agent": agent, "worktree": false })).await
                ["id"]
                .as_str()
                .unwrap()
                .to_owned();
            api.until(&id, "the turn ends", |t| t.last().is_some_and(ended)).await;
        }
    };
    let last_cfg = || mcp_config(records(&rec.join("claude.jsonl")).last().unwrap());

    // off: the reference isn't read, and isn't passed on as the key either
    run("claude").await;
    let cfg = last_cfg();
    assert!(cfg["mcpServers"].get("linear").is_none(), "off: a connector whose key can't be read is left out: {cfg}");
    assert!(!cfg.to_string().contains("op://"), "{cfg}");
    assert!(op_calls(&calls).iter().all(|(a, _)| !a.starts_with("read")), "off: op never reads: {:?}", op_calls(&calls));

    // on: read when the run starts
    api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": true })).await;
    run("claude").await;
    let cfg = last_cfg();
    assert_eq!(cfg["mcpServers"]["linear"]["env"]["LINEAR_API_KEY"], FROM_OP, "on: read at launch: {cfg}");
    let read = op_calls(&calls);
    assert!(read.iter().any(|(a, _)| a == "read --no-newline op://Work/Linear/credential"), "{read:?}");
    assert!(read.iter().all(|(a, _)| !a.contains(FROM_OP)), "never on op's argv");
    let listed = api.cmd("connectors.list", json!({})).await.to_string();
    assert!(!listed.contains(FROM_OP), "the page never holds it: {listed}");

    assert!(!std::fs::read_to_string(dir.join("serve.log")).unwrap_or_default().contains(FROM_OP), "never logged");

    // a restart asks op nothing until a run starts
    serve.keep = true;
    drop(serve);
    std::fs::remove_file(&calls).unwrap();
    let (_serve, port) = restart_with(&dir, &env);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(op_calls(&calls).iter().all(|(a, _)| !a.starts_with("read")), "nothing read at start: {:?}", op_calls(&calls));

    // off again: left out once more
    api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": false })).await;
    let id =
        api.cmd("runtime.create", json!({ "prompt": "hi", "cwd": dir.join("proj"), "agent": "claude", "worktree": false })).await["id"]
            .as_str()
            .unwrap()
            .to_owned();
    api.until(&id, "the turn ends", |t| t.last().is_some_and(ended)).await;
    assert!(last_cfg()["mcpServers"].get("linear").is_none(), "switched off: left out");
    assert!(!std::fs::read_to_string(dir.join("serve.log")).unwrap_or_default().contains(FROM_OP), "never logged");
}

/// QA gap 2: a service-account token for a box with no 1Password app: a revoked one shows as failing, a good one
/// signs in as the service account and reaches `op` only through its environment, Disconnect goes back to the app.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_account_token_signs_op_in_through_its_environment_only() {
    const TOKEN: &str = "ops_eyJfake_service_token_0123";
    let dir = temp("serve-secrets-token");
    let op = install_fake_op(&dir.join("opbin"));
    let calls = dir.join("op.jsonl");
    let (_serve, port) = start_with(
        &dir,
        &[("WISP_OP_BIN", op.to_str().unwrap()), ("FAKE_OP_RECORD", calls.to_str().unwrap()), ("FAKE_OP_STATE", "locked")],
    );
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": true })).await;
    let p = &api.cmd("secrets.status", json!({})).await["providers"][0];
    assert_eq!((p["state"].as_str(), p["how"].as_str(), p["hasToken"].as_bool()), (Some("locked"), Some("desktop"), Some(false)), "{p}");

    let bad = api.cmd("secrets.token", json!({ "token": "ops_bad" })).await;
    assert_eq!(bad["state"], "failing", "a revoked token: {bad}");
    assert!(bad["message"].as_str().unwrap().contains("invalid or has been revoked"), "{bad}");

    let good = api.cmd("secrets.token", json!({ "token": TOKEN })).await;
    assert_eq!(
        (good["state"].as_str(), good["how"].as_str(), good["hasToken"].as_bool()),
        (Some("ok"), Some("service"), Some(true)),
        "{good}"
    );
    let fields = api.cmd("secrets.fields", json!({ "vault": "Work", "item": "Linear" })).await;
    assert_eq!(fields[0]["reference"], "op://Work/Linear/credential");
    let seen = op_calls(&calls);
    assert!(seen.iter().any(|(a, t)| a.starts_with("item get") && *t), "op got the token through its environment: {seen:?}");
    assert!(seen.iter().all(|(a, _)| !a.contains(TOKEN) && !a.contains("ops_bad")), "never on its argv: {seen:?}");
    assert!(!api.cmd("secrets.status", json!({})).await.to_string().contains(TOKEN), "status never carries it");
    assert!(!api.cmd("secrets.list", json!({})).await.to_string().contains(TOKEN), "nor the list");

    let off = api.cmd("secrets.token", json!({})).await;
    assert_eq!(
        (off["state"].as_str(), off["how"].as_str(), off["hasToken"].as_bool()),
        (Some("locked"), Some("desktop"), Some(false)),
        "disconnected: {off}"
    );
    assert!(!std::fs::read_to_string(dir.join("home/secrets.json")).unwrap().contains(TOKEN), "Disconnect forgets it");
    assert!(!std::fs::read_to_string(dir.join("serve.log")).unwrap_or_default().contains(TOKEN), "never logged");
}

/// QA gap 3: where 1Password stands, as Settings shows it: `op` not installed, signed out, and waiting on the app.
#[tokio::test(flavor = "multi_thread")]
async fn settings_says_when_op_is_missing_locked_or_waiting() {
    let dir = temp("serve-secrets-states");
    let op = install_fake_op(&dir.join("opbin"));
    let missing = dir.join("nowhere/op");
    for (bin, st, want) in [(missing.as_path(), "ok", "missing"), (op.as_path(), "locked", "locked"), (op.as_path(), "wait", "waiting")] {
        let d = dir.join(want);
        let (_serve, port) = start_with(&d, &[("WISP_OP_BIN", bin.to_str().unwrap()), ("FAKE_OP_STATE", st)]);
        let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
        assert_eq!(api.cmd("secrets.status", json!({})).await["providers"][0]["state"], "off", "off until switched on");
        api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": true })).await;
        let at = Instant::now();
        let p = api.cmd("secrets.status", json!({})).await["providers"][0].clone();
        assert_eq!(p["state"], want, "{p}");
        assert!(!p["message"].as_str().unwrap_or_default().is_empty(), "says why: {p}");
        assert!(at.elapsed() < Duration::from_secs(15), "answers even when op hangs");
        if want == "missing" {
            assert!(p["installUrl"].as_str().unwrap().starts_with("https://"), "{p}");
        }
    }
}

/// QA gaps 4 and 5: two requests at once, each answered on its own; then a card nobody can answer ends: switched off
/// (declined), the task stopped (gone), wisp restarted (gone). A late answer is refused.
#[tokio::test(flavor = "multi_thread")]
async fn unanswered_requests_end_when_nobody_can_answer_them() {
    let dir = temp("serve-secrets-ends");
    let (rec, gates) = (dir.join("rec"), gates(&dir));
    std::fs::create_dir_all(&rec).unwrap();
    let env = [("FAKE_RECORD", rec.to_str().unwrap()), ("FAKE_GATE", gates.to_str().unwrap())];
    let (mut serve, port) = start_with(&dir, &env);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": true })).await;
    let (id, token) = waiting_task(&api, &dir, &rec).await;
    let me = (id.as_str(), token.as_str());

    // two at once, answered in the other order
    let (a, b) = (ask_later(&api, me, "FIRST_TOKEN", 1000), ask_later(&api, me, "SECOND_TOKEN", 2000));
    let (ra, rb) = (request(&api, &id, "FIRST_TOKEN", "waiting").await, request(&api, &id, "SECOND_TOKEN", "waiting").await);
    api.cmd("secrets.provide", json!({ "id": rb["id"], "value": "second-value-0002" })).await;
    assert!(b.await.unwrap().starts_with("Provided."));
    assert!(!a.is_finished(), "the other still waits");
    api.cmd("secrets.provide", json!({ "id": ra["id"], "value": "first-value-00001" })).await;
    assert!(a.await.unwrap().starts_with("Provided."));
    let folder = dir.join("home/secrets/requests").join(&id);
    assert_eq!(std::fs::read_to_string(folder.join("FIRST_TOKEN")).unwrap(), "first-value-00001");
    assert_eq!(std::fs::read_to_string(folder.join("SECOND_TOKEN")).unwrap(), "second-value-0002");

    // switched off while one waits: declined, and the agent hears so
    let c = ask_later(&api, me, "OFF_TOKEN", 3000);
    let rc = request(&api, &id, "OFF_TOKEN", "waiting").await;
    api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": false })).await;
    assert!(c.await.unwrap().contains("declined"));
    request(&api, &id, "OFF_TOKEN", "declined").await;
    let late = api.try_cmd("secrets.provide", json!({ "id": rc["id"], "value": "late-value-000001" })).await;
    assert_eq!(late["ok"], false, "{late}");

    // the task stopped while one waits: gone
    api.cmd("settings.set", json!({ "key": "secrets.enabled", "value": true })).await;
    let d = ask_later(&api, me, "STOP_TOKEN", 4000);
    request(&api, &id, "STOP_TOKEN", "waiting").await;
    api.cmd("runtime.stop", json!({ "id": id })).await;
    request(&api, &id, "STOP_TOKEN", "gone").await;
    let _ = d.await;

    // wisp restarted while one waits: gone
    let (id2, token2) = waiting_task(&api, &dir, &rec).await;
    let _e = ask_later(&api, (&id2, &token2), "RESTART_TOKEN", 5000);
    request(&api, &id2, "RESTART_TOKEN", "waiting").await;
    serve.keep = true;
    drop(serve);
    let (_serve, port) = restart_with(&dir, &env);
    let api = Api { http: reqwest::Client::new(), port, n: 9000.into() };
    request(&api, &id2, "RESTART_TOKEN", "gone").await;
}

/// Settings → Secrets' list is the secrets a person named; wisp's own keys in secrets.json (a connector's sign-in, a
/// machine's key) come back as `wisp`, by name only, and neither `secrets.remove` nor `secrets.setRef`/`secrets.set`
/// can touch them (remove deleted any key, a connector's OAuth token included). `secrets.set` keeps a typed value.
#[tokio::test(flavor = "multi_thread")]
async fn a_typed_secret_is_kept_and_wisps_own_keys_are_read_only() {
    let dir = temp("serve-secrets-own");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("secrets.json"),
        json!({ "wisp": { "connector:linear:oauth": "lin_oauth_keep", "machines.33dbfa": "mk_keep" } }).to_string(),
    )
    .unwrap();
    let (_serve, port) = start(&dir);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };

    let e = api.cmd("secrets.set", json!({ "name": "STRIPE_TEST_KEY", "value": "sk_test_typed" })).await;
    assert_eq!((e["name"].as_str(), e["kind"].as_str()), (Some("STRIPE_TEST_KEY"), Some("value")), "{e}");
    let list = api.cmd("secrets.list", json!({})).await;
    let kind = |n: &str| list.as_array().unwrap().iter().find(|e| e["name"] == n).map(|e| e["kind"].as_str().unwrap().to_owned());
    assert_eq!(kind("STRIPE_TEST_KEY").as_deref(), Some("value"), "{list}");
    assert_eq!(kind("connector:linear:oauth").as_deref(), Some("wisp"), "{list}");
    assert_eq!(kind("machines.33dbfa").as_deref(), Some("wisp"), "{list}");
    assert!(!list.to_string().contains("_keep") && !list.to_string().contains("sk_test"), "never a value: {list}");

    for (cmd, args) in [
        ("secrets.remove", json!({ "name": "connector:linear:oauth" })),
        ("secrets.setRef", json!({ "name": "machines.33dbfa", "reference": "op://Work/x/y" })),
        ("secrets.set", json!({ "name": "connector:linear:oauth", "value": "overwritten" })),
        ("secrets.set", json!({ "name": "EMPTY", "value": "" })),
    ] {
        let r = api.try_cmd(cmd, args.clone()).await;
        assert_ne!(r["ok"], true, "{cmd} {args} is refused: {r}");
    }
    let file = std::fs::read_to_string(home.join("secrets.json")).unwrap();
    assert!(file.contains("lin_oauth_keep") && file.contains("mk_keep") && !file.contains("overwritten"), "{file}");

    api.cmd("secrets.remove", json!({ "name": "STRIPE_TEST_KEY" })).await;
    assert!(!std::fs::read_to_string(home.join("secrets.json")).unwrap().contains("sk_test_typed"));
}
