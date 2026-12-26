//! A peer's connection, run as one task of the plugin's scope per attempt: the transport opens the
//! way, the manager checks wisp answers through it (`tunnel`), then the sync link runs until
//! it ends while its harnesses are asked (`agents`). What each event means is core's `Conn` (v1's rules:
//! reconnect only once it has worked, 2/5/15/30/60 s; a bootstrap `fail` gives up).
use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::{Value, json};
use wisp_kernel::CancellationToken;
use wisp_kernel::services;
use wisp_machines_api::{
    AutoStart, Channel, ChannelRequest, ConnectIo, EndReason, FailKind, Offline, Online, PeerState, Probe, RemoteAgent, StepStatus,
    Transport, secret_key,
};
use wisp_machines_core::bootstrap::{AGENTS, TUNNEL};
use wisp_machines_core::conn::{Conn, GRID_WATCH_MS, NO_TUNNEL, Next, TUNNEL_GAP_MS, TUNNEL_TRIES};
use wisp_machines_core::{reply, view};

use crate::error::{MachinesError, Res};
use crate::link::{self, End};
use crate::state::Link;
use crate::{State, lock};

/// How long a peer has to say its agents: a sandbox looks for them once its first task is under way.
const AGENTS_MS: u64 = 60_000;

/// What a transport tells the card while it connects.
pub(crate) struct PeerIo {
    st: Option<Weak<State>>,
    id: String,
    secret: Option<String>,
}

impl std::fmt::Debug for PeerIo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeerIo").field("id", &self.id).finish_non_exhaustive()
    }
}

impl PeerIo {
    /// For a request that shows nothing on the card (a probe, a direct channel, a stop), with the peer's
    /// secret (a grid device token: they authenticate too).
    pub fn quiet_with(id: &str, secret: Option<String>) -> Self {
        Self { st: None, id: id.to_owned(), secret }
    }
    fn on(&self, f: impl FnOnce(&State, &mut Conn) -> bool) {
        let Some(st) = self.st.as_ref().and_then(Weak::upgrade) else { return };
        if st.with_link(&self.id, |l| f(&st, &mut l.conn)) == Some(true) {
            st.publish(&self.id);
        }
    }
}

impl ConnectIo for PeerIo {
    fn step(&self, id: &str, status: StepStatus, detail: Option<&str>) {
        self.on(|_, c| c.step(id, status, detail));
    }
    fn log(&self, line: &str) {
        self.on(|_, c| {
            c.push_log(line);
            false
        });
    }
    fn stale(&self, pid: Option<u32>) {
        self.on(|_, c| {
            c.status.stale = pid;
            true
        });
    }
    fn secret(&self) -> Option<String> {
        self.secret.clone()
    }
}

/// A peer's kept secret, read now (and remembered for the direct channel).
pub(crate) async fn secret_of(st: &State, id: &str) -> Option<String> {
    let s = services::secrets(&st.ctx).ok()?.get(&secret_key(id)).await.ok().flatten();
    match &s {
        Some(v) => {
            lock(&st.secrets).insert(id.to_owned(), v.clone());
        }
        None => {
            lock(&st.secrets).remove(id);
        }
    }
    s
}

/// Connects every peer that says so (a cloud computer is only watched: opening wisp mustn't wake it).
pub(crate) fn start_all(st: &Arc<State>) {
    for p in st.peers().into_iter().filter(|p| p.auto_connect) {
        let Ok(t) = st.transport(&p.transport) else { continue };
        let _ = match t.auto_start(&p) {
            AutoStart::Connect => connect(st, &p.id, false),
            AutoStart::Follow => follow(st, &p.id),
        };
    }
}

/// A new attempt for this peer: the old one (and its channel) is hung up first.
fn begin(st: &Arc<State>, id: &str, steps: &[(&str, &str)], retry: bool, grid: bool) -> CancellationToken {
    let token = st.ctx.scope().child_token();
    st.with_link(id, |l| {
        if let Some(old) = l.token.replace(token.clone()) {
            old.cancel();
        }
        if let Some(ch) = l.channel.take() {
            ch.close();
        }
        l.post = None;
        l.conn = Conn::start(id, steps, grid, retry, Some(&l.conn));
    });
    st.publish(id);
    token
}

