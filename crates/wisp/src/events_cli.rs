//! `wisp events …` (ADR-0044): the durable event log from the terminal.
//!
//! - `wisp events tail [--type glob] [--subject id] [--since seq] [--limit n] [--follow] [--json]`
//! - `wisp events why <seq>`: what caused it, root first
//! - `wisp events retry <seq>`, `wisp events parked`: what a subscription gave up on
//! - `wisp events ls`: every type wisp emits, durable or not
use serde_json::{Value, json};
use wisp_cli_core::term::{DIM, paint};

use crate::client::{CliError, Client, Result};
use crate::scripted::say;

/// The flags that take a value.
const VALUED: [&str; 4] = ["--type", "--subject", "--since", "--limit"];

/// A flag's value, `--x v` or `--x=v`: the last one given, as every other flag (`--limit=2 --limit 3` read 2; QA
/// round 60).
fn flag<'a>(argv: &'a [String], name: &str) -> Option<&'a str> {
    let eq = format!("{name}=");
    let mut found = None;
    for (i, a) in argv.iter().enumerate() {
        if a == name {
            found = argv.get(i + 1).map(String::as_str);
        } else if let Some(v) = a.strip_prefix(&eq) {
            found = Some(v);
        }
    }
    found
}

/// The verb (`tail` when the line starts with a flag, wherever its word is: `events --limit 1 tail`), and the
/// words after it that aren't a flag's value. A valued flag with no value is said (`--type --json` read `--json` as
/// the type; QA round 60).
fn verb_and_words(rest: &[String]) -> Result<(&str, Vec<&String>)> {
    let (mut verb, mut plain) = (None, Vec::new());
    let mut it = rest.iter().enumerate();
    while let Some((i, a)) = it.next() {
        if VALUED.contains(&a.as_str()) {
            match it.next() {
                Some((_, v)) if !v.starts_with("--") => {}
                _ => return Err(CliError::Usage(format!("{a} needs a value"))),
            }
        } else if a.starts_with('-') {
            // (a first word that's none is said as such: `events foo`)
        } else if verb.is_none() && plain.is_empty() && (i == 0 || matches!(a.as_str(), "tail" | "why" | "retry" | "parked" | "ls")) {
            verb = Some(a.as_str());
        } else {
            plain.push(a);
        }
    }
    Ok((verb.unwrap_or("tail"), plain))
}

/// One event, as a line: `#12  turn.finished  <subject>  <at>` (or its JSON).
pub fn line(v: &Value, json: bool) -> String {
    if json {
        return v.to_string();
    }
    let st = crate::cli::style();
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let seq = v.get("seq").and_then(Value::as_u64).unwrap_or(0);
    let cause = v.get("cause").and_then(Value::as_u64).map(|c| format!("  ← #{c}")).unwrap_or_default();
    format!("#{seq:<6} {:<22} {}{}", s("type"), s("subject"), paint(&st, DIM, &cause))
}

/// The topic for a type glob: `events:*`, `events:<area>.*` or `events:<type>`.
pub fn topic_of(glob: &str) -> std::result::Result<String, String> {
    let t = format!("events:{glob}");
    if glob == "*" || glob.strip_suffix(".*").is_some_and(|a| !a.contains('*')) || !glob.contains('*') {
        Ok(t)
    } else {
        Err(format!("--follow takes *, <area>.* or a type (not {glob})"))
    }
}

/// `wisp events parked`: the deliveries that failed, as lines or `--json`.
async fn parked(c: &Client, json: bool) -> Result<i32> {
    let v = c.cmd("events.parked", json!({})).await?;
    // `--json`: the list as it is (it printed nothing; QA round 59), and an empty one says so
    if json {
        say(&serde_json::to_string_pretty(&v).unwrap_or_default());
        return Ok(0);
    }
    if v.as_array().is_none_or(Vec::is_empty) {
        say("(none)");
    }
    for p in v.as_array().into_iter().flatten() {
        say(&format!(
            "#{:<6} {}/{}  {}",
            p["seq"],
            p["plugin"].as_str().unwrap_or(""),
            p["name"].as_str().unwrap_or(""),
            p["why"].as_str().unwrap_or("")
        ));
    }
    Ok(0)
}

