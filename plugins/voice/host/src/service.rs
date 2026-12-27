//! `voice.service@1` (ADR-0242): the ear and the voice of a call, for the plugin that holds it.

use std::collections::HashMap;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use wisp_kernel::{BoxFuture, Result, WireError};
use wisp_voice_api::{Heard, VoiceService};

use crate::engine::Ev;
use crate::{Slot, State, cloud, engine, install, lock, model_ready, models_dir, speak, state};

/// How long the voice stays up after a sample: whoever tries one tries the next.
const TRIES: Duration = Duration::from_secs(60);
/// The longest a sample is waited for; the voice's first download goes on after it.
const SAMPLE_WAIT: Duration = Duration::from_secs(45);

pub struct Calls {
    slot: Slot,
    /// per call, the new turns asked for that the engine hasn't begun: until it has, what it says is of the last one
    behind: Arc<Mutex<HashMap<String, usize>>>,
}

impl Calls {
    pub(crate) fn new(slot: Slot) -> Self {
        Self { slot, behind: Arc::default() }
    }

    fn cloud(&self, id: &str, m: impl FnOnce() -> cloud::In) {
        if let Ok(st) = state(&self.slot) {
            st.to_cloud(id, m);
        }
    }

    /// The engine, when it's up and at hand now.
    fn now<T>(&self, f: impl FnOnce(&engine::Engine) -> T) -> Option<T> {
        let st = state(&self.slot).ok()?;
        let e = lock(&st.calling).clone()?;
        e.running().then(|| f(&e))
    }
}

/// What the engine's stream means to a call.
pub fn heard(ev: Ev) -> Option<Heard> {
    Some(match ev {
        Ev::Voice(on) => Heard::Voice(on),
        Ev::Partial(t, _) => Heard::Words(t),
        Ev::Judged(p) => Heard::Judged(p),
        Ev::Error(e) => Heard::Gone(e),
        Ev::Loading(_) | Ev::Ready | Ev::Final(..) | Ev::Next | Ev::Note(_) => return None,
    })
}

/// Whether the engine at `bin` is one that another wisp downloaded into `dir`.
async fn outdated(dir: &std::path::Path, bin: &std::path::Path) -> bool {
    let of = tokio::fs::read_to_string(dir.join(install::STAMP)).await.unwrap_or_default();
    bin.starts_with(dir) && of.trim() != env!("CARGO_PKG_VERSION")
}

impl State {
    /// An engine an older wisp downloaded doesn't know calls, and hears worse: this wisp's own replaces it. One beside
    /// wisp's own binary (a release's) or named by `WISP_VOICE_BIN` is always the right one.
    pub(crate) async fn current_engine(&self) -> Result<()> {
        let dir = self.home.join("voice").join("bin");
        let bin = self.ensure_bin(None).await?;
        if !outdated(&dir, &bin).await {
            return Ok(());
        }
        let _one = self.fetching.lock().await;
        // another one may have replaced it while this waited
        if !outdated(&dir, &bin).await {
            return Ok(());
        }
        // a dictation's engine may be running from that file: it goes first (Windows can't replace a running program)
        let old = self.engine.lock().await.take();
        if let Some(e) = old {
            e.stop().await;
        }
        install::install(&self.ctx, &self.proc, &dir).await
    }

    async fn prepare(self: &Arc<Self>, progress: mpsc::Sender<f64>) -> Result<()> {
        self.current_engine().await?;
        let models = models_dir(&self.home);
        let model = self.model();
        if !model_ready(&self.home, model) || !models.join(engine::TURN).is_file() {
            let bin = self.ensure_bin(None).await?;
            let _one = self.fetching.lock().await;
            engine::fetch(&self.proc, &self.ctx, &bin, "fetch-call", &models, model, |p| {
                let _ = progress.try_send(p * 0.6);
            })
            .await?;
        }
        let (quiet, _rx) = mpsc::channel(1);
        // the ear and the voice load side by side
        let (ear, voice) = tokio::join!(self.engine(&quiet), self.voice());
        *lock(&self.calling) = Some(ear?);
        voice?;
        let _ = progress.try_send(1.0);
        Ok(())
    }

