//! A computer's live guest links (ADR-0181): `https://<computer>--<handle>.<domain>/_guest/<token>`, made by wisp on that
//! computer for one of its tasks. A guest with the link watches that task live, in one browser, for 24 hours.
//!
//! Like a trigger URL (`hooks.rs`): the token (256 random bits) is said once, in the answer that made it; the grid keeps
//! its SHA-256 and its last four characters, never the token. The first browser that opens the link is the only one:
//! its own secret's hash is `bound`. Unknown, revoked, expired, another computer's, a disabled person's: the same
//! nothing. Making a link revokes the computer's other live links for that task.
use std::sync::Arc;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

use crate::clock::SharedClock;
use crate::db::Db;
use crate::error::{Result, bad};

pub const PREFIX: &str = "wgg_";
/// What a browser keeps to say it's the one that opened a link.
pub const COOKIE: &str = "wisp_guest";
/// A link lives a day.
pub const LIFE_MS: i64 = 86_400_000;
/// Live links one computer may hold at once.
pub const MAX_LIVE: i64 = 20;
/// Makes a user may ask for in a minute.
pub const CREATES_PER_MINUTE: usize = 30;
/// Requests one address may make to guest links in a minute, and one link may take from everyone.
pub const PER_IP_PER_MINUTE: usize = 120;
pub const PER_LINK_PER_MINUTE: usize = 600;
/// A task id as wisp gives it: opaque to the grid, bounded.
const TASK_MAX: usize = 200;

/// A link as every answer shows it: never the token, never a hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestView {
    pub id: String,
    pub task: String,
    pub hint: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub opened_at: Option<i64>,
}

/// What a live token opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    pub id: String,
    pub user_id: String,
    pub computer_id: String,
    /// the hash of the browser secret that opened it, once one did
    pub bound: Option<String>,
}

/// Whether this browser may use the link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Browser {
    /// it's the one that opened it
    Same,
    /// nobody had: this one is now, with this secret to keep (the cookie's value)
    First(String),
    /// another browser opened it
    Other,
}

#[derive(Debug, Clone)]
pub struct Guests {
    pub db: Arc<Db>,
    pub clock: SharedClock,
}

/// A token as the grid makes them: anything else opens nothing, without asking the db.
pub fn is_token(t: &str) -> bool {
    t.len() == PREFIX.len() + 43 && t.starts_with(PREFIX) && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A task id as given: trimmed, 1–200 printable characters.
pub fn task_id(v: Option<&serde_json::Value>) -> Result<String> {
    let t = v.and_then(serde_json::Value::as_str).map(str::trim).unwrap_or_default();
    if t.is_empty() || t.len() > TASK_MAX || t.chars().any(char::is_control) {
        return Err(bad("Name the task this link shows.", 400));
    }
    Ok(t.to_owned())
}

/// `/_guest/<token>[/events|/send]`: the token and what's asked of it (`""`, `events`, `send`); None for any other path.
pub fn path_of(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/_guest/")?;
    let (token, what) = rest.split_once('/').unwrap_or((rest, ""));
    matches!(what, "" | "events" | "send").then_some((token, what))
}

/// The browser's secret from its `Cookie:` header.
pub fn cookie_of(header: &str) -> Option<&str> {
    header.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == COOKIE).map(|(_, v)| v.trim())
}

/// The `Set-Cookie:` that binds this browser: host-only, guest paths only, a day.
pub fn set_cookie(secret: &str) -> String {
    format!("{COOKIE}={secret}; Path=/_guest/; Max-Age=86400; HttpOnly; Secure; SameSite=Strict")
}

impl Guests {
    fn now(&self) -> i64 {
        self.clock.now_ms()
    }

