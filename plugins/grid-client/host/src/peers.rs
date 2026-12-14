//! The grid's machines as wisp.machines peers (through its commands, as any plugin would): the cloud box
//! (transport `grid`) and the other computers on the account (transport `grid-tunnel`), each with the
//! device token as its secret. This computer's own entry is never added as a peer of itself. With several
//! accounts (ADR-0061) each peer carries the `grid` and `handle` it came from, and every account's computers are
//! listed.
use std::sync::Arc;

use serde_json::{Value, json};
use wisp_kernel::Result;
use wisp_machines_api::{AddArgs, GRID, GRID_TUNNEL};

use crate::calls::{self, Peer};
use crate::net;
use crate::state::St;

/// The origin's host and port (`http://ada.wisp.localhost:8080` → (`ada.wisp.localhost`, 8080)).
pub fn host_port(url: &str) -> (String, u16) {
    let https = url.starts_with("https:");
    let host = net::host_of(url);
    match host.rsplit_once(':') {
        Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) && !p.is_empty() => {
            (h.to_owned(), p.parse().unwrap_or(if https { 443 } else { 80 }))
        }
        _ => (host.to_owned(), if https { 443 } else { 80 }),
    }
}

/// The cloud box's peer among `have`: the one it was, or this account's `grid` peer (this grid, this handle:
/// matched on the grid alone, a second account on it renewed the first's box instead of adding its own).
pub(crate) fn cloud_of<'a>(have: &'a [Peer], prev: &str, grid: &str, handle: &str) -> Option<&'a Peer> {
    have.iter().find(|p| {
        (!prev.is_empty() && p.id == prev) || (p.transport == GRID && p.field("grid") == Some(grid) && p.field("handle") == Some(handle))
    })
}

/// A new cloud box's name: `Cloud`, or `Cloud (<handle>)` when one is called that already (v1 machines.js
/// `addGrid`: a second account's box is told apart in Run on, Machines and every toast).
pub(crate) fn cloud_name(have: &[Peer], handle: &str) -> String {
    if have.iter().any(|p| p.name == "Cloud") { format!("Cloud ({handle})") } else { "Cloud".into() }
}

/// A grid peer's transport fields.
fn data(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, Value> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), json!(v))).collect()
}

/// The cloud box's peer: added, or its token renewed. → its id.
pub async fn cloud_box(st: &Arc<St>, prev: &str, grid: &str, handle: &str, url: &str, token: &str) -> Result<String> {
    let have = calls::peers(&st.ctx).await;
    if let Some(p) = cloud_of(&have, prev, grid, handle) {
        calls::update(&st.ctx, &p.id, AddArgs { token: Some(token.to_owned()), ..AddArgs::default() }).await?;
        return Ok(p.id.clone());
    }
    let (host, port) = host_port(url);
    let add = AddArgs {
        name: Some(cloud_name(&have, handle)),
        transport: Some(GRID.into()),
        address: Some(host),
        port: Some(json!(port)),
        token: Some(token.to_owned()),
        data: data(&[("url", url), ("grid", grid), ("handle", handle)]),
        connect: Some(false),
        ..AddArgs::default()
    };
    let id = calls::add(&st.ctx, add).await?;
    // a cloud computer is watched, not woken, until it's used
    calls::warn("machines.follow (the cloud box)", calls::follow(&st.ctx, &id).await);
    Ok(id)
}

/// How often the account's computers are asked for again: a computer put on the grid elsewhere shows up in Machines and
/// Run on within this, without a restart or a new sign-in (it only synced then, so it never showed).
pub const RESYNC_MS: u64 = 30_000;

/// Asks the grid for every account's computers again every [`RESYNC_MS`], for as long as the plugin runs. Signed out
/// it asks nobody (no account to ask for).
pub async fn keep_in_sync(st: &Arc<St>) {
    let Ok(clock) = st.ctx.clock() else { return };
    loop {
        tokio::select! {
            () = st.ctx.scope().cancelled() => return,
            () = clock.sleep(RESYNC_MS) => {}
        }
        if let Err(e) = sync_computers(st).await {
            tracing::debug!(error = %e.message, "grid-client: the account's computers, again");
        }
    }
}

