//! The `wisp-voice` process: started through the proc service in the plugin's scope, spoken to over stdio (its line
//! protocol is in plugins/voice/engine/src/main.rs), one reader routing its answers to each dictation's stream.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use wisp_kernel::{Ctx, Result, WireError};
use wisp_proc::{ChildHandle, Proc, SpawnOpts, Stream};

use crate::lock;

/// The setting that says which speech model hears the user (ADR-0292).
pub const SETTING: &str = "voice.model";

/// A speech model `wisp-voice` knows: its id there and in the setting, and a file that's there once it's downloaded.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub id: &'static str,
    pub file: &'static str,
}

/// The first is the usual one.
pub const MODELS: [Model; 2] = [
    Model { id: "moonshine-base", file: "sherpa-onnx-moonshine-base-en-quantized-2026-02-27/encoder_model.ort" },
    Model { id: "parakeet-v3", file: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/encoder.int8.onnx" },
];

/// The model a setting names; the usual one for none, or one this wisp doesn't know.
pub fn model(set: Option<&Value>) -> &'static Model {
    MODELS.iter().find(|m| set.and_then(Value::as_str) == Some(m.id)).unwrap_or(&MODELS[0])
}
/// The model that judges the end of a turn on a call.
pub const TURN: &str = "smart-turn-v3.2-cpu.onnx";
/// How long the engine may take to load its model (it takes ~0.3 s; a cold disk, a busy machine).
const READY_WAIT: Duration = Duration::from_secs(30);
/// A dictation with no audio for this long is gone: an open one POSTs every ~100 ms and a stopped one has its `final`
/// in well under a second, so only a client that went without a stop (a reload, a closed tab, a lost network) gets
/// here, and without this it would keep the engine from its idle stop forever.
pub const STALE: Duration = Duration::from_secs(30);

/// What a dictation's stream says.
#[derive(Debug, Clone, PartialEq)]
pub enum Ev {
    /// the model downloads (0..1), then loads (1)
    Loading(f64),
    Ready,
    /// all the words so far, and how many of them are settled (none said by an engine from before ADR-0282)
    Partial(String, Option<usize>),
    /// the words, and how long the engine took from the stop
    Final(String, u64),
    /// on a call: the user's voice starts, stops
    Voice(bool),
    /// on a call: how sure the judge is that their turn is over
    Judged(f32),
    /// on a call: a new turn began, what came before this was the last one's
    Next,
    /// something the user should know, while it goes on (the cloud isn't what hears them, ADR-0295)
    Note(String),
    Error(String),
}

/// One line the engine wrote.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Ready,
    Progress(f64),
    Error(String),
    Session(String, Ev),
    Other,
}

/// Reads one of the engine's lines (pure: tested without the engine).
pub fn parse_line(line: &str) -> Line {
    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return Line::Other };
    if let Some(e) = v["error"].as_str() {
        return Line::Error(e.to_owned());
    }
    if v["ready"].as_bool() == Some(true) {
        return Line::Ready;
    }
    if let Some(p) = v["progress"].as_f64() {
        return Line::Progress(p.clamp(0.0, 1.0));
    }
    let Some(id) = v["id"].as_str() else { return Line::Other };
    if let Some(t) = v["partial"].as_str() {
        return Line::Session(id.to_owned(), Ev::Partial(t.to_owned(), v["settled"].as_u64().and_then(|n| usize::try_from(n).ok())));
    }
    if let Some(on) = v["voice"].as_bool() {
        return Line::Session(id.to_owned(), Ev::Voice(on));
    }
    if v["next"].as_bool() == Some(true) {
        return Line::Session(id.to_owned(), Ev::Next);
    }
    if let Some(p) = v["judged"].as_f64() {
        #[allow(clippy::cast_possible_truncation)] // 0..1
        return Line::Session(id.to_owned(), Ev::Judged(p as f32));
    }
    if let Some(t) = v["final"].as_str() {
        return Line::Session(id.to_owned(), Ev::Final(t.to_owned(), v["ms"].as_u64().unwrap_or(0)));
    }
    Line::Other
}

/// Splits what a pipe gave into whole lines, keeping the unfinished one for the next read.
fn lines(buf: &mut Vec<u8>, data: &[u8]) -> Vec<String> {
    buf.extend_from_slice(data);
    let mut out = Vec::new();
    while let Some(i) = buf.iter().position(|b| *b == b'\n') {
        let line: Vec<u8> = buf.drain(..=i).collect();
        out.push(String::from_utf8_lossy(&line).trim_end().to_owned());
    }
    out
}

