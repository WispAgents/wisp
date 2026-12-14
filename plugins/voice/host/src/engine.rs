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

/// The model `wisp-voice` loads (its folder under the models folder).
pub const MODEL: &str = "sherpa-onnx-moonshine-base-en-quantized-2026-02-27";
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
    Partial(String),
    /// the words, and how long the engine took from the stop
    Final(String, u64),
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
        return Line::Session(id.to_owned(), Ev::Partial(t.to_owned()));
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
    handle: ChildHandle,
    ctx: Ctx,
    sessions: Mutex<HashMap<String, Open>>,
    last: Mutex<Instant>,
}

/// An open dictation: where its words go, and when its audio last came.
struct Open {
    tx: mpsc::Sender<Ev>,
    seen: Instant,
}

/// The dictations to drop: those whose audio last came more than `limit` before `now` (pure: tested on its own).
pub fn stale<'a>(seen: impl IntoIterator<Item = (&'a str, Instant)>, now: Instant, limit: Duration) -> Vec<String> {
    seen.into_iter().filter(|(_, t)| now.saturating_duration_since(*t) > limit).map(|(id, _)| id.to_owned()).collect()
}

impl Engine {
    /// Starts `wisp-voice serve` and waits for its model to load.
    pub async fn start(proc: &Proc, ctx: &Ctx, bin: &Path, models: &Path) -> Result<Arc<Self>> {
        let args = vec!["serve".to_owned(), models.to_string_lossy().into_owned()];
        let child = proc
            .spawn(&bin.to_string_lossy(), &args, SpawnOpts { scope: Some(ctx.scope().clone()), ..SpawnOpts::default() })
            .map_err(|e| WireError::unavailable(format!("wisp-voice didn't start: {e}")))?;
        let (handle, mut rx) = child.split();
        let eng = Arc::new(Self { handle, ctx: ctx.clone(), sessions: Mutex::new(HashMap::new()), last: Mutex::new(Instant::now()) });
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

    pub async fn stop(&self) {
        let _ = self.handle.kill().await;
    }

    /// Marks it used now (a dictation about to open counts: the idle stop never takes an engine just handed out).
    pub fn touch(&self) {
        *lock(&self.last) = Instant::now();
    }

    /// A stream's last word (its `final`, an `error`): never dropped, so a stream that's full waits for room, in the
    /// plugin's scope and off the reader.
    fn tell(&self, tx: mpsc::Sender<Ev>, ev: Ev) {
        self.ctx.spawn(async move {
            let _ = tx.send(ev).await;
        });
    }

    fn deliver(&self, id: &str, ev: Ev) {
        let done = matches!(ev, Ev::Final(..));
        let mut s = lock(&self.sessions);
        if let Some(o) = s.get(id) {
            if done {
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
        if let Some(old) = lock(&self.sessions).insert(id.to_owned(), Open { tx, seen: Instant::now() }) {
            drop(old);
        }
        let _ = self.handle.write(format!("S {id}\n"));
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
        let gone = stale(s.iter().map(|(id, o)| (id.as_str(), o.seen)), Instant::now(), STALE);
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

/// `wisp-voice fetch <models>`: downloads the model, its progress to `on`, until it ends.
pub async fn fetch(proc: &Proc, ctx: &Ctx, bin: &Path, models: &Path, on: impl Fn(f64)) -> Result<()> {
    let args = vec!["fetch".to_owned(), models.to_string_lossy().into_owned()];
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

/// Where the release keeps the engine (`WISP_VOICE_RELEASE` for a test's server).
const RELEASES: &str = "https://github.com/WispAgents/wisp/releases/download";

/// This platform's name in the release's downloads (`wisp-voice-<it>.tar.gz`), where there is an engine for it.
pub fn target(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        _ => return None,
    })
}

/// The release a wisp of `version` came from: its tag, or the rolling `nightly`.
pub fn release_tag(version: &str) -> String {
    if version.contains("nightly") { "nightly".to_owned() } else { format!("v{version}") }
}

/// `name`'s sha256 in a release's SHA256SUMS.txt (`<hex>  <name>` lines).
pub fn sum_of(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (hex, file) = (it.next()?, it.next()?);
        (file.trim_start_matches('*') == name && hex.len() == 64).then(|| hex.to_ascii_lowercase())
    })
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Downloads this platform's engine from the release wisp came from, checks it against the release's SHA256SUMS.txt,
/// and unpacks it into `bin_dir` (with the system's `tar`, on every platform wisp's voice runs on).
pub async fn install(ctx: &Ctx, proc: &Proc, bin_dir: &Path) -> Result<()> {
    use sha2::Digest;
    let t = target(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| WireError::unavailable("wisp's voice has no engine for this computer's system yet"))?;
    let base = std::env::var("WISP_VOICE_RELEASE")
        .ok()
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| format!("{RELEASES}/{}", release_tag(env!("CARGO_PKG_VERSION"))));
    let net = wisp_kernel::services::net(ctx)?;
    let get = |url: String, timeout_ms: u64| {
        net.fetch(wisp_kernel::services::NetRequest {
            method: "GET".into(),
            url,
            headers: vec![("user-agent".into(), "wisp".into())],
            body: Vec::new(),
            timeout_ms,
        })
    };
    let name = format!("wisp-voice-{t}.tar.gz");
    let sums = get(format!("{base}/SHA256SUMS.txt"), 30_000).await?;
    let want = (sums.status == 200)
        .then(|| sum_of(&String::from_utf8_lossy(&sums.body), &name))
        .flatten()
        .ok_or_else(|| WireError::unavailable("wisp's voice engine isn't in this wisp's release"))?;
    let r = get(format!("{base}/{name}"), 300_000).await?;
    if r.status != 200 {
        return Err(WireError::unavailable(format!("wisp's voice engine didn't download (HTTP {})", r.status)));
    }
    if hex(&sha2::Sha256::digest(&r.body)) != want {
        return Err(WireError::unavailable("wisp's voice engine didn't match its checksum: not installed"));
    }
    // unpacked aside, then moved in whole: a failed unpack (a full disk, a timeout) never leaves a cut engine where
    // the next start would find it
    let tmp = bin_dir.join(format!(".unpack-{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    tokio::fs::create_dir_all(&tmp).await.map_err(|e| WireError::unavailable(e.to_string()))?;
    let r = unpack(proc, &tmp, &r.body, bin_dir).await;
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    r
}

async fn unpack(proc: &Proc, tmp: &Path, archive: &[u8], bin_dir: &Path) -> Result<()> {
    let io = |e: std::io::Error| WireError::unavailable(format!("wisp's voice engine didn't unpack: {e}"));
    tokio::fs::write(tmp.join("engine.tar.gz"), archive).await.map_err(io)?;
    // relative paths in the folder itself: Git's GNU tar on Windows reads `C:\…` as a remote host
    let args = vec!["-xzf".to_owned(), "engine.tar.gz".to_owned()];
    let opts = wisp_proc::ExecOpts { cwd: Some(tmp.to_path_buf()), timeout: Some(Duration::from_secs(60)), ..Default::default() };
    match proc.exec("tar", &args, opts).await {
        Ok(o) if o.exit.code == Some(0) => {}
        Ok(o) => {
            return Err(WireError::unavailable(format!(
                "wisp's voice engine didn't unpack: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            )));
        }
        Err(e) => return Err(WireError::unavailable(format!("wisp's voice engine didn't unpack: {e}"))),
    }
    let name = crate::exe_name();
    let from = tmp.join(name);
    if !tokio::fs::try_exists(&from).await.unwrap_or(false) {
        return Err(WireError::unavailable(format!("wisp's voice engine archive has no {name}")));
    }
    tokio::fs::rename(&from, bin_dir.join(name)).await.map_err(io)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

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
        assert_eq!(parse_line(&got[0]), Line::Session("a".into(), Ev::Partial("Fix".into())));
        assert_eq!(parse_line(&got[1]), Line::Ready);
        assert_eq!(parse_line(&lines(&mut buf, b"}\n")[0]), Line::Progress(0.5));
    }

    #[test]
    fn the_release_names_each_platforms_engine_and_its_checksum() {
        assert_eq!(target("macos", "aarch64"), Some("darwin-arm64"));
        assert_eq!(target("windows", "x86_64"), Some("win32-x64"));
        assert_eq!(target("linux", "arm"), None, "no engine for 32-bit ARM");
        assert_eq!(release_tag("1.2.0"), "v1.2.0");
        assert_eq!(release_tag("1.2.0-nightly.20261214"), "nightly");
        let sums = format!("{}  wisp-bin-linux-x64.tar.gz\n{}  wisp-voice-linux-x64.tar.gz\n", "a".repeat(64), "B".repeat(64));
        assert_eq!(sum_of(&sums, "wisp-voice-linux-x64.tar.gz"), Some("b".repeat(64)));
        assert_eq!(sum_of(&sums, "wisp-voice-darwin-x64.tar.gz"), None);
        assert_eq!(sum_of("short  wisp-voice-linux-x64.tar.gz", "wisp-voice-linux-x64.tar.gz"), None);
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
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
