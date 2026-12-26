//! Inside a sandbox (ADR-0203): `sandbox.keep` packs a task and its folder's work for the computer that keeps it when
//! the sandbox goes (`~/.sandbox/outgoing/<key>/{task,bundle,patch}`, read raw through `GET /api/sandbox/kept/...`),
//! and `sandbox.restore` takes a kept task back in (the part `task` a reopen uploaded with the seed).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use wisp_kernel::{Ctx, Result, WireError};
use wisp_proc::Proc;
use wisp_runtime_api::commands as rt;
use wisp_sandbox_api as api;
use wisp_sandbox_core as core;

use crate::seed::{incoming, run, tree_of};

/// `~/.sandbox/outgoing/<key>`: what a keep packed, until the computer keeping it read it.
fn outgoing(home: &Path, key: &str) -> Result<PathBuf> {
    let key = core::safe_key(key).ok_or_else(|| WireError::invalid("a kept upload's key"))?;
    Ok(home.join(".sandbox").join("outgoing").join(key))
}

/// The project a folder belongs to under `~/code` (a task in a worktree there: its project's own name).
fn project_name(home: &Path, dir: &Path) -> String {
    let code = home.join("code");
    dir.strip_prefix(&code)
        .ok()
        .and_then(|rest| rest.components().next())
        .map_or_else(|| core::name_of(&dir.to_string_lossy()), |c| core::name_of(&c.as_os_str().to_string_lossy()))
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

/// What earlier keeps packed, once there was time to read it.
async fn drop_read(home: &Path) {
    let Ok(mut dirs) = tokio::fs::read_dir(home.join(".sandbox").join("outgoing")).await else { return };
    while let Ok(Some(d)) = dirs.next_entry().await {
        let old = d.metadata().await.ok().and_then(|m| m.modified().ok()?.elapsed().ok()).is_some_and(|t| t.as_secs() > 600);
        if old {
            let _ = wisp_proc::remove_tree(&d.path()).await;
        }
    }
}

/// `sandbox.keep`: the task (`runtime.pack`, its conversation log with it), the commits of its folder no remote has,
/// and what isn't committed, each a file under `~/.sandbox/outgoing/<key>/`.
pub async fn keep(ctx: &Ctx, home: &Path, a: &api::KeepArgs) -> Result<api::Kept> {
    let call = ctx.root_call();
    let task = ctx.run::<rt::Get>(&call, rt::IdArgs { id: a.task.as_str().into() }).await?;
    let pack = ctx.run::<rt::Pack>(&call, rt::PackArgs { id: a.task.clone() }).await?;
    drop_read(home).await;
    let key = format!("keep-{}", wisp_kernel::ids::uuid7());
    let out = outgoing(home, &key)?;
    let io = |e: std::io::Error| WireError::internal(format!("~/.sandbox/outgoing: {e}"));
    tokio::fs::create_dir_all(&out).await.map_err(io)?;
    let packed = serde_json::to_vec(&pack).map_err(|e| WireError::internal(format!("the task: {e}")))?;
    tokio::fs::write(out.join("task"), packed).await.map_err(io)?;
    let dir = wisp_proc::plain_path(&task.cwd).await;
    let mut kept = api::Kept { key, name: project_name(home, &dir), ..api::Kept::default() };
    let proc = ctx.service::<Proc>()?;
    let line = |r: std::result::Result<String, String>| r.map(|x| x.trim().to_owned()).unwrap_or_default();
    kept.head = line(run(&proc, &dir, "git", &s(&["rev-parse", "--verify", "HEAD"]), None, 30).await);
    if kept.head.is_empty() {
        // no repo there (a scratch task): the task alone; its reopen starts from an empty folder
        tokio::fs::write(out.join("bundle"), b"").await.map_err(io)?;
        tokio::fs::write(out.join("patch"), b"").await.map_err(io)?;
        return Ok(kept);
    }
    kept.branch = line(run(&proc, &dir, "git", &s(&["symbolic-ref", "--quiet", "--short", "HEAD"]), None, 30).await);
    kept.origin = line(run(&proc, &dir, "git", &s(&["remote", "get-url", "origin"]), None, 30).await);
    kept.author_name = line(run(&proc, &dir, "git", &s(&["config", "user.name"]), None, 10).await);
    kept.author_email = line(run(&proc, &dir, "git", &s(&["config", "user.email"]), None, 10).await);
    let remote_refs = line(run(&proc, &dir, "git", &s(&["for-each-ref", "--count=1", "refs/remotes/origin"]), None, 30).await);
    kept.thin = !kept.origin.is_empty() && !remote_refs.is_empty();
    let bundle = out.join("bundle");
    let args = core::keep_bundle_args(&bundle.display().to_string(), &kept.branch, kept.thin);
    match run(&proc, &dir, "git", &args, None, 300).await {
        Ok(_) => {}
        // a remote has every commit: only the head goes, the origin has the rest
        Err(e) if kept.thin && core::empty_bundle(&e) => tokio::fs::write(&bundle, b"").await.map_err(io)?,
        Err(e) => return Err(WireError::internal(format!("git bundle: {e}"))),
    }
    // what isn't committed, new files too: the difference from HEAD to the folder's whole state
    let tree = tree_of(&proc, &dir).await.map_err(|e| WireError::internal(format!("the uncommitted changes: {e}")))?;
    let patch = run(&proc, &dir, "git", &s(&["diff", "--binary", "HEAD", &tree]), None, 120)
        .await
        .map_err(|e| WireError::internal(format!("the uncommitted changes: {e}")))?;
    tokio::fs::write(out.join("patch"), patch).await.map_err(io)?;
    Ok(kept)
}

/// `GET /api/sandbox/kept/:key/:part` (inside a sandbox): one part a keep packed, as it is. The last part read takes
/// the folder with it.
pub fn kept_route(inside: bool, home: PathBuf) -> wisp_kernel::http::Route {
    wisp_kernel::http::Route {
        method: "GET",
        pattern: "/sandbox/kept/:key/:part",
        permission: "sandbox:keep",
        doc: false,
        summary: "One part of a task a sandbox packed to be kept (ADR-0203)",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| {
            let home = home.clone();
            Box::pin(async move {
                if !inside {
                    return Err(WireError::forbidden("Only a sandbox packs a task to be kept (sandbox.keep)."));
                }
                let part = core::kept_part(req.param("part").unwrap_or_default()).ok_or_else(|| WireError::invalid("a kept part"))?;
                let dir = outgoing(&home, req.param("key").unwrap_or_default())?;
                let bytes =
                    tokio::fs::read(dir.join(part)).await.map_err(|_| WireError::not_found("Nothing was kept here under that key."))?;
                Ok(wisp_kernel::http::Response::Bytes {
                    status: 200,
                    content_type: "application/octet-stream".into(),
                    body: bytes,
                    headers: Vec::new(),
                })
            })
        }),
    }
}

/// `sandbox.restore`: the task uploaded under `key` (part `task`), unpacked here in `cwd` with its conversation log
/// given back to its harness; the upload goes once it's in.
pub async fn restore(ctx: &Ctx, home: &Path, a: &api::RestoreArgs) -> Result<api::Restored> {
    crate::seed::join(home, &a.key, "task", a.parts, &a.sha256).await?;
    let name = core::upload_name(&a.key, "task").ok_or_else(|| WireError::invalid("no such upload"))?;
    let at = incoming(home).join(name);
    let bytes = tokio::fs::read(&at).await.map_err(|_| WireError::not_found("No task was sent here under that key."))?;
    let pack: rt::TaskPack = serde_json::from_slice(&bytes).map_err(|e| WireError::invalid(format!("the task sent: {e}")))?;
    let args =
        rt::UnpackArgs { pack, cwd: Some(a.cwd.clone()), restore: true, moved_from: "a sandbox".into(), ..rt::UnpackArgs::default() };
    let out = ctx.run::<rt::Unpack>(&ctx.root_call(), args).await?;
    let _ = tokio::fs::remove_file(&at).await;
    Ok(api::Restored { id: out.id, resumes: out.resumes })
}
