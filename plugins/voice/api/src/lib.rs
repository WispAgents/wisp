//! wisp.voice contract (ADR-0220): speech to text on the user's own computer, the same for every frontend.
//!
//! A mic anywhere (the browser, the desktop app, the phone apps, `wisp voice`) streams its audio to the wisp it talks
//! to, and the words come back while the user speaks:
//!
//! - `GET /api/voice/:id` (SSE): a dictation starts. Events: `loading` (`{progress}` 0..1 while the model downloads,
//!   once per computer), `ready`, `partial` (`{text}`: all the words so far), `final` (`{text, ms}`), `error`
//!   (`{message}`). The stream ends after `final`.
//! - `POST /api/voice/:id/audio`: its audio, raw, 16 kHz mono signed 16-bit little endian, ~100 ms a request.
//! - `POST /api/voice/:id/stop`: the user stopped; `final` follows. `DELETE /api/voice/:id`: dropped.
//!
//! `voice.status` says whether this computer can listen (the engine, its model), `voice.install` fetches the model.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;

pub const PLUGIN_ID: &str = "wisp.voice";
/// the routes' permission (a mic streaming to this computer)
pub const LISTEN: &str = "voice:listen";
/// the audio's rate: 16 kHz mono, s16le
pub const RATE: u32 = 16_000;

/// Whether this computer can listen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "voice/")]
pub struct VoiceStatus {
    /// the engine (`wisp-voice`) is on this computer
    pub engine: bool,
    /// its model is downloaded (else the first dictation fetches it, ~110 MB)
    pub model: bool,
    /// the engine is running now (it stops once idle)
    pub running: bool,
    /// the model's download, 0..1, while it runs
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloading: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "voice/")]
pub struct NoArgs {}

#[derive(Debug)]
pub struct Status;
impl Command for Status {
    const ID: &'static str = "voice.status";
    const PERMISSION: Option<&'static str> = Some("voice:read");
    const READ_ONLY: bool = true;
    type Args = NoArgs;
    type Out = VoiceStatus;
    fn args_ts() -> Option<String> {
        Some(<NoArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default()))
    }
}

#[derive(Debug)]
pub struct Install;
impl Command for Install {
    const ID: &'static str = "voice.install";
    const PERMISSION: Option<&'static str> = Some("voice:install");
    type Args = NoArgs;
    type Out = VoiceStatus;
    fn args_ts() -> Option<String> {
        Some(<NoArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default()))
    }
}