pub struct Engine {
    /// what it loaded
    pub model: &'static Model,
    handle: ChildHandle,
    ctx: Ctx,
    sessions: Mutex<HashMap<String, Open>>,
    last: Mutex<Instant>,
}

/// An open dictation: where its words go, and when its audio last came.
struct Open {
    tx: mpsc::Sender<Ev>,
    seen: Instant,
    /// a call (ADR-0242): a muted one sends no audio for as long as it likes, so only its owner closes it
    call: bool,
}

/// The dictations to drop: those whose audio last came more than `limit` before `now` (pure: tested on its own).
pub fn stale<'a>(seen: impl IntoIterator<Item = (&'a str, Instant)>, now: Instant, limit: Duration) -> Vec<String> {
    seen.into_iter().filter(|(_, t)| now.saturating_duration_since(*t) > limit).map(|(id, _)| id.to_owned()).collect()
}

impl Engine {
    /// Starts `wisp-voice serve` and waits for its model to load.
    pub async fn start(proc: &Proc, ctx: &Ctx, bin: &Path, models: &Path, model: &'static Model) -> Result<Arc<Self>> {
        let args = vec!["serve".to_owned(), models.to_string_lossy().into_owned(), model.id.to_owned()];
        let child = proc
            .spawn(&bin.to_string_lossy(), &args, SpawnOpts { scope: Some(ctx.scope().clone()), ..SpawnOpts::default() })
            .map_err(|e| WireError::unavailable(format!("wisp-voice didn't start: {e}")))?;
        let (handle, mut rx) = child.split();
        let eng =
            Arc::new(Self { model, handle, ctx: ctx.clone(), sessions: Mutex::new(HashMap::new()), last: Mutex::new(Instant::now()) });
        let (ready_tx, ready_rx) = oneshot::channel::<std::result::Result<(), String>>();
        let me = eng.clone();
        ctx.spawn(async move {
            let mut ready = Some(ready_tx);
            let mut buf = Vec::new();
            let mut err = String::new();
            while let Some(o) = rx.recv().await {
                if o.stream == Stream::Stderr {
                    // ONNX Runtime's own warnings: kept only to say why, should it fail to start
                    err = String::from_utf8_lossy(&o.data).chars().take(400).collect();
                    continue;
                }
                for l in lines(&mut buf, &o.data) {
                    match parse_line(&l) {
                        Line::Ready => {
                            if let Some(r) = ready.take() {
                                let _ = r.send(Ok(()));
                            }
                        }
                        Line::Error(e) => {
                            if let Some(r) = ready.take() {
                                let _ = r.send(Err(e));
                            }
                        }
                        Line::Session(id, ev) => me.deliver(&id, ev),
                        Line::Progress(_) | Line::Other => {}
                    }
                }
            }
            // it ended: every dictation still open hears why
            if let Some(r) = ready.take() {
                let _ = r.send(Err(if err.is_empty() { "wisp-voice stopped while loading".to_owned() } else { err }));
            }
            let open: Vec<_> = lock(&me.sessions).drain().collect();
            for (_, o) in open {
                me.tell(o.tx, Ev::Error("wisp's voice engine stopped".to_owned()));
            }
        });
        match tokio::time::timeout(READY_WAIT, ready_rx).await {
            Ok(Ok(Ok(()))) => Ok(eng),
            Ok(Ok(Err(e))) => {
                eng.stop().await;
                Err(WireError::unavailable(format!("wisp-voice: {e}")))
            }
            _ => {
                eng.stop().await;
                Err(WireError::unavailable("wisp-voice didn't load its model in time"))
            }
        }
    }

    pub fn running(&self) -> bool {
        self.handle.running()
    }

    pub fn idle_for(&self) -> Duration {
        if lock(&self.sessions).is_empty() { lock(&self.last).elapsed() } else { Duration::ZERO }
    }

    /// Nobody is dictating or on a call.
    pub fn free(&self) -> bool {
        lock(&self.sessions).is_empty()
    }

    pub async fn stop(&self) {
        let _ = self.handle.kill().await;
    }

    /// Marks it used now (a dictation about to open counts: the idle stop never takes an engine just handed out).
    pub fn touch(&self) {
        *lock(&self.last) = Instant::now();
    }

