//! Sandboxes on the user's own destination (ADR-0192), end to end, no grid account: `sandbox.byoc` on, a Docker
//! destination added and set up, and `/sandbox` makes a box there, claims it, seeds the project into it, runs the task
//! there and drops the box with its task. The engine is a fake `docker` (a script) whose every container is a real
//! `wisp serve` started the way a box image starts one (`WISP_SANDBOX=1` and the claim's hash, nothing secret), so all
//! but the engine is wisp's real path: the provider's argv, the health wait, the claim, the `sandbox-http` machine.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::too_many_lines)]
#![cfg(unix)]

mod common;

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use common::{Api, script, start_with, temp};
use serde_json::{Value, json};

/// A fake engine: `run` starts `$FAKE_WISP_BIN serve` with the `-e` variables it was given (on the test's port, its
/// own home), `port` says where it listens, `ps`/`inspect`/`rm` read and end it. Every call's argv goes to `argv.log`.
const DOCKER: &str = r#"#!/bin/sh
D="$FAKE_DOCKER_DIR"
printf '%s\n' "$*" >> "$D/argv.log"
last=""; for a in "$@"; do last="$a"; done
case "$1" in
version) echo 27.0.0-fake ;;
info) echo '{"runc":{}}' ;;
pull|network) exit 0 ;;
run)
  shift; name=""; envs=""; labels=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --name) name="$2"; shift 2 ;;
      -e) envs="$envs $2"; shift 2 ;;
      --label) labels="$labels,$2"; shift 2 ;;
      --network|-p|-v) shift 2 ;;
      *) shift ;;
    esac
  done
  mkdir -p "$D/$name/home"
  env $envs WISP_HOST=127.0.0.1 WISP_PORT="$FAKE_DOCKER_PORT" WISP_HOME="$D/$name/wisp" HOME="$D/$name/home" \
    "$FAKE_WISP_BIN" serve </dev/null >"$D/$name/log" 2>&1 &
  echo $! > "$D/$name/pid"
  printf '{"ID":"%s","Labels":"%s","State":"running"}\n' "$name" "${labels#,}" > "$D/$name/ps"
  echo "$name"
  ;;
