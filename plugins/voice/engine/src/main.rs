//! wisp-voice: the voice plugin's speech engine (ADR-0220), one process the plugin starts and talks to over stdio.
//!
//! `wisp-voice serve <models>`: loads Moonshine (speech → punctuated text) and Silero VAD (where speech stops), says
//! `{"ready":…}`, then reads sessions from stdin:
//!
//! ```text
//! S <id>\n                       a session starts
//! A <id> <bytes>\n<PCM16LE>      its audio: 16 kHz mono, signed 16-bit little endian
//! E <id>\n                       the user stopped: the last words, then `final`
//! X <id>\n                       dropped: nothing more is said about it
//! ```
//!
//! and answers one JSON object a line: `{"id","partial"}` (all the words so far, while the user speaks) and
//! `{"id","final","ms"}` (`ms`: stop → final words). Live words: each pause the VAD finds closes a segment, decoded once
//! and kept; the open segment is decoded again whenever 150 ms of new audio came in, so the words grow as you speak
//! and a long dictation never costs more than its last sentence.
//!
//! `wisp-voice fetch <models>`: downloads the models (checked by sha256), one `{"progress":0..1}` line at a time.

use sherpa_onnx::{
    OfflineModelConfig, OfflineMoonshineModelConfig, OfflineRecognizer, OfflineRecognizerConfig, SileroVadModelConfig, VadModelConfig,
    VoiceActivityDetector,
};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

const RATE: i32 = 16_000;
/// new audio between two decodes of the open segment (the words' refresh; a decode takes ~75 ms on 4 cores, and a
/// slow one only makes the next refresh later: audio waiting is decoded in one go)
const REFRESH_SAMPLES: usize = 1_600;
const MOONSHINE: &str = "sherpa-onnx-moonshine-base-en-quantized-2026-02-27";
const RELEASE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models";
/// what `fetch` downloads: file, sha256, size (for the progress), unpacked (a .tar.bz2) or kept as is
const FILES: [(&str, &str, u64, bool); 2] = [
    ("silero_vad.onnx", "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6", 643_854, false),
    (
        "sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2",
        "43232c1d13013d37317163baec3135bd771a186a4356f28c889bab453bb0e891",
        111_266_225,
        true,
    ),
];

fn say(v: &serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let models = PathBuf::from(args.get(2).cloned().unwrap_or_default());
    let res = match args.get(1).map(String::as_str) {
        Some("serve") => serve(&models),
        Some("fetch") => fetch(&models),
        Some("ready") => {
            say(&serde_json::json!({ "ready": ready(&models) }));
            Ok(())
        }
        _ => Err("usage: wisp-voice serve|fetch|ready <models dir>".to_owned()),
    };
    if let Err(e) = res {
        say(&serde_json::json!({ "error": e }));
        std::process::exit(1);
    }
}

/// Whether the models are all there (the download finished: each lands under its final name only once checked).
fn ready(models: &Path) -> bool {
    models.join("silero_vad.onnx").is_file() && models.join(MOONSHINE).join("encoder_model.ort").is_file()
}

fn threads() -> i32 {
    // the performance cores, at most 4: more threads only wait on each other for a model this size (bench: 4 → 105 ms
    // stop → words; 8 → 217 ms)
    let n = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    i32::try_from(n.div_ceil(2).clamp(1, 4)).unwrap_or(2)
}

fn recognizer(models: &Path) -> Result<OfflineRecognizer, String> {
    let d = models.join(MOONSHINE);
    let p = |f: &str| Some(d.join(f).to_string_lossy().into_owned());
    let model_config = OfflineModelConfig {
        moonshine: OfflineMoonshineModelConfig {
            encoder: p("encoder_model.ort"),
            merged_decoder: p("decoder_model_merged.ort"),
            ..Default::default()
        },
        tokens: p("tokens.txt"),
        num_threads: threads(),
        ..Default::default()
    };
    let c = OfflineRecognizerConfig { model_config, ..Default::default() };
    OfflineRecognizer::create(&c).ok_or_else(|| "the speech model didn't load".to_owned())
}

fn vad(models: &Path) -> Result<VoiceActivityDetector, String> {
    let c = VadModelConfig {
        silero_vad: SileroVadModelConfig {
            model: Some(models.join("silero_vad.onnx").to_string_lossy().into_owned()),
            threshold: 0.5,
            // a pause this long closes a segment: short enough that the open one stays small (cheap to decode again),
            // long enough that a breath mid-sentence doesn't split it
            min_silence_duration: 0.45,
            min_speech_duration: 0.1,
            window_size: 512,
            // a segment never grows past this: the decode of the open one stays bounded
            max_speech_duration: 15.0,
        },
        sample_rate: RATE,
        num_threads: 1,
        ..Default::default()
    };
    VoiceActivityDetector::create(&c, 60.0).ok_or_else(|| "the voice detector didn't load".to_owned())
}

