//! A team's own sign-in and SCIM (ADR-0150), and the grid's people for its admins, through this wisp's grid sign-in:
//!
//! - `wisp team sso <team>`: its sign-in (never the secret), the callback URL to give the identity provider;
//! - `wisp team sso <team> set FILE` (JSON: `issuer`, `clientId`, `clientSecret` the first time, or `"protocol": "saml"`
//!   with `idpMetadataUrl` or `idpMetadata` (ADR-0154); `domains`,
//!   `required`, `defaultRole`, `groupsClaim`, `groupRoles`, `sessionHours`, `scim`); `"clientSecret": "-"` takes it
//!   piped in or typed hidden instead, so it's never in the file or the shell's history;
//! - `wisp team sso <team> off`;
//! - `wisp team scim <team> token | tokens | revoke ID`: the identity provider's SCIM token (said once) and URL;
//! - `wisp cloud users [disable|enable|signout HANDLE]`: for one of the grid's admins (grid.json `auth.admins`);
//! - `wisp cloud audit [ACTION] [--since 7d]` (an admin) and `wisp team audit <team> [ACTION] [--since 7d]` (its owners
//!   and admins): the audit log, newest first; `--json` gives its JSON (ADR-0153).
use serde_json::{Value, json};
use wisp_cli_core::term::{BOLD, DIM, GREEN, YELLOW, paint};

use crate::client::{CliError, Client, Result};
use crate::code::Opts;
use crate::scripted::say;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

pub const USAGE: &str = "wisp team sso <team>                 its own sign-in (OIDC): issuer, who it lets in as what, the callback URL
wisp team sso <team> set FILE        set it from a JSON file (\"clientSecret\": \"-\" reads the secret piped in or typed hidden)
wisp team sso <team> off             take it out
wisp team scim <team> token|tokens|revoke [id]   a SCIM token for the identity provider (shown once), the live ones, revoke one";

/// Whether the settings ask for the secret piped in or typed (`"clientSecret": "-"`).
pub fn wants_secret(text: &str) -> bool {
    serde_json::from_str::<Value>(text).is_ok_and(|v| v.get("sso").unwrap_or(&v).get("clientSecret") == Some(&json!("-")))
}

/// The settings FILE holds (`{ "sso": {…} }` or the object itself), with the secret piped in or typed when it says `-`.
pub fn settings_of(text: &str, secret: Option<String>) -> std::result::Result<Value, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let mut v = v.get("sso").cloned().unwrap_or(v);
    if !v.is_object() {
        return Err("the team's sign-in is an object: { \"issuer\": …, \"clientId\": … }".into());
    }
    if let Some(sec) = secret.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) {
        v["clientSecret"] = json!(sec);
    }
    Ok(v)
}

