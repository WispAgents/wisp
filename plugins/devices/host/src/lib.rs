//! wisp.devices (ADR-0188): a live iOS Simulator, Android emulator or Android phone in Design mode's stage, beside a
//! task's chat. iOS is below; Android (adb and scrcpy-server) is in `android.rs` and `droid.rs`.
//!
//! - `devices.list` reads `xcrun simctl list`; `devices.boot` boots one
//! - `devices.open` installs serve-sim (pinned, into `<home>/tools`) the first time and starts one per simulator shown;
//!   `GET /api/devices/:id/stream` passes its screen through as MJPEG, dropping the frames a slow page would only
//!   fall behind on
//! - `devices.input` sends touches, buttons, text and keys down serve-sim's WebSocket; `devices.control` rotates and
//!   goes home through it, and runs `simctl` for appearance, location, push, permissions and links
//! - `devices.ui` is the screen's accessibility tree (for pins and areas on a device); `devices.apps` its apps
//!
//! A serve-sim nobody has watched for [`IDLE`] stops; it all stops with the plugin's scope.

mod agent;
mod android;
mod droid;
mod sim;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tokio::io::AsyncReadExt;
use wisp_devices_api::{self as api, Devices, Done, Opened};
use wisp_devices_core::{apps, hid, keys, mjpeg, scrcpy, simctl};
use wisp_kernel::http::{Request, Response, Route};
use wisp_kernel::services::Paths;
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_proc::{Env, ExecOpts, ExecResult, Proc};

use crate::droid::Droid;
use crate::sim::{Sim, lock};

type Slot = Arc<OnceLock<Arc<State>>>;

/// A simulator's serve-sim with no page watching stops after this long.
const IDLE: Duration = Duration::from_secs(120);
const SIMCTL: Duration = Duration::from_secs(60);
const INSTALL: Duration = Duration::from_secs(300);
/// Between key events (serve-sim's own `type` waits as long): back to back, the Simulator drops some.
const KEY_GAP: Duration = Duration::from_millis(4);

struct State {
    ctx: Ctx,
    proc: Proc,
    home: PathBuf,
    /// what simctl (and serve-sim, which runs it) needs: see [`developer_env`]; found on first use, so a wisp with
    /// Devices off runs nothing for it (every plugin's start holds up boot)
    env: tokio::sync::OnceCell<Env>,
    sims: tokio::sync::Mutex<HashMap<String, Arc<Sim>>>,
    /// `adb` and the SDK's `emulator`: looked for on first use, and again while adb isn't there (installed later)
    android: tokio::sync::Mutex<(Option<String>, Option<String>)>,
    /// Android devices on show, by serial
    droids: tokio::sync::Mutex<HashMap<String, Arc<Droid>>>,
    /// a running AVD's serial, by its name
    avds: tokio::sync::Mutex<HashMap<String, String>>,
    /// the device an agent showed on each task's stage, and the show's count
    shown: tokio::sync::Mutex<HashMap<String, (String, u64)>>,
    /// each device's screen size in `ui` units, a moment old at most (an agent's taps in a row)
    sizes: tokio::sync::Mutex<HashMap<String, (f64, f64, Instant)>>,
    /// one install at a time
    install: tokio::sync::Mutex<()>,
    /// one start at a time per device (and per emulator booting), never one for all: a phone slow to start held up
    /// every other device's touches behind the map's lock
    starting: tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// whether the forwards an earlier run left (it ended without removing them) have been taken down
    swept: std::sync::atomic::AtomicBool,
}

fn state(slot: &Slot) -> Result<Arc<State>> {
    slot.get().cloned().ok_or_else(|| WireError::unavailable("wisp.devices is starting"))
}

fn on(ctx: &Ctx) -> bool {
    ctx.setting(api::SETTING_ON).and_then(|v| v.as_bool()) == Some(true)
}

const OFF: &str = "Devices is off: switch it on in Settings → General → Devices.";
const NO_MAC: &str = "The iOS Simulator needs a Mac with Xcode.";

