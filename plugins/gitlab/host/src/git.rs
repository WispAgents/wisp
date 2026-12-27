//! git signed in to GitLab on a team's hub and in a grid sandbox (ADR-0290): nobody signs in there, so the token the team
//! saved as `GITLAB_TOKEN` (`GITLAB_TOKEN_GIT_ACME_COM` for a server of theirs) is what git clones, fetches and pushes with
//! over https. git's global config names a credential helper that reads the token from the environment when git asks:
//! the token itself is in no file and on no command line.
use std::time::Duration;

use wisp_kernel::Ctx;
use wisp_proc::{ExecOpts, Proc};

/// Answers git's `get` with the token named for exactly the host asked about, as `Site::secret` names it, over https only.
const HELPER: &str = r#"!f() { [ "$1" = get ] || return 0; p=; h=; while IFS== read -r k v; do case $k in protocol) p=$v;; host) h=$v;; esac; done; [ "$p" = https ] || return 0; case $h in ''|*[!A-Za-z0-9.:-]*) return 0;; esac; n=GITLAB_TOKEN_$(printf %s "$h" | sed 's/-/__/g' | tr 'a-z.:' 'A-Z__'); [ "$n" != GITLAB_TOKEN_GITLAB_COM ] || n=GITLAB_TOKEN; t=$(printenv "$n") || return 0; [ -z "$t" ] || printf 'username=oauth2\npassword=%s\n' "$t"; }; f"#;

/// A hub's box or a sandbox, with a GitLab token among its secrets. A person's own computer has their own git sign-in.
fn wanted(mut env: impl Iterator<Item = (String, String)>) -> bool {
    let (mut hosted, mut token) = (false, false);
    env.any(|(k, v)| {
        hosted |= matches!(k.as_str(), "WISP_HUB" | "WISP_SANDBOX") && v == "1";
        token |= (k == "GITLAB_TOKEN" || k.starts_with("GITLAB_TOKEN_")) && !v.is_empty();
        hosted && token
    })
}

/// `git config` for the helper: ours replaced (the last argument picks it), any other helper left.
fn config() -> Vec<String> {
    ["config", "--global", "--replace-all", "credential.helper", HELPER, "GITLAB_TOKEN"].map(str::to_owned).into()
}

pub async fn sign_in(ctx: &Ctx) {
    let env = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
    if !wanted(env) {
        return;
    }
    let Ok(proc) = ctx.service::<Proc>() else { return };
    let opts = ExecOpts { timeout: Some(Duration::from_secs(10)), ..ExecOpts::default() };
    match proc.exec("git", &config(), opts).await {
        Ok(r) if r.exit.success() => tracing::info!("gitlab: git signs in with the token in the environment"),
        Ok(r) => tracing::warn!("gitlab: git config said: {}", r.stderr_text().trim()),
        Err(e) => tracing::warn!("gitlab: git didn't run: {e}"),
    }
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
