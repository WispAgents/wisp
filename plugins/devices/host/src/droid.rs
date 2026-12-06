//! One Android device on show (ADR-0183): scrcpy-server running on it (`adb shell app_process`, a child in the
//! plugin's scope), reached through an `adb forward` on a loopback port of its own. Its video socket is read once
//! and fanned out to every page watching; its control socket takes touches, keys and text.

use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::{broadcast, watch};
use wisp_devices_core::scrcpy::{self, Packet, VideoReader};
use wisp_kernel::{Ctx, Result, WireError};
use wisp_proc::{ChildHandle, Env, Proc, SpawnOpts};

use crate::sim::lock;

/// The server answers on its socket within a second or two; a cold phone over USB can take longer.
const READY: Duration = Duration::from_secs(20);
/// A write to the control socket: a device that takes nothing for this long is gone (an unplugged phone).
const WRITE: Duration = Duration::from_secs(2);

/// The session packet now and the codec config after it.
type Head = (Option<Arc<Packet>>, Option<Arc<Packet>>);

pub struct Droid {
    pub serial: String,
    pub port: u16,
    adb: String,
    env: Env,
    child: ChildHandle,
    control: tokio::sync::Mutex<OwnedWriteHalf>,
    /// the streamed screen's size in pixels (a rotation changes it)
    pub size: Mutex<(u32, u32)>,
    /// the last session and config packets: what a page joining needs before a key frame
    head: Mutex<Head>,
    pub packets: broadcast::Sender<Arc<Packet>>,
    /// false once the device has gone (its video or control socket closed, a write stalled): every page's stream
    /// ends on it, so the player starts again on a fresh server instead of showing the last frame forever
    alive: Arc<watch::Sender<bool>>,
    pub viewers: AtomicUsize,
    pub idle_since: Mutex<Instant>,
    /// when the touch down now began (a tap's up waits until it has lasted long enough to count)
    pub touched: Mutex<Option<Instant>>,
}

impl std::fmt::Debug for Droid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Droid").field("serial", &self.serial).field("port", &self.port).finish_non_exhaustive()
    }
}

#[allow(clippy::needless_pass_by_value)] // `.map_err(io)` hands it over
fn io(e: std::io::Error) -> WireError {
    WireError::unavailable(format!("scrcpy-server: {e}"))
}

/// A 31-bit session id, different for each start (several wisps, or a restart before the old one let go).
fn scid() -> u32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    #[allow(clippy::cast_possible_truncation)]
    let v = (t as u32) ^ ((t >> 32) as u32) ^ std::process::id().rotate_left(13);
    v & 0x7fff_ffff
}

/// A started server's sockets, before the device is handed out.
struct Up {
    video: TcpStream,
    control: TcpStream,
    reader: VideoReader,
    pending: Vec<Packet>,
    size: (u32, u32),
    chunk: Vec<u8>,
}

