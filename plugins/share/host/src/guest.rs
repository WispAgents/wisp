//! size-ok: one feature end to end (its five commands, the three doors, the stream, the sweep), each a few lines.
//!
//! Live guest links (ADR-0181): one task, watched live by a guest with no account, through the computer's grid address.
//!
//! - `share.guest {session}` makes the link at the grid (`grid-client.guestsCreate`), ends the task's old one, and keeps
//!   the URL in secrets.json under `share/guest/<token hash>` (never in the database, a topic or a log). The task's
//!   `ext["wisp.share.guest"]` ([`Slot`]) carries the link (its id, hash, times) and the guest's Requests, so every
//!   client sees them as they change.
//! - The guest's three doors are open routes, reached through the grid's tunnel as no one: `GET /_guest/:token` (the
//!   page), `GET /_guest/:token/events` (server-sent events: the task as a guest sees it, each time it changes) and
//!   `POST /_guest/:token/send` (a message, kept as a waiting Request: nothing runs). Each hashes the token and answers
//!   only a link live **here** (known, not ended, not past its day, its task not archived, `share.guestLinks` on);
//!   anything else is the same 404.
//! - `share.requestSend` runs a Request as the owner's follow-up in the task's current mode (queued behind a running
//!   turn), `share.requestDismiss` drops it. Stop sharing, a new link, archiving or deleting the task, the switch off and
//!   the day passing end the link, here first, then at the grid.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use wisp_kernel::http::{OPEN, Request as HttpRequest, Response, Route, sse_frame};
use wisp_kernel::{Call, Code, Ctx, Result, Setup, WireError};
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::events::{SessionChanged, SessionDeleted, TurnActivity, TurnEnded, TurnStarted};
use wisp_runtime_api::model::{Session, SessionState};
use wisp_share_api::guest::{GuestArgs, GuestCmd, GuestOf, GuestOfCmd, GuestShared, GuestStop, RequestArgs, RequestDismiss, RequestSend};
use wisp_share_core::Scrub;
use wisp_share_core::guest::{Ended, Link, SENDS_PER_MINUTE, SLOT, Slot, page_view, prompt_of, text_of, turn_view};

use crate::calls;

/// The switch (off by default, D-0023).
pub const SETTING: &str = "share.guestLinks";
/// Where a link's URL is kept, by its token's hash.
const SECRET: &str = "share/guest/";
const OFF: &str = "Live guest links are off. Turn them on in Settings → General → Live guest links.";

/// What the plugin keeps in memory: the live links' tasks by token hash, who is listening to which task, and each
/// link's recent sends (the minute's count).
#[derive(Debug)]
pub(crate) struct Live {
    tasks: Mutex<HashMap<String, String>>,
    changed: tokio::sync::broadcast::Sender<String>,
    sends: Mutex<HashMap<String, Vec<i64>>>,
}

impl Default for Live {
    fn default() -> Self {
        Self { tasks: Mutex::default(), changed: tokio::sync::broadcast::channel(256).0, sends: Mutex::default() }
    }
}

impl Live {
    fn put(&self, hash: &str, session: &str) {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner).insert(hash.to_owned(), session.to_owned());
    }
    fn drop_hash(&self, hash: &str) {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner).remove(hash);
    }
    fn session_of(&self, hash: &str) -> Option<String> {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner).get(hash).cloned()
    }
    fn watched(&self, session: &str) -> bool {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner).values().any(|s| s == session)
    }
    fn hashes(&self) -> Vec<(String, String)> {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|(h, s)| (h.clone(), s.clone())).collect()
    }
    /// One more send on `link` at `now`: false past [`SENDS_PER_MINUTE`] in the last minute.
    fn may_send(&self, link: &str, now: i64) -> bool {
        let mut m = self.sends.lock().unwrap_or_else(PoisonError::into_inner);
        let at = m.entry(link.to_owned()).or_default();
        at.retain(|t| now - t < 60_000);
        if at.len() >= SENDS_PER_MINUTE {
            return false;
        }
        at.push(now);
        true
    }
    fn poke(&self, session: &str) {
        if self.watched(session) {
            let _ = self.changed.send(session.to_owned());
        }
    }
}