/// `xcrun simctl` is Xcode's, not the Command Line Tools': when `xcode-select` points at the tools (a common
/// setup: Homebrew installs them) and `DEVELOPER_DIR` isn't set, wisp points it at Xcode itself.
fn developer_env(set: Option<&str>, selected: Option<&str>, xcode_exists: bool) -> Env {
    let tools = selected.is_none_or(|p| p.trim_end().ends_with("CommandLineTools"));
    if set.is_none() && tools && xcode_exists { Env::default().with("DEVELOPER_DIR", XCODE) } else { Env::default() }
}

const XCODE: &str = "/Applications/Xcode.app/Contents/Developer";

/// The shortest press a device takes as a tap: iOS dropped a click whose up came within ~20 ms of its down (a
/// trackpad's tap-to-click, an automated click), so an end that early waits out the rest.
const MIN_PRESS: Duration = Duration::from_millis(60);

/// Notes when a touch began, and holds its end until it has lasted `MIN_PRESS`.
pub(crate) async fn held(touched: &std::sync::Mutex<Option<Instant>>, phase: Option<&str>) {
    match phase {
        Some("begin") => *lock(touched) = Some(Instant::now()),
        Some("end") => {
            let since = lock(touched).take().map(|t| t.elapsed());
            if let Some(left) = since.and_then(|e| MIN_PRESS.checked_sub(e)) {
                tokio::time::sleep(left).await;
            }
        }
        _ => {}
    }
}

fn udid_of(id: &str) -> Result<String> {
    // an id that's none of the three (a bare serial, an emulator's name) says the forms, not "needs a Mac"
    if !id.starts_with("ios:") {
        return Err(WireError::invalid(format!(
            "No device \"{id}\": an id is ios:<udid>, android:<serial> or avd:<name>, as `list` gives them."
        )));
    }
    if !cfg!(target_os = "macos") {
        return Err(WireError::unavailable(NO_MAC));
    }
    simctl::udid(id).map(str::to_owned).ok_or_else(|| WireError::invalid(format!("No device \"{id}\": `list` gives the ids.")))
}

/// An Android device's id (`android:<serial>`, `avd:<name>`); everything else is a simulator's.
fn is_android(id: &str) -> bool {
    id.starts_with("android:") || id.starts_with("avd:")
}

impl State {
    /// simctl's environment: Xcode's developer folder when the Command Line Tools are selected.
    pub(crate) async fn env(&self) -> Env {
        self.env
            .get_or_init(|| async {
                if !cfg!(target_os = "macos") {
                    return Env::default();
                }
                let selected = self
                    .proc
                    .exec("xcode-select", &["-p".to_owned()], ExecOpts { timeout: Some(Duration::from_secs(5)), ..ExecOpts::default() })
                    .await
                    .ok()
                    .filter(|r| r.exit.success())
                    .map(|r| r.stdout_text());
                let set = std::env::var("DEVELOPER_DIR").ok();
                developer_env(set.as_deref(), selected.as_deref(), tokio::fs::try_exists(XCODE).await.unwrap_or(false))
            })
            .await
            .clone()
    }

    /// `adb` and `emulator` as found now (kept once adb is).
    pub(crate) async fn android_tools(&self) -> (Option<String>, Option<String>) {
        let found = {
            let mut t = self.android.lock().await;
            if t.0.is_none() {
                *t = android::tools(&self.proc).await;
            }
            t.clone()
        };
        if let Some(adb) = found.0.as_deref()
            && !self.swept.swap(true, Ordering::Relaxed)
        {
            self.sweep_forwards(adb).await;
        }
        found
    }

    fn live(&self) -> Result<()> {
        if !on(&self.ctx) {
            return Err(WireError::unavailable(OFF));
        }
        Ok(())
    }

    async fn run(&self, bin: &str, args: &[String], input: Option<Vec<u8>>, wait: Duration) -> Result<ExecResult> {
        let opts =
            ExecOpts { env: self.env().await, input, timeout: Some(wait), scope: Some(self.ctx.scope().clone()), ..ExecOpts::default() };
        self.proc.exec(bin, args, opts).await.map_err(|e| WireError::unavailable(format!("{bin}: {e}")))
    }

