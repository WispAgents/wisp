//! Secret requests and 1Password (ADR-0182) through the real binary: the switch hides the agent's `secret_request`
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
