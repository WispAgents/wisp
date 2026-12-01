//! Sharing from the terminal (ADR-0027 "Sharing in practice"):
//!
//! - `wisp share <id> [--level spec|report|full] [--to file|gist] [--out x.wisp-task] [--yes]`: the
//!   preview first (what goes, every redaction), then the signed bundle, to a file or a secret gist (`gh`).
//!   `--to link` and `--to <peer>` need wisp Grid's client, not in this build yet: they say so.
//! - `wisp open <file|url|gist:<id>> [--run | --their-setup | --import | --compare]`: who signed it, what
//!   it needs, then run it on your code (names resolved in your formula), rerun it with their setup (the
//!   shared snapshot), import it read-only (`full`), or both runs side by side.
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wisp_cli_core::term::{BOLD, DIM, GREEN, RED, YELLOW, paint};

use crate::client::{CliError, Client, Result};
use crate::code::Opts;
use crate::scripted::say;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn tty() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn ask(q: &str) -> String {
    let mut o = std::io::stdout().lock();
    let _ = write!(o, "{q}");
    let _ = o.flush();
    let mut l = String::new();
    let _ = std::io::stdin().read_line(&mut l);
    l.trim().to_owned()
}

/// `wisp share <id>`'s task, `--level` and `--to`; a missing id or a value neither takes is the command line, a usage
/// error (exit 2; they exited 1, a refusal's code).
fn share_flags(o: &Opts) -> Result<(&str, String, String)> {
    let Some(id) = o.words.first() else { return Err(CliError::usage("wisp share <id> [--level spec|report|full] [--to file|gist]")) };
    let level = o.level.clone().unwrap_or_else(|| "spec".into());
    if !["spec", "report", "full"].contains(&level.as_str()) {
        return Err(CliError::usage(format!("--level {level}: spec, report or full")));
    }
    let to = o.to.clone().map_or_else(|| "file".into(), |t| if t == "link" { "cloud".to_owned() } else { t });
    if !["file", "gist", "cloud", "wisp-cloud"].contains(&to.as_str()) {
        return Err(CliError::usage(format!("--to {to}: cloud, file or gist")));
    }
    // who may open it and for how long are a link's: a file or a gist ignored them unchecked (QA round 30)
    let cloud_only = [
        ("--access", o.access.is_some()),
        ("--expires", o.expires.is_some()),
        ("--publish", o.publish),
        ("--password", o.password.is_some()),
    ];
    if let Some((k, _)) = cloud_only.iter().find(|(_, set)| *set).filter(|_| !to.contains("cloud")) {
        return Err(CliError::usage(format!("{k} is for a link (--to cloud), not --to {to}")));
    }
    Ok((id, level, to))
}

