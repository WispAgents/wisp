//! wisp.voice (ADR-0220): speech to text on the user's own computer, the same for every frontend and every harness.
//!
//! The speech runs in `wisp-voice` (plugins/voice/engine), a process of its own: its runtime (ONNX Runtime) and its
//! model (~200 MB in memory) never live in the wisp binary or the server. It starts on the first dictation, answers
//! every dictation after it at once, and stops after [`IDLE`] without one, so an idle wisp holds none of it.
//!
//! One dictation is an SSE stream (`GET /voice/:id`) that carries the words while the user speaks, the audio `POSTed`
//! beside it in ~100 ms pieces, and a stop. The first ever downloads the model (`loading` with its progress).

mod cloud;
mod engine;
mod install;
mod service;
mod speak;
mod tidy;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::json;
use tokio::sync::mpsc;
use wisp_kernel::http::{Response, Route, sse_frame};
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_proc::Proc;
use wisp_voice_api::{Cloud, Install, LISTEN, NoArgs, PLUGIN_ID, Status, VoiceStatus};

use cloud::wire::Service;
pub use engine::{Ev, parse_line};

/// The engine stops after this long with no dictation: an idle wisp keeps no speech model in memory.
const IDLE: Duration = Duration::from_secs(180);
/// The largest audio piece a POST may carry: 2 s (a client sends 100 ms; a slow network may bundle a few).
const MAX_AUDIO: usize = 64_000;

/// The most of a project's files whose names are known.
const MOST_FILES: usize = 50_000;

#[derive(Debug)]
pub struct VoicePlugin;

pub(crate) struct State {
    pub(crate) ctx: Ctx,
    pub(crate) proc: Proc,
    pub(crate) home: PathBuf,
    pub(crate) engine: tokio::sync::Mutex<Option<Arc<engine::Engine>>>,
    /// the model's download, 0..1, while it runs (one at a time)
    pub(crate) downloading: Mutex<Option<f64>>,
    pub(crate) fetching: tokio::sync::Mutex<()>,
    /// the voice (ADR-0242), up while there is a call
    pub(crate) voice: tokio::sync::Mutex<Option<Arc<speak::Voice>>>,
    /// the engine while a call may use it: read for every 100 ms of sound, without waiting on a start
    pub(crate) calling: Mutex<Option<Arc<engine::Engine>>>,
    /// per dictation and call, the service in the cloud that hears it too (ADR-0296)
    pub(crate) clouds: Mutex<HashMap<String, mpsc::UnboundedSender<cloud::In>>>,
    /// why a service stopped the last time, and the key it had then
    trouble: Mutex<Option<Trouble>>,
    /// calls that wait for all of it to load
    pub(crate) waiting: std::sync::atomic::AtomicUsize,
}

#[derive(PartialEq)]
pub(crate) struct Trouble {
    service: &'static str,
    key: String,
    says: String,
}

type Slot = Arc<OnceLock<Arc<State>>>;

fn state(slot: &Slot) -> Result<Arc<State>> {
    slot.get().cloned().ok_or_else(|| WireError::unavailable("wisp.voice is starting"))
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The engine's file name on this platform.
fn exe_name() -> &'static str {
    if cfg!(windows) { "wisp-voice.exe" } else { "wisp-voice" }
}

/// Where `wisp-voice` is: `WISP_VOICE_BIN`, next to wisp's own binary (a release ships it there), wisp's folder
/// (`~/.wisp/voice/bin`), then the PATH.
pub fn engine_bin(home: &Path, own_exe: Option<&Path>, env_bin: Option<&str>, path: Option<&str>) -> Option<PathBuf> {
    if let Some(b) = env_bin.filter(|b| !b.is_empty()) {
        return Some(PathBuf::from(b)).filter(|p| p.is_file());
    }
    let near = own_exe.and_then(Path::parent).map(|d| d.join(exe_name()));
    let home_bin = Some(home.join("voice").join("bin").join(exe_name()));
    let on_path = path.into_iter().flat_map(std::env::split_paths).map(|d| d.join(exe_name()));
    near.into_iter().chain(home_bin).chain(on_path).find(|p| p.is_file())
}