    async fn simctl(&self, args: Vec<String>, input: Option<Vec<u8>>) -> Result<ExecResult> {
        let mut a = vec!["simctl".to_owned()];
        a.extend(args);
        let r = self.run("xcrun", &a, input, SIMCTL).await?;
        if r.timed_out {
            return Err(WireError::unavailable(format!("simctl {} took over {} s", a.get(1).map_or("", String::as_str), SIMCTL.as_secs())));
        }
        Ok(r)
    }

    async fn list(&self) -> Devices {
        let mut out = Devices { on: on(&self.ctx), ..Devices::default() };
        if !out.on {
            return out;
        }
        if cfg!(target_os = "macos") {
            self.ios_list(&mut out).await;
        }
        self.android_list(&mut out).await;
        // say what's missing only when nothing's there: a working Android setup needs no word on Xcode
        if out.devices.is_empty() {
            if !cfg!(target_os = "macos") {
                out.hints.insert(0, NO_MAC.to_owned());
            }
        } else {
            out.hints.retain(|h| h.contains(": allow USB debugging") || h.starts_with("adb didn't answer"));
        }
        out
    }

    async fn ios_list(&self, out: &mut Devices) {
        match self.simctl(["list", "devices", "available", "-j"].map(str::to_owned).to_vec(), None).await {
            Ok(r) if r.exit.success() => match serde_json::from_slice(&r.stdout) {
                Ok(v) => out.devices = simctl::devices(&v),
                Err(_) => out.hints.push("simctl's list didn't read as JSON.".to_owned()),
            },
            _ => {
                out.hints
                    .push("Install Xcode (App Store), open it once, then add a simulator in Xcode → Settings → Components.".to_owned());
            }
        }
        if out.devices.is_empty() && out.hints.is_empty() {
            out.hints.push("No iOS simulators: add one in Xcode → Settings → Components.".to_owned());
        }
    }

    async fn boot(&self, udid: &str) -> Result<()> {
        let r = self.simctl(vec!["boot".to_owned(), udid.to_owned()], None).await?;
        let err = String::from_utf8_lossy(&r.stderr);
        if r.exit.success() || err.contains("current state: Booted") {
            return Ok(());
        }
        Err(WireError::unavailable(format!("The simulator didn't boot: {}", err.trim())))
    }

    /// serve-sim's script, installed into `<home>/tools/serve-sim-<version>` the first time.
    async fn serve_sim(&self) -> Result<(String, String)> {
        let node = self
            .proc
            .which("node", None)
            .await
            .ok_or_else(|| WireError::unavailable("Devices needs Node 20 or newer (nodejs.org) for serve-sim."))?;
        let dir = self.home.join("tools").join(format!("serve-sim-{}", api::SERVE_SIM_VERSION));
        let script = dir.join("node_modules/serve-sim/dist/serve-sim.js");
        let _g = self.install.lock().await;
        if !tokio::fs::try_exists(&script).await.unwrap_or(false) {
            let npm = self
                .proc
                .which("npm", None)
                .await
                .ok_or_else(|| WireError::unavailable("Devices needs npm (it comes with Node) to install serve-sim."))?;
            tracing::info!(target: "wisp.devices", version = api::SERVE_SIM_VERSION, "installing serve-sim");
            tokio::fs::create_dir_all(&dir).await.map_err(|e| WireError::internal(format!("{}: {e}", dir.display())))?;
            let args = vec![
                "install".to_owned(),
                "--prefix".to_owned(),
                dir.display().to_string(),
                "--no-audit".to_owned(),
                "--no-fund".to_owned(),
                "--omit=dev".to_owned(),
                // nothing it pulls in runs code at install (none of its packages needs to), and it stays the version asked
                "--ignore-scripts".to_owned(),
                "--save-exact".to_owned(),
                format!("serve-sim@{}", api::SERVE_SIM_VERSION),
            ];
            let r = self.run(&npm.display().to_string(), &args, None, INSTALL).await?;
            if !r.exit.success() || !tokio::fs::try_exists(&script).await.unwrap_or(false) {
                let why: String =
                    String::from_utf8_lossy(&r.stderr).trim().chars().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect();
                return Err(WireError::unavailable(format!("serve-sim didn't install: {why}")));
            }
        }
        Ok((node.display().to_string(), script.display().to_string()))
    }