/// A token's SHA-256, base64url (the grid keeps the same).
pub(crate) fn hash_of(token: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}

fn now(ctx: &Ctx) -> i64 {
    ctx.clock().map_or(0, |c| c.now_ms())
}

fn on(ctx: &Ctx) -> bool {
    ctx.setting(SETTING).and_then(|v| v.as_bool()) == Some(true)
}

fn slot_of(task: &Session) -> Slot {
    Slot::of(task.ext.get(SLOT).unwrap_or(&Value::Null))
}

/// The task's slot changed by `f`, written only over what was read (compare-and-set), tried again on a race.
async fn edit<T>(ctx: &Ctx, call: &Call, session: &str, mut f: impl FnMut(&mut Slot) -> Option<T>) -> Result<Option<T>> {
    for _ in 0..5 {
        let task = calls::task(ctx, call, session).await?;
        let before = task.ext.get(SLOT).cloned().unwrap_or(Value::Null);
        let mut slot = Slot::of(&before);
        let Some(out) = f(&mut slot) else { return Ok(None) };
        let value = serde_json::to_value(&slot).map_err(|e| WireError::internal(e.to_string()))?;
        let args = rt::SetExtArgs { id: session.into(), plugin: SLOT.into(), value, expect: Some(rt::ExtExpect { value: before }) };
        match ctx.run::<rt::SetExt>(call, args).await {
            Ok(_) => return Ok(Some(out)),
            Err(e) if e.code == Code::Conflict => {}
            Err(e) => return Err(e),
        }
    }
    Err(WireError::conflict("The task changed too often meanwhile: try again."))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Kept {
    session: String,
    id: String,
    url: String,
}

async fn kept(ctx: &Ctx, hash: &str) -> Option<Kept> {
    let raw = wisp_kernel::services::secrets(ctx).ok()?.get(&format!("{SECRET}{hash}")).await.ok()??;
    serde_json::from_str(&raw).ok()
}

async fn forget(ctx: &Ctx, live: &Live, hash: &str) {
    live.drop_hash(hash);
    if let Ok(s) = wisp_kernel::services::secrets(ctx) {
        calls::warn("a guest link's secret wasn't removed", s.delete(&format!("{SECRET}{hash}")).await);
    }
}

/// Takes a link back at the grid; a link the grid no longer has is as good as taken back.
async fn revoke_at_grid(ctx: &Ctx, id: &str) {
    let r = ctx.run::<wisp_grid_client_api::GuestRevoke>(&ctx.root_call(), wisp_grid_client_api::IdArgs { id: id.to_owned() }).await;
    match r {
        Err(e) if e.code != Code::NotFound => tracing::warn!(error = %e.message, "share: a guest link wasn't revoked at the grid"),
        _ => {}
    }
}

/// Ends the task's live link (`why`), here first, then at the grid.
pub(crate) async fn end(ctx: &Ctx, live: &Live, session: &str, why: Ended) -> Result<bool> {
    let at = now(ctx);
    let ended = edit(ctx, &ctx.root_call(), session, |slot| {
        let l = slot.link.clone()?;
        slot.end(why, at).then_some(l)
    })
    .await?;
    let Some(l) = ended else { return Ok(false) };
    forget(ctx, live, &l.hash).await;
    revoke_at_grid(ctx, &l.id).await;
    live.poke_ended(session);
    Ok(true)
}

impl Live {
    /// A stream on `session` hears it changed (and finds its link gone).
    fn poke_ended(&self, session: &str) {
        let _ = self.changed.send(session.to_owned());
    }
}

/// What's missing before this wisp can make a link: '' when nothing is.
async fn needs(ctx: &Ctx) -> String {
    if !on(ctx) {
        return OFF.to_owned();
    }
    match ctx.run::<wisp_grid_client_api::StatusCmd>(&ctx.root_call(), wisp_grid_client_api::NoArgs {}).await {
        Ok(s) if !s.signed_in => "Sign in to wisp Grid first (Settings → Cloud): a guest reaches this task through it.".to_owned(),
        Ok(s) if !s.computer.on => {
            "Put this computer on wisp Grid first (Settings → Cloud, or wisp computer on): a guest reaches this task through it.".to_owned()
        }
        Ok(_) => String::new(),
        Err(_) => "Sign in to wisp Grid first (Settings → Cloud): a guest reaches this task through it.".to_owned(),
    }
}

async fn make(ctx: &Ctx, call: &Call, live: &Live, a: GuestArgs) -> Result<GuestShared> {
    if !on(ctx) {
        return Err(WireError::invalid(OFF));
    }
    let task = calls::task(ctx, call, &a.session).await?;
    if task.archived {
        return Err(WireError::invalid("This task is archived: restore it to share it with a guest."));
    }
    let made = ctx.run::<wisp_grid_client_api::GuestCreate>(call, wisp_grid_client_api::GuestArgs { task: a.session.clone() }).await?;
    let token = made.url.rsplit('/').next().unwrap_or_default();
    let hash = hash_of(token);
    let keep = Kept { session: a.session.clone(), id: made.id.clone(), url: made.url.clone() };
    let secrets = wisp_kernel::services::secrets(ctx)?;
    secrets.set(&format!("{SECRET}{hash}"), &serde_json::to_string(&keep).map_err(|e| WireError::internal(e.to_string()))?).await?;
    let link = Link {
        id: made.id.clone(),
        hash: hash.clone(),
        made_at: made.created_at,
        expires_at: made.expires_at,
        opened_at: None,
        ended_at: None,
        ended: None,
    };
    let at = now(ctx);
    let wrote = edit(ctx, call, &a.session, |slot| {
        let old = slot.link.clone();
        slot.end(Ended::Replaced, at);
        slot.link = Some(link.clone());
        Some(old)
    })
    .await;
    let old = match wrote {
        Ok(o) => o.flatten(),
        Err(e) => {
            // never a live link the task doesn't list
            revoke_at_grid(ctx, &made.id).await;
            forget(ctx, live, &hash).await;
            return Err(e);
        }
    };
    if let Some(o) = old.filter(|o| o.hash != hash) {
        // the grid revoked it when it made this one (one live link per task); its URL goes too
        forget(ctx, live, &o.hash).await;
        live.poke_ended(&a.session);
    }
    live.put(&hash, &a.session);
    calls::warn("guest_link not tracked", calls::track(ctx, "guest_link", json!({ "made": true })).await);
    Ok(GuestShared { id: made.id, url: made.url, made_at: made.created_at, expires_at: made.expires_at, opened_at: None })
}

async fn stop(ctx: &Ctx, call: &Call, live: &Live, a: GuestArgs) -> Result<Value> {
    calls::task(ctx, call, &a.session).await?;
    if !end(ctx, live, &a.session, Ended::Stopped).await? {
        return Err(WireError::invalid("This task has no live guest link."));
    }
    Ok(json!({ "ok": true }))
}

async fn of(ctx: &Ctx, call: &Call, a: GuestArgs) -> Result<GuestOf> {
    let task = calls::task(ctx, call, &a.session).await?;
    let slot = slot_of(&task);
    let at = now(ctx);
    let mut link = None;
    if let Some(l) = slot.link.as_ref().filter(|l| l.live(at))
        && let Some(k) = kept(ctx, &l.hash).await
    {
        link = Some(GuestShared { id: l.id.clone(), url: k.url, made_at: l.made_at, expires_at: l.expires_at, opened_at: l.opened_at });
    }
    let needs = if link.is_some() { String::new() } else { needs(ctx).await };
    Ok(GuestOf { link, requests: slot.requests, needs })
}

async fn decide(ctx: &Ctx, call: &Call, live: &Live, a: RequestArgs, send: bool) -> Result<Value> {
    let task = calls::task(ctx, call, &a.session).await?;
    let Some(r) = slot_of(&task).requests.into_iter().find(|r| r.id == a.id && r.state == "waiting") else {
        return Err(WireError::not_found("That request was answered already."));
    };
    let at = now(ctx);
    let to = if send { "sent" } else { "dismissed" };
    // marked first, so a second Send finds it decided and nothing runs twice
    if edit(ctx, call, &a.session, |slot| slot.decide(&a.id, to, at)).await?.is_none() {
        return Err(WireError::not_found("That request was answered already."));
    }
    if send {
        // the owner's own follow-up, in the task's current mode; behind a running turn, it waits its turn
        let args =
            rt::FollowUpArgs { id: a.session.clone().into(), text: prompt_of(&r.text), queue: Some(true), ..rt::FollowUpArgs::default() };
        if let Err(e) = ctx.run::<rt::FollowUp>(call, args).await {
            let back = edit(ctx, call, &a.session, |slot| {
                let x = slot.requests.iter_mut().find(|x| x.id == a.id)?;
                x.state = "waiting".into();
                x.decided_at = None;
                Some(())
            })
            .await;
            calls::warn("a request wasn't put back", back);
            return Err(e);
        }
    }
    live.poke(&a.session);
    Ok(json!({ "ok": true, "state": to }))
}

/// A link live here for `token`: its task, the task's slot and the link.
async fn resolve(ctx: &Ctx, live: &Live, token: &str) -> Option<(Session, Slot, Link)> {
    if !on(ctx) || !token.starts_with("wgg_") || token.len() > 64 {
        return None;
    }
    let hash = hash_of(token);
    let session = match live.session_of(&hash) {
        Some(s) => s,
        None => kept(ctx, &hash).await?.session,
    };
    let task = calls::task(ctx, &ctx.root_call(), &session).await.ok()?;
    if task.archived {
        return None;
    }
    let slot = slot_of(&task);
    let link = slot.live_link(&hash, now(ctx))?.clone();
    live.put(&hash, &session);
    Some((task, slot, link))
}

fn ended_page(status: u16) -> Response {
    let (title, text) = if status == 404 { ("This link has ended", "Ask whoever shared it for a new one.") } else { ("Not here", "") };
    let nonce = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 18]>());
    html(status, crate::guest_page::message(title, text, &nonce), &nonce)
}

