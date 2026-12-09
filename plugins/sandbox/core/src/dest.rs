//! The user's own sandbox destinations (ADR-0192), sans-IO: their names, which one a sandbox goes to, what an agent
//! may start there, which endpoints a sandbox may be reached at, the variables a claim may hand over, and whose
//! sandboxes a shared account's list offers to delete.
use std::collections::BTreeMap;

/// The grid's own destination name (and provider id): it is always there when the user is signed in to one.
pub const GRID: &str = "grid";
/// The most sandboxes a destination keeps unless told (ADR-0192 §2).
pub const DEFAULT_MAX_SANDBOXES: u32 = 5;
/// How long a sandbox lives at most unless told: it stops itself then, the computer that made it awake or not.
pub const DEFAULT_LIFETIME_HOURS: u32 = 8;
/// The most a destination may say for either.
pub const MAX_SANDBOXES_CAP: u32 = 100;
pub const LIFETIME_HOURS_CAP: u32 = 72;

/// A destination's name: 1–32 of `[a-z0-9-]`, starting with a letter, not `grid` (the grid's own).
pub fn name_ok(name: &str) -> Result<(), String> {
    let shaped = (1..=32).contains(&name.len())
        && name.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !shaped {
        return Err("A destination's name is 1–32 lowercase letters, digits and -, starting with a letter (docker, aws-work).".into());
    }
    if name == GRID {
        return Err("grid is your wisp Grid's own: pick another name.".into());
    }
    Ok(())
}

/// `@<name> <prompt>` at a prompt's start (`/sandbox @aws-work fix it`): the destination it names and the prompt
/// without it. Only a name a destination may have, or `grid`; anything else (an email, `@` alone) is the prompt's own.
pub fn at_destination(prompt: &str) -> Option<(&str, &str)> {
    let rest = prompt.trim_start().strip_prefix('@')?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (name, after) = rest.split_at(end);
    (name == GRID || name_ok(name).is_ok()).then(|| (name, after.trim_start()))
}

/// A sandbox's id: 8 hex, as the grid's.
pub fn sandbox_id_ok(id: &str) -> bool {
    id.len() == 8 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Where a sandbox goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Grid,
    Dest(String),
}

/// What [`pick`] chooses among.
#[derive(Debug, Clone, Copy, Default)]
pub struct Choice<'a> {
    /// named by the launch (`/sandbox @<name>`, `--destination`, a delegate's place)
    pub explicit: Option<&'a str>,
    /// `sandbox.defaultDestination`
    pub default: Option<&'a str>,
    /// the user's destinations
    pub names: &'a [String],
    /// signed in to a grid that makes sandboxes
    pub grid_ready: bool,
    /// a Docker destination that is ready, by name
    pub docker: Option<&'a str>,
}

/// Where a sandbox goes (ADR-0192 §2): the one named, the default, the grid when signed in to one, a ready Docker
/// destination, else why there's nowhere.
pub fn pick(c: &Choice<'_>) -> Result<Pick, String> {
    let named = |n: &str| -> Result<Pick, String> {
        if n == GRID {
            return if c.grid_ready {
                Ok(Pick::Grid)
            } else {
                Err("Sandboxes on your wisp Grid need a grid you're signed in to: Settings → Cloud.".into())
            };
        }
        if c.names.iter().any(|x| x == n) {
            Ok(Pick::Dest(n.to_owned()))
        } else {
            Err(format!("There's no sandbox destination called {n}: Settings → Computers → Sandboxes lists yours."))
        }
    };
    if let Some(n) = c.explicit.map(str::trim).filter(|n| !n.is_empty()) {
        return named(n.trim_start_matches('@'));
    }
    if let Some(n) = c.default.map(str::trim).filter(|n| !n.is_empty()) {
        return named(n);
    }
    if c.grid_ready {
        return Ok(Pick::Grid);
    }
    if let Some(d) = c.docker {
        return Ok(Pick::Dest(d.to_owned()));
    }
    Err("No place to run a sandbox yet: sign in to a wisp Grid, or add a destination of your own (Docker, or your cloud account) in Settings → Computers → Sandboxes.".into())
}

/// Whether an agent may start a sandbox on a destination (ADR-0192 §2): `allow`, `default-only` (when it's the
/// default, so an agent can't pick a costlier one), or `deny`. A person may always.
pub fn agent_may(policy: &str, is_default: bool) -> bool {
    match policy {
        "allow" => true,
        "deny" => false,
        _ => is_default,
    }
}

