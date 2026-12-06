//! wisp-devices-api: the contract of `wisp.devices` (ADR-0181), a live iOS Simulator (and next, an Android emulator or
//! phone) in Design mode's stage, beside a task's chat. Tap, drag and type on it, rotate it, go home, send a test push,
//! set its location, grant or revoke an app's permissions and switch it to dark mode.
//!
//! wisp doesn't capture a simulator's screen itself: `serve-sim` (Apache-2.0, Expo's Evan Bacon) does, a Node CLI with
//! a Swift helper over the Simulator's own frameworks, pinned at [`SERVE_SIM_VERSION`] and installed into wisp's home
//! on first use. The host runs one per simulator shown, reads its MJPEG stream into [`STREAM_PATH`] (so the page, a
//! phone or another computer sees it through wisp), and forwards touches and keys over its WebSocket. Everything
//! else (boot, appearance, location, push, privacy, open a link) is `xcrun simctl`.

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

/// One device wisp can show. `id` is `ios:<udid>` (later `android:<serial>`).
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
}

/// One input: a touch (`phase` begin, move or end, at `x`,`y` as fractions of the screen as the user sees it, turned), a button (`home`, `lock`,
/// `siri`, `volumeUp`, `volumeDown`), text to type, a key (`Enter`, `Backspace`, `Tab`, `Escape`, arrows), or a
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
