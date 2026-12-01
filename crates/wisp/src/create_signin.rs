//! `wisp create`'s sign-ins: an agent (or GitHub's CLI, `gh`) checked with its own status, and signed in to from the
//! terminal through wisp.accounts' login (the same one Settings → Agents runs): its link and one-time code shown, a
//! code pasted back when the CLI asks for one, until it's done.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisp_cli_core::term::{BOLD, CYAN, DIM, GREEN, YELLOW, paint};

use crate::client::{CliError, Client, Result};
use crate::create_ask as ask;

/// accounts' own limit on a sign-in (`TIMEOUT_MS`): the terminal stops waiting then too.
const GIVE_UP: Duration = Duration::from_secs(15 * 60);

/// Signed in, or signed in now; an error when it can't be (no terminal, refused, failed). `name`: as the user knows it.
pub async fn ensure(c: &Client, agent: &str, name: &str, interactive: bool) -> Result<()> {
    let st = crate::cli::style();
    let status = c.cmd("accounts.login.status", json!({ "agent": agent, "account": "" })).await?;
    if status.get("signedIn").and_then(Value::as_bool) == Some(true) {
        let who = status.get("email").and_then(Value::as_str).filter(|e| !e.is_empty()).map(|e| format!(" as {e}")).unwrap_or_default();
        eprintln!("{} {name} {}", paint(&st, GREEN, "✔"), paint(&st, DIM, &format!("signed in{who}")));
        return Ok(());
    }
    // null: its CLI said something wisp can't read (an older or newer version). Only a sure "signed out" stops the
    // setup; a run that needs a sign-in says so itself
    if status.get("signedIn").is_none_or(Value::is_null) {
        eprintln!("{} {name} {}", paint(&st, YELLOW, "◌"), paint(&st, DIM, "couldn't tell whether it's signed in: going on"));
        return Ok(());
    }
    let how =
        if agent == crate::create_cli::GH { "gh auth login".to_owned() } else { format!("Settings → Agents → {name} → Sign in") };
    if !interactive {
        return Err(CliError::said(format!("{name} isn't signed in here: {how}, or run wisp create in a terminal")));
    }
    if !ask::yes(&format!("{name} isn't signed in. Sign in now?"), true)? {
        return Err(CliError::said(format!("the setup needs {name}: {how}, then wisp create again")));
    }
    let started = c.cmd("accounts.login.start", json!({ "agent": agent, "account": "" })).await?;
    follow(c, agent, started).await?;
    eprintln!("{} {name} {}", paint(&st, GREEN, "✔"), paint(&st, DIM, "signed in"));
    Ok(())
}

/// The login as it moves: each new link and code shown once, a code asked for when the CLI waits on one.
async fn follow(c: &Client, agent: &str, mut view: Value) -> Result<()> {
    let st = crate::cli::style();
    let (mut shown_url, mut shown_code, mut pasted) = (String::new(), String::new(), false);
    let start = Instant::now();
    loop {
        let s = |k: &str| view.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let (url, code) = (s("url"), s("code"));
        if !url.is_empty() && url != shown_url {
            eprintln!("  {} {}", paint(&st, CYAN, "open"), paint(&st, BOLD, &url));
            crate::serve::open_url(&url);
            shown_url = url;
        }
        if !code.is_empty() && code != shown_code {
            eprintln!("  {} {}", paint(&st, CYAN, "code"), paint(&st, BOLD, &code));
            shown_code = code;
        }
        match s("state").as_str() {
            "done" => return Ok(()),
            "failed" | "cancelled" => {
                let why = s("error");
                return Err(CliError::said(if why.is_empty() { format!("{agent}: the sign-in didn't finish") } else { why }));
            }
            _ => {}
        }
        if view.get("needsInput").and_then(Value::as_bool) == Some(true) && !pasted {
            let code = ask::text("Paste the code the page shows", None)?;
            view = c.cmd("accounts.login.input", json!({ "agent": agent, "account": "", "code": code })).await?;
            pasted = true;
            continue;
        }
        if start.elapsed() > GIVE_UP {
            let _ = c.cmd("accounts.login.cancel", json!({ "agent": agent, "account": "" })).await;
            return Err(CliError::said(format!("{agent}: no sign-in after 15 minutes")));
        }
        // a sign-in waits on the user in a browser: a look a second is all it needs
        tokio::time::sleep(Duration::from_secs(1)).await;
        view = c.cmd("accounts.login", json!({ "agent": agent, "account": "" })).await?;
    }
}