port) echo "127.0.0.1:$FAKE_DOCKER_PORT" ;;
ps) cat "$D"/*/ps 2>/dev/null; exit 0 ;;
inspect)
  if [ -f "$D/$last/ps" ]; then echo running; else echo "Error: No such container: $last" >&2; exit 1; fi ;;
rm)
  if [ -f "$D/$last/pid" ]; then kill "$(cat "$D/$last/pid")" 2>/dev/null; rm -f "$D/$last/ps" "$D/$last/pid"; echo "$last"
  else echo "Error: No such container: $last" >&2; exit 1; fi ;;
*) echo "fake docker: $1?" >&2; exit 1 ;;
esac
"#;

fn git(at: &Path, args: &[&str]) {
    let o = Command::new("git").current_dir(at).args(args).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

async fn until(what: &str, secs: u64, mut f: impl AsyncFnMut() -> Option<Value>) -> Value {
    let at = Instant::now();
    loop {
        if let Some(v) = f().await {
            return v;
        }
        assert!(at.elapsed() < Duration::from_secs(secs), "{what}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// ADR-0192 edge case: the whole path on a provider, without a grid account.
#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_provider_creates_claims_seeds_runs_and_drops_without_a_grid_account() {
    let dir = temp("serve-byoc");
    let proj = dir.join("proj");
    // 20 MB that doesn't compress, committed: the bundle goes up in two 16 MiB chunks (ADR-0192 §3.4)
    let mut x = 0x2545_f491_4f6c_dd1d_u64;
    let big: Vec<u8> = (0..20 << 20)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x.to_le_bytes()[0]
        })
        .collect();
    std::fs::write(proj.join("assets.bin"), &big).unwrap();
    git(&proj, &["init", "-q", "-b", "main"]);
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "first"]);
    std::fs::write(proj.join("math.js"), "export const add = (a, b) => a + b; // not committed\n").unwrap();
    let engine = dir.join("engine");
    std::fs::create_dir_all(engine.join("bin")).unwrap();
    script(&engine.join("bin/docker"), DOCKER, "");
    let path = format!("{}:{}", engine.join("bin").display(), std::env::var("PATH").unwrap_or_default());
    let box_port = free_port().to_string();
    let (engine_dir, wisp_bin) = (engine.display().to_string(), env!("CARGO_BIN_EXE_wisp").to_owned());
    let (serve, port) = start_with(
        &dir,
        &[
            ("PATH", &path),
            ("FAKE_DOCKER_DIR", &engine_dir),
            ("FAKE_DOCKER_PORT", &box_port),
            ("FAKE_WISP_BIN", &wisp_bin),
            ("WISP_SANDBOX_TICK_MS", "500"),
        ],
    );
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };

    // off by default (D-0023): no destination can be added
    let off = api.try_cmd("sandbox.dest.add", json!({ "name": "local", "provider": "docker" })).await;
    assert_eq!(off["ok"], false, "{off}");
    api.cmd("settings.set", json!({ "key": "sandbox.byoc", "value": true })).await;
    let providers = api.cmd("sandbox.providers", json!({})).await;
    assert!(providers.to_string().contains("\"docker\""), "{providers}");
    // AWS is offered beside it, as a self-TLS provider whose keys are secret fields (ADR-0192 §6.4)
    let aws = providers["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "aws")
        .unwrap_or_else(|| panic!("aws is a provider: {providers}"));
    assert_eq!(aws["selfTls"], true, "{aws}");
    let secret = |k: &str| aws["fields"].as_array().unwrap().iter().any(|f| f["key"] == k && f["secret"] == true);
    assert!(secret("access_key_id") && secret("secret_access_key"), "{aws}");
    // and Google Cloud, whose edge serves HTTPS itself: no pin (ADR-0192 §6.6)
    let gcp = providers["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "gcp")
        .unwrap_or_else(|| panic!("gcp is a provider: {providers}"));
    assert!(gcp.get("selfTls").is_none() && gcp["fields"].to_string().contains("service_account_json"), "{gcp}");
    // and Azure Container Instances, self-TLS like AWS, its client secret a secret field (ADR-0192 §6.5)
    let azure = providers["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "azure")
        .unwrap_or_else(|| panic!("azure is a provider: {providers}"));
    assert_eq!(azure["selfTls"], true, "{azure}");
    assert!(azure["fields"].as_array().unwrap().iter().any(|f| f["key"] == "client_secret" && f["secret"] == true), "{azure}");
    // and Vercel Sandbox, whose edge serves HTTPS: no pin, its token a secret field (ADR-0192 §6.3)
    let vercel = providers["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "vercel")
        .unwrap_or_else(|| panic!("vercel is a provider: {providers}"));
    assert!(vercel.get("selfTls").is_none(), "{vercel}");
    assert!(vercel["fields"].as_array().unwrap().iter().any(|f| f["key"] == "token" && f["secret"] == true), "{vercel}");
    // and Cloudflare Containers behind its router Worker: no pin, its API token a secret field (ADR-0192 §6.2)
    let cf = providers["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "cloudflare")
        .unwrap_or_else(|| panic!("cloudflare is a provider: {providers}"));
    assert!(cf.get("selfTls").is_none(), "{cf}");
    assert!(cf["fields"].as_array().unwrap().iter().any(|f| f["key"] == "api_token" && f["secret"] == true), "{cf}");
    // and Docker Sandboxes on this computer: local, nothing secret to give it
    let sbx = providers["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "sbx")
        .unwrap_or_else(|| panic!("sbx is a provider: {providers}"));
    assert!(sbx["local"] == true && sbx["fields"].as_array().unwrap().iter().all(|f| f.get("secret").is_none_or(|s| s == false)), "{sbx}");
    api.cmd("sandbox.dest.add", json!({ "name": "local", "provider": "docker" })).await;
    let setup = api.cmd("sandbox.dest.setup", json!({ "name": "local" })).await;
    let steps = setup["steps"].as_array().unwrap();
    assert!(!steps.is_empty() && steps.iter().all(|s| s["state"] == "done"), "{setup}");
    let test = api.cmd("sandbox.dest.test", json!({ "name": "local" })).await;
    assert_eq!(test["status"]["ready"], true, "{test}");
    if cfg!(target_os = "macos") {
        assert!(test["status"]["note"].as_str().unwrap_or_default().contains("not isolation"), "{test}");
    }
    api.cmd("sandbox.default", json!({ "name": "local" })).await;

    // Claude needs a sign-in for sandboxes: here, the key kept on this computer
    let launch = json!({ "prompt": "fix the add bug", "cwd": proj, "agent": "claude" });
    let no = api.try_cmd("sandbox.launch", launch.clone()).await;
    assert!(no.to_string().contains("Sign in to Claude for sandboxes"), "{no}");
    let key = "sk-ant-api03-byoc-test-key-never-in-an-argv";
    api.cmd("sandbox.env", json!({ "key": "ANTHROPIC_API_KEY", "value": key })).await;

    let made = api.cmd("sandbox.launch", launch).await;
    let (machine, task) = (made["machine"].as_str().unwrap().to_owned(), made["task"].as_str().unwrap().to_owned());
    let via = |cmd: &str, args: Value| {
        let (http, machine, cmd) = (api.http.clone(), machine.clone(), cmd.to_owned());
        async move {
            let r = http
                .post(format!("http://127.0.0.1:{port}/api/peer/{machine}/api/cmd"))
                .header("content-type", "application/json")
                .header("idempotency-key", format!("t-{}", Instant::now().elapsed().as_nanos()))
                .body(json!({ "cmd": cmd, "args": args }).to_string())
                .send()
                .await
                .unwrap();
            serde_json::from_slice::<Value>(&r.bytes().await.unwrap()).unwrap()
        }
    };
    let s = until("the sandbox's task ends", 90, async || {
        let s = via("runtime.get", json!({ "id": task })).await;
        (s["ok"] == true && s["result"]["state"] != "running").then_some(s)
    })
    .await;
    let cwd = s["result"]["cwd"].as_str().unwrap_or_default().to_owned();
    assert!(Path::new(&cwd).ends_with("code/proj"), "{s}");
    assert!(cwd.starts_with(&engine_dir), "it ran in the box's own home: {cwd}");
    let patch = via("sandbox.patch", json!({ "cwd": cwd })).await;
    assert_eq!(patch["ok"], true, "the project came in through a seed: {patch}");
    assert_eq!(std::fs::read(Path::new(&cwd).join("assets.bin")).unwrap(), big, "the chunked file came whole");
    let seeds = std::fs::read_to_string(engine.join("argv.log")).unwrap_or_default();
    let incoming: Vec<_> = std::fs::read_dir(Path::new(&cwd).parent().unwrap().parent().unwrap().join(".sandbox/incoming"))
        .map(|d| d.flatten().count())
        .into_iter()
        .collect();
    assert!(!seeds.is_empty() && incoming.iter().all(|n| *n <= 2), "chunks joined and gone: {incoming:?}");

    // listed with its destination; the engine was never handed a secret
    let info = api.cmd("sandbox.info", json!({})).await;
    assert_eq!(info["sandboxes"][0]["destination"], "local", "{info}");
    assert_eq!(info["sandboxes"][0]["provider"], "docker", "{info}");
    let argv = std::fs::read_to_string(engine.join("argv.log")).unwrap();
    assert!(argv.contains("WISP_SANDBOX_CLAIM=sha256:"), "{argv}");
    assert!(!argv.contains(key) && !argv.contains("wsb_") && !argv.contains("ANTHROPIC"), "{argv}");

    // the task deleted on the sandbox: the box goes with it, on the engine too
    via("runtime.delete", json!({ "id": task })).await;
    until("the sandbox goes with its task", 60, async || {
        let info = api.cmd("sandbox.info", json!({})).await;
        let gone = info["sandboxes"].as_array().is_none_or(Vec::is_empty);
        let ps = std::fs::read_dir(&engine).unwrap().flatten().any(|e| e.path().join("ps").exists());
        (gone && !ps).then_some(info)
    })
    .await;
    drop(serve);
}