    /// The lock that lets one start of `key` (a device, an emulator's boot) run at a time.
    pub(crate) async fn start_lock(&self, key: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let m = self.starting.lock().await.entry(key.to_owned()).or_default().clone();
        m.lock_owned().await
    }

    async fn open(&self, udid: &str) -> Result<Arc<Sim>> {
        let live = |sims: &HashMap<String, Arc<Sim>>| sims.get(udid).filter(|s| s.running()).cloned();
        if let Some(s) = live(&*self.sims.lock().await) {
            return Ok(s);
        }
        let (node, script) = self.serve_sim().await?;
        let _g = self.start_lock(udid).await;
        if let Some(s) = live(&*self.sims.lock().await) {
            return Ok(s);
        }
        let old = self.sims.lock().await.remove(udid);
        if let Some(old) = old {
            old.stop().await;
        }
        let s = Sim::start(&self.ctx, &self.proc, self.env().await, &node, &script, udid).await?;
        tracing::info!(target: "wisp.devices", udid, port = s.port, "simulator on show");
        self.sims.lock().await.insert(udid.to_owned(), s.clone());
        Ok(s)
    }

    async fn shown(&self, udid: &str) -> Result<Arc<Sim>> {
        let s = self.sims.lock().await.get(udid).cloned();
        match s {
            Some(s) if s.running() => Ok(s),
            _ => self.open(udid).await,
        }
    }

    async fn input(&self, a: api::InputArgs) -> Result<()> {
        let udid = udid_of(&a.id)?;
        let value = a.value.unwrap_or_default();
        let sim = self.shown(&udid).await?;
        // an agent driving it with no page open is using it: the reaper leaves it be
        *lock(&sim.idle_since) = Instant::now();
        let orientation = lock(&sim.screen).orientation.clone();
        let (x, y) = hid::upright(&orientation, a.x.unwrap_or(0.5), a.y.unwrap_or(0.5));
        let (dx, dy) = match hid::turn(&orientation) {
            90 => (a.dy.unwrap_or(0.0), -a.dx.unwrap_or(0.0)),
            -90 => (-a.dy.unwrap_or(0.0), a.dx.unwrap_or(0.0)),
            180 => (-a.dx.unwrap_or(0.0), -a.dy.unwrap_or(0.0)),
            _ => (a.dx.unwrap_or(0.0), a.dy.unwrap_or(0.0)),
        };
        if a.kind == "touch" {
            held(&sim.touched, a.phase.as_deref()).await;
        }
        let msgs: Vec<Vec<u8>> = match a.kind.as_str() {
            "touch" => vec![
                hid::touch(a.phase.as_deref().unwrap_or_default(), x, y)
                    .ok_or_else(|| WireError::invalid("A touch is begin, move or end, at x,y in 0..1."))?,
            ],
            "button" => vec![hid::button(&value).ok_or_else(|| WireError::invalid(format!("No button \"{value}\".")))?],
            "scroll" => vec![hid::scroll(dx, dy, x, y).ok_or_else(|| WireError::invalid("A scroll is dx,dy at x,y."))?],
            "key" => {
                let usage = keys::named(&value).ok_or_else(|| WireError::invalid(format!("No key \"{value}\".")))?;
                [true, false].map(|down| hid::key(keys::Key { down, usage })).to_vec()
            }
            "text" => {
                if value.chars().count() > 2000 {
                    return Err(WireError::invalid("At most 2000 characters at a time."));
                }
                let (k, skipped) = keys::typing(&value);
                if k.is_empty() && skipped > 0 {
                    return Err(WireError::invalid("The simulator's keyboard types US English characters only."));
                }
                k.into_iter().map(hid::key).collect()
            }
            other => return Err(WireError::invalid(format!("No input \"{other}\" (touch, button, text, key, scroll)."))),
        };
        let gap = if matches!(a.kind.as_str(), "text" | "key") { KEY_GAP } else { Duration::ZERO };
        sim.send_paced(&self.ctx, &msgs, gap).await
    }