    async fn voice(&self) -> Result<Arc<speak::Voice>> {
        let mut slot = self.voice.lock().await;
        if let Some(v) = slot.as_ref().filter(|v| v.running()) {
            return Ok(v.clone());
        }
        let net = wisp_kernel::services::net(&self.ctx)?;
        let bin = speak::install(&net, &self.proc, &self.home).await?;
        let v = speak::Voice::start(net, &self.proc, &self.ctx, &bin, &self.home).await?;
        *slot = Some(v.clone());
        Ok(v)
    }
}

/// A call that waits for the voice to load: counted until it stops waiting, hung up or not.
struct Waiting(Arc<State>);

impl Waiting {
    fn new(st: &Arc<State>) -> Self {
        st.waiting.fetch_add(1, SeqCst);
        Self(st.clone())
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.waiting.fetch_sub(1, SeqCst);
    }
}

impl State {
    /// With no call on and none coming, the voice's memory (~400 MB) goes; the ear stops with its own idle clock.
    async fn let_go(&self) {
        {
            // looked at and let go in one: a call that opens in between would be left without its ear
            let mut calling = lock(&self.calling);
            if calling.as_ref().is_some_and(|e| e.calls() > 0) || self.waiting.load(SeqCst) > 0 {
                return;
            }
            *calling = None;
        }
        let v = self.voice.lock().await.take();
        if let Some(v) = v {
            v.stop().await;
        }
    }
}

