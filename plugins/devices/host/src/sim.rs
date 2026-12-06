//! One simulator on show: its serve-sim (a child in the plugin's scope, on a loopback port of its own), the
//! WebSocket wisp sends its touches and keys down, and plain HTTP reads of its screen and accessibility tree.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;
use wisp_devices_core::{hid, ws};
use wisp_kernel::{Ctx, Result, WireError};
use wisp_proc::{ChildHandle, Env, Proc, SpawnOpts, Stream};

pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// serve-sim prints its JSON line within a second or two; its first start on a Mac builds nothing, but a cold
/// simulator can take a while to hand over its screen.
const READY: Duration = Duration::from_secs(45);
const HTTP: Duration = Duration::from_secs(10);
const AX: Duration = Duration::from_secs(30);

/// The screen as serve-sim last said: size in points and orientation.
#[derive(Debug, Clone, Default)]
pub struct Screen {
    pub width: f64,
    pub height: f64,
    pub orientation: String,
}

pub struct Sim {
    pub udid: String,
    pub port: u16,
    child: ChildHandle,
    conn: Arc<tokio::sync::Mutex<Option<OwnedWriteHalf>>>,
    pub screen: Arc<Mutex<Screen>>,
    /// pages watching its stream now, and when the last one left (the reaper stops a sim nobody watches)
    pub viewers: AtomicUsize,
    pub idle_since: Mutex<Instant>,
    /// when the touch down now began (a tap's up waits until it has lasted long enough to count)
    pub touched: Mutex<Option<Instant>>,
    /// the simulator's log since it was shown (`log stream`, its last `LOG_LINES` lines): `log show` over the
    /// simulator's store took over a minute on a busy Mac
    pub log: Arc<Mutex<std::collections::VecDeque<String>>>,
    log_child: Mutex<Option<ChildHandle>>,
}

const LOG_LINES: usize = 4000;

impl std::fmt::Debug for Sim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sim").field("udid", &self.udid).field("port", &self.port).finish_non_exhaustive()
    }
}

