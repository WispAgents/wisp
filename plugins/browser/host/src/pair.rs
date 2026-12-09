//! Pairing a browser (ADR-0191 §2). The extension asks (`POST /api/browser/pair`, an open route that checks its own
//! caller: an extension's Origin), wisp shows the request with its code, the person at wisp allows it, and the
//! extension collects its key once (`GET /api/browser/pair/:id` with the request's own secret). The key lives in
//! `secrets.json`; the browser speaks with `custom:browser-<id>`, which opens only what `BROWSER_ALLOW` lists.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use wisp_browser_api::{BROWSER_ALLOW, PairRow, PairState, set_id};
use wisp_browser_core as core;
use wisp_kernel::http::{Request, Response};
use wisp_kernel::{CapabilitySet, Ctx, Result, WireError};

use crate::{State, lock, store};

/// A long poll for the answer waits at most this long.
const WAIT: Duration = Duration::from_secs(25);

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// `n` random bytes as hex (`rand`'s thread RNG is a CSPRNG seeded from the OS).
pub(crate) fn random_hex(n: usize) -> String {
    let bytes: Vec<u8> = (0..n).map(|_| rand::random::<u8>()).collect();
    hex(&bytes)
}

/// Equal without saying where they differ.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn answer(status: u16, body: Value) -> Response {
    Response::Json { status, body }
}

fn secret_key(id: &str) -> String {
    format!("browser/{id}")
}

/// The set and key a paired browser speaks with, loaded into the kernel (memory only: again at every start).
pub(crate) fn grant(ctx: &Ctx, id: &str, key: &str) -> Result<()> {
    ctx.define_capability(&CapabilitySet {
        id: set_id(id),
        allow: BROWSER_ALLOW.iter().map(|s| (*s).to_owned()).collect(),
        ..CapabilitySet::default()
    })?;
    ctx.define_capability_key(&set_id(id), key)
}

/// `POST /api/browser/pair` `{ name }`: a browser asks. Answers its id, the code to show and its own secret.
pub(crate) async fn ask(ctx: Ctx, st: Arc<State>, req: Request) -> Result<Response> {
    let origin = req.header("origin").unwrap_or_default().to_owned();
    if !core::extension_origin(&origin) {
        return Ok(answer(403, json!({ "error": "Only the wisp for Chrome extension may ask to pair." })));
    }
    let now = st.now();
    let store = st.store()?;
    let rows = store::pairs(&store).await.map_err(|e| WireError::internal(e.to_string()))?;
    if let Err(why) = core::may_ask(st.on(), &rows, now) {
        return Ok(answer(409, json!({ "error": why })));
    }
    let name: String =
        req.json::<Value>().ok().and_then(|v| v.get("name").and_then(Value::as_str).map(|s| core::part(s, 60))).unwrap_or_default();
    let p = PairRow {
        id: random_hex(8),
        name: if name.is_empty() { "Chrome".into() } else { name },
        origin,
        state: PairState::Pending,
        code: core::code_of(rand::random::<u32>()),
        created_at: now,
        last_used: 0,
    };
    let secret = random_hex(32);
    lock(&st.claims).insert(p.id.clone(), secret.clone());
    store::put(&store, &p).await.map_err(|e| WireError::internal(e.to_string()))?;
    st.changed.notify_waiters();
    tracing::info!(pair = %p.id, "browser: a browser asks to pair");
    let _ = ctx;
    Ok(answer(200, json!({ "id": p.id, "code": p.code, "secret": secret })))
}

/// `GET /api/browser/pair/:id?wait=1` with `x-wisp-pair-secret`: where the request stands; the key once, when allowed.
pub(crate) async fn claim(ctx: Ctx, st: Arc<State>, req: Request) -> Result<Response> {
    let id = req.param("id").unwrap_or_default().to_owned();
    let given = req.header("x-wisp-pair-secret").unwrap_or_default().to_owned();
    let origin = req.header("origin").unwrap_or_default().to_owned();
    let gone = || answer(404, json!({ "error": "No such request: ask again from Chrome." }));
    let want = lock(&st.claims).get(&id).cloned();
    let Some(want) = want.filter(|w| same(w, &given)) else {
        return Ok(gone());
    };
    let store = st.store()?;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        // armed before the read, so an Allow between the read and the wait still wakes it
        let notified = st.changed.notified();
        let p = store::pairs(&store).await.map_err(|e| WireError::internal(e.to_string()))?.into_iter().find(|p| p.id == id);
        let Some(mut p) = p else {
            lock(&st.claims).remove(&id);
            return Ok(gone());
        };
        if !origin.is_empty() && p.origin != origin {
            return Ok(gone());
        }
        let now = st.now();
        match p.state {
            PairState::Allowed => {
                let key = wisp_kernel::services::secrets(&ctx)?.get(&secret_key(&id)).await?.unwrap_or_default();
                if key.is_empty() {
                    return Ok(gone());
                }
                p.state = PairState::Paired;
                p.last_used = now;
                store::put(&store, &p).await.map_err(|e| WireError::internal(e.to_string()))?;
                lock(&st.claims).remove(&id);
                drop(want);
                return Ok(answer(200, json!({ "state": "paired", "key": key, "id": id })));
            }
            PairState::Denied => {
                store::del(&store, &id).await.map_err(|e| WireError::internal(e.to_string()))?;
                lock(&st.claims).remove(&id);
                return Ok(answer(200, json!({ "state": "denied" })));
            }
            PairState::Paired => return Ok(gone()),
            PairState::Pending if core::stale(&p, now) => {
                store::del(&store, &id).await.map_err(|e| WireError::internal(e.to_string()))?;
                lock(&st.claims).remove(&id);
                return Ok(answer(200, json!({ "state": "expired" })));
            }
            PairState::Pending => {}
        }
        if req.query("wait").is_none() || tokio::time::Instant::now() >= deadline {
            return Ok(answer(200, json!({ "state": "pending", "code": p.code })));
        }
        let _ = tokio::time::timeout_at(deadline, notified).await;
    }
}

