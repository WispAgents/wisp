//! wisp-voice: the voice plugin's speech engine (ADR-0220), one process the plugin starts and talks to over stdio.
//!
//! `wisp-voice serve <models> [model]`: loads the speech model (speech → punctuated text; Moonshine unless another is
//! named) and Silero VAD (where speech stops), says
//! `{"ready":…}`, then reads sessions from stdin:
//!
//! ```text
//! S <id>\n                       a session starts
//! A <id> <bytes>\n<PCM16LE>      its audio: 16 kHz mono, signed 16-bit little endian
//! E <id>\n                       the user stopped: the last words, then `final`
//! X <id>\n                       dropped: nothing more is said about it
//! C <id>\n                       a call starts (ADR-0242): it goes on over many turns, until X
//! J <id>\n                       is their turn over? the words so far, then `judged`
//! N <id>\n                       it was: the next words are a new turn's
//! ```
//!
//! and answers one JSON object a line: `{"id","partial","settled"}` (all the words so far, while the user speaks, and how
//! many of them, from the first, aren't expected to change: [`settled`], ADR-0282) and `{"id","final","ms"}` (`ms`: stop → final words); a call also says `{"id","voice":bool}` as the user's voice comes and
//! goes, `{"id","judged":0..1}`, and `{"id","next":true}` once a new turn began. Live words: a phrase goes on over its
//! short pauses (ADR-0279) and is decoded again as often as this machine can (1.2× the last decode, 80–200 ms of new
//! audio) while a voice is in it, never over silence, so the words grow as you speak. What is over is decoded once and
//! kept, so a long dictation never costs more than its last seconds. A swing between two readings of the last words is
//! held for a refresh ([`steady`]).
//!
//! `wisp-voice fetch <models>`: downloads the models (checked by sha256), one `{"progress":0..1}` line at a time.

mod turn;

use sherpa_onnx::{
    OfflineModelConfig, OfflineMoonshineModelConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
    SileroVadModelConfig, VadModelConfig, VoiceActivityDetector,
};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

const RATE: i32 = 16_000;
/// new audio between two decodes of the open segment: 1.2× the last decode's time, within these bounds (a decode takes
/// 30–150 ms on 4 cores as the segment grows; a slow machine refreshes less often instead of falling behind, and audio
/// waiting is decoded in one go)
const REFRESH_MIN: i64 = 1_280;
const REFRESH_MAX: i64 = 3_200;
/// a decode this long after the voice went quiet holds every word: decoding the silence after it again is wasted work
/// (and a Stop would wait behind it)
const TAIL: i64 = 1_600;
/// silence after each decode's audio (300 ms)
const PAD: usize = 4_800;
/// a phrase goes on over its pauses until it's this long (6 s): words after a pause are heard with those before it, and
/// change them ("send it to Alice… sorry, to Bob"). Then all but what follows its widest pause is kept as heard.
const PHRASE: i64 = 96_000;
/// this much quiet (1.5 s) ends a phrase however short
const OVER: i64 = 24_000;
/// the model that judges the end of a turn
const TURN: &str = "smart-turn-v3.2-cpu.onnx";
const RELEASE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models";
/// what `fetch` downloads: file, sha256, size (for the progress), unpacked (a .tar.bz2) or kept as is
type File = (&'static str, &'static str, u64, bool);
const VAD: File = ("silero_vad.onnx", "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6", 643_854, false);

/// A speech model to pick (`voice.model`, ADR-0292). The first is the usual one.
struct Model {
    id: &'static str,
    file: File,
    /// there once it's unpacked
    encoder: &'static str,
}
const MODELS: [Model; 2] = [
    Model {
        id: "moonshine-base",
        file: (
            "sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2",
            "43232c1d13013d37317163baec3135bd771a186a4356f28c889bab453bb0e891",
            111_266_225,
            true,
        ),
        encoder: "encoder_model.ort",
    },
    Model {
        id: PARAKEET,
        file: (
            "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
            "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
            488_140_948,
            true,
        ),
        encoder: "encoder.int8.onnx",
    },
];
const PARAKEET: &str = "parakeet-v3";

