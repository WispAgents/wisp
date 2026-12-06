//! wisp-devices-api: the contract of `wisp.devices` (ADR-0181), a live iOS Simulator, Android emulator or Android
//! phone in Design mode's stage, beside a task's chat. Tap, drag and type on it, rotate it, go home, send a test push,
//! set its location, grant or revoke an app's permissions and switch it to dark mode.
//!
//! wisp doesn't capture a simulator's screen itself: `serve-sim` (Apache-2.0, Expo's Evan Bacon) does, a Node CLI with
//! a Swift helper over the Simulator's own frameworks, pinned at [`SERVE_SIM_VERSION`] and installed into wisp's home
//! on first use. The host runs one per simulator shown, reads its MJPEG stream into [`STREAM_PATH`] (so the page, a
//! phone or another computer sees it through wisp), and forwards touches and keys over its WebSocket. Everything
//! else (boot, appearance, location, push, privacy, open a link) is `xcrun simctl`.
//!
//! Android is the same through `scrcpy-server` (Apache-2.0, Genymobile), pinned and checked by its SHA-256: pushed to
//! the device, reached through `adb forward`; its H.264 packets go to the page as they come (`WebCodecs` decodes them),
//! its control socket takes the touches and keys, and the rest is `adb` (`cmd uimode`, `pm`, `am`, `emu geo`).

use serde::{Deserialize, Serialize};
use wisp_kernel::Command;

/// The plugin id (manifest `id`).
pub const PLUGIN_ID: &str = "wisp.devices";

/// The setting that switches Devices on (off by default, D-0023).
pub const SETTING_ON: &str = "devices.on";

/// The serve-sim release wisp is built and tested against (npm `serve-sim`).
pub const SERVE_SIM_VERSION: &str = "0.1.49";

/// `GET /api/devices/:id/stream`: the device's screen, `multipart/x-mixed-replace` JPEG frames (an `<img>` shows it).
pub const STREAM_PATH: &str = "/devices/:id/stream";

/// Permissions, each a command's id. Default deny: a capability set names them.
pub mod permissions {
    /// see the devices and their screens
    pub const READ: &str = "devices:read";
    /// touch, type, rotate, boot, and the controls
    pub const USE: &str = "devices:use";
    /// an agent's `wisp_device` on its own task
    pub const AGENT: &str = "devices:agent";
}

/// What a device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Ios,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Simulator,
    Emulator,
    Phone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Power {
    Booted,
    Booting,
    Shutdown,
}

/// One device wisp can show. `id` is `ios:<udid>`, `android:<serial>`, or `avd:<name>` for an emulator that
/// isn't running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub platform: Platform,
    pub kind: Kind,
    /// as its maker names it (`iPhone 17 Pro`)
    pub name: String,
    /// the system and its version (`iOS 27.2`)
    pub os: String,
    pub power: Power,
}

/// `devices.list`'s answer: the devices, and what's missing for more (Xcode, Node), in words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Devices {
    pub devices: Vec<Device>,
    /// switched off in Settings: the list is empty and says so
    pub on: bool,
    #[serde(default)]
    pub hints: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Empty {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct DeviceArgs {
    pub id: String,
}

/// `devices.open`'s answer: where its screen streams, and its size in points (touches are fractions of it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// `/api/devices/<id>/stream`
    pub stream: String,
    /// the screen's frame in pixels, portrait, once known (0 until its first frame)
    pub width: f64,
    pub height: f64,
    /// how the device is held (`portrait`, `landscape_left`, …); the frame stays portrait, so a page turns it
    pub orientation: String,
    /// that turn in degrees clockwise (90 for `landscape_left`)
    pub turn: i32,
    /// what the stream is: `mjpeg` (an `<img>` shows it; iOS) or `h264` (scrcpy's packets: a session packet per
    /// screen size, then 12-byte-headed H.264 packets; Android)
    pub codec: String,
}

/// `devices.screenshot`'s answer: a PNG of the screen now, saved under wisp's home (an agent reads the file).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub path: String,
}