/// The models' folder: `~/.wisp/voice/models`.
pub fn models_dir(home: &Path) -> PathBuf {
    home.join("voice").join("models")
}

/// Whether `model` is downloaded (the engine's own check: the files land under their names only once verified).
pub fn model_ready(home: &Path, model: &engine::Model) -> bool {
    let m = models_dir(home);
    m.join("silero_vad.onnx").is_file() && m.join(model.file).is_file()
}

impl State {
    fn bin(&self) -> Option<PathBuf> {
        let exe = std::env::current_exe().ok();
        let env = std::env::var("WISP_VOICE_BIN").ok();
        let path = wisp_proc::search_path().and_then(|p| p.into_string().ok());
        engine_bin(&self.home, exe.as_deref(), env.as_deref(), path.as_deref())
    }

    /// The speech model the user picked. Beside the cloud, the best one that's already here.
    fn model(&self) -> &'static engine::Model {
        if self.service().is_some() {
            return engine::MODELS.iter().rev().find(|m| model_ready(&self.home, m)).unwrap_or(&engine::MODELS[0]);
        }
        engine::model(self.ctx.setting(engine::SETTING).as_ref())
    }

    /// The service in the cloud the user picked.
    fn service(&self) -> Option<&'static Service> {
        let on = self.ctx.setting(engine::SETTING).is_some_and(|v| v == cloud::CLOUD);
        on.then(|| Service::pick(self.ctx.setting(cloud::SETTING).as_ref()))
    }

    async fn key(&self, s: &Service) -> Option<String> {
        let key = wisp_kernel::services::reveal(&self.ctx, s.secret).await.unwrap_or_else(|e| {
            tracing::warn!("voice: {}: {}", s.secret, e.message);
            None
        });
        key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())
    }

    /// Where the engine's words of `id` go: to `out`, or through the cloud the user picked, which hears it too.
    pub(crate) async fn with_cloud(self: &Arc<Self>, id: &str, out: mpsc::Sender<Ev>, call: bool) -> mpsc::Sender<Ev> {
        let Some(service) = self.service() else { return out };
        let Some(key) = self.key(service).await else {
            self.fell_back(&out, service, String::new(), &format!("{} needs your key, in Settings", service.name));
            return out;
        };
        let net = match wisp_kernel::services::net(&self.ctx) {
            Ok(net) => net,
            Err(e) => {
                tracing::warn!("voice: {}", e.message);
                return out;
            }
        };
        let at = std::env::var("WISP_VOICE_CLOUD_URL").ok();
        let access = cloud::Access { net, service, key: key.clone(), url: service.url(call, at.as_deref()) };
        let (tx, here) = mpsc::channel(256);
        let (me, out2) = (self.clone(), out.clone());
        let to = cloud::beside(&self.ctx, access, call, here, out, move |why| match why {
            Some(why) => me.fell_back(&out2, service, key.clone(), &cloud::trouble(service, &why)),
            None => *lock(&me.trouble) = None,
        });
        let mut clouds = lock(&self.clouds);
        clouds.retain(|_, c| !c.is_closed());
        clouds.insert(id.to_owned(), to);
        tx
    }

    /// This computer hears the user instead: said once, not at each dictation.
    fn fell_back(&self, out: &mpsc::Sender<Ev>, s: &Service, key: String, says: &str) {
        let now = Some(Trouble { service: s.id, key, says: says.to_owned() });
        let mut t = lock(&self.trouble);
        if *t != now {
            tracing::warn!("voice: {says}");
            let _ = out.try_send(Ev::Note(format!("{says}. This computer heard you instead")));
            *t = now;
        }
    }

    pub(crate) fn to_cloud(&self, id: &str, m: impl FnOnce() -> cloud::In) {
        if let Some(c) = lock(&self.clouds).get(id) {
            let _ = c.send(m());
        }
    }

    async fn cloud(&self) -> Option<Cloud> {
        let s = self.service()?;
        let key = self.key(s).await;
        let trouble = lock(&self.trouble).as_ref().filter(|t| t.service == s.id && key.as_ref() == Some(&t.key)).map(|t| t.says.clone());
        Some(Cloud { name: s.name.to_owned(), secret: s.secret.to_owned(), key: key.is_some(), trouble })
    }

    async fn status(&self) -> VoiceStatus {
        let cloud = self.cloud().await;
        let running = self.engine.lock().await.as_ref().is_some_and(|e| e.running());
        VoiceStatus {
            engine: self.bin().is_some(),
            model: model_ready(&self.home, self.model()),
            running,
            downloading: *lock(&self.downloading),
            cloud,
        }
    }

    /// Downloads the model when it's missing (`wisp-voice fetch`), its progress to `progress`.
    async fn fetch(&self, model: &'static engine::Model, progress: Option<&mpsc::Sender<Ev>>) -> Result<()> {
        self.ensure_bin(progress).await?;
        // an engine an older wisp downloaded may not know this model
        self.current_engine().await?;
        let bin = self.bin().ok_or_else(no_engine)?;
        let _one = self.fetching.lock().await;
        if model_ready(&self.home, model) {
            return Ok(());
        }
        *lock(&self.downloading) = Some(0.0);
        let r = engine::fetch(&self.proc, &self.ctx, &bin, "fetch", &models_dir(&self.home), model, |p| {
            *lock(&self.downloading) = Some(p);
            if let Some(tx) = progress {
                let _ = tx.try_send(Ev::Loading(p));
            }
        })
        .await;
        *lock(&self.downloading) = None;
        r
    }

    /// The engine, downloaded from wisp's release into `~/.wisp/voice/bin` when it isn't on this computer.
    async fn ensure_bin(&self, progress: Option<&mpsc::Sender<Ev>>) -> Result<PathBuf> {
        if let Some(b) = self.bin() {
            return Ok(b);
        }
        let _one = self.fetching.lock().await;
        if let Some(b) = self.bin() {
            return Ok(b);
        }
        if let Some(tx) = progress {
            let _ = tx.try_send(Ev::Loading(0.0));
        }
        *lock(&self.downloading) = Some(0.0);
        let r = install::install(&self.ctx, &self.proc, &self.home.join("voice").join("bin")).await;
        *lock(&self.downloading) = None;
        r?;
        self.bin().ok_or_else(no_engine)
    }

    /// The running engine, or a fresh one (the engine and its model downloaded first when they're missing).
    async fn engine(self: &Arc<Self>, progress: &mpsc::Sender<Ev>) -> Result<Arc<engine::Engine>> {
        self.ensure_bin(Some(progress)).await?;
        let model = self.model();
        if !model_ready(&self.home, model) {
            self.fetch(model, Some(progress)).await?;
        }
        let mut slot = self.engine.lock().await;
        // another model was picked: it's loaded once nobody talks to this one
        let old = slot.take_if(|e| e.model != model && e.free());
        if let Some(e) = old {
            e.stop().await;
        }
        if let Some(e) = slot.as_ref().filter(|e| e.running()) {
            // under the slot's lock: the idle stop, which takes it too, sees this use
            e.touch();
            return Ok(e.clone());
        }
        let _ = progress.try_send(Ev::Loading(1.0));
        let bin = self.bin().ok_or_else(no_engine)?;
        let e = engine::Engine::start(&self.proc, &self.ctx, &bin, &models_dir(&self.home), model).await?;
        *slot = Some(e.clone());
        drop(slot);
        // the idle stop: checked each minute, so the engine goes between IDLE and IDLE + 1 min after its last use
        let me = self.clone();
        let mine = e.clone();
        self.ctx.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                if !mine.running() {
                    return;
                }
                mine.reap();
                if mine.idle_for() >= IDLE {
                    let mut slot = me.engine.lock().await;
                    // again under the lock: a dictation may have taken it meanwhile
                    if mine.idle_for() < IDLE {
                        continue;
                    }
                    if slot.as_ref().is_some_and(|x| Arc::ptr_eq(x, &mine)) {
                        *slot = None;
                    }
                    drop(slot);
                    mine.stop().await;
                    // nobody is dictating: the time to replace an engine an older wisp left
                    if let Err(e) = me.current_engine().await {
                        tracing::warn!("voice: {}", e.message);
                    }
                    return;
                }
            }
        });
        Ok(e)
    }
}

