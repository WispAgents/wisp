//! wisp.caches (ADR-0219, option B): the caches your tools make again as a `machine.reclaim@1` pick group in This
//! computer → Space → Free up space, and `caches.clean`, which frees the ones ticked.
//!
//! Behind `caches.enabled` (off by default, D-0023): off, the group is its switch alone and nothing is measured. On,
//! one `nice -n 19 du -sk` over the caches' folders that are there, at most every 6 h and again after a Free (a walk
//! on Windows), and one process listing so a cache whose tool runs is shown busy and kept. A cache goes through its
//! tool's own command where it has to (`go clean -modcache`, `pnpm store prune`), else what's in its folders goes
//! (cargo's `CACHEDIR.TAG` stays). The home folder and anything near the root never go (`core::safe`). No file is
//! opened, and no link is followed.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use wisp_caches_api::{Clean, KIND, SETTING};
use wisp_caches_core::{self as core, Cache, Measured, Query, Via};
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup};
use wisp_machine_api::this_mac::{Freed, RECLAIM, ReclaimGroup, ReclaimSource};
use wisp_proc::{ExecOpts, Proc};

#[derive(Debug, Default)]
pub struct CachesPlugin;

struct Inner {
    ctx: Ctx,
    /// (when, the caches as measured)
    last: Mutex<Option<(i64, Vec<Measured>)>>,
    looking: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inner {
    fn now(&self) -> i64 {
        self.ctx.clock().map_or(0, |c| c.now_ms())
    }

    fn on(&self) -> bool {
        self.ctx.setting(SETTING).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    fn look_soon(self: &Arc<Self>) {
        if self.looking.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        self.ctx.spawn(async move {
            me.look().await;
            me.looking.store(false, Ordering::SeqCst);
        });
    }

    async fn look(&self) {
        let Ok(proc) = self.ctx.service::<Proc>() else { return };
        let q = query().await;
        let caches = there(&q, core::caches(&q)).await;
        let paths: Vec<String> = caches.iter().flat_map(|c| c.paths.clone()).collect();
        let sizes = measure(&self.ctx, &proc, paths).await;
        let progs = programs(&self.ctx, &proc).await;
        let list = caches.iter().filter_map(|c| core::measured(c, &sizes, &q.home, core::busy(c, &progs))).collect();
        *lock(&self.last) = Some((self.now(), list));
    }

    async fn clean(&self, ids: Vec<String>) -> Result<Freed> {
        let proc = self.ctx.service::<Proc>()?;
        let q = query().await;
        let all = there(&q, core::caches(&q)).await;
        let progs = programs(&self.ctx, &proc).await;
        let mut out = Freed::default();
        for id in ids {
            let Some(c) = all.iter().find(|c| c.id == id) else {
                out.kept.push((id, "not on this computer".into()));
                continue;
            };
            if let Some(why) = core::busy(c, &progs) {
                out.kept.push((id, why));
                continue;
            }
            let paths: Vec<String> = c.paths.iter().filter(|p| core::safe(p, &q.home)).cloned().collect();
            if paths.is_empty() {
                out.kept.push((id, "its folder is too near the home folder or the root to free".into()));
                continue;
            }
            let before: u64 = measure(&self.ctx, &proc, paths.clone()).await.values().sum();
            let err = match &c.via {
                Via::Contents => {
                    let p = paths.clone();
                    tokio::task::spawn_blocking(move || empty(&p)).await.unwrap_or_else(|e| Some(e.to_string()))
                }
                Via::Command(argv) => run(&self.ctx, &proc, argv).await,
            };
            let after: u64 = measure(&self.ctx, &proc, paths).await.values().sum();
            let freed = before.saturating_sub(after);
            if freed > 0 {
                out.removed += 1;
                out.freed += freed;
            }
            if let Some(e) = err {
                out.kept.push((id, e));
            }
        }
        Ok(out)
    }
}

/// `machine.reclaim@1`: a handle the machine page reads each tick.
struct Group(Arc<Inner>);

impl ReclaimSource for Group {
    fn group(&self) -> Option<ReclaimGroup> {
        let me = &self.0;
        if !me.on() {
            return Some(core::group(false, None).into_group(KIND));
        }
        let stale = lock(&me.last).as_ref().is_none_or(|(at, _)| me.now() - at > core::FRESH_MS);
        if stale {
            me.look_soon();
        }
        let last = lock(&me.last);
        Some(core::group(true, last.as_ref().map(|(_, l)| l.as_slice())).into_group(KIND))
    }
}

/// The query for this computer: its home, OS, env and cargo config.
async fn query() -> Query {
    let platform = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        _ => "linux",
    };
    let env: std::collections::BTreeMap<String, String> = std::env::vars().collect();
    let home = env.get("HOME").or_else(|| env.get("USERPROFILE")).filter(|h| !h.is_empty()).cloned().unwrap_or_else(|| ".".into());
    let cargo_home =
        env.get("CARGO_HOME").filter(|h| !h.is_empty()).map_or_else(|| Path::new(&home).join(".cargo"), std::path::PathBuf::from);
    let mut cargo_config = None;
    for name in ["config.toml", "config"] {
        if let Ok(t) = tokio::fs::read_to_string(cargo_home.join(name)).await {
            cargo_config = Some(t);
            break;
        }
    }
    Query { home, platform: platform.into(), env, cargo_config }
}

/// The caches with only their folders that are there (a folder, not a link), and a tagged one only with its tag.
async fn there(q: &Query, all: Vec<Cache>) -> Vec<Cache> {
    let mut out = Vec::new();
    for mut c in all {
        let mut keep = Vec::new();
        for p in &c.paths {
            let is_dir = tokio::fs::symlink_metadata(p).await.is_ok_and(|m| m.is_dir());
            let tagged = !c.tagged || tokio::fs::symlink_metadata(Path::new(p).join("CACHEDIR.TAG")).await.is_ok();
            if is_dir && tagged && core::safe(p, &q.home) && !keep.contains(p) {
                keep.push(p.clone());
            }
        }
        if !keep.is_empty() {
            c.paths = keep;
            out.push(c);
        }
    }
    out
}

/// Bytes by folder: a niced `du -sk` (a walk on Windows, which has no `du`).
async fn measure(ctx: &Ctx, proc: &Proc, paths: Vec<String>) -> HashMap<String, u64> {
    if paths.is_empty() {
        return HashMap::new();
    }
    if cfg!(windows) {
        return tokio::task::spawn_blocking(move || {
            paths.into_iter().map(|p| (bytes_under(Path::new(&p)), p)).map(|(b, p)| (p, b)).collect()
        })
        .await
        .unwrap_or_default();
    }
    let mut args: Vec<String> = vec!["-n".into(), "19".into(), "du".into(), "-sk".into()];
    args.extend(paths);
    let opts = ExecOpts { timeout: Some(Duration::from_secs(600)), scope: Some(ctx.scope().clone()), ..ExecOpts::default() };
    // some of it unreadable: du still prints the rest, and fails
    match proc.exec("nice", &args, opts).await {
        Ok(r) => core::parse_du(&r.stdout_text()),
        Err(err) => {
            tracing::warn!(error = %err, "caches: du");
            HashMap::new()
        }
    }
}

/// What's running now, by program name and command line.
async fn programs(ctx: &Ctx, proc: &Proc) -> Vec<(String, String)> {
    let (bin, args): (&str, Vec<String>) = if cfg!(windows) {
        ("tasklist", vec!["/fo".into(), "csv".into(), "/nh".into()])
    } else {
        ("ps", vec!["-axo".into(), "args=".into()])
    };
    let opts = ExecOpts { timeout: Some(Duration::from_secs(20)), scope: Some(ctx.scope().clone()), ..ExecOpts::default() };
    match proc.exec(bin, &args, opts).await {
        Ok(r) => core::programs(&r.stdout_text()),
        Err(err) => {
            tracing::warn!(error = %err, "caches: process list");
            Vec::new()
        }
    }
}

/// The tool's own command; its error's first line when it fails.
async fn run(ctx: &Ctx, proc: &Proc, argv: &[String]) -> Option<String> {
    let (bin, args) = argv.split_first()?;
    let opts = ExecOpts { timeout: Some(Duration::from_secs(1800)), scope: Some(ctx.scope().clone()), ..ExecOpts::default() };
    match proc.exec(bin, args, opts).await {
        Ok(r) if r.exit.success() && !r.timed_out => None,
        Ok(r) => {
            let err = String::from_utf8_lossy(&r.stderr).lines().find(|l| !l.trim().is_empty()).unwrap_or_default().to_owned();
            Some(format!("{} failed{}", argv.join(" "), if err.is_empty() { String::new() } else { format!(": {err}") }))
        }
        Err(e) => Some(format!("{bin} couldn't run: {e}")),
    }
}

/// Empties each folder: what's in it goes, `CACHEDIR.TAG` stays, a link goes as a link. The first error, if any. Blocking.
fn empty(paths: &[String]) -> Option<String> {
    let mut first = None;
    for p in paths {
        let Ok(rd) = std::fs::read_dir(p) else { continue };
        for e in rd.flatten() {
            if e.file_name() == "CACHEDIR.TAG" {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            let r = if ft.is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
            if let Err(err) = r {
                first.get_or_insert_with(|| format!("some of {} stayed: {err}", e.path().display()));
            }
        }
    }
    first
}

/// The bytes under `p`, links not followed (Windows, which has no `du`). Blocking.
fn bytes_under(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
    if !m.is_dir() {
        return m.len();
    }
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(ft) if ft.is_symlink() => 0,
            Ok(ft) if ft.is_dir() => bytes_under(&e.path()),
            Ok(_) => e.metadata().map_or(0, |m| m.len()),
            Err(_) => 0,
        })
        .sum()
}