pub(crate) fn connect(st: &Arc<State>, id: &str, retry: bool) -> Res<()> {
    let row = st.peer(id)?;
    let t = st.transport(&row.transport)?;
    let token = begin(st, id, t.steps(), retry, row.is_grid());
    let (st2, id2) = (st.clone(), id.to_owned());
    st.ctx.spawn(async move { run(st2, id2, t, token).await });
    Ok(())
}

async fn sleep(st: &State, ms: u64) {
    match st.ctx.clock() {
        Ok(c) => c.sleep(ms).await,
        Err(_) => tokio::time::sleep(Duration::from_millis(ms)).await,
    }
}

async fn run(st: Arc<State>, id: String, t: Arc<dyn Transport>, token: CancellationToken) {
    loop {
        match attempt(&st, &id, t.as_ref(), &token).await {
            Next::RetryIn(ms) => {
                tokio::select! {
                    () = token.cancelled() => return,
                    () = sleep(&st, ms) => {}
                }
                let Ok(row) = st.peer(&id) else { return };
                st.with_link(&id, |l| l.conn = Conn::start(&id, t.steps(), row.is_grid(), true, Some(&l.conn)));
                st.publish(&id);
            }
            Next::WatchIn(ms) => {
                watch_loop(&st, &id, t.as_ref(), &token, ms).await;
                return;
            }
            _ => return,
        }
    }
}

/// `f` on the connection, then the card is written; its answer is what to do next.
fn on_conn(st: &State, id: &str, f: impl FnOnce(&mut Conn) -> Next) -> Next {
    let next = st.with_link(id, |l| f(&mut l.conn)).unwrap_or(Next::Nothing);
    st.publish(id);
    next
}

async fn attempt(st: &Arc<State>, id: &str, t: &dyn Transport, token: &CancellationToken) -> Next {
    let Ok(row) = st.peer(id) else { return Next::Nothing };
    let secret = secret_of(st, id).await;
    let io: Arc<dyn ConnectIo> = Arc::new(PeerIo { st: Some(Arc::downgrade(st)), id: id.to_owned(), secret });
    let ch = tokio::select! {
        () = token.cancelled() => return Next::Nothing,
        r = t.connect(row.clone(), io, token.child_token()) => r,
    };
    let ch = match ch {
        Ok(ch) => ch,
        Err(f) => {
            if f.kind == Some(FailKind::Asleep) {
                return on_conn(st, id, |c| c.asleep(GRID_WATCH_MS));
            }
            return on_conn(st, id, |c| {
                c.give_up |= f.give_up;
                c.fail(&f.message, f.hint.clone(), true);
                c.closed(None, &row.address)
            });
        }
    };
    st.with_link(id, |l| l.channel = Some(ch.clone()));
    let lists = |s: &str| t.steps().iter().any(|(x, _)| *x == s);
    let health = if lists(TUNNEL) {
        tunnel(st, id, ch.as_ref(), token).await.ok_or_else(|| NO_TUNNEL.to_owned())
    } else {
        health(ch.as_ref(), &row.name).await
    };
    let health = match health {
        Ok(h) => h,
        Err(err) => {
            ch.close();
            return if token.is_cancelled() {
                Next::Nothing
            } else {
                on_conn(st, id, |c| {
                    c.fail(&err, None, false);
                    c.closed(None, &row.address)
                })
            };
        }
    };
    let (now, label) = (st.now(), ch.label());
    let s = |k: &str| health.get(k).and_then(Value::as_str).map(str::to_owned);
    let pid = health.get("pid").and_then(Value::as_u64).and_then(|p| u32::try_from(p).ok());
    on_conn(st, id, |c| {
        c.online(&label, s("home"), s("version"), pid, wisp_protocol::PROTO, now);
        if !lists(AGENTS) {
            c.agents(Some(Vec::new()));
        }
        Next::Nothing
    });
    st.emit_after_writes(&Online { id: id.to_owned() });
    if lists(AGENTS) {
        let (st2, id2, ch2) = (st.clone(), id.to_owned(), ch.clone());
        st.ctx.spawn(async move {
            let agents = agents(ch2.as_ref(), None).await;
            learn_agents(&st2, &id2, &ch2, agents);
        });
    }
    let end = link::run(st, id, &ch, token).await;
    after(st, id, &row.address, ch, end).await
}

