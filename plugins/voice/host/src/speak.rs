//! wisp's voice (ADR-0242): text to speech on this computer, by Kyutai's own `pocket-tts` (MIT), a small server this
//! plugin installs, starts on a free loopback port, asks for one sentence at a time and stops with the last call.
//!
//! It answers with sound while it is still making the rest, which is what a call needs: its first piece comes in under a
//! tenth of a second. Its model comes from Hugging Face on the first start, into `~/.wisp/voice/hf`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use tokio::sync::mpsc;
use wisp_kernel::services::{NetRequest, NetService};
use wisp_kernel::{Ctx, Result, WireError};
use wisp_proc::{ChildHandle, Proc, SpawnOpts};

const VERSION: &str = "4.0.1";
const RELEASE: &str = "https://github.com/kyutai-labs/pocket-tts/releases/download/v4.0.1";
/// The release's archive for each platform, and its sha256 (its `SHA256SUMS`, pinned here).
const FILES: [(&str, &str, &str, &str); 5] = [
    ("macos", "aarch64", "aarch64-apple-darwin.tar.gz", "ee9ca6c7c000ee72c5846e3a8ba01d08f56636d94a614d2259c3f12b8fd69afa"),
    ("macos", "x86_64", "x86_64-apple-darwin.tar.gz", "f04baa94d4fc47a689cc9f11ca2b0ba869dc002f9e78e15d387c6ecaeb1d654b"),
    ("linux", "x86_64", "x86_64-unknown-linux-gnu.tar.gz", "9abff0aa138a804e44052952d8c3bdaae247fb267ca8f4b83fe178897d1a0559"),
    ("linux", "aarch64", "aarch64-unknown-linux-gnu.tar.gz", "2b9a727bffd86ea6d73370d675cbd91a7db118f11b7f5a60343c2d5da12b187a"),
    ("windows", "x86_64", "x86_64-pc-windows-msvc.zip", "98753041f2e65744b989776f87bccb93f1f574a08afe1890c5427ec94cd6309c"),
];
/// The 100M model (`--language english`), and a voice given under CC0 (Kyutai's voice donations).
const VOICE: &str = "marius";
/// The first start downloads the model (~220 MB): as long as a slow line needs.
const READY_WAIT: Duration = Duration::from_secs(600);
/// A sentence that takes longer than this to speak isn't coming.
const SENTENCE_MS: u64 = 60_000;
/// The bytes of a WAV header before the sound, as the server writes it.
const HEADER: usize = 44;

/// This platform's archive and checksum, where there is one.
pub fn file(os: &str, arch: &str) -> Option<(&'static str, &'static str)> {
    // an ARM Windows runs the x64 build
    let arch = if os == "windows" { "x86_64" } else { arch };
    FILES.iter().find(|f| f.0 == os && f.1 == arch).map(|f| (f.2, f.3))
}

fn exe() -> &'static str {
    if cfg!(windows) { "pocket-tts.exe" } else { "pocket-tts" }
}

/// Where it is installed: a folder per version, so an update never runs half of each.
pub fn installed(home: &Path) -> PathBuf {
    home.join("voice").join(format!("pocket-tts-{VERSION}")).join(exe())
}

