//! On this computer (ADR-0203): a sandbox task kept here before its sandbox goes, and reopened in a new sandbox by a
//! follow-up. `sandbox.keep` there packs the task and its work; each part comes here raw (`machines.peers@1`, never a
//! 2 MB sync message) into `<plugin>/kept/<task>/`, and `runtime.unpack` writes the task here under its own id. A
//! reopen sends the parts into a new sandbox with its seed, the task with them (`sandbox.restore`), then the follow-up.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisp_kernel::services::Paths;
use wisp_kernel::{Call, Ctx, Result, WireError};
use wisp_machines_api::{Body, ChannelRequest, MachinesService};
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::model::{SessionState, TurnStatus};
use wisp_sandbox_api as api;
use wisp_sandbox_api::provider::{LastWords, RemoteState};
use wisp_sandbox_core::{self as core, Held, Owner};

/// What a keep left in `<plugin>/kept/<task>/meta.json`: how the work goes back into a new sandbox.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Meta {
    pub kept: api::Kept,
    /// the destination its sandbox ran on (empty: the grid)
    #[serde(default)]
    pub destination: String,
    pub at: i64,
}

/// Tasks whose copy here goes because a new sandbox has them now: their `session.deleted` drops no sandbox.
static REOPENED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Whether a deleted task's copy went because it reopened (its new sandbox stays); once asked, forgotten.
pub(crate) fn reopened(task: &str) -> bool {
    REOPENED.lock().unwrap_or_else(PoisonError::into_inner).remove(core::bare(task))
}

pub(crate) fn on(ctx: &Ctx) -> bool {
    ctx.setting(api::KEEP_SETTING).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn dir_of(ctx: &Ctx, task: &str) -> Result<PathBuf> {
    let id = core::safe_key(core::bare(task)).ok_or_else(|| WireError::invalid("a kept task's id"))?;
    Ok(ctx.service::<Paths>()?.plugin_dir(api::PLUGIN_ID).join("kept").join(id))
}

fn io(what: &str) -> impl Fn(std::io::Error) -> WireError + '_ {
    move |e| WireError::internal(format!("{what}: {e}"))
}

