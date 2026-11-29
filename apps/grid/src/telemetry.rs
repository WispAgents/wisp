//! Usage stats for a grid's operator (v1 grid/telemetry.js): sign-ups, sign-ins, devices, and how boxes start and
//! stop. Off unless grid.json says `"telemetry": true` (a self-hosted grid sends nothing by default), and off with
//! `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`. Goes to wisp's `PostHog` project like wisp's own stats: fixed values only,
//! and each user as a hash of their id, never a handle, email or address.
//!
//! On wisp's own hosted grid only, the sign-in page loads `PostHog` too, and the server's sign-in steps are sent as
//! that page's anonymous visitor (its cookie), so the funnel reads site → sign-in page → provider → signed up.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::boxhost::{BoxChange, BoxState};
use crate::config::Env;

/// The grid whose sign-in page loads `PostHog` and whose sign-in steps are counted.
pub const HOSTED: &str = "grid.trywisp.dev";
/// wisp's `PostHog` project (the same as `wisp.posthog`'s `DEFAULT_KEY` and trywisp.dev's).
pub const KEY: &str = "phc_wowwZkbP8e4zYuwT67JtX6oxdPwkMWL5kKnrUmYYXhcD";
/// Where batches go; `WISP_POSTHOG_HOST` moves it, as it moves wisp's own (`wisp.posthog`).
const DEFAULT_HOST: &str = "https://us.i.posthog.com";
/// A batch goes at 50 events, else every 15 s.
const BATCH_MAX: usize = 50;
const FLUSH_S: u64 = 15;

/// Audit actions (`accounts.rs`) that become events. Each carries its provider at most.
fn audit_event(action: &str) -> Option<&'static str> {
    Some(match action {
        "signup" => "grid_signup",
        "signin" => "grid_signin",
        "identity.link" => "grid_identity_linked",
        "device.allow" => "grid_device_allowed",
        "device.deny" => "grid_device_denied",
        "device.revoke" => "grid_device_revoked",
        "user.delete" => "grid_user_deleted",
        "signup.refused" => "grid_signup_refused",
        _ => return None,
    })
}

/// Why a box stopped, as a few fixed words (never the error's text).
fn stop_reason(event: &str) -> &'static str {
    match event {
        "idle" => "idle",
        "put to sleep" | "slept" => "user",
        "grid stopped" => "grid",
        "deleted" => "deleted",
        "oom" | "out of memory" => "oom",
        "failed" | "wake failed" => "failed",
        e if e.starts_with("exited") => "crashed",
        _ => "other",
    }
}

#[derive(Debug, Default)]
pub struct GridTelemetry {
    /// events go out at all
    pub on: bool,
    /// the hosted grid: its sign-in page loads `PostHog`, and sign-in steps are counted
    pub pages: bool,
    common: Map<String, Value>,
    queue: Mutex<Vec<Value>>,
    /// a box's start asked for, by user: how long it took to come up
    starting: Mutex<HashMap<String, i64>>,
    client: Option<reqwest::Client>,
    batch_url: String,
    /// the teams, to tell a hub's box from a person's (`grid_box_*` say `hub`)
    teams: std::sync::OnceLock<crate::teams::Teams>,
}

/// How many resources a deploy changed, in a bucket: a count says no more than that.
#[must_use]
pub fn changes_bucket(n: i64) -> &'static str {
    match n {
        ..=0 => "0",
        1 => "1",
        2..=5 => "2-5",
        _ => "6+",
    }
}

impl GridTelemetry {
    /// From grid.json's `telemetry`, the grid's domain and its environment.
    #[must_use]
    pub fn new(telemetry: Option<bool>, domain: &str, env: &Env) -> Self {
        let get = |k: &str| env.get(k).map(|v| v.trim().to_ascii_lowercase()).unwrap_or_default();
        let opted_out = matches!(get("WISP_TELEMETRY").as_str(), "0" | "false" | "off" | "no")
            || !matches!(get("DO_NOT_TRACK").as_str(), "" | "0" | "false");
        let on = telemetry == Some(true) && !opted_out;
        let mut common = Map::new();
        common.insert("$lib".into(), "wisp-grid".into());
        common.insert("$process_person_profile".into(), false.into());
        common.insert("version".into(), env!("CARGO_PKG_VERSION").into());
        common.insert("hosted".into(), (domain == HOSTED).into());
        let host = env.get("WISP_POSTHOG_HOST").map(String::as_str).filter(|h| !h.is_empty()).unwrap_or(DEFAULT_HOST);
        let batch_url = format!("{}/batch/", host.trim_end_matches('/'));
        Self { on, pages: on && domain == HOSTED, common, client: on.then(reqwest::Client::new), batch_url, ..Self::default() }
    }

    /// The `PostHog` key the sign-in page loads, on the hosted grid only.
    #[must_use]
    pub fn page_key(&self) -> Option<String> {
        self.pages.then(|| KEY.to_owned())
    }