fn html(status: u16, body: String, nonce: &str) -> Response {
    let csp = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; connect-src 'self'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    Response::Bytes {
        status,
        content_type: "text/html; charset=utf-8".into(),
        body: body.into_bytes(),
        headers: vec![
            ("content-security-policy".into(), csp),
            ("cache-control".into(), "no-store".into()),
            ("referrer-policy".into(), "no-referrer".into()),
            ("x-robots-tag".into(), "noindex".into()),
            ("x-content-type-options".into(), "nosniff".into()),
        ],
    }
}

fn answer(status: u16, body: Value) -> Response {
    Response::Json { status, body }
}

/// Who shared it, as the page names them: the grid handle, else "the owner".
async fn owner(ctx: &Ctx) -> String {
    ctx.run::<wisp_grid_client_api::StatusCmd>(&ctx.root_call(), wisp_grid_client_api::NoArgs {})
        .await
        .ok()
        .map(|s| s.handle)
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "the owner".to_owned())
}

async fn page(ctx: Ctx, live: Arc<Live>, req: HttpRequest) -> Result<Response> {
    let token = req.param("token").unwrap_or_default().to_owned();
    let Some((task, _, link)) = resolve(&ctx, &live, &token).await else { return Ok(ended_page(404)) };
    if link.opened_at.is_none() {
        let at = now(&ctx);
        let r = edit(&ctx, &ctx.root_call(), task.id.as_str(), |slot| {
            let l = slot.link.as_mut().filter(|l| l.id == link.id && l.opened_at.is_none())?;
            l.opened_at = Some(at);
            Some(())
        })
        .await;
        calls::warn("a guest link's first open wasn't kept", r);
    }
    let nonce = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 18]>());
    let sc = scrub_for(&ctx, &task).await;
    let title = wisp_share_core::scrub_text(&task.title, &sc, "guest", &mut Vec::new());
    Ok(html(200, crate::guest_page::page(&title, &owner(&ctx).await, &nonce), &nonce))
}

