//! Two wisps and a local grid (`wisp-grid dev`, in this process), end to end (ADR-0010, 0038, 0041): sign
//! in through the device flow, share a setup to wisp Cloud, import it on the other wisp, update it (update
//! available), its page without wisp, a grid:// module source, revoke; then a computer's tunnel reached
//! with `--on`, previews behind their setting, a box's credential refused, and a cloud box asleep, left
//! asleep by a passive request and woken by a command.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::too_many_lines, clippy::many_single_char_names)]

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{Api, ended, start_with, temp};
use serde_json::{Value, json};

struct Grid {
    port: u16,
    url: String,
    _stop: tokio_util_stop::Stop,
    /// the grid itself, for what only it knows (its accounts' computers)
    edge: std::sync::Arc<wisp_grid::edge::Grid>,
}

mod tokio_util_stop {
    /// Stops the grid when the test ends.
    pub struct Stop(pub Box<dyn FnOnce() + Send>);
    impl Drop for Stop {
        fn drop(&mut self) {
            let f = std::mem::replace(&mut self.0, Box::new(|| {}));
            f();
        }
    }
}

async fn grid(dir: &Path) -> Grid {
    let data = dir.join("grid");
    std::fs::create_dir_all(&data).unwrap();
    let (g, port, stop) = wisp_grid::edge::dev(
        &data,
        0,
        PathBuf::from(env!("CARGO_BIN_EXE_wisp")),
        vec![("WISP_WEB_DIR".into(), dir.join("no-web").display().to_string())],
        600_000,
    )
    .await
    .unwrap();
    Grid { port, url: format!("http://wisp.localhost:{port}"), _stop: tokio_util_stop::Stop(Box::new(move || stop.cancel())), edge: g }
}

