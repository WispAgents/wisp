//! The `sandbox-http` transport (`machines.transport@1`, ADR-0192 §3.3): a BYOC sandbox's wisp reached straight at
//! its endpoint with its bearer (the machine's secret, never its row). Every endpoint passes the same guard first:
//! plain `http://` and loopback only from a local provider (Docker here), never this computer's own wisp; anything
//! else `https://`, never redirected, its name resolved once and connected to as resolved (no DNS rebinding), and a
//! public address unless its destination says private network. A passive watch asks the provider's control plane
//! only (`SandboxProvider::probe`), never the box (it would keep it awake).
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use futures::StreamExt as _;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use wisp_kernel::{BoxFuture, CancellationToken, Ctx, Result, WireError};
use wisp_machines_api::{
    AddArgs, AutoStart, Body, Channel, ChannelEnd, ChannelRequest, ChannelResponse, Cleaned, ConnectIo, EndReason, FailKind, Failing, Hint,
    PeerRow, Probe, StepStatus, Transport, TransportFailure,
};
use wisp_sandbox_api::provider::{Access, RemoteState, SANDBOX_HTTP};
use wisp_sandbox_core::dest as cd;

const WAKE: &str = "wake";
/// How long a connect waits for the box's wisp to answer.
const UP: Duration = Duration::from_secs(90);
const GAP: Duration = Duration::from_millis(500);
/// How often a new box is asked whether it's up, and how many of those may be waiting at once.
const LOOK: Duration = Duration::from_millis(200);
const LOOKS: usize = 8;

/// This computer's own wisp's port (refused as a sandbox's endpoint); 0 when it can't be told.
pub fn host_port(ctx: &Ctx) -> u16 {
    ctx.service::<Arc<dyn wisp_runtime_api::points::AgentAccess>>()
        .ok()
        .and_then(|a| a.url().rsplit_once(':').and_then(|(_, p)| p.trim_end_matches('/').parse().ok()))
        .unwrap_or(0)
}

/// A sandbox's endpoint, checked and ready: its origin (and path) and a client that goes only there.
#[derive(Debug, Clone)]
pub struct Target {
    pub origin: String,
    pub client: reqwest::Client,
    pub door: Door,
}

/// What a request carries for the cloud's proxy in front of a sandbox ([`Access`]): asked from its provider, kept until
/// it says to ask again. A sandbox with nothing in front has none.
#[derive(Clone, Default)]
pub struct Door(Option<Arc<Inner>>);

struct Inner {
    ctx: Ctx,
    dest: String,
    remote: String,
    kept: tokio::sync::Mutex<Option<Access>>,
}

impl std::fmt::Debug for Door {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Door").field("dest", &self.0.as_ref().map(|i| &i.dest)).finish_non_exhaustive()
    }
}

impl Door {
    pub fn new(ctx: &Ctx, dest: &str, remote: &str) -> Self {
        Self(Some(Arc::new(Inner {
            ctx: ctx.clone(),
            dest: dest.to_owned(),
            remote: remote.to_owned(),
            kept: tokio::sync::Mutex::default(),
        })))
    }

    async fn headers(&self) -> Result<Vec<(String, String)>> {
        let Some(i) = &self.0 else { return Ok(Vec::new()) };
        let mut kept = i.kept.lock().await;
        let now = crate::make::now(&i.ctx);
        if let Some(a) = kept.as_ref().filter(|a| a.until_ms.is_none_or(|u| u > now)) {
            return Ok(a.headers.clone());
        }
        let r = crate::dest::resolve(&i.ctx, &i.dest).await?;
        let a = r.provider.access(&r.cfg, &i.remote).await?;
        Ok(kept.insert(a).headers.clone())
    }
}