impl Droid {
    /// Pushes the server (once per device), forwards a port, starts it and waits for its first screen size. A failure
    /// leaves nothing behind: the server is killed and the forward removed (both piled up when the page retried).
    #[allow(clippy::too_many_lines)] // one start, in the order the server wants it, each step undone on a failure
    pub async fn start(ctx: &Ctx, proc: &Proc, env: Env, adb: &str, jar: &str, serial: &str) -> Result<Arc<Self>> {
        let size = tokio::fs::metadata(jar).await.map_err(io)?.len();
        let there =
            adb_run(ctx, proc, &env, adb, &["-s", serial, "shell", &format!("stat -c %s {} 2>/dev/null", scrcpy::DEVICE_JAR)]).await?;
        if there.stdout_text().trim() != size.to_string() {
            let res = adb_run(ctx, proc, &env, adb, &["-s", serial, "push", jar, scrcpy::DEVICE_JAR]).await?;
            if !res.exit.success() {
                return Err(WireError::unavailable(format!("adb push: {}", res.stderr_text().trim())));
            }
        }
        let id = scid();
        let port = free_port().await?;
        let forward = format!("tcp:{port}");
        let res = adb_run(ctx, proc, &env, adb, &["-s", serial, "forward", &forward, &scrcpy::socket(id)]).await?;
        if !res.exit.success() {
            return Err(WireError::unavailable(format!("adb forward: {}", res.stderr_text().trim())));
        }
        let mut args: Vec<String> =
            ["-s", serial, "shell", &format!("CLASSPATH={}", scrcpy::DEVICE_JAR), "app_process", "/", "com.genymobile.scrcpy.Server"]
                .iter()
                .map(|w| (*w).to_owned())
                .collect();
        args.extend(scrcpy::server_args(id));
        let opts = SpawnOpts { env: env.clone(), no_stdin: true, scope: Some(ctx.scope().clone()), ..SpawnOpts::default() };
        let child = match proc.spawn(adb, &args, opts) {
            Ok(c) => c,
            Err(e) => {
                let _ = adb_run(ctx, proc, &env, adb, &["-s", serial, "forward", "--remove", &forward]).await;
                return Err(WireError::unavailable(format!("scrcpy-server didn't start: {e}")));
            }
        };
        let (child, mut out) = child.split();
        let said = Arc::new(Mutex::new(String::new()));
        {
            let said = said.clone();
            ctx.spawn(async move {
                while let Some(o) = out.recv().await {
                    let mut log = lock(&said);
                    if log.len() < 4000 {
                        log.push_str(&String::from_utf8_lossy(&o.data));
                    }
                }
            });
        }
        let up = match connect(port).await {
            Ok(up) => up,
            Err(e) => {
                let _ = child.kill().await;
                let _ = adb_run(ctx, proc, &env, adb, &["-s", serial, "forward", "--remove", &forward]).await;
                let why = lock(&said).trim().lines().rev().take(3).collect::<Vec<_>>().join(" / ");
                return Err(WireError::unavailable(format!(
                    "{} on {serial}{}",
                    e.message,
                    if why.is_empty() { String::new() } else { format!(": {why}") }
                )));
            }
        };
        let Up { mut video, control, mut reader, pending, size, mut chunk } = up;
        let (mut control_in, control) = control.into_split();
        let (packets, _) = broadcast::channel(512);
        let alive = Arc::new(watch::Sender::new(true));
        let d = Arc::new(Self {
            serial: serial.to_owned(),
            port,
            adb: adb.to_owned(),
            env,
            child,
            control: tokio::sync::Mutex::new(control),
            size: Mutex::new(size),
            head: Mutex::new((None, None)),
            packets,
            alive: alive.clone(),
            viewers: AtomicUsize::new(0),
            idle_since: Mutex::new(Instant::now()),
            touched: Mutex::new(None),
        });
        for p in pending {
            d.take(p);
        }
        // the device's messages (clipboard, acks) are read and let go, so its socket never fills
        {
            let alive = alive.clone();
            ctx.spawn(async move {
                let mut b = [0u8; 4096];
                while matches!(control_in.read(&mut b).await, Ok(n) if n > 0) {}
                alive.send_replace(false);
            });
        }
        let weak = Arc::downgrade(&d);
        ctx.spawn(async move {
            loop {
                let n = video.read(&mut chunk).await;
                let Some(d) = weak.upgrade() else { return };
                let packets = match n {
                    Ok(n) if n > 0 => reader.feed(&chunk[..n]),
                    _ => Err("closed".to_owned()),
                };
                match packets {
                    Ok(ps) => ps.into_iter().for_each(|p| d.take(p)),
                    Err(why) => {
                        tracing::info!(target: "wisp.devices", serial = %d.serial, why, "android video ended");
                        d.alive.send_replace(false);
                        return;
                    }
                }
            }
        });
        Ok(d)
    }

    fn take(&self, p: Packet) {
        let p = Arc::new(p);
        {
            let mut h = lock(&self.head);
            match &*p {
                Packet::Session { width, height } => {
                    *lock(&self.size) = (*width, *height);
                    *h = (Some(p.clone()), None);
                }
                Packet::Media { config: true, .. } => h.1 = Some(p.clone()),
                Packet::Media { .. } => {}
            }
        }
        let _ = self.packets.send(p);
    }

