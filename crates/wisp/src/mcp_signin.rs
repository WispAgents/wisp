//! `grid-client_signin` from the user's harness, made as easy as `wisp cloud signin`: `wisp mcp` runs on the user's
//! computer, so it opens the grid's sign-in page in their browser and waits for their Allow, then says in words who
//! they are and which team hubs they reach (each by the slug `machine` and `peer` take). Before, the harness got the
//! device flow's JSON, had to tell the user a link and a code, and then poll `grid-client_signinStatus` itself.
//! Already signed in there: it says so and starts nothing. Not allowed within [`WAIT`] (under a harness's own tool
//! timeout, Codex's 60 s): it says where the page is, the code and how to check again.

use std::time::Duration;

use serde_json::{Value, json};

use crate::client::Client;

/// How long one call waits for the user's Allow.
const WAIT: Duration = Duration::from_secs(45);

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn said(t: &str, error: bool) -> Value {
    let mut v = json!({ "content": [{ "type": "text", "text": t }] });
    if error {
        v["isError"] = json!(true);
    }
    v
}

/// The tool's result for a `grid-client_signin` call with `args` (`grid`, `addComputer`).
pub async fn call(c: &Client, args: &Value) -> Value {
    match run(c, args).await {
        Ok(v) => v,
        Err(e) => said(&e.to_string(), true),
    }
}

async fn run(c: &Client, args: &Value) -> crate::client::Result<Value> {
    let want = Some(s(args, "grid").trim()).filter(|g| !g.is_empty());
    let status = c.cmd("grid-client.status", json!({})).await?;
    let same = |g: &str| want.is_none_or(|w| crate::cloud_cli::grid_host(w) == crate::cloud_cli::grid_host(g));
    if status["signedIn"] == json!(true) && same(s(&status, "grid")) {
        return Ok(said(&format!("Already signed in to {} as {}.{}", s(&status, "grid"), s(&status, "handle"), hubs(c).await), false));
    }
    // signed in there before, beside the current account: that one becomes the current one, no browser
    if want.is_some() {
        let all = c.cmd("grid-client.accounts", json!({})).await?;
        if let Some(a) = all.as_array().into_iter().flatten().find(|a| same(s(a, "grid"))) {
            let v = c.cmd("grid-client.accountSwitch", json!({ "key": s(a, "key") })).await?;
            return Ok(said(
                &format!("Signed in to {} as {} (now the current account).{}", s(&v, "grid"), s(&v, "handle"), hubs(c).await),
                false,
            ));
        }
    }
    let mut start = json!({});
    if let Some(w) = want {
        start["grid"] = json!(w);
    }
    if let Some(add) = args.get("addComputer").and_then(Value::as_bool) {
        start["addComputer"] = json!(add);
    }
    let f = c.cmd("grid-client.signin", start).await?;
    let (url, code, id) = (s(&f, "verifyUrl").to_owned(), s(&f, "userCode").to_owned(), s(&f, "id").to_owned());
    crate::serve::open_url(&url);
    let at = tokio::time::Instant::now();
    while at.elapsed() < WAIT {
        tokio::time::sleep(Duration::from_millis(700)).await;
        let now = c.cmd("grid-client.signinStatus", json!({ "id": id })).await?;
        match s(&now, "state") {
            "waiting" => {}
            "done" => {
                return Ok(said(&format!("Signed in to {} as {}.{}", s(&now, "grid"), s(&now, "handle"), hubs(c).await), false));
            }
            _ => return Ok(said(&format!("Not signed in: {}", s(&now, "error")), true)),
        }
    }
    Ok(said(
        &format!(
            "Waiting for the user: the sign-in page is open in their browser ({url}). Ask them to check the code {code} there and \
             click Allow, then call grid-client_signinStatus with id {id} (state done: signed in)."
        ),
        false,
    ))
}

/// The team hubs the account reaches, a line each, by the slug the tools take: empty when there are none.
async fn hubs(c: &Client) -> String {
    let list = c.cmd("grid-client.hubs", json!({})).await.unwrap_or(Value::Null);
    let lines: Vec<String> = list
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| format!("\n- {} ({}, {}): {}", s(h, "slug"), s(h, "name"), s(h, "role"), s(h, "url")))
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    format!("\nTeam hubs (machine or peer takes the slug; grid-client_hub manages one):{}", lines.concat())
}
