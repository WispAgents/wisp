//! `wisp sandbox dest …` (ADR-0192 §7): where sandboxes run on the user's own accounts, from the command line as from
//! Settings → Sandboxes. A destination's keys never go on the command line, where the shell's history would keep them:
//! they're typed at a prompt that doesn't echo, or piped in (`KEY=value` lines, or the one key's value alone).

use std::collections::BTreeMap;
use std::io::{IsTerminal as _, Read as _};

use serde_json::{Map, Value, json};
use wisp_cli_core::term::{DIM, GREEN, RED, YELLOW, paint};

use crate::client::{CliError, Client, Result};
use crate::code::Opts;
use crate::scripted::say;

pub const USAGE: &str = "wisp sandbox dest ls | providers | add NAME PROVIDER [key=value…] | setup|refresh|test NAME | default NAME|grid|- | rm NAME [--yes: its sandboxes too] [--prune: what its setup made too]";

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// `key=value` words as a destination's config: numbers and booleans as such, the rest as text.
pub fn config_of(words: &[String]) -> std::result::Result<Map<String, Value>, String> {
    let mut m = Map::new();
    for w in words {
        let (k, v) = w.split_once('=').ok_or_else(|| format!("{w}: a setting is key=value (region=eu-west-1)"))?;
        if k.is_empty() {
            return Err(format!("{w}: a setting is key=value (region=eu-west-1)"));
        }
        let val = match v {
            "true" => json!(true),
            "false" => json!(false),
            _ => v.parse::<i64>().map_or_else(|_| json!(v), |n| json!(n)),
        };
        m.insert(k.to_owned(), val);
    }
    Ok(m)
}

/// Piped keys: `KEY=value` lines for any of `fields`, or, with one field, the whole input as its value.
pub fn piped_secrets(input: &str, fields: &[String]) -> BTreeMap<String, String> {
    let lines: Vec<(&str, &str)> =
        input.lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| fields.iter().any(|f| f == k.trim())).collect();
    if !lines.is_empty() {
        return lines.into_iter().map(|(k, v)| (k.trim().to_owned(), v.trim_end_matches('\r').to_owned())).collect();
    }
    match fields {
        [one] => {
            let v = input.strip_suffix('\n').map_or(input, |l| l.strip_suffix('\r').unwrap_or(l));
            if v.is_empty() { BTreeMap::new() } else { BTreeMap::from([(one.clone(), v.to_owned())]) }
        }
        _ => BTreeMap::new(),
    }
}

/// `wisp sandbox dest …`; `words` start after `dest`.
pub async fn run(c: &Client, o: &Opts, words: &[String]) -> Result<i32> {
    let verb = words.first().map_or("ls", String::as_str);
    let name = || words.get(1).cloned().ok_or_else(|| CliError::usage(USAGE));
    match verb {
        "ls" | "list" => ls(c, o).await,
        "providers" => providers(c, o).await,
        "add" => add(c, o, words).await,
        "setup" | "refresh" => {
            let n = name()?;
            let id = if verb == "setup" { "sandbox.dest.setup" } else { "sandbox.dest.refresh" };
            Ok(steps(o, &c.cmd(id, json!({ "name": n })).await?))
        }
        "test" => {
            let v = c.cmd("sandbox.dest.test", json!({ "name": name()? })).await?;
            if o.json {
                say(&v.to_string());
                return Ok(0);
            }
            let st = crate::cli::style();
            let status = &v["status"];
            let ready = status["ready"].as_bool().unwrap_or(false);
            let mark = if ready { paint(&st, GREEN, "✓") } else { paint(&st, RED, "✗") };
            say(&format!("  {mark} {}", s(status, "message")));
            if !s(status, "note").is_empty() {
                say(&format!("    {}", paint(&st, DIM, s(status, "note"))));
            }
            Ok(i32::from(!ready))
        }
        "default" => {
            let n = name()?;
            let n = if n == "-" { String::new() } else { n };
            c.cmd("sandbox.default", json!({ "name": n })).await?;
            let st = crate::cli::style();
            say(&format!(
                "  {} new sandboxes run on {}",
                paint(&st, GREEN, "✓"),
                if n.is_empty() { "the grid when signed in, else a ready Docker destination" } else { n.as_str() }
            ));
            Ok(0)
        }
        "rm" | "remove" | "delete" => {
            let n = name()?;
            let v = c.cmd("sandbox.dest.remove", json!({ "name": n, "force": o.yes, "teardown": o.prune })).await?;
            if o.json {
                say(&v.to_string());
            } else {
                say(&format!("  {} {n} removed", paint(&crate::cli::style(), GREEN, "✓")));
            }
            Ok(0)
        }
        other => Err(CliError::usage(format!("wisp sandbox dest {other}: {USAGE}"))),
    }
}

async fn ls(c: &Client, o: &Opts) -> Result<i32> {
    let v = c.cmd("sandbox.dest.list", json!({})).await?;
    if o.json {
        say(&v.to_string());
        return Ok(0);
    }
    let st = crate::cli::style();
    if v["on"] != json!(true) {
        say(&format!("  {} sandboxes on your own accounts are off: wisp settings set sandbox.byoc true", paint(&st, YELLOW, "!")));
    }
    let list = v["destinations"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        say("  no destinations: wisp sandbox dest providers, then wisp sandbox dest add NAME PROVIDER");
    }
    for d in &list {
        let mark = if d["default"] == json!(true) { paint(&st, GREEN, "●") } else { " ".to_owned() };
        let state = if d["missing"] == json!(true) {
            paint(&st, RED, "its provider is off")
        } else if d["bootstrappedAt"].is_null() {
            paint(&st, YELLOW, "not set up: wisp sandbox dest setup")
        } else {
            paint(&st, DIM, &format!("{} of {} running", d["active"], d["maxSandboxes"]))
        };
        say(&format!("  {mark} {:<20} {:<26} {state}", s(d, "name"), s(d, "label")));
    }
    Ok(0)
}