    /// A user's id as `PostHog` sees it: a hash, never the id.
    #[must_use]
    pub fn who(user: Option<&str>) -> String {
        user.map_or_else(
            || "grid-anonymous".to_owned(),
            |u| {
                let h = Sha256::digest(format!("wisp-grid:{u}").as_bytes());
                format!("grid-{}", crate::secrets::hex(&h[..12]))
            },
        )
    }

    /// The sign-in page's anonymous `PostHog` id, from its cookie (`ph_<key>_posthog`, JSON), so the server's steps
    /// join the page's in one funnel. Only on the hosted grid; a value that isn't a plain id is ignored.
    #[must_use]
    pub fn visitor(&self, cookies: &HashMap<String, String>) -> Option<String> {
        if !self.pages {
            return None;
        }
        let v: Value = serde_json::from_str(cookies.get(&format!("ph_{KEY}_posthog"))?).ok()?;
        let id = v.get("distinct_id")?.as_str()?;
        let ok = (8..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        ok.then(|| id.to_owned())
    }

    fn send(&self, event: &str, distinct_id: String, props: Value) {
        if !self.on {
            return;
        }
        let mut p = self.common.clone();
        if let Value::Object(extra) = props {
            p.extend(extra);
        }
        p.insert("distinct_id".into(), distinct_id.into());
        let full = {
            let mut q = self.queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            // no timestamp: PostHog stamps it on arrival, at most 15 s later
            q.push(json!({ "event": event, "properties": p }));
            q.len() >= BATCH_MAX
        };
        if full {
            self.flush();
        }
    }

    /// One event for a user (hashed), or `grid-anonymous`.
    pub fn track(&self, event: &str, user: Option<&str>, props: Value) {
        self.send(event, Self::who(user), props);
    }

    /// A team hub event (ADR-0149): by `user` (hashed), with the team as a hash of its id too, so teams are counted
    /// and never named. `props`: fixed values only (a role, a right, a result, a bucket), never a slug, repo or secret.
    pub fn team(&self, event: &str, user: Option<&str>, team_id: &str, props: Value) {
        let mut p = match props {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        p.insert("team".into(), Self::who(Some(team_id)).into());
        self.track(event, user, Value::Object(p));
    }

    /// The teams, so a box's events say whether it's a team's hub.
    pub fn know_teams(&self, teams: crate::teams::Teams) {
        let _ = self.teams.set(teams);
    }

    fn is_hub(&self, user_id: &str) -> bool {
        self.teams.get().is_some_and(|t| t.is_hub(user_id).unwrap_or(false))
    }

    /// A sign-in step (`grid_auth_started` / `_finished` / `_failed`), as the page's visitor. Hosted grid only.
    pub fn funnel(&self, event: &str, visitor: Option<String>, props: Value) {
        if self.pages {
            self.send(event, visitor.unwrap_or_else(|| "grid-anonymous".into()), props);
        }
    }

    /// An audit row (`accounts.rs`) that is one of the events above.
    pub fn audit(&self, user: Option<&str>, action: &str, provider: &str) {
        if let Some(e) = audit_event(action) {
            self.track(e, user, json!({ "provider": provider }));
        }
    }

    /// A box changed state (hostd's change events): started (and how long it took), stopped (why, after how
    /// long) or failed to start. `now_ms`: the grid's clock.
    pub fn box_change(&self, c: &BoxChange, now_ms: i64) {
        let id = c.user.id.as_str();
        let sandbox = json!(c.user.sandbox.is_some());
        // read only when it's sent (a start or a stop): one indexed lookup
        let hub = || json!(c.user.sandbox.is_none() && self.on && self.is_hub(id));
        let mut starting = self.starting.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match c.state {
            BoxState::Starting => {
                starting.insert(id.to_owned(), now_ms);
            }
            BoxState::Running if c.event == "woke" => {
                let ms = starting.remove(id).map(|t| now_ms - t);
                drop(starting);
                self.track("grid_box_started", Some(id), json!({ "ms": ms, "sandbox": sandbox, "hub": hub() }));
            }
            BoxState::Stopped if matches!(c.event.as_str(), "failed" | "wake failed") => {
                starting.remove(id);
                drop(starting);
                self.track("grid_box_failed", Some(id), json!({ "sandbox": sandbox, "hub": hub() }));
            }
            BoxState::Stopped => {
                starting.remove(id);
                drop(starting);
                if let Some(t) = c.started_at {
                    let minutes = (c.stopped_at.unwrap_or(now_ms) - t) / 60_000;
                    self.track(
                        "grid_box_stopped",
                        Some(id),
                        json!({ "reason": stop_reason(&c.event), "minutes": minutes, "sandbox": sandbox, "hub": hub() }),
                    );
                }
            }
            _ => {}
        }
    }

    /// The events waiting to go, taken (what a flush sends; tests read it).
    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// Sends what's waiting, in the background (nothing outside a tokio runtime, nothing when off).
    pub fn flush(&self) {
        let (Some(client), Ok(rt)) = (self.client.clone(), tokio::runtime::Handle::try_current()) else { return };
        let (batch, url) = (self.take(), self.batch_url.clone());
        if batch.is_empty() {
            return;
        }
        rt.spawn(async move {
            let body = json!({ "api_key": KEY, "batch": batch });
            if let Err(e) = client.post(&url).timeout(std::time::Duration::from_secs(10)).json(&body).send().await {
                tracing::debug!("grid: usage stats not sent: {e}");
            }
        });
    }

    /// Every 15 s, what's waiting goes; box changes are followed as they come. Started once, with the grid.
    pub fn run(self: &Arc<Self>, mut changes: tokio::sync::broadcast::Receiver<BoxChange>, clock: crate::clock::SharedClock) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
        if !self.on {
            return;
        }
        let me = self.clone();
        rt.spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(FLUSH_S));
            loop {
                tokio::select! {
                    _ = tick.tick() => me.flush(),
                    c = changes.recv() => match c {
                        Ok(c) => me.box_change(&c, clock.now_ms()),
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    },
                }
            }
            me.flush();
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod team_tests {
    use std::sync::Arc;

    use super::*;
    use crate::boxhost::BoxUserWire;
    use crate::clock::ManualClock;
    use crate::db::Db;

    fn on() -> GridTelemetry {
        GridTelemetry::new(Some(true), "grid.example", &Env::new())
    }

    /// ADR-0149: a team's events name it by a hash only, as a person is: no slug, no name.
    #[test]
    fn a_team_event_says_its_team_as_a_hash_and_fixed_values_only() {
        let t = on();
        t.team("grid_team_key_created", Some("u_ada"), "t_acme", json!({ "rights": "deploy" }));
        let sent = t.take();
        assert_eq!(sent.len(), 1);
        let p = &sent[0]["properties"];
        assert_eq!(sent[0]["event"], "grid_team_key_created");
        assert_eq!((p["rights"].as_str(), p["team"].as_str()), (Some("deploy"), Some(GridTelemetry::who(Some("t_acme")).as_str())));
        assert_eq!(p["distinct_id"].as_str(), Some(GridTelemetry::who(Some("u_ada")).as_str()));
        assert!(!sent[0].to_string().contains("acme\"") && !sent[0].to_string().contains("u_ada"), "{}", sent[0]);
        let off = GridTelemetry::new(None, "grid.example", &Env::new());
        off.team("grid_team_created", Some("u_ada"), "t_acme", json!({}));
        assert!(off.take().is_empty(), "a grid with telemetry off sends nothing");
    }

    #[test]
    fn a_deploys_changes_are_a_bucket() {
        let b: Vec<&str> = [0, 1, 2, 5, 6, 400].iter().map(|n| changes_bucket(*n)).collect();
        assert_eq!(b, ["0", "1", "2-5", "2-5", "6+", "6+"]);
    }

    /// A hub's box starting and stopping says `hub`, so hubs are told from people's boxes.
    #[test]
    fn a_hubs_box_events_say_hub() {
        let db = Arc::new(Db::memory().unwrap());
        let clock = ManualClock::new(1_000);
        let teams = crate::teams::Teams { db: db.clone(), clock: clock.clone() };
        let accounts = crate::accounts::Accounts { db, clock, telemetry: None };
        let ada = accounts.dev_user("ada").unwrap();
        teams.create(&ada, "acme", "").unwrap();
        let hub = teams.hub("acme").unwrap().unwrap();
        let t = on();
        t.know_teams(teams);
        let change = |id: &str, state, event: &str| BoxChange {
            user: BoxUserWire { id: id.into(), handle: "x".into(), sandbox: None, owner: None },
            state,
            event: event.into(),
            started_at: Some(0),
            stopped_at: Some(60_000),
            next_wake_at: None,
            last_active_at: None,
            error: String::new(),
        };
        for id in [hub.user_id.as_str(), ada.id.as_str()] {
            t.box_change(&change(id, BoxState::Starting, "starting"), 0);
            t.box_change(&change(id, BoxState::Running, "woke"), 10);
            t.box_change(&change(id, BoxState::Stopped, "idle"), 60_000);
        }
        let hubs: Vec<(String, bool)> =
            t.take().iter().map(|e| (e["event"].as_str().unwrap().to_owned(), e["properties"]["hub"].as_bool().unwrap())).collect();
        assert_eq!(
            hubs,
            [
                ("grid_box_started".into(), true),
                ("grid_box_stopped".into(), true),
                ("grid_box_started".into(), false),
                ("grid_box_stopped".into(), false)
            ]
        );
    }
}
