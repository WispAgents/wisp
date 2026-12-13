//! `wisp secret set|rm NAME`: a secret a formula references as `${secret:NAME}` (a connector's token, a webhook's
//! key), kept in the secrets file, never in a formula or the store (`resources.secretSet`). The value never goes on
//! the command line, where the shell's history would keep it: it's piped in (`printf %s "$T" | wisp secret set N`)
//! or typed at a prompt that doesn't echo it.

use std::io::{IsTerminal, Read, Write};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::terminal;
use serde_json::{Value, json};

use crate::client::{CliError, Client, Result};
use crate::scripted::say;

/// The value: stdin when it's piped (its last newline dropped), else typed with nothing shown.
pub(crate) fn value(name: &str) -> Result<String> {
    let mut stdin = std::io::stdin();
    if !stdin.is_terminal() {
        let mut v = String::new();
        stdin.read_to_string(&mut v)?;
        // a trailing newline (echo, a file) isn't part of the secret
        return Ok(v.strip_suffix('\n').map_or(v.as_str(), |l| l.strip_suffix('\r').unwrap_or(l)).to_owned());
    }
    let mut out = std::io::stderr();
    let _ = write!(out, "{name}: ");
    let _ = out.flush();
    terminal::enable_raw_mode()?;
    let typed = read_hidden();
    let _ = terminal::disable_raw_mode();
    let _ = writeln!(out);
    typed
}

fn read_hidden() -> Result<String> {
    let mut v = String::new();
    loop {
        let Event::Key(k) = event::read()? else { continue };
        if k.kind != KeyEventKind::Press {
            continue;
        }
        match k.code {
            KeyCode::Enter => return Ok(v),
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Err(CliError::said("cancelled")),
            KeyCode::Backspace => {
                v.pop();
            }
            KeyCode::Char(c) => v.push(c),
            _ => {}
        }
    }
}

/// What `wisp secret` says when its words aren't one of its verbs.
const USAGE: &str = "wisp secret set|rm NAME [op://vault/item/field]   |   wisp secret ls|status   |   wisp secret requests TASK   |   wisp secret provide|decline REQUEST [op://…]";

/// `wisp secret …` on the wisp at `port`: the words checked first, a mistake a usage error (exit 2) said before
/// connecting (it exited 1, after; QA 2026-11-30).
pub async fn run_at(port: u16, words: &[String]) -> Result<i32> {
    verb(words)?;
    run(&Client::connect(port, true).await?, words).await
}

/// The verb, its subject (a name, a task, a request) and a vault reference, if one was given.
fn verb(words: &[String]) -> Result<(&str, &str, Option<&str>)> {
    let w: Vec<&str> = words.iter().map(String::as_str).collect();
    let r = |x: &str| x.starts_with("op://");
    match w.as_slice() {
        [v @ ("set" | "rm" | "remove" | "requests" | "provide" | "decline"), n] => Ok((v, n, None)),
        [v @ ("set" | "provide"), n, refr] if r(refr) => Ok((v, n, Some(refr))),
        [v @ ("ls" | "list" | "status")] => Ok((v, "", None)),
        _ => Err(CliError::Usage(USAGE.to_owned())),
    }
}

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub async fn run(c: &Client, words: &[String]) -> Result<i32> {
    let (verb, name, reference) = verb(words)?;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    match verb {
        "set" if reference.is_some() => {
            // a reference names where the value is, never the value: it may be an argument
            c.cmd("secrets.setRef", json!({ "name": name, "reference": reference })).await?;
            say(&format!(
                "  ✓ {name} reads {} when a process starts: formulas reference it as ${{secret:{name}}}",
                reference.unwrap_or_default()
            ));
        }
        "set" => {
            let v = value(name)?;
            c.cmd("resources.secretSet", json!({ "name": name, "value": v })).await?;
            say(&format!("  ✓ {name} is set here: formulas can reference it as ${{secret:{name}}}"));
        }
        "rm" | "remove" => {
            c.cmd("resources.secretRemove", json!({ "name": name })).await?;
            say(&format!("  ✓ {name} is removed"));
        }
        "ls" | "list" => {
            let list = c.cmd("secrets.list", json!({})).await?;
            for e in rows(&list) {
                let what = match e["kind"].as_str() {
                    Some("reference") => s(e, "reference"),
                    Some("task") => format!("given to task {}", s(e, "taskId")),
                    // a connector's sign-in, a machine's key: managed where it's used, not with wisp secret
                    Some("wisp") => "kept by wisp".to_owned(),
                    _ => "stored here".to_owned(),
                };
                say(&format!("  {:<28} {what}", s(e, "name")));
            }
            if rows(&list).next().is_none() {
                say("  no secrets yet: wisp secret set NAME [op://vault/item/field]");
            }
        }
        "status" => {
            let st = c.cmd("secrets.status", json!({})).await?;
            say(&format!("  secrets: {}", if st["enabled"] == Value::Bool(true) { "on" } else { "off (Settings → Secrets)" }));
            for p in rows(&st["providers"]) {
                let how = if p["hasToken"] == Value::Bool(true) { "service account" } else { "desktop app" };
                let msg = s(p, "message");
                say(&format!(
                    "  {:<12} {:<8} {how}{}",
                    s(p, "label"),
                    s(p, "state"),
                    if msg.is_empty() { String::new() } else { format!(" · {msg}") }
                ));
            }
        }
        "requests" => {
            let list = c.cmd("secrets.requests", json!({ "taskId": name })).await?;
            for r in rows(&list) {
                say(&format!("  {}  {:<24} {:<9} {}", s(r, "id"), s(r, "name"), s(r, "state"), s(r, "reason")));
            }
        }
        "provide" => {
            let args = match reference {
                Some(r) => json!({ "id": name, "reference": r }),
                None => json!({ "id": name, "value": value("value")? }),
            };
            let r = c.cmd("secrets.provide", args).await?;
            say(&format!("  ✓ {} is provided to its task", s(&r, "name")));
        }
        _ => {
            let r = c.cmd("secrets.decline", json!({ "id": name })).await?;
            say(&format!("  ✓ {} is declined", s(&r, "name")));
        }
    }
    Ok(0)
}
