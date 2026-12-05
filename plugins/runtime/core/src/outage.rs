//! A vendor that stopped answering (ADR-0168, TRY-39): one harness failing the same way on several tasks while the
//! plan still has room. The model at capacity, the vendor's servers erroring (5xx, overloaded), or the account turned
//! away (suspended, signed out). A usage limit and a refusal aren't this: each has its own card. wisp only says so and
//! offers to move the stuck tasks to another vendor; the user clicks, it never moves anything by itself, and never to
//! another account on the same vendor (design/accounts.md).

use serde::Serialize;
use serde_json::Value;
use wisp_runtime_api::model::{Turn, TurnStatus};

/// The setting: show the banner and send the notice (off by default, D-0023).
pub const SETTING: &str = "runtime.vendorDown";
/// How many tasks on one harness make an outage, not a bad prompt.
pub const MIN_TASKS: usize = 3;
/// How recent a failure counts (30 min): an older one is a task left behind, not a vendor down now.
pub const WINDOW_MS: i64 = 30 * 60_000;

/// Why a turn stuck: the row's `stuck` field and the banner's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stuck {
    /// the model is full ("Selected model is at capacity")
    Capacity,
    /// the vendor's servers erred: 5xx, overloaded, the stream cut
    Server,
    /// the account was turned away: suspended, disabled, signed out
    Auth,
}

impl Stuck {
    pub fn id(self) -> &'static str {
        match self {
            Self::Capacity => "capacity",
            Self::Server => "server",
            Self::Auth => "auth",
        }
    }
}

const CAPACITY: [&str; 2] = ["model is at capacity", "capacity unavailable"];
const AUTH: [&str; 7] = [
    "account has been suspended",
    "account suspended",
    "account has been disabled",
    "organization has been disabled",
    "account is disabled",
    "your account has been banned",
    "access has been revoked",
];
const SERVER: [&str; 13] = [
    "internal server error",
    "service unavailable",
    "bad gateway",
    "gateway timeout",
    "gateway time-out",
    "overloaded",
    "upstream connect error",
    "stream disconnected",
    "api_error",
    "econnreset",
    "connection reset",
    "error sending request",
    "high demand",
];
/// The 5xx codes said as an error, not a number in the work ("HTTP 503", "status 502", "503 Service…").
const CODES: [&str; 6] = ["500", "502", "503", "504", "520", "529"];

fn says_5xx(t: &str) -> bool {
    CODES.iter().any(|c| {
        t.match_indices(c).any(|(i, _)| {
            let before = t[..i].trim_end();
            let after = t[i + c.len()..].trim_start();
            let edge = t[..i].chars().last().is_none_or(|ch| !ch.is_ascii_alphanumeric())
                && t[i + c.len()..].chars().next().is_none_or(|ch| !ch.is_ascii_alphanumeric());
            edge && (["http", "status", "status code", "statuscode", "code", "error", "error:"].iter().any(|w| before.ends_with(w))
                || after.starts_with("service")
                || after.starts_with("internal")
                || after.starts_with("bad gateway")
                || after.starts_with("gateway"))
        })
    })
}

/// What the error says, or None for any other failure (a bug in the work, a tool that failed: not the vendor's).
pub fn class_of(text: &str, signed_out: bool) -> Option<Stuck> {
    let t = text.to_ascii_lowercase();
    if AUTH.iter().any(|w| t.contains(w)) || signed_out {
        return Some(Stuck::Auth);
    }
    if CAPACITY.iter().any(|w| t.contains(w)) {
        return Some(Stuck::Capacity);
    }
    if SERVER.iter().any(|w| t.contains(w)) || says_5xx(&t) {
        return Some(Stuck::Server);
    }
    None
}