impl Model {
    fn named(id: Option<&String>) -> Result<&'static Self, String> {
        let Some(id) = id else { return Ok(&MODELS[0]) };
        MODELS.iter().find(|m| m.id == id).ok_or_else(|| format!("no speech model is named {id}"))
    }

    fn dir(&self, models: &Path) -> PathBuf {
        models.join(self.file.0.trim_end_matches(".tar.bz2"))
    }

    fn ready(&self, models: &Path) -> bool {
        self.dir(models).join(self.encoder).is_file()
    }
}

const CALL_FILE: File = (TURN, "2bb026316b14a660486a75b1733cd3fbab8c2fd0314dc9af7be49f8cca967e4f", 8_679_182, false);
const TURN_RELEASE: &str = "https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93";

fn say(v: &serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let models = PathBuf::from(args.get(2).cloned().unwrap_or_default());
    let res = match args.get(1).map(String::as_str) {
        Some("serve") => Model::named(args.get(3)).and_then(|m| serve(&models, m)),
        Some("fetch") => Model::named(args.get(3)).and_then(|m| fetch(&models, &[VAD, m.file])),
        // a call's own (ADR-0242): dictating never waits on it
        Some("fetch-call") => Model::named(args.get(3)).and_then(|m| fetch(&models, &[VAD, m.file, CALL_FILE])),
        // `wisp-voice judge <models> <s16le files>`: how sure the judge is of each (the bench, ADR-0242)
        Some("judge") => judge(&models, args.get(3..).unwrap_or_default()),
        Some("ready") => Model::named(args.get(3)).map(|m| {
            say(&serde_json::json!({ "ready": models.join(VAD.0).is_file() && m.ready(&models) }));
        }),
        _ => Err("usage: wisp-voice serve|fetch|ready <models dir> [model]".to_owned()),
    };
    if let Err(e) = res {
        say(&serde_json::json!({ "error": e }));
        std::process::exit(1);
    }
}

fn judge(models: &Path, files: &[String]) -> Result<(), String> {
    let mut j = turn::Judge::new(&models.join(TURN))?;
    for f in files {
        let raw = std::fs::read(f).map_err(|e| format!("{f}: {e}"))?;
        let pcm: Vec<f32> = raw.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0).collect();
        let t = Instant::now();
        let p = j.done(&pcm)?;
        say(&serde_json::json!({ "file": f, "judged": p, "ms": t.elapsed().as_millis() as u64 }));
    }
    Ok(())
}

fn threads() -> i32 {
    // the performance cores, at most 4: more threads only wait on each other for a model this size (bench: 4 → 105 ms
    // stop → words; 8 → 217 ms)
    let n = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    i32::try_from(n.div_ceil(2).clamp(1, 4)).unwrap_or(2)
}

/// The loaded speech model.
struct Speech {
    r: OfflineRecognizer,
    /// it can loop on audio cut mid-word, as Moonshine does ([`unloop`]); a transducer writes no more than it hears
    loops: bool,
}

fn recognizer(models: &Path, model: &Model) -> Result<Speech, String> {
    let d = model.dir(models);
    let p = |f: &str| Some(d.join(f).to_string_lossy().into_owned());
    let base = OfflineModelConfig { tokens: p("tokens.txt"), num_threads: threads(), ..Default::default() };
    let loops = model.id != PARAKEET;
    let model_config = if loops {
        OfflineModelConfig {
            moonshine: OfflineMoonshineModelConfig {
                encoder: p(model.encoder),
                merged_decoder: p("decoder_model_merged.ort"),
                ..Default::default()
            },
            ..base
        }
    } else {
        OfflineModelConfig {
            transducer: OfflineTransducerModelConfig {
                encoder: p(model.encoder),
                decoder: p("decoder.int8.onnx"),
                joiner: p("joiner.int8.onnx"),
            },
            model_type: Some("nemo_transducer".to_owned()),
            ..base
        }
    };
    let c = OfflineRecognizerConfig { model_config, ..Default::default() };
    let r = OfflineRecognizer::create(&c).ok_or_else(|| "the speech model didn't load".to_owned())?;
    Ok(Speech { r, loops })
}