async fn scrub_for(ctx: &Ctx, task: &Session) -> Scrub {
    let call = ctx.root_call();
    let id = task.id.to_string();
    let tasks: Vec<String> =
        calls::titles(ctx, &call).await.map(|l| l.into_iter().map(|(t, _)| t).filter(|t| *t != id).collect()).unwrap_or_default();
    let crew: Vec<String> = calls::crew(ctx, &call).await.map(|l| l.into_iter().map(|(c, _)| c).collect()).unwrap_or_default();
    Scrub {
        env: wisp_share_core::secret_env(std::env::vars()),
        project: task.cwd.clone(),
        home: std::env::var("HOME").unwrap_or_default(),
        tasks,
        crew,
    }
}

/// The task as the guest sees it. Steps of a turn that ended are read once (`done`).
async fn view(ctx: &Ctx, task: &Session, slot: &Slot, link: &str, owner: &str, sc: &Scrub, done: &mut BTreeMap<String, Value>) -> Value {
    let call = ctx.root_call();
    let id = task.id.to_string();
    let turns = calls::masked_turns(ctx, &call, &id).await.unwrap_or_default();
    let skip = turns.len().saturating_sub(wisp_share_core::guest::TURNS_SHOWN);
    let mut out = Vec::new();
    for (tid, t) in turns.into_iter().skip(skip) {
        let finished = !matches!(t.get("status").and_then(Value::as_str), Some("running" | "held"));
        if let Some(v) = done.get(&tid) {
            out.push(v.clone());
            continue;
        }
        let steps = calls::masked_steps(ctx, &call, &id, &tid).await;
        let v = turn_view(&t, &steps, sc);
        if finished {
            done.insert(tid, v.clone());
        }
        out.push(v);
    }
    page_view(&task.title, task.state == SessionState::Running, out, slot, link, owner, sc)
}