/// One input: a touch (`phase` begin, move or end, at `x`,`y` as fractions of the screen as the user sees it, turned), a button (`home`, `lock`,
/// `siri`, `volumeUp`, `volumeDown`; Android also `back`, `apps`), text to type, a key (`Enter`, `Backspace`, `Tab`, `Escape`, arrows), or a
/// scroll (`dx`,`dy` fractions of the screen at `x`,`y`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct InputArgs {
    pub id: String,
    /// touch, button, text, key, scroll
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub dx: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub dy: Option<f64>,
    /// the button's or key's name, or the text
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub value: Option<String>,
}

/// One control: `home`, `rotate` (value: `portrait`, `landscape_left`, `landscape_right`, `portrait_upside_down`; empty: the
/// next one), `appearance` (light, dark), `location` (`lat,lng`, or empty to clear), `push` (value: the APNs JSON, `app`
/// its bundle id), `permission` (value: grant, revoke or reset; `service`: one of `simctl privacy`'s, such as
/// location, photos, camera, microphone, contacts, calendar; `app` the bundle id), `url` (a link to open).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ControlArgs {
    pub id: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub service: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Done {
    pub ok: bool,
}

/// An app installed on the device (for push and permissions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: String,
}

macro_rules! args_ts {
    ($t:ty) => {
        fn args_ts() -> Option<String> {
            Some(format!("{}{}", <$t as ::ts_rs::TS>::docs().unwrap_or_default(), <$t as ::ts_rs::TS>::inline(&::ts_rs::Config::default())))
        }
    };
}

/// `devices.list`: the simulators (and later emulators and phones) on this computer.
#[derive(Debug)]
pub struct List;
impl Command for List {
    const ID: &'static str = "devices.list";
    const PERMISSION: Option<&'static str> = Some(permissions::READ);
    const READ_ONLY: bool = true;
    type Args = Empty;
    args_ts!(Empty);
    type Out = Devices;
}

/// `devices.boot`: starts a device that's off (the Simulator boots it; nothing opens on screen).
#[derive(Debug)]
pub struct Boot;
impl Command for Boot {
    const ID: &'static str = "devices.boot";
    const PERMISSION: Option<&'static str> = Some(permissions::USE);
    type Args = DeviceArgs;
    args_ts!(DeviceArgs);
    type Out = Done;
}

/// `devices.open`: starts streaming a booted device's screen (`serve-sim`), installing serve-sim the first time.
#[derive(Debug)]
pub struct Open;
impl Command for Open {
    const ID: &'static str = "devices.open";
    const PERMISSION: Option<&'static str> = Some(permissions::USE);
    type Args = DeviceArgs;
    args_ts!(DeviceArgs);
    type Out = Opened;
}

/// `devices.input`: a touch, a button, text or a key on an open device.
#[derive(Debug)]
pub struct Input;
impl Command for Input {
    const ID: &'static str = "devices.input";
    const PERMISSION: Option<&'static str> = Some(permissions::USE);
    type Args = InputArgs;
    args_ts!(InputArgs);
    type Out = Done;
}

/// `devices.control`: home, rotate, appearance, location, push, permission, url.
#[derive(Debug)]
pub struct Control;
impl Command for Control {
    const ID: &'static str = "devices.control";
    const PERMISSION: Option<&'static str> = Some(permissions::USE);
    type Args = ControlArgs;
    args_ts!(ControlArgs);
    type Out = Done;
}

/// `devices.ui`: the screen's accessibility tree (each element's type, label, value and frame in points).
#[derive(Debug)]
pub struct Ui;
impl Command for Ui {
    const ID: &'static str = "devices.ui";
    const PERMISSION: Option<&'static str> = Some(permissions::READ);
    const READ_ONLY: bool = true;
    type Args = DeviceArgs;
    args_ts!(DeviceArgs);
    type Out = serde_json::Value;
}