fn decode(r: &OfflineRecognizer, samples: &[f32]) -> String {
    if samples.len() < 1_600 {
        return String::new();
    }
    let s = r.create_stream();
    s.accept_waveform(RATE, samples);
    r.decode(&s);
    s.get_result().map(|x| x.text.trim().to_owned()).unwrap_or_default()
}

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_owned(),
        (_, true) => a.to_owned(),
        _ => format!("{a} {b}"),
    }
}

/// One dictation: the words of its closed segments, and the audio since the last one closed.
struct Session {
    vad: VoiceActivityDetector,
    kept: String,
    /// audio since the last closed segment's end, and where it starts (in samples since the session began)
    open: Vec<f32>,
    open_at: i64,
    /// samples fed so far, and at the last decode of the open segment
    fed: i64,
    decoded_at: i64,
    said: String,
    /// speech was in the open segment at the last look: its first words are decoded the moment it starts
    speaking: bool,
    /// the end of the last 20 ms frame loud enough to be a voice (in samples since the session began)
    loud_until: i64,
}

impl Session {
    fn new(models: &Path) -> Result<Self, String> {
        Ok(Self {
            vad: vad(models)?,
            kept: String::new(),
            open: Vec::new(),
            open_at: 0,
            fed: 0,
            decoded_at: 0,
            said: String::new(),
            speaking: false,
            loud_until: 0,
        })
    }

    fn feed(&mut self, samples: &[f32]) {
        self.vad.accept_waveform(samples);
        self.open.extend_from_slice(samples);
        for (i, frame) in samples.chunks(320).enumerate() {
            let energy = frame.iter().map(|x| x * x).sum::<f32>() / frame.len().max(1) as f32;
            // -45 dBFS: a voice; room noise stays under it
            if energy > 3.2e-5 {
                self.loud_until = self.fed + ((i + 1) * 320) as i64;
            }
        }
        self.fed += samples.len() as i64;
    }

    /// The words, the moment the user stops: the last refresh's when it was decoded at least 100 ms after the voice
    /// went quiet (it already holds every word: nothing to wait for), else a decode of what is left.
    fn finish(&mut self, r: &OfflineRecognizer) -> String {
        if self.decoded_at >= self.loud_until + 1_600 && !self.said.is_empty() {
            return self.said.clone();
        }
        self.vad.flush();
        self.close(r);
        // what the VAD still holds as speech (a flush closes it; this is the rest, if any)
        let rest = if self.vad.detected() { decode(r, &self.open) } else { String::new() };
        join(&self.kept, &rest)
    }

    /// Decodes each segment the VAD closed, keeps its words and drops its audio. True when some closed.
    fn close(&mut self, r: &OfflineRecognizer) -> bool {
        let mut any = false;
        while let Some(seg) = self.vad.front() {
            let end = seg.start() + i64::from(seg.n());
            let drop = usize::try_from((end - self.open_at).max(0)).unwrap_or(0).min(self.open.len());
            // the open audio up to the segment's end, not the VAD's own samples: Silero starts a segment a little
            // after the speech does, and its first word went missing (bench: "Fix the login…" → "The login…")
            let words = decode(r, &self.open[..drop]);
            self.kept = join(&self.kept, &words);
            self.open.drain(..drop);
            self.open_at += drop as i64;
            self.vad.pop();
            any = true;
        }
        any
    }

    /// All the words so far: the kept ones, then the open segment's (decoded again only while speech is in it).
    fn words(&mut self, r: &OfflineRecognizer) -> String {
        if self.vad.detected() {
            self.said = join(&self.kept, &decode(r, &self.open));
        } else {
            self.said.clone_from(&self.kept);
        }
        self.decoded_at = self.fed;
        self.said.clone()
    }
}

enum In {
    Start(String),
    Audio(String, Vec<f32>),
    End(String),
    Drop(String),
    Gone,
}

fn read_input(tx: &mpsc::Sender<In>) {
    let stdin = std::io::stdin();
    let mut r = stdin.lock();
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line).unwrap_or(0) == 0 {
            let _ = tx.send(In::Gone);
            return;
        }
        let mut it = line.split_whitespace();
        let (kind, id) = (it.next().unwrap_or(""), it.next().unwrap_or("").to_owned());
        let msg = match kind {
            "S" => In::Start(id),
            "E" => In::End(id),
            "X" => In::Drop(id),
            "A" => {
                let n: usize = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let mut buf = vec![0u8; n];
                if r.read_exact(&mut buf).is_err() {
                    let _ = tx.send(In::Gone);
                    return;
                }
                let pcm = buf.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0).collect();
                In::Audio(id, pcm)
            }
            _ => continue,
        };
        if tx.send(msg).is_err() {
            return;
        }
    }
}