fn vad(models: &Path, silence: f32) -> Result<VoiceActivityDetector, String> {
    let c = VadModelConfig {
        silero_vad: SileroVadModelConfig {
            model: Some(models.join("silero_vad.onnx").to_string_lossy().into_owned()),
            threshold: 0.5,
            // a pause this long closes a segment: where a long phrase may be parted
            min_silence_duration: silence,
            min_speech_duration: 0.1,
            window_size: 512,
            // a segment never grows past this: the decode of the open phrase stays bounded
            max_speech_duration: 15.0,
        },
        sample_rate: RATE,
        num_threads: 1,
        ..Default::default()
    };
    VoiceActivityDetector::create(&c, 60.0).ok_or_else(|| "the voice detector didn't load".to_owned())
}

fn decode(speech: &Speech, samples: &[f32]) -> String {
    if samples.len() < 1_600 {
        return String::new();
    }
    let s = speech.r.create_stream();
    // silence after it: audio cut mid-word is where Moonshine loops and invents ("5. Fix the…"); heard ending, it
    // stops (bench, 3 runs × 5 clips: settled words 3.5 → 3.0 s, rewritten words 202 → 36). In one piece: Parakeet's
    // stream takes no more sound after the first, and ends the program
    s.accept_waveform(RATE, &[samples, &[0.0; PAD]].concat());
    speech.r.decode(&s);
    let text = s.get_result().map(|x| x.text.trim().to_owned()).unwrap_or_default();
    if !speech.loops {
        return text;
    }
    #[allow(clippy::cast_precision_loss)] // a segment is at most 15 s
    unloop(&text, samples.len() as f32 / RATE as f32)
}

/// Cuts what Moonshine invents when the audio ends mid-word: it loops ("Fix the login page so the login page so the
/// login page so…", "4-4-4-4-…") until its token cap, and those tails flashed in the box between two refreshes. An
/// invented loop runs to the end of the words, and faster than anyone talks or four times over: it ends at its first
/// time. People repeat themselves too ("I am, I am sure", "no, no, no"): said at their pace, or with words after it, a
/// repeat stays. No one says more than 5 words a second, so nothing past that is kept.
fn unloop(text: &str, secs: f32) -> String {
    fn key(w: &str) -> String {
        w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
    }
    let mut w: Vec<&str> = text.split_whitespace().collect();
    if w.last().is_some_and(|x| looped(x)) {
        w.pop();
    }
    let k: Vec<String> = w.iter().map(|x| key(x)).collect();
    #[allow(clippy::cast_precision_loss)] // a segment's words are few
    let fast = w.len() as f32 > secs * 5.0;
    'scan: for i in 0..w.len() {
        for len in 1..=(w.len() - i) / 2 {
            let times = (w.len() - i) / len;
            let enough = match (fast, len) {
                (false, _) => 4,
                (true, 1) => 3,
                (true, _) => 2,
            };
            if times >= enough && (i + len..w.len()).all(|j| k[j] == k[j - len]) {
                w.truncate(i + len);
                break 'scan;
            }
        }
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // small and positive
    let most = 2 + (secs * 5.0) as usize;
    w.truncate(most);
    w.join(" ")
}

/// A word that is one short piece over and over ("4-4-4-4", "lalalalala").
fn looped(w: &str) -> bool {
    let b = w.as_bytes();
    b.len() >= 8 && (1..=3).any(|n| b.len() >= n * 4 && b.chunks(n).all(|c| c == &b[..c.len()]))
}