/// A part a keep packed there, read whole into `to`.
async fn fetch(peers: &Arc<dyn MachinesService>, call: &Call, machine: &str, key: &str, part: &str, to: &Path) -> Result<u64> {
    let mut req = ChannelRequest::get(format!("/sandbox/kept/{key}/{part}"));
    req.timeout_ms = Some(600_000);
    let mut resp = peers.stream(call, machine, req).await?;
    if resp.status >= 400 {
        let said = String::from_utf8_lossy(&resp.bytes(4096).await).into_owned();
        return Err(WireError::internal(format!("the sandbox didn't give its {part} ({said})")));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.body.recv().await {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > wisp_machines_api::MAX_CARRY {
            resp.cancel.cancel();
            return Err(WireError::new(
                wisp_kernel::Code::TooLarge,
                format!("the sandbox's {part} is over {} MB", wisp_machines_api::MAX_CARRY >> 20),
            ));
        }
    }
    let size = bytes.len() as u64;
    tokio::fs::write(to, bytes).await.map_err(io("the kept task's folder"))?;
    Ok(size)
}

/// Keeps the task `h` owns, here, before `h` goes: true when it's kept (or there's nothing to keep: its task was deleted
/// there). Anything failing says why, and the caller keeps the sandbox, so a task is never lost.
pub(crate) async fn keep_before_drop(ctx: &Ctx, call: &Call, h: &Held) -> Result<bool> {
    let Some(Owner::Task { task }) = h.owner.as_ref() else { return Ok(true) };
    let id = core::bare(task).to_owned();
    if id.is_empty() {
        return Ok(true);
    }
    let failed = |e: WireError| {
        WireError::new(e.code, format!("Couldn't keep this task before deleting its sandbox: {}. The sandbox is still there.", e.message))
    };
    // its task gone there (deleted on the sandbox's own wisp): nothing to keep. Asked on its own, so a not-found from
    // anything else on the way never passes for it
    match crate::make::route_up::<rt::Get>(ctx, call, &h.machine, rt::IdArgs { id: id.as_str().into() }).await {
        Ok(_) => {}
        Err(e) if e.code == wisp_kernel::Code::NotFound && e.message.contains(&id) => return Ok(true),
        Err(e) => return Err(failed(e)),
    }
    copy(ctx, call, h, &id).await.map_err(failed)?;
    land(ctx, call, &id, None).await.map_err(failed)?;
    tracing::info!(task = %id, machine = %h.machine, "sandbox: its task is kept here before the sandbox goes");
    Ok(true)
}

/// Task `id` and its work, as they are in its sandbox now, into its kept folder here, whole or not at all: an earlier
/// copy stays until this one is in. How many bytes it took.
async fn copy(ctx: &Ctx, call: &Call, h: &Held, id: &str) -> Result<u64> {
    let kept = crate::make::route_up::<api::Keep>(ctx, call, &h.machine, api::KeepArgs { task: id.to_owned() }).await?;
    let dir = dir_of(ctx, id)?;
    let new = dir.with_file_name(format!("{}.{}", core::bare(id), wisp_kernel::ids::uuid7()));
    tokio::fs::create_dir_all(&new).await.map_err(io("the kept task's folder"))?;
    let got = async {
        let peers = ctx.use_service::<wisp_machines_api::service::Peers>()?;
        let mut size = 0;
        for part in core::KEPT_PARTS {
            size += fetch(&peers, call, &h.machine, &kept.key, part, &new.join(part)).await?;
        }
        let meta = Meta { kept, destination: h.destination.clone(), at: crate::make::now(ctx) };
        let m = serde_json::to_vec_pretty(&meta).map_err(|e| WireError::internal(e.to_string()))?;
        tokio::fs::write(new.join("meta.json"), m).await.map_err(io("the kept task's folder"))?;
        let _ = wisp_proc::remove_tree(&dir).await;
        tokio::fs::rename(&new, &dir).await.map_err(io("the kept task's folder"))?;
        Ok(size)
    }
    .await;
    if got.is_err() {
        let _ = wisp_proc::remove_tree(&new).await;
    }
    got
}

async fn meta_of(dir: &Path) -> Option<Meta> {
    serde_json::from_slice(&tokio::fs::read(dir.join("meta.json")).await.ok()?).ok()
}

/// The copy in `id`'s kept folder becomes a task here, under its own id. `ended`: its sandbox was killed, so the run it
/// was in ends with what's known of that.
async fn land(ctx: &Ctx, call: &Call, id: &str, ended: Option<&LastWords>) -> Result<()> {
    let dir = dir_of(ctx, id)?;
    let meta = meta_of(&dir).await.ok_or_else(|| WireError::not_found("No copy of this task is here."))?;
    let bytes = tokio::fs::read(dir.join("task")).await.map_err(io("the kept task"))?;
    let mut pack: rt::TaskPack = serde_json::from_slice(&bytes).map_err(|e| WireError::internal(format!("the kept task: {e}")))?;
    // the conversation log stays in the kept file, for the reopen: this computer's harness never resumes it
    pack.conversation = None;
    if let Some(w) = ended {
        let log = dir.join("sandbox.log");
        if !w.log.trim().is_empty() {
            tokio::fs::write(&log, &w.log).await.map_err(io("the sandbox's log"))?;
        }
        let at = (!w.log.trim().is_empty()).then(|| log.display().to_string());
        if let Some(t) = pack.turns.iter_mut().max_by_key(|t| t.idx).filter(|t| t.status.is_live()) {
            let ago = crate::make::now(ctx).saturating_sub(meta.at) / 1000;
            t.status = TurnStatus::Error;
            t.is_error = true;
            t.ended_at = Some(meta.at);
            t.text = Some(core::killed(&w.why, ago, at.as_deref()));
            pack.session.state = SessionState::Error;
        }
    }
    let slot = json!({ "kept": { "at": meta.at, "name": meta.kept.name, "destination": meta.destination } });
    let args = rt::UnpackArgs { pack, ext: serde_json::Map::from_iter([(api::EXT.to_owned(), slot)]), ..rt::UnpackArgs::default() };
    ctx.run::<rt::Unpack>(call, args).await?;
    Ok(())
}

/// When each running task's next copy is due, by task (ADR-0257).
#[derive(Default)]
pub(crate) struct Copies(BTreeMap<String, Copied>);

struct Copied {
    /// the task as it was then: one that didn't change isn't copied again
    rev: u64,
    next: i64,
}

/// A look at each task's sandbox on the user's own destinations (the grid keeps its boxes' disks): one online is copied
/// here when it's due, one its provider says is gone leaves its task here (ADR-0257).
pub(crate) async fn look(ctx: &Ctx, seen: &mut Copies) {
    let call = ctx.root_call();
    let all = crate::make::held(ctx, &call).await;
    let mine: Vec<(&Held, String)> = all.iter().filter_map(|h| Some((h, core::copied(h)?.to_owned()))).collect();
    seen.0.retain(|id, _| mine.iter().any(|(_, m)| m == id));
    let looks = mine.into_iter().map(|(h, id)| {
        let (call, last) = (&call, seen.0.get(&id).map(|c| (c.rev, c.next)));
        async move {
            if h.state == "online" {
                // a request to a sandbox killed under it waits for minutes: the provider knows sooner
                tokio::select! {
                    r = refresh(ctx, call, h, &id, last) => return r.map(|c| (id, c)),
                    () = ended(ctx, h) => {}
                }
            }
            if let Err(e) = gone(ctx, call, h, &id).await {
                tracing::warn!(task = %id, machine = %h.machine, "sandbox: it's gone, and its task couldn't be kept: {}", e.message);
            }
            None
        }
    });
    for (id, c) in futures::future::join_all(looks).await.into_iter().flatten() {
        seen.0.insert(id, c);
    }
}

/// `h`'s task copied here, when it's due and has something new. None: nothing was copied.
async fn refresh(ctx: &Ctx, call: &Call, h: &Held, id: &str, last: Option<(u64, i64)>) -> Option<Copied> {
    if last.is_some_and(|(_, next)| crate::make::now(ctx) < next) {
        return None;
    }
    let task = crate::calls::route::<rt::Get>(ctx, call, &h.machine, rt::IdArgs { id: id.into() }).await.ok()?;
    if last.is_some_and(|(rev, _)| rev == task.rev) && task.state != SessionState::Running {
        return None;
    }
    match copy(ctx, call, h, id).await {
        Ok(size) => Some(Copied { rev: task.rev, next: crate::make::now(ctx) + core::copy_gap(size) }),
        Err(e) => {
            tracing::debug!(task = %id, machine = %h.machine, "sandbox: its task wasn't copied here this time: {}", e.message);
            None
        }
    }
}

/// Returns once `h`'s provider says it's gone, asked every [`crate::COPY_LOOK_MS`].
async fn ended(ctx: &Ctx, h: &Held) {
    let Ok(clock) = ctx.clock() else { return std::future::pending().await };
    loop {
        clock.sleep(crate::COPY_LOOK_MS).await;
        if let Ok(r) = crate::dest::resolve(ctx, &h.destination).await
            && matches!(r.provider.probe(&r.cfg, &h.remote).await, Ok(RemoteState::Gone))
        {
            return;
        }
    }
}

/// When `h`'s provider says it's gone, its task is kept here from the last copy, with why it ended and
/// its log, then what's left of it goes. With no copy it stays as it is, for its owner to see.
async fn gone(ctx: &Ctx, call: &Call, h: &Held, id: &str) -> Result<()> {
    let r = crate::dest::resolve(ctx, &h.destination).await?;
    if r.provider.probe(&r.cfg, &h.remote).await? != RemoteState::Gone || meta_of(&dir_of(ctx, id)?).await.is_none() {
        return Ok(());
    }
    let words = r.provider.last_words(&r.cfg, &h.remote).await;
    land(ctx, call, id, Some(&words)).await?;
    tracing::warn!(task = %id, machine = %h.machine, "sandbox: it ended ({}); its task is kept here", words.why);
    crate::make::drop_one(ctx, call, &h.machine, &h.sandbox).await;
    Ok(())
}

/// A sandbox went: the copy of its task goes too, unless the task lives here now.
pub(crate) async fn dropped(ctx: &Ctx, call: &Call, h: &Held) {
    let Some(id) = core::copied(h) else { return };
    let here = ctx.run::<rt::Get>(call, rt::IdArgs { id: id.into() }).await;
    if !here.is_ok_and(|t| core::is_kept(t.ext.get(api::EXT))) {
        drop_files(ctx, id).await;
    }
}

/// What a reopen sends with its seed: the kept work and the task, packed here now (its title, its state) with the
/// conversation log kept from its sandbox.
pub(crate) struct Reopen {
    pub task: rt::TaskPack,
    pub meta: Meta,
    pub dir: PathBuf,
}

/// The kept task `id` and its parts, ready to go into a new sandbox.
pub(crate) async fn reopening(ctx: &Ctx, call: &Call, id: &str) -> Result<Reopen> {
    let dir = dir_of(ctx, id)?;
    let meta = meta_of(&dir)
        .await
        .ok_or_else(|| WireError::not_found("This task's kept work isn't here any more: it can't reopen in a sandbox."))?;
    let mut task = ctx.run::<rt::Pack>(call, rt::PackArgs { id: core::bare(id).to_owned() }).await?;
    if !core::is_kept(task.session.ext.get(api::EXT)) {
        return Err(WireError::invalid("That task wasn't kept from a sandbox."));
    }
    task.session.ext.remove(api::EXT);
    let first: Option<rt::TaskPack> = tokio::fs::read(dir.join("task")).await.ok().and_then(|b| serde_json::from_slice(&b).ok());
    task.conversation = first.and_then(|p| p.conversation);
    Ok(Reopen { task, meta, dir })
}

/// One part up to a sandbox's seed route, whole, or in chunks with its SHA-256 (a destination of the user's own:
/// ADR-0192 §3.4). → (chunks, sha) for the seed's args; `(0, "")` when it went whole.
async fn upload(
    peers: &Arc<dyn MachinesService>,
    call: &Call,
    machine: &str,
    key: &str,
    part: &str,
    bytes: Vec<u8>,
    chunked: bool,
) -> Result<(u32, String)> {
    const CHUNK: usize = 8 << 20;
    let post = |path: String, b: Vec<u8>| {
        let headers = vec![("content-type".into(), "application/octet-stream".into()), ("content-length".into(), b.len().to_string())];
        ChannelRequest { method: "POST".into(), path, headers, body: Body::Bytes(b), timeout_ms: Some(600_000), passive: false }
    };
    let send = |req: ChannelRequest| async move {
        let resp = peers.stream(call, machine, req).await?;
        if resp.status >= 400 {
            let said = String::from_utf8_lossy(&resp.bytes(4096).await).into_owned();
            return Err(WireError::internal(format!("the sandbox didn't take the {part} ({said})")));
        }
        Ok(())
    };
    if !chunked || bytes.len() <= CHUNK {
        send(post(format!("/sandbox/seed/{key}/{part}"), bytes)).await?;
        return Ok((0, String::new()));
    }
    let sha = {
        use sha2::Digest as _;
        crate::dest::hex(&sha2::Sha256::digest(&bytes))
    };
    let mut n = 0u32;
    for c in bytes.chunks(CHUNK) {
        send(post(format!("/sandbox/seed/{key}/{part}/{n}"), c.to_vec())).await?;
        n += 1;
    }
    Ok((n, sha))
}

/// The kept work into a new sandbox (its seed), then the task (`sandbox.restore`): its folder there and how its
/// `.wisp/sandbox.sh` went.
pub(crate) async fn seed_and_restore(
    ctx: &Ctx,
    call: &Call,
    machine: &str,
    r: &Reopen,
    chunked: bool,
) -> Result<(String, Option<api::SetupRun>)> {
    let peers = ctx.use_service::<wisp_machines_api::service::Peers>()?;
    let key = crate::make::seed_key();
    let read = |p: &str| tokio::fs::read(r.dir.join(p));
    let k = &r.meta.kept;
    let cwd = if k.head.is_empty() {
        // a scratch task: an empty folder, as a `/sandbox` with no project
        let out =
            crate::make::route_up::<api::Seed>(ctx, call, machine, api::SeedArgs { name: "scratch".into(), ..api::SeedArgs::default() })
                .await?;
        (out.cwd, out.setup.map(|tail| api::SetupRun { ok: !out.setup_failed, tail }))
    } else {
        let bundle = read("bundle").await.map_err(io("the kept work"))?;
        let patch = read("patch").await.map_err(io("the kept work"))?;
        let (bundle_parts, bundle_sha256) = upload(&peers, call, machine, &key, "bundle", bundle, chunked).await?;
        let (patch_parts, patch_sha256) = upload(&peers, call, machine, &key, "patch", patch, chunked).await?;
        let args = api::SeedArgs {
            name: k.name.clone(),
            key: key.clone(),
            branch: k.branch.clone(),
            origin: k.origin.clone(),
            author_name: k.author_name.clone(),
            author_email: k.author_email.clone(),
            thin: k.thin,
            head: if k.thin { k.head.clone() } else { String::new() },
            bundle_parts,
            bundle_sha256,
            patch_parts,
            patch_sha256,
            ..api::SeedArgs::default()
        };
        let out = crate::make::route_up::<api::Seed>(ctx, call, machine, args).await?;
        (out.cwd, out.setup.map(|tail| api::SetupRun { ok: !out.setup_failed, tail }))
    };
    if cwd.0.is_empty() {
        return Err(WireError::internal("the sandbox took the work but didn't say where"));
    }
    let task = serde_json::to_vec(&r.task).map_err(|e| WireError::internal(format!("the task: {e}")))?;
    let (parts, sha256) = upload(&peers, call, machine, &key, "task", task, chunked).await?;
    let restored =
        crate::make::route_up::<api::Restore>(ctx, call, machine, api::RestoreArgs { key, cwd: cwd.0.clone(), parts, sha256 }).await?;
    tracing::info!(task = %restored.id, resumes = restored.resumes, "sandbox: a kept task is in its new sandbox");
    Ok(cwd)
}

/// The task's copy here goes once its new sandbox has it (its `session.deleted` drops no sandbox), its kept files too.
pub(crate) async fn forget_here(ctx: &Ctx, call: &Call, id: &str, dir: &Path) {
    let bare = core::bare(id).to_owned();
    REOPENED.lock().unwrap_or_else(PoisonError::into_inner).insert(bare.clone());
    if let Err(e) = ctx.run::<rt::Delete>(call, rt::IdArgs { id: bare.as_str().into() }).await {
        REOPENED.lock().unwrap_or_else(PoisonError::into_inner).remove(&bare);
        tracing::warn!(task = %bare, "sandbox: a reopened task's copy here stays: {}", e.message);
        return;
    }
    let _ = wisp_proc::remove_tree(dir).await;
}

/// A kept task deleted here: its kept files go with it.
pub(crate) async fn drop_files(ctx: &Ctx, id: &str) {
    if let Ok(dir) = dir_of(ctx, id) {
        let _ = wisp_proc::remove_tree(&dir).await;
    }
}

/// `runtime.summary@1`: a kept task's row says so (`sandboxKept`), so the app reopens it with its next reply.
pub(crate) struct Row;

impl wisp_runtime_api::points::SummaryField for Row {
    fn plugin(&self) -> &str {
        api::PLUGIN_ID
    }
    fn fields(
        &self,
        s: &wisp_runtime_api::model::Session,
        _last: Option<&wisp_runtime_api::model::Turn>,
        out: &mut BTreeMap<String, Value>,
    ) {
        if core::is_kept(s.ext.get(api::EXT)) {
            out.insert("sandboxKept".into(), Value::Bool(true));
        }
    }
}

/// `BeforeFollowUp`: a follow-up on a kept task reopens it in a new sandbox (the veto's `then`), from any surface.
pub(crate) fn intercept(s: &mut wisp_kernel::Setup) {
    use wisp_kernel::{FollowUp, InterceptOpts, Verdict};
    s.intercept::<wisp_runtime_api::hooks::BeforeFollowUp, _, _>(
        InterceptOpts { priority: -10, timeout_ms: 500, ..InterceptOpts::default() },
        |ctx, _call, a| async move {
            let Ok(task) = ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: a.id.clone() }).await else { return Verdict::Continue };
            if !core::is_kept(task.ext.get(api::EXT)) {
                return Verdict::Continue;
            }
            let args = json!({
                "id": format!("reopen-{}", wisp_kernel::ids::uuid7()),
                "prompt": a.text,
                "reopen": task.id.0,
                "title": task.title,
            });
            Verdict::Veto {
                code: api::REOPEN_CODE.into(),
                message: "This task's sandbox is gone: it reopens in a new sandbox, with your message as its follow-up.".into(),
                then: vec![FollowUp { cmd: "sandbox.start".into(), args }],
            }
        },
    );
}
