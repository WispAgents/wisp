//! Sandboxes end to end (ADR-0047), on a local grid (`wisp-grid dev`: each box a wisp process) and this wisp signed
//! in to it: `/sandbox` is refused until Claude is signed in for sandboxes; then the project (its commits and its
//! uncommitted change) goes into a sandbox of its own and the task runs there, reachable through this wisp
//! (`/api/peer/<machine>`); the sandbox is the task's, never a place in Machines; deleting the task on the sandbox
//! takes the sandbox with it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::too_many_lines)]

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use base64::Engine as _;
use common::{Api, start_with, temp};
use serde_json::{Value, json};

fn git(at: &Path, args: &[&str]) {
    let o = Command::new("git").current_dir(at).args(args).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

async fn approve(port: u16, url: &str, handle: &str, code: &str) {
    let b = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve("wisp.localhost", SocketAddr::from(([127, 0, 0, 1], port)))
        .build()
        .unwrap();
    let r = b.get(format!("{url}/auth/dev?handle={handle}")).send().await.unwrap();
    let cookie = r.headers().get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    let page = b.get(format!("{url}/activate?code={code}")).header("cookie", &cookie).send().await.unwrap().text().await.unwrap();
    let csrf = page.split("name=\"csrf\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let r = b
        .post(format!("{url}/activate"))
        .header("cookie", &cookie)
        .json(&json!({ "csrf": csrf, "code": code, "answer": "allow" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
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

/// This wisp (it puts the fake harnesses in dir/bin), then a local grid whose boxes use them too, and this wisp signed
/// in to it. The last item stops the grid (it holds the grid until then).
async fn signed_in(dir: &Path) -> (common::Serve, Api, u16, Box<dyn FnOnce() + Send>) {
    let (serve, port) = start_with(dir, &[("WISP_SANDBOX_TICK_MS", "500")]);
    let api = Api { http: reqwest::Client::new(), port, n: 0.into() };
    let data = dir.join("grid");
    std::fs::create_dir_all(data.join("secrets")).unwrap();
    let key = base64::engine::general_purpose::STANDARD.encode([7u8; 32]);
    std::fs::write(data.join("secrets/master.json"), json!({ "current": "k1", "keys": { "k1": key } }).to_string()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(data.join("secrets/master.json"), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let bin = dir.join("bin");
    let env = vec![
        ("WISP_WEB_DIR".into(), dir.join("no-web").display().to_string()),
        ("WISP_CLAUDE_BIN".into(), bin.join(format!("claude{}", std::env::consts::EXE_SUFFIX)).display().to_string()),
    ];
    let (g, gport, stop) = wisp_grid::edge::dev(&data, 0, PathBuf::from(env!("CARGO_BIN_EXE_wisp")), env, 600_000).await.unwrap();
    let url = format!("http://wisp.localhost:{gport}");
    let f = api.cmd("grid-client.signin", json!({ "grid": url })).await;
    approve(gport, &url, "ada", f["userCode"].as_str().unwrap()).await;
    until("signed in", 30, async || {
        let s = api.cmd("grid-client.signinStatus", json!({ "id": f["id"] })).await;
        (s["state"] != "waiting").then_some(s)
    })
    .await;
    (
        serve,
        api,
        port,
        Box::new(move || {
            stop.cancel();
            drop(g);
        }),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_task_runs_in_a_box_of_its_own_with_the_project_and_goes_with_the_task() {
    let dir = temp("serve-sandbox");
    // the project: a commit on `fix`, and a change not committed
    let proj = dir.join("proj");
    git(&proj, &["init", "-q", "-b", "main"]);
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "first"]);
    git(&proj, &["checkout", "-qb", "fix"]);
    std::fs::write(proj.join("math.js"), "export const add = (a, b) => a + b; // not committed\n").unwrap();
    let (serve, api, port, stop) = signed_in(&dir).await;
    let info = api.cmd("sandbox.info", json!({})).await;
    assert_eq!(info["enabled"], true, "{info}");
    // not signed in to Claude for sandboxes: refused up front, nothing made
    let launch = json!({ "prompt": "fix the add bug", "cwd": proj, "agent": "claude" });
    let no = api.try_cmd("sandbox.launch", launch.clone()).await;
    assert!(no.to_string().contains("Sign in to Claude for sandboxes"), "{no}");
    assert_eq!(api.cmd("grid-client.sandboxes", json!({})).await, json!([]));
    // signed in (the token `claude setup-token` gives, sealed on the grid): it goes
    api.cmd("grid-client.sandboxLogin", json!({ "agent": "claude", "token": "sk-ant-oat01-test-token-for-every-sandbox-000" })).await;
    let made = api.cmd("sandbox.launch", launch).await;
    let (machine, peer, task) = (
        made["machine"].as_str().unwrap().to_owned(),
        made["peer"].as_str().unwrap().to_owned(),
        made["task"].as_str().unwrap().to_owned(),
    );
    // the task there, through this wisp's proxy (as the app reaches it): it ran in ~/code/proj, on `fix`, with the change
    let via = |cmd: &str, args: Value| {
        let (http, port, machine, cmd) = (api.http.clone(), port, machine.clone(), cmd.to_owned());
        async move {
            let r = http
                .post(format!("http://127.0.0.1:{port}/api/peer/{machine}/api/cmd"))
                .header("content-type", "application/json")
                .header("idempotency-key", format!("t-{}", rand_id()))
                .body(json!({ "cmd": cmd, "args": args }).to_string())
                .send()
                .await
                .unwrap();
            serde_json::from_slice::<Value>(&r.bytes().await.unwrap()).unwrap()
        }
    };
    let s = until("the sandbox's task ends", 60, async || {
        let s = via("runtime.get", json!({ "id": task })).await;
        (s["result"]["state"] != "running").then_some(s)
    })
    .await;
    let cwd = s["result"]["cwd"].as_str().unwrap_or_default().to_owned();
    // by its parts: Windows spells it `…\code\proj`
    assert!(Path::new(&cwd).ends_with(Path::new("code").join("proj")), "{s}");
    let patch = via("sandbox.patch", json!({ "cwd": cwd })).await;
    assert_eq!(patch["ok"], true, "the project came in through a seed: {patch}");
    // the sandbox is the task's: listed with its owner, never a machine you pick
    let info = api.cmd("sandbox.info", json!({})).await;
    assert_eq!(info["sandboxes"][0]["owner"], json!({ "task": format!("{peer}:{task}") }), "{info}");
    let machines = api.cmd("machines.list", json!({})).await;
    assert!(machines.as_array().unwrap().iter().any(|m| m["id"] == machine.as_str() && m["sandbox"].is_string()));
    assert_eq!(peer, machine, "the app reaches it by the machine's own id");
    // the task deleted on the sandbox: the sandbox goes with it
    via("runtime.delete", json!({ "id": task })).await;
    until("the sandbox goes with its task", 30, async || {
        let left = api.cmd("grid-client.sandboxes", json!({})).await;
        (left == json!([])).then_some(left)
    })
    .await;
    stop();
    drop(serve);
}

fn rand_id() -> String {
    format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())
}

/// Bytes that don't compress (a bundle of them is as big as they are).
fn noise(n: usize, mut x: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x.to_le_bytes()[0]
        })
        .collect()
}

/// The project used to travel inside one sync message (`machines.route`), whose body the sandbox's wisp caps at 2 MB:
/// a repo whose bundle is over that never reached its sandbox. It goes as raw bytes now (`machines.send`, then
/// `sandbox.seed` names the upload), so a 3 MB history and an uncommitted 1 MB file arrive whole.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_bigger_than_a_sync_message_reaches_its_sandbox() {
    let dir = temp("serve-sandbox-big");
    let proj = dir.join("proj");
    git(&proj, &["init", "-q", "-b", "main"]);
    let big = noise(3 << 20, 0x9e37_79b9_7f4a_7c15);
    std::fs::write(proj.join("assets.bin"), &big).unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "big"]);
    let loose = noise(1 << 20, 0x2545_f491_4f6c_dd1d);
    std::fs::write(proj.join("new.bin"), &loose).unwrap();
    let (serve, api, _port, stop) = signed_in(&dir).await;
    api.cmd("grid-client.sandboxLogin", json!({ "agent": "claude", "token": "sk-ant-oat01-test-token-for-every-sandbox-000" })).await;
    let made = api.try_cmd("sandbox.launch", json!({ "prompt": "look", "cwd": proj, "agent": "claude" })).await;
    assert_eq!(made["ok"], true, "a 3 MB project reaches its sandbox: {made}");
    // the box is a process here: its folder is on this disk
    let found = find(&dir.join("grid"), "assets.bin").unwrap_or_else(|| panic!("the project isn't in the sandbox"));
    assert_eq!(std::fs::read(&found).unwrap(), big, "its history came whole");
    assert_eq!(std::fs::read(found.with_file_name("new.bin")).unwrap(), loose, "and its new file, not committed");
    stop();
    drop(serve);
}

/// The first `<name>` under `root` in a `code/` folder (a sandbox's `~/code/<project>`).
fn find(root: &Path, name: &str) -> Option<PathBuf> {
    let mut todo = vec![root.to_owned()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() && !p.ends_with(".git") {
                todo.push(p);
            } else if p.file_name().is_some_and(|n| n == name) && p.components().any(|c| c.as_os_str() == "code") {
                return Some(p);
            }
        }
    }
    None
}

/// The `sandbox.launch` rows a client watching `plugin:wisp.sandbox:launches` holds, by id, once `done` says so.
async fn launch_rows(port: u16, client: &str, done: impl Fn(&serde_json::Map<String, Value>) -> bool) -> serde_json::Map<String, Value> {
    fn apply(v: &Value, rows: &mut serde_json::Map<String, Value>) {
        match v {
            Value::Object(m) if m.get("e").and_then(Value::as_str) == Some("sandbox.launch") => {
                let id = m.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
                if m.get("op").and_then(Value::as_str) == Some("del") {
                    rows.remove(&id);
                    return;
                }
                let row = rows.entry(id).or_insert_with(|| json!({}));
                if let Some(whole) = m.get("v") {
                    *row = whole.clone();
                }
                for p in m.get("ops").and_then(Value::as_array).into_iter().flatten() {
                    if let (Some(path), Some(val)) = (p["path"].as_str(), p.get("value")) {
                        row[path.trim_start_matches('/')] = val.clone();
                    }
                }
            }
            Value::Object(m) => m.values().for_each(|x| apply(x, rows)),
            Value::Array(a) => a.iter().for_each(|x| apply(x, rows)),
            _ => {}
        }
    }
    let http = reqwest::Client::new();
    let mut r =
        http.get(format!("http://127.0.0.1:{port}/api/events?proto_min=2&proto_max=2&client_id={client}&build=t")).send().await.unwrap();
    let (mut buf, mut rows, at, mut subbed) = (String::new(), serde_json::Map::new(), Instant::now(), false);
    while at.elapsed() < Duration::from_secs(60) {
        let Ok(Ok(Some(c))) = tokio::time::timeout(Duration::from_millis(300), r.chunk()).await else { continue };
        buf.push_str(&String::from_utf8_lossy(&c));
        while let Some(nl) = buf.find('\n') {
            let line: String = buf.drain(..=nl).collect();
            if let Ok(v) = serde_json::from_str::<Value>(line.trim_start_matches("data:").trim()) {
                apply(&v, &mut rows);
            }
            if !subbed && line.contains("welcome") {
                let ok = http
                    .post(format!("http://127.0.0.1:{port}/api/events"))
                    .header("content-type", "application/json")
                    .header("x-wisp-client", client)
                    .body(json!({ "t": "sub", "topic": "plugin:wisp.sandbox:launches" }).to_string())
                    .send()
                    .await
                    .unwrap();
                assert_eq!(ok.status(), 200);
                subbed = true;
            }
        }
        if subbed && done(&rows) {
            return rows;
        }
    }
    panic!("the launch rows never got there: {rows:?}");
}

/// The owner's report (2026-11-25): Claude Code signed in, yet `/sandbox` said "Sign in to Claude for sandboxes first"
/// on a page of its own. `claude setup-token` finishes in the browser (its localhost callback), so no code is pasted
/// and the token it then printed never reached the grid. Now a launch is a row from the first frame (`sandbox.start`
/// answers at once), it waits for the sign-in instead of failing, the token is caught as Claude prints it, and the
/// launch goes on by itself to its task.
#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_launch_shows_at_once_waits_for_claudes_sign_in_and_goes_on_by_itself() {
    let dir = temp("serve-sandbox-start");
    let proj = dir.join("proj");
    git(&proj, &["init", "-q", "-b", "main"]);
    std::fs::write(proj.join("math.js"), "export const add = (a, b) => a - b;\n").unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "first"]);
    let (serve, api, port, stop) = signed_in(&dir).await;
    let started =
        api.try_cmd("sandbox.start", json!({ "id": "l1", "prompt": "fix the add bug\nmore", "cwd": proj, "agent": "claude" })).await;
    assert_eq!(started["ok"], true, "{started}");
    let rows = launch_rows(port, "c-signin", |r| r.get("l1").is_some_and(|l| l["state"] == "signin")).await;
    assert_eq!(rows["l1"]["title"], "fix the add bug", "{rows:?}");
    assert!(rows["l1"]["error"].as_str().unwrap_or_default().contains("Sign in to Claude"), "{rows:?}");
    assert_eq!(api.cmd("grid-client.sandboxes", json!({})).await, json!([]), "nothing made before the sign-in");
    // Sign in: the browser finishes it, nothing is pasted
    api.cmd("sandbox.claude.begin", json!({})).await;
    until("signed in for sandboxes", 30, async || {
        let s = api.cmd("sandbox.claude.state", json!({})).await;
        (s["state"] == "done").then_some(s)
    })
    .await;
    let info = api.cmd("sandbox.info", json!({})).await;
    assert_eq!(info["logins"], json!(["claude"]), "the token reached the grid: {info}");
    // the launch that waited goes on by itself, to its task in the sandbox
    let rows = launch_rows(port, "c-started", |r| r.get("l1").is_some_and(|l| l["state"] == "started" || l["state"] == "failed")).await;
    let l1 = &rows["l1"];
    assert_eq!(l1["state"], "started", "{l1}");
    assert!(l1["peer"].as_str().is_some_and(|p| !p.is_empty()) && l1["task"].as_str().is_some_and(|t| !t.is_empty()), "{l1}");
    // the same id again (a retried request) starts nothing new
    api.cmd("sandbox.start", json!({ "id": "l1", "prompt": "fix the add bug", "cwd": proj, "agent": "claude" })).await;
    assert_eq!(api.cmd("grid-client.sandboxes", json!({})).await.as_array().map(Vec::len), Some(1));
    stop();
    drop(serve);
}