/// What to show next, so the words don't flicker. The model often swings between two readings of the last words
/// ("when CI passes" / "Wednesday eye passes"): when `cur` only swaps the last few shown words for others (no new
/// words) and the decode before it read them differently too, the shown words stay for this one refresh. Held twice
/// in a row (`held`), or when `cur` adds words, repeats `prev` or just extends what's shown, `cur` shows as it is: a
/// hold never drifts from what the model says, and new words never wait. Words compare without case and punctuation.
/// Returns the words to show and whether they're held.
fn steady(shown: &str, prev: &str, cur: &str, held: bool) -> (String, bool) {
    fn key(w: &str) -> String {
        w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
    }
    let same = |x: &[&str], y: &[&str]| x.iter().zip(y).take_while(|(a, b)| key(a) == key(b)).count();
    let (s, p, c): (Vec<&str>, Vec<&str>, Vec<&str>) =
        (shown.split_whitespace().collect(), prev.split_whitespace().collect(), cur.split_whitespace().collect());
    let kept = same(&s, &c);
    let repeated = !p.is_empty() && same(&p, &c) == p.len().max(c.len());
    let swap = kept < s.len() && c.len() <= s.len() && s.len() - kept <= 3;
    if swap && !held && !repeated {
        return (shown.to_owned(), true);
    }
    (cur.to_owned(), false)
}

/// How many words at the end of a reading are still open, however often they were heard: the sound after them is what
/// changes them.
const OPEN: usize = 2;

/// How many of the shown words, from the first, are settled: those of phrases that are over (`kept`), and of the open one
/// what two readings in a row agree on, but for the last [`OPEN`]. All of them once the voice is quiet. A settled word
/// (`was` of them in `before`) stays settled until it's another word.
fn settled(before: &str, was: usize, shown: &str, agreed: usize, kept: usize, quiet: bool) -> usize {
    let n = shown.split_whitespace().count();
    if quiet {
        return n;
    }
    agreed.saturating_sub(OPEN).max(kept).max(was.min(alike(before, shown))).min(n)
}

/// How many words two texts begin with alike, whatever their case and marks.
fn alike(a: &str, b: &str) -> usize {
    let key = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    a.split_whitespace().zip(b.split_whitespace()).take_while(|(x, y)| key(x) == key(y)).count()
}

/// How many of a phrase's segments come before its widest pause. `next`: where the voice that goes on after them began.
fn widest(segs: &[(i64, i64)], next: Option<i64>) -> usize {
    let gap = |i: usize| segs.get(i).map(|x| x.0).or(next).map_or(0, |at| at - segs[i - 1].1);
    (1..=segs.len()).max_by_key(|i| gap(*i)).unwrap_or(1)
}

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_owned(),
        (_, true) => a.to_owned(),
        _ => format!("{a} {b}"),
    }
}

/// a pause this long closes a segment
const PAUSE: f32 = 0.45;
/// the quiet kept ahead of a voice: 0.5 s
const BEFORE_VOICE: usize = 8_000;
/// on a call, the voice is taken to have stopped after this much quiet: whether the turn is over is judged then
const CALL_PAUSE: f32 = 0.2;

/// What a call hears beside the words: whether there's a voice, and how the turn sounds.
struct Ear {
    vad: VoiceActivityDetector,
    voice: bool,
    /// the turn's sound, its last 8 s
    turn: Vec<f32>,
}

impl Ear {
    fn new(models: &Path) -> Result<Self, String> {
        Ok(Self { vad: vad(models, CALL_PAUSE)?, voice: false, turn: Vec::new() })
    }