/// `devices.apps`: the apps installed on the device, users' first (for push and permissions).
#[derive(Debug)]
pub struct Apps;
impl Command for Apps {
    const ID: &'static str = "devices.apps";
    const PERMISSION: Option<&'static str> = Some(permissions::READ);
    const READ_ONLY: bool = true;
    type Args = DeviceArgs;
    args_ts!(DeviceArgs);
    type Out = Vec<App>;
}

#[derive(Debug)]
pub struct Screenshot;
impl Command for Screenshot {
    const ID: &'static str = "devices.screenshot";
    const PERMISSION: Option<&'static str> = Some(permissions::READ);
    const READ_ONLY: bool = true;
    type Args = DeviceArgs;
    args_ts!(DeviceArgs);
    type Out = Shot;
}

/// What an agent asks of a device (`wisp_device`). Which device: `device` (an id from `list`), or the one this task
/// shows, or the only one booted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentDeviceArgs {
    /// the task asking
    pub session: String,
    /// `list` (default), `boot`, `show`, `screenshot`, `ui`, `tap`, `swipe`, `type`, `key`, `button`, `rotate`,
    /// `appearance`, `location`, `push`, `permission`, `url`, `launch`, `apps` or `logs`
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub action: String,
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub device: String,
    /// `tap`, `swipe`: a place on the screen in the units `ui` gives (points on iOS, pixels on Android)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y: Option<f64>,
    /// `swipe`: where it ends
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub x2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub y2: Option<f64>,
    /// `tap`: the element's words or id instead of a place (as `ui` lists them)
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub label: String,
    /// `type`: the text; `key`: `Enter`, `Backspace`, `Tab`, `Escape`, arrows; `button`: `home`, `back`, `lock`, …;
    /// `appearance`: light or dark; `location`: `lat,lng`; `push`: its JSON; `permission`: grant, revoke or reset;
    /// `url`: the link
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub value: String,
    /// `push`, `permission`, `launch`, `logs`: the app's bundle id or package name
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub app: String,
    /// `permission`: camera, microphone, location, contacts, photos, calendar, notifications, motion, …
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub service: String,
    /// `tap`: hold this long (a long press); `swipe`: its duration
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ms: Option<u64>,
}

/// An agent tool's answer: words for the agent, or why not.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct AgentText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

/// What this plugin keeps on a task's row (`ext["wisp.devices"]`): the device an agent put on its Design stage.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Shown {
    /// the device's id
    pub id: String,
    /// bumps with each `show`: the stage switches when it sees a new one
    pub seq: u64,
}

/// `devices.show`: what a task's Design stage shows, kept on its row so another window, a reload and its agent see
/// the same (`id` empty: the task's own app).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct ShowArgs {
    /// the task
    pub session: String,
    /// the device to show; empty hides it
    #[serde(default)]
    #[ts(as = "Option<String>", optional)]
    pub id: String,
}

#[derive(Debug)]
pub struct Show;
impl Command for Show {
    const ID: &'static str = "devices.show";
    const PERMISSION: Option<&'static str> = Some(permissions::USE);
    type Args = ShowArgs;
    args_ts!(ShowArgs);
    type Out = Done;
}

#[derive(Debug)]
pub struct Agent;
impl Command for Agent {
    const ID: &'static str = "devices.agent";
    const PERMISSION: Option<&'static str> = Some(permissions::AGENT);
    type Args = AgentDeviceArgs;
    args_ts!(AgentDeviceArgs);
    type Out = AgentText;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_camel_case_with_lowercase_kinds() {
        let d = Device {
            id: "ios:A".into(),
            platform: Platform::Ios,
            kind: Kind::Simulator,
            name: "iPhone 17".into(),
            os: "iOS 27.2".into(),
            power: Power::Booted,
        };
        let v = serde_json::to_value(&d).ok();
        assert_eq!(
            v,
            Some(
                serde_json::json!({ "id": "ios:A", "platform": "ios", "kind": "simulator", "name": "iPhone 17", "os": "iOS 27.2", "power": "booted" })
            )
        );
    }
}