/// A project with a reachable origin goes thin (ADR-0197): the sandbox clones the origin (a partial clone) and takes
/// only what the origin lacks, here one local commit and a file not committed. Before, every ref went as one bundle:
/// 258 MB and 51 s of packing for wisp's own repo, over the 256 MB cap, so it never reached its sandbox at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_with_an_origin_goes_thin_and_lands_whole() {
    let dir = temp("serve-sandbox-thin");
    let (origin, proj) = (dir.join("origin.git"), dir.join("proj"));
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    // a partial clone over file:// needs the serving side to allow filters (GitHub does)
    git(&origin, &["config", "uploadpack.allowFilter", "true"]);
    git(&proj, &["init", "-q", "-b", "main"]);
    let big = noise(3 << 20, 0x9e37_79b9_7f4a_7c15);
    std::fs::write(proj.join("assets.bin"), &big).unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "on the origin"]);
    let url = format!("file://{}", origin.display());
    git(&proj, &["remote", "add", "origin", &url]);
    git(&proj, &["push", "-q", "origin", "main"]);
    git(&proj, &["fetch", "-q", "origin"]);
    git(&proj, &["checkout", "-q", "-b", "fix"]);
    std::fs::write(proj.join("local.txt"), "only here\n").unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "not pushed"]);
    std::fs::write(proj.join("loose.txt"), "not committed\n").unwrap();
    let (serve, api, _port, stop) = signed_in(&dir).await;
    api.cmd("grid-client.sandboxLogin", json!({ "agent": "claude", "token": "sk-ant-oat01-test-token-for-every-sandbox-000" })).await;
    let made = api.try_cmd("sandbox.launch", json!({ "prompt": "look", "cwd": proj, "agent": "claude" })).await;
    assert_eq!(made["ok"], true, "{made}");
    let found = find(&dir.join("grid"), "local.txt").unwrap_or_else(|| panic!("the project isn't in the sandbox"));
    let there = found.parent().unwrap().to_owned();
    assert_eq!(std::fs::read(there.join("assets.bin")).unwrap(), big, "what the origin had");
    assert_eq!(std::fs::read_to_string(there.join("loose.txt")).unwrap(), "not committed\n", "and what isn't committed");
    let out = |args: &[&str]| {
        String::from_utf8(std::process::Command::new("git").arg("-C").arg(&there).args(args).output().unwrap().stdout).unwrap()
    };
    assert_eq!(out(&["config", "remote.origin.partialclonefilter"]).trim(), "blob:none", "cloned from the origin: thin");
    assert_eq!(out(&["rev-parse", "--abbrev-ref", "HEAD"]).trim(), "fix", "on its branch");
    assert_eq!(out(&["log", "-1", "--format=%s"]).trim(), "not pushed", "with the commit the origin lacks");
    assert_eq!(out(&["remote", "get-url", "origin"]).trim(), url, "its origin as it was");
    stop();
    drop(serve);
}