/// Whether a finished turn left its task stuck on its vendor: it failed, it wasn't stopped, and it isn't a usage limit
/// or a refusal (their own cards say so).
pub fn stuck_turn(t: &Turn) -> Option<Stuck> {
    if t.status != TurnStatus::Error || t.limit.is_some() || t.refusal.is_some() {
        return None;
    }
    let signed_out = t.ext.get("wisp.runtime").and_then(|r| r.get("authFailed")).and_then(Value::as_bool) == Some(true);
    let hero = t
        .presentation
        .as_ref()
        .and_then(|p| p.blocks.iter().find(|b| b.get("type").and_then(Value::as_str) == Some("hero")))
        .and_then(|h| h.get("summary"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let text = t.text.as_deref().unwrap_or_default();
    class_of(text, signed_out).or_else(|| class_of(hero, false))
}

/// One task as the detector reads it (its list row).
#[derive(Debug, Clone, Copy)]
pub struct Row<'a> {
    pub id: &'a str,
    /// the harness its last turn ran on
    pub agent: &'a str,
    pub stuck: Stuck,
    /// when that turn ended
    pub at: i64,
    /// a subagent's run: its lead reads it, it's never moved from here
    pub child: bool,
    pub archived: bool,
}

/// A harness that isn't answering: the tasks stuck on it, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outage {
    pub agent: String,
    /// what most of its tasks say (the latest one's, on a tie)
    pub class: Stuck,
    pub tasks: Vec<String>,
    /// the first failure in the window
    pub since: i64,
    /// the latest
    pub last: i64,
}

/// Every harness with at least `MIN_TASKS` tasks stuck on it inside the window, the most tasks first. Any of the
/// three reasons counts toward it (a vendor down says capacity on one task and 503 on the next).
pub fn outages(rows: &[Row<'_>], now: i64) -> Vec<Outage> {
    let mut by: std::collections::BTreeMap<&str, Vec<&Row<'_>>> = std::collections::BTreeMap::new();
    for r in rows.iter().filter(|r| !r.child && !r.archived && !r.agent.is_empty() && r.at <= now && now - r.at <= WINDOW_MS) {
        by.entry(r.agent).or_default().push(r);
    }
    let mut out: Vec<Outage> = by
        .into_iter()
        .filter(|(_, v)| v.len() >= MIN_TASKS)
        .map(|(agent, mut v)| {
            v.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(b.id)));
            let count = |c: Stuck| v.iter().filter(|r| r.stuck == c).count();
            let latest = v.last().map_or(Stuck::Server, |r| r.stuck);
            let class =
                [Stuck::Capacity, Stuck::Server, Stuck::Auth].into_iter().max_by_key(|c| (count(*c), *c == latest)).unwrap_or(latest);
            Outage {
                agent: agent.to_owned(),
                class,
                tasks: v.iter().map(|r| r.id.to_owned()).collect(),
                since: v.first().map_or(now, |r| r.at),
                last: v.last().map_or(now, |r| r.at),
            }
        })
        .collect();
    out.sort_by(|a, b| b.tasks.len().cmp(&a.tasks.len()).then_with(|| a.agent.cmp(&b.agent)));
    out
}

/// Whether `to` may take tasks off `from`: another harness on another vendor (never the same company's models on
/// another account or harness: they'd be down too, and the providers' terms forbid going around them). `*_vendor`:
/// whose model each runs (`refused::vendor_of`); an unknown target vendor doesn't qualify.
pub fn may_take(from: &str, from_vendor: Option<&str>, to: &str, to_vendor: Option<&str>) -> bool {
    if to.is_empty() || to == from || to == "wisp" || to == "auto" {
        return false;
    }
    match (from_vendor, to_vendor) {
        (_, None) => false,
        (Some(f), Some(t)) => f != t,
        (None, Some(_)) => true,
    }
}

/// The follow-up each moved task gets: why it moved, then carry on.
pub fn move_text(from_name: &str, class: Stuck) -> String {
    let why = match class {
        Stuck::Capacity => "its model is at capacity",
        Stuck::Server => "its servers are erroring",
        Stuck::Auth => "its account was turned away",
    };
    format!("{from_name} stopped answering ({why}), so this task moved here. Carry on from where it stopped.")
}

