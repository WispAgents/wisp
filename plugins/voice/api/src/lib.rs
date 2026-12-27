//! wisp.voice contract (ADR-0220): speech to text on the user's own computer, the same for every frontend.
//!
//! A mic anywhere (the browser, the desktop app, the phone apps, `wisp voice`) streams its audio to the wisp it talks
//! to, and the words come back while the user speaks:
//!
//! - `GET /api/voice/:id` (SSE): a dictation starts. Events: `loading` (`{progress}` 0..1 while the model downloads,
//!   once per computer), `ready`, `partial` (`{text, settled}`: all the words so far, and how many of them, from the
//!   first, aren't expected to change; a wisp from before ADR-0282 leaves `settled` out), `final` (`{text, ms}`), `error`
//!   (`{message}`). The stream ends after `final`. The words come without the ums, and with `?cwd=<folder>` a file of
//!   that project is written by its name ("sync dot rs" → `sync.rs`; ADR-0280).
//! - `POST /api/voice/:id/audio`: its audio, raw, 16 kHz mono signed 16-bit little endian, ~100 ms a request.
//! - `POST /api/voice/:id/stop`: the user stopped; `final` follows. `DELETE /api/voice/:id`: dropped.
//!
//! `voice.status` says whether this computer can listen (the engine, its model), `voice.install` fetches the model.

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use ts_rs::TS;
use wisp_kernel::{BoxFuture, Command, Result, Service};

pub const PLUGIN_ID: &str = "wisp.voice";
/// the routes' permission (a mic streaming to this computer)
pub const LISTEN: &str = "voice:listen";
/// the audio's rate: 16 kHz mono, s16le
pub const RATE: u32 = 16_000;

/// The voice's rate: 24 kHz mono, s16le.
pub const SPOKEN_RATE: u32 = 24_000;

/// What the ear of a call says.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// the user's voice starts, stops
    Voice(bool),
    /// all the words of what they're saying so far
    Words(String),
    /// how sure the judge is that their turn is over, 0..1 (what [`VoiceService::judge`] asked)
    Judged(f32),
    /// it stopped hearing for good, and why
    Gone(String),
}

/// `voice.service@1` (ADR-0242): this computer's ear and voice, for a plugin that holds a conversation (wisp.call).
pub trait VoiceService: Send + Sync + 'static {
    /// Everything a call needs, installed and running; its progress (0..1) to `progress`. At once when it's all there.
    fn prepare(&self, progress: mpsc::Sender<f64>) -> BoxFuture<'static, Result<()>>;
    /// A call starts listening. It goes on over many turns, muted or not, until [`Self::close`].
    fn open(&self, id: String) -> BoxFuture<'static, Result<mpsc::Receiver<Heard>>>;
    /// The microphone's sound ([`RATE`]); false when that call isn't open.
    fn audio(&self, id: &str, pcm: &[u8]) -> bool;
    /// Is their turn over? The words so far, then [`Heard::Judged`].
    fn judge(&self, id: &str);
    /// It was: the next words are a new turn's.
    fn next(&self, id: &str);
    fn close(&self, id: &str);
    /// Says one sentence in `voice` (its id; '' the usual one): its sound in pieces as it's made ([`SPOKEN_RATE`]). Dropping the receiver stops it.
    fn speak(&self, text: String, voice: &str) -> mpsc::Receiver<Vec<u8>>;
    /// The whole of one sentence in `voice`, with no call on: to hear a voice before it's picked. Unlike [`Self::speak`] no
    /// other voice stands in for one that can't be had.
    fn sample(&self, text: String, voice: &str) -> BoxFuture<'static, Result<Vec<u8>>>;
}

/// The contract id `voice.service`, major 1.
#[derive(Debug)]
pub struct VoiceServiceV1;
impl Service for VoiceServiceV1 {
    const ID: &'static str = "voice.service";
    const MAJOR: u32 = 1;
    type Api = dyn VoiceService;
}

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
    /// the service in the cloud that hears the user, when that's what they picked (ADR-0296)
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<Cloud>,
}

/// A service that hears the user with their own key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "voice/")]
pub struct Cloud {
    pub name: String,
    /// the name its key is kept under (`secrets.set`)
    pub secret: String,
    /// there is a key
    pub key: bool,
    /// why this computer heard the user instead, the last time
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<String>,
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
