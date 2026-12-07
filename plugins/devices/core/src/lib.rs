//! wisp-devices-core: what `wisp.devices` decides without touching the world (sans-IO): which simulators there are
//! (from `simctl list`), the WebSocket frames it trades with serve-sim, the JPEG frames in serve-sim's MJPEG stream,
//! the keyboard's HID usages, and `simctl`'s arguments for each control; for Android, `adb`'s devices and controls,
//! scrcpy-server's wire and `uiautomator`'s screen tree.

pub mod adb;
pub mod apps;
pub mod ax;
pub mod hid;
pub mod keys;
pub mod mjpeg;
pub mod scrcpy;
pub mod simctl;
pub mod uia;
pub mod ws;
