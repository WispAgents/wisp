//! `wisp_device` (ADR-0188): everything the user does with a device, an agent does too. It lists, boots and shows
//! devices (the task's Design stage switches to the one shown), reads the screen as a picture (a PNG path) and as its
//! elements (words, ids, places), taps (a place or an element by its words), swipes, types, presses keys and buttons,
//! and runs every control (rotate, appearance, location, push, permission, link, launch), plus the device's logs.
//! Places are in the units `ui` gives: points on iOS, pixels on Android, as the screen is seen.

use std::fmt::Write as _;
use std::time::Duration;

use serde_json::Value;
use wisp_devices_api::{self as api, AgentDeviceArgs, AgentText, Power};
use wisp_devices_core::ax::{self, Element};
use wisp_kernel::{Result, WireError};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as rt;

use crate::{State, is_android, udid_of};

const SWIPE_MS: u64 = 300;
const STEP: Duration = Duration::from_millis(16);

fn said(text: impl Into<String>) -> AgentText {
    AgentText { text: Some(text.into()), error: None }
}
fn refused(error: impl Into<String>) -> AgentText {
    AgentText { text: None, error: Some(error.into()) }
}

impl State {
    pub(crate) async fn agent(&self, a: AgentDeviceArgs) -> AgentText {
        match self.agent_inner(&a).await {
            Ok(t) => said(t),
            Err(e) => refused(e.message),
        }
    }

