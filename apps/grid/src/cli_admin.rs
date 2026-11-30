//! The operator's sign-in and offboarding commands on the grid's server (ADR-0152):
//!
//! - `wisp-grid auth show [--data DIR]`: grid.json's `auth` (an inline secret shown as `***`);
//! - `wisp-grid auth check FILE [--data DIR]`: whether FILE's `auth` (the section, or a grid.json holding it) would
//!   load: its providers, their secrets, `signup`, `allow`, `admins`, `teamSso`;
//! - `wisp-grid auth apply FILE [--data DIR]`: the same check, then grid.json's `auth` replaced (the rest kept) and the
//!   running grid told to reload it (SIGHUP to the pid in `<data>/wisp-grid.pid`; `systemctl reload wisp-grid` does
//!   the same): in force at once, no restart, and the sweep signs out whoever `allow` now leaves out;
//! - `wisp-grid user list | disable | enable | signout HANDLE [--data DIR]`: people, and taking their way in away
//!   (`offboard.rs`). It writes grid.db, which the running grid reads at every request: nothing to reload.
//! - `wisp-grid audit [--since 7d] [--action team.] [--user H] [--team T] [--limit N] [--json]`: the audit log
//!   (`audit_log.rs`, ADR-0153), newest first; `--json` as JSON Lines.
//! - `wisp-grid backup [--out FILE]`: a consistent copy of grid.db while the grid runs (SQLite's `VACUUM INTO`), 0600,
//!   in `<data>/backups` unless `--out` says; the master key is backed up apart (it decrypts every sealed secret).
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::config::{LoadOptions, load};
use crate::error::{GridError, Result};

/// The running grid's pid, written by `serve`.
pub fn pid_file(data: &Path) -> PathBuf {
    data.join("wisp-grid.pid")
}

fn data_cfg(data: Option<PathBuf>) -> Result<crate::config::GridConfig> {
    load(LoadOptions { data_dir: data, ..LoadOptions::default() })
}

/// FILE's `auth`: the section itself, or a grid.json holding one.
fn auth_of(file: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(file).map_err(|e| GridError::Config(format!("Can't read {}: {e}", file.display())))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| GridError::Config(format!("{} isn't JSON: {e}", file.display())))?;
    Ok(v.get("auth").cloned().unwrap_or(v))
}

/// grid.json as written, with its `auth` swapped for `auth`, checked as the grid would load it (secrets read).
fn with_auth(cfg_file: &Path, data: &Path, auth: &Value) -> Result<(Value, crate::config::GridConfig)> {
    let mut written: Value = match std::fs::read_to_string(cfg_file) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| GridError::Config(format!("grid.json isn't JSON: {e}")))?,
        Err(_) => json!({}),
    };
    written["auth"] = auth.clone();
    let dir = std::env::temp_dir().join(format!("wisp-grid-auth-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    // the probe may hold an inline client secret: nobody else on the machine reads it, even for a moment
    crate::db::private(&dir, &[])?;
    let probe = dir.join("grid.json");
    // a relative secret file is the data folder's, as in the real one
    let mut abs = written.clone();
    if let Some(ps) = abs.pointer_mut("/auth/providers").and_then(Value::as_object_mut) {
        for p in ps.values_mut() {
            if let Some(f) = p.get("clientSecretFile").and_then(Value::as_str).filter(|f| !Path::new(f).is_absolute()) {
                p["clientSecretFile"] = json!(data.join(f).display().to_string());
            }
        }
    }
    std::fs::write(&probe, abs.to_string())?;
    let checked = load(LoadOptions { data_dir: Some(dir.clone()), ..LoadOptions::default() });
    let _ = std::fs::remove_dir_all(&dir);
    Ok((written, checked?))
}

fn summary(cfg: &crate::config::GridConfig) -> String {
    let a = &cfg.auth;
    let allow = &a.allow;
    format!(
        "  sign-in: {}\n  signup: {} · allow: {} emails, {} domains, {} GitHub orgs, {} accounts, {} teams · admins: {} · teams' own sign-in: {}\n",
        if a.providers.is_empty() { "none".to_owned() } else { a.providers.keys().cloned().collect::<Vec<_>>().join(", ") },
        a.signup,
        allow.emails.len(),
        allow.domains.len(),
        allow.github_orgs.len(),
        allow.accounts.len(),
        allow.teams.len(),
        a.admins.len(),
        if a.team_sso { "on" } else { "off" }
    )
}

/// `wisp-grid auth show|check|apply`: what it says, or why not.
pub fn auth(args: &[String], data: Option<PathBuf>) -> Result<String> {
    let cfg = data_cfg(data)?;
    match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("show") | None, _) => {
            let mut a = serde_json::to_value(&cfg.file_cfg.auth)?;
            let written: Value = std::fs::read_to_string(&cfg.file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if let Some(ps) = a.pointer_mut("/providers").and_then(Value::as_object_mut) {
                for (id, p) in ps.iter_mut() {
                    // a secret written inline is never printed; a file or an env var is said as written
                    if written.pointer(&format!("/auth/providers/{id}/clientSecret")).is_some() {
                        p["clientSecret"] = json!("***");
                    } else if let Some(o) = p.as_object_mut() {
                        o.remove("clientSecret");
                    }
                }
            }
            Ok(format!("{}\n", serde_json::to_string_pretty(&json!({ "auth": a }))?))
        }
        (Some("check"), Some(file)) => {
            let (_, checked) = with_auth(&cfg.file, &cfg.data_dir, &auth_of(Path::new(file))?)?;
            Ok(format!("  ✓ {file} loads\n{}", summary(&checked)))
        }
        (Some("apply"), Some(file)) => {
            let (written, checked) = with_auth(&cfg.file, &cfg.data_dir, &auth_of(Path::new(file))?)?;
            let tmp = cfg.file.with_extension("json.new");
            std::fs::write(&tmp, format!("{}\n", serde_json::to_string_pretty(&written)?))?;
            crate::db::private(&cfg.data_dir, &[&tmp])?;
            std::fs::rename(&tmp, &cfg.file)?;
            let told = reload(&cfg.data_dir);
            Ok(format!("  ✓ grid.json's auth replaced\n{}  {told}\n", summary(&checked)))
        }
        _ => Err(GridError::Config("wisp-grid auth show | check FILE | apply FILE [--data DIR]".into())),
    }
}