    /// What a page joining gets first: the session and the codec's config.
    pub fn head(&self) -> Vec<Arc<Packet>> {
        let h = lock(&self.head);
        h.0.iter().chain(h.1.iter()).cloned().collect()
    }

    pub fn running(&self) -> bool {
        *self.alive.borrow() && self.child.running()
    }

    /// Resolves once the device has gone: a page's stream ends on it.
    pub fn ended(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let mut rx = self.alive.subscribe();
        async move {
            let _ = rx.wait_for(|alive| !*alive).await;
        }
    }

    pub async fn send(&self, msgs: &[Vec<u8>]) -> Result<()> {
        let written = tokio::time::timeout(WRITE, async {
            let mut c = self.control.lock().await;
            for m in msgs {
                c.write_all(m).await?;
            }
            c.flush().await
        })
        .await;
        match written {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => {
                self.alive.send_replace(false);
                Err(io(e))
            }
            Err(_) => {
                self.alive.send_replace(false);
                Err(WireError::unavailable(format!("{} stopped taking input (unplugged, or stuck)", self.serial)))
            }
        }
    }

    pub async fn stop(&self, proc: &Proc) {
        let _ = self.child.kill().await;
        let args = ["-s", &self.serial, "forward", "--remove", &format!("tcp:{}", self.port)].map(str::to_owned).to_vec();
        let opts = wisp_proc::ExecOpts { env: self.env.clone(), timeout: Some(Duration::from_secs(10)), ..Default::default() };
        let _ = proc.exec(&self.adb, &args, opts).await;
    }
}

/// One adb call for a start, in the plugin's scope.
async fn adb_run(ctx: &Ctx, proc: &Proc, env: &Env, adb: &str, args: &[&str]) -> Result<wisp_proc::ExecResult> {
    let opts = wisp_proc::ExecOpts {
        env: env.clone(),
        timeout: Some(Duration::from_secs(60)),
        scope: Some(ctx.scope().clone()),
        ..Default::default()
    };
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    proc.exec(adb, &args, opts).await.map_err(|e| WireError::unavailable(format!("adb: {e}")))
}

/// Reaches the server behind the forward: the video socket (its first byte, the dummy, says the server's there: the
/// forward accepts at once even when nothing listens yet), then the control socket, then the first screen size.
async fn connect(port: u16) -> Result<Up> {
    let first = tokio::time::timeout(READY, async {
        loop {
            if let Ok(mut tcp) = TcpStream::connect(("127.0.0.1", port)).await {
                let mut one = [0u8; 1];
                if matches!(tcp.read(&mut one).await, Ok(1)) {
                    return tcp;
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    let Ok(mut video) = first else { return Err(WireError::unavailable("scrcpy-server didn't answer")) };
    let control = TcpStream::connect(("127.0.0.1", port)).await.map_err(io)?;
    let mut reader = VideoReader::default();
    let mut pending = reader.feed(&[0]).map_err(WireError::unavailable)?;
    let mut chunk = vec![0u8; 256 * 1024];
    let size = tokio::time::timeout(READY, async {
        loop {
            if let Some(size) = pending.iter().find_map(|p| match p {
                Packet::Session { width, height } => Some((*width, *height)),
                Packet::Media { .. } => None,
            }) {
                return Ok(size);
            }
            let n = video.read(&mut chunk).await.map_err(io)?;
            if n == 0 {
                return Err(WireError::unavailable("scrcpy-server closed its video"));
            }
            pending.extend(reader.feed(&chunk[..n]).map_err(WireError::unavailable)?);
        }
    })
    .await
    .map_err(|_| WireError::unavailable("scrcpy-server sent no screen"))??;
    Ok(Up { video, control, reader, pending, size, chunk })
}

async fn free_port() -> Result<u16> {
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.map_err(io)?;
    let port = l.local_addr().map_err(io)?.port();
    drop(l);
    Ok(port)
}