    async fn control(&self, a: api::ControlArgs) -> Result<()> {
        let udid = udid_of(&a.id)?;
        let value = a.value.unwrap_or_default();
        match a.action.as_str() {
            "home" => {
                let s = self.shown(&udid).await?;
                s.send(&self.ctx, &[hid::button("home").unwrap_or_default()]).await
            }
            "rotate" => {
                let s = self.shown(&udid).await?;
                let to = if value.is_empty() { simctl::next_orientation(&lock(&s.screen).orientation).to_owned() } else { value };
                let m = hid::rotate(&to).ok_or_else(|| WireError::invalid(format!("No orientation \"{to}\".")))?;
                s.send(&self.ctx, &[m]).await?;
                lock(&s.screen).orientation = to;
                Ok(())
            }
            action => {
                let (args, input) =
                    simctl::control(&udid, action, &value, a.app.as_deref().unwrap_or_default(), a.service.as_deref().unwrap_or_default())
                        .map_err(WireError::invalid)?;
                let r = self.simctl(args, input).await?;
                if r.exit.success() {
                    Ok(())
                } else {
                    Err(WireError::unavailable(format!("simctl {action}: {}", String::from_utf8_lossy(&r.stderr).trim())))
                }
            }
        }
    }

    async fn apps(&self, udid: &str) -> Result<Vec<api::App>> {
        let r = self.simctl(vec!["listapps".to_owned(), udid.to_owned()], None).await?;
        if !r.exit.success() {
            return Err(WireError::unavailable(format!("simctl listapps: {}", String::from_utf8_lossy(&r.stderr).trim())));
        }
        let args = ["-convert", "json", "-o", "-", "-"].map(str::to_owned).to_vec();
        let j = self.run("plutil", &args, Some(r.stdout), SIMCTL).await?;
        let v = serde_json::from_slice(&j.stdout).map_err(|e| WireError::internal(format!("listapps: {e}")))?;
        Ok(apps::apps(&v))
    }

    /// Stops each serve-sim nobody has watched for [`IDLE`], and forgets the ones that ended.
    /// Stops what nobody watches or uses any more, and what died. Taken out of the maps first and stopped after, so
    /// a slow stop (adb's forward removal) never holds up other devices.
    async fn reap(&self) {
        let idle = |viewers: &std::sync::atomic::AtomicUsize, since: &std::sync::Mutex<Instant>| {
            viewers.load(Ordering::Relaxed) == 0 && lock(since).elapsed() > IDLE
        };
        let sims: Vec<Arc<Sim>> = {
            let mut sims = self.sims.lock().await;
            let gone: Vec<String> =
                sims.iter().filter(|(_, s)| !s.running() || idle(&s.viewers, &s.idle_since)).map(|(k, _)| k.clone()).collect();
            gone.iter().filter_map(|k| sims.remove(k)).collect()
        };
        for s in sims {
            s.stop().await;
        }
        let droids: Vec<Arc<Droid>> = {
            let mut droids = self.droids.lock().await;
            let gone: Vec<String> =
                droids.iter().filter(|(_, d)| !d.running() || idle(&d.viewers, &d.idle_since)).map(|(k, _)| k.clone()).collect();
            gone.iter().filter_map(|k| droids.remove(k)).collect()
        };
        for d in droids {
            d.stop(&self.proc).await;
            self.note_forward(&d.serial, d.port, false).await;
        }
    }