    /// A stream's last word (its `final`, an `error`): never dropped, so a stream that's full waits for room, in the
    /// plugin's scope and off the reader. With room it goes at once: a voice's start and its end, each sent by a task of
    /// its own, could arrive the wrong way round.
    fn tell(&self, tx: mpsc::Sender<Ev>, ev: Ev) {
        if let Err(mpsc::error::TrySendError::Full(ev)) = tx.try_send(ev) {
            self.ctx.spawn(async move {
                let _ = tx.send(ev).await;
            });
        }
    }

    fn deliver(&self, id: &str, ev: Ev) {
        let done = matches!(ev, Ev::Final(..));
        let mut s = lock(&self.sessions);
        if let Some(o) = s.get(id) {
            // a call that misses a voice's end or a judge's word waits on it forever
            if done || matches!(ev, Ev::Voice(_) | Ev::Judged(_) | Ev::Next) {
                self.tell(o.tx.clone(), ev);
            } else {
                // a partial the client is too slow for is dropped: the next one holds all the words anyway
                let _ = o.tx.try_send(ev);
            }
        }
        if done {
            s.remove(id);
        }
    }

    /// A dictation starts: its events go to `tx` (`ready` at once).
    pub fn open(&self, id: &str, tx: mpsc::Sender<Ev>) {
        self.touch();
        let _ = tx.try_send(Ev::Ready);
        if let Some(old) = lock(&self.sessions).insert(id.to_owned(), Open { tx, seen: Instant::now(), call: false }) {
            drop(old);
        }
        let _ = self.handle.write(format!("S {id}\n"));
    }

    /// A call starts listening (ADR-0242).
    pub fn call(&self, id: &str, tx: mpsc::Sender<Ev>) {
        self.touch();
        lock(&self.sessions).insert(id.to_owned(), Open { tx, seen: Instant::now(), call: true });
        let _ = self.handle.write(format!("C {id}\n"));
    }

    /// How many calls are open.
    pub fn calls(&self) -> usize {
        lock(&self.sessions).values().filter(|o| o.call).count()
    }

    /// Asks whether the turn is over: the words so far, then `Judged`.
    pub fn judge(&self, id: &str) {
        let _ = self.handle.write(format!("J {id}\n"));
    }

    /// The next words are a new turn's.
    pub fn next(&self, id: &str) {
        let _ = self.handle.write(format!("N {id}\n"));
    }

    /// Its audio; false when it isn't open (not started, or stopped).
    pub fn audio(&self, id: &str, pcm: &[u8]) -> bool {
        match lock(&self.sessions).get_mut(id) {
            Some(o) => o.seen = Instant::now(),
            None => return false,
        }
        self.touch();
        // whole samples only: an odd byte would shift every sample after it
        let n = pcm.len() & !1;
        let mut msg = format!("A {id} {n}\n").into_bytes();
        msg.extend_from_slice(&pcm[..n]);
        self.handle.write(msg).is_ok()
    }

    pub fn end(&self, id: &str) -> bool {
        if !lock(&self.sessions).contains_key(id) {
            return false;
        }
        self.touch();
        self.handle.write(format!("E {id}\n")).is_ok()
    }

    /// Drops the dictations that went quiet ([`STALE`]): their streams hear why, the engine forgets them.
    pub fn reap(&self) -> usize {
        let mut s = lock(&self.sessions);
        let gone = stale(s.iter().filter(|(_, o)| !o.call).map(|(id, o)| (id.as_str(), o.seen)), Instant::now(), STALE);
        for id in &gone {
            if let Some(o) = s.remove(id) {
                self.tell(o.tx, Ev::Error("the dictation stopped hearing audio".to_owned()));
                let _ = self.handle.write(format!("X {id}\n"));
            }
        }
        gone.len()
    }

    pub fn drop_session(&self, id: &str) {
        if lock(&self.sessions).remove(id).is_some() {
            let _ = self.handle.write(format!("X {id}\n"));
        }
    }
}