/// Installs it (checked against the pinned sha256) when it isn't there.
pub async fn install(net: &NetService, proc: &Proc, home: &Path) -> Result<PathBuf> {
    let bin = installed(home);
    if tokio::fs::try_exists(&bin).await.unwrap_or(false) {
        return Ok(bin);
    }
    let (name, sha) = file(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| WireError::unavailable("wisp's voice can't speak on this computer's system yet"))?;
    let url = format!("{RELEASE}/pocket-tts-3.3.0-{name}");
    let r = net.fetch(get(url, 300_000)).await?;
    if r.status != 200 {
        return Err(WireError::unavailable(format!("wisp's voice didn't download (HTTP {})", r.status)));
    }
    if crate::install::sha256(&r.body) != sha {
        return Err(WireError::unavailable("wisp's voice didn't match its checksum: not installed"));
    }
    let io = |e: std::io::Error| WireError::unavailable(format!("wisp's voice didn't unpack: {e}"));
    let voice = home.join("voice");
    let tmp = voice.join(format!(".unpack-tts-{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    tokio::fs::create_dir_all(&tmp).await.map_err(io)?;
    let out = async {
        tokio::fs::write(tmp.join(name), &r.body).await.map_err(io)?;
        // bsdtar (macOS, Windows) reads both kinds; Linux only ever gets the .tar.gz
        let opts = wisp_proc::ExecOpts { cwd: Some(tmp.clone()), timeout: Some(Duration::from_secs(60)), ..Default::default() };
        let o = proc
            .exec("tar", &["-xf".to_owned(), name.to_owned()], opts)
            .await
            .map_err(|e| WireError::unavailable(format!("wisp's voice didn't unpack: {e}")))?;
        if o.exit.code != Some(0) {
            let why = String::from_utf8_lossy(&o.stderr).trim().to_owned();
            return Err(WireError::unavailable(format!("wisp's voice didn't unpack: {why}")));
        }
        let from = find(&tmp).await.ok_or_else(|| WireError::unavailable(format!("wisp's voice archive has no {}", exe())))?;
        let dir = bin.parent().unwrap_or(&voice).to_path_buf();
        tokio::fs::create_dir_all(&dir).await.map_err(io)?;
        tokio::fs::rename(&from, &bin).await.map_err(io)
    }
    .await;
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    out.map(|()| bin)
}

/// The program in what was unpacked: at the top, or in the archive's one folder.
async fn find(dir: &Path) -> Option<PathBuf> {
    let mut dirs = vec![dir.to_path_buf()];
    let mut all = tokio::fs::read_dir(dir).await.ok()?;
    while let Ok(Some(e)) = all.next_entry().await {
        if e.file_type().await.is_ok_and(|t| t.is_dir()) {
            dirs.push(e.path());
        }
    }
    for d in dirs {
        let p = d.join(exe());
        if tokio::fs::metadata(&p).await.is_ok_and(|m| m.is_file()) {
            return Some(p);
        }
    }
    None
}

fn get(url: String, timeout_ms: u64) -> NetRequest {
    NetRequest { method: "GET".into(), url, headers: vec![("user-agent".into(), "wisp".into())], body: Vec::new(), timeout_ms }
}

/// The running voice.
pub struct Voice {
    handle: ChildHandle,
    net: NetService,
    base: String,
    /// voices that couldn't be had: not asked for again, or each sentence would wait for them
    gone: std::sync::Mutex<Vec<String>>,
}

/// How long another voice than the usual one may take to begin: its file (about 6 MB) comes with its first sentence.
const OWN_WAIT: Duration = Duration::from_secs(10);

impl Voice {
    pub async fn start(net: NetService, proc: &Proc, ctx: &Ctx, bin: &Path, home: &Path) -> Result<Arc<Self>> {
        let port = free_port().await?;
        let args: Vec<String> =
            ["serve", "--host", "127.0.0.1", "--port", &port.to_string(), "--language", "english", "--default-voice", VOICE]
                .map(str::to_owned)
                .into();
        let env = wisp_proc::Env::default().with("HF_HOME", home.join("voice").join("hf").to_string_lossy());
        let opts = SpawnOpts { scope: Some(ctx.scope().clone()), no_stdin: true, env, ..SpawnOpts::default() };
        let child = proc
            .spawn(&bin.to_string_lossy(), &args, opts)
            .map_err(|e| WireError::unavailable(format!("wisp's voice didn't start: {e}")))?;
        let (handle, mut rx) = child.split();
        // read so its pipe never fills; what it said last is why it stopped
        let (said_tx, said) = tokio::sync::watch::channel(String::new());
        ctx.spawn(async move {
            while let Some(o) = rx.recv().await {
                let line: String = String::from_utf8_lossy(&o.data).trim().chars().take(300).collect();
                if !line.is_empty() {
                    said_tx.send_replace(line);
                }
            }
        });
        let me = Arc::new(Self { handle, net, base: format!("http://127.0.0.1:{port}"), gone: std::sync::Mutex::default() });
        let up = async {
            loop {
                if !me.running() {
                    return Err(WireError::unavailable(format!("wisp's voice stopped while loading: {}", said.borrow().as_str())));
                }
                if me.net.fetch(get(format!("{}/health", me.base), 2_000)).await.is_ok_and(|r| r.status == 200) {
                    return Ok(());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        match tokio::time::timeout(READY_WAIT, up).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(e),
            Err(_) => {
                me.stop().await;
                return Err(WireError::unavailable("wisp's voice took too long to load"));
            }
        }
        // the voice itself loads with the first sentence: now, not on the agent's first words
        let mut rx = me.speak("Hi.".to_owned(), String::new(), ctx);
        while rx.recv().await.is_some() {}
        Ok(me)
    }

    pub fn running(&self) -> bool {
        self.handle.running()
    }

    /// All of `text` in `voice`, or why not: here the usual one would be a lie.
    pub async fn sample(self: &Arc<Self>, text: String, voice: &str, ctx: &Ctx) -> Result<Vec<u8>> {
        // asked for by name: tried again, whatever came of it before
        crate::lock(&self.gone).retain(|v| v != voice);
        let mut from = self.speak(text, voice.to_owned(), ctx);
        let mut all = Vec::new();
        while let Some(b) = from.recv().await {
            all.extend(b);
        }
        if all.is_empty() || crate::lock(&self.gone).iter().any(|v| v == voice) {
            return Err(WireError::unavailable("That voice couldn't be fetched. Is this computer online?"));
        }
        Ok(all)
    }

    pub async fn stop(&self) {
        let _ = self.handle.kill().await;
    }

    /// Says `text`: its sound in pieces as it's made (24 kHz mono, s16le, whole samples), without the quiet before the
    /// first word. The channel closes at the end; dropping it stops the voice making the rest. `voice`: '' the usual one,
    /// which also speaks for one that can't be had (its file comes with its first sentence, and there may be no network).
    pub fn speak(self: &Arc<Self>, text: String, voice: String, ctx: &Ctx) -> mpsc::Receiver<Vec<u8>> {
        let (tx, rx) = mpsc::channel(256);
        let me = self.clone();
        ctx.spawn(async move {
            let ask = |voice: &str| {
                let (kind, body) = form(&[("text", &text), ("voice_url", voice)]);
                me.net.stream(NetRequest {
                    method: "POST".into(),
                    url: format!("{}/tts", me.base),
                    headers: vec![("content-type".into(), kind)],
                    body,
                    timeout_ms: SENTENCE_MS,
                })
            };
            let own = !voice.is_empty() && voice != VOICE && !crate::lock(&me.gone).contains(&voice);
            let mut theirs = None;
            if own {
                theirs = tokio::time::timeout(OWN_WAIT, ask(&voice)).await.ok().filter(|r| r.as_ref().is_ok_and(|s| s.status == 200));
                if theirs.is_none() {
                    tracing::warn!(voice, "voice: that voice can't be had now; the usual one speaks");
                    crate::lock(&me.gone).push(voice.clone());
                }
            }
            let got = match theirs {
                Some(s) => s,
                None => ask(VOICE).await,
            };
            let mut s = match got {
                Ok(s) if s.status == 200 => s,
                Ok(s) => return tracing::warn!(status = s.status, "voice: a sentence wasn't spoken"),
                Err(e) => return tracing::warn!("voice: a sentence wasn't spoken: {}", e.message),
            };
            let mut pcm = Pcm::default();
            while let Some(Ok(b)) = s.body.next().await {
                let out = pcm.push(&b);
                if !out.is_empty() && tx.send(out).await.is_err() {
                    return;
                }
            }
        });
        rx
    }
}

async fn free_port() -> Result<u16> {
    let io = |e: std::io::Error| WireError::unavailable(format!("no port for wisp's voice: {e}"));
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.map_err(io)?;
    Ok(l.local_addr().map_err(io)?.port())
}

/// A `multipart/form-data` body: the boundary is one no field holds.
fn form(fields: &[(&str, &str)]) -> (String, Vec<u8>) {
    use std::fmt::Write;
    let mut b = "wisp-voice".to_owned();
    while fields.iter().any(|(_, v)| v.contains(&b)) {
        b.push('-');
    }
    let mut body = String::new();
    for (k, v) in fields {
        let _ = write!(body, "--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n");
    }
    let _ = write!(body, "--{b}--\r\n");
    (format!("multipart/form-data; boundary={b}"), body.into_bytes())
}

/// Reads the server's WAV as it comes: the header off, the quiet before the first word off (it makes up to 0.7 s of
/// it, heard as a slow answer), whole samples out.
#[derive(Debug, Default)]
pub struct Pcm {
    skipped: usize,
    odd: Option<u8>,
    /// the last of the quiet, kept so the first word isn't clipped
    before: Vec<u8>,
    speaking: bool,
}

/// Louder than this is the voice (of 32768).
const QUIET: u16 = 400;
/// The quiet kept ahead of the first word: 40 ms.
const LEAD: usize = 1_920;

impl Pcm {
    pub fn push(&mut self, mut data: &[u8]) -> Vec<u8> {
        let skip = (HEADER - self.skipped).min(data.len());
        self.skipped += skip;
        data = &data[skip..];
        let mut buf: Vec<u8> = self.odd.take().into_iter().chain(data.iter().copied()).collect();
        if buf.len() % 2 == 1 {
            self.odd = buf.pop();
        }
        if self.speaking {
            return buf;
        }
        let first = buf.as_chunks::<2>().0.iter().position(|s| i16::from_le_bytes(*s).unsigned_abs() > QUIET);
        self.before.extend_from_slice(&buf);
        let Some(at) = first else {
            let extra = self.before.len().saturating_sub(LEAD);
            self.before.drain(..extra);
            return Vec::new();
        };
        self.speaking = true;
        let start = (self.before.len() - buf.len() + at * 2).saturating_sub(LEAD);
        self.before.split_off(start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(n: usize, v: i16) -> Vec<u8> {
        std::iter::repeat_n(v.to_le_bytes(), n).flatten().collect()
    }

    #[test]
    fn every_platform_with_a_build_has_a_pinned_checksum() {
        assert!(file("macos", "aarch64").is_some_and(|(n, s)| n.ends_with("darwin.tar.gz") && s.len() == 64));
        assert_eq!(file("windows", "aarch64"), file("windows", "x86_64"), "ARM Windows runs the x64 build");
        assert_eq!(file("freebsd", "x86_64"), None);
        assert!(FILES.iter().all(|f| f.3.len() == 64 && f.3.bytes().all(|b| b.is_ascii_hexdigit())));
    }

    /// However the bytes are cut, the same sound comes out: no header, 40 ms of the quiet, then every sample.
    #[test]
    fn the_sound_is_the_same_however_the_pieces_are_cut() {
        let mut wav = vec![9u8; HEADER];
        wav.extend(samples(12_000, 3)); // half a second of quiet
        wav.extend(samples(5_000, 4_000));
        wav.extend(samples(3_000, 0)); // a pause between words stays
        wav.extend(samples(10, 4_000));
        let mut want = samples(LEAD / 2, 3);
        want.extend_from_slice(&wav[HEADER + 24_000..]);
        for cut in [1, 7, 43, 45, 1_001, 65_536] {
            let mut p = Pcm::default();
            let got: Vec<u8> = wav.chunks(cut).flat_map(|c| p.push(c)).collect();
            assert!(got == want, "cut at {cut}: {} bytes, not {}", got.len(), want.len());
        }
    }

    #[test]
    fn a_sentence_cant_end_its_own_field() {
        let (kind, body) = form(&[("text", "say --wisp-voice\r\n now"), ("voice_url", VOICE)]);
        let b = kind.split("boundary=").nth(1).unwrap_or_default().to_owned();
        assert_eq!(String::from_utf8_lossy(&body).matches(&format!("--{b}")).count(), 3, "two fields and the end");
    }
}