    /// A PNG of the screen now, saved under `<home>/devices/shots` (the newest 50 kept).
    async fn screenshot(&self, id: &str) -> Result<api::Shot> {
        let dir = self.home.join("devices").join("shots");
        tokio::fs::create_dir_all(&dir).await.map_err(|e| WireError::internal(format!("{}: {e}", dir.display())))?;
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or_default();
        let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        let path = dir.join(format!("{ms}-{safe}.png"));
        if is_android(id) {
            let png = self.droid_screenshot(id).await?;
            tokio::fs::write(&path, &png).await.map_err(|e| WireError::internal(format!("{}: {e}", path.display())))?;
        } else {
            // into the file itself: given `-`, simctl wrote a file named `-` in wisp's folder, not to stdout
            let udid = udid_of(id)?;
            let r =
                self.simctl(vec!["io".into(), udid, "screenshot".into(), "--type=png".into(), path.display().to_string()], None).await?;
            let png = tokio::fs::read(&path).await.unwrap_or_default();
            if !r.exit.success() || !png.starts_with(b"\x89PNG") {
                let _ = tokio::fs::remove_file(&path).await;
                return Err(WireError::unavailable(format!("simctl io screenshot: {}", r.stderr_text().trim())));
            }
        }
        if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
            let mut all = Vec::new();
            while let Ok(Some(e)) = rd.next_entry().await {
                all.push(e.path());
            }
            all.sort();
            let extra = all.len().saturating_sub(50);
            for old in all.into_iter().take(extra) {
                let _ = tokio::fs::remove_file(old).await;
            }
        }
        Ok(api::Shot { path: path.display().to_string() })
    }
}

/// A device a page watches: how many do now, and since when none has.
trait Viewed: Send + Sync + 'static {
    fn viewers(&self) -> &std::sync::atomic::AtomicUsize;
    fn idle_since(&self) -> &std::sync::Mutex<Instant>;
}
impl Viewed for Sim {
    fn viewers(&self) -> &std::sync::atomic::AtomicUsize {
        &self.viewers
    }
    fn idle_since(&self) -> &std::sync::Mutex<Instant> {
        &self.idle_since
    }
}
impl Viewed for Droid {
    fn viewers(&self) -> &std::sync::atomic::AtomicUsize {
        &self.viewers
    }
    fn idle_since(&self) -> &std::sync::Mutex<Instant> {
        &self.idle_since
    }
}

/// Counts a page on a device's stream for as long as it's held.
struct Watching<T: Viewed>(Arc<T>);
impl<T: Viewed> Watching<T> {
    fn new(s: Arc<T>) -> Self {
        s.viewers().fetch_add(1, Ordering::Relaxed);
        Self(s)
    }
}
impl<T: Viewed> Drop for Watching<T> {
    fn drop(&mut self) {
        if self.0.viewers().fetch_sub(1, Ordering::Relaxed) == 1 {
            *lock(self.0.idle_since()) = Instant::now();
        }
    }
}

/// An Android screen to a page: the session and config first, then packets from the next key frame on. A page
/// that falls behind (its buffer full, or the fan-out lapped it) skips to the next key frame, which it asks for.
fn android_stream(st: &State, d: Arc<Droid>) -> Response {
    let (tx, resp) = Response::stream("application/octet-stream");
    let mut rx = d.packets.subscribe();
    let head = d.head();
    let watching = Watching::new(d.clone());
    let ended = d.ended();
    st.ctx.spawn(async move {
        let _w = watching;
        tokio::pin!(ended);
        for p in head {
            if tx.send(p.bytes()).await.is_err() {
                return;
            }
        }
        let _ = d.send(&[scrcpy::reset_video()]).await;
        let mut waiting_key = true;
        loop {
            let p = tokio::select! {
                p = rx.recv() => p,
                () = tx.closed() => return,
                // the device went: the page's player starts again (on a fresh server, or says it can't)
                () = &mut ended => return,
            };
            let p = match p {
                Ok(p) => p,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    waiting_key = true;
                    let _ = d.send(&[scrcpy::reset_video()]).await;
                    continue;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            };
            match &*p {
                scrcpy::Packet::Session { .. } | scrcpy::Packet::Media { config: true, .. } => {}
                scrcpy::Packet::Media { key: true, .. } => waiting_key = false,
                scrcpy::Packet::Media { .. } if waiting_key => continue,
                scrcpy::Packet::Media { .. } => {
                    if tx.capacity() == 0 {
                        waiting_key = true;
                        let _ = d.send(&[scrcpy::reset_video()]).await;
                        continue;
                    }
                }
            }
            if tx.send(p.bytes()).await.is_err() {
                return;
            }
        }
    });
    resp
}