fn no_engine() -> WireError {
    WireError::unavailable("wisp's voice engine (wisp-voice) isn't on this computer")
}

/// A dictation's id: the client's own (a uuid), kept short and plain so it can't break the engine's line protocol.
fn session_id(raw: &str) -> Result<String> {
    if raw.is_empty() || raw.len() > 64 || !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(WireError::invalid("a dictation's id is 1 to 64 letters, digits, - or _"));
    }
    Ok(raw.to_owned())
}

/// One SSE frame for an engine event.
pub fn frame(ev: &Ev) -> Vec<u8> {
    match ev {
        Ev::Loading(p) => sse_frame(Some("loading"), &json!({ "progress": p }).to_string()),
        Ev::Ready => sse_frame(Some("ready"), "{}"),
        Ev::Partial(t, None) => sse_frame(Some("partial"), &json!({ "text": t }).to_string()),
        Ev::Partial(t, Some(n)) => sse_frame(Some("partial"), &json!({ "text": t, "settled": n }).to_string()),
        Ev::Final(t, ms) => sse_frame(Some("final"), &json!({ "text": t, "ms": ms }).to_string()),
        // a call's, never on a dictation's stream
        Ev::Voice(_) | Ev::Judged(_) | Ev::Next => Vec::new(),
        Ev::Note(t) => sse_frame(Some("note"), &json!({ "text": t }).to_string()),
        Ev::Error(m) => sse_frame(Some("error"), &json!({ "message": m }).to_string()),
    }
}