/// The guard every endpoint passes (ADR-0192 §3.3). `local`: the destination's provider is on this computer;
/// `private`: the destination allows a private network; `pin`: the sandbox's self-signed certificate's
/// `sha256:` hash, the only certificate then trusted (§3.3.3).
pub async fn target(endpoint: &str, local: bool, private: bool, host_port: u16, pin: Option<&str>) -> std::result::Result<Target, String> {
    if let Some(why) = cd::endpoint_refusal(endpoint, local, host_port) {
        return Err(why);
    }
    if pin.is_some() && local {
        return Err("A sandbox on this computer is reached over plain HTTP on loopback, never by a pinned certificate.".into());
    }
    let url = reqwest::Url::parse(endpoint).map_err(|e| format!("{endpoint}: {e}"))?;
    let host = url.host_str().ok_or_else(|| format!("{endpoint} names no host"))?.to_owned();
    let port = url.port_or_known_default().unwrap_or(443);
    // the endpoint's path stays in front of every call (a router's `/sb/<id>`); `endpoint_refusal` kept it plain
    let origin =
        format!("{}://{}{}", url.scheme(), &url[url::Position::BeforeHost..url::Position::AfterPort], url.path().trim_end_matches('/'));
    let mut b = reqwest::Client::builder()
        .user_agent(concat!("wisp-sandbox/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none());
    if !local {
        // resolved once, connected to as resolved: the name can't move to this computer or a LAN box in between
        let bare = host.trim_start_matches('[').trim_end_matches(']').to_owned();
        let addr = match bare.parse::<std::net::IpAddr>() {
            Ok(ip) => std::net::SocketAddr::new(ip, port),
            Err(_) => tokio::net::lookup_host((bare.as_str(), port))
                .await
                .map_err(|e| format!("{host}: {e}"))?
                .next()
                .ok_or_else(|| format!("{host} doesn't resolve"))?,
        };
        if !private && !wisp_kernel::services::is_global(addr.ip()) {
            return Err(format!(
                "{host} is not a public address ({}): a sandbox on a private network needs its destination to say so.",
                addr.ip()
            ));
        }
        if addr.ip().is_loopback() {
            return Err("A sandbox off this computer can't be at a loopback address.".into());
        }
        if bare.parse::<std::net::IpAddr>().is_err() {
            b = b.resolve(&bare, addr);
        }
    }
    if let Some(p) = pin {
        // its own self-signed certificate, and only that one (no CA, no name, no dates: §3.3.3)
        b = b.tls_backend_preconfigured(crate::pin::config(p)?);
    }
    let client = b.build().map_err(|e| e.to_string())?;
    Ok(Target { origin, client, door: Door::default() })
}

/// One request to a sandbox's own wisp (its health, its claim): `(status, JSON body)`.
pub async fn call(
    t: &Target,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    body: Option<&Value>,
    timeout: Duration,
) -> Result<(u16, Value)> {
    let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| WireError::invalid(e.to_string()))?;
    let mut b = t.client.request(m, format!("{}{path}", t.origin)).timeout(timeout);
    for (k, v) in t.door.headers().await? {
        b = b.header(k, v);
    }
    if let Some(tok) = bearer {
        b = b.bearer_auth(tok);
    }
    if let Some(v) = body {
        b = b.json(v);
    }
    let r = b.send().await.map_err(|e| WireError::unavailable(format!("{}: {}", t.origin, e.without_url())))?;
    let status = r.status().as_u16();
    let bytes = r.bytes().await.map_err(|e| WireError::unavailable(e.without_url().to_string()))?;
    Ok((status, serde_json::from_slice(&bytes).unwrap_or(Value::Null)))
}

/// Waits for a new box's wisp to answer its unauthenticated health (`{"ok":true}`), up to `within`. A cloud's proxy can
/// hold a request for a second before saying nobody's there, so the next one is asked without waiting for it.
pub async fn wait_health(t: &Target, within: Duration) -> Result<()> {
    let until = tokio::time::Instant::now() + within;
    let mut tick = tokio::time::interval(LOOK);
    let mut asked = futures::stream::FuturesUnordered::new();
    let mut last = "no answer".to_owned();
    loop {
        tokio::select! {
            _ = tick.tick(), if asked.len() < LOOKS => asked.push(call(t, "GET", "/api/health", None, None, Duration::from_secs(5))),
            Some(r) = asked.next() => last = match r {
                Ok((200, v)) if v.get("ok").and_then(Value::as_bool) == Some(true) || v.get("name").and_then(Value::as_str) == Some("wisp") => {
                    return Ok(());
                }
                Ok((s, _)) => format!("HTTP {s}"),
                Err(e) => e.message,
            },
            () = tokio::time::sleep_until(until) => {
                return Err(WireError::unavailable(format!("The sandbox's wisp didn't answer in {} s ({last}).", within.as_secs())));
            }
        }
    }
}

/// The claim (ADR-0192 §3.2): the nonce behind the box's hash, its bearer, and what its runs start with.
pub async fn claim(t: &Target, nonce_hex: &str, bearer: &str, env: &std::collections::BTreeMap<String, String>) -> Result<()> {
    let body = json!({ "nonce": nonce_hex, "bearer": bearer, "env": env });
    match call(t, "POST", "/api/sandbox/claim", None, Some(&body), Duration::from_secs(20)).await? {
        (200, _) => Ok(()),
        (404, _) => Err(WireError::conflict("The sandbox was claimed already: it isn't the one this computer made.")),
        (s, v) => Err(WireError::unavailable(format!(
            "The sandbox refused its claim (HTTP {s}: {}).",
            v.get("message").and_then(Value::as_str).unwrap_or("no reason")
        ))),
    }
}

pub struct SandboxChannel {
    base: String,
    origin: String,
    bearer: String,
    client: reqwest::Client,
    door: Door,
    scope: CancellationToken,
    end: Arc<Mutex<Option<ChannelEnd>>>,
}

impl std::fmt::Debug for SandboxChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SandboxChannel").field("origin", &self.origin).finish_non_exhaustive()
    }
}

