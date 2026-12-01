//! `wisp create`'s webhook step (Linear, Sentry): Linear's and Sentry's servers must reach this computer, which has no
//! public address. The trigger's grid URL is made here (ADR-0147: `https://<computer>--<handle>.<domain>/_hook/wgh_…`,
//! through the computer's tunnel), with this computer put on the grid first when it isn't (`wisp computer on`, which
//! signs in to wisp Cloud when it has to). The URL is shown once, in the step's words where they say `{url}`.

use serde_json::{Value, json};
use wisp_cli_core::term::{BOLD, CYAN, DIM, YELLOW, paint};

use crate::client::{Client, Result};
use crate::code::Opts;
use crate::create_ask as ask;

/// The URL made and shown with the step's words; without one (declined, no grid), the words with where it would be
/// and how to make it later. The setup goes on either way: the trigger works once something can reach it.
pub async fn step(c: &Client, trigger: &str, say: &str, interactive: bool) -> Result<()> {
    let st = crate::cli::style();
    // run again (another answer, a new agent): the URL already pasted into the service keeps working, and each new one
    // would count against the computer's 50
    if let Some(hint) = live_hint(c, trigger).await {
        let said = say.replace("{url}", &format!("the grid URL you made for it before (…{hint})"));
        eprintln!("\n{} {said}", paint(&st, CYAN, "◆"));
        eprintln!("  {}", paint(&st, DIM, &format!("lost it? wisp trigger urls, url-revoke <id>, then wisp trigger url {trigger}")));
        return Ok(());
    }
    let url = match make(c, trigger).await {
        Ok(u) => Some(u),
        Err(why) if interactive => {
            eprintln!("{} {}", paint(&st, YELLOW, "!"), paint(&st, DIM, &format!("no webhook URL yet: {why}")));
            if ask::yes("Put this computer on wisp Cloud, so this service can reach it (a tunnel, no open port)?", true)? {
                crate::cloud_cli::computer(c, &Opts { words: vec!["on".into()], ..Opts::default() }).await?;
                make(c, trigger).await.ok()
            } else {
                None
            }
        }
        Err(_) => None,
    };
    let shown = url.clone().unwrap_or_else(|| "<this wisp's public address>/api/triggers/".to_owned() + trigger);
    eprintln!("\n{} {}", paint(&st, CYAN, "◆"), say.replace("{url}", &paint(&st, BOLD, &shown)));
    if url.is_some() {
        // the URL is said once and kept nowhere: on stdout too, so a script or an agent has it
        crate::scripted::say(&shown);
        eprintln!("  {}", paint(&st, DIM, "wisp shows this URL once: copy it now (wisp trigger urls lists it, by its last characters)"));
    } else {
        eprintln!(
            "  {} {}",
            paint(&st, YELLOW, "!"),
            paint(&st, DIM, &format!("nothing can reach it yet: wisp computer on, then wisp trigger url {trigger} makes the URL"))
        );
    }
    Ok(())
}

/// The trigger's grid URL, or why there's none (not on the grid, an older grid).
async fn make(c: &Client, trigger: &str) -> std::result::Result<String, String> {
    let v = c.cmd("grid-client.hooksCreate", json!({ "trigger": trigger })).await.map_err(|e| e.to_string())?;
    v.get("url").and_then(Value::as_str).map(str::to_owned).ok_or_else(|| "the grid made no URL".to_owned())
}

/// The last characters of a live grid URL this trigger has already, if it has one (none off the grid).
async fn live_hint(c: &Client, trigger: &str) -> Option<String> {
    let v = c.cmd("grid-client.hooks", json!({ "trigger": trigger })).await.ok()?;
    v.as_array()?.first()?.get("hint")?.as_str().map(str::to_owned)
}