/// `wisp share <id>`.
pub async fn share(c: &Client, o: &Opts, cwd: &Path) -> Result<i32> {
    let st = crate::cli::style();
    let (id, level, to) = share_flags(o)?;
    // wisp Cloud: say how to sign in before anything (nothing is uploaded until it's ready)
    if to.contains("cloud") && !crate::cloud_cli::ready(c).await? {
        return Ok(1);
    }
    let args = json!({ "id": id, "level": level });
    let p = c.cmd("share.preview", args.clone()).await?;
    // `--json`: the preview whole, as one document (its refusal said so; the text went to stdout): with `--yes` it is
    // then shared, without it nothing is (QA 2026-11-30)
    if o.json {
        say(&serde_json::to_string_pretty(&p).unwrap_or_default());
        if !o.yes {
            eprintln!("  ◌ a preview: nothing shared (--yes shares it)");
            return Ok(0);
        }
    }
    let b = &p["bundle"];
    if !o.json {
        say(&format!("{} {}  {}", paint(&st, BOLD, "Share"), s(b, "title"), paint(&st, DIM, &format!("({level})"))));
        let what = match level.as_str() {
            "spec" => "the ask and the setup it ran with; nothing of its output",
            "report" => "the ask, the setup, its answers and the files it changed",
            _ => "the ask, the setup and its whole history, transcript included",
        };
        say(&format!("  sends {what}"));
        let reds = p["redactions"].as_array().cloned().unwrap_or_default();
        if reds.is_empty() {
            say(&format!("  {} nothing to redact", paint(&st, GREEN, "✓")));
        } else {
            say(&format!("  {} taken out before it leaves:", paint(&st, YELLOW, "!")));
            for r in reds.iter().take(30) {
                say(&format!(
                    "    {:<6} {}  {} → {}",
                    s(r, "kind"),
                    paint(&st, DIM, s(r, "at")),
                    s(r, "was"),
                    paint(&st, GREEN, s(r, "now"))
                ));
            }
            if reds.len() > 30 {
                say(&format!("    … and {} more", reds.len() - 30));
            }
        }
    }
    if !o.yes {
        if !tty() {
            // where it was typed, not what wisp said: a usage error, as `wisp tui` in a pipe is
            eprintln!("  ✗ not a terminal: share with --yes once you've read the preview (--json shows it whole)");
            return Ok(crate::cli::USAGE_EXIT);
        }
        if !matches!(ask("\n  Share it? [y/N] ").as_str(), "y" | "Y" | "yes") {
            say("  nothing shared");
            return Ok(1);
        }
    }
    if to.contains("cloud") {
        let mut send = crate::cloud_cli::send_args(o)?;
        send["kind"] = json!("task");
        send["id"] = json!(id);
        send["level"] = json!(level);
        let link = c.cmd("share.send", send).await?;
        // `--json`: stdout holds the preview alone (the line after it broke the document; QA round 30)
        if o.json {
            eprintln!("  ✓ {}", s(&link, "url"));
        } else {
            crate::cloud_cli::said_shared(&link);
        }
        return Ok(0);
    }
    let bundle = c.cmd("share.bundle", args).await?;
    let text = serde_json::to_string_pretty(&bundle).unwrap_or_default() + "\n";
    let file = o
        .out
        .clone()
        .map_or_else(|| cwd.join(format!("{}.{}", wisp_share_core::slug(s(&bundle, "title")), wisp_share_api::EXTENSION)), PathBuf::from);
    std::fs::write(&file, &text)?;
    if to == "gist" {
        let out = tokio::process::Command::new("gh")
            .args(["gist", "create", "--secret"])
            .arg(&file)
            .output()
            .await
            .map_err(|e| CliError::said(format!("gh: {e} (install the GitHub CLI and gh auth login)")))?;
        if !out.status.success() {
            return Err(CliError::said(format!("gh gist create: {}", String::from_utf8_lossy(&out.stderr).trim())));
        }
        done(o, &format!("  {} {}  (secret gist; wisp open it)", paint(&st, GREEN, "✓"), String::from_utf8_lossy(&out.stdout).trim()));
        return Ok(0);
    }
    done(o, &format!("  {} {}  (signed by {})", paint(&st, GREEN, "✓"), file.display(), s(&bundle["from"], "name")));
    Ok(0)
}

/// The closing line: on stderr under `--json`, where stdout is the preview alone.
fn done(o: &Opts, line: &str) {
    if o.json {
        eprintln!("{line}");
    } else {
        say(line);
    }
}

/// A bundle from a file, a URL or `gist:<id>`.
fn read(src: &str, cwd: &Path) -> Result<Value> {
    let (text, _) =
        wisp_resources_core::formula::Source::load(&mut crate::code::Files { cwd: cwd.to_owned() }, src, None).map_err(CliError::said)?;
    serde_json::from_str(&text).map_err(|e| CliError::said(format!("{src}: not a .wisp-task ({e})")))
}

/// The profile the bundle's task ran with, from its snapshot.
fn their_profile(b: &Value) -> Option<Value> {
    let agent = s(&b["spec"], "agent");
    b.pointer("/formula/agents").and_then(Value::as_array).and_then(|a| a.iter().find(|p| s(p, "name") == agent).or_else(|| a.first())).map(
        |p| {
            let mut p = p.clone();
            if let Some(o) = p.as_object_mut() {
                o.remove("name");
            }
            p
        },
    )
}

/// A task from the bundle's spec, on this folder's code; `theirs`: with the sharer's setup.
async fn run(c: &Client, b: &Value, cwd: &Path, theirs: bool) -> Result<String> {
    let spec = &b["spec"];
    let mut a = json!({ "prompt": spec["prompt"], "cwd": cwd.display().to_string(), "lineage": { "sharedFrom": b["id"] }, "title": format!("{} (shared)", s(b, "title")) });
    for k in ["agent", "model", "effort", "mode", "goal", "connectors", "worktree"] {
        if let Some(v) = spec.get(k).filter(|v| !v.is_null() && **v != json!("") && **v != json!([])) {
            a[k] = v.clone();
        }
    }
    if let Some(steps) = spec.get("steps").filter(|s| s.as_array().is_some_and(|a| !a.is_empty())) {
        a["steps"] = steps.clone();
    }
    if theirs {
        if let Some(p) = their_profile(b) {
            a["profile"] = p;
        }
        a["formula"] = b["formula"].clone();
    }
    let made = c.cmd("runtime.create", a).await?;
    Ok(s(&made, "id").to_owned())
}

