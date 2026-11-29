//! A team hub's GitHub App token (ADR-0148 §8e), kept fresh on the hub's own box: every half hour (and at start) it asks
//! the grid for its team's token (`GET /api/github/token`, its box secret) and writes it into gh's own `hosts.yml`
//! (0600, never on a command line), then makes gh git's credential helper (`gh auth setup-git`), so
//! `gh`, `gh repo clone` and git all reach the repos the team gave the App. A token lasts GitHub's hour; this renews it
//! twice in that. Off a hub, or a team that hasn't connected GitHub, it does nothing (the hub's `GH_TOKEN` secret, if
//! any, is what gh has).
//!
//! Not `gh auth login --with-token`: it checks a token by asking who it belongs to (`GET /user`), which an App's
//! installation token isn't allowed to, and on a desktop it would go to the system keychain. With a current
//! `config.yml` (`version: "1"`), gh reads the token from `hosts.yml` without asking GitHub (checked with gh 2.88).
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::net;
use crate::state::St;

/// How often a hub renews its token (GitHub's last an hour).
const EVERY: Duration = Duration::from_secs(30 * 60);
/// After a failed ask: soon, then less often (15 s, 30 s, 1 min, … 5 min). The first ask comes as the box starts, before
/// the grid counts it running and takes its secret (401): a woken hub waited 5 minutes for its repos.
const RETRY_FIRST: Duration = Duration::from_secs(15);
const RETRY_MAX: Duration = Duration::from_secs(5 * 60);

/// How long after the `misses`th failed ask in a row (1 = the first).
pub fn retry_after(misses: u32) -> Duration {
    RETRY_FIRST.saturating_mul(1u32 << misses.saturating_sub(1).min(8)).min(RETRY_MAX)
}

/// Whether this wisp is a team's hub box (the grid starts it with `WISP_HUB=1`).
pub fn on_hub(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env("WISP_HUB").as_deref() == Some("1") && env("WISP_SANDBOX").as_deref() != Some("1")
}

/// What one ask came to: the token to give gh, nothing to do (no App, not connected), or try again soon.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Token(String),
    Nothing,
    Again,
}

/// The grid's answer to `GET /api/github/token`.
pub fn asked(status: u16, v: &Value) -> Asked {
    match status {
        200 => v.get("token").and_then(Value::as_str).filter(|t| !t.is_empty()).map_or(Asked::Again, |t| Asked::Token(t.to_owned())),
        403 | 404 => Asked::Nothing,
        _ => Asked::Again,
    }
}

/// gh's config folder, as gh finds it: `$GH_CONFIG_DIR`, `$XDG_CONFIG_HOME/gh`, else `~/.config/gh`.
pub fn gh_config_dir(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    set("GH_CONFIG_DIR").or_else(|| set("XDG_CONFIG_HOME").map(|x| x.join("gh"))).or_else(|| set("HOME").map(|h| h.join(".config/gh")))
}

/// github.com's entry in gh's `hosts.yml` for `token` (gh's older one-account and newer `users` shapes both).
pub fn hosts_yml(token: &str) -> String {
    format!(
        "github.com:\n    users:\n        x-access-token:\n            oauth_token: {token}\n    git_protocol: https\n    oauth_token: {token}\n    user: x-access-token\n"
    )
}

/// Writes gh's `hosts.yml` (0600) with the token: false when it can't.
async fn write_hosts(token: &str) -> bool {
    let Some(dir) = gh_config_dir(&|k| std::env::var(k).ok()) else { return false };
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        tracing::warn!("grid-client: gh's config folder: {e}");
        return false;
    }
    // a config gh takes as current: without one, gh first "migrates" to accounts and asks GitHub who the token is
    // (`GET /user`), which an installation token may not, and refuses to run. Never over one that's there.
    let config = dir.join("config.yml");
    if !tokio::fs::try_exists(&config).await.unwrap_or(false)
        && let Err(e) = tokio::fs::write(&config, "version: \"1\"\n").await
    {
        tracing::warn!("grid-client: gh's config.yml: {e}");
        return false;
    }
    let path = dir.join("hosts.yml");
    let mut o = tokio::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    o.mode(0o600);
    let done = async {
        let mut f = o.open(&path).await?;
        tokio::io::AsyncWriteExt::write_all(&mut f, hosts_yml(token).as_bytes()).await?;
        tokio::io::AsyncWriteExt::flush(&mut f).await
    };
    match done.await {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!("grid-client: gh's hosts.yml: {e}");
            false
        }
    }
}