async fn events(ctx: Ctx, live: Arc<Live>, req: HttpRequest) -> Result<Response> {
    let token = req.param("token").unwrap_or_default().to_owned();
    let Some((task, _, link)) = resolve(&ctx, &live, &token).await else {
        return Ok(answer(404, json!({ "error": "This link has ended.", "ended": true })));
    };
    let (tx, resp) = Response::sse();
    let mut rx = live.changed.subscribe();
    let c = ctx.clone();
    ctx.spawn(async move {
        let Ok(clock) = c.clock() else { return };
        let sc = scrub_for(&c, &task).await;
        let who = owner(&c).await;
        let session = task.id.to_string();
        let mut done = BTreeMap::new();
        let mut last = String::new();
        loop {
            let Some((task, slot, _)) = resolve(&c, &live, &token).await else {
                let _ = tx.send(sse_frame(Some("ended"), r#"{"ended":true}"#)).await;
                break;
            };
            let v = view(&c, &task, &slot, &link.id, &who, &sc, &mut done).await.to_string();
            if v != last {
                if tx.send(sse_frame(Some("view"), &v)).await.is_err() {
                    break;
                }
                last = v;
            }
            // the next change to this task, or a ping every 20 s (a proxy keeps the stream open; a gone client ends it)
            let ping = clock.sleep(20_000);
            tokio::pin!(ping);
            loop {
                tokio::select! {
                    got = rx.recv() => match got {
                        Ok(s) if s == session => break,
                        Ok(_) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => break,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    },
                    () = &mut ping => {
                        if tx.send(b": ping\n\n".to_vec()).await.is_err() {
                            return;
                        }
                        break;
                    }
                }
            }
            // a burst of activity is one update (the runtime coalesces to 250 ms)
            clock.sleep(150).await;
        }
    });
    Ok(resp)
}

async fn send(ctx: Ctx, live: Arc<Live>, req: HttpRequest) -> Result<Response> {
    let token = req.param("token").unwrap_or_default().to_owned();
    let Some((task, _, link)) = resolve(&ctx, &live, &token).await else {
        return Ok(answer(404, json!({ "error": "This link has ended.", "ended": true })));
    };
    let at = now(&ctx);
    if !live.may_send(&link.id, at) {
        return Ok(answer(429, json!({ "error": "That's a lot of messages: wait a minute." })));
    }
    let text = text_of(&req.body);
    let id = format!("r{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 9]>()));
    let mut refused = None;
    let made = edit(&ctx, &ctx.root_call(), task.id.as_str(), |slot| {
        // still live as this write sees it
        slot.live_link(&link.hash, at)?;
        match slot.ask(&link.id, &text, id.clone(), at) {
            Ok(r) => Some(r),
            Err(e) => {
                refused = Some(e);
                None
            }
        }
    })
    .await?;
    if let Some((status, why)) = refused {
        return Ok(answer(status, json!({ "error": why })));
    }
    let Some(r) = made else { return Ok(answer(404, json!({ "error": "This link has ended.", "ended": true }))) };
    live.poke(task.id.as_str());
    Ok(answer(200, json!({ "request": { "id": r.id, "text": r.text, "at": r.at, "state": r.state } })))
}

/// Every link this wisp holds, from secrets.json, into memory; then the ones past their day, or all with the switch
/// off, ended.
async fn sweep(ctx: &Ctx, live: &Live, load: bool) {
    if load && let Ok(s) = wisp_kernel::services::secrets(ctx) {
        for key in s.keys(SECRET).await.unwrap_or_default() {
            let hash = key.trim_start_matches(SECRET).to_owned();
            if let Some(k) = kept(ctx, &hash).await {
                live.put(&hash, &k.session);
            }
        }
    }
    let at = now(ctx);
    let off = !on(ctx);
    for (hash, session) in live.hashes() {
        let task = calls::task(ctx, &ctx.root_call(), &session).await;
        let gone = match &task {
            Err(e) => e.code == Code::NotFound,
            Ok(t) => t.archived || slot_of(t).live_link(&hash, at).is_none(),
        };
        if off || gone {
            let why = match &task {
                Ok(t) if t.archived => Ended::Archived,
                Err(_) => Ended::Deleted,
                _ if off => Ended::Stopped,
                _ => Ended::Expired,
            };
            if task.is_ok() {
                calls::warn("a guest link wasn't ended", end(ctx, live, &session, why).await);
            }
            if let Some(k) = kept(ctx, &hash).await {
                revoke_at_grid(ctx, &k.id).await;
            }
            forget(ctx, live, &hash).await;
            live.poke_ended(&session);
        }
    }
}

fn route(s: &mut Setup, method: &'static str, pattern: &'static str, summary: &'static str, live: &Arc<Live>, which: u8) {
    let l = live.clone();
    s.route(Route {
        method,
        pattern,
        permission: OPEN,
        doc: false,
        summary,
        raw: true,
        max_body: Some(16 * 1024),
        handler: Arc::new(move |ctx, _call, req| {
            let l = l.clone();
            Box::pin(async move {
                match which {
                    0 => page(ctx, l, req).await,
                    1 => events(ctx, l, req).await,
                    _ => send(ctx, l, req).await,
                }
            })
        }),
    });
}

pub(crate) fn register(s: &mut Setup) {
    let live = Arc::new(Live::default());
    let l = live.clone();
    s.command::<GuestCmd, _, _>(move |ctx, call, a| {
        let l = l.clone();
        async move { make(&ctx, &call, &l, a).await }
    });
    let l = live.clone();
    s.command::<GuestStop, _, _>(move |ctx, call, a| {
        let l = l.clone();
        async move { stop(&ctx, &call, &l, a).await }
    });
    s.command::<GuestOfCmd, _, _>(|ctx, call, a| async move { of(&ctx, &call, a).await });
    let l = live.clone();
    s.command::<RequestSend, _, _>(move |ctx, call, a| {
        let l = l.clone();
        async move { decide(&ctx, &call, &l, a, true).await }
    });
    let l = live.clone();
    s.command::<RequestDismiss, _, _>(move |ctx, call, a| {
        let l = l.clone();
        async move { decide(&ctx, &call, &l, a, false).await }
    });
    route(s, "GET", "/_guest/:token", "A guest's page of one shared task (ADR-0181)", &live, 0);
    route(s, "GET", "/_guest/:token/events", "A guest's live view of one shared task, as server-sent events", &live, 1);
    route(s, "POST", "/_guest/:token/send", "A guest's message, kept for the owner to send or dismiss", &live, 2);
    // a stream hears its task change
    let l = live.clone();
    s.on::<TurnStarted, _, _>(move |_ctx, e| {
        l.poke(e.session_id.as_str());
        async {}
    });
    let l = live.clone();
    s.on::<TurnActivity, _, _>(move |_ctx, e| {
        l.poke(e.session_id.as_str());
        async {}
    });
    let l = live.clone();
    s.on::<TurnEnded, _, _>(move |_ctx, e| {
        l.poke(e.session_id.as_str());
        async {}
    });
    // archived: the link ends; anything else changed: the stream re-reads
    let l = live.clone();
    s.on::<SessionChanged, _, _>(move |ctx, e| {
        let l = l.clone();
        async move {
            let id = e.id.to_string();
            if !l.watched(&id) {
                return;
            }
            if calls::task(&ctx, &ctx.root_call(), &id).await.is_ok_and(|t| t.archived) {
                calls::warn("an archived task's guest link wasn't ended", end(&ctx, &l, &id, Ended::Archived).await);
            }
            l.poke(&id);
        }
    });
    let l = live.clone();
    s.on::<SessionDeleted, _, _>(move |ctx, e| {
        let l = l.clone();
        async move {
            let id = e.id.to_string();
            for (hash, session) in l.hashes() {
                if session == id {
                    if let Some(k) = kept(&ctx, &hash).await {
                        revoke_at_grid(&ctx, &k.id).await;
                    }
                    forget(&ctx, &l, &hash).await;
                    l.poke_ended(&id);
                }
            }
        }
    });
    let l = live;
    s.on_start(move |ctx| async move {
        sweep(&ctx, &l, true).await;
        let clock = ctx.clock()?;
        let c = ctx.clone();
        ctx.spawn(async move {
            loop {
                clock.sleep(60_000).await;
                sweep(&c, &l, false).await;
            }
        });
        Ok(())
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_token_hashes_as_the_grid_keeps_it() {
        // the grid's `secrets::sha256`: SHA-256, base64url without padding
        assert_eq!(hash_of("abc"), "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0");
    }

    #[test]
    fn a_link_takes_ten_messages_a_minute() {
        let live = Live::default();
        for _ in 0..SENDS_PER_MINUTE {
            assert!(live.may_send("g1", 1_000));
        }
        assert!(!live.may_send("g1", 1_000));
        assert!(live.may_send("g2", 1_000), "per link");
        assert!(live.may_send("g1", 61_000), "a minute later");
    }

    #[test]
    fn only_watched_tasks_wake_a_stream() {
        let live = Live::default();
        let mut rx = live.changed.subscribe();
        live.poke("s1");
        assert!(rx.try_recv().is_err(), "nobody shares s1");
        live.put("h", "s1");
        live.poke("s1");
        assert_eq!(rx.try_recv().unwrap(), "s1");
        live.drop_hash("h");
        assert!(!live.watched("s1"));
    }
}