/// An origin the sandbox can't reach (a private repo, a host it can't see): the thin seed fails there and the project
/// goes whole instead, so the launch still lands, with its history.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_whose_origin_the_sandbox_cant_reach_goes_whole() {
    let dir = temp("serve-sandbox-thin-fallback");
    let proj = dir.join("proj");
    git(&proj, &["init", "-q", "-b", "main"]);
    std::fs::write(proj.join("a.txt"), "first\n").unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "first"]);
    git(&proj, &["remote", "add", "origin", "file:///nowhere/this-origin-is-gone.git"]);
    let (serve, api, _port, stop) = signed_in(&dir).await;
    api.cmd("grid-client.sandboxLogin", json!({ "agent": "claude", "token": "sk-ant-oat01-test-token-for-every-sandbox-000" })).await;
    let made = api.try_cmd("sandbox.launch", json!({ "prompt": "look", "cwd": proj, "agent": "claude" })).await;
    assert_eq!(made["ok"], true, "{made}");
    let found = find(&dir.join("grid"), "a.txt").unwrap_or_else(|| panic!("the project isn't in the sandbox"));
    assert_eq!(std::fs::read_to_string(&found).unwrap(), "first\n");
    stop();
    drop(serve);
}

/// ADR-0202: with `sandbox.makeAhead` on, typing a task with Sandbox picked (`sandbox.warm`) makes one sandbox, woken
/// and seeded with the project ahead. The launch takes that one (no second box), names it after its task, and only
/// brings its folder to what Send carries: a commit made since and a changed file arrive, a file left there by the
/// seed ahead goes, and the folder is the one seeded ahead (not cloned again). With the switch off, nothing is made.
#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_warmed_while_typing_is_taken_by_the_launch_and_refreshed_in_place() {
    let dir = temp("serve-sandbox-warm");
    let (origin, proj) = (dir.join("origin.git"), dir.join("proj"));
    git(&dir, &["init", "-q", "--bare", "-b", "main", origin.to_str().unwrap()]);
    git(&origin, &["config", "uploadpack.allowFilter", "true"]);
    git(&proj, &["init", "-q", "-b", "main"]);
    std::fs::write(proj.join("a.txt"), "first\n").unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "on the origin"]);
    let url = format!("file://{}", origin.display());
    git(&proj, &["remote", "add", "origin", &url]);
    git(&proj, &["push", "-q", "origin", "main"]);
    git(&proj, &["fetch", "-q", "origin"]);
    let (serve, api, _port, stop) = signed_in(&dir).await;
    api.cmd("grid-client.sandboxLogin", json!({ "agent": "claude", "token": "sk-ant-oat01-test-token-for-every-sandbox-000" })).await;

    // off (the default): typing makes nothing
    api.cmd("sandbox.warm", json!({ "cwd": proj })).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(api.cmd("grid-client.sandboxes", json!({})).await, json!([]), "off: no sandbox made ahead");

    api.cmd("settings.set", json!({ "key": "sandbox.makeAhead", "value": true })).await;
    api.cmd("sandbox.warm", json!({ "cwd": proj })).await;
    // asked again while it's coming (each key): still one
    api.cmd("sandbox.warm", json!({ "cwd": proj })).await;
    let seeded =
        until("the warm sandbox is seeded with the project", 120, async || find(&dir.join("grid"), "a.txt").map(|p| json!(p))).await;
    let there = PathBuf::from(seeded.as_str().unwrap()).parent().unwrap().to_owned();
    let boxes = api.cmd("grid-client.sandboxes", json!({})).await;
    assert_eq!(boxes.as_array().unwrap().len(), 1, "one sandbox made ahead: {boxes}");
    // what the seed ahead left that Send doesn't carry, and a mark that the folder isn't cloned again
    std::fs::write(there.join("stale.txt"), "left by the seed ahead\n").unwrap();
    std::fs::write(there.join(".git").join("warm-mark"), "").unwrap();

    // typed on: a commit made and a file changed since
    std::fs::write(proj.join("b.txt"), "committed since\n").unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "since"]);
    std::fs::write(proj.join("a.txt"), "changed, not committed\n").unwrap();

    let made = api.try_cmd("sandbox.launch", json!({ "prompt": "look at it", "cwd": proj, "agent": "claude" })).await;
    assert_eq!(made["ok"], true, "{made}");
    let boxes = api.cmd("grid-client.sandboxes", json!({})).await;
    assert_eq!(boxes.as_array().unwrap().len(), 1, "the launch took the warm one, no second box: {boxes}");
    assert!(there.join(".git").join("warm-mark").exists(), "refreshed in place, not cloned again");
    assert!(!there.join("stale.txt").exists(), "what Send doesn't carry is gone");
    assert_eq!(std::fs::read_to_string(there.join("b.txt")).unwrap(), "committed since\n", "the commit made since");
    assert_eq!(std::fs::read_to_string(there.join("a.txt")).unwrap(), "changed, not committed\n", "and what isn't committed");
    let machine = made["result"]["machine"].as_str().unwrap().to_owned();
    let m = api.cmd("machines.get", json!({ "id": machine })).await;
    assert_eq!(m["name"], "Sandbox look at it", "named after its task: {m}");
    let info = api.cmd("sandbox.info", json!({})).await;
    let owner = &info["sandboxes"][0]["owner"];
    assert!(owner["task"].as_str().is_some_and(|t| t.ends_with(made["result"]["task"].as_str().unwrap())), "the task's now: {info}");

    // taken once: the next launch makes its own
    let next = api.try_cmd("sandbox.launch", json!({ "prompt": "again", "cwd": proj, "agent": "claude" })).await;
    assert_eq!(next["ok"], true, "{next}");
    assert_ne!(next["result"]["machine"], made["result"]["machine"], "a sandbox of its own");
    stop();
    drop(serve);
}
