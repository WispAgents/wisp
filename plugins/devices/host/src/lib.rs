//! wisp.devices (ADR-0181): a live iOS Simulator in Design mode's stage, beside a task's chat.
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

mod sim;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tokio::io::AsyncReadExt;
use wisp_devices_api::{self as api, Devices, Done, Opened};
use wisp_devices_core::{apps, hid, keys, mjpeg, simctl};
use wisp_kernel::http::{Request, Response, Route};
use wisp_kernel::services::Paths;
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_proc::{Env, ExecOpts, ExecResult, Proc};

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
    /// what simctl (and serve-sim, which runs it) needs: see [`developer_env`]
    env: Env,
    sims: tokio::sync::Mutex<HashMap<String, Arc<Sim>>>,
    /// one install at a time
    install: tokio::sync::Mutex<()>,
}

fn state(slot: &Slot) -> Result<Arc<State>> {
    slot.get().cloned().ok_or_else(|| WireError::unavailable("wisp.devices is starting"))
}

fn on(ctx: &Ctx) -> bool {
    ctx.setting(api::SETTING_ON).and_then(|v| v.as_bool()) == Some(true)
}

const OFF: &str = "Devices is off: switch it on in Settings (devices.on).";
const NO_MAC: &str = "The iOS Simulator needs a Mac with Xcode.";

/// `xcrun simctl` is Xcode's, not the Command Line Tools': when `xcode-select` points at the tools (a common
/// setup: Homebrew installs them) and `DEVELOPER_DIR` isn't set, wisp points it at Xcode itself.
fn developer_env(set: Option<&str>, selected: Option<&str>, xcode_exists: bool) -> Env {
    let tools = selected.is_none_or(|p| p.trim_end().ends_with("CommandLineTools"));
    if set.is_none() && tools && xcode_exists { Env::default().with("DEVELOPER_DIR", XCODE) } else { Env::default() }
}

const XCODE: &str = "/Applications/Xcode.app/Contents/Developer";

fn udid_of(id: &str) -> Result<String> {
    simctl::udid(id).map(str::to_owned).ok_or_else(|| WireError::invalid(format!("No device \"{id}\" (ios:<udid>).")))
}

impl State {
    fn live(&self) -> Result<()> {
        if !on(&self.ctx) {
            return Err(WireError::unavailable(OFF));
        }
        if !cfg!(target_os = "macos") {
            return Err(WireError::unavailable(NO_MAC));
        }
        Ok(())
    }