/// `wisp open <file|url>`.
pub async fn open(c: &Client, o: &Opts, cwd: &Path) -> Result<i32> {
    let Some(src) = o.words.first() else { return Err(CliError::usage("wisp open <file.wisp-task|url|gist:<id>>")) };
    let bundle = read(src, cwd)?;
    open_bundle(c, o, cwd, bundle).await
}

/// A bundle in hand (a file's, or a wisp Cloud link's): who signed it, then what to do with it.
pub async fn open_bundle(c: &Client, o: &Opts, cwd: &Path, bundle: Value) -> Result<i32> {
    let st = crate::cli::style();
    let opened = c.cmd("share.open", json!({ "bundle": bundle })).await?;
    let b = &opened["bundle"];
    let ok = opened["verified"] == json!(true);
    say(&format!(
        "{} {}  {}",
        paint(&st, BOLD, s(b, "title")),
        paint(&st, DIM, &format!("({})", s(&opened, "level"))),
        if ok {
            paint(&st, GREEN, &format!("✓ signed by {} ({})", s(&opened["signer"], "name"), s(&opened, "fingerprint")))
        } else {
            paint(&st, RED, "✗ its signature doesn't match: it was changed after signing")
        }
    ));
    say(&format!("  asks: {}", s(&b["spec"], "prompt").lines().next().unwrap_or("")));
    if let Some(p) = their_profile(b) {
        say(&format!("  ran with: {} {}", s(&b["spec"], "agent"), paint(&st, DIM, &p.to_string())));
    }
    for m in opened["missing"].as_array().into_iter().flatten() {
        say(&format!("  {} needs {} (not here)", paint(&st, YELLOW, "!"), m.as_str().unwrap_or("")));
    }
    if !ok {
        return Ok(1);
    }
    let full = s(&opened, "level") == "full";
    let action = match &o.action {
        Some(a) => a.clone(),
        None if tty() => {
            say("\n  1. Run it on my code (my setup)\n  2. Rerun with their setup\n  3. Compare: both, side by side");
            if full {
                say("  4. Import it read-only");
            }
            match ask("  pick › ").as_str() {
                "1" => "run".into(),
                "2" => "theirs".into(),
                "3" => "compare".into(),
                "4" if full => "import".into(),
                _ => return Ok(0),
            }
        }
        None => return Ok(0),
    };
    match action.as_str() {
        "run" | "theirs" => {
            let id = run(c, b, cwd, action == "theirs").await?;
            say(&format!("  {} {id}  {}", paint(&st, GREEN, "◌"), crate::client::attach_cmd(&id)));
        }
        "compare" => {
            let mine = run(c, b, cwd, false).await?;
            let theirs = run(c, b, cwd, true).await?;
            say(&format!("  {} mine {mine} · theirs {theirs}  (wisp rerun's --wait compares; wisp attach either)", paint(&st, GREEN, "◌")));
        }
        "import" => {
            let made = c.cmd("share.import", json!({ "bundle": bundle })).await?;
            say(&format!("  {} imported read-only: {}  (wisp task history {})", paint(&st, GREEN, "✓"), s(&made, "id"), s(&made, "id")));
        }
        other => return Err(CliError::usage(format!("--{other}: --run, --their-setup, --import or --compare"))),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// cli-r6 L1: `wisp share` with no id, `--level x` or `--to x` is the command line (exit 2), not a refusal (1).
    #[test]
    fn a_share_typed_wrong_is_a_usage_error() {
        let o = |words: &[&str], level: Option<&str>, to: Option<&str>| Opts {
            words: words.iter().map(|w| (*w).to_owned()).collect(),
            level: level.map(str::to_owned),
            to: to.map(str::to_owned),
            ..Opts::default()
        };
        for (opts, said) in [
            (o(&[], None, None), "wisp share <id>"),
            (o(&["t1"], Some("all"), None), "--level all"),
            (o(&["t1"], None, Some("s3")), "--to s3"),
        ] {
            let e = share_flags(&opts).unwrap_err();
            assert_eq!(e.exit_code(), crate::cli::USAGE_EXIT, "{e}");
            assert!(e.to_string().starts_with(said), "{e}");
        }
        let ok = o(&["t1"], Some("report"), Some("link"));
        let (id, level, to) = share_flags(&ok).unwrap();
        assert_eq!((id, level.as_str(), to.as_str()), ("t1", "report", "cloud"));
    }
}
