//! The Android half of wisp.devices (ADR-0181): emulators and phones over `adb`, their screens through
//! scrcpy-server (pinned, fetched once into `<home>/tools` and checked against its SHA-256), AVDs that aren't
//! running booted with the SDK's `emulator`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use wisp_devices_api::{self as api, Device};
use wisp_devices_core::{adb, scrcpy, uia};
use wisp_kernel::{Result, WireError};
use wisp_proc::ExecResult;

use crate::State;
use crate::droid::Droid;

const ADB: Duration = Duration::from_secs(20);
/// An emulator boots in 20 s to a couple of minutes, cold.
const BOOT: Duration = Duration::from_secs(240);
/// Between typed characters on Android.
const KEY_GAP: Duration = Duration::from_millis(25);

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold(String::new(), |mut acc, b| {
        use std::fmt::Write as _;
        let _ = write!(acc, "{b:02x}");
        acc
    })
}

/// Where the Android SDK usually is, when `ANDROID_HOME` isn't set: Android Studio's default on each system.
fn sdk_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for k in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(p) = std::env::var_os(k) {
            v.push(PathBuf::from(p));
        }
    }
    if let Some(h) = std::env::var_os("HOME") {
        let h = PathBuf::from(h);
        v.push(h.join("Library/Android/sdk"));
        v.push(h.join("Android/Sdk"));
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(l).join("Android").join("Sdk"));
    }
    v
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() }
}

/// `adb` and `emulator`: on PATH, else in the SDK.
pub async fn tools(proc: &wisp_proc::Proc) -> (Option<String>, Option<String>) {
    let mut adb = proc.which("adb", None).await.map(|p| p.display().to_string());
    let mut emulator = None;
    for d in sdk_dirs() {
        let a = d.join("platform-tools").join(exe("adb"));
        if adb.is_none() && tokio::fs::try_exists(&a).await.unwrap_or(false) {
            adb = Some(a.display().to_string());
        }
        let e = d.join("emulator").join(exe("emulator"));
        if emulator.is_none() && tokio::fs::try_exists(&e).await.unwrap_or(false) {
            emulator = Some(e.display().to_string());
        }
    }
    (adb, emulator)
}

impl State {
    async fn adb_bin(&self) -> Result<String> {
        self.android_tools().await.0.ok_or_else(|| WireError::unavailable(NO_ADB))
    }

    pub(crate) async fn adb(&self, serial: Option<&str>, args: &[&str]) -> Result<ExecResult> {
        let mut a: Vec<String> = serial.map(|s| vec!["-s".to_owned(), s.to_owned()]).unwrap_or_default();
        a.extend(args.iter().map(|s| (*s).to_owned()));
        let r = self.run(&self.adb_bin().await?, &a, None, ADB).await?;
        if r.timed_out {
            return Err(WireError::unavailable(format!("adb {} took over {} s", args.first().unwrap_or(&""), ADB.as_secs())));
        }
        Ok(r)
    }