/// Only the person at wisp's own screen answers a request (never an agent, a key or a hub member).
fn at_the_screen(call: &wisp_kernel::Call) -> Result<()> {
    let set = call.caller().set.as_str();
    if set == "user:full" || set == "box" || set == "box:sandboxes" {
        Ok(())
    } else {
        Err(WireError::forbidden("Only the person at wisp's screen lets a browser in."))
    }
}

pub(crate) async fn allow(ctx: Ctx, st: Arc<State>, call: wisp_kernel::Call, id: String) -> Result<PairRow> {
    at_the_screen(&call)?;
    let store = st.store()?;
    let now = st.now();
    let mut p = store::pairs(&store)
        .await
        .map_err(|e| WireError::internal(e.to_string()))?
        .into_iter()
        .find(|p| p.id == id && core::waiting(p, now))
        .ok_or_else(|| WireError::not_found("That request is gone: ask again from Chrome."))?;
    let key = random_hex(32);
    wisp_kernel::services::secrets(&ctx)?.set(&secret_key(&id), &key).await?;
    grant(&ctx, &id, &key)?;
    p.state = PairState::Allowed;
    store::put(&store, &p).await.map_err(|e| WireError::internal(e.to_string()))?;
    st.changed.notify_waiters();
    tracing::info!(pair = %id, "browser: allowed");
    Ok(p)
}

pub(crate) async fn deny(st: Arc<State>, call: wisp_kernel::Call, id: String) -> Result<()> {
    at_the_screen(&call)?;
    let store = st.store()?;
    let mut p = store::pairs(&store)
        .await
        .map_err(|e| WireError::internal(e.to_string()))?
        .into_iter()
        .find(|p| p.id == id && p.state == PairState::Pending)
        .ok_or_else(|| WireError::not_found("That request is gone."))?;
    p.state = PairState::Denied;
    store::put(&store, &p).await.map_err(|e| WireError::internal(e.to_string()))?;
    st.changed.notify_waiters();
    Ok(())
}

/// Removes a browser: its set and key leave the kernel, its key leaves the secrets file, its row goes.
pub(crate) async fn revoke(ctx: &Ctx, st: &State, id: &str) -> Result<()> {
    let store = st.store()?;
    let known = store::pairs(&store).await.map_err(|e| WireError::internal(e.to_string()))?.into_iter().any(|p| p.id == id);
    if !known {
        return Err(WireError::not_found(format!("No paired browser {id}")));
    }
    let _ = ctx.remove_capability(&set_id(id));
    wisp_kernel::services::secrets(ctx)?.delete(&secret_key(id)).await?;
    store::del(&store, id).await.map_err(|e| WireError::internal(e.to_string()))?;
    lock(&st.claims).remove(id);
    st.changed.notify_waiters();
    tracing::info!(pair = %id, "browser: removed");
    Ok(())
}

/// At start: every paired browser speaks again; a request in flight can't be collected any more (its secret was in
/// memory), so it goes, as does a paired browser whose key is missing.
pub(crate) async fn load(ctx: &Ctx, st: &State) -> Result<()> {
    let store = st.store()?;
    let secrets = wisp_kernel::services::secrets(ctx)?;
    for p in store::pairs(&store).await.map_err(|e| WireError::internal(e.to_string()))? {
        let key = if p.state == PairState::Paired { secrets.get(&secret_key(&p.id)).await?.unwrap_or_default() } else { String::new() };
        if key.is_empty() {
            let _ = secrets.delete(&secret_key(&p.id)).await;
            store::del(&store, &p.id).await.map_err(|e| WireError::internal(e.to_string()))?;
        } else {
            grant(ctx, &p.id, &key)?;
        }
    }
    Ok(())
}