/// What each box's wisp wrote as it started (`grid/users/<id>/wisp.log`), so a box that stops as it starts says why.
fn box_logs(root: &Path) -> String {
    let users = root.join("grid").join("users");
    std::fs::read_dir(&users)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| format!("{}:\n{}", e.path().display(), std::fs::read_to_string(e.path().join("wisp.log")).unwrap_or_default()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A client that finds every `*.wisp.localhost` on the grid's port, as a browser would.
fn browser(port: u16, names: &[&str]) -> reqwest::Client {
    let mut b = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy();
    for n in names {
        b = b.resolve(n, SocketAddr::from(([127, 0, 0, 1], port)));
    }
    b.build().unwrap()
}

/// A person signed in to the grid in their browser approves `code`.
async fn approve(g: &Grid, handle: &str, code: &str, allow: bool) {
    let b = browser(g.port, &["wisp.localhost"]);
    let r = b.get(format!("{}/auth/dev?handle={handle}", g.url)).send().await.unwrap();
    let cookie = r.headers().get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    let page = b.get(format!("{}/activate?code={code}", g.url)).header("cookie", &cookie).send().await.unwrap().text().await.unwrap();
    let csrf = page.split("name=\"csrf\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let r = b
        .post(format!("{}/activate", g.url))
        .header("cookie", &cookie)
        .json(&json!({ "csrf": csrf, "code": code, "answer": if allow { "allow" } else { "deny" } }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
}

/// `wisp` signs in to the grid as `handle`.
async fn sign_in(api: &Api, g: &Grid, handle: &str) -> Value {
    let f = api.cmd("grid-client.signin", json!({ "grid": g.url })).await;
    assert_eq!(f["state"], "waiting", "{f}");
    approve(g, handle, f["userCode"].as_str().unwrap(), true).await;
    let at = Instant::now();
    loop {
        let s = api.cmd("grid-client.signinStatus", json!({ "id": f["id"] })).await;
        if s["state"] != "waiting" {
            assert_eq!(s["state"], "done", "{s}");
            return s;
        }
        assert!(at.elapsed() < Duration::from_secs(30), "{s}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The test's own device token for `handle` (as another wisp of theirs would hold).
async fn device_token(g: &Grid, handle: &str) -> String {
    let b = browser(g.port, &["wisp.localhost"]);
    let c: Value =
        b.post(format!("{}/api/device/code", g.url)).json(&json!({ "name": "test" })).send().await.unwrap().json().await.unwrap();
    approve(g, handle, c["user_code"].as_str().unwrap(), true).await;
    tokio::time::sleep(Duration::from_millis(5_100)).await;
    let t: Value = b
        .post(format!("{}/api/device/token", g.url))
        .json(&json!({ "device_code": c["device_code"] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    t["token"].as_str().unwrap_or_else(|| panic!("{t}")).to_owned()
}

fn wisp(dir: &Path, cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_wisp"))
        .args(args)
        .env("WISP_HOME", dir.join("home"))
        .env("NO_COLOR", "1")
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

fn api(port: u16) -> Api {
    Api { http: reqwest::Client::new(), port, n: 0.into() }
}

async fn agent_model(api: &Api, name: &str) -> Option<String> {
    let all = api.cmd("resources.export", json!({ "kinds": ["agent"] })).await;
    all.as_array().into_iter().flatten().find(|r| r["name"] == name).and_then(|r| r["spec"]["model"].as_str().map(str::to_owned))
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_share_import_and_update_through_wisp_cloud() {
    let root = temp("serve-grid-share");
    let g = grid(&root).await;
    let (da, db) = (root.join("a"), root.join("b"));
    for d in [&da, &db] {
        std::fs::create_dir_all(d.join("proj")).unwrap();
    }
    let (sa, pa) = start_with(&da, &[]);
    let (sb, pb) = start_with(&db, &[]);
    let (a, b) = (api(pa), api(pb));

    // not_signed_in_offers_sign_in_or_a_file: nothing goes, and it says how
    let (code, _, err) = wisp(&db, &db.join("proj"), &["share", "agent.reviewer", "--to", "cloud", "--yes"]);
    assert_eq!(code, 1);
    assert!(err.contains("wisp cloud signin") && err.contains("--to file"), "{err}");

    // device_sign_in (the client's side): code, browser approval, token, the cloud box as a machine
    let s = sign_in(&a, &g, "ada").await;
    assert_eq!(s["handle"], "ada");
    let st = a.cmd("grid-client.status", json!({})).await;
    assert_eq!((st["signedIn"].clone(), st["grid"].clone()), (json!(true), json!(g.url)));
    let m = a.cmd("machines.get", json!({ "id": st["machine"] })).await;
    assert_eq!((m["transport"].clone(), m["name"].clone()), (json!("grid"), json!("Cloud")));
    assert!(!std::fs::read_to_string(da.join("home/wisp.db")).unwrap_or_default().contains("wgd_"), "the token isn't in the store");
    // a_denied_sign_in_stops
    let f = b.cmd("grid-client.signin", json!({ "grid": g.url })).await;
    approve(&g, "bo", f["userCode"].as_str().unwrap(), false).await;
    let at = Instant::now();
    loop {
        let s = b.cmd("grid-client.signinStatus", json!({ "id": f["id"] })).await;
        if s["state"] != "waiting" {
            assert_eq!(s["state"], "denied", "{s}");
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(30));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    sign_in(&b, &g, "bo").await;

    // share a setup (a_share_goes_only_after_the_scrub: what goes is the export, secrets as references)
    let r = a
        .try_cmd(
            "resources.apply",
            json!({ "resources": [{ "kind": "agent", "name": "reviewer", "spec": { "harness": "claude", "model": "opus" } }] }),
        )
        .await;
    assert_eq!(r["ok"], true, "{r}");
    let (code, out, err) = wisp(&da, &da.join("proj"), &["share", "agent.reviewer", "--to", "cloud", "--yes", "--publish"]);
    assert_eq!(code, 0, "{out}{err}");
    let link = out.split_whitespace().find(|w| w.contains("/s/")).unwrap_or_else(|| panic!("{out}")).to_owned();
    assert!(out.contains("v1") && out.contains("grid://ada/reviewer"), "{out}");

    // a_share_page_works_without_wisp
    let web = browser(g.port, &["wisp.localhost"]);
    let page = web.get(&link).send().await.unwrap();
    assert_eq!(page.status(), 200);
    let html = page.text().await.unwrap();
    assert!(html.contains("reviewer") && html.contains("wisp open") && html.contains("opus"), "{html}");
    // the_gallery_lists_only_what_was_published
    let gal: Value = web.get(format!("{}/api/gallery?q=reviewer", g.url)).send().await.unwrap().json().await.unwrap();
    assert_eq!(gal.as_array().unwrap().len(), 1, "{gal}");

    // import it on the other wisp: the plan, then applied
    let (code, out, err) = wisp(&db, &db.join("proj"), &["open", &link, "--yes"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("✓ signed") && out.contains("agent/reviewer") || out.contains("reviewer"), "{out}");
    assert_eq!(agent_model(&b, "reviewer").await.as_deref(), Some("opus"));

    // sharing_again_is_a_new_version + an_import_sees_update_available
    let (code, out, _) = wisp(&da, &da.join("proj"), &["share", "agent.reviewer", "--to", "cloud", "--yes"]);
    assert!(code == 0 && out.contains("v1"), "the same content is the same version: {out}");
    a.cmd(
        "resources.apply",
        json!({ "resources": [{ "kind": "agent", "name": "reviewer", "spec": { "harness": "claude", "model": "sonnet" } }] }),
    )
    .await;
    let (code, out, err) = wisp(&da, &da.join("proj"), &["share", "agent.reviewer", "--to", "cloud", "--yes"]);
    assert!(code == 0 && out.contains("v2"), "{out}{err}");
    let (_, out, _) = wisp(&db, &db.join("proj"), &["shares", "--updates"]);
    assert!(out.contains("v1 → v2"), "{out}");
    // ref_pins_a_version
    let f = b.cmd("grid-client.fetch", json!({ "link": format!("{link}?ref=v1") })).await;
    assert_eq!((f["version"].clone(), f["latest"].clone(), f["verified"].clone()), (json!(1), json!(2), json!(true)));
    let (code, out, err) = wisp(&db, &db.join("proj"), &["open", &link, "--yes"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(agent_model(&b, "reviewer").await.as_deref(), Some("sonnet"));
    let (_, out, _) = wisp(&db, &db.join("proj"), &["shares", "--updates"]);
    assert!(out.contains("up to date"), "{out}");

    // a_grid_source_is_pinned_in_the_lock
    let w = db.join("proj/.wisp");
    std::fs::create_dir_all(&w).unwrap();
    std::fs::write(w.join("wisp.yml"), "modules:\n  review:\n    source: grid://ada/reviewer?ref=v1\n").unwrap();
    let (code, out, err) = wisp(&db, &db.join("proj"), &["init"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock = std::fs::read_to_string(w.join("lock.yml")).unwrap();
    assert!(lock.contains("grid://ada/reviewer") && lock.contains("version: 1"), "{lock}");
    assert!(std::fs::read_to_string(w.join("modules/review/wisp.yml")).unwrap().contains("opus"));

    // wisp_shares_lists_mine + views_and_imports_are_counted (bo's, not ada's own)
    let (_, out, _) = wisp(&da, &da.join("proj"), &["shares", "--json"]);
    let mine: Value = serde_json::from_str(out.trim()).unwrap();
    let s0 = &mine[0];
    assert_eq!((s0["kind"].clone(), s0["version"].clone(), s0["access"]["kind"].clone()), (json!("setup"), json!(2), json!("anyone")));
    assert!(s0["imports"].as_i64().unwrap() >= 2 && s0["views"].as_i64().unwrap() >= 1, "{s0}");

    // a_share_goes_only_after_the_scrub: a task's link carries the preview's scrubbed, signed bundle
    let secret = "sk-ant-abcdefghijklmnopqrstuvwx0123";
    let made = a.cmd("runtime.create", json!({ "prompt": format!("fix the add bug, the key is {secret}"), "cwd": da.join("proj"), "agent": "claude", "worktree": false })).await;
    let tid = made["id"].as_str().unwrap().to_owned();
    a.until(&tid, "the turn ends", |t| t.last().is_some_and(ended)).await;
    let (code, out, err) = wisp(&da, &da.join("proj"), &["share", &tid, "--to", "cloud", "--level", "report", "--yes"]);
    assert_eq!(code, 0, "{out}{err}");
    let tlink = out.split_whitespace().find(|w| w.contains("/s/")).unwrap_or_else(|| panic!("{out}")).to_owned();
    let got = b.cmd("grid-client.fetch", json!({ "link": tlink })).await;
    assert_eq!((got["card"]["kind"].clone(), got["verified"].clone()), (json!("task"), json!(true)));
    let text = got["content"].to_string();
    assert!(!text.contains(secret) && text.contains("fix the add bug"), "{text}");
    // bo takes it in as a task of their own, answers and all, in their folder
    let here = db.join("proj").display().to_string();
    let made = b.cmd("share.import", json!({ "bundle": got["content"], "cwd": here })).await;
    let mine = b.cmd("runtime.get", json!({ "id": made["id"] })).await;
    assert_eq!(mine["cwd"].as_str(), Some(here.as_str()));
    let theirs = b.turns(made["id"].as_str().unwrap()).await;
    assert!(theirs.len() == 1 && theirs[0]["prompt"].as_str().unwrap().contains("fix the add bug"), "{theirs:?}");
    assert!(theirs[0]["presentation"]["blocks"].as_array().is_some_and(|x| !x.is_empty()), "{theirs:?}");
    // its agent never saw that turn: the next one is told it
    let told = b.cmd("runtime.handoffPreview", json!({ "id": made["id"], "agent": "claude" })).await;
    assert_eq!(told["missed"], 1, "{told}");
    let tpage = web.get(&tlink).send().await.unwrap().text().await.unwrap();
    assert!(!tpage.contains(secret) && tpage.contains("fix the add bug"), "the page shows the scrubbed ask");

    // share_access (people): bo may, someone not signed in may not
    a.cmd("grid-client.access", json!({ "id": s0["id"], "access": { "kind": "people", "people": ["bo"] } })).await;
    assert_eq!(b.cmd("grid-client.fetch", json!({ "link": link })).await["version"], 2);
    assert_eq!(web.get(format!("{}/api/shares/{}", g.url, s0["id"].as_str().unwrap())).send().await.unwrap().status(), 403);
    // an_expired_or_revoked_link_is_gone
    let (code, _, _) = wisp(&da, &da.join("proj"), &["shares", "--revoke", s0["id"].as_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(web.get(&link).send().await.unwrap().status(), 410);
    let gone = b.try_cmd("grid-client.fetch", json!({ "link": link })).await;
    assert!(gone.to_string().contains("revoked"), "{gone}");
    drop((sa, sb, g));
}

/// F-share-3 (ADR-0038): a task shared from its Share… dialog (`share.create`), shared again, then Stop sharing
/// (`share.stop`): sharing again keeps the one link live (the grid answers the same link, a new version, and it isn't
/// taken back), and after Stop sharing the link answers 410 on its page and to a fetch, and the task no longer lists it.
#[tokio::test(flavor = "multi_thread")]
async fn stop_sharing_a_task_stops_its_link() {
    let root = temp("serve-grid-stop");
    let g = grid(&root).await;
    let da = root.join("a");
    std::fs::create_dir_all(da.join("proj")).unwrap();
    let (sa, pa) = start_with(&da, &[]);
    let a = api(pa);
    sign_in(&a, &g, "ada").await;
    let made =
        a.cmd("runtime.create", json!({ "prompt": "fix the add bug", "cwd": da.join("proj"), "agent": "claude", "worktree": false })).await;
    let tid = made["id"].as_str().unwrap().to_owned();
    a.until(&tid, "the turn ends", |t| t.last().is_some_and(ended)).await;
    let web = browser(g.port, &["wisp.localhost"]);

    let first = a.cmd("share.create", json!({ "session": tid })).await;
    let url = first["url"].as_str().unwrap_or_else(|| panic!("{first}")).to_owned();
    assert_eq!(web.get(&url).send().await.unwrap().status(), 200, "{url}");
    let kept = a.cmd("runtime.get", json!({ "id": tid })).await["ext"]["wisp.share"].clone();
    assert_eq!(kept["url"], json!(url), "{kept}");

    // Share again: the same link, still live (taking the replaced link back never takes back the one just made)
    let again = a.cmd("share.create", json!({ "session": tid, "work": true })).await;
    assert_eq!(again["url"], json!(url), "{again}");
    assert_eq!(web.get(&url).send().await.unwrap().status(), 200, "sharing again keeps the link working");

    // Stop sharing: the link stops working, and the task forgets it
    let stopped = a.cmd("share.stop", json!({ "session": tid })).await;
    assert_eq!(stopped["ok"], true, "{stopped}");
    assert_eq!(web.get(&url).send().await.unwrap().status(), 410, "the page of a stopped share is gone");
    let id = kept["id"].as_str().unwrap();
    assert_eq!(web.get(format!("{}/api/shares/{id}", g.url)).send().await.unwrap().status(), 410, "and its api");
    // (the sharer's own signed-in fetch still reads it: the grid's owner check comes first, as My shares needs)
    let t = a.cmd("runtime.get", json!({ "id": tid })).await;
    assert!(t["ext"].get("wisp.share").is_none_or(Value::is_null), "the task no longer lists the link: {t}");
    let twice = a.try_cmd("share.stop", json!({ "session": tid })).await;
    assert!(twice.to_string().contains("isn't shared"), "{twice}");
    drop((sa, g));
}

/// A tiny page on `port`, answering "hello".
async fn page_on() -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else { return };
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let asked = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                // its live reload: takes a websocket from its own address only, then says back what it hears, louder
                if asked.contains("upgrade: websocket") {
                    let own = asked.contains(&format!("origin: http://localhost:{port}\r\n"));
                    let says = if own { "101 Switching Protocols" } else { "403 Forbidden" };
                    let head = format!("HTTP/1.1 {says}\r\nconnection: upgrade\r\nupgrade: websocket\r\nsec-websocket-accept: yes\r\n\r\n");
                    let _ = s.write_all(head.as_bytes()).await;
                    while let Ok(n @ 1..) = s.read(&mut buf).await {
                        let _ = s.write_all(buf[..n].to_ascii_uppercase().as_slice()).await;
                    }
                    return;
                }
                let _ = s
                    .write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello")
                    .await;
            });
        }
    });
    port
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_and_a_box_through_the_grid() {
    let root = temp("serve-grid-reach");
    let g = grid(&root).await;
    let (da, db) = (root.join("a"), root.join("b"));
    for d in [&da, &db] {
        std::fs::create_dir_all(d.join("proj")).unwrap();
        std::fs::write(d.join("proj/math.js"), "export const add = (a, b) => a - b;\n").unwrap();
    }
    let (sa, pa) = start_with(&da, &[]);
    let (sb, pb) = start_with(&db, &[]);
    let (a, b) = (api(pa), api(pb));
    sign_in(&a, &g, "ada").await;
    // this computer on the grid, its tunnel up
    let c = a.cmd("grid-client.computer", json!({ "on": true, "name": "studio" })).await;
    assert_eq!(c["label"], "studio--ada", "{c}");
    let at = Instant::now();
    while a.cmd("grid-client.status", json!({})).await["computer"]["state"] != "online" {
        assert!(at.elapsed() < Duration::from_secs(20), "the tunnel never came up");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let made =
        a.cmd("runtime.create", json!({ "prompt": "fix the add bug", "cwd": da.join("proj"), "agent": "claude", "worktree": false })).await;
    let id = made["id"].as_str().unwrap().to_owned();
    a.until(&id, "the turn ends", |t| t.last().is_some_and(ended)).await;

    // the other wisp, the same person: the computer shows up as a grid-tunnel machine and connects
    sign_in(&b, &g, "ada").await;
    let at = Instant::now();
    loop {
        let list = b.cmd("machines.list", json!({})).await;
        let studio = list.as_array().unwrap().iter().find(|p| p["name"] == "studio").cloned();
        if studio.as_ref().is_some_and(|p| p["state"] == "online") {
            assert_eq!(studio.unwrap()["transport"], "grid-tunnel");
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(30), "{list}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    // on_runs_a_command_on_that_peer: the task is studio's, through the tunnel
    let (code, out, err) = wisp(&db, &db.join("proj"), &["--on", "studio", "runtime", "get", "--id", &id, "--json"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("fix the add bug") && err.contains("on studio"), "{out}{err}");
    let (code, _, err) = wisp(&db, &db.join("proj"), &["--on", "nowhere", "runtime", "get", "--id", &id]);
    assert!(code != 0 && err.contains("no machine nowhere") && err.contains("studio"), "{err}");
    // wait_on_a_peer_follows_its_task (#1051): the stream opened on this wisp, which hasn't the task, so it timed out
    // (124) on one that had long ended; now it follows the peer's topic through the link and says so at once
    let at = Instant::now();
    let (code, out, err) = wisp(&db, &db.join("proj"), &["--on", "studio", "wait", &id, "--timeout", "20s"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(at.elapsed() < Duration::from_secs(10), "{:?}", at.elapsed());

    // a_page_passes_unless_local_pages_were_turned_off (on by default, ADR-0244)
    let token = device_token(&g, "ada").await;
    let p = page_on().await;
    let host = format!("p{p}--studio--ada.wisp.localhost");
    let web = browser(g.port, &[host.as_str(), "studio--ada.wisp.localhost", "ada.wisp.localhost"]);
    let url = format!("http://{host}:{}/", g.port);
    let r = web.get(&url).bearer_auth(&token).send().await.unwrap();
    assert_eq!((r.status().as_u16(), r.text().await.unwrap()), (200, "hello".to_owned()));
    // its websocket too, both ways, as from this computer
    let link = format!("http://studio--ada.wisp.localhost:{}/_grid/preview?port={p}&path=%2F", g.port);
    let link: Value = web.get(&link).bearer_auth(&token).header("accept", "application/json").send().await.unwrap().json().await.unwrap();
    let r = web.get(link["url"].as_str().unwrap()).send().await.unwrap();
    let cookie = r.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_owned();
    let ws = |origin: String| {
        let w =
            web.get(&url).header("cookie", &cookie).header("connection", "Upgrade").header("upgrade", "websocket").header("origin", origin);
        async move { w.send().await.unwrap() }
    };
    let r = ws(format!("http://{host}:{}", g.port)).await;
    assert_eq!((r.status().as_u16(), r.headers()["sec-websocket-accept"].to_str().unwrap()), (101, "yes"));
    {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut up = r.upgrade().await.unwrap();
        for said in ["hot", "reload"] {
            up.write_all(said.as_bytes()).await.unwrap();
            let mut got = vec![0u8; said.len()];
            tokio::time::timeout(Duration::from_secs(10), up.read_exact(&mut got)).await.unwrap().unwrap();
            assert_eq!(got, said.to_ascii_uppercase().as_bytes());
        }
    }
    assert_eq!(ws("http://evil.example".to_owned()).await.status(), 403, "another site's page can't open it");
    // never this wisp's own port
    let own = format!("p{pa}--studio--ada.wisp.localhost");
    let r = browser(g.port, &[own.as_str()]).get(format!("http://{own}:{}/api/health", g.port)).bearer_auth(&token).send().await.unwrap();
    assert_eq!(r.status(), 404);
    // turned off: said in the page's place
    a.cmd("settings.set", json!({ "key": "grid-client.previews", "value": false })).await;
    let r = web.get(&url).bearer_auth(&token).header("accept", "text/html").send().await.unwrap();
    assert_eq!((r.status().as_u16(), r.headers()["content-type"].to_str().unwrap()), (403, "text/html; charset=utf-8"));
    assert!(r.text().await.unwrap().contains("Show local pages from your other devices"));
    // a_box_never_gets_a_laptop_token (the grid's side): a Box credential whose secret isn't the running box's proves
    // nobody, so it gets no further than v1's "Sign in again." (401; a browser would be sent to /go for a ticket,
    // ADR-0098); a verified box is refused by the trust table (403: apps/grid/tests/box_reach.rs). Either way it
    // reaches no computer.
    let r = web
        .get(format!("http://studio--ada.wisp.localhost:{}/api/health", g.port))
        .header("authorization", "Box ada x")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    assert!(r.text().await.unwrap().contains("Sign in again."));
    let r = web.get(format!("http://studio--ada.wisp.localhost:{}/api/health", g.port)).bearer_auth(&token).send().await.unwrap();
    assert_eq!(r.status(), 200);

    // the cloud box: asleep, and a passive request leaves it so
    let boxu = format!("http://ada.wisp.localhost:{}", g.port);
    let state = |w: reqwest::Client, t: String, u: String| async move {
        w.get(format!("{u}/_grid/state")).bearer_auth(t).send().await.unwrap().json::<Value>().await.unwrap()["state"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(state(web.clone(), token.clone(), boxu.clone()).await, "stopped");
    let r = web.get(format!("{boxu}/api/health")).bearer_auth(&token).header("x-wisp-passive", "1").send().await.unwrap();
    assert_eq!(r.status(), 503);
    assert_eq!(state(web.clone(), token.clone(), boxu.clone()).await, "stopped", "a_passive_request_never_wakes_a_box");
    // a_real_request_wakes_a_sleeping_box: a command, from the other wisp, --on the cloud box
    let (code, out, err) = wisp(&db, &db.join("proj"), &["--on", "Cloud", "runtime", "list", "--json"]);
    assert_eq!(code, 0, "{out}{err}\nthe box's log: {}", box_logs(&root));
    assert_eq!(state(web.clone(), token.clone(), boxu.clone()).await, "running");
    // a_box_never_gets_a_laptop_token (the wisp's side): the box refuses to be a computer
    let r: Value = web
        .post(format!("{boxu}/api/cmd"))
        .bearer_auth(&token)
        .header("idempotency-key", "k1")
        .json(&json!({ "cmd": "grid-client.computer", "args": { "on": true } }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(r["ok"], true, "{r}");
    assert!(r.to_string().contains("laptop token") || r.to_string().contains("grid box"), "{r}");
    // grid_deploy_applies_a_formula_to_a_box: the cloud box by default
    std::fs::write(db.join("proj/box.wisp.yml"), "wisp: 1\nagents:\n  - name: boxer\n    harness: claude\n    model: opus\n").unwrap();
    let (code, out, err) = wisp(&db, &db.join("proj"), &["grid", "deploy", "-f", "box.wisp.yml", "--yes"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = wisp(&db, &db.join("proj"), &["--on", "Cloud", "export", "agents"]);
    assert!(code == 0 && out.contains("boxer"), "{out}{err}");
    let (_, out, _) = wisp(&db, &db.join("proj"), &["export", "agents"]);
    assert!(!out.contains("boxer"), "applied on the box, not here: {out}");
    let r = web.post(format!("{boxu}/_grid/stop")).bearer_auth(&token).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(state(web.clone(), token.clone(), boxu.clone()).await, "stopped");

    // off: the tunnel goes, and the computer is offline to the others
    a.cmd("grid-client.computer", json!({ "on": false })).await;
    let at = Instant::now();
    loop {
        let r = web.get(format!("http://studio--ada.wisp.localhost:{}/api/health", g.port)).bearer_auth(&token).send().await.unwrap();
        if r.status() == 503 {
            break;
        }
        assert!(at.elapsed() < Duration::from_secs(10), "still reached");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    drop((sa, sb, g));
}

/// F-stuff-6 against a grid: an app in My Stuff published from wisp is at a link anyone opens, its page and script
/// served; its `.env`, a secrets file and its source map never reach the link; Update keeps the link; Unpublish takes
/// it down.
#[tokio::test(flavor = "multi_thread")]
async fn a_published_app_is_at_its_grid_link_without_its_secrets_or_source_maps() {
    let root = temp("serve-grid-publish");
    let g = grid(&root).await;
    let d = root.join("a");
    let app = d.join("proj/board");
    std::fs::create_dir_all(app.join("config")).unwrap();
    std::fs::write(app.join("index.html"), "<!doctype html><title>Board</title><script src=\"app.js\"></script>").unwrap();
    std::fs::write(app.join("app.js"), "console.log('board')\n//# sourceMappingURL=app.js.map").unwrap();
    std::fs::write(app.join("app.js.map"), r#"{"version":3,"sources":["src/secret-logic.ts"]}"#).unwrap();
    std::fs::write(app.join(".env"), "API_KEY=sk-live-123").unwrap();
    std::fs::write(app.join("config/secrets.json"), r#"{"token":"t0p"}"#).unwrap();
    let (s, p) = start_with(&d, &[]);
    let a = api(p);

    // not signed in: it says how
    let it = a.cmd("stuff.save", json!({ "app": app })).await;
    let id = it["id"].as_str().unwrap().to_owned();
    let no = a.try_cmd("stuff.publish", json!({ "id": id })).await;
    assert_eq!(no["ok"], false, "{no}");
    assert_eq!(a.cmd("stuff.targets", json!({})).await, json!([]), "nowhere to publish yet");

    sign_in(&a, &g, "ada").await;
    let t = a.cmd("stuff.targets", json!({})).await;
    assert_eq!(t[0]["handle"], "ada", "{t}");
    let done = a.cmd("stuff.publish", json!({ "id": id })).await;
    let link = done["published"]["url"].as_str().unwrap_or_else(|| panic!("{done}")).to_owned();
    let host = link.split("//").nth(1).unwrap().split([':', '/']).next().unwrap().to_owned();
    let web = browser(g.port, &[host.as_str()]);
    let get = |path: &str| {
        let (web, url) = (web.clone(), format!("{}{path}", link.trim_end_matches('/')));
        async move {
            let r = web.get(url).send().await.unwrap();
            (r.status().as_u16(), r.text().await.unwrap())
        }
    };
    let (code, html) = get("/").await;
    assert_eq!(code, 200, "{html}");
    assert!(html.contains("<title>Board</title>"), "{html}");
    assert_eq!(get("/app.js").await.0, 200);
    for private in ["/.env", "/app.js.map", "/config/secrets.json"] {
        let (code, body) = get(private).await;
        assert_ne!(code, 200, "{private} reached the public link: {body}");
        assert!(!body.contains("sk-live-123") && !body.contains("t0p") && !body.contains("secret-logic"), "{private}: {body}");
    }

    // Update the public link: the same link, the new page
    std::fs::write(app.join("index.html"), "<!doctype html><title>Board 2</title>").unwrap();
    a.cmd("stuff.save", json!({ "app": app, "replace": id })).await;
    let again = a.cmd("stuff.publish", json!({ "id": id })).await;
    assert_eq!(again["published"]["url"], link.as_str(), "an update keeps its link");
    assert!(get("/").await.1.contains("Board 2"));

    // Unpublish: the link is gone, the app stays in My Stuff
    let off = a.cmd("stuff.unpublish", json!({ "id": id })).await;
    assert!(off["published"].is_null(), "{off}");
    assert_ne!(get("/").await.0, 200);
    assert_eq!(a.cmd("stuff.get", json!({ "id": id })).await["id"], id.as_str());
    drop(s);
}

/// F-mach-15 (ADR-0058): an API key made from wisp (`grid-client.keysCreate`, as Settings → Cloud → API keys makes
/// it) opens the cloud wisp from a script: `Authorization: Bearer wgk_…`, no cookie, no device. Revoked, it's 401.
#[tokio::test(flavor = "multi_thread")]
async fn an_api_key_scripts_the_cloud_wisp_without_a_browser_until_revoked() {
    let root = temp("serve-grid-keys");
    let g = grid(&root).await;
    let d = root.join("a");
    std::fs::create_dir_all(d.join("proj")).unwrap();
    let (s, p) = start_with(&d, &[]);
    let a = api(p);

    // not signed in: no grid to keep keys on, and it says how
    let no = a.try_cmd("grid-client.keys", json!({})).await;
    assert!(no["ok"] != true && no.to_string().contains("wisp cloud signin"), "{no}");
    sign_in(&a, &g, "ada").await;

    // the key, once: in the command's answer and nowhere else
    let made = a.cmd("grid-client.keysCreate", json!({ "name": "deploy script" })).await;
    let key = made["key"].as_str().unwrap().to_owned();
    assert!(key.starts_with("wgk_") && made["hint"] == json!(&key[key.len() - 4..]), "{made}");
    let list = a.cmd("grid-client.keys", json!({})).await;
    assert_eq!(list["keys"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["keys"][0]["name"], "deploy script");
    assert_eq!(list["address"], json!(format!("http://ada.wisp.localhost:{}", g.port)));
    assert!(!list.to_string().contains(&key[4..]), "a list never carries the key");
    let bad = a.try_cmd("grid-client.keysCreate", json!({ "name": "  " })).await;
    assert_eq!(bad["ok"], false, "{bad}");

    // a script: the key alone, at the cloud wisp's own address; the box wakes for it and answers
    let boxu = format!("http://ada.wisp.localhost:{}", g.port);
    let web = browser(g.port, &["ada.wisp.localhost"]);
    let call = |n: usize| {
        web.post(format!("{boxu}/api/cmd"))
            .bearer_auth(&key)
            .header("idempotency-key", format!("script-{n}"))
            .json(&json!({ "cmd": "runtime.list", "args": {} }))
            .send()
    };
    let r = call(0).await.unwrap();
    assert_eq!(r.status(), 200, "the box's log: {}", box_logs(&root));
    let v: Value = r.json().await.unwrap();
    assert_eq!(v["ok"], true, "runtime.list with a key: {v}");
    let health = web.get(format!("{boxu}/api/health")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(health.status(), 200);
    // a key can't manage keys, even through its own wisp: the box's wisp gives it the `apikey` set
    let r: Value = web
        .post(format!("{boxu}/api/cmd"))
        .bearer_auth(&key)
        .header("idempotency-key", "script-keys")
        .json(&json!({ "cmd": "grid-client.keysCreate", "args": { "name": "second" } }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(r["ok"], true, "{r}");
    // and the grid's own API knows no key
    let me = browser(g.port, &["wisp.localhost"]).get(format!("{}/api/me", g.url)).bearer_auth(&key).send().await.unwrap();
    assert_eq!(me.status(), 401);

    // the key is in no file of this wisp (it was in an answer, never in a row)
    for f in ["home/wisp.db", "home/wisp.db-wal"] {
        let bytes = std::fs::read(d.join(f)).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&bytes).contains(&key[4..]), "{f} holds the key");
    }

    // the box sleeps again (a key reaches its /_grid/stop too); a revoked key's call below is refused at the edge,
    // so it never wakes it
    let r = web.post(format!("{boxu}/_grid/stop")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(r.status(), 200);

    // revoke: the same call is 401, and the list is empty
    let id = made["id"].as_str().unwrap();
    assert_eq!(a.cmd("grid-client.keysRevoke", json!({ "id": id })).await["ok"], true);
    assert_eq!(call(1).await.unwrap().status(), 401);
    assert_eq!(a.cmd("grid-client.keys", json!({})).await["keys"], json!([]));
    let again = a.try_cmd("grid-client.keysRevoke", json!({ "id": id })).await;
    assert_eq!(again["ok"], false, "revoked once: {again}");
    drop((s, g));
}

/// ADR-0147: a webhook trigger on a computer, started from the internet by a grid URL the person made for it. The URL
/// names the computer and carries a token; the call reaches the trigger through the tunnel as no one, so the
/// trigger's own secret is still checked, and a trigger's name alone opens nothing. A call while the computer is off is
/// held and starts its task once it's back. Revoked, the URL is a 404.
#[tokio::test(flavor = "multi_thread")]
async fn a_grid_url_starts_a_computers_webhook_trigger_until_revoked() {
    let root = temp("serve-grid-hooks");
    // a master key, so the grid can hold calls (sealed) while the computer is offline
    std::fs::create_dir_all(root.join("grid/secrets")).unwrap();
    let master = root.join("grid/secrets/master.json");
    std::fs::write(&master, json!({ "current": "k1", "keys": { "k1": "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=" } }).to_string())
        .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&master, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let g = grid(&root).await;
    let d = root.join("a");
    std::fs::create_dir_all(d.join("proj")).unwrap();
    let (s, p) = start_with(&d, &[]);
    let a = api(p);
    sign_in(&a, &g, "ada").await;
    let off = a.try_cmd("grid-client.hooksCreate", json!({ "trigger": "deploy" })).await;
    assert!(off["ok"] != true && off.to_string().contains("on the grid first"), "a URL needs this computer on the grid: {off}");
    a.cmd("grid-client.computer", json!({ "on": true, "name": "studio" })).await;
    until_state(&a, "online").await;
    a.cmd("settings.set", json!({ "key": "automations.webhookTriggers", "value": true })).await;
    // two runs at once: the held call may come back while the first call's run is still going, and the default
    // (`skip`) would answer it "already running" and start nothing
    let spec = json!({
        "on": "webhook", "secret": "s3cret-hook-value", "prompt": "Deploy {event.payload.ref}", "project": d.join("proj"),
        "concurrency": "parallel:2"
    });
    a.cmd("resources.apply", json!({ "resources": [{ "kind": "trigger", "name": "deploy", "spec": spec }], "trust": true })).await;

    let made = a.cmd("grid-client.hooksCreate", json!({ "trigger": "deploy" })).await;
    let url = made["url"].as_str().unwrap().to_owned();
    let host = format!("studio--ada.{}", g.url.split("://").nth(1).unwrap().split(':').next().unwrap());
    assert!(url.starts_with(&format!("http://{host}:{}/_hook/wgh_", g.port)), "{url}");
    let listed = a.cmd("grid-client.hooks", json!({ "trigger": "deploy" })).await;
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert!(!listed.to_string().contains("wgh_"), "a list never says the URL: {listed}");
    for f in ["home/wisp.db", "home/wisp.db-wal"] {
        let bytes = std::fs::read(d.join(f)).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&bytes).contains(url.rsplit('/').next().unwrap()), "{f} holds the URL's token");
    }
    let web = browser(g.port, &[&host]);
    let post = |u: String, secret: &'static str| {
        web.post(u).header("content-type", "application/json").header("x-wisp-secret", secret).body(r#"{"ref":"refs/heads/main"}"#).send()
    };
    // through the grid the computer still checks the trigger's secret
    assert_eq!(post(url.clone(), "wrong").await.unwrap().status(), 404);
    assert_eq!(a.cmd("runtime.list", json!({})).await.as_array().unwrap().len(), 0);
    // a trigger's name at the computer's address is no URL: it asks for a sign-in and starts nothing
    let by_name = post(format!("http://{host}:{}/api/triggers/deploy", g.port), "s3cret-hook-value").await.unwrap();
    assert!(matches!(by_name.status().as_u16(), 302 | 401), "{}", by_name.status());
    assert_eq!(a.cmd("runtime.list", json!({})).await.as_array().unwrap().len(), 0);

    let r = post(url.clone(), "s3cret-hook-value").await.unwrap();
    let status = r.status().as_u16();
    let body: Value = serde_json::from_str(&r.text().await.unwrap()).unwrap_or_default();
    assert_eq!(status, 202, "{body}");
    let id = body["id"].as_str().unwrap_or_else(|| panic!("started no task: {body}")).to_owned();
    let spec = a.cmd("runtime.spec", json!({ "id": id })).await;
    assert_eq!(spec["lineage"]["triggeredBy"], "trigger:deploy");
    assert!(spec["prompt"].as_str().unwrap().contains("refs/heads/main"), "{spec}");

    // the first run ends first: the trigger skips a call while its run goes (`concurrency` skip), and on a slow machine
    // (Windows CI) the held call came back while it still ran, was answered "already running" and started nothing
    let at = Instant::now();
    while a.cmd("runtime.get", json!({ "id": id })).await["state"] == "running" {
        assert!(at.elapsed() < Duration::from_secs(60), "the first run never ended");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let log = || a.cmd("automations.trigger.log", json!({ "name": "deploy" }));
    let at = Instant::now();
    while !log().await.as_array().unwrap().iter().any(|l| l["result"] != "started" && l["session"] == json!(id)) {
        assert!(at.elapsed() < Duration::from_secs(30), "the trigger never heard its run end: {}", log().await);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // the computer off the grid: a call is held (202), and starts its task once the computer is back
    a.cmd("grid-client.computer", json!({ "on": false })).await;
    let cid = g.edge.accounts.computers(&g.edge.accounts.user_by_handle("ada").unwrap().unwrap().id).unwrap()[0].id.clone();
    let at = Instant::now();
    while g.edge.tunnels.online(&cid) {
        assert!(at.elapsed() < Duration::from_secs(20), "the tunnel never went");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = post(url.clone(), "s3cret-hook-value").await.unwrap();
    assert_eq!(r.status(), 202);
    assert_eq!(r.json::<Value>().await.unwrap()["held"], true);
    assert_eq!(a.cmd("runtime.list", json!({})).await.as_array().unwrap().len(), 1, "nothing started while it was away");
    a.cmd("grid-client.computer", json!({ "on": true, "name": "studio" })).await;
    until_state(&a, "online").await;
    let at = Instant::now();
    while a.cmd("runtime.list", json!({})).await.as_array().unwrap().len() < 2 {
        assert!(at.elapsed() < Duration::from_secs(30), "the held call never started its task");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // revoked: the URL opens nothing
    assert_eq!(a.cmd("grid-client.hooksRevoke", json!({ "id": made["id"] })).await["ok"], true);
    assert_eq!(post(url, "s3cret-hook-value").await.unwrap().status(), 404);
    assert_eq!(a.cmd("grid-client.hooks", json!({})).await, json!([]));
    drop((s, g));
}

/// What `wisp computer status` says, and the computer's state in this wisp.
async fn computer_state(a: &Api) -> (bool, String) {
    let c = a.cmd("grid-client.status", json!({})).await["computer"].clone();
    (c["on"].as_bool().unwrap_or(false), c["state"].as_str().unwrap_or_default().to_owned())
}

async fn until_state(a: &Api, want: &str) {
    let at = Instant::now();
    loop {
        let (on, state) = computer_state(a).await;
        if state == want {
            return;
        }
        assert!(at.elapsed() < Duration::from_secs(30), "never {want}: on {on}, {state}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// `wisp <args>` that signs in first: reads the device code it prints, approves it as ada, and waits for it to end
/// (exit 0). → all it printed.
async fn on_through_a_code(g: &Grid, dir: &Path, args: &[&str]) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_wisp"))
        .args(args)
        .env("WISP_HOME", dir.join("home"))
        .env("NO_COLOR", "1")
        .current_dir(dir.join("proj"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut seen = String::new();
    let code = loop {
        let mut line = String::new();
        if std::io::BufRead::read_line(&mut out, &mut line).unwrap() == 0 {
            let mut err = String::new();
            std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut err).unwrap();
            panic!("it ended without a code: {seen}{err}");
        }
        seen.push_str(&line);
        if let Some(c) = line.split("check the code: ").nth(1) {
            break c.trim().to_owned();
        }
    };
    approve(g, "ada", &code, true).await;
    let (status, rest) = tokio::task::spawn_blocking(move || {
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut out, &mut rest).unwrap();
        (child.wait().unwrap(), rest)
    })
    .await
    .unwrap();
    assert!(status.success(), "{seen}{rest}");
    seen + &rest
}

/// Home's Remove (⋯ → Remove, with the page's token), as the person does it in their browser.
async fn remove_from_home(g: &Grid, handle: &str) -> String {
    let b = browser(g.port, &["wisp.localhost"]);
    let r = b.get(format!("{}/auth/dev?handle={handle}", g.url)).send().await.unwrap();
    let cookie = r.headers().get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    let home = b.get(format!("{}/", g.url)).header("cookie", &cookie).send().await.unwrap().text().await.unwrap();
    let csrf = home.split("name=\"csrf\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let id = home
        .split("action=\"/computers/")
        .nth(1)
        .unwrap_or_else(|| panic!("no computer on Home: {home}"))
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    let r = b
        .post(format!("{}/computers/{id}/remove", g.url))
        .header("cookie", &cookie)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!("csrf={csrf}"))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection(), "{}", r.status());
    id
}

/// QA round 9 #1: the Grid's Add a computer command signs in and adds this computer (it used to start a task titled
/// "computer on"), and a computer removed from the Grid comes back when it's turned on again, from the CLI and from
/// Settings (it used to stay "gone" for good): a new registration, under the same name.
#[tokio::test(flavor = "multi_thread")]
async fn the_grid_s_add_command_adds_this_computer_and_a_removed_one_comes_back() {
    let root = temp("serve-grid-readd");
    let g = grid(&root).await;
    let da = root.join("a");
    std::fs::create_dir_all(da.join("proj")).unwrap();
    let (sa, pa) = start_with(&da, &[]);
    let a = api(pa);

    // exactly what Home's + Add → A computer of yours prints, after `npx wisp-agents`
    let b = browser(g.port, &["wisp.localhost"]);
    let r = b.get(format!("{}/auth/dev?handle=ada", g.url)).send().await.unwrap();
    let cookie = r.headers().get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    let home = b.get(format!("{}/", g.url)).header("cookie", &cookie).send().await.unwrap().text().await.unwrap();
    let printed =
        home.split("data-copy=\"npx wisp-agents ").nth(1).unwrap_or_else(|| panic!("{home}")).split('"').next().unwrap().to_owned();
    let args: Vec<&str> = printed.split(' ').collect();
    assert_eq!(&args[..3], ["computer", "on", "--grid"], "{printed}");
    let said = on_through_a_code(&g, &da, &args).await;
    assert!(said.contains("this computer"), "{said}");
    until_state(&a, "online").await;
    let uid = g.edge.accounts.user_by_handle("ada").unwrap().unwrap().id;
    let first = g.edge.accounts.computers(&uid).unwrap();
    assert_eq!(first.len(), 1);

    // removed on Home: this wisp hears it's gone and says it's off, so turning it on is offered again
    let gone = remove_from_home(&g, "ada").await;
    assert_eq!(gone, first[0].id);
    until_state(&a, "gone").await;
    assert!(!computer_state(&a).await.0, "a removed computer is off here");
    let (code, out, err) = wisp(&da, &da.join("proj"), &["computer", "status"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("off"), "{out}");

    // the CLI: on again is a new registration, the same name
    let (code, out, err) = wisp(&da, &da.join("proj"), &["computer", "on"]);
    assert_eq!(code, 0, "{out}{err}");
    // QA round 10 #3: it says how the new registration answered, never the old one's "gone"
    assert!(out.contains("this computer: on, online") && !out.contains("gone"), "{out}");
    until_state(&a, "online").await;
    let second = g.edge.accounts.computers(&uid).unwrap();
    assert_eq!(second.len(), 1);
    assert!(second[0].id != first[0].id && second[0].name == first[0].name, "{second:?} vs {first:?}");

    // Settings (Machines → Add to grid, Cloud's switch): the same command, after another removal
    remove_from_home(&g, "ada").await;
    until_state(&a, "gone").await;
    a.cmd("grid-client.computer", json!({ "on": true })).await;
    until_state(&a, "online").await;
    let third = g.edge.accounts.computers(&uid).unwrap();
    assert!(third.len() == 1 && third[0].id != second[0].id && third[0].name == first[0].name, "{third:?}");

    // its sign-in revoked on the grid (Account → Devices): the same command signs in again, then it's on
    // (as Account's Remove does it: the device revoked, its tunnel closed)
    for c in g.edge.accounts.revoke_device(&uid, &third[0].device_id).unwrap().computers {
        g.edge.tunnels.close(&c);
    }
    until_state(&a, "gone").await;
    assert!(computer_state(&a).await.0, "a device signed out isn't a computer removed: still on");
    let said = on_through_a_code(&g, &da, &args).await;
    assert!(said.contains("signed in to") && said.contains("this computer"), "{said}");
    until_state(&a, "online").await;

    // and nothing of it was ever a task
    assert_eq!(a.cmd("runtime.list", json!({})).await.as_array().unwrap().len(), 0);
    drop(sa);
}