    /// A new link for `task` on `computer_id` (one of `user_id`'s): its view and the token, never seen again. The
    /// computer's other live links for that task are revoked. 409 past [`MAX_LIVE`].
    pub fn create(&self, user_id: &str, computer_id: &str, task: &str) -> Result<(GuestView, String)> {
        let token = crate::accounts::token(PREFIX);
        let now = self.now();
        let view = GuestView {
            id: crate::secrets::hex(&rand::random::<[u8; 6]>()),
            task: task.to_owned(),
            hint: token[token.len().saturating_sub(4)..].to_owned(),
            created_at: now,
            expires_at: now + LIFE_MS,
            opened_at: None,
        };
        self.db.tx(|tx| {
            let replaced = tx.execute(
                "UPDATE guest_links SET revoked_at = ?1 WHERE computer_id = ?2 AND task = ?3 AND revoked_at IS NULL",
                params![now, computer_id, task],
            )?;
            let live: i64 = tx.query_row(
                "SELECT COUNT(*) FROM guest_links WHERE computer_id = ?1 AND revoked_at IS NULL AND expires_at > ?2",
                params![computer_id, now],
                |r| r.get(0),
            )?;
            if live >= MAX_LIVE {
                return Err(bad(format!("This computer has {MAX_LIVE} live guest links, the most a grid keeps. Stop one first."), 409));
            }
            tx.execute(
                "INSERT INTO guest_links (id, user_id, computer_id, task, token_hash, hint, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![view.id, user_id, computer_id, task, crate::secrets::sha256(&token), view.hint, now, view.expires_at],
            )?;
            crate::rows::find::audit(tx, Some(user_id), "guest.made", Some(&json!({ "id": view.id, "replaced": replaced })), now)?;
            Ok(())
        })?;
        Ok((view, token))
    }