/// The names of the files in `cwd`'s repo, as far as the user may read it. None: the words stay as heard.
async fn file_names(ctx: &Ctx, call: &wisp_kernel::Call, cwd: &str) -> Option<tidy::Names> {
    let git = ctx.use_service::<wisp_git_api::GitServiceV1>().ok()?;
    let repo = git.repo(call, ctx.scope(), cwd).await.ok()?;
    let files = repo.files(call, MOST_FILES).await.ok()?;
    Some(tidy::Names::new(files.iter().map(String::as_str)))
}

/// `GET /voice/:id`: a dictation's words, as they come. `?cwd=`: the project they're about, for its file names.
fn words_route(slot: &Slot) -> Route {
    let sl = slot.clone();
    Route {
        method: "GET",
        pattern: "/voice/:id",
        permission: LISTEN,
        doc: true,
        summary: "Start a dictation: its words as an event stream (loading, ready, partial, note, final, error) while its audio is POSTed",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, call, req| {
            let sl = sl.clone();
            Box::pin(async move {
                let st = state(&sl)?;
                let id = session_id(req.param("id").unwrap_or_default())?;
                let names = Arc::new(OnceLock::new());
                if let Some(cwd) = req.query("cwd").filter(|c| !c.is_empty()) {
                    let (ctx, call, cwd, names) = (st.ctx.clone(), call.clone(), cwd.to_owned(), names.clone());
                    st.ctx.spawn(async move {
                        if let Some(n) = file_names(&ctx, &call, &cwd).await {
                            let _ = names.set(n);
                        }
                    });
                }
                let (out, resp) = Response::sse();
                let (tx, mut rx) = mpsc::channel::<Ev>(256);
                // the engine (and the model, the first time) in a task of its own, so the stream already carries
                // the download's progress, then the words
                let (st2, id2) = (st.clone(), id.clone());
                st.ctx.spawn(async move {
                    match st2.engine(&tx).await {
                        Ok(e) => {
                            let tx = st2.with_cloud(&id2, tx, false).await;
                            e.open(&id2, tx);
                        }
                        Err(e) => {
                            let _ = tx.send(Ev::Error(e.message)).await;
                        }
                    }
                });
                let st3 = st.clone();
                st.ctx.spawn(async move {
                    // ends once every sender is gone: the dictation's `final`, an error, or the engine stopping
                    let none = tidy::Names::default();
                    let typed = |t: &str| tidy::tidy(t, names.get().unwrap_or(&none));
                    while let Some(ev) = rx.recv().await {
                        let ev = match ev {
                            Ev::Partial(t, n) => {
                                let shown = typed(&t);
                                let n = n.map(|n| tidy::settled(&t, n, &shown, names.get().unwrap_or(&none)));
                                Ev::Partial(shown, n)
                            }
                            Ev::Final(t, ms) => Ev::Final(typed(&t), ms),
                            ev => ev,
                        };
                        let last = matches!(ev, Ev::Final(..) | Ev::Error(_));
                        if out.send(frame(&ev)).await.is_err() {
                            // the client went: the dictation is dropped
                            if let Some(e) = st3.engine.lock().await.clone() {
                                e.drop_session(&id);
                            }
                            return;
                        }
                        if last {
                            return;
                        }
                    }
                });
                Ok(resp)
            })
        }),
    }
}

