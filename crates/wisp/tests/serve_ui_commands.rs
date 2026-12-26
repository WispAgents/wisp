//! Every command the UI sends is one a real `wisp serve` offers (the owner, 2026-11-14: a task page toasted "Mark read
//! needs a newer wisp.runtime on this computer"). A client learns from the peer's welcome the
//! plugins it lists and each one's commands. This reads that welcome from the real binary with every plugin this build
//! has, and checks it against each command id the app names (`….cmd("…", …)` and `….act("…", …)` in `apps/native/src` and
//! `crates/wisp-view/src`), so a command no plugin registers can't ship again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::*;
use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `.rs` file under `dir`.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// What one file sends: (command id, the file). A name that isn't written there is skipped.
fn scan(file: &Path, ids: &mut Vec<(String, String)>) {
    let text = std::fs::read_to_string(file).unwrap();
    let rel = file.strip_prefix(root()).unwrap_or(file).display().to_string();
    for call in [".cmd(", ".act("] {
        for part in text.split(call).skip(1) {
            let Some(id) = part.trim_start().strip_prefix('"').and_then(|r| r.split('"').next()) else { continue };
            if id.contains('.') {
                ids.push((id.to_owned(), rel.clone()));
            }
        }
    }
}

/// The welcome's plugins → their commands, from the real server's sync stream.
async fn welcome(port: u16) -> BTreeMap<String, BTreeSet<String>> {
    let http = reqwest::Client::new();
    let mut r =
        http.get(format!("http://127.0.0.1:{port}/api/events?proto_min=2&proto_max=2&client_id=ui-cmds&build=t")).send().await.unwrap();
    let mut seen = String::new();
    let at = Instant::now();
    while at.elapsed() < Duration::from_secs(15) {
        match tokio::time::timeout(Duration::from_millis(300), r.chunk()).await {
            Ok(Ok(Some(c))) => seen.push_str(&String::from_utf8_lossy(&c)),
            Ok(Ok(None) | Err(_)) => panic!("the sync stream ended before a welcome: {seen}"),
            Err(_) => {}
        }
        for line in seen.lines() {
            let Some(data) = line.strip_prefix("data:") else { continue };
            let Ok(v) = serde_json::from_str::<Value>(data.trim()) else { continue };
            // a frame is a list of messages (`data: [{"t":"welcome",…}]`)
            let msgs = v.as_array().or_else(|| v["messages"].as_array()).cloned().unwrap_or_else(|| vec![v.clone()]);
            if let Some(w) = msgs.iter().find(|m| m["t"] == "welcome") {
                return w["peer"]["plugins"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        let cmds = p["commands"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_owned()).collect();
                        (p["id"].as_str().unwrap().to_owned(), cmds)
                    })
                    .collect();
            }
        }
    }
    panic!("no welcome on the sync stream: {seen}");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_command_the_ui_sends_is_offered_by_a_plugin_in_the_real_servers_welcome_mark_read_needs_a_newer_runtime() {
    let mut files = Vec::new();
    for d in ["apps/native/src", "crates/wisp-view/src"] {
        sources(&root().join(d), &mut files);
    }
    let mut ids = Vec::new();
    for f in &files {
        scan(f, &mut ids);
    }
    assert!(ids.len() > 200, "the scan finds the app's commands: {}", ids.len());
    assert!(ids.iter().any(|(id, _)| id == "runtime.markRead"), "the scan sees runtime.markRead");

    let dir = temp("ui-commands");
    let (serve, port) = start(&dir);
    let plugins = welcome(port).await;
    let offered: BTreeSet<&str> = plugins.values().flatten().map(String::as_str).collect();
    let missing: BTreeSet<String> =
        ids.iter().filter(|(id, _)| !offered.contains(id.as_str())).map(|(id, f)| format!("{id} ({f})")).collect();
    drop(serve);
    assert!(missing.is_empty(), "UI commands no plugin offers in the welcome:\n{}", missing.into_iter().collect::<Vec<_>>().join("\n"));
}