async fn gh(st: &St, args: &[&str], input: Option<Vec<u8>>) -> bool {
    let Ok(proc) = st.ctx.service::<wisp_proc::Proc>() else { return false };
    let opts = wisp_proc::ExecOpts {
        input,
        timeout: Some(Duration::from_secs(30)),
        max_output: 16 * 1024,
        scope: Some(st.ctx.scope().clone()),
        ..wisp_proc::ExecOpts::default()
    };
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    match proc.exec("gh", &args, opts).await {
        Ok(r) if r.exit.success() && !r.timed_out => true,
        Ok(r) => {
            tracing::warn!("grid-client: gh {} said: {}", args.first().map_or("", String::as_str), r.stderr_text().trim());
            false
        }
        Err(e) => {
            tracing::warn!("grid-client: gh didn't run: {e}");
            false
        }
    }
}

/// One renewal: whether to wait the full interval (`true`), or try again soon.
async fn renew(st: &Arc<St>, git_set: &mut bool) -> bool {
    let Some(who) = crate::sandboxes::box_asker(&|k| std::env::var(k).ok()) else { return true };
    let url = format!("{}/api/github/token", who.grid);
    let r = net::call(&st.http, "GET", &url, None, None, &[("authorization", who.auth.as_str())]).await;
    let Ok((status, v)) = r else { return false };
    match asked(status, &v) {
        Asked::Nothing => true,
        Asked::Again => false,
        Asked::Token(t) => {
            if !write_hosts(&t).await {
                return false;
            }
            if !*git_set {
                *git_set = gh(st, &["auth", "setup-git", "--hostname", "github.com"], None).await;
            }
            tracing::info!("grid-client: the hub's GitHub token renewed");
            true
        }
    }
}

/// On a hub's box: renew its GitHub token now and every half hour, for as long as the plugin runs.
pub fn start(st: &Arc<St>) {
    if !on_hub(&|k| std::env::var(k).ok()) {
        return;
    }
    let st2 = st.clone();
    st.ctx.spawn(async move {
        let mut git_set = false;
        let mut misses = 0u32;
        let Ok(clock) = st2.ctx.clock() else { return };
        loop {
            let wait = if renew(&st2, &mut git_set).await {
                misses = 0;
                EVERY
            } else {
                misses += 1;
                retry_after(misses)
            };
            let ms = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
            tokio::select! {
                () = st2.ctx.scope().cancelled() => return,
                () = clock.sleep(ms) => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// On grid.trywisp.dev the first ask came before the grid counted the hub's box running (401): it waited 5 minutes,
    /// and a deploy in those minutes couldn't clone the team's private repo.
    #[test]
    fn a_failed_ask_is_tried_again_in_seconds_then_less_often() {
        let s = |n| retry_after(n).as_secs();
        assert_eq!((s(1), s(2), s(3), s(4), s(5), s(6), s(40)), (15, 30, 60, 120, 240, 300, 300));
    }

    #[test]
    fn the_token_goes_in_ghs_own_hosts_file_where_gh_looks() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(a, _)| *a == k).map(|(_, v)| (*v).to_owned())
        };
        assert_eq!(gh_config_dir(&env(&[("GH_CONFIG_DIR", "/c"), ("HOME", "/h")])), Some(PathBuf::from("/c")));
        assert_eq!(gh_config_dir(&env(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")])), Some(PathBuf::from("/x/gh")));
        assert_eq!(gh_config_dir(&env(&[("HOME", "/h")])), Some(PathBuf::from("/h/.config/gh")));
        assert_eq!(gh_config_dir(&env(&[])), None);
        let y = hosts_yml("ghs_abc");
        assert!(
            y.starts_with("github.com:\n") && y.matches("oauth_token: ghs_abc").count() == 2 && y.contains("git_protocol: https"),
            "{y}"
        );
    }

    #[test]
    fn only_a_hub_box_renews_and_the_grids_answer_says_what_to_do() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(a, _)| *a == k).map(|(_, v)| (*v).to_owned())
        };
        assert!(on_hub(&env(&[("WISP_HUB", "1")])));
        assert!(!on_hub(&env(&[("WISP_HUB", "1"), ("WISP_SANDBOX", "1")])), "a hub's sandbox gets its token at its start");
        assert!(!on_hub(&env(&[])));
        assert_eq!(asked(200, &json!({ "token": "ghs_x" })), Asked::Token("ghs_x".into()));
        assert_eq!(asked(200, &json!({})), Asked::Again);
        assert_eq!(asked(404, &json!({ "error": "acme hasn't connected GitHub." })), Asked::Nothing);
        assert_eq!(asked(502, &json!({})), Asked::Again, "GitHub down: sooner");
    }
}