pub async fn run(c: &Client, argv: &[String], json: bool) -> Result<i32> {
    let at = argv.iter().position(|a| a == "events").map_or(0, |i| i + 1);
    let rest = &argv[at.min(argv.len())..];
    // a flag first is `tail`'s (`wisp events --json` was refused, though `wisp events` is `events tail`; QA round 59);
    // the words after the verb, past its flags (`events why --json 1` missed the 1; QA round 56)
    let (verb, plain) = verb_and_words(rest)?;
    let arg1 = plain.first().and_then(|a| a.trim_start_matches('#').parse::<u64>().ok());
    let takes = match verb {
        "why" | "retry" => 1,
        "parked" | "ls" => 0,
        _ => usize::MAX,
    };
    if let Some(extra) = plain.get(takes) {
        return Err(CliError::Usage(format!("wisp events {verb} doesn't take {extra:?}")));
    }
    match verb {
        "tail" => {
            // its options only: a word after it was dropped (`events tail foo` tailed everything; QA round 55)
            if let Some(a) = plain.first() {
                return Err(CliError::Usage(format!("wisp events tail takes --type, --subject, --since, --limit, --follow, not {a}")));
            }
            let ty = flag(rest, "--type").unwrap_or("*");
            // a task as every task verb takes it (`--subject last` matched nothing)
            let subject = match flag(rest, "--subject") {
                Some(s) if s.eq_ignore_ascii_case("last") || crate::args::short_id(s) => Some(crate::scripted::task_id(c, s).await?),
                other => other.map(str::to_owned),
            };
            let subject = subject.as_deref();
            if rest.iter().any(|a| a == "--follow" || a == "-f") {
                let topic = topic_of(ty).map_err(CliError::said)?;
                return crate::attach::events_follow(c, &topic, subject, json).await;
            }
            let mut args = json!({ "type": ty });
            if let Some(s) = subject {
                args["subject"] = json!(s);
            }
            // a cursor wisp can read, or the command line's mistake (`--since abc` listed from the start; QA round 55)
            if let Some(s) = flag(rest, "--since") {
                let n = s
                    .parse::<u64>()
                    .map_err(|_| CliError::Usage(format!("--since {s}: an event number (wisp events tail --json shows them)")))?;
                args["since"] = json!(n);
            }
            if let Some(n) = flag(rest, "--limit").and_then(|s| s.parse::<u32>().ok()) {
                args["limit"] = json!(n);
            }
            let list = c.cmd("events.tail", args).await?;
            for v in list.as_array().into_iter().flatten() {
                say(&line(v, json));
            }
            Ok(0)
        }
        "why" => {
            let seq = arg1.ok_or_else(|| CliError::Usage("wisp events why <seq>: an event number".into()))?;
            let chain = c.cmd("events.why", json!({ "seq": seq })).await?;
            for (i, v) in chain.as_array().into_iter().flatten().enumerate() {
                say(&format!("{}{}", "  ".repeat(i), line(v, json)));
            }
            Ok(0)
        }
        "retry" => {
            let seq = arg1.ok_or_else(|| CliError::Usage("wisp events retry <seq>: an event number".into()))?;
            let v = c.cmd("events.retry", json!({ "seq": seq })).await?;
            say(&format!("  ✓ delivered again to {} subscription(s)", v["delivered"]));
            Ok(0)
        }
        "parked" => parked(c, json).await,
        "ls" => {
            let v = c.cmd("events.ls", json!({})).await?;
            if json {
                say(&v.to_string());
                return Ok(0);
            }
            for e in v.as_array().into_iter().flatten() {
                let d = if e["durable"] == json!(true) { "durable" } else { "" };
                say(&format!("{:<26} {:<8} {}", e["type"].as_str().unwrap_or(""), d, e["plugin"].as_str().unwrap_or("")));
            }
            Ok(0)
        }
        other => Err(CliError::Usage(format!("wisp events {other}: tail, why, retry, parked or ls"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_takes_the_topics_rows_are_on() {
        assert_eq!(topic_of("*").as_deref(), Ok("events:*"));
        assert_eq!(topic_of("pr.*").as_deref(), Ok("events:pr.*"));
        assert_eq!(topic_of("turn.finished").as_deref(), Ok("events:turn.finished"));
        assert!(topic_of("*.finished").is_err());
    }
}