/// `wisp-voice fetch <models> <model>`: downloads the model, its progress to `on`, until it ends.
pub async fn fetch(proc: &Proc, ctx: &Ctx, bin: &Path, what: &str, models: &Path, model: &Model, on: impl Fn(f64)) -> Result<()> {
    let args = vec![what.to_owned(), models.to_string_lossy().into_owned(), model.id.to_owned()];
    let child = proc
        .spawn(&bin.to_string_lossy(), &args, SpawnOpts { scope: Some(ctx.scope().clone()), no_stdin: true, ..SpawnOpts::default() })
        .map_err(|e| WireError::unavailable(format!("wisp-voice didn't start: {e}")))?;
    let (handle, mut rx) = child.split();
    let mut buf = Vec::new();
    let mut err = None;
    loop {
        // a download that stalls (a dead connection keeps a read waiting forever) ends instead of holding every
        // dictation behind it: the engine says progress at each percent, so a minute without a line is a stall
        let o = match tokio::time::timeout(STALL, rx.recv()).await {
            Ok(Some(o)) => o,
            Ok(None) => break,
            Err(_) => {
                let _ = handle.kill().await;
                return Err(WireError::unavailable("The voice model's download stalled: try again"));
            }
        };
        if o.stream != Stream::Stdout {
            continue;
        }
        for l in lines(&mut buf, &o.data) {
            match parse_line(&l) {
                Line::Progress(p) => on(p),
                Line::Error(e) => err = Some(e),
                _ => {}
            }
        }
    }
    let exit = handle.exited().await;
    match err {
        Some(e) => Err(WireError::unavailable(format!("The voice model didn't download: {e}"))),
        None if exit.code == Some(0) => Ok(()),
        None => Err(WireError::unavailable("The voice model didn't download")),
    }
}

/// A model download with no progress for this long has stalled (a percent is ~1.1 MB: under 20 KB/s).
const STALL: Duration = Duration::from_secs(60);

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_picked_model_is_one_the_setting_offers_and_the_usual_one_otherwise() {
        let manifest: Value = serde_json::from_str(include_str!("../wisp-plugin.json")).unwrap_or_default();
        let set = &manifest["contributes"]["settings"][0];
        assert_eq!(set["key"], SETTING);
        assert_eq!(set["values"], serde_json::json!([MODELS[0].id, MODELS[1].id, crate::cloud::CLOUD]));
        assert_eq!(set["default"], MODELS[0].id);
        assert_eq!(model(Some(&"parakeet-v3".into())).id, "parakeet-v3");
        assert_eq!(model(Some(&"from-a-later-wisp".into())), &MODELS[0]);
        assert_eq!(model(None), &MODELS[0]);
    }

    #[test]
    fn a_dictation_whose_client_went_is_dropped_so_the_engine_can_idle_stop() {
        let now = Instant::now();
        let at = |secs: u64| now.checked_sub(Duration::from_secs(secs)).unwrap_or(now);
        // one still talking, one quiet for 31 s (its tab closed), one for exactly the limit (not yet)
        let seen = [("talking", at(0)), ("gone", at(31)), ("edge", at(30))];
        assert_eq!(stale(seen, now, STALE), vec!["gone".to_owned()]);
        assert_eq!(stale([], now, STALE), Vec::<String>::new());
        // a clock that reads earlier than a session's last audio never drops it
        assert_eq!(stale([("future", now + Duration::from_secs(5))], now, STALE), Vec::<String>::new());
    }

    #[test]
    fn the_engines_lines_are_read_whole_and_in_order() {
        let mut buf = Vec::new();
        assert!(lines(&mut buf, br#"{"id":"a","par"#).is_empty(), "half a line waits");
        let got = lines(&mut buf, b"tial\":\"Fix\"}\n{\"ready\":true}\n{\"progress\":0.5");
        assert_eq!(got.len(), 2);
        assert_eq!(parse_line(&got[0]), Line::Session("a".into(), Ev::Partial("Fix".into(), None)));
        let settled = Ev::Partial("Fix the login".into(), Some(1));
        assert_eq!(parse_line(r#"{"id":"a","partial":"Fix the login","settled":1}"#), Line::Session("a".into(), settled));
        assert_eq!(parse_line(&got[1]), Line::Ready);
        assert_eq!(parse_line(&lines(&mut buf, b"}\n")[0]), Line::Progress(0.5));
    }

    #[test]
    fn each_kind_of_line_is_told_apart() {
        assert_eq!(parse_line(r#"{"id":"a","final":"Ok.","ms":4}"#), Line::Session("a".into(), Ev::Final("Ok.".into(), 4)));
        assert_eq!(parse_line(r#"{"error":"no model"}"#), Line::Error("no model".into()));
        assert_eq!(parse_line(r#"{"progress":7}"#), Line::Progress(1.0), "clamped");
        assert_eq!(parse_line("onnxruntime warning"), Line::Other);
        assert_eq!(parse_line(r#"{"id":"a"}"#), Line::Other);
    }
}