/// What `ch` answered of its coding agents, unless another connection took its place meanwhile.
fn learn_agents(st: &State, id: &str, ch: &Arc<dyn Channel>, agents: Option<Vec<RemoteAgent>>) {
    let mine = |l: &Link| l.channel.as_ref().is_some_and(|c| same_channel(c, ch));
    if st.with_link(id, |l| mine(l).then(|| l.conn.agents(agents))).flatten().is_some() {
        st.publish(id);
    }
}

/// The link ended: hung up by hand, refused (incompatible), or lost (reconnect, if it had worked).
async fn after(st: &Arc<State>, id: &str, address: &str, ch: Arc<dyn Channel>, end: End) -> Next {
    st.save_sync(id, true);
    let state = |st: &State| st.with_link(id, |l| l.conn.status.state).unwrap_or(PeerState::Off);
    match end {
        End::Cancelled | End::Incompatible => {
            ch.close();
            st.emit_after_writes(&Offline { id: id.to_owned(), state: state(st) });
            Next::Nothing
        }
        End::Lost => {
            let lost_next = on_conn(st, id, Conn::stream_lost);
            ch.close();
            let gone = ch.closed().await;
            // a newer attempt connected while this way was closing: the link is its now. This one cleared the new
            // channel after it, and every stream `--on` that machine said it was offline while it showed online (QA
            // 2026-11-30, round 25)
            if st.with_link(id, |l| l.channel.as_ref().is_some_and(|c| !same_channel(c, &ch))).unwrap_or(false) {
                return Next::Nothing;
            }
            let next = if matches!(lost_next, Next::WatchIn(_)) && !gone.give_up && gone.reason != EndReason::Gone {
                lost_next
            } else {
                on_conn(st, id, |c| {
                    c.give_up |= gone.give_up;
                    if let Some(e) = gone.error.filter(|_| c.status.error.is_empty() || gone.give_up) {
                        c.fail(&e, gone.hint.clone(), gone.give_up);
                    }
                    c.hung_up = false;
                    c.closed(None, address)
                })
            };
            st.with_link(id, |l| {
                if l.channel.as_ref().is_some_and(|c| same_channel(c, &ch)) {
                    l.channel = None;
                }
            });
            st.emit_after_writes(&Offline { id: id.to_owned(), state: state(st) });
            next
        }
    }
}

/// The same channel (its data pointer: a `dyn` pointer's vtable can differ between codegen units).
fn same_channel(a: &Arc<dyn Channel>, b: &Arc<dyn Channel>) -> bool {
    std::ptr::eq(Arc::as_ptr(a).cast::<()>(), Arc::as_ptr(b).cast::<()>())
}

/// `GET /health` through the channel: wisp's answer, or why it didn't answer.
pub(crate) async fn health(ch: &dyn Channel, name: &str) -> std::result::Result<Value, String> {
    let r = ch
        .request(ChannelRequest { timeout_ms: Some(3_000), passive: true, ..ChannelRequest::get("/health") })
        .await
        .map_err(|e| e.message)?;
    let status = r.status;
    let v = reply::parse_reply(&r.bytes(64 * 1024).await);
    if status != 200 {
        return Err(reply::reply_error(name, status, &v).0);
    }
    if v.get("name").and_then(Value::as_str) == Some("wisp") { Ok(v) } else { Err(format!("{name}: unexpected answer from /health.")) }
}

/// The `tunnel` step: wisp answers through the way within 40 × 250 ms.
async fn tunnel(st: &State, id: &str, ch: &dyn Channel, token: &CancellationToken) -> Option<Value> {
    for _ in 0..TUNNEL_TRIES {
        if token.is_cancelled() {
            return None;
        }
        if let Ok(h) = health(ch, id).await {
            let label = ch.label();
            if st.with_link(id, |l| l.conn.step(TUNNEL, StepStatus::Done, Some(&label))) == Some(true) {
                st.publish(id);
            }
            return Some(h);
        }
        sleep(st, TUNNEL_GAP_MS).await;
    }
    None
}