fn routes(s: &mut Setup, slot: &Slot) {
    s.route(words_route(slot));
    let sl = slot.clone();
    s.route(Route {
        method: "POST",
        pattern: "/voice/:id/audio",
        permission: LISTEN,
        doc: true,
        summary: "A dictation's audio: raw 16 kHz mono signed 16-bit little endian, about 100 ms a request",
        raw: false,
        max_body: Some(MAX_AUDIO),
        handler: Arc::new(move |_ctx, _call, req| {
            let sl = sl.clone();
            Box::pin(async move {
                let st = state(&sl)?;
                let id = session_id(req.param("id").unwrap_or_default())?;
                st.to_cloud(&id, || cloud::In::Audio(req.body.clone()));
                let eng = st.engine.lock().await.clone();
                let ok = eng.is_some_and(|e| e.audio(&id, &req.body));
                // before `ready`, or after the stop: nothing to hear it (the client waits for `ready`)
                Response::ok(json!({ "ok": ok }))
            })
        }),
    });
    let sl = slot.clone();
    s.route(Route {
        method: "POST",
        pattern: "/voice/:id/stop",
        permission: LISTEN,
        doc: true,
        summary: "The user stopped a dictation: its last words come as `final` on its stream",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| {
            let sl = sl.clone();
            Box::pin(async move {
                let st = state(&sl)?;
                let id = session_id(req.param("id").unwrap_or_default())?;
                st.to_cloud(&id, || cloud::In::End);
                let eng = st.engine.lock().await.clone();
                Response::ok(json!({ "ok": eng.is_some_and(|e| e.end(&id)) }))
            })
        }),
    });
    let sl = slot.clone();
    s.route(Route {
        method: "DELETE",
        pattern: "/voice/:id",
        permission: LISTEN,
        doc: true,
        summary: "Drop a dictation: nothing more is heard or said about it",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| {
            let sl = sl.clone();
            Box::pin(async move {
                let st = state(&sl)?;
                let id = session_id(req.param("id").unwrap_or_default())?;
                if let Some(e) = st.engine.lock().await.clone() {
                    e.drop_session(&id);
                }
                Response::ok(json!({ "ok": true }))
            })
        }),
    });
}

