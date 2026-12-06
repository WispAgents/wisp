//! wisp-devices-core: what `wisp.devices` decides without touching the world (sans-IO): which simulators there are
//! (from `simctl list`), the WebSocket frames it trades with serve-sim, the JPEG frames in serve-sim's MJPEG stream,
//! the keyboard's HID usages, and `simctl`'s arguments for each control.

pub mod apps;
pub mod hid;
pub mod keys;
pub mod mjpeg;
pub mod simctl;
pub mod ws;