/// A command on the peer through `POST /api/cmd` (its own idempotency key).
pub(crate) async fn cmd(ch: &dyn Channel, name: &str, args: Value) -> Option<Value> {
    cmd_within(ch, name, args, 30_000).await
}

async fn cmd_within(ch: &dyn Channel, name: &str, args: Value, timeout_ms: u64) -> Option<Value> {
    let key = format!("machines-{:016x}", rand::random::<u64>());
    let mut req = ChannelRequest::json("POST", "/cmd", &json!({ "cmd": name, "args": args }));
    req.headers.push(("idempotency-key".into(), key));
    req.timeout_ms = Some(timeout_ms);
    let r = ch.request(req).await.ok()?;
    let v = reply::parse_reply(&r.bytes(4 * 1024 * 1024).await);
    (v.get("ok") == Some(&Value::Bool(true))).then(|| v.get("result").cloned().unwrap_or(Value::Null))
}

/// The peer's harnesses (`runtime.agents`); `fresh`: detect again first. None: it didn't answer (an older wisp has no
/// `/api/cmd`), which isn't having none.
pub(crate) async fn agents(ch: &dyn Channel, fresh: Option<&str>) -> Option<Vec<RemoteAgent>> {
    let args = fresh.map_or_else(|| json!({}), |f| json!({ "fresh": f }));
    // by-name: the peer's own command, over its POST /api/cmd (another wisp's version, not a call in this kernel)
    cmd_within(ch, "runtime.agents", args, AGENTS_MS).await.map(|v| view::remote_agents(&v))
}

/// Hung up by hand: nothing reconnects it.
pub(crate) fn disconnect(st: &State, id: &str) {
    st.with_link(id, |l| {
        if let Some(t) = l.token.take() {
            t.cancel();
        }
        if let Some(ch) = l.channel.take() {
            ch.close();
        }
        l.post = None;
        l.conn.disconnect(false);
    });
    st.publish(id);
}

/// Watched without waking it: the transport's probe, every 20 s, until it runs (then connect).
pub(crate) fn follow(st: &Arc<State>, id: &str) -> Res<()> {
    let row = st.peer(id)?;
    let t = st.transport(&row.transport)?;
    // only a box that sleeps can be watched asleep: another computer's transport has no probe, so following one dropped
    // its live link to asleep for good, every `--on` saying it was offline (QA 2026-11-30)
    if row.transport == wisp_machines_api::SSH || row.transport == crate::loopback::KIND {
        return Err(MachinesError::Invalid(format!(
            "{} has no way to be watched asleep (follow is for a cloud box). Connect it instead: wisp machines connect {}",
            row.name, row.name
        )));
    }
    let token = begin(st, id, &[], false, row.is_grid());
    on_conn(st, id, |c| c.asleep(GRID_WATCH_MS));
    let (st2, id2) = (st.clone(), id.to_owned());
    st.ctx.spawn(async move { watch_loop(&st2, &id2, t.as_ref(), &token, GRID_WATCH_MS).await });
    Ok(())
}

async fn watch_loop(st: &Arc<State>, id: &str, t: &dyn Transport, token: &CancellationToken, first_ms: u64) {
    let mut wait = first_ms;
    loop {
        tokio::select! {
            () = token.cancelled() => return,
            () = sleep(st, wait) => {}
        }
        wait = GRID_WATCH_MS;
        let Ok(row) = st.peer(id) else { return };
        let secret = secret_of(st, id).await;
        match t.probe(row, Arc::new(PeerIo::quiet_with(id, secret))).await {
            Probe::Asleep => {}
            Probe::Running => {
                let _ = connect(st, id, false);
                return;
            }
            Probe::Gone => {
                disconnect(st, id);
                return;
            }
        }
    }
}

/// The ids of peers whose link is running (online or on its way).
pub(crate) fn active(st: &State) -> Vec<String> {
    lock(&st.links).iter().filter(|(_, l)| l.token.as_ref().is_some_and(|t| !t.is_cancelled())).map(|(id, _)| id.clone()).collect()
}