    /// What a live token opens; None for anything else (unknown, revoked, expired, its user disabled).
    pub fn check(&self, token: &str) -> Result<Option<Guest>> {
        type Row = (String, String, String, Option<String>, i64, Option<i64>);
        if !is_token(token) {
            return Ok(None);
        }
        let row: Option<Row> = self.db.with(|c| {
            c.query_row(
                "SELECT g.id, g.user_id, g.computer_id, g.bound, g.expires_at, g.revoked_at
                 FROM guest_links g JOIN users u ON u.id = g.user_id WHERE g.token_hash = ?1 AND u.disabled = 0",
                [crate::secrets::sha256(token)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()
        })?;
        let Some((id, user_id, computer_id, bound, expires_at, None)) = row else { return Ok(None) };
        if expires_at <= self.now() {
            return Ok(None);
        }
        Ok(Some(Guest { id, user_id, computer_id, bound }))
    }

    /// Whether the browser with `secret` (its cookie, if any) may use link `g`: the first one to ask binds it, in one
    /// UPDATE, so two first opens at once bind one. `ip` goes to the audit row (never the token).
    pub fn browser(&self, g: &Guest, secret: Option<&str>, ip: &str) -> Result<Browser> {
        if let Some(b) = &g.bound {
            return Ok(if secret.is_some_and(|s| crate::secrets::sha256(s) == *b) { Browser::Same } else { self.refused(g, ip)? });
        }
        let fresh = crate::secrets::b64u(rand::random::<[u8; 32]>());
        let now = self.now();
        let won = self.db.tx(|tx| {
            let n = tx.execute(
                "UPDATE guest_links SET bound = ?1, opened_at = ?2 WHERE id = ?3 AND bound IS NULL",
                params![crate::secrets::sha256(&fresh), now, g.id],
            )?;
            if n > 0 {
                crate::rows::find::audit(tx, Some(&g.user_id), "guest.bound", Some(&json!({ "id": g.id, "ip": ip })), now)?;
            }
            Ok(n > 0)
        })?;
        if won { Ok(Browser::First(fresh)) } else { self.refused(g, ip) }
    }

    fn refused(&self, g: &Guest, ip: &str) -> Result<Browser> {
        let now = self.now();
        self.db.with(|c| crate::rows::find::audit(c, Some(&g.user_id), "guest.refused", Some(&json!({ "id": g.id, "ip": ip })), now))?;
        Ok(Browser::Other)
    }

    /// A computer's live links, newest first.
    pub fn list(&self, computer_id: &str) -> Result<Vec<GuestView>> {
        let now = self.now();
        self.db.with(|c| {
            let mut s = c.prepare_cached(
                "SELECT id, task, hint, created_at, expires_at, opened_at FROM guest_links
                 WHERE computer_id = ?1 AND revoked_at IS NULL AND expires_at > ?2 ORDER BY created_at DESC, rowid DESC",
            )?;
            let rows = s.query_map(params![computer_id, now], |r| {
                Ok(GuestView {
                    id: r.get(0)?,
                    task: r.get(1)?,
                    hint: r.get(2)?,
                    created_at: r.get(3)?,
                    expires_at: r.get(4)?,
                    opened_at: r.get(5)?,
                })
            })?;
            rows.collect()
        })
    }

    /// Revokes one of a computer's links: false when there's no such live link on it.
    pub fn revoke(&self, user_id: &str, computer_id: &str, id: &str) -> Result<bool> {
        if !is_id(id) {
            return Ok(false);
        }
        let now = self.now();
        self.db.tx(|tx| {
            let n = tx.execute(
                "UPDATE guest_links SET revoked_at = ?1 WHERE id = ?2 AND computer_id = ?3 AND user_id = ?4 AND revoked_at IS NULL",
                params![now, id, computer_id, user_id],
            )?;
            if n > 0 {
                crate::rows::find::audit(tx, Some(user_id), "guest.revoked", Some(&json!({ "id": id })), now)?;
            }
            Ok(n > 0)
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::accounts::{Accounts, Poll};
    use crate::clock::ManualClock;

    fn setup() -> (Guests, Arc<ManualClock>, String, String) {
        let db = Arc::new(Db::memory().unwrap());
        let clock = ManualClock::new(1_000_000);
        let accounts = Accounts { db: db.clone(), clock: clock.clone(), telemetry: None };
        let ada = accounts.dev_user("ada").unwrap();
        let code = accounts.device_code("studio").unwrap();
        accounts.decide(code["user_code"].as_str().unwrap(), &ada.id, true).unwrap();
        let Poll::Token { token, .. } = accounts.poll(code["device_code"].as_str().unwrap()).unwrap() else { unreachable!() };
        let (_, dev) = accounts.device(&token).unwrap().unwrap();
        let c = accounts.add_computer(&ada, &dev, "studio").unwrap();
        (Guests { db, clock: clock.clone() }, clock, ada.id, c.id)
    }

    fn audit(g: &Guests) -> Vec<String> {
        g.db.with(|c| {
            let mut s = c.prepare("SELECT action || ' ' || COALESCE(meta, '') FROM audit ORDER BY id")?;
            let r = s.query_map([], |r| r.get(0))?;
            r.collect()
        })
        .unwrap()
    }

    #[test]
    fn a_token_is_said_once_kept_as_its_hash_and_opens_its_link() {
        let (g, _, ada, comp) = setup();
        let (v, token) = g.create(&ada, &comp, "local:s1").unwrap();
        assert!(is_token(&token), "{token}");
        assert_eq!(v.expires_at - v.created_at, LIFE_MS);
        let kept: String = g.db.with(|c| c.query_row("SELECT token_hash FROM guest_links", [], |r| r.get(0))).unwrap();
        assert_eq!(kept, crate::secrets::sha256(&token));
        assert!(!audit(&g).concat().contains(&token[4..]), "the token is in no audit row");
        let got = g.check(&token).unwrap().unwrap();
        assert_eq!((got.computer_id.as_str(), got.user_id.as_str(), got.bound), (comp.as_str(), ada.as_str(), None));
        let mut flipped = token.clone();
        flipped.pop();
        flipped.push(if token.ends_with('A') { 'B' } else { 'A' });
        assert!(g.check(&flipped).unwrap().is_none(), "one character off opens nothing");
        assert!(g.check("local:s1").unwrap().is_none(), "a task id is never a token");
    }

    #[test]
    fn guest_links_end_after_a_day() {
        let (g, clock, ada, comp) = setup();
        let (_, token) = g.create(&ada, &comp, "local:s1").unwrap();
        clock.advance(LIFE_MS - 1);
        assert!(g.check(&token).unwrap().is_some());
        clock.advance(1);
        assert!(g.check(&token).unwrap().is_none(), "expired");
        assert_eq!(g.list(&comp).unwrap().len(), 0);
    }

    #[test]
    fn a_link_opens_in_one_browser_only() {
        let (g, _, ada, comp) = setup();
        let (v, token) = g.create(&ada, &comp, "local:s1").unwrap();
        let link = g.check(&token).unwrap().unwrap();
        let Browser::First(secret) = g.browser(&link, None, "1.2.3.4").unwrap() else { panic!("the first browser binds it") };
        let link = g.check(&token).unwrap().unwrap();
        assert_eq!(g.browser(&link, Some(&secret), "1.2.3.4").unwrap(), Browser::Same);
        assert_eq!(g.browser(&link, None, "5.6.7.8").unwrap(), Browser::Other, "a second browser, no cookie");
        assert_eq!(g.browser(&link, Some("forged"), "5.6.7.8").unwrap(), Browser::Other, "a second browser, another cookie");
        let a = audit(&g);
        assert!(a.iter().any(|r| r.starts_with("guest.bound") && r.contains(&v.id)), "{a:?}");
        assert_eq!(a.iter().filter(|r| r.starts_with("guest.refused")).count(), 2, "{a:?}");
        assert!(g.list(&comp).unwrap()[0].opened_at.is_some());
    }

    #[test]
    fn two_first_opens_bind_one() {
        let (g, _, ada, comp) = setup();
        let (_, token) = g.create(&ada, &comp, "local:s1").unwrap();
        // both read it unbound, then both try to bind
        let a = g.check(&token).unwrap().unwrap();
        let b = g.check(&token).unwrap().unwrap();
        assert!(matches!(g.browser(&a, None, "1.1.1.1").unwrap(), Browser::First(_)));
        assert_eq!(g.browser(&b, None, "2.2.2.2").unwrap(), Browser::Other);
    }

    #[test]
    fn one_live_link_per_task_and_revoke_once() {
        let (g, _, ada, comp) = setup();
        let (first, old) = g.create(&ada, &comp, "local:s1").unwrap();
        let (_, other_task) = g.create(&ada, &comp, "local:s2").unwrap();
        let (second, new) = g.create(&ada, &comp, "local:s1").unwrap();
        assert!(g.check(&old).unwrap().is_none(), "a new link replaces the old");
        assert!(g.check(&new).unwrap().is_some() && g.check(&other_task).unwrap().is_some());
        assert!(!g.revoke(&ada, &comp, &first.id).unwrap(), "already ended");
        assert!(!g.revoke(&ada, "another-computer", &second.id).unwrap(), "not that computer's");
        assert!(!g.revoke("someone", &comp, &second.id).unwrap(), "not their computer");
        assert!(g.revoke(&ada, &comp, &second.id).unwrap());
        assert!(!g.revoke(&ada, &comp, &second.id).unwrap(), "once");
        assert!(g.check(&new).unwrap().is_none());
        assert!(!g.revoke(&ada, &comp, "../x").unwrap());
    }

    #[test]
    fn a_computer_holds_twenty_live_links() {
        let (g, clock, ada, comp) = setup();
        for i in 0..MAX_LIVE {
            g.create(&ada, &comp, &format!("t{i}")).unwrap();
        }
        assert_eq!(g.create(&ada, &comp, "one-too-many").map_err(|e| e.status()).err(), Some(409));
        assert!(g.create(&ada, &comp, "t3").is_ok(), "replacing one of its own is room");
        clock.advance(LIFE_MS);
        assert!(g.create(&ada, &comp, "after-a-day").is_ok(), "expired ones don't count");
    }

    #[test]
    fn paths_and_cookies() {
        assert_eq!(path_of("/_guest/wgg_x"), Some(("wgg_x", "")));
        assert_eq!(path_of("/_guest/wgg_x/events"), Some(("wgg_x", "events")));
        assert_eq!(path_of("/_guest/wgg_x/send"), Some(("wgg_x", "send")));
        assert_eq!(path_of("/_guest/wgg_x/api/sessions"), None);
        assert_eq!(path_of("/_guest/wgg_x/events/more"), None);
        assert_eq!(path_of("/api/guests"), None);
        assert_eq!(cookie_of("a=1; wisp_guest=abc ; b=2"), Some("abc"));
        assert_eq!(cookie_of("wisp_guestx=abc"), None);
        let c = set_cookie("s");
        assert!(c.contains("HttpOnly") && c.contains("Secure") && c.contains("SameSite=Strict") && !c.contains("Domain"), "{c}");
        assert!(task_id(Some(&json!(""))).is_err() && task_id(Some(&json!("a\nb"))).is_err());
        assert_eq!(task_id(Some(&json!(" local:s1 "))).unwrap(), "local:s1");
    }
}