/// Why a sandbox's endpoint may not be reached (ADR-0192 §3.3): plain `http://` and loopback only from a local
/// provider (Docker on this computer), and never this computer's own wisp (`host_port`); everything else `https://`.
/// A name is checked again once resolved (a public address unless the destination says private network).
pub fn endpoint_refusal(endpoint: &str, local: bool, host_port: u16) -> Option<String> {
    let (https, rest) = if let Some(r) = endpoint.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = endpoint.strip_prefix("http://") {
        (false, r)
    } else {
        return Some(format!("{endpoint} isn't an http(s) address."));
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // a path is kept (a router's `/sb/<id>`, ADR-0192 §6.2): plain segments only, no query, no fragment
    let path = &rest[authority.len()..];
    if path.contains(['?', '#', '%', '\\']) || path.split('/').any(|seg| seg == "." || seg == "..") {
        return Some(format!("{endpoint} has a path wisp won't follow (only plain segments, no query)."));
    }
    if authority.is_empty() || authority.contains('@') {
        return Some(format!("{endpoint} has no host (or carries a user)."));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || authority.starts_with('[') => match p.parse::<u16>() {
            Ok(p) => (h, Some(p)),
            Err(_) if authority.starts_with('[') && authority.ends_with(']') => (authority, None),
            Err(_) => return Some(format!("{endpoint} has a port that isn't one.")),
        },
        _ => (authority, None),
    };
    let host = host.to_ascii_lowercase();
    let loopback = matches!(host.as_str(), "localhost" | "[::1]" | "::1") || host.starts_with("127.") || host.ends_with(".localhost");
    if loopback {
        if !local {
            return Some("Only a sandbox on this computer (Docker) may be reached at a loopback address.".into());
        }
        if port.unwrap_or(if https { 443 } else { 80 }) == host_port {
            return Some("A sandbox can't be this computer's own wisp.".into());
        }
        return None;
    }
    if local {
        return Some("A sandbox on this computer is reached at 127.0.0.1 only.".into());
    }
    if !https {
        return Some(format!("{endpoint}: a sandbox off this computer is reached over https only."));
    }
    None
}

/// The names a user may give a sandbox: one rule for the grid and every destination (`wisp-cloudsign`).
pub use wisp_cloudsign::env::env_key_ok;

/// The sign-ins a sandbox can start with: the agent and the variable that carries its token.
pub const LOGINS: [(&str, &str); 1] = [("claude", "CLAUDE_CODE_OAUTH_TOKEN")];

/// What a claim hands a sandbox: the user's env vars, then each sign-in as its variable (a sign-in wins a clash, which
/// [`env_key_ok`] already refuses).
pub fn claim_env(logins: &BTreeMap<String, String>, env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> =
        env.iter().filter(|(k, _)| env_key_ok(k).is_ok()).map(|(k, v)| (k.clone(), v.clone())).collect();
    for (agent, var) in LOGINS {
        if let Some(t) = logins.get(agent).filter(|t| !t.is_empty()) {
            out.insert(var.to_owned(), t.clone());
        }
    }
    out
}

/// When a sandbox made `now` stops by itself.
pub fn deadline(now_ms: i64, hours: u32) -> i64 {
    now_ms.saturating_add(i64::from(hours.clamp(1, LIFETIME_HOURS_CAP)) * 3_600_000)
}

/// Whether a sandbox a provider holds is offered for deletion here (ADR-0192 §2): this computer's own, or another's
/// when the user asked to see other computers' (two computers on one cloud account never delete each other's
/// running work by default).
pub fn offered(remote_host: &str, this_host: &str, show_others: bool) -> bool {
    show_others || remote_host == this_host
}

/// A number from a destination's config, within `1..=cap`, else `default`.
pub fn bounded(v: Option<&serde_json::Value>, default: u32, cap: u32) -> u32 {
    v.and_then(serde_json::Value::as_u64).and_then(|n| u32::try_from(n).ok()).filter(|n| (1..=cap).contains(n)).unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_may_name_its_destination_first() {
        assert_eq!(at_destination("@aws-work fix the flake"), Some(("aws-work", "fix the flake")));
        assert_eq!(at_destination("  @grid\n try it"), Some(("grid", "try it")));
        assert_eq!(at_destination("@docker"), Some(("docker", "")));
        assert_eq!(at_destination("fix @aws-work"), None, "only at the start");
        assert_eq!(at_destination("@Bad name"), None);
        assert_eq!(at_destination("@me@x.com hi"), None);
        assert_eq!(at_destination("@ hi"), None);
    }

    #[test]
    fn names_are_short_lowercase_and_never_the_grids() {
        for ok in ["docker", "aws-work", "gcp2"] {
            assert!(name_ok(ok).is_ok(), "{ok}");
        }
        for no in ["", "Docker", "2fast", "a b", "grid", &"x".repeat(33), "-x"] {
            assert!(name_ok(no).is_err(), "{no}");
        }
        assert!(sandbox_id_ok("0123abcd") && !sandbox_id_ok("0123ABCD") && !sandbox_id_ok("0123abc"));
    }

    #[test]
    fn a_sandbox_goes_where_named_then_the_default_then_the_grid_then_docker() {
        let names = vec!["docker".to_owned(), "aws".to_owned()];
        let c = Choice { names: &names, grid_ready: true, docker: Some("docker"), ..Choice::default() };
        assert_eq!(pick(&Choice { explicit: Some("@aws"), ..c }), Ok(Pick::Dest("aws".into())));
        assert_eq!(pick(&Choice { explicit: Some("grid"), ..c }), Ok(Pick::Grid));
        assert!(pick(&Choice { explicit: Some("nope"), ..c }).unwrap_err().contains("nope"));
        assert_eq!(pick(&Choice { default: Some("aws"), ..c }), Ok(Pick::Dest("aws".into())));
        assert_eq!(pick(&c), Ok(Pick::Grid));
        assert_eq!(pick(&Choice { grid_ready: false, ..c }), Ok(Pick::Dest("docker".into())));
        let none = pick(&Choice { grid_ready: false, docker: None, ..c }).unwrap_err();
        assert!(none.contains("Settings → Computers → Sandboxes"), "{none}");
        assert!(pick(&Choice { explicit: Some("grid"), grid_ready: false, ..c }).is_err());
    }

    #[test]
    fn an_agent_starts_a_costly_one_only_where_its_allowed() {
        assert!(agent_may("allow", false));
        assert!(!agent_may("deny", true));
        assert!(agent_may("default-only", true) && !agent_may("default-only", false));
        assert!(!agent_may("", false), "unset is default-only");
    }

    /// ADR-0192 edge case: `sandbox-http` refuses loopback from a provider that isn't local, and this computer's own
    /// wisp from any.
    #[test]
    fn sandbox_http_refuses_loopback_from_non_local_provider_and_refuses_host_port() {
        assert_eq!(endpoint_refusal("http://127.0.0.1:52011", true, 4477), None);
        assert!(endpoint_refusal("http://127.0.0.1:4477", true, 4477).is_some(), "the host's own wisp");
        assert!(endpoint_refusal("http://localhost:4477/", true, 4477).is_some());
        assert!(endpoint_refusal("http://127.0.0.1:52011", false, 4477).is_some(), "loopback from a cloud provider");
        assert!(endpoint_refusal("https://localhost:9000", false, 4477).is_some());
        assert!(endpoint_refusal("https://[::1]:9000", false, 4477).is_some());
        assert!(endpoint_refusal("https://x.localhost", false, 4477).is_some());
        assert!(endpoint_refusal("http://sb.example.com", false, 4477).is_some(), "plain http off this computer");
        assert!(endpoint_refusal("https://sb.example.com", true, 4477).is_some(), "a local one is loopback only");
        assert_eq!(endpoint_refusal("https://wisp-sb-1.a.run.app", false, 4477), None);
        assert_eq!(endpoint_refusal("https://wisp-sandbox-router.acme.workers.dev/sb/0123abcd", false, 4477), None, "a router's path");
        assert!(endpoint_refusal("https://r.acme.workers.dev/sb/../admin", false, 4477).is_some());
        assert!(endpoint_refusal("https://r.acme.workers.dev/sb/x?y=1", false, 4477).is_some());
        assert!(endpoint_refusal("https://r.acme.workers.dev/sb/%2e%2e", false, 4477).is_some());
        assert_eq!(endpoint_refusal("https://203.0.113.9:4477", false, 4477), None);
        assert!(endpoint_refusal("https://user@sb.example.com", false, 4477).is_some());
        assert!(endpoint_refusal("ftp://sb.example.com", false, 4477).is_some());
        assert!(endpoint_refusal("https://sb.example.com:http", false, 4477).is_some());
    }

    #[test]
    fn a_claim_carries_env_and_sign_ins_never_wisps_own_variables() {
        let logins = BTreeMap::from([("claude".to_owned(), "sk-ant-oat01-x".to_owned())]);
        let env = BTreeMap::from([
            ("DATABASE_URL".to_owned(), "postgres://".to_owned()),
            ("WISP_SANDBOX".to_owned(), "0".to_owned()),
            ("DYLD_INSERT_LIBRARIES".to_owned(), "/x".to_owned()),
            ("PORT".to_owned(), "1".to_owned()),
        ]);
        let out = claim_env(&logins, &env);
        assert_eq!(out.keys().map(String::as_str).collect::<Vec<_>>(), ["CLAUDE_CODE_OAUTH_TOKEN", "DATABASE_URL"]);
        assert!(env_key_ok("K_SERVICE").is_err() && env_key_ok("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI").is_err());
    }

    #[test]
    fn elsewhere_sandboxes_from_another_host_are_not_offered_for_deletion_by_default() {
        assert!(offered("mac-a", "mac-a", false));
        assert!(!offered("mac-b", "mac-a", false));
        assert!(offered("mac-b", "mac-a", true));
    }

    #[test]
    fn lifetimes_and_caps_stay_in_bounds() {
        assert_eq!(deadline(0, 8), 8 * 3_600_000);
        assert_eq!(deadline(0, 0), 3_600_000);
        assert_eq!(deadline(0, 1000), i64::from(LIFETIME_HOURS_CAP) * 3_600_000);
        assert_eq!(bounded(Some(&serde_json::json!(3)), 5, 100), 3);
        assert_eq!(bounded(Some(&serde_json::json!(0)), 5, 100), 5);
        assert_eq!(bounded(Some(&serde_json::json!("x")), 5, 100), 5);
        assert_eq!(bounded(None, 5, 100), 5);
    }
}