impl SandboxChannel {
    fn new(t: Target, bearer: String, scope: CancellationToken) -> Arc<Self> {
        Arc::new(Self {
            base: format!("{}/api", t.origin),
            origin: t.origin,
            bearer,
            client: t.client,
            door: t.door,
            scope,
            end: Arc::new(Mutex::new(None)),
        })
    }
}

fn end_with(end: &Mutex<Option<ChannelEnd>>, scope: &CancellationToken, e: ChannelEnd) {
    let mut g = end.lock().unwrap_or_else(PoisonError::into_inner);
    if g.is_none() {
        *g = Some(e);
    }
    drop(g);
    scope.cancel();
}

fn body_of(b: Body) -> Option<reqwest::Body> {
    match b {
        Body::Empty => None,
        Body::Bytes(b) => Some(reqwest::Body::from(b)),
        Body::Stream(rx) => {
            let s = futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|c| (Ok::<_, std::io::Error>(c), rx)) });
            Some(reqwest::Body::wrap_stream(s))
        }
    }
}

impl Channel for SandboxChannel {
    fn request(&self, req: ChannelRequest) -> BoxFuture<'static, Result<ChannelResponse>> {
        let url = format!("{}{}", self.base, req.path);
        let (client, door, scope, bearer, origin, end) =
            (self.client.clone(), self.door.clone(), self.scope.clone(), self.bearer.clone(), self.origin.clone(), self.end.clone());
        Box::pin(async move {
            let method =
                reqwest::Method::from_bytes(req.method.to_ascii_uppercase().as_bytes()).map_err(|e| WireError::invalid(e.to_string()))?;
            let mut b = client.request(method, &url).bearer_auth(&bearer);
            for (k, v) in door.headers().await? {
                b = b.header(k, v);
            }
            for (k, v) in &req.headers {
                // the bearer is the channel's own: a caller's Authorization never replaces it
                if !k.eq_ignore_ascii_case("authorization") {
                    b = b.header(k, v);
                }
            }
            if let Some(body) = body_of(req.body) {
                b = b.body(body);
            }
            if let Some(ms) = req.timeout_ms {
                b = b.timeout(Duration::from_millis(ms));
            }
            let resp = tokio::select! {
                () = scope.cancelled() => return Err(WireError::unavailable(format!("{origin}: the connection is gone"))),
                r = b.send() => r.map_err(|e| WireError::unavailable(format!("{origin}: {}", e.without_url())))?,
            };
            let status = resp.status().as_u16();
            if status == 401 {
                // its bearer isn't this box's any more (it restarted unclaimed, or it's another box now): retrying won't help
                end_with(
                    &end,
                    &scope,
                    ChannelEnd {
                        reason: EndReason::Gone,
                        error: Some("The sandbox no longer accepts this computer: delete it and make another.".into()),
                        hint: None,
                        give_up: true,
                    },
                );
            }
            let headers = resp.headers().iter().filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned()))).collect();
            let (tx, body) = mpsc::channel(64);
            let cancel = CancellationToken::new();
            let (c2, s2) = (cancel.clone(), scope.clone());
            tokio::spawn(async move {
                let mut stream = resp.bytes_stream();
                loop {
                    tokio::select! {
                        () = c2.cancelled() => return,
                        () = s2.cancelled() => return,
                        c = stream.next() => match c {
                            Some(Ok(c)) => if tx.send(c.to_vec()).await.is_err() { return },
                            _ => return,
                        },
                    }
                }
            });
            Ok(ChannelResponse { status, headers, body, cancel })
        })
    }
    fn closed(&self) -> BoxFuture<'static, ChannelEnd> {
        let (scope, end) = (self.scope.clone(), self.end.clone());
        Box::pin(async move {
            scope.cancelled().await;
            end.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or(ChannelEnd {
                reason: EndReason::Closed,
                error: None,
                hint: None,
                give_up: false,
            })
        })
    }
    fn close(&self) {
        end_with(&self.end, &self.scope, ChannelEnd { reason: EndReason::Closed, error: None, hint: None, give_up: false });
    }
    fn label(&self) -> String {
        self.origin.clone()
    }
}