fn stream_route(slot: Slot) -> Route {
    Route {
        method: "GET",
        pattern: api::STREAM_PATH,
        permission: api::permissions::READ,
        doc: true,
        summary: "A device's screen: iOS as multipart/x-mixed-replace JPEG frames (an <img> shows it), Android as scrcpy's H.264 packets",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req: Request| {
            let slot = slot.clone();
            Box::pin(async move {
                let st = state(&slot)?;
                st.live()?;
                let id = req.param("id").unwrap_or_default();
                if is_android(id) {
                    let d = st.droid_open(id).await?;
                    return Ok(android_stream(&st, d));
                }
                let udid = udid_of(id)?;
                let sim = st.shown(&udid).await?;
                let (mut tcp, first) = sim.stream().await?;
                let (tx, resp) = Response::stream(mjpeg::content_type());
                let watching = Watching::new(sim);
                st.ctx.spawn(async move {
                    let _w = watching;
                    let mut r = mjpeg::Reader::default();
                    let mut pending = r.feed(&first);
                    let mut chunk = vec![0u8; 64 * 1024];
                    loop {
                        // only the newest finished frame goes, and only while the page keeps up (two in flight)
                        if let Some(f) = pending.pop() {
                            if tx.is_closed() {
                                return;
                            }
                            if tx.capacity() + 2 >= tx.max_capacity() && tx.send(mjpeg::part(&f)).await.is_err() {
                                return;
                            }
                        }
                        let n = tokio::select! {
                            n = tcp.read(&mut chunk) => n,
                            () = tx.closed() => return,
                        };
                        match n {
                            Ok(n) if n > 0 => pending = r.feed(&chunk[..n]),
                            _ => return,
                        }
                    }
                });
                Ok(resp)
            })
        }),
    }
}

#[derive(Debug, Default)]
pub struct DevicesPlugin;