    async fn run(&self, bin: &str, args: &[String], input: Option<Vec<u8>>, wait: Duration) -> Result<ExecResult> {
        let opts =
            ExecOpts { env: self.env.clone(), input, timeout: Some(wait), scope: Some(self.ctx.scope().clone()), ..ExecOpts::default() };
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
        if !cfg!(target_os = "macos") {
            out.hints.push(NO_MAC.to_owned());
            return out;
        }
        match self.simctl(["list", "devices", "available", "-j"].map(str::to_owned).to_vec(), None).await {
            Ok(r) if r.exit.success() => match serde_json::from_slice(&r.stdout) {
                Ok(v) => out.devices = simctl::devices(&v),
                Err(_) => out.hints.push("simctl's list didn't read as JSON.".to_owned()),
            },
            _ => {
                out.hints.push("Install Xcode (App Store), open it once, then add a simulator in Xcode → Settings → Components.".to_owned())
            }
        }
        if out.devices.is_empty() && out.hints.is_empty() {
            out.hints.push("No iOS simulators: add one in Xcode → Settings → Components.".to_owned());
        }
        out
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

    async fn open(&self, udid: &str) -> Result<Arc<Sim>> {
        let mut sims = self.sims.lock().await;
        if let Some(s) = sims.get(udid)
            && s.running()
        {
            return Ok(s.clone());
        }
        let (node, script) = self.serve_sim().await?;
        let s = Sim::start(&self.ctx, &self.proc, self.env.clone(), &node, &script, udid).await?;
        tracing::info!(target: "wisp.devices", udid, port = s.port, "simulator on show");
        sims.insert(udid.to_owned(), s.clone());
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
        let orientation = lock(&sim.screen).orientation.clone();
        let (x, y) = hid::upright(&orientation, a.x.unwrap_or(0.5), a.y.unwrap_or(0.5));
        let (dx, dy) = match hid::turn(&orientation) {
            90 => (a.dy.unwrap_or(0.0), -a.dx.unwrap_or(0.0)),
            -90 => (-a.dy.unwrap_or(0.0), a.dx.unwrap_or(0.0)),
            180 => (-a.dx.unwrap_or(0.0), -a.dy.unwrap_or(0.0)),
            _ => (a.dx.unwrap_or(0.0), a.dy.unwrap_or(0.0)),
        };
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
    async fn reap(&self) {
        let mut sims = self.sims.lock().await;
        let mut gone = Vec::new();
        for (u, s) in sims.iter() {
            let idle = s.viewers.load(Ordering::Relaxed) == 0 && lock(&s.idle_since).elapsed() > IDLE;
            if !s.running() || idle {
                gone.push(u.clone());
            }
        }
        for u in gone {
            if let Some(s) = sims.remove(&u) {
                s.stop().await;
            }
        }
    }
}

/// Counts a page on a sim's stream for as long as it's held.
struct Watching(Arc<Sim>);
impl Watching {
    fn new(s: Arc<Sim>) -> Self {
        s.viewers.fetch_add(1, Ordering::Relaxed);
        Self(s)
    }
}
impl Drop for Watching {
    fn drop(&mut self) {
        if self.0.viewers.fetch_sub(1, Ordering::Relaxed) == 1 {
            *lock(&self.0.idle_since) = Instant::now();
        }
    }
}

fn stream_route(slot: Slot) -> Route {
    Route {
        method: "GET",
        pattern: api::STREAM_PATH,
        permission: api::permissions::READ,
        doc: true,
        summary: "A device's screen: multipart/x-mixed-replace JPEG frames (an <img> shows it)",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req: Request| {
            let slot = slot.clone();
            Box::pin(async move {
                let st = state(&slot)?;
                st.live()?;
                let udid = udid_of(req.param("id").unwrap_or_default())?;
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
                st.boot(&udid_of(&a.id)?).await?;
                Ok(Done { ok: true })
            }
        });
        let sl = slot.clone();
        s.command::<api::Open, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                let s = st.open(&udid_of(&a.id)?).await?;
                let sc = lock(&s.screen).clone();
                let turn = hid::turn(&sc.orientation);
                Ok(Opened {
                    stream: format!("/api/devices/{}/stream", a.id),
                    width: sc.width,
                    height: sc.height,
                    orientation: sc.orientation,
                    turn,
                })
            }
        });
        let sl = slot.clone();
        s.command::<api::Input, _, _>(move |_ctx, _call, a: api::InputArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                st.input(a).await?;
                Ok(Done { ok: true })
            }
        });
        let sl = slot.clone();
        s.command::<api::Control, _, _>(move |_ctx, _call, a: api::ControlArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                st.control(a).await?;
                Ok(Done { ok: true })
            }
        });
        let sl = slot.clone();
        s.command::<api::Ui, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                let udid = udid_of(&a.id)?;
                let s = st.shown(&udid).await?;
                let body = s.get(&format!("/helper/{udid}/ax")).await?;
                serde_json::from_slice(&body).map_err(|e| WireError::internal(format!("serve-sim's ax: {e}")))
            }
        });
        let sl = slot.clone();
        s.command::<api::Apps, _, _>(move |_ctx, _call, a: api::DeviceArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.live()?;
                st.apps(&udid_of(&a.id)?).await
            }
        });
        s.on_start(move |ctx| async move {
            let proc = ctx.service::<Proc>()?.as_ref().clone();
            let home = ctx.service::<Paths>()?.home().to_owned();
            let env = if cfg!(target_os = "macos") {
                let selected = proc
                    .exec("xcode-select", &["-p".to_owned()], ExecOpts { timeout: Some(Duration::from_secs(5)), ..ExecOpts::default() })
                    .await
                    .ok();
                let selected = selected.filter(|r| r.exit.success()).map(|r| r.stdout_text());
                let set = std::env::var("DEVELOPER_DIR").ok();
                developer_env(set.as_deref(), selected.as_deref(), tokio::fs::try_exists(XCODE).await.unwrap_or(false))
            } else {
                Env::default()
            };
            let st = Arc::new(State {
                ctx: ctx.clone(),
                proc,
                home,
                env,
                sims: tokio::sync::Mutex::default(),
                install: tokio::sync::Mutex::default(),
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
        assert_eq!(udid_of("ios:AB-12").ok().as_deref(), Some("AB-12"));
        assert!(udid_of("android:emulator-5554").is_err());
        assert!(udid_of("ios:../x").is_err());
    }
}