fn print_sso(v: &Value, st: &wisp_cli_core::Style) {
    let team = s(v, "team");
    if v["enabled"] != true {
        say(&paint(st, YELLOW, "  teams' own sign-in is off on this grid (its operator turns on auth.teamSso)"));
    }
    match v.get("settings").filter(|x| x.is_object()) {
        None => say(&format!("  {team} signs in the grid's ways. Set its own: wisp team sso {team} set sso.json")),
        Some(c) => {
            let proto = if s(c, "protocol") == "saml" { "SAML" } else { "OIDC" };
            say(&format!("  {}  {proto}  {}", paint(st, BOLD, team), s(c, "issuer")));
            let domains: Vec<&str> = c["domains"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            say(&format!(
                "    lets in: {} · default role: {} · required: {} ({} h) · SCIM: {}",
                if domains.is_empty() { "anyone it signs in".to_owned() } else { domains.join(", ") },
                s(c, "defaultRole"),
                if c["required"] == true { "yes" } else { "no" },
                c["sessionHours"],
                if c["scim"] == true { "on" } else { "off" }
            ));
            for (g, r) in c["groupRoles"].as_object().into_iter().flatten() {
                say(&format!("    group {g} → {}", r.as_str().unwrap_or_default()));
            }
        }
    }
    let saml = v.pointer("/settings/protocol").and_then(Value::as_str) == Some("saml");
    if saml {
        // what a SAML identity provider is given (ADR-0154)
        say(&paint(
            st,
            DIM,
            &format!("    SAML entity ID (audience): {}", v.pointer("/saml/entityId").and_then(Value::as_str).unwrap_or_default()),
        ));
        say(&paint(
            st,
            DIM,
            &format!("    ACS URL (single sign-on URL): {}", v.pointer("/saml/acsUrl").and_then(Value::as_str).unwrap_or_default()),
        ));
        say(&paint(st, DIM, &format!("    our metadata: {}", v.pointer("/saml/metadataUrl").and_then(Value::as_str).unwrap_or_default())));
    } else {
        say(&paint(st, DIM, &format!("    callback (redirect URI): {}", s(v, "callback"))));
    }
    say(&paint(st, DIM, &format!("    sign-in link: {}   SCIM: {}", s(v, "signIn"), s(v, "scimUrl"))));
}

/// `wisp team sso …` and `wisp team scim …`.
pub async fn run(c: &Client, op: &str, o: &Opts) -> Result<Value> {
    let st = crate::cli::style();
    let word = |i: usize| o.words.get(i).cloned().unwrap_or_default();
    let team = word(1);
    if team.is_empty() {
        return Err(CliError::usage(USAGE));
    }
    let hub = |args: Value| async move { c.cmd("grid-client.hub", args).await };
    Ok(match (op, word(2).as_str()) {
        ("sso", "" | "show") => {
            let v = hub(json!({ "op": "sso", "team": team })).await?;
            print_sso(&v, &st);
            v
        }
        ("sso", "set") => {
            let file = o.words.get(3).or(o.files.first()).ok_or_else(|| CliError::usage("wisp team sso <team> set FILE"))?;
            let text = std::fs::read_to_string(file).map_err(|e| CliError::said(format!("{file}: {e}")))?;
            let secret = if wants_secret(&text) { Some(crate::secret_cli::value("client secret")?) } else { None };
            let settings = settings_of(&text, secret).map_err(|e| CliError::said(format!("{file}: {e}")))?;
            let v = c.cmd("grid-client.hubSsoSet", json!({ "team": team, "settings": settings })).await?;
            say(&format!("  {} {team}'s sign-in is set", paint(&st, GREEN, "✓")));
            print_sso(&v, &st);
            v
        }
        ("sso", "off") => {
            hub(json!({ "op": "sso-off", "team": team })).await?;
            say(&format!("  {} {team} signs in the grid's ways again", paint(&st, GREEN, "✓")));
            Value::Null
        }
        ("scim", "token") => {
            let v = c.cmd("grid-client.hubScimToken", json!({ "team": team })).await?;
            say(&format!("  {} a SCIM token for {team}'s identity provider, shown once:", paint(&st, GREEN, "✓")));
            say(&format!("    {}", paint(&st, BOLD, s(&v, "token"))));
            say(&paint(&st, DIM, &format!("    SCIM base URL: {}   (turn SCIM on: \"scim\": true in its sign-in)", s(&v, "url"))));
            v
        }
        ("scim", "" | "tokens") => {
            let v = hub(json!({ "op": "scim-tokens", "team": team })).await?;
            say(&paint(&st, DIM, &format!("  SCIM base URL: {}", s(&v, "url"))));
            for t in v["tokens"].as_array().into_iter().flatten() {
                say(&format!("  {}  …{}  by {}", s(t, "id"), s(t, "hint"), s(t, "createdBy")));
            }
            v
        }
        ("scim", "revoke") => {
            hub(json!({ "op": "scim-revoke", "team": team, "id": word(3) })).await?;
            say(&format!("  {} SCIM token revoked", paint(&st, GREEN, "✓")));
            Value::Null
        }
        _ => return Err(CliError::usage(USAGE)),
    })
}

/// `wisp team sso|scim|audit …`, its answer printed as JSON too with `--json`.
pub async fn team(c: &Client, o: &Opts) -> Result<i32> {
    let op = o.words.first().cloned().unwrap_or_default();
    if op == "audit" {
        let team = o.words.get(1).cloned().ok_or_else(|| CliError::usage("wisp team audit <team> [action] [--since 7d]"))?;
        return audit(c, &team, o.words.get(2..).unwrap_or_default(), o).await;
    }
    let out = run(c, &op, o).await?;
    if o.json {
        say(&out.to_string());
    }
    Ok(0)
}

/// The audit log's lines, one each: when, what, who, about what.
fn print_audit(v: &Value, st: &wisp_cli_core::Style) {
    let rows = v["entries"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        say(&paint(st, DIM, "  nothing in that window"));
    }
    for r in &rows {
        let meta = if r["meta"].is_null() { String::new() } else { r["meta"].to_string() };
        say(&format!("  {}  {:<26} {:<16} {}", paint(st, DIM, s(r, "at")), s(r, "action"), r["actor"].as_str().unwrap_or("·"), meta));
    }
    if rows.len() >= 100 {
        say(&paint(st, DIM, "  older: --since, or the API's before= (the grid's /api/admin/audit)"));
    }
}

/// `wisp cloud audit …` (`team` empty) or `wisp team audit <team> …`; `rest` the words after.
pub async fn audit(c: &Client, team: &str, rest: &[String], o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    let action = rest.first().cloned().unwrap_or_default();
    let since = o.since.clone().unwrap_or_else(|| "7d".to_owned());
    let v = c.cmd("grid-client.gridAudit", json!({ "team": team, "action": action, "since": since })).await?;
    if o.json {
        say(&v.to_string());
    } else {
        print_audit(&v, &st);
    }
    Ok(0)
}

/// `wisp cloud users [disable|enable|signout HANDLE]`.
pub async fn users(c: &Client, o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    let word = |i: usize| o.words.get(i).cloned().unwrap_or_default();
    let out = match word(1).as_str() {
        "" | "list" | "ls" => {
            let v = c.cmd("grid-client.gridUsers", json!({})).await?;
            for u in v["users"].as_array().into_iter().flatten() {
                let ways: Vec<&str> = u["ways"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                say(&format!(
                    "  {:<24} {:<30} {:<22} {}  {} sessions, {} devices",
                    s(u, "handle"),
                    s(u, "email"),
                    ways.join(" "),
                    if u["disabled"] == true { paint(&st, YELLOW, "off") } else { "on".to_owned() },
                    u["sessions"],
                    u["devices"]
                ));
            }
            v
        }
        op @ ("disable" | "enable" | "signout") => {
            let handle = word(2);
            if handle.is_empty() {
                return Err(CliError::usage(format!("wisp cloud users {op} <handle>")));
            }
            let v = c.cmd("grid-client.gridUserSet", json!({ "op": op, "handle": handle })).await?;
            let what = match op {
                "disable" => "is turned off and signed out everywhere",
                "enable" => "is turned back on (they sign in again)",
                _ => "is signed out everywhere",
            };
            say(&format!("  {} {handle} {what}", paint(&st, GREEN, "✓")));
            v
        }
        _ => return Err(CliError::usage("wisp cloud users [disable|enable|signout <handle>]   (the grid's admins)")),
    };
    if o.json {
        say(&out.to_string());
    }
    Ok(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_files_settings_take_the_piped_secret() {
        let file = r#"{ "sso": { "issuer": "https://acme.okta.com", "clientId": "0oa", "clientSecret": "-" } }"#;
        assert!(wants_secret(file));
        let v = settings_of(file, Some(" s3cret\n".into())).unwrap();
        assert_eq!((v["issuer"].as_str(), v["clientSecret"].as_str()), (Some("https://acme.okta.com"), Some("s3cret")));
        let bare = settings_of(r#"{ "issuer": "https://x.y", "clientId": "c", "clientSecret": "inline" }"#, None).unwrap();
        assert_eq!(bare["clientSecret"], "inline");
        assert!(!wants_secret(r#"{ "clientSecret": "inline" }"#));
        assert!(settings_of("[1]", None).is_err());
        assert!(settings_of("nope", None).is_err());
    }
}