impl Plugin for DevicesPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    #[allow(clippy::too_many_lines)] // one registration per command
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let slot: Slot = Arc::new(OnceLock::new());
        s.route(stream_route(slot.clone()));
        let sl = slot.clone();
        s.command::<api::List, _, _>(move |_ctx, _call, _a| {
            let sl = sl.clone();
            async move { Ok(state(&sl)?.list().await) }
        });
        let sl = slot.clone();
        s.command::<api::Boot, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                if is_android(&a.id) {
                    st.android_boot(&a.id).await?;
                } else {
                    st.boot(&udid_of(&a.id)?).await?;
                }
                Ok(Done { ok: true })
            }
        });
        let sl = slot.clone();
        s.command::<api::Open, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                if is_android(&a.id) {
                    let d = st.droid_open(&a.id).await?;
                    let (w, h) = *lock(&d.size);
                    return Ok(Opened {
                        stream: format!("/api/devices/{}/stream", a.id),
                        width: f64::from(w),
                        height: f64::from(h),
                        orientation: if w > h { "landscape".into() } else { "portrait".into() },
                        turn: 0,
                        codec: "h264".into(),
                    });
                }
                let s = st.open(&udid_of(&a.id)?).await?;
                let sc = lock(&s.screen).clone();
                let turn = hid::turn(&sc.orientation);
                Ok(Opened {
                    stream: format!("/api/devices/{}/stream", a.id),
                    width: sc.width,
                    height: sc.height,
                    orientation: sc.orientation,
                    turn,
                    codec: "mjpeg".into(),
                })
            }
        });
        let sl = slot.clone();
        s.command::<api::Input, _, _>(move |_ctx, _call, a: api::InputArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                if is_android(&a.id) {
                    st.droid_input(&a).await?;
                } else {
                    st.input(a).await?;
                }
                Ok(Done { ok: true })
            }
        });
        let sl = slot.clone();
        s.command::<api::Control, _, _>(move |_ctx, _call, a: api::ControlArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                if is_android(&a.id) {
                    st.droid_control(&a).await?;
                } else {
                    st.control(a).await?;
                }
                Ok(Done { ok: true })
            }
        });
        let sl = slot.clone();
        s.command::<api::Ui, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                st.ui_tree(&a.id).await
            }
        });
        let sl = slot.clone();
        s.command::<api::Apps, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                if is_android(&a.id) {
                    return st.droid_apps(&a.id).await;
                }
                st.apps(&udid_of(&a.id)?).await
            }
        });
        let sl = slot.clone();
        s.command::<api::Show, _, _>(move |_ctx, _call, a: api::ShowArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                st.show_on(&a.session, &a.id).await?;
                Ok(Done { ok: true })
            }
        });
        let sl = slot.clone();
        s.command::<api::Agent, _, _>(move |_ctx, _call, a: api::AgentDeviceArgs| {
            let sl = sl.clone();
            async move { Ok(agent::run(&*state(&sl)?, a).await) }
        });
        let sl = slot.clone();
        s.command::<api::Screenshot, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                st.screenshot(&a.id).await
            }
        });
        s.on_start(move |ctx| async move {
            let proc = ctx.service::<Proc>()?.as_ref().clone();
            let home = ctx.service::<Paths>()?.home().to_owned();
            let st = Arc::new(State {
                ctx: ctx.clone(),
                proc,
                home,
                env: tokio::sync::OnceCell::new(),
                sims: tokio::sync::Mutex::default(),
                android: tokio::sync::Mutex::default(),
                droids: tokio::sync::Mutex::default(),
                avds: tokio::sync::Mutex::default(),
                shown: tokio::sync::Mutex::default(),
                sizes: tokio::sync::Mutex::default(),
                install: tokio::sync::Mutex::default(),
                starting: tokio::sync::Mutex::default(),
                swept: std::sync::atomic::AtomicBool::new(false),
            });
            let _ = slot.set(st.clone());
            ctx.spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(30));
                loop {
                    tick.tick().await;
                    st.reap().await;
                }
            });
            Ok(())
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn manifest_is_valid_and_off_by_default() {
        let m = DevicesPlugin.manifest();
        assert_eq!(m.id, api::PLUGIN_ID);
        let on = m.settings().into_iter().find(|s| s.key == api::SETTING_ON);
        assert_eq!(on.and_then(|s| s.default), Some(json!(false)), "off by default (D-0023)");
    }

    #[test]
    fn simctl_runs_from_xcode_when_the_command_line_tools_are_selected() {
        let dev = |e: Env| e.set.into_iter().find(|(k, _)| k == "DEVELOPER_DIR").map(|(_, v)| v);
        assert_eq!(dev(developer_env(None, Some("/Library/Developer/CommandLineTools\n"), true)).as_deref(), Some(XCODE));
        assert_eq!(dev(developer_env(None, Some("/Applications/Xcode-beta.app/Contents/Developer"), true)), None, "the user's pick stands");
        assert_eq!(dev(developer_env(Some("/x"), Some("/Library/Developer/CommandLineTools"), true)), None, "their DEVELOPER_DIR too");
        assert_eq!(dev(developer_env(None, Some("/Library/Developer/CommandLineTools"), false)), None, "no Xcode: list says so");
    }

    #[test]
    fn an_id_names_a_simulator_or_nothing() {
        // off a Mac a simulator's id is still read as one, and says it needs a Mac
        if cfg!(target_os = "macos") {
            assert_eq!(udid_of("ios:AB-12").ok().as_deref(), Some("AB-12"));
        } else {
            assert!(udid_of("ios:AB-12").is_err_and(|e| e.message == NO_MAC));
        }
        assert!(udid_of("android:emulator-5554").is_err());
        assert!(is_android("android:emulator-5554") && is_android("avd:Pixel_9") && !is_android("ios:AB"));
        assert!(udid_of("ios:../x").is_err());
    }
}
