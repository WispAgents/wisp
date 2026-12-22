//! A stand-in for 1Password's CLI, `op` (ADR-0190): the commands wisp.secrets runs, over one built-in account with a
//! `Work` and a `Private` vault. Link or copy it as `op`.
//!
//!   `FAKE_OP_SECRET`   the value of `op://Work/Vercel/credential` (default `vcp_fake_value_0123456789`)
//!   `FAKE_OP_STATE`    `ok` (default), `locked` (every call but --version fails as a signed-out account does),
//!                      `wait` (a call waits until killed, as one waiting on the desktop app's approval does)
//!   `FAKE_OP_RECORD`   a file; each call appends `{argv, token}` (`token`: whether `OP_SERVICE_ACCOUNT_TOKEN` was set)
//!   `OP_SERVICE_ACCOUNT_TOKEN`  `ops_bad` is refused as a revoked token; any other value signs in as a service account
#![allow(clippy::print_stdout, clippy::print_stderr, clippy::unwrap_used, clippy::expect_used)]
use std::io::Write;

use serde_json::{Value, json};

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

fn fail(msg: &str) -> ! {
    eprintln!("[ERROR] 2026/12/06 12:00:00 {msg}");
    std::process::exit(1)
}

fn vaults() -> Value {
    json!([{ "id": "vwork", "name": "Work" }, { "id": "vpriv", "name": "Private" }])
}

fn items() -> Value {
    let secret = env("FAKE_OP_SECRET").unwrap_or_else(|| "vcp_fake_value_0123456789".into());
    json!([
        { "id": "ivercel", "title": "Vercel", "category": "API_CREDENTIAL", "vault": { "id": "vwork", "name": "Work" },
          "fields": [
            { "id": "credential", "label": "credential", "type": "CONCEALED", "value": secret, "reference": "op://Work/Vercel/credential" },
            { "id": "username", "label": "username", "type": "STRING", "value": "ci-bot", "reference": "op://Work/Vercel/username" }
          ] },
        { "id": "ilinear", "title": "Linear", "category": "API_CREDENTIAL", "vault": { "id": "vwork", "name": "Work" },
          "fields": [ { "id": "credential", "label": "credential", "type": "CONCEALED", "value": "lin_api_fake_0123456789", "reference": "op://Work/Linear/credential" } ] },
        { "id": "inotes", "title": "Router", "category": "LOGIN", "vault": { "id": "vpriv", "name": "Private" },
          "fields": [ { "id": "password", "label": "password", "type": "CONCEALED", "value": "router-pass-0123", "reference": "op://Private/Router/password" } ] }
    ])
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn out(v: &Value) {
    println!("{v}");
    let _ = std::io::stdout().flush();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let token = env("OP_SERVICE_ACCOUNT_TOKEN");
    if let Some(file) = env("FAKE_OP_RECORD")
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file)
    {
        // in one write: two calls at once would otherwise mix their lines, and neither could be read
        let line = format!("{}\n", json!({ "argv": args, "token": token.is_some() }));
        let _ = f.write_all(line.as_bytes());
    }
    let words: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with("--")).collect();
    if args.first().map(String::as_str) == Some("--version") {
        out(&json!("2.30.0"));
        return;
    }
    if token.as_deref() == Some("ops_bad") {
        fail("Unauthorized: The service account token is invalid or has been revoked");
    }
    match env("FAKE_OP_STATE").as_deref() {
        Some("locked") if token.is_none() => fail("account is not signed in"),
        Some("wait") => {
            // waiting on the desktop app's approval: nothing until it is killed
            std::thread::sleep(std::time::Duration::from_secs(3600));
            return;
        }
        _ => {}
    }
    let all = items();
    let all = all.as_array().unwrap();
    match words.as_slice() {
        ["whoami", ..] => {
            let kind = if token.is_some() { "SERVICE_ACCOUNT" } else { "HUMAN" };
            out(
                &json!({ "url": "https://my.1password.com", "email": "test@example.com", "user_uuid": "U1", "account_uuid": "A1", "user_type": kind }),
            );
        }
        ["read", reference, ..] => {
            let f = all.iter().flat_map(|i| i["fields"].as_array().unwrap().iter()).find(|f| f["reference"] == *reference);
            match f {
                Some(f) => {
                    print!("{}", f["value"].as_str().unwrap());
                    let _ = std::io::stdout().flush();
                }
                None => fail(&format!("could not read secret '{reference}': item not found")),
            }
        }
        ["vault", "list", ..] => out(&vaults()),
        ["item", "list", ..] => {
            let vault = flag(&args, "--vault").unwrap_or_default();
            let list: Vec<Value> = all
                .iter()
                .filter(|i| vault.is_empty() || i["vault"]["id"] == vault || i["vault"]["name"] == vault)
                .map(|i| json!({ "id": i["id"], "title": i["title"], "category": i["category"], "vault": i["vault"] }))
                .collect();
            out(&json!(list));
        }
        ["item", "get", id, ..] => match all.iter().find(|i| i["id"] == *id || i["title"] == *id) {
            Some(i) => out(i),
            None => fail(&format!("\"{id}\" isn't an item")),
        },
        _ => fail(&format!("unknown command {words:?}")),
    }
}
