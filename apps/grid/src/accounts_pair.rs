//! *Add to your phone* through the grid (ADR-0161): wisp on a computer that is signed in asks for a one-time pairing
//! code (`POST /api/device/pair`) and shows it as a QR; the phone app redeems it (`POST /api/device/pair/redeem`) for
//! a device token of its own, so one scan signs the phone in with no browser. The code is a credential while it lives,
//! so it is kept as its SHA-256 only, used once, dead after [`PAIR_TTL_MS`], and a computer has few live at once.
//! The phone's device shows on the account page like any other and is removed the same way.
use rusqlite::{OptionalExtension, params};
use serde_json::json;

use super::{Accounts, hex_id, sha256_hex, token};
use crate::error::{Result, bad};
use crate::rows::{DeviceRow, UserRow};

/// How long a pairing code shown as a QR may be scanned.
pub const PAIR_TTL_MS: i64 = 2 * 60_000;
/// Codes waiting at once for one account (a fresh QR each time the pane opens, or its Re-check).
pub const LIVE_PAIRS_PER_USER: i64 = 5;

impl Accounts {
    /// A new pairing code for `user`, asked by their `device`: the code (shown once, kept hashed) and when it dies.
    pub fn pair_code(&self, user: &UserRow, device: &DeviceRow) -> Result<(String, i64)> {
        let now = self.now();
        let code = token("wgp_");
        let live: i64 = self.db.with(|c| {
            c.execute("DELETE FROM device_pairings WHERE expires_at < ?1", [now])?;
            c.query_row("SELECT count(*) FROM device_pairings WHERE user_id = ?1 AND consumed_at IS NULL", [&user.id], |r| r.get(0))
        })?;
        if live >= LIVE_PAIRS_PER_USER {
            return Err(bad("Too many phone codes waiting. Wait two minutes, then show the code again.", 429));
        }
        let expires = now + PAIR_TTL_MS;
        self.db.with(|c| {
            c.execute(
                "INSERT INTO device_pairings (code_hash, user_id, from_device, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![sha256_hex(&code), user.id, device.id, now, expires],
            )
        })?;
        Ok((code, expires))
    }

    /// The phone redeems `code`: a new device named `name` for the account that made it, once. `None` for a code that
    /// is unknown, used or expired (the phone says to show a fresh one).
    pub fn pair_redeem(&self, code: &str, name: &str) -> Result<Option<(String, UserRow)>> {
        let code = code.trim();
        if !code.starts_with("wgp_") {
            return Ok(None);
        }
        let n: String = name.trim().chars().take(60).collect();
        let n = if n.is_empty() { "Phone".to_owned() } else { n };
        let now = self.now();
        let t = token("wgd_");
        let id = hex_id(12);
        // the consume and the device go together: two phones racing on one code get one device, never two
        let uid: Option<String> = self.db.tx(|tx| {
            let uid: Option<(String, String)> = tx
                .query_row(
                    "UPDATE device_pairings SET consumed_at = ?1 WHERE code_hash = ?2 AND consumed_at IS NULL AND expires_at >= ?1 RETURNING user_id, from_device",
                    params![now, sha256_hex(code)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((uid, from)) = uid else { return Ok(None) };
            tx.execute(
                "INSERT INTO devices (id, user_id, name, token_hash, created_at, last_seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![id, uid, n, sha256_hex(&t), now],
            )?;
            crate::rows::find::audit(tx, Some(&uid), "device.pair", Some(&json!({ "id": id, "from": from })), now)?;
            Ok(Some(uid))
        })?;
        let Some(uid) = uid else { return Ok(None) };
        let user = self.user_by_id(&uid)?.filter(|u| u.disabled == 0).ok_or_else(|| bad("That account is gone.", 410))?;
        Ok(Some((t, user)))
    }
}