/// The transport, with wisp.sandbox's own `Ctx` once it started (a watch asks the destination's provider).
#[derive(Debug, Default, Clone)]
pub struct SandboxHttp {
    pub ctx: Arc<OnceLock<Ctx>>,
}

fn data_str<'a>(p: &'a PeerRow, k: &str) -> Option<&'a str> {
    p.data_str(k).filter(|s| !s.is_empty())
}

fn data_bool(p: &PeerRow, k: &str) -> bool {
    p.data.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn gone(msg: &str) -> TransportFailure {
    TransportFailure { kind: Some(FailKind::Gone), status: Some(401), ..TransportFailure::new(msg).final_() }
}

impl Transport for SandboxHttp {
    fn kind(&self) -> &str {
        SANDBOX_HTTP
    }
    fn steps(&self) -> &'static [(&'static str, &'static str)] {
        &[(WAKE, "Reach the sandbox"), ("agents", "Find coding agents")]
    }
    fn clean(&self, input: &AddArgs, prev: Option<&PeerRow>) -> Failing<Cleaned> {
        let url = input
            .data
            .get("url")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| prev.and_then(|p| data_str(p, "url").map(str::to_owned)));
        let Some(url) = url else {
            return Err(TransportFailure {
                status: Some(400),
                ..TransportFailure::new("A sandbox machine comes from making a sandbox: /sandbox.")
            });
        };
        let parsed =
            reqwest::Url::parse(&url).map_err(|e| TransportFailure { status: Some(400), ..TransportFailure::new(e.to_string()) })?;
        let name = input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| n.chars().take(60).collect())
            .or_else(|| prev.map(|p| p.name.clone()))
            .unwrap_or_else(|| "Sandbox".into());
        Ok(Cleaned {
            name: Some(name),
            address: Some(parsed.host_str().unwrap_or_default().to_owned()),
            port: parsed.port_or_known_default(),
            command: Some(String::new()),
            auto_connect: Some(input.auto_connect.or(prev.map(|p| p.auto_connect)).unwrap_or(true)),
        })
    }
    fn connect(&self, peer: PeerRow, io: Arc<dyn ConnectIo>, cancel: CancellationToken) -> BoxFuture<'static, Failing<Arc<dyn Channel>>> {
        let ctx = self.ctx.get().cloned();
        let port = ctx.as_ref().map_or(0, host_port);
        Box::pin(async move {
            let url = data_str(&peer, "url").ok_or_else(|| gone("This sandbox has no address: delete it and make another."))?.to_owned();
            let bearer = io
                .secret()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| gone("This computer lost the sandbox's key: delete it and make another."))?;
            let mut t = target(&url, data_bool(&peer, "local"), data_bool(&peer, "private"), port, data_str(&peer, "tlsPin"))
                .await
                .map_err(|e| TransportFailure::new(e).final_())?;
            if let (Some(ctx), Some(dest), Some(remote)) = (&ctx, data_str(&peer, "destination"), data_str(&peer, "remote")) {
                t.door = Door::new(ctx, dest, remote);
            }
            let until = tokio::time::Instant::now() + UP;
            loop {
                if cancel.is_cancelled() {
                    return Err(TransportFailure::new("Disconnected.").final_());
                }
                match call(&t, "GET", "/api/health", Some(&bearer), None, Duration::from_secs(5)).await {
                    Ok((200, v)) if v.get("name").and_then(Value::as_str) == Some("wisp") => break,
                    Ok((401, _)) => return Err(gone("The sandbox no longer accepts this computer: delete it and make another.")),
                    Ok((s, _)) => io.step(WAKE, StepStatus::Run, Some(&format!("HTTP {s}"))),
                    Err(e) => io.step(WAKE, StepStatus::Run, Some(&e.message)),
                }
                if tokio::time::Instant::now() >= until {
                    return Err(TransportFailure::new("The sandbox didn't answer in 90 s.").with_hint(Hint::titled(
                        "Sandbox down",
                        "Its container or cloud task may have stopped (its deadline, a crash). Delete it and make another.",
                    )));
                }
                tokio::select! {
                    () = cancel.cancelled() => return Err(TransportFailure::new("Disconnected.").final_()),
                    () = tokio::time::sleep(GAP) => {}
                }
            }
            io.step(WAKE, StepStatus::Done, Some(&t.origin));
            let ch: Arc<dyn Channel> = SandboxChannel::new(t, bearer, cancel);
            Ok(ch)
        })
    }
    fn probe(&self, peer: PeerRow, _io: Arc<dyn ConnectIo>) -> BoxFuture<'static, Probe> {
        let ctx = self.ctx.get().cloned();
        Box::pin(async move {
            let (Some(ctx), Some(dest), Some(remote)) = (ctx, data_str(&peer, "destination"), data_str(&peer, "remote")) else {
                return Probe::Gone;
            };
            // the control plane only: never a request to the box itself
            let Ok(r) = crate::dest::resolve(&ctx, dest).await else { return Probe::Asleep };
            match r.provider.probe(&r.cfg, remote).await {
                Ok(RemoteState::Running) => Probe::Running,
                Ok(RemoteState::Gone) => Probe::Gone,
                Ok(RemoteState::Asleep | RemoteState::Starting) | Err(_) => Probe::Asleep,
            }
        })
    }
    fn auto_start(&self, _peer: &PeerRow) -> AutoStart {
        AutoStart::Connect
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    /// A proxy that holds each request a second before refusing it doesn't make a box that came up wait its turn.
    #[tokio::test]
    async fn a_box_that_is_up_is_seen_while_an_earlier_look_still_waits() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            // the first one is never answered
            let _held = l.accept().await.unwrap();
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let _ = s.read(&mut [0; 1024]).await;
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 11\r\nconnection: close\r\n\r\n{\"ok\":true}").await;
            }
        });
        let t = super::target(&format!("http://127.0.0.1:{port}"), true, false, 4477, None).await.unwrap();
        // the held one alone would take its whole 5 s
        super::wait_health(&t, std::time::Duration::from_secs(4)).await.unwrap();
    }

    #[tokio::test]
    async fn an_endpoints_path_stays_in_front_of_every_call() {
        let t = super::target("http://127.0.0.1:52011/sb/0123abcd/", true, false, 4477, None).await.unwrap();
        assert_eq!(t.origin, "http://127.0.0.1:52011/sb/0123abcd");
        let bare = super::target("http://127.0.0.1:52011", true, false, 4477, None).await.unwrap();
        assert_eq!(bare.origin, "http://127.0.0.1:52011", "no path, as before");
        assert!(super::target("http://127.0.0.1:52011/sb/../x", true, false, 4477, None).await.is_err());
    }
}