    /// Whether the voice came or went.
    fn hear(&mut self, pcm: &[f32]) -> Option<bool> {
        self.vad.accept_waveform(pcm);
        while !self.vad.is_empty() {
            self.vad.pop();
        }
        self.turn.extend_from_slice(pcm);
        let old = self.turn.len().saturating_sub(turn::SAMPLES);
        self.turn.drain(..old);
        let now = self.vad.detected();
        (std::mem::replace(&mut self.voice, now) != now).then_some(now)
    }
}

/// One dictation: the words of its phrases that are over, and the audio of the one that isn't.
struct Session {
    vad: VoiceActivityDetector,
    kept: String,
    /// the audio of the phrase being said, and where it starts (in samples since the session began)
    open: Vec<f32>,
    open_at: i64,
    /// where each segment the VAD closed in it starts and ends
    segs: Vec<(i64, i64)>,
    /// where the voice that's on now began, about
    voice_at: i64,
    /// samples fed so far, and at the last decode of the open phrase
    fed: i64,
    decoded_at: i64,
    said: String,
    /// speech was in the open segment at the last look: its first words are decoded the moment it starts
    speaking: bool,
    /// new samples before the next refresh (from the last decode's time)
    refresh: i64,
    /// the words on screen, the decode before the last, and whether the shown words are held (what [`steady`] needs)
    shown: String,
    prev: String,
    held: bool,
    /// how many of the shown words are ([`settled`])
    settled: usize,
    /// the end of the last 20 ms frame loud enough to be a voice (in samples since the session began)
    loud_until: i64,
}

impl Session {
    fn new(models: &Path) -> Result<Self, String> {
        Ok(Self {
            vad: vad(models, PAUSE)?,
            kept: String::new(),
            open: Vec::new(),
            open_at: 0,
            segs: Vec::new(),
            voice_at: 0,
            fed: 0,
            decoded_at: 0,
            said: String::new(),
            speaking: false,
            refresh: REFRESH_MIN,
            shown: String::new(),
            prev: String::new(),
            held: false,
            settled: 0,
            loud_until: 0,
        })
    }