impl VoiceService for Calls {
    /// The load goes on by itself: hung up in the middle, a program just started would be nobody's to stop.
    fn prepare(&self, progress: mpsc::Sender<f64>) -> BoxFuture<'static, Result<()>> {
        let slot = self.slot.clone();
        Box::pin(async move {
            let st = state(&slot)?;
            let _here = Waiting::new(&st);
            let (tx, rx) = oneshot::channel();
            let me = st.clone();
            st.ctx.spawn(async move {
                if tx.send(me.prepare(progress).await).is_err() {
                    me.let_go().await;
                }
            });
            rx.await.map_err(|_| WireError::unavailable("wisp's voice stopped while loading"))?
        })
    }

    fn open(&self, id: String) -> BoxFuture<'static, Result<mpsc::Receiver<Heard>>> {
        let (slot, behind) = (self.slot.clone(), self.behind.clone());
        lock(&behind).insert(id.clone(), 0);
        Box::pin(async move {
            let st = state(&slot)?;
            let _here = Waiting::new(&st);
            let (quiet, _rx) = mpsc::channel(1);
            let e = st.engine(&quiet).await?;
            let (tx, mut from) = mpsc::channel(256);
            let tx = st.with_cloud(&id, tx, true).await;
            {
                let mut calling = lock(&st.calling);
                e.call(&id, tx);
                *calling = Some(e);
            }
            // another call that ended since `prepare` may have taken the voice with it
            let me = st.clone();
            st.ctx.spawn(async move {
                if let Err(e) = me.voice().await {
                    tracing::warn!("voice: {}", e.message);
                }
                me.let_go().await;
            });
            let (out, rx) = mpsc::channel(256);
            st.ctx.spawn(async move {
                while let Some(ev) = from.recv().await {
                    if let Some(n) = lock(&behind).get_mut(&id)
                        && *n > 0
                    {
                        match ev {
                            Ev::Next => *n -= 1,
                            // a word of the last turn would be sent again as a turn of its own
                            Ev::Partial(..) | Ev::Judged(_) => continue,
                            _ => {}
                        }
                    }
                    if let Some(h) = heard(ev)
                        && out.send(h).await.is_err()
                    {
                        return;
                    }
                }
            });
            Ok(rx)
        })
    }

    fn audio(&self, id: &str, pcm: &[u8]) -> bool {
        self.cloud(id, || cloud::In::Audio(pcm.to_vec()));
        self.now(|e| e.audio(id, pcm)).unwrap_or(false)
    }

    fn judge(&self, id: &str) {
        self.cloud(id, || cloud::In::Judge);
        self.now(|e| e.judge(id));
    }

    fn next(&self, id: &str) {
        if self.now(|e| e.next(id)).is_some()
            && let Some(n) = lock(&self.behind).get_mut(id)
        {
            *n += 1;
        }
    }

    fn close(&self, id: &str) {
        lock(&self.behind).remove(id);
        self.now(|e| e.drop_session(id));
        let Ok(st) = state(&self.slot) else { return };
        let me = st.clone();
        st.ctx.spawn(async move { me.let_go().await });
    }

    fn speak(&self, text: String, voice: &str) -> mpsc::Receiver<Vec<u8>> {
        let voice = voice.to_owned();
        let (tx, rx) = mpsc::channel(256);
        let Ok(st) = state(&self.slot) else { return rx };
        let ctx = st.ctx.clone();
        ctx.clone().spawn(async move {
            // one that died in the middle of a call is started again: a sentence comes late, not never
            let v = match st.voice().await {
                Ok(v) => v,
                Err(e) => return tracing::warn!("voice: {}", e.message),
            };
            let mut from = v.speak(text, voice, &ctx);
            while let Some(b) = from.recv().await {
                if tx.send(b).await.is_err() {
                    return;
                }
            }
        });
        rx
    }

    /// The load goes on by itself, as [`Self::prepare`]'s does.
    fn sample(&self, text: String, voice: &str) -> BoxFuture<'static, Result<Vec<u8>>> {
        let (slot, voice) = (self.slot.clone(), voice.to_owned());
        Box::pin(async move {
            let st = state(&slot)?;
            let (tx, rx) = oneshot::channel();
            let me = st.clone();
            st.ctx.spawn(async move {
                let here = Waiting::new(&me);
                let got = async { me.voice().await?.sample(text, &voice, &me.ctx).await }.await;
                let _ = tx.send(got);
                tokio::time::sleep(TRIES).await;
                drop(here);
                me.let_go().await;
            });
            match tokio::time::timeout(SAMPLE_WAIT, rx).await {
                Ok(got) => got.map_err(|_| WireError::unavailable("wisp's voice stopped while loading"))?,
                Err(_) => Err(WireError::unavailable("The voices are still downloading. Try again in a minute.")),
            }
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::engine::{Line, parse_line};

    #[tokio::test]
    async fn only_an_engine_another_wisp_downloaded_is_outdated() {
        let dir = std::env::temp_dir().join(format!("wisp-voice-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stamp = |v: &str| std::fs::write(dir.join(install::STAMP), v).unwrap();
        let bin = dir.join("wisp-voice");
        assert!(outdated(&dir, &bin).await, "one from before there were stamps");
        stamp("1.0.0-alpha.1");
        assert!(outdated(&dir, &bin).await);
        assert!(!outdated(&dir, std::path::Path::new("/opt/wisp/wisp-voice")).await, "not ours to replace");
        stamp(env!("CARGO_PKG_VERSION"));
        assert!(!outdated(&dir, &bin).await);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_engines_lines_are_what_a_call_hears() {
        let h = |l: &str| match parse_line(l) {
            Line::Session(id, ev) => (id, heard(ev)),
            _ => (String::new(), None),
        };
        assert_eq!(h(r#"{"id":"c","voice":true}"#), ("c".into(), Some(Heard::Voice(true))));
        assert_eq!(h(r#"{"id":"c","partial":"Why does"}"#), ("c".into(), Some(Heard::Words("Why does".into()))));
        assert_eq!(h(r#"{"id":"c","judged":0.5,"ms":60}"#), ("c".into(), Some(Heard::Judged(0.5))));
        assert_eq!(h(r#"{"id":"c","final":"x","ms":3}"#).1, None);
    }
}