/// Every account's other computers as `grid-tunnel` peers (new ones added, renamed ones renamed). An account
/// the grid refuses is skipped (logged); the others still sync.
pub async fn sync_computers(st: &Arc<St>) -> Result<usize> {
    let mut n = 0;
    let mut first_err = None;
    for (a, token) in st.signed_in_all().await {
        match sync_account(st, &a, &token).await {
            Ok(k) => n += k,
            Err(e) => {
                tracing::warn!(error = %e.message, grid = %a.grid, "grid-client: an account's computers");
                first_err.get_or_insert(e);
            }
        }
    }
    match first_err {
        Some(e) if n == 0 => Err(e),
        _ => Ok(n),
    }
}

async fn sync_account(st: &Arc<St>, a: &crate::state::Account, token: &str) -> Result<usize> {
    let (status, list) = net::call(&st.http, "GET", &format!("{}/api/computers", a.grid), Some(token), None, &[]).await?;
    if status >= 400 {
        return Err(net::refused(status, &list));
    }
    let have = calls::peers(&st.ctx).await;
    let mut n = 0;
    // v2's grid answers the list, v1's `{ computers: [...] }`
    let listed = list.get("computers").unwrap_or(&list).as_array();
    // a computer removed on the grid (its Home, or Remove from grid on it) leaves this list too; only when the grid
    // answered a list, so a malformed answer never empties it
    if let Some(all) = listed {
        let ids: Vec<&str> = all.iter().filter_map(|c| c.get("id").and_then(Value::as_str)).collect();
        for id in gone(&have, &a.grid, &a.handle, &ids) {
            calls::warn("machines.remove (a computer gone from the grid)", calls::remove(&st.ctx, &id).await);
        }
    }
    for c in listed.into_iter().flatten() {
        let (Some(cid), Some(url)) = (c.get("id").and_then(Value::as_str), c.get("url").and_then(Value::as_str)) else { continue };
        if cid == a.computer_id {
            // this computer: its address on the grid, for one added before wisp kept it (or that the grid moved)
            if url != a.computer_url {
                let (key, cid, url) = (a.key(), cid.to_owned(), url.to_owned());
                st.change(move |x| {
                    x.list.iter_mut().filter(|y| y.key() == key && y.computer_id == cid).for_each(|y| y.computer_url.clone_from(&url));
                })
                .await?;
                crate::view::publish(st);
            }
            continue;
        }
        let name = c.get("name").and_then(Value::as_str).unwrap_or("Computer");
        if let Some(p) = have.iter().find(|p| p.field("computer") == Some(cid) && p.field("grid").is_none_or(|g| g == a.grid)) {
            if p.name != name {
                calls::warn(
                    "machines.update (a computer's name)",
                    calls::update(&st.ctx, &p.id, AddArgs { name: Some(name.to_owned()), ..AddArgs::default() }).await,
                );
            }
            continue;
        }
        let (host, port) = host_port(url);
        let label = c.get("label").and_then(Value::as_str).unwrap_or_default();
        let add = AddArgs {
            name: Some(name.to_owned()),
            transport: Some(GRID_TUNNEL.into()),
            address: Some(host),
            port: Some(json!(port)),
            token: Some(token.to_owned()),
            data: data(&[("url", url), ("grid", &a.grid), ("handle", &a.handle), ("computer", cid), ("label", label)]),
            ..AddArgs::default()
        };
        calls::add(&st.ctx, add).await?;
        n += 1;
    }
    Ok(n)
}