/// The notice the phone and the channels get, once per outage: (title, text).
pub fn notice(name: &str, o: &Outage) -> (String, String) {
    let n = o.tasks.len();
    let why = match o.class {
        Stuck::Capacity => "its model is at capacity",
        Stuck::Server => "its servers are erroring",
        Stuck::Auth => "the account was turned away",
    };
    (
        format!("{name} isn't answering on {n} tasks"),
        format!("{name} failed on {n} tasks in the last 30 minutes: {why}. Open wisp to move them to another vendor."),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_three_reasons_are_told_apart_and_anything_else_is_not_the_vendors() {
        assert_eq!(class_of("ERROR: Selected model is at capacity. Please try a different model.", false), Some(Stuck::Capacity));
        assert_eq!(class_of("API Error: 529 {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\"}}", false), Some(Stuck::Server));
        assert_eq!(class_of("unexpected status 503 Service Unavailable", false), Some(Stuck::Server));
        assert_eq!(class_of("HTTP 502", false), Some(Stuck::Server));
        assert_eq!(class_of("stream disconnected before completion", false), Some(Stuck::Server));
        assert_eq!(class_of("Your account has been suspended. Contact support.", false), Some(Stuck::Auth));
        assert_eq!(class_of("whatever", true), Some(Stuck::Auth));
        // a number in the work, a failing test, a tool's own error: not the vendor
        assert_eq!(class_of("Fixed the 500 lines in main.rs; 3 tests fail", false), None);
        assert_eq!(class_of("cargo test failed: assertion failed", false), None);
        assert_eq!(class_of("port 5030 is taken", false), None);
    }

    fn row<'a>(id: &'a str, agent: &'a str, stuck: Stuck, at: i64) -> Row<'a> {
        Row { id, agent, stuck, at, child: false, archived: false }
    }

    #[test]
    fn three_tasks_on_one_harness_inside_half_an_hour_are_an_outage_and_two_are_not() {
        let now = 100 * 60_000;
        let rows = [
            row("a", "codex", Stuck::Capacity, now - 20 * 60_000),
            row("b", "codex", Stuck::Server, now - 5 * 60_000),
            row("c", "codex", Stuck::Capacity, now - 60_000),
            row("d", "claude", Stuck::Server, now - 60_000),
            row("e", "claude", Stuck::Server, now - 60_000),
        ];
        let o = outages(&rows, now);
        assert_eq!(o.len(), 1, "two on claude is a bad half hour, not a vendor down");
        assert_eq!(o[0].agent, "codex");
        assert_eq!(o[0].class, Stuck::Capacity, "what most of them say");
        assert_eq!(o[0].tasks, ["a", "b", "c"], "oldest first");
        assert_eq!((o[0].since, o[0].last), (now - 20 * 60_000, now - 60_000));
    }

    #[test]
    fn an_old_failure_a_subagent_or_an_archived_task_never_counts() {
        let now = 100 * 60_000;
        let mut rows = vec![
            row("a", "codex", Stuck::Server, now - 31 * 60_000),
            row("b", "codex", Stuck::Server, now),
            row("c", "codex", Stuck::Server, now),
        ];
        assert_eq!(outages(&rows, now), [], "31 minutes ago is outside the window");
        rows[0].at = now;
        rows[1].child = true;
        assert_eq!(outages(&rows, now), [], "a subagent's run is its lead's");
        rows[1].child = false;
        rows[2].archived = true;
        assert_eq!(outages(&rows, now), [], "an archived task is put away");
        rows[2].archived = false;
        assert_eq!(outages(&rows, now)[0].tasks.len(), 3);
    }

    #[test]
    fn a_tie_names_the_latest_reason() {
        let now = 10_000;
        let rows = [row("a", "x", Stuck::Capacity, 1), row("b", "x", Stuck::Server, 2), row("c", "x", Stuck::Auth, 3)];
        assert_eq!(outages(&rows, now)[0].class, Stuck::Auth);
    }

    #[test]
    fn only_another_vendor_may_take_the_tasks() {
        assert!(may_take("codex", Some("openai"), "claude", Some("anthropic")));
        assert!(!may_take("codex", Some("openai"), "copilot", Some("openai")), "the same company's models are down too");
        assert!(!may_take("codex", Some("openai"), "codex", Some("openai")), "never itself, never another account of it");
        assert!(!may_take("codex", Some("openai"), "opencode", None), "an unknown vendor might be the same one");
        assert!(!may_take("codex", Some("openai"), "wisp", Some("anthropic")));
        assert!(may_take("x", None, "claude", Some("anthropic")));
    }

    #[test]
    fn the_notice_and_the_follow_up_say_who_and_why() {
        let o = Outage { agent: "codex".into(), class: Stuck::Capacity, tasks: vec!["a".into(); 4], since: 0, last: 0 };
        let (title, text) = notice("Codex", &o);
        assert_eq!(title, "Codex isn't answering on 4 tasks");
        assert!(text.contains("its model is at capacity") && text.contains("another vendor"), "{text}");
        assert_eq!(
            move_text("Codex", Stuck::Server),
            "Codex stopped answering (its servers are erroring), so this task moved here. Carry on from where it stopped."
        );
    }
}