impl Plugin for VoicePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let slot: Slot = Arc::new(OnceLock::new());
        let sl = slot.clone();
        s.command::<Status, _, _>(move |_ctx, _call, _a: NoArgs| {
            let sl = sl.clone();
            async move { Ok(state(&sl)?.status().await) }
        });
        let sl = slot.clone();
        s.command::<Install, _, _>(move |_ctx, _call, _a: NoArgs| {
            let sl = sl.clone();
            async move {
                let st = state(&sl)?;
                st.fetch(st.model(), None).await?;
                Ok(st.status().await)
            }
        });
        routes(s, &slot);
        s.provide::<wisp_voice_api::VoiceServiceV1>(Arc::new(service::Calls::new(slot.clone())));
        s.on_start(move |ctx| async move {
            let proc = ctx.service::<Proc>()?.as_ref().clone();
            let home = ctx
                .service::<wisp_kernel::services::Paths>()
                .map(|p| p.home().to_owned())
                .map_err(|_| WireError::unavailable("no wisp home"))?;
            let _ = slot.set(Arc::new(State {
                ctx: ctx.clone(),
                proc,
                home,
                engine: tokio::sync::Mutex::new(None),
                downloading: Mutex::new(None),
                fetching: tokio::sync::Mutex::new(()),
                voice: tokio::sync::Mutex::new(None),
                calling: Mutex::new(None),
                clouds: Mutex::default(),
                trouble: Mutex::new(None),
                waiting: std::sync::atomic::AtomicUsize::new(0),
            }));
            Ok(())
        });
        let _ = PLUGIN_ID;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        if let Err(e) = Manifest::parse(include_str!("../wisp-plugin.json")) {
            panic!("{}", e.message);
        }
        assert_eq!(VoicePlugin.manifest().id, PLUGIN_ID);
    }

    #[test]
    fn a_dictation_id_cant_break_the_engines_line_protocol() {
        assert!(session_id("a1b2-c3_d4").is_ok());
        for bad in ["", "a b", "a\nS x", "../x", &"x".repeat(65)] {
            assert!(session_id(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_engine_is_found_where_a_release_puts_it_then_wisps_folder_then_the_path() {
        let tmp = std::env::temp_dir().join(format!("wisp-voice-bin-{}", std::process::id()));
        let (rel, home, path) = (tmp.join("rel"), tmp.join("home"), tmp.join("path"));
        for d in [&rel, &home.join("voice").join("bin"), &path] {
            std::fs::create_dir_all(d).unwrap();
        }
        let own = rel.join("wisp");
        let p = path.to_string_lossy().into_owned();
        assert_eq!(engine_bin(&home, Some(&own), None, Some(&p)), None, "nowhere yet");
        std::fs::write(path.join(exe_name()), b"").unwrap();
        assert_eq!(engine_bin(&home, Some(&own), None, Some(&p)), Some(path.join(exe_name())));
        std::fs::write(home.join("voice").join("bin").join(exe_name()), b"").unwrap();
        assert_eq!(engine_bin(&home, Some(&own), None, Some(&p)), Some(home.join("voice").join("bin").join(exe_name())));
        std::fs::write(rel.join(exe_name()), b"").unwrap();
        assert_eq!(engine_bin(&home, Some(&own), None, Some(&p)), Some(rel.join(exe_name())));
        let set = tmp.join("set");
        std::fs::write(&set, b"").unwrap();
        assert_eq!(engine_bin(&home, Some(&own), Some(&set.to_string_lossy()), Some(&p)), Some(set.clone()));
        assert_eq!(engine_bin(&home, Some(&own), Some("/nope/wisp-voice"), Some(&p)), None, "a set path that's missing is missing");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn each_event_is_one_sse_frame_with_its_name() {
        let f = String::from_utf8(frame(&Ev::Partial("Fix the \"login\"".into(), None))).unwrap();
        assert!(f.starts_with("event: partial\n"), "{f}");
        assert!(f.contains(r#"{"text":"Fix the \"login\""}"#), "{f}");
        let f = String::from_utf8(frame(&Ev::Partial("Fix the".into(), Some(1)))).unwrap();
        assert!(f.contains(r#""settled":1"#), "{f}");
        let f = String::from_utf8(frame(&Ev::Final("ok".into(), 3))).unwrap();
        assert!(f.contains(r#""ms":3"#) && f.starts_with("event: final\n"), "{f}");
    }
}