impl Sim {
    /// Starts serve-sim for `udid` (`node <script>`), waits for its ready line, and opens its input channel.
    pub async fn start(ctx: &Ctx, proc: &Proc, env: Env, node: &str, script: &str, udid: &str) -> Result<Arc<Self>> {
        let port = free_port().await?;
        let args: Vec<String> = [script, "--no-preview", "-q", "-p", &port.to_string(), udid].iter().map(|s| (*s).to_owned()).collect();
        let opts = SpawnOpts { env: env.clone(), no_stdin: true, scope: Some(ctx.scope().clone()), ..SpawnOpts::default() };
        let child = proc.spawn(node, &args, opts).map_err(|e| WireError::unavailable(format!("serve-sim didn't start: {e}")))?;
        let (handle, mut rx) = child.split();
        let ready = tokio::time::timeout(READY, async {
            let mut line = String::new();
            let mut said = String::new();
            while let Some(o) = rx.recv().await {
                let text = String::from_utf8_lossy(&o.data).into_owned();
                if o.stream == Stream::Stderr {
                    said.push_str(&text);
                    continue;
                }
                line.push_str(&text);
                while let Some(i) = line.find('\n') {
                    let l: String = line.drain(..=i).collect();
                    if serde_json::from_str::<serde_json::Value>(l.trim()).is_ok_and(|v| v.get("streamUrl").is_some()) {
                        return Ok(());
                    }
                    said.push_str(&l);
                }
            }
            Err(said)
        })
        .await;
        match ready {
            Ok(Ok(())) => {}
            Ok(Err(said)) => {
                let _ = handle.kill().await;
                let said = said.trim();
                let why = if said.is_empty() { "it stopped".to_owned() } else { said.chars().take(400).collect() };
                return Err(WireError::unavailable(format!("serve-sim couldn't show the simulator: {why}")));
            }
            Err(_) => {
                let _ = handle.kill().await;
                return Err(WireError::unavailable(format!("serve-sim didn't start in {} s", READY.as_secs())));
            }
        }
        // what it says from now on is for `wisp logs`, never parsed
        ctx.spawn(async move {
            while let Some(o) = rx.recv().await {
                tracing::debug!(target: "wisp.devices", "serve-sim: {}", String::from_utf8_lossy(&o.data).trim_end());
            }
        });
        let sim = Arc::new(Self {
            udid: udid.to_owned(),
            port,
            child: handle,
            conn: Arc::default(),
            screen: Arc::default(),
            viewers: AtomicUsize::new(0),
            idle_since: Mutex::new(Instant::now()),
            touched: Mutex::new(None),
            log: Arc::default(),
            log_child: Mutex::new(None),
        });
        sim.stream_log(ctx, proc, env);
        if let Ok(c) = sim.get(&format!("/helper/{udid}/config")).await
            && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&c)
        {
            let mut s = lock(&sim.screen);
            s.width = v.get("width").and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            s.height = v.get("height").and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            v.get("orientation").and_then(serde_json::Value::as_str).unwrap_or("portrait").clone_into(&mut s.orientation);
        }
        if let Err(e) = sim.connect(ctx).await {
            // nothing left behind: serve-sim and the log stream go with the failed start
            sim.stop().await;
            return Err(e);
        }
        // serve-sim knows only the orientations it set: a device left turned (by an earlier serve-sim, by the
        // Simulator's own menu) would show turned while it says portrait, and touches would land wrong. It's put the way
        // serve-sim believes, so the frame, the touches and the device agree from the start.
        let o = lock(&sim.screen).orientation.clone();
        if let Some(m) = hid::rotate(if o.is_empty() { "portrait" } else { &o }) {
            let _ = sim.send(ctx, &[m]).await;
        }
        Ok(sim)
    }

    pub fn running(&self) -> bool {
        self.child.running()
    }

    pub async fn stop(&self) {
        let _ = self.child.kill().await;
        let log = lock(&self.log_child).take();
        if let Some(c) = log {
            let _ = c.kill().await;
        }
    }

    /// Keeps the simulator's log from now on (best effort: without it `logs` says so), in the plugin's scope.
    fn stream_log(&self, ctx: &Ctx, proc: &Proc, env: Env) {
        let args: Vec<String> = ["simctl", "spawn", &self.udid, "log", "stream", "--style", "compact", "--level", "default"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let opts = SpawnOpts { env, no_stdin: true, scope: Some(ctx.scope().clone()), ..SpawnOpts::default() };
        let Ok(child) = proc.spawn("xcrun", &args, opts) else { return };
        let (handle, mut rx) = child.split();
        *lock(&self.log_child) = Some(handle);
        let log = self.log.clone();
        ctx.spawn(async move {
            let mut part = String::new();
            while let Some(o) = rx.recv().await {
                if o.stream == Stream::Stderr {
                    continue;
                }
                part.push_str(&String::from_utf8_lossy(&o.data));
                let Some(end) = part.rfind('\n') else { continue };
                let done: String = part.drain(..=end).collect();
                let mut l = lock(&log);
                for line in done.lines().filter(|x| !x.trim().is_empty()) {
                    l.push_back(line.chars().take(600).collect());
                }
                while l.len() > LOG_LINES {
                    l.pop_front();
                }
            }
        });
    }

    /// Opens the input channel; a reader keeps the screen's size current and answers pings.
    async fn connect(&self, ctx: &Ctx) -> Result<()> {
        let mut tcp =
            TcpStream::connect(("127.0.0.1", self.port)).await.map_err(|e| WireError::unavailable(format!("serve-sim's input: {e}")))?;
        let host = format!("127.0.0.1:{}", self.port);
        tcp.write_all(ws::handshake(&host, &format!("/helper/{}/ws", self.udid)).as_bytes()).await.map_err(io)?;
        let mut buf = Vec::new();
        let head_end = tokio::time::timeout(HTTP, async {
            let mut chunk = [0u8; 4096];
            loop {
                let n = tcp.read(&mut chunk).await.map_err(io)?;
                if n == 0 {
                    return Err(WireError::unavailable("serve-sim closed its input channel"));
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    return Ok(i);
                }
            }
        })
        .await
        .map_err(|_| WireError::unavailable("serve-sim's input didn't answer"))??;
        if !ws::accepted(&String::from_utf8_lossy(&buf[..head_end])) {
            return Err(WireError::unavailable("serve-sim refused the input channel"));
        }
        let mut rest = buf.split_off(head_end + 4);
        let (mut rd, wr) = tcp.into_split();
        *self.conn.lock().await = Some(wr);
        let (conn, screen) = (self.conn.clone(), self.screen.clone());
        ctx.spawn(async move {
            let mut chunk = vec![0u8; 16 * 1024];
            loop {
                for f in ws::read(&mut rest) {
                    match f {
                        ws::In::Binary(m) => {
                            if let Some((w, h, o)) = hid::config(&m) {
                                *lock(&screen) = Screen { width: w, height: h, orientation: o };
                            }
                        }
                        ws::In::Ping(d) => {
                            if let Some(w) = conn.lock().await.as_mut() {
                                let _ = w.write_all(&ws::pong(&d, mask())).await;
                            }
                        }
                        ws::In::Close => {
                            *conn.lock().await = None;
                            return;
                        }
                        ws::In::Text(_) => {}
                    }
                }
                match rd.read(&mut chunk).await {
                    Ok(n) if n > 0 => rest.extend_from_slice(&chunk[..n]),
                    _ => {
                        *conn.lock().await = None;
                        return;
                    }
                }
            }
        });
        Ok(())
    }

    /// Sends input messages in order; a dropped channel is opened again once.
    pub async fn send(&self, ctx: &Ctx, msgs: &[Vec<u8>]) -> Result<()> {
        self.send_paced(ctx, msgs, Duration::ZERO).await
    }

    /// The same, `gap` apart: the Simulator drops key events that come back to back (serve-sim's own `type` waits
    /// 4 ms between them).
    pub async fn send_paced(&self, ctx: &Ctx, msgs: &[Vec<u8>], gap: Duration) -> Result<()> {
        for attempt in 0..2 {
            if self.conn.lock().await.is_none() {
                self.connect(ctx).await?;
            }
            let mut g = self.conn.lock().await;
            let Some(w) = g.as_mut() else { continue };
            let mut ok = true;
            for (i, m) in msgs.iter().enumerate() {
                if !gap.is_zero() && i > 0 {
                    tokio::time::sleep(gap).await;
                }
                if w.write_all(&ws::frame(m, mask())).await.is_err() {
                    ok = false;
                    break;
                }
            }
            if ok {
                return Ok(());
            }
            *g = None;
            if attempt == 1 {
                break;
            }
        }
        Err(WireError::unavailable("serve-sim's input channel closed"))
    }

    /// A plain GET to serve-sim (HTTP/1.0: the body runs to the close, never chunked): its body when 200.
    pub async fn get(&self, path: &str) -> Result<Vec<u8>> {
        // the accessibility tree walks every element through the simulator: seconds on a busy Mac (15 s seen)
        let wait = if path.ends_with("/ax") { AX } else { HTTP };
        let port = self.port;
        let path = path.to_owned();
        tokio::time::timeout(wait, async move {
            let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.map_err(io)?;
            tcp.write_all(format!("GET {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes()).await.map_err(io)?;
            let mut all = Vec::new();
            tcp.read_to_end(&mut all).await.map_err(io)?;
            let i = all.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| WireError::unavailable("serve-sim answered nothing"))?;
            let head = String::from_utf8_lossy(&all[..i]).into_owned();
            if head.split(' ').nth(1).is_none_or(|c| c != "200") {
                return Err(WireError::unavailable(format!("serve-sim: {}", head.lines().next().unwrap_or_default())));
            }
            Ok(all.split_off(i + 4))
        })
        .await
        .map_err(|_| WireError::unavailable("serve-sim didn't answer"))?
    }

    /// The MJPEG stream's body, as it comes (HTTP/1.0, so not chunked): the head is read off first.
    pub async fn stream(&self) -> Result<(TcpStream, Vec<u8>)> {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.port)).await.map_err(io)?;
        let req = format!("GET /helper/{}/stream.mjpeg HTTP/1.0\r\nHost: 127.0.0.1:{}\r\n\r\n", self.udid, self.port);
        tcp.write_all(req.as_bytes()).await.map_err(io)?;
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        let i = tokio::time::timeout(HTTP, async {
            loop {
                let n = tcp.read(&mut chunk).await.map_err(io)?;
                if n == 0 {
                    return Err(WireError::unavailable("serve-sim closed the screen"));
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    return Ok(i);
                }
            }
        })
        .await
        .map_err(|_| WireError::unavailable("serve-sim's screen didn't answer"))??;
        let head = String::from_utf8_lossy(&buf[..i]).into_owned();
        if head.split(' ').nth(1).is_none_or(|c| c != "200") {
            return Err(WireError::unavailable(format!("serve-sim's screen: {}", head.lines().next().unwrap_or_default())));
        }
        let rest = buf.split_off(i + 4);
        Ok((tcp, rest))
    }
}

#[allow(clippy::needless_pass_by_value)] // `.map_err(io)` hands it over
fn io(e: std::io::Error) -> WireError {
    WireError::unavailable(format!("serve-sim: {e}"))
}

/// A frame mask: any 4 bytes do on loopback (masking guards proxies, not secrets); varied so no two frames match.
fn mask() -> [u8; 4] {
    static N: AtomicU32 = AtomicU32::new(0x9e37_79b9);
    N.fetch_add(0x6d2b_79f5, Ordering::Relaxed).to_le_bytes()
}

/// A free loopback port (the OS picks, wisp lets go of it, serve-sim takes it a moment later).
async fn free_port() -> Result<u16> {
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.map_err(io)?;
    let port = l.local_addr().map_err(io)?.port();
    drop(l);
    Ok(port)
}