fn serve(models: &Path) -> Result<(), String> {
    let t = Instant::now();
    let r = recognizer(models)?;
    // the first decode allocates: do it now, not on the user's first words
    let _ = decode(&r, &vec![0.0; 16_000]);
    say(&serde_json::json!({ "ready": true, "loadMs": t.elapsed().as_millis() as u64, "threads": threads() }));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || read_input(&tx));
    let mut sessions: HashMap<String, Session> = HashMap::new();
    loop {
        // everything waiting now, so a slow decode never queues stale partials: audio piles up, then one decode
        let Ok(first) = rx.recv() else { return Ok(()) };
        let mut batch = vec![first];
        batch.extend(rx.try_iter());
        let mut touched: Vec<String> = Vec::new();
        for m in batch {
            match m {
                In::Gone => return Ok(()),
                In::Start(id) => {
                    sessions.insert(id, Session::new(models)?);
                }
                In::Drop(id) => {
                    sessions.remove(&id);
                }
                In::Audio(id, pcm) => {
                    if let Some(s) = sessions.get_mut(&id) {
                        s.feed(&pcm);
                        if !touched.contains(&id) {
                            touched.push(id);
                        }
                    }
                }
                In::End(id) => {
                    let Some(mut s) = sessions.remove(&id) else { continue };
                    let t = Instant::now();
                    let words = s.finish(&r);
                    say(&serde_json::json!({ "id": id, "final": words, "ms": t.elapsed().as_millis() as u64 }));
                    touched.retain(|x| x != &id);
                }
            }
        }
        for id in touched {
            let Some(s) = sessions.get_mut(&id) else { continue };
            let closed = s.close(&r);
            let started = s.vad.detected() && !s.speaking;
            s.speaking = s.vad.detected();
            if closed || started || s.fed - s.decoded_at >= REFRESH_SAMPLES as i64 {
                let before = s.said.clone();
                let words = s.words(&r);
                if words != before {
                    say(&serde_json::json!({ "id": id, "partial": words }));
                }
            }
        }
    }
}

/// Bytes read, said as progress: `from` + `span` × done/total, one line per percent. The download is the first half,
/// the unpacking the second (bzip2 takes as long as the download on a fast line: the bar never sits at 100%).
struct Progress<R> {
    inner: R,
    done: u64,
    total: u64,
    from: f64,
    span: f64,
    shown: i64,
}

impl<R> Progress<R> {
    fn new(inner: R, done: u64, total: u64, from: f64, span: f64) -> Self {
        Self { inner, done, total, from, span, shown: -1 }
    }
}

impl<R: Read> Read for Progress<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.done += n as u64;
        let p = (self.from + self.span * (self.done as f64 / self.total.max(1) as f64)).min(1.0);
        let pct = (p * 100.0) as i64;
        if pct > self.shown {
            self.shown = pct;
            say(&serde_json::json!({ "progress": p }));
        }
        Ok(n)
    }
}

fn fetch(models: &Path) -> Result<(), String> {
    use sha2::Digest;
    if ready(models) {
        say(&serde_json::json!({ "progress": 1.0 }));
        return Ok(());
    }
    std::fs::create_dir_all(models).map_err(|e| format!("{}: {e}", models.display()))?;
    let total: u64 = FILES.iter().map(|f| f.2).sum();
    let mut done = 0;
    for (name, sha, size, unpack) in FILES {
        let part = models.join(format!("{name}.part"));
        let resp = ureq::get(&format!("{RELEASE}/{name}")).call().map_err(|e| format!("{name}: {e}"))?;
        let mut body = Progress::new(resp.into_body().into_reader(), done, total, 0.0, 0.5);
        let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut hash = sha2::Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = body.read(&mut buf).map_err(|e| format!("{name}: {e}"))?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
        drop(file);
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != sha {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{name}: checksum mismatch"));
        }
        done += size;
        if unpack {
            let f = Progress::new(std::fs::File::open(&part).map_err(|e| e.to_string())?, 0, size, 0.5, 0.5);
            let tmp = models.join(".unpack");
            let _ = std::fs::remove_dir_all(&tmp);
            tar::Archive::new(bzip2::read::BzDecoder::new(f)).unpack(&tmp).map_err(|e| format!("{name}: {e}"))?;
            let dir = name.trim_end_matches(".tar.bz2");
            let _ = std::fs::remove_dir_all(models.join(dir));
            std::fs::rename(tmp.join(dir), models.join(dir)).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir_all(models.join(dir).join("test_wavs"));
            let _ = std::fs::remove_dir_all(&tmp);
            let _ = std::fs::remove_file(&part);
        } else {
            std::fs::rename(&part, models.join(name)).map_err(|e| e.to_string())?;
        }
    }
    say(&serde_json::json!({ "progress": 1.0 }));
    Ok(())
}