/// SIGHUP to the running grid: what happened, in words.
fn reload(data: &Path) -> String {
    let Some(pid) = std::fs::read_to_string(pid_file(data)).ok().and_then(|p| p.trim().parse::<u32>().ok()) else {
        return "no grid is running here (no wisp-grid.pid): it reads the new settings when it starts".into();
    };
    match std::process::Command::new("kill").args(["-HUP", &pid.to_string()]).status() {
        Ok(s) if s.success() => format!("the running grid (pid {pid}) reloads them now: journalctl -u wisp-grid says how it went"),
        _ => format!("couldn't reach the grid (pid {pid}): systemctl reload wisp-grid"),
    }
}

/// `wisp-grid user list | disable | enable | signout HANDLE`.
pub fn user(args: &[String], data: Option<PathBuf>) -> Result<String> {
    let cfg = data_cfg(data)?;
    let clock = crate::clock::system();
    let db = crate::db::Db::open(&cfg.data_dir, clock.now_ms())?;
    let now = clock.now_ms();
    let by = "operator";
    let said = |what: &str, o: &crate::offboard::Out| {
        format!("  ✓ {what}: {} sessions, {} devices, {} API keys taken away\n", o.sessions, o.devices, o.keys)
    };
    match (args.get(1).map(String::as_str), args.get(2).map(String::as_str)) {
        (Some("list") | None, _) => {
            use std::fmt::Write as _;
            let mut out = String::new();
            for u in crate::offboard::list(&db)? {
                let s = |k: &str| u[k].as_str().unwrap_or_default().to_owned();
                let ways: Vec<&str> = u["ways"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let _ = writeln!(
                    out,
                    "  {:<24} {:<32} {:<26} {}{}",
                    s("handle"),
                    s("email"),
                    ways.join(" "),
                    if u["disabled"] == true { "off" } else { "on" },
                    if s("managedBy").is_empty() { String::new() } else { format!(" · {}'s", s("managedBy")) }
                );
            }
            Ok(out)
        }
        (Some("disable"), Some(h)) => Ok(said(&format!("{h} turned off"), &crate::offboard::disable(&db, h, by, now)?.1)),
        (Some("signout"), Some(h)) => Ok(said(&format!("{h} signed out"), &crate::offboard::sign_out(&db, h, by, now)?.1)),
        (Some("enable"), Some(h)) => {
            crate::offboard::enable(&db, h, by, now)?;
            Ok(format!("  ✓ {h} turned back on: they sign in again\n"))
        }
        _ => Err(GridError::Config("wisp-grid user list | disable HANDLE | enable HANDLE | signout HANDLE [--data DIR]".into())),
    }
}

/// `wisp-grid audit …`.
pub fn audit(args: &[String], data: Option<PathBuf>) -> Result<String> {
    use std::fmt::Write as _;
    let cfg = data_cfg(data)?;
    let clock = crate::clock::system();
    let db = crate::db::Db::open(&cfg.data_dir, clock.now_ms())?;
    let mut q = crate::audit_log::Query::of(|k| super::flag(args, &format!("--{k}")), clock.now_ms())?;
    if let Some(t) = super::flag(args, "--team") {
        let id: Option<String> = db.with(|c| {
            use rusqlite::OptionalExtension as _;
            c.query_row("SELECT id FROM teams WHERE slug = ?1", [&t], |r| r.get(0)).optional()
        })?;
        q.team = Some((t.clone(), id.unwrap_or_default()));
    }
    let rows = crate::audit_log::read(&db, &q)?;
    if args.iter().any(|a| a == "--json") {
        return Ok(crate::audit_log::jsonl(&rows));
    }
    let mut out = String::new();
    for r in &rows {
        let meta = if r["meta"].is_null() { String::new() } else { r["meta"].to_string() };
        let _ = writeln!(
            out,
            "  {}  {:<28} {:<20} {meta}",
            r["at"].as_str().unwrap_or_default(),
            r["action"].as_str().unwrap_or_default(),
            r["actor"].as_str().unwrap_or("·")
        );
    }
    Ok(out)
}

/// `wisp-grid backup [--out FILE]`: where the copy is, and what else to keep.
pub fn backup(args: &[String], data: Option<PathBuf>) -> Result<String> {
    let cfg = data_cfg(data)?;
    let clock = crate::clock::system();
    let db = crate::db::Db::open(&cfg.data_dir, clock.now_ms())?;
    let file = if let Some(f) = super::flag(args, "--out") {
        PathBuf::from(f)
    } else {
        let dir = crate::db::backups_dir(&cfg.data_dir);
        std::fs::create_dir_all(&dir)?;
        crate::db::private(&dir, &[])?;
        let at = crate::mail::iso_of(clock.now_ms()).replace([':', '.'], "-");
        dir.join(format!("grid-{at}.db"))
    };
    db.backup(&file)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
    }
    let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or_default();
    Ok(format!(
        "  ✓ grid.db copied to {} ({} KB)\n  also keep, apart from it: {} (decrypts every sealed secret) and {}\n",
        file.display(),
        size / 1024,
        crate::secrets::master_file(&cfg.data_dir).display(),
        cfg.file.display()
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn auth_apply_checks_then_replaces_only_auth() {
        let dir = std::env::temp_dir().join(format!("wisp-grid-cli-auth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("secrets")).unwrap();
        std::fs::write(dir.join("grid.json"), json!({ "domain": "grid.example.com", "scheme": "https", "name": "Acme Grid" }).to_string())
            .unwrap();
        std::fs::write(dir.join("secrets/okta"), "s3cret\n").unwrap();
        let data = Some(dir.clone());
        let a = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // a provider whose secret file is missing doesn't load, and nothing is written
        let bad = dir.join("bad.json");
        std::fs::write(&bad, json!({ "providers": { "oidc:okta": { "clientId": "x", "issuer": "https://acme.okta.com", "clientSecretFile": "secrets/nope" } } }).to_string()).unwrap();
        assert!(auth(&a(&["auth", "apply", bad.to_str().unwrap()]), data.clone()).is_err());
        let good = dir.join("auth.json");
        let section = json!({ "auth": { "providers": { "oidc:okta": { "clientId": "x", "issuer": "https://acme.okta.com", "clientSecretFile": "secrets/okta" } },
            "signup": "closed", "allow": { "domains": ["acme.com"] }, "admins": ["okta-admin"], "teamSso": true } });
        std::fs::write(&good, section.to_string()).unwrap();
        let said = auth(&a(&["auth", "check", good.to_str().unwrap()]), data.clone()).unwrap();
        assert!(said.contains("oidc:okta") && said.contains("1 domains") && said.contains("own sign-in: on"), "{said}");
        let said = auth(&a(&["auth", "apply", good.to_str().unwrap()]), data.clone()).unwrap();
        assert!(said.contains("no grid is running here"), "{said}");
        let now: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("grid.json")).unwrap()).unwrap();
        assert_eq!(now["name"], "Acme Grid", "the rest of grid.json is kept");
        assert_eq!(now["auth"]["signup"], "closed");
        let shown = auth(&a(&["auth", "show"]), data).unwrap();
        assert!(shown.contains("secrets/okta") && !shown.contains("s3cret"), "{shown}");
    }

    #[test]
    fn backup_copies_the_db_privately_and_audit_reads_what_happened() {
        let dir = std::env::temp_dir().join(format!("wisp-grid-cli-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data = Some(dir.clone());
        let a = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        {
            let clock = crate::clock::system();
            let db = std::sync::Arc::new(crate::db::Db::open(&dir, clock.now_ms()).unwrap());
            let acc = crate::accounts::Accounts { db: db.clone(), clock: clock.clone(), telemetry: None };
            let ada = acc.dev_user("ada").unwrap();
            crate::teams::Teams::new(db, clock).create(&ada, "acme", "").unwrap();
        }
        let out = dir.join("copy.db");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            // an older grid's folder and database were readable by anyone on the machine: opening makes them private
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::set_permissions(dir.join("grid.db"), std::fs::Permissions::from_mode(0o644)).unwrap();
            drop(crate::db::Db::open(&dir, 1).unwrap());
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(dir.join("grid.db")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let said = backup(&a(&["backup", "--out", out.to_str().unwrap()]), data.clone()).unwrap();
        assert!(said.contains("master.json"), "{said}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(&out).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // the copy is a grid.db that opens
        let n: i64 = rusqlite::Connection::open(&out).unwrap().query_row("SELECT count(*) FROM teams", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let text = audit(&a(&["audit", "--action", "team."]), data.clone()).unwrap();
        assert!(text.contains("team.create") && text.contains("ada"), "{text}");
        let lines = audit(&a(&["audit", "--team", "acme", "--json"]), data).unwrap();
        assert!(lines.lines().count() >= 2 && lines.lines().all(|l| serde_json::from_str::<Value>(l).is_ok()), "{lines}");
    }
}
