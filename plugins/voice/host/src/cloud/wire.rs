//! What each service speaks over its WebSocket (pure): its address, its messages out, and what it answers.

use serde_json::{Value, json};
use wisp_kernel::services::SocketMsg;

use super::mix::Said;

/// 100 ms of sound, what both services like best in one message.
pub const CHUNK: usize = 3200;
/// The least sound `AssemblyAI` takes in one message (20 ms).
const LEAST: usize = 640;

/// A service that turns speech into text, with the person's own key.
#[derive(Debug, PartialEq, Eq)]
pub struct Service {
    /// its value in `voice.cloud`
    pub id: &'static str,
    pub name: &'static str,
    /// the secret its key is kept as (Settings → Secrets)
    pub secret: &'static str,
    base: &'static str,
}

/// The first is the usual one.
pub const SERVICES: [Service; 2] = [
    Service { id: "assemblyai", name: "AssemblyAI", secret: "ASSEMBLYAI_API_KEY", base: "wss://streaming.assemblyai.com" },
    Service { id: "elevenlabs", name: "ElevenLabs", secret: "ELEVENLABS_API_KEY", base: "wss://api.elevenlabs.io" },
];

/// Why a service stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// the key: it's wrong, or it's switched off
    Key,
    /// the account can't pay for more
    Money,
    /// more connections in a minute than the account may open
    Often,
    /// no answer, or it went away
    Lost,
}

/// One answer of a service.
#[derive(Debug, PartialEq)]
pub enum Got {
    Said(Said),
    Stopped(Why),
}

/// What one connection has said so far: a service that doesn't number its segments has them numbered here.
#[derive(Default)]
pub struct Reader {
    at: u64,
}

impl Service {
    pub fn pick(set: Option<&Value>) -> &'static Self {
        SERVICES.iter().find(|x| set.and_then(Value::as_str) == Some(x.id)).unwrap_or(&SERVICES[0])
    }

    /// Where it listens. On a call wisp says when a turn is over; a dictation is cut where the user pauses. `at`: another
    /// server that speaks the same (a test's).
    pub fn url(&self, call: bool, at: Option<&str>) -> String {
        let base = at.unwrap_or(self.base);
        match self.id {
            "elevenlabs" => format!(
                "{base}/v1/speech-to-text/realtime?model_id=scribe_v3_live&audio_format=pcm_16000&commit_strategy={}",
                if call { "manual" } else { "vad" }
            ),
            _ => format!(
                "{base}/v3/ws?sample_rate=16000&encoding=pcm_s16le&speech_model=assemblyai-stt-3-7-realtime-agent&mode={}",
                if call { "manual" } else { "max_accuracy" }
            ),
        }
    }

    pub fn header(&self, key: &str) -> (String, String) {
        let name = if self.id == "elevenlabs" { "xi-api-key" } else { "authorization" };
        (name.to_owned(), key.to_owned())
    }

    pub fn audio(&self, pcm: &[u8]) -> SocketMsg {
        if self.id == "elevenlabs" { chunk(pcm, false) } else { SocketMsg::Binary(padded(pcm)) }
    }

    /// Asks for the words of all the sound so far, with what's left of it; at the `end` of a dictation nothing follows.
    pub fn finish(&self, rest: &[u8], end: bool) -> Vec<SocketMsg> {
        if self.id == "elevenlabs" {
            return vec![chunk(&padded(rest), true)];
        }
        let ask = if end { "Terminate" } else { "ForceEndpoint" };
        let ask = SocketMsg::Text(json!({ "type": ask }).to_string());
        if rest.is_empty() { vec![ask] } else { vec![self.audio(rest), ask] }
    }

    /// At the end of a dictation it says when all is said, not only the last words.
    pub fn says_done(&self) -> bool {
        self.id == "assemblyai"
    }

    /// Reads one of its messages.
    pub fn read(&self, r: &mut Reader, text: &str) -> Option<Got> {
        let v: Value = serde_json::from_str(text).ok()?;
        if self.id == "elevenlabs" { eleven(r, &v) } else { assembly(&v) }
    }

    /// Why it closed the connection.
    pub fn closed(code: u16, why: &str) -> Why {
        if code == 1008 { refused(why) } else { Why::Lost }
    }
}

fn refused(why: &str) -> Why {
    let w = why.to_lowercase();
    if w.contains("concurrent") {
        Why::Often
    } else if ["funds", "billing", "metronome", "quota"].iter().any(|x| w.contains(x)) {
        Why::Money
    } else {
        Why::Key
    }
}

fn padded(pcm: &[u8]) -> Vec<u8> {
    let mut p = pcm.to_vec();
    p.resize(p.len().max(LEAST), 0);
    p
}

fn chunk(pcm: &[u8], commit: bool) -> SocketMsg {
    use base64::Engine as _;
    let audio = base64::engine::general_purpose::STANDARD.encode(pcm);
    SocketMsg::Text(
        json!({ "message_type": "input_audio_chunk", "audio_base_64": audio, "commit": commit, "sample_rate": 16_000 }).to_string(),
    )
}

fn assembly(v: &Value) -> Option<Got> {
    if let Some(e) = v["error"].as_str() {
        let key = e.starts_with("Unauthorized");
        return Some(Got::Stopped(if key { refused(e) } else { Why::Lost }));
    }
    Some(Got::Said(match v["type"].as_str()? {
        "Begin" => Said::Up,
        "Termination" => Said::Done,
        "Turn" => {
            let done = v["end_of_turn"].as_bool() == Some(true);
            // `transcript` holds only the words that won't change; the ones it's still unsure of are in `words`
            let words: Vec<&str> = v["words"].as_array().into_iter().flatten().filter_map(|w| w["text"].as_str()).collect();
            let sure = v["transcript"].as_str().unwrap_or_default();
            let text = if done && !sure.is_empty() || words.is_empty() { sure.to_owned() } else { words.join(" ") };
            Said::Words { at: v["turn_order"].as_u64().unwrap_or(0), text, done }
        }
        _ => return None,
    }))
}

fn eleven(r: &mut Reader, v: &Value) -> Option<Got> {
    let text = || v["text"].as_str().unwrap_or_default().trim().to_owned();
    Some(match v["message_type"].as_str()? {
        "session_started" => Got::Said(Said::Up),
        "partial_transcript" => Got::Said(Said::Words { at: r.at, text: text(), done: false }),
        "committed_transcript" => {
            r.at += 1;
            Got::Said(Said::Words { at: r.at - 1, text: text(), done: true })
        }
        // there was too little sound to turn into words
        "commit_throttled" | "insufficient_audio_activity" => Got::Said(Said::Done),
        "auth_error" | "unaccepted_terms" => Got::Stopped(Why::Key),
        "quota_exceeded" => Got::Stopped(Why::Money),
        "rate_limited" => Got::Stopped(Why::Often),
        "error"
        | "queue_overflow"
        | "resource_exhausted"
        | "session_time_limit_exceeded"
        | "input_error"
        | "invalid_request"
        | "chunk_size_exceeded"
        | "transcriber_error" => Got::Stopped(Why::Lost),
        _ => return None,
    })
}
