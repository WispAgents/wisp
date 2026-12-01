//! The grid and a team's hub from the user's harness, end to end through `wisp mcp` and a local grid (`wisp-grid dev`
//! in this process): what a harness did in a real session, each step that went wrong then.
//! - `grid-client_signin` gave the device flow's JSON; the harness had to send the user a link and poll. Now the page
//!   opens in the user's browser (`WISP_BROWSER`: here a script that writes the address down, and the test clicks
//!   Allow), the call waits for it and says who signed in, and which hubs they reach.
//! - Right after a sign-in, `machine: acme` said "there's no machine acme": hubs joined the machines only at start and
//!   on a team change. Now the sign-in adds them before it says done, and a hub is named by its team's slug.
//! - `teams` `new` with a name alone asked for a slug; a name is enough now.
//! - `wisp_launch` with `machine` (and the other task tools) dropped the field and ran on this computer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::too_many_lines, clippy::needless_pass_by_value)]
#![cfg(unix)]

mod common;

use std::io::Write as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{start, temp};
use serde_json::{Value, json};

/// A local grid, stopped when dropped.
struct Grid {
    port: u16,
    url: String,
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl Drop for Grid {
    fn drop(&mut self) {
        if let Some(f) = self.stop.take() {
            f();
        }
    }
}

async fn grid(dir: &Path) -> Grid {
    let data = dir.join("grid");
    std::fs::create_dir_all(&data).unwrap();
    let (_g, port, stop) = wisp_grid::edge::dev(
        &data,
        0,
        PathBuf::from(env!("CARGO_BIN_EXE_wisp")),
        vec![("WISP_WEB_DIR".into(), dir.join("no-web").display().to_string())],
        600_000,
    )
    .await
    .unwrap();
    Grid { port, url: format!("http://wisp.localhost:{port}"), stop: Some(Box::new(move || stop.cancel())) }
}

/// A person signed in to the grid in their browser allows `code`.
async fn allow(g: &Grid, handle: &str, code: &str) {
    let b = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve("wisp.localhost", SocketAddr::from(([127, 0, 0, 1], g.port)))
        .build()
        .unwrap();
    let r = b.get(format!("{}/auth/dev?handle={handle}", g.url)).send().await.unwrap();
    let cookie = r.headers().get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    let page = b.get(format!("{}/activate?code={code}", g.url)).header("cookie", &cookie).send().await.unwrap().text().await.unwrap();
    let csrf = page.split("name=\"csrf\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let r = b
        .post(format!("{}/activate", g.url))
        .header("cookie", &cookie)
        .json(&json!({ "csrf": csrf, "code": code, "answer": "allow" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
}

/// One `wisp mcp` session: `calls` in order, each answered before the next is sent; the answers by id.
fn session(dir: &Path, port: u16, calls: &[Value]) -> Vec<Value> {
    use std::io::BufRead as _;
    let mut child = Command::new(env!("CARGO_BIN_EXE_wisp"))
        .arg("mcp")
        .env("WISP_HOME", dir.join("home"))
        .env("WISP_PORT", port.to_string())
        .env("WISP_BROWSER", dir.join("browser.sh"))
        .current_dir(dir.join("proj"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut got = Vec::new();
    for c in calls {
        writeln!(input, "{c}").unwrap();
        loop {
            let v: Value = serde_json::from_str(&out.next().unwrap().unwrap()).unwrap_or(Value::Null);
            if v.get("id") == c.get("id") {
                got.push(v);
                break;
            }
        }
    }
    drop(input);
    let _ = child.wait();
    got
}

fn tool(id: u64, name: &str, args: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": args } })
}

fn text(v: &Value) -> String {
    v["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{v}")).to_owned()
}

/// The sign-in through `wisp mcp`, with the "browser" the test answers: (its words, whether it was an error).
async fn sign_in(dir: &Path, port: u16, g: &Grid) -> (String, bool) {
    let opened = dir.join("opened.txt");
    let _ = std::fs::remove_file(&opened);
    let (d, url) = (dir.to_owned(), g.url.clone());
    let call = std::thread::spawn(move || {
        let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } });
        session(&d, port, &[init, tool(2, "grid-client_signin", json!({ "grid": url }))]).pop().unwrap()
    });
    // the page the user's browser opened, then their Allow
    let at = Instant::now();
    let page = loop {
        if let Ok(p) = std::fs::read_to_string(&opened).map(|p| p.trim().to_owned())
            && !p.is_empty()
        {
            break p;
        }
        assert!(at.elapsed() < Duration::from_secs(30), "no browser opened");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let code = page.split("code=").nth(1).unwrap_or_else(|| panic!("{page}")).to_owned();
    allow(g, "ada", &code).await;
    let v = tokio::task::spawn_blocking(move || call.join().unwrap()).await.unwrap();
    (text(&v), v["result"]["isError"] == json!(true))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_signs_in_makes_a_team_and_reaches_its_hub_through_wisp_mcp() {
    let dir = temp("serve-mcp-grid");
    let g = grid(&dir).await;
    let (_serve, port) = start(&dir);
    let browser = dir.join("browser.sh");
    std::fs::write(&browser, format!("#!/bin/sh\necho \"$1\" > '{}'\n", dir.join("opened.txt").display())).unwrap();
    std::fs::set_permissions(&browser, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let (said, err) = sign_in(&dir, port, &g).await;
    assert!(!err && said.starts_with(&format!("Signed in to {} as ada.", g.url)), "{said}");

    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } });
    let a = session(
        &dir,
        port,
        &[
            init.clone(),
            // signed in already: said so, nothing opened
            tool(2, "grid-client_signin", json!({ "grid": g.url })),
            // a name alone makes the team (its slug from the name) and its hub
            tool(3, "grid-client_teams", json!({ "op": "new", "name": "Acme" })),
            tool(4, "grid-client_signout", json!({})),
        ],
    );
    assert!(text(&a[1]).starts_with("Already signed in to"), "{}", a[1]);
    assert!(text(&a[2]).contains("\"slug\":\"acme\""), "{}", a[2]);

    // signed in again: the hub is a machine before the sign-in says done, named by its slug
    let (said, err) = sign_in(&dir, port, &g).await;
    assert!(!err && said.contains("- acme (Acme, owner)"), "{said}");
    let a = session(
        &dir,
        port,
        &[
            init,
            tool(2, "machines_list", json!({})),
            tool(3, "wisp_list", json!({ "machine": "acme" })),
            tool(4, "wisp_launch", json!({ "prompt": "x", "peer": "acme" })),
        ],
    );
    let machines: Value = serde_json::from_str(&text(&a[1])).unwrap();
    assert!(machines.as_array().unwrap().iter().any(|m| m["hub"] == "acme"), "{machines}");
    assert!(a[2]["result"]["isError"] != json!(true), "the hub's tasks, through machine acme: {}", a[2]);
    // a field the tool doesn't take is refused, never dropped (it ran here)
    assert_eq!(a[3]["result"]["isError"], json!(true), "{}", a[3]);
    assert!(text(&a[3]).starts_with("wisp_launch has no field peer"), "{}", a[3]);
}