/// This account's computers here that the grid no longer lists: their peer ids. A computer from another account or
/// grid, the cloud box and an SSH machine are never touched.
pub(crate) fn gone(have: &[Peer], grid: &str, handle: &str, listed: &[&str]) -> Vec<String> {
    have.iter()
        .filter(|p| p.field("computer").is_some_and(|cid| !listed.contains(&cid)))
        .filter(|p| p.field("grid") == Some(grid) && p.field("handle").is_none_or(|h| h == handle))
        .map(|p| p.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(id: &str, fields: &[(&str, &str)]) -> Peer {
        Peer {
            id: id.into(),
            name: id.into(),
            transport: GRID_TUNNEL.into(),
            data: fields.iter().map(|(k, v)| ((*k).to_owned(), Value::String((*v).to_owned()))).collect(),
        }
    }

    /// A computer removed on the grid stayed in every other computer's Machines for good (sync only added and
    /// renamed): it goes now, and only this account's computers on this grid are looked at.
    #[test]
    fn a_computer_the_grid_no_longer_lists_goes_and_nothing_else_does() {
        let g = "https://grid.trywisp.dev";
        let have = [
            peer("kept", &[("computer", "c1"), ("grid", g), ("handle", "ada")]),
            peer("removed", &[("computer", "c2"), ("grid", g), ("handle", "ada")]),
            peer("other-account", &[("computer", "c3"), ("grid", g), ("handle", "bob")]),
            peer("other-grid", &[("computer", "c4"), ("grid", "https://grid.example.com"), ("handle", "ada")]),
            peer("cloud", &[("grid", g), ("handle", "ada")]),
            peer("ssh", &[]),
        ];
        assert_eq!(gone(&have, g, "ada", &["c1"]), vec!["removed".to_owned()]);
        assert_eq!(gone(&have, g, "ada", &["c1", "c2"]), Vec::<String>::new());
    }

    /// QA r1 #22: this wisp registered on the grid as "this computer" (it read `$HOSTNAME`, the shell's own, never set
    /// for a server the app starts). It goes by the computer's host name, as v1 did (`os.hostname()`).
    #[test]
    fn this_computer_goes_by_its_host_name() {
        assert_eq!(crate::signin::label_of(Some("Mokhless-MacBook-Pro.local\n")), "Mokhless-MacBook-Pro");
        assert_eq!(crate::signin::label_of(None), "this computer");
    }

    #[test]
    fn origins_split_into_host_and_port() {
        assert_eq!(host_port("http://ada.wisp.localhost:8080"), ("ada.wisp.localhost".into(), 8080));
        assert_eq!(host_port("https://ada.grid.trywisp.dev"), ("ada.grid.trywisp.dev".into(), 443));
    }

    /// machines.list flattens a peer's transport fields (`grid`, not `data.grid`): read by pointer at
    /// `/data/grid`, a renewed sign-in never found its cloud box and computers were added again each sync.
    #[test]
    fn the_cloud_box_and_computers_are_found_by_their_flattened_fields() {
        let peer =
            |id: &str, t: &str, k: &str, v: &str| Peer { id: id.into(), transport: t.into(), data: data(&[(k, v)]), ..Peer::default() };
        let boxed = |id: &str, grid: &str, handle: &str| Peer {
            id: id.into(),
            name: "Cloud".into(),
            transport: GRID.into(),
            data: data(&[("grid", grid), ("handle", handle)]),
        };
        let have = vec![peer("m1", GRID_TUNNEL, "computer", "c1"), boxed("m2", "https://g.test", "ada")];
        assert_eq!(cloud_of(&have, "gone", "https://g.test", "ada").map(|p| p.id.as_str()), Some("m2"));
        assert_eq!(cloud_of(&have, "m1", "https://other.test", "ada").map(|p| p.id.as_str()), Some("m1"), "the one it was");
        assert!(cloud_of(&have, "gone", "https://other.test", "ada").is_none());
    }

    /// A second account on the same grid gets a box of its own, told apart by its handle (v2's first port matched
    /// on the grid alone and renewed the first account's box with the second's token).
    #[test]
    fn a_second_account_on_one_grid_gets_its_own_cloud_box_named_with_its_handle() {
        let have = vec![Peer {
            id: "m2".into(),
            name: "Cloud".into(),
            transport: GRID.into(),
            data: data(&[("grid", "https://g.test"), ("handle", "ada")]),
        }];
        assert!(cloud_of(&have, "", "https://g.test", "bea").is_none());
        assert_eq!(cloud_name(&have, "bea"), "Cloud (bea)");
        assert_eq!(cloud_name(&[], "ada"), "Cloud");
    }
}