    /// The emulators and phones attached, then the AVDs that aren't running; hints for what's missing.
    pub(crate) async fn android_list(&self, out: &mut api::Devices) {
        if self.android_tools().await.0.is_none() {
            out.hints.push(NO_ADB.to_owned());
            return;
        }
        let Ok(r) = self.adb(None, &["devices", "-l"]).await else {
            out.hints.push("adb didn't answer: run `adb devices` once in a terminal.".to_owned());
            return;
        };
        let attached = adb::attached(&r.stdout_text());
        let mut running_avds = Vec::new();
        let mut found: Vec<Device> = Vec::new();
        let probes = attached.iter().filter(|a| a.state == "device").map(|a| async move {
            let os = self.adb(Some(&a.serial), &["shell", "getprop", "ro.build.version.release"]).await.ok().map(|r| r.stdout_text());
            let avd = if a.serial.starts_with("emulator-") {
                self.adb(Some(&a.serial), &["emu", "avd", "name"])
                    .await
                    .ok()
                    .and_then(|r| r.stdout_text().lines().next().map(|l| l.trim().to_owned()))
            } else {
                None
            };
            (a, os, avd)
        });
        for (a, os, avd) in futures::future::join_all(probes).await {
            if let Some(n) = &avd {
                running_avds.push(n.clone());
                self.avds.lock().await.insert(n.clone(), a.serial.clone());
            }
            found.push(adb::device(a, os.as_deref().filter(|o| !o.trim().is_empty()), avd.as_deref()));
        }
        for a in attached.iter().filter(|a| a.state != "device") {
            if a.state == "unauthorized" {
                out.hints.push(format!("{}: allow USB debugging on the phone (the prompt on its screen).", a.serial));
            }
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        out.devices.extend(found);
        if let Some(emu) = &self.android_tools().await.1 {
            let a = vec!["-list-avds".to_owned()];
            if let Ok(r) = self.run(emu, &a, None, ADB).await {
                out.devices.extend(adb::avds(&r.stdout_text(), &running_avds));
            }
        }
    }

    /// The serial behind an `android:` or `avd:` id (an AVD's running emulator).
    pub(crate) async fn serial(&self, id: &str) -> Result<String> {
        if let Some(s) = adb::serial(id) {
            return Ok(s.to_owned());
        }
        let name = adb::avd(id).ok_or_else(|| WireError::invalid(format!("No device \"{id}\".")))?;
        if let Some(s) = self.avds.lock().await.get(name).cloned() {
            return Ok(s);
        }
        let mut l = api::Devices::default();
        self.android_list(&mut l).await;
        self.avds.lock().await.get(name).cloned().ok_or_else(|| WireError::unavailable(format!("The emulator {name} isn't running.")))
    }

    /// Boots an AVD (the emulator outlives wisp, as one started from Android Studio does) and waits until Android
    /// is up; a phone or a running emulator only waits for that.
    pub(crate) async fn android_boot(&self, id: &str) -> Result<()> {
        // one boot of an emulator at a time: the user's and an agent's both started it, and the second one failed
        let _g = self.start_lock(&format!("boot {id}")).await;
        if let Some(name) = adb::avd(id)
            && self.serial(id).await.is_err()
        {
            {
                let emu = self
                    .android_tools()
                    .await
                    .1
                    .ok_or_else(|| WireError::unavailable("The Android emulator isn't installed (Android Studio → SDK Manager)."))?;
                let args = vec!["-avd".to_owned(), name.to_owned()];
                let opts = wisp_proc::SpawnOpts { env: self.env().await, no_stdin: true, ..Default::default() };
                self.proc.spawn_detached(&emu, &args, opts).map_err(|e| WireError::unavailable(format!("emulator: {e}")))?;
                tracing::info!(target: "wisp.devices", avd = name, "emulator starting");
            }
        }
        let started = Instant::now();
        loop {
            if let Ok(serial) = self.serial(id).await {
                let r = self.adb(Some(&serial), &["shell", "getprop", "sys.boot_completed"]).await;
                if r.is_ok_and(|r| r.stdout_text().trim() == "1") {
                    return Ok(());
                }
            }
            if started.elapsed() > BOOT {
                return Err(WireError::unavailable("The emulator didn't finish booting in 4 minutes."));
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// scrcpy-server, fetched into `<home>/tools` the first time and checked.
    async fn jar(&self) -> Result<PathBuf> {
        let path = self.home.join("tools").join(format!("scrcpy-server-{}", scrcpy::VERSION));
        let _g = self.install.lock().await;
        // checked on every start (it's 90 KB): a file changed since it was fetched is fetched again, never run
        if let Ok(have) = tokio::fs::read(&path).await {
            if sha256_hex(&have) == scrcpy::SHA256 {
                return Ok(path);
            }
            tracing::warn!(target: "wisp.devices", "scrcpy-server on disk doesn't match its checksum: fetching it again");
        }
        tracing::info!(target: "wisp.devices", version = scrcpy::VERSION, "fetching scrcpy-server");
        let fail = |e: String| WireError::unavailable(format!("scrcpy-server didn't download: {e}"));
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| fail(e.to_string()))?;
        let resp = client.get(scrcpy::URL).send().await.and_then(reqwest::Response::error_for_status).map_err(|e| fail(e.to_string()))?;
        let bytes = resp.bytes().await.map_err(|e| fail(e.to_string()))?;
        let sum = sha256_hex(&bytes);
        if sum != scrcpy::SHA256 {
            return Err(fail(format!("its SHA-256 is {sum}, not the pinned one")));
        }
        write_atomic(&path, &bytes).await.map_err(|e| fail(e.to_string()))?;
        Ok(path)
    }

    pub(crate) async fn droid_open(&self, id: &str) -> Result<Arc<Droid>> {
        let serial = self.serial(id).await?;
        let live = |droids: &HashMap<String, Arc<Droid>>| droids.get(&serial).filter(|d| d.running()).cloned();
        if let Some(d) = live(&*self.droids.lock().await) {
            return Ok(d);
        }
        let jar = self.jar().await?;
        let _g = self.start_lock(&serial).await;
        if let Some(d) = live(&*self.droids.lock().await) {
            return Ok(d);
        }
        let old = self.droids.lock().await.remove(&serial);
        if let Some(old) = old {
            old.stop(&self.proc).await;
            self.note_forward(&old.serial, old.port, false).await;
        }
        let d = Droid::start(&self.ctx, &self.proc, self.env().await, &self.adb_bin().await?, &jar.display().to_string(), &serial).await?;
        tracing::info!(target: "wisp.devices", serial, "android on show");
        self.note_forward(&serial, d.port, true).await;
        self.droids.lock().await.insert(serial, d.clone());
        Ok(d)
    }

    /// The screen's size in device pixels, as seen (turned with it): the display's size from `wm size`, the
    /// orientation from the stream's.
    pub(crate) async fn droid_screen(&self, id: &str) -> Result<(f64, f64)> {
        let droid = self.droid_open(id).await?;
        let (sw, sh) = *crate::sim::lock(&droid.size);
        let wm = self.adb(Some(&droid.serial), &["shell", "wm", "size"]).await?.stdout_text();
        let (a, b) = uia::display(&wm, "").ok_or_else(|| WireError::unavailable("adb's wm size said nothing"))?;
        let (long, short) = (a.max(b), a.min(b));
        Ok(if sw > sh { (long, short) } else { (short, long) })
    }

    fn forwards_file(&self) -> PathBuf {
        self.home.join("devices").join("forwards")
    }

    /// Notes (or forgets) a forward wisp made, in `<home>/devices/forwards`: a wisp that quits can't take its forwards
    /// down, so the next one does (`sweep_forwards`); they piled up in `adb forward --list` across restarts.
    pub(crate) async fn note_forward(&self, serial: &str, port: u16, made: bool) {
        let _g = self.start_lock("forwards file").await;
        let path = self.forwards_file();
        let line = format!("{serial} {port}");
        let mut lines: Vec<String> = tokio::fs::read_to_string(&path)
            .await
            .unwrap_or_default()
            .lines()
            .filter(|l| *l != line && !l.trim().is_empty())
            .map(str::to_owned)
            .collect();
        if made {
            lines.push(line);
        }
        if let Some(dir) = path.parent() {
            let _ = tokio::fs::create_dir_all(dir).await;
        }
        let _ = tokio::fs::write(&path, lines.join("\n")).await;
    }

    /// Takes down the forwards an earlier run of this wisp left.
    pub(crate) async fn sweep_forwards(&self, adb: &str) {
        let path = self.forwards_file();
        let text = tokio::fs::read_to_string(&path).await.unwrap_or_default();
        for l in text.lines() {
            let Some((serial, port)) = l.split_once(' ') else { continue };
            if adb::serial_ok(serial) && port.parse::<u16>().is_ok() {
                let args = ["-s", serial, "forward", "--remove", &format!("tcp:{port}")].map(str::to_owned);
                let _ = self.run(adb, &args, None, ADB).await;
            }
        }
        let _ = tokio::fs::remove_file(&path).await;
    }

    pub(crate) async fn droid_input(&self, a: &api::InputArgs) -> Result<()> {
        let droid = self.droid_open(&a.id).await?;
        // an agent driving it with no page open is using it: the reaper leaves it be
        *crate::sim::lock(&droid.idle_since) = std::time::Instant::now();
        if a.kind == "touch" {
            crate::held(&droid.touched, a.phase.as_deref()).await;
        }
        let (sw, sh) = *crate::sim::lock(&droid.size);
        let value = a.value.clone().unwrap_or_default();
        let (x, y) = (a.x.unwrap_or(0.5), a.y.unwrap_or(0.5));
        let msgs: Vec<Vec<u8>> = match a.kind.as_str() {
            "touch" => vec![
                scrcpy::touch(a.phase.as_deref().unwrap_or_default(), x, y, sw, sh)
                    .ok_or_else(|| WireError::invalid("A touch is begin, move or end, at x,y in 0..1."))?,
            ],
            "scroll" => vec![
                scrcpy::scroll(a.dx.unwrap_or(0.0), a.dy.unwrap_or(0.0), x, y, sw, sh)
                    .ok_or_else(|| WireError::invalid("A scroll is dx,dy at x,y."))?,
            ],
            "key" | "button" => {
                let code = scrcpy::named(&value).ok_or_else(|| WireError::invalid(format!("No key \"{value}\".")))?;
                vec![scrcpy::keycode(code, true), scrcpy::keycode(code, false)]
            }
            "text" => {
                if value.chars().count() > 2000 {
                    return Err(WireError::invalid("At most 2000 characters at a time."));
                }
                // one character at a time, a moment apart: injected all at once, a field that reacts to each key (a
                // search that filters as you type) dropped most of them ("check-in" arrived as "hec")
                if value.chars().nth(1).is_some() {
                    for c in value.chars() {
                        droid.send(&scrcpy::text(c.encode_utf8(&mut [0; 4]))).await?;
                        tokio::time::sleep(KEY_GAP).await;
                    }
                    return Ok(());
                }
                scrcpy::text(&value)
            }
            other => return Err(WireError::invalid(format!("No input \"{other}\" (touch, button, text, key, scroll)."))),
        };
        droid.send(&msgs).await
    }

    pub(crate) async fn droid_control(&self, a: &api::ControlArgs) -> Result<()> {
        let value = a.value.clone().unwrap_or_default();
        match a.action.as_str() {
            "home" | "back" | "apps" => {
                let d = self.droid_open(&a.id).await?;
                let code = scrcpy::named(&a.action).unwrap_or(3);
                d.send(&[scrcpy::keycode(code, true), scrcpy::keycode(code, false)]).await
            }
            "rotate" => self.droid_open(&a.id).await?.send(&[scrcpy::rotate()]).await,
            action => {
                let serial = self.serial(&a.id).await?;
                let emulator = serial.starts_with("emulator-");
                let calls =
                    adb::control(action, &value, a.app.as_deref().unwrap_or_default(), a.service.as_deref().unwrap_or_default(), emulator)
                        .map_err(WireError::invalid)?;
                for c in calls {
                    let args: Vec<&str> = c.iter().map(String::as_str).collect();
                    let r = self.adb(Some(&serial), &args).await?;
                    let err = r.stderr_text();
                    // `pm`, `cmd` and `am` say what went wrong on stdout, with a 0 exit
                    let said = format!("{}{}", err.trim(), r.stdout_text().trim());
                    if !r.exit.success() || said.contains("Exception") || said.starts_with("Error") || said.contains("KO:") {
                        return Err(WireError::unavailable(format!("adb {action}: {}", said.lines().next().unwrap_or_default())));
                    }
                }
                Ok(())
            }
        }
    }

    pub(crate) async fn droid_ui(&self, id: &str) -> Result<serde_json::Value> {
        let serial = self.serial(id).await?;
        let wm = self.adb(Some(&serial), &["shell", "wm", "size"]).await.map(|w| w.stdout_text()).unwrap_or_default();
        // uiautomator can't read a screen that's still moving ("could not get idle state"): again, a moment later
        let mut why = String::new();
        for wait in [0, 400, 1200] {
            tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
            let dump = self.dump(&serial).await?;
            match uia::tree(&dump) {
                Ok(t) => return Ok(uia::on_display(t, uia::display(&wm, &dump))),
                Err(e) => why = e,
            }
        }
        Err(WireError::unavailable(format!("{why}: the screen is still changing; try again in a moment.")))
    }

    /// One dump: a screen that never settles (a blinking caret in a web view, an endless animation) keeps uiautomator
    /// waiting, and that says so instead of adb's bare timeout.
    async fn dump(&self, serial: &str) -> Result<String> {
        match self.adb(Some(serial), &["exec-out", "uiautomator", "dump", "/dev/tty"]).await {
            Ok(r) => Ok(r.stdout_text()),
            Err(e) if e.message.contains("took over") => Err(WireError::unavailable(
                "The screen never settled for uiautomator (an animation or a blinking caret): take a screenshot instead, or press Escape or Enter to close the keyboard and try again.",
            )),
            Err(e) => Err(e),
        }
    }

    pub(crate) async fn droid_apps(&self, id: &str) -> Result<Vec<api::App>> {
        let serial = self.serial(id).await?;
        let r = self.adb(Some(&serial), &["shell", "pm", "list", "packages", "-3"]).await?;
        Ok(adb::apps(&r.stdout_text()))
    }

    /// A PNG of the screen as it is now.
    pub(crate) async fn droid_screenshot(&self, id: &str) -> Result<Vec<u8>> {
        let serial = self.serial(id).await?;
        let r = self.adb(Some(&serial), &["exec-out", "screencap", "-p"]).await?;
        if !r.exit.success() || !r.stdout.starts_with(b"\x89PNG") {
            return Err(WireError::unavailable(format!("adb screencap: {}", r.stderr_text().trim())));
        }
        Ok(r.stdout)
    }
}

const NO_ADB: &str = "Android needs adb: install Android Studio (or the platform-tools) and add an emulator in its Device Manager.";

async fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        tokio::fs::create_dir_all(d).await?;
    }
    let tmp = path.with_extension("part");
    tokio::fs::write(&tmp, bytes).await?;
    tokio::fs::rename(&tmp, path).await
}