    fn feed(&mut self, samples: &[f32]) {
        let on = self.vad.detected();
        self.vad.accept_waveform(samples);
        if !on && self.vad.detected() {
            self.voice_at = self.fed;
        }
        // the quiet before a voice isn't kept, but for its last half second (Silero starts a segment a little after the
        // speech does): with ten seconds of it ahead of a sentence, the model hears nothing at all
        if self.segs.is_empty() && self.vad.is_empty() && !self.vad.detected() {
            let extra = self.open.len().saturating_sub(BEFORE_VOICE);
            self.open.drain(..extra);
            self.open_at += extra as i64;
        }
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
    fn finish(&mut self, r: &Speech) -> String {
        if self.decoded_at >= self.loud_until + 1_600 && !self.said.is_empty() {
            return self.said.clone();
        }
        self.vad.flush();
        self.close(r);
        let end = if self.vad.detected() { self.fed } else { self.segs.last().map_or(self.open_at, |x| x.1) };
        join(&self.kept, &decode(r, self.until(end)))
    }

    /// The open audio up to a moment.
    fn until(&self, end: i64) -> &[f32] {
        &self.open[..usize::try_from((end - self.open_at).max(0)).unwrap_or(0).min(self.open.len())]
    }

    /// Takes the segments the VAD closed into the phrase, and keeps the words of what is over: all of it after a long
    /// quiet, the part before its widest pause once it's long. True when anything closed.
    fn close(&mut self, r: &Speech) -> bool {
        let mut any = false;
        while let Some(seg) = self.vad.front() {
            self.segs.push((seg.start(), seg.start() + i64::from(seg.n())));
            self.vad.pop();
            any = true;
        }
        let speaking = self.vad.detected();
        while let Some(&(_, last)) = self.segs.last() {
            let now = if speaking { self.fed } else { last };
            let n = if !speaking && self.fed - last >= OVER {
                self.segs.len()
            } else if now - self.open_at >= PHRASE {
                widest(&self.segs, speaking.then_some(self.voice_at))
            } else {
                break;
            };
            // the audio up to the segment's end, not the VAD's own samples: Silero starts a segment a little after the
            // speech does, and its first word went missing (bench: "Fix the login…" → "The login…")
            let end = self.segs[n - 1].1;
            let part = self.until(end);
            let (words, drop) = (decode(r, part), part.len());
            self.kept = join(&self.kept, &words);
            self.open.drain(..drop);
            self.open_at += drop as i64;
            self.segs.drain(..n);
            any = true;
        }
        any
    }

    /// Whether the open phrase is due a decode: a voice just started or paused, or enough new audio came while one was
    /// in it (and the last decode hasn't heard past it yet).
    fn due(&self, closed: bool, started: bool) -> bool {
        closed || started || (self.fed - self.decoded_at >= self.refresh && self.decoded_at < self.loud_until + TAIL)
    }

    /// The words to show after a decode: [`steady`] against what's shown, except right after a segment closed (its
    /// words are the closed segment's own decode, as good as they get).
    fn display(&mut self, closed: bool) -> String {
        let (next, held) = if closed { (self.said.clone(), false) } else { steady(&self.shown, &self.prev, &self.said, self.held) };
        self.held = held;
        // a held reading isn't what the model says now: nothing new settles by it
        let agreed = if held { 0 } else { alike(&self.prev, &self.said) };
        let kept = self.kept.split_whitespace().count();
        self.settled = settled(&self.shown, self.settled, &next, agreed, kept, !held && !self.vad.detected());
        self.prev.clone_from(&self.said);
        self.shown.clone_from(&next);
        next
    }

    fn words(&mut self, r: &Speech) -> String {
        let end = if self.vad.detected() { Some(self.fed) } else { self.segs.last().map(|x| x.1) };
        if let Some(end) = end {
            let t = Instant::now();
            self.said = join(&self.kept, &decode(r, self.until(end)));
            let ms = i64::try_from(t.elapsed().as_millis()).unwrap_or(i64::MAX);
            self.refresh = (ms.saturating_mul(16) * 6 / 5).clamp(REFRESH_MIN, REFRESH_MAX); // 1.2 × ms, in samples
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
    Call(String),
    Judge(String),
    Next(String),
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
            "C" => In::Call(id),
            "J" => In::Judge(id),
            "N" => In::Next(id),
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

fn serve(models: &Path, model: &Model) -> Result<(), String> {
    let t = Instant::now();
    let r = recognizer(models, model)?;
    // the first decode allocates: do it now, not on the user's first words
    let _ = decode(&r, &vec![0.0; 16_000]);
    say(&serde_json::json!({ "ready": true, "loadMs": t.elapsed().as_millis() as u64, "threads": threads() }));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || read_input(&tx));
    let mut sessions: HashMap<String, Session> = HashMap::new();
    let mut ears: HashMap<String, Ear> = HashMap::new();
    let mut judge: Option<turn::Judge> = None;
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
                    ears.remove(&id);
                }
                In::Call(id) => {
                    if judge.is_none() {
                        judge = Some(turn::Judge::new(&models.join(TURN))?);
                    }
                    ears.insert(id.clone(), Ear::new(models)?);
                    sessions.insert(id, Session::new(models)?);
                }
                In::Next(id) => {
                    if let Some(e) = ears.get_mut(&id) {
                        e.turn.clear();
                        // what was said of the turn before this line is of the turn before
                        say(&serde_json::json!({ "id": id, "next": true }));
                        sessions.insert(id, Session::new(models)?);
                    }
                }
                In::Judge(id) => {
                    let (Some(s), Some(e), Some(j)) = (sessions.get_mut(&id), ears.get(&id), judge.as_mut()) else { continue };
                    let t = Instant::now();
                    // the words first: whoever is told the turn is over sends them
                    let closed = s.close(&r);
                    if s.decoded_at < s.fed {
                        s.words(&r);
                    }
                    let words = s.display(closed);
                    say(&serde_json::json!({ "id": id, "partial": words, "settled": s.settled }));
                    // a judge that fails leaves the turn to the clock
                    let p = j.done(&e.turn).unwrap_or(0.0);
                    say(&serde_json::json!({ "id": id, "judged": p, "ms": t.elapsed().as_millis() as u64 }));
                    touched.retain(|x| x != &id);
                }
                In::Audio(id, pcm) => {
                    if let Some(s) = sessions.get_mut(&id) {
                        s.feed(&pcm);
                        if let Some(on) = ears.get_mut(&id).and_then(|e| e.hear(&pcm)) {
                            say(&serde_json::json!({ "id": id, "voice": on }));
                        }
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
            if s.due(closed, started) {
                let before = (s.shown.clone(), s.settled);
                s.words(&r);
                let words = s.display(closed);
                // on a call only new words are news
                if words != before.0 || (s.settled != before.1 && !ears.contains_key(&id)) {
                    say(&serde_json::json!({ "id": id, "partial": words, "settled": s.settled }));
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

fn fetch(models: &Path, files: &[File]) -> Result<(), String> {
    use sha2::Digest;
    // only what isn't here yet: a file lands under its name once it's checked
    let have = |name: &str| MODELS.iter().find(|m| m.file.0 == name).map_or_else(|| models.join(name).is_file(), |m| m.ready(models));
    let files: Vec<File> = files.iter().copied().filter(|f| !have(f.0)).collect();
    if files.is_empty() {
        say(&serde_json::json!({ "progress": 1.0 }));
        return Ok(());
    }
    std::fs::create_dir_all(models).map_err(|e| format!("{}: {e}", models.display()))?;
    let total: u64 = files.iter().map(|f| f.2).sum();
    let mut done = 0;
    // no whole-download timeout (a slow line takes minutes): the plugin stops a download whose progress stalls
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    for (name, sha, size, unpack) in files {
        let from = if name == TURN { TURN_RELEASE } else { RELEASE };
        let part = models.join(format!("{name}.part"));
        let resp = agent.get(&format!("{from}/{name}")).call().map_err(|e| format!("{name}: {e}"))?;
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

#[cfg(test)]
mod tests {
    use super::{settled, steady, unloop, widest};

    #[test]
    fn a_loop_the_model_invents_is_cut_at_its_first_time() {
        assert_eq!(unloop("Fix the login page so the login page so the login page so", 2.0), "Fix the login page so");
        assert_eq!(unloop("Fix the law. Fix the law.", 1.0), "Fix the law.");
        assert_eq!(unloop("Fix the login page page page page page page", 1.5), "Fix the login page");
        assert_eq!(unloop("Fix fix fix", 0.3), "Fix");
        assert_eq!(unloop("reads the client ip from the 4-4-4-4-4-4-4-4-4", 4.0), "reads the client ip from the");
    }

    #[test]
    fn speech_that_repeats_itself_is_kept() {
        assert_eq!(unloop("I think that that is right", 2.0), "I think that that is right");
        assert_eq!(unloop("run it, then run it again", 2.0), "run it, then run it again");
        assert_eq!(
            unloop("Fix the login page so the rate limiter reads the client IP.", 4.5),
            "Fix the login page so the rate limiter reads the client IP."
        );
        assert_eq!(unloop("2026", 1.0), "2026");
    }

    #[test]
    fn a_natural_repeat_never_drops_the_words_after_it() {
        // what Moonshine heard of synthesized clips, with their lengths
        for (said, secs) in [
            ("I am, I am sure the header is wrong.", 2.5),
            ("I am, I am sure the hitter is real.", 1.8),
            ("No, no, no. Keep the old header and change the footer.", 3.3),
            ("It was, it was broken before the merge, so revert it.", 3.6),
            ("Can you, can you check the login page and open a pull request?", 4.0),
            ("This is very very very slow on the phone look at the list", 3.8),
            ("I asked it to merge and it said no, no, no.", 2.6),
            ("Run the tests again and again and again.", 2.1),
            ("Set it to 4-4-4-4-4 and run it", 3.0),
        ] {
            assert_eq!(unloop(said, secs), said);
        }
    }

    #[test]
    fn a_loop_at_a_talking_pace_is_cut_once_it_goes_on() {
        assert_eq!(unloop("Open the list and the list and the list and the list and", 6.0), "Open the list and");
    }

    #[test]
    fn no_more_than_five_words_a_second() {
        assert_eq!(unloop("one two three four five six seven eight nine ten", 1.0), "one two three four five six seven");
    }

    #[test]
    fn a_long_phrase_is_parted_at_its_widest_pause() {
        let segs = [(0, 10), (14, 30), (39, 50)];
        assert_eq!(widest(&segs, None), 2);
        assert_eq!(widest(&segs, Some(52)), 2);
        assert_eq!(widest(&segs, Some(70)), 3, "the one before the voice that goes on");
        assert_eq!(widest(&segs[..1], None), 1, "no pause in it: all of it");
    }

    #[test]
    fn words_settle_when_two_readings_agree_but_for_the_last_of_them() {
        assert_eq!(settled("fix the login page", 0, "fix the login page so", 4, 0, false), 2);
        assert_eq!(settled("fix", 0, "fix the", 1, 0, false), 0);
        assert_eq!(settled("fix the login page", 2, "fix the login page", 0, 0, true), 4, "quiet: all of them");
        assert_eq!(settled("Run it. Then", 2, "Run it. Then open", 0, 3, false), 3, "a phrase that's over");
    }

    #[test]
    fn a_settled_word_stays_settled_until_it_is_another() {
        assert_eq!(settled("fix the login page", 4, "Fix the login page, so", 1, 0, false), 4);
        assert_eq!(settled("send it to Alice", 4, "send it to Bob", 3, 0, false), 3);
        assert_eq!(settled("send it to Alice", 4, "send it", 2, 0, false), 2);
    }

    #[test]
    fn new_words_show_at_once() {
        assert_eq!(steady("fix the", "fix the", "fix the login page", false), ("fix the login page".to_owned(), false));
        assert_eq!(steady("", "", "fix", false), ("fix".to_owned(), false));
        // a revision that also adds words isn't held: the new words matter more
        assert_eq!(steady("open a pool", "open a pool", "open a pull request", false).0, "open a pull request");
    }

    #[test]
    fn a_swing_between_two_readings_of_the_last_words_is_held() {
        let (a, b) = ("Open a PR when CI passes", "Open a PR Wednesday eye passes");
        assert_eq!(steady(a, a, b, false), (a.to_owned(), true));
        // the swing back is no change at all
        assert_eq!(steady(a, b, a, true), (a.to_owned(), false));
    }

    #[test]
    fn a_hold_lasts_one_refresh_and_a_repeated_reading_shows_at_once() {
        let (a, b) = ("the rate limit", "the rate limiter");
        assert_eq!(steady(a, a, b, false), (a.to_owned(), true));
        assert_eq!(steady(a, b, b, true), (b.to_owned(), false));
        assert_eq!(steady(a, "the rate limits", b, true), (b.to_owned(), false));
    }

    #[test]
    fn case_and_punctuation_alone_are_not_a_change() {
        assert_eq!(steady("the header", "the header", "the header.", false).0, "the header.");
        assert_eq!(steady("then add", "then add", "Then add a test", false).0, "Then add a test");
    }

    #[test]
    fn a_rewrite_deeper_than_the_last_words_shows_at_once() {
        let shown = "fix the log in page so the rate";
        assert_eq!(steady(shown, shown, "fix the login page so", false).0, "fix the login page so");
    }
}