impl Plugin for CachesPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let inner = Arc::new(Inner { ctx: s.ctx(), last: Mutex::new(None), looking: AtomicBool::new(false) });
        let g: Arc<dyn ReclaimSource> = Arc::new(Group(inner.clone()));
        s.contribute(&RECLAIM, g);
        s.command::<Clean, _, _>(move |_ctx, _call, a| {
            let me = inner.clone();
            async move {
                let out = me.clean(a.ids).await;
                // measure again whatever happened, so the rows show what's there now
                me.looking.store(false, Ordering::SeqCst);
                *lock(&me.last) = None;
                me.look_soon();
                out
            }
        });
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::fs;

    // only the unix tests make folders
    #[cfg(unix)]
    struct Tmp(std::path::PathBuf);
    #[cfg(unix)]
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("wisp-caches-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    #[cfg(unix)]
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn manifest_is_valid() {
        assert_eq!(CachesPlugin.manifest().id, "wisp.caches");
    }

    /// Emptying a cache takes what's in it and leaves the folder and cargo's tag; a link inside goes as a link and
    /// what it points at stays.
    #[cfg(unix)]
    #[test]
    fn emptying_keeps_the_folder_its_tag_and_whatever_a_link_points_at() {
        let d = Tmp::new("empty");
        let cache = d.0.join("target");
        fs::create_dir_all(cache.join("debug/deps")).unwrap();
        fs::write(cache.join("debug/deps/a.rlib"), [0u8; 10]).unwrap();
        fs::write(cache.join("CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55").unwrap();
        let mine = d.0.join("mine");
        fs::create_dir(&mine).unwrap();
        fs::write(mine.join("work.txt"), "keep").unwrap();
        std::os::unix::fs::symlink(&mine, cache.join("link")).unwrap();
        assert_eq!(empty(&[cache.to_string_lossy().into_owned()]), None);
        let left: Vec<String> = fs::read_dir(&cache).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["CACHEDIR.TAG"]);
        assert_eq!(fs::read_to_string(mine.join("work.txt")).unwrap(), "keep");
    }

    /// A folder that isn't there, a link where a cache should be, and a target dir without its tag are not listed.
    #[cfg(unix)]
    #[tokio::test]
    async fn only_real_folders_are_listed_and_a_target_dir_needs_its_tag() {
        let d = Tmp::new("there");
        let home = d.0.join("home");
        fs::create_dir_all(home.join(".npm/_cacache")).unwrap();
        fs::create_dir_all(home.join("t")).unwrap();
        fs::create_dir_all(d.0.join("elsewhere")).unwrap();
        fs::create_dir_all(home.join(".cargo/registry")).unwrap();
        std::os::unix::fs::symlink(d.0.join("elsewhere"), home.join(".cargo/registry/cache")).unwrap();
        let mut q = Query { home: home.to_string_lossy().into_owned(), platform: "linux".into(), ..Query::default() };
        q.env.insert("CARGO_TARGET_DIR".into(), home.join("t").to_string_lossy().into_owned());
        let ids = |v: Vec<Cache>| v.into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(there(&q, core::caches(&q)).await), ["npm"], "no tag: no target dir; a link isn't the registry");
        fs::write(home.join("t/CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55").unwrap();
        assert_eq!(ids(there(&q, core::caches(&q)).await), ["cargo-target", "npm"]);
    }
}