    #[allow(clippy::many_single_char_names, clippy::too_many_lines)] // one arm per action; x, y, w, h: a screen's places
    async fn agent_inner(&self, a: &AgentDeviceArgs) -> Result<String> {
        let action = if a.action.is_empty() { "list" } else { a.action.as_str() };
        if action == "list" {
            return Ok(self.agent_list(&a.session).await);
        }
        let id = self.pick_device(a).await?;
        let input = |kind: &str| api::InputArgs { id: id.clone(), kind: kind.to_owned(), ..Default::default() };
        let control = |action: &str| api::ControlArgs { id: id.clone(), action: action.to_owned(), ..Default::default() };
        match action {
            "boot" => {
                self.boot_any(&id).await?;
                Ok(format!("{id} is up."))
            }
            "show" => {
                self.boot_any(&id).await?;
                self.open_any(&id).await?;
                self.show_on(&a.session, &id).await?;
                Ok(format!(
                    "{id} is on this task's Design stage (the user sees it when Design mode is open: Design in the task's head). \
                     Their pins on it come back to you as their next message, with the element and a screenshot."
                ))
            }
            "screenshot" => {
                let shot = self.screenshot(&id).await?;
                let png = tokio::fs::read(&shot.path).await.unwrap_or_default();
                let size = ax::png_size(&png).map(|(w, h)| format!(" ({w}×{h} px)")).unwrap_or_default();
                let screen = self
                    .screen_size(&id)
                    .await
                    .ok()
                    .map(|(w, h)| format!(" The screen is {w:.0}×{h:.0} in `ui` units: scale a point in the picture by that."))
                    .unwrap_or_default();
                Ok(format!("Saved {}{size}: open it to see the screen.{screen}", shot.path))
            }
            "ui" => {
                let tree = self.ui_tree(&id).await?;
                let (w, h) = ax::screen(&tree).unwrap_or((0.0, 0.0));
                let els = ax::elements(&tree);
                if els.is_empty() {
                    return Ok(format!(
                        "Screen {w:.0}×{h:.0}: nothing on it is named (it may still be loading, or drawn without accessibility: a \
                         game, a canvas, a web page on iOS). Take a screenshot and tap by x,y in these units."
                    ));
                }
                let mut out = format!(
                    "Screen {w:.0}×{h:.0} ({}). {} elements, as x,y w×h:\n",
                    if is_android(&id) { "pixels" } else { "points" },
                    els.len()
                );
                for e in els.iter().take(300) {
                    let _ = writeln!(out, "{}", e.line());
                }
                if els.len() > 300 {
                    let _ = writeln!(out, "…and {} more below: swipe to bring them up.", els.len() - 300);
                }
                Ok(out)
            }
            "tap" => {
                let (x, y, what) = self.place(&id, a).await?;
                let (w, h) = self.screen_size(&id).await?;
                self.input_any(api::InputArgs { phase: Some("begin".into()), x: Some(x / w), y: Some(y / h), ..input("touch") }).await?;
                tokio::time::sleep(Duration::from_millis(a.ms.unwrap_or(40).min(5000))).await;
                self.lift(input("touch"), x / w, y / h).await?;
                Ok(format!("Tapped {what} at {x:.0},{y:.0}."))
            }
            "swipe" => {
                let (Some(x), Some(y), Some(x2), Some(y2)) = (a.x, a.y, a.x2, a.y2) else {
                    return Err(WireError::invalid("A swipe goes from x,y to x2,y2 (in `ui` units)."));
                };
                let (w, h) = self.screen_size(&id).await?;
                let ms = a.ms.unwrap_or(SWIPE_MS).clamp(50, 5000);
                let steps = (ms / 16).max(3);
                let at = |i: u64| {
                    #[allow(clippy::cast_precision_loss)]
                    let k = i as f64 / steps as f64;
                    ((x + (x2 - x) * k) / w, (y + (y2 - y) * k) / h)
                };
                self.input_any(api::InputArgs { phase: Some("begin".into()), x: Some(x / w), y: Some(y / h), ..input("touch") }).await?;
                for i in 1..=steps {
                    tokio::time::sleep(STEP).await;
                    let (fx, fy) = at(i);
                    if let Err(e) =
                        self.input_any(api::InputArgs { phase: Some("move".into()), x: Some(fx), y: Some(fy), ..input("touch") }).await
                    {
                        // the finger comes up whatever happened, or the next tap lands as a drag
                        let _ = self.lift(input("touch"), fx, fy).await;
                        return Err(e);
                    }
                }
                self.lift(input("touch"), x2 / w, y2 / h).await?;
                Ok(format!("Swiped from {x:.0},{y:.0} to {x2:.0},{y2:.0} in {ms} ms."))
            }
            "type" => {
                if a.value.is_empty() {
                    return Err(WireError::invalid("type needs value: the text."));
                }
                self.input_any(api::InputArgs { value: Some(a.value.clone()), ..input("text") }).await?;
                Ok(format!("Typed {} characters.", a.value.chars().count()))
            }
            "key" => {
                self.input_any(api::InputArgs { value: Some(a.value.clone()), ..input("key") }).await?;
                Ok(format!("Pressed {}.", a.value))
            }
            "button" => {
                if is_android(&id) {
                    self.input_any(api::InputArgs { value: Some(a.value.clone()), ..input("button") }).await?;
                } else if a.value == "home" {
                    self.control_any(control("home")).await?;
                } else {
                    self.input_any(api::InputArgs { value: Some(a.value.clone()), ..input("button") }).await?;
                }
                Ok(format!("Pressed {}.", a.value))
            }
            "rotate" | "appearance" | "location" | "push" | "permission" | "url" | "launch" => {
                let c = api::ControlArgs {
                    value: (!a.value.is_empty()).then(|| a.value.clone()),
                    app: (!a.app.is_empty()).then(|| a.app.clone()),
                    service: (!a.service.is_empty()).then(|| a.service.clone()),
                    ..control(action)
                };
                self.control_any(c).await?;
                Ok(format!("{action}: done on {id}."))
            }
            "apps" => {
                let apps = if is_android(&id) { self.droid_apps(&id).await? } else { self.apps(&udid_of(&id)?).await? };
                Ok(apps
                    .iter()
                    .map(|p| if p.name == p.id { p.id.clone() } else { format!("{} ({})", p.name, p.id) })
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            "logs" => self.logs(&id, &a.app).await,
            other => Err(WireError::invalid(format!(
                "No action \"{other}\": list, boot, show, screenshot, ui, tap, swipe, type, key, button, rotate, appearance, location, push, permission, url, launch, apps, logs."
            ))),
        }
    }

    /// Puts `id` on the task's stage (empty: its app): `ext["wisp.devices"]`, written as the plugin itself (the slot
    /// is its own; an agent may not write a task's plugin fields), with a count the stage follows.
    /// What this task shows (its id, "" for the app, and its count): remembered here, else read back from the task (a
    /// restarted wisp still knows the task's device, and its count goes on from there, so the stage sees the next one).
    async fn shown_of(&self, session: &str) -> Option<(String, u64)> {
        if let Some(s) = self.shown.lock().await.get(session).cloned() {
            return Some(s);
        }
        let task = self.ctx.run::<rt::Get>(&self.ctx.root_call(), rt::IdArgs { id: session.into() }).await.ok()?;
        let s: api::Shown = serde_json::from_value(task.ext.get(api::PLUGIN_ID)?.clone()).ok()?;
        Some(self.shown.lock().await.entry(session.to_owned()).or_insert((s.id, s.seq)).clone())
    }

    pub(crate) async fn show_on(&self, session: &str, id: &str) -> Result<()> {
        let before = self.shown_of(session).await;
        let seq = {
            let mut shown = self.shown.lock().await;
            let seq = shown.get(session).or(before.as_ref()).map_or(1, |(_, s)| s + 1);
            // kept when it's the app too, so the count only grows
            shown.insert(session.to_owned(), (id.to_owned(), seq));
            seq
        };
        let value = serde_json::to_value(api::Shown { id: id.to_owned(), seq }).unwrap_or(Value::Null);
        // set-ext: whole one writer: only wisp.devices writes its slot, and `seq` comes from its own map, so a later show always wins
        let set = rt::SetExtArgs { id: SessionId(session.to_owned()), plugin: api::PLUGIN_ID.into(), value, expect: None };
        self.ctx.run::<rt::SetExt>(&self.ctx.root_call(), set).await.map(|_| ())
    }

    async fn agent_list(&self, session: &str) -> String {
        let l = self.list().await;
        if !l.on {
            return OFF_AGENT.to_owned();
        }
        let shown = self.shown_of(session).await.map(|(id, _)| id);
        let mut out = String::new();
        // the ones that are on first: an agent picks from the top
        let mut devices: Vec<&api::Device> = l.devices.iter().collect();
        devices.sort_by_key(|d| !matches!(d.power, Power::Booted));
        for d in devices {
            let power = match d.power {
                Power::Booted => "on",
                Power::Booting => "starting",
                Power::Shutdown => "off",
            };
            let mark = if shown.as_deref() == Some(d.id.as_str()) { " · on this task's stage" } else { "" };
            let _ = writeln!(out, "{} · {} · {} · {power}{mark}", d.id, d.name, d.os);
        }
        if out.is_empty() {
            out.push_str("No devices.\n");
        }
        for h in &l.hints {
            let _ = writeln!(out, "{h}");
        }
        out
    }

    /// The device asked for: named, or this task's, or the only one on.
    async fn pick_device(&self, a: &AgentDeviceArgs) -> Result<String> {
        if !a.device.is_empty() {
            return Ok(a.device.clone());
        }
        if let Some((id, _)) = self.shown_of(&a.session).await
            && !id.is_empty()
        {
            return Ok(id);
        }
        let l = self.list().await;
        let on: Vec<_> = l.devices.iter().filter(|d| d.power == Power::Booted).collect();
        match on.as_slice() {
            [one] => Ok(one.id.clone()),
            [] => Err(WireError::invalid("No device is on: `list` shows them; `boot` or `show` one (device: its id).")),
            _ => Err(WireError::invalid(format!(
                "Several devices are on ({}): say which (device: its id).",
                on.iter().map(|d| d.id.as_str()).collect::<Vec<_>>().join(", ")
            ))),
        }
    }

    pub(crate) async fn boot_any(&self, id: &str) -> Result<()> {
        if is_android(id) { self.android_boot(id).await } else { self.boot(&udid_of(id)?).await }
    }

    pub(crate) async fn open_any(&self, id: &str) -> Result<()> {
        if is_android(id) { self.droid_open(id).await.map(|_| ()) } else { self.open(&udid_of(id)?).await.map(|_| ()) }
    }

    pub(crate) async fn input_any(&self, a: api::InputArgs) -> Result<()> {
        if is_android(&a.id) { self.droid_input(&a).await } else { self.input(a).await }
    }

    pub(crate) async fn control_any(&self, a: api::ControlArgs) -> Result<()> {
        if is_android(&a.id) { self.droid_control(&a).await } else { self.control(a).await }
    }

    /// The screen's elements as `devices.ui` answers them.
    pub(crate) async fn ui_tree(&self, id: &str) -> Result<Value> {
        if is_android(id) {
            return self.droid_ui(id).await;
        }
        let udid = udid_of(id)?;
        let s = self.shown(&udid).await?;
        let body = s.get(&format!("/helper/{udid}/ax")).await?;
        serde_json::from_slice(&body).map_err(|e| WireError::internal(format!("serve-sim's ax: {e}")))
    }

    /// The finger up at x,y (0..1).
    async fn lift(&self, touch: api::InputArgs, x: f64, y: f64) -> Result<()> {
        self.input_any(api::InputArgs { phase: Some("end".into()), x: Some(x), y: Some(y), ..touch }).await
    }

    /// The screen's size in `ui` units, as seen.
    async fn screen_size(&self, id: &str) -> Result<(f64, f64)> {
        if let Some((w, h, at)) = self.sizes.lock().await.get(id).copied()
            && at.elapsed() < Duration::from_secs(3)
        {
            return Ok((w, h));
        }
        // Android: from the device, not uiautomator, which fails on a screen that never settles (a blinking caret)
        let (w, h) = if is_android(id) {
            self.droid_screen(id).await?
        } else {
            // in points, as `ui` gives places (serve-sim's own size is in pixels: taps landed at a third of the way)
            ax::screen(&self.ui_tree(id).await?)
                .ok_or_else(|| WireError::unavailable("The screen's size isn't known yet: try again in a moment."))?
        };
        self.sizes.lock().await.insert(id.to_owned(), (w, h, std::time::Instant::now()));
        Ok((w, h))
    }

    /// Where a tap goes: x,y, or the middle of the element whose words or id match `label`.
    async fn place(&self, id: &str, a: &AgentDeviceArgs) -> Result<(f64, f64, String)> {
        if let (Some(x), Some(y)) = (a.x, a.y) {
            return Ok((x, y, "the screen".to_owned()));
        }
        if a.label.trim().is_empty() {
            return Err(WireError::invalid("A tap needs x,y (in `ui` units) or label (an element's words or id)."));
        }
        let tree = self.ui_tree(id).await?;
        let els: Vec<Element> = ax::elements(&tree);
        let e = ax::find(&els, &a.label)
            .ok_or_else(|| WireError::invalid(format!("Nothing on screen is called \"{}\": `ui` lists what is.", a.label.trim())))?;
        let (x, y) = e.middle();
        Ok((x, y, e.name()))
    }

    async fn logs(&self, id: &str, app: &str) -> Result<String> {
        let text = if is_android(id) {
            let serial = self.serial(id).await?;
            let mut args = vec!["logcat", "-d", "-t", "300"];
            let pid;
            if app.is_empty() {
                args.push("*:W");
            } else {
                let p = wisp_devices_core::adb::package(app).ok_or_else(|| WireError::invalid("app is a package name (com.acme.shop)."))?;
                let r = self.adb(Some(&serial), &["shell", "pidof", p]).await?;
                pid = r
                    .stdout_text()
                    .split_whitespace()
                    .next()
                    .map(str::to_owned)
                    .ok_or_else(|| WireError::unavailable(format!("{p} isn't running: launch it first.")))?;
                args.push("--pid");
                args.push(&pid);
            }
            self.adb(Some(&serial), &args).await?.stdout_text()
        } else {
            let udid = udid_of(id)?;
            let exe = if app.is_empty() {
                String::new()
            } else {
                let b = wisp_devices_core::simctl::bundle(app).ok_or_else(|| WireError::invalid("app is a bundle id (com.acme.shop)."))?;
                let r = self.simctl(vec!["get_app_container".into(), udid.clone(), b.to_owned()], None).await?;
                let exe =
                    std::path::Path::new(r.stdout_text().trim()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                if exe.is_empty() {
                    return Err(WireError::unavailable(format!("{b} isn't installed on this simulator.")));
                }
                exe
            };
            let sim = self.shown(&udid).await?;
            let log = crate::sim::lock(&sim.log).clone();
            if log.is_empty() {
                return Ok(
                    "Nothing logged yet: wisp keeps the simulator's log from when it was shown. Do what you want to see, then ask again."
                        .to_owned(),
                );
            }
            let picked = ax::ios_log(log.iter().map(String::as_str), &exe);
            if picked.is_empty() {
                return Ok(if exe.is_empty() {
                    "No errors logged since the simulator was shown.".to_owned()
                } else {
                    format!("{exe} logged nothing since the simulator was shown (is it running?).")
                });
            }
            picked.join("\n")
        };
        Ok(ax::tail(&text, 150, 12_000))
    }
}

const OFF_AGENT: &str = "Devices is off: the user switches it on in Settings → General → Devices. Say so, and what you'd do with it.";

/// `devices.agent` for the plugin's setup.
pub(crate) async fn run(st: &State, a: AgentDeviceArgs) -> AgentText {
    if crate::on(&st.ctx) { st.agent(a).await } else { refused(OFF_AGENT) }
}