async fn providers(c: &Client, o: &Opts) -> Result<i32> {
    let v = c.cmd("sandbox.providers", json!({})).await?;
    if o.json {
        say(&v.to_string());
        return Ok(0);
    }
    let st = crate::cli::style();
    for p in v["providers"].as_array().into_iter().flatten() {
        let found = p["detected"]["found"].as_str().map(|f| paint(&st, GREEN, &format!("found: {f}"))).unwrap_or_default();
        say(&format!("  {:<12} {:<28} {found}", s(p, "id"), s(p, "label")));
        let fields: Vec<String> = p["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let k = s(f, "key");
                if f["secret"] == json!(true) { format!("{k} (asked)") } else { format!("{k}=…") }
            })
            .collect();
        if !fields.is_empty() {
            say(&format!("  {:<12} {}", "", paint(&st, DIM, &fields.join("  "))));
        }
    }
    Ok(0)
}

async fn add(c: &Client, o: &Opts, words: &[String]) -> Result<i32> {
    let (Some(name), Some(provider)) = (words.get(1), words.get(2)) else { return Err(CliError::usage(USAGE)) };
    let list = c.cmd("sandbox.providers", json!({})).await?;
    let prov = list["providers"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|x| s(x, "id") == provider)
        .cloned()
        .ok_or_else(|| CliError::usage(format!("{provider} isn't a provider here: wisp sandbox dest providers")))?;
    let secret_fields: Vec<(String, bool)> = prov["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["secret"] == json!(true))
        .map(|f| (s(f, "key").to_owned(), f["optional"] == json!(true)))
        .collect();
    let mut config = config_of(words.get(3..).unwrap_or_default()).map_err(CliError::usage)?;
    if let Some((k, _)) = secret_fields.iter().find(|(k, _)| config.contains_key(k)) {
        return Err(CliError::usage(format!(
            "{k} is a key: it's never typed on the command line (it would stay in your shell's history). Leave it out: it's asked, or piped in."
        )));
    }
    // what it found here already (a profile, a project), under what the user typed
    if let Some(found) = prov["detected"]["config"].as_object() {
        for (k, v) in found {
            config.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    let keys: Vec<String> = secret_fields.iter().map(|(k, _)| k.clone()).collect();
    let secrets = if keys.is_empty() {
        BTreeMap::new()
    } else if std::io::stdin().is_terminal() {
        let mut m = BTreeMap::new();
        for (k, optional) in &secret_fields {
            let v = crate::secret_cli::value(&format!("{k}{}", if *optional { " (optional)" } else { "" }))?;
            if !v.is_empty() {
                m.insert(k.clone(), v);
            }
        }
        m
    } else {
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input)?;
        piped_secrets(&input, &keys)
    };
    c.cmd("sandbox.dest.add", json!({ "name": name, "provider": provider, "config": config, "secrets": secrets })).await?;
    let st = crate::cli::style();
    say(&format!("  {} {name} saved ({}): wisp sandbox dest setup {name}", paint(&st, GREEN, "✓"), s(&prov, "label")));
    if o.yes {
        return Ok(steps(o, &c.cmd("sandbox.dest.setup", json!({ "name": name })).await?));
    }
    Ok(0)
}

/// A setup's steps as they went.
fn steps(o: &Opts, v: &Value) -> i32 {
    if o.json {
        say(&v.to_string());
        return 0;
    }
    let st = crate::cli::style();
    let mut failed = false;
    for x in v["steps"].as_array().into_iter().flatten() {
        let mark = match s(x, "state") {
            "done" => paint(&st, GREEN, "✓"),
            "failed" => {
                failed = true;
                paint(&st, RED, "✗")
            }
            "skipped" => paint(&st, DIM, "–"),
            _ => paint(&st, YELLOW, "◌"),
        };
        let detail = x.get("detail").and_then(Value::as_str).map(|d| paint(&st, DIM, &format!("  {d}"))).unwrap_or_default();
        say(&format!("  {mark} {}{detail}", s(x, "label")));
    }
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn settings_are_typed_and_keys_are_read_from_a_pipe() {
        let m = config_of(&["region=eu-west-1".into(), "max_sandboxes=3".into(), "private=true".into()]).unwrap();
        assert_eq!(Value::Object(m), json!({ "region": "eu-west-1", "max_sandboxes": 3, "private": true }));
        assert!(config_of(&["region".into()]).is_err() && config_of(&["=x".into()]).is_err());
        let two = ["access_key_id".to_owned(), "secret_access_key".to_owned()];
        let p = piped_secrets("access_key_id=AKIA1\nsecret_access_key=s3=cr=t\nother=x\n", &two);
        assert_eq!(p.get("secret_access_key").map(String::as_str), Some("s3=cr=t"), "only the first = splits");
        assert_eq!(p.len(), 2, "a line for no field is left out");
        let one = ["api_token".to_owned()];
        assert_eq!(piped_secrets("tok-123\n", &one).get("api_token").map(String::as_str), Some("tok-123"));
        assert!(piped_secrets("", &one).is_empty() && piped_secrets("x\n", &two).is_empty());
    }
}
