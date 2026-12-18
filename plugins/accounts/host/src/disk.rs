//! The harnesses' own disk (v1 server/harness-disk.js): wisp.accounts' `machine.harnessDisk@1`, so This Mac → Space
//! lists what each harness keeps in its own folders and Remove takes their crash dumps and stale cwd files. Each
//! harness names its folders (`Harness::folders`); the rules are in `wisp_accounts_core::disk`.
//!
//! One `du -sk` over the folders that are there, at most every 6 h, in the background at the lowest priority (`nice`:
//! v1 skipped it while the machine was short; no plugin sees that reading, and a niced `du` gives way the same). On
//! Windows, which has no `du`, a walk off the async threads (v1 had no sizes there). Files are found by name and
//! `lstat` only, never opened, never through a link.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use wisp_accounts_core::disk::{self as core, Listed, Removable};
use wisp_kernel::{BoxFuture, Ctx, Result};
use wisp_machine_api::this_mac::{Cleaned, HarnessDisk, ReclaimGroup};
use wisp_proc::ExecOpts;
use wisp_runtime_api::harness::FolderQuery;

use crate::{Slot, lock, state};

/// Where one harness's removable files are looked for.
#[derive(Debug, Clone, Default)]
struct Scan {
    id: String,
    crash: Vec<String>,
    cwd: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct Last {
    at: i64,
    list: Vec<Listed>,
    sizes: HashMap<String, u64>,
    removable: HashMap<String, Vec<Removable>>,
    home: String,
    sep: char,
}

/// `machine.harnessDisk@1` (a handle: the looks run on clones of it).
pub(crate) struct Disk(Arc<Inner>);

struct Inner {
    ctx: Ctx,
    slot: Slot,
    last: std::sync::Mutex<Option<Last>>,
    looking: AtomicBool,
}

impl Disk {
    pub(crate) fn new(ctx: Ctx, slot: Slot) -> Self {
        Self(Arc::new(Inner { ctx, slot, last: std::sync::Mutex::new(None), looking: AtomicBool::new(false) }))
    }
}

impl Inner {
    fn now(&self) -> i64 {
        crate::now(&self.ctx)
    }

    /// Measures again in the background unless a look is under way.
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
        let q = query().await;
        let (list, scans) = listed(&self.ctx, &q);
        let mut there = Vec::new();
        for (_, p) in list.iter().flat_map(|h| &h.parts) {
            if tokio::fs::symlink_metadata(p).await.is_ok() && !there.contains(p) {
                there.push(p.clone());
            }
        }
        let sizes = self.measure(there).await;
        let now = self.now();
        let removable = tokio::task::spawn_blocking(move || find(&scans, now, &[])).await.unwrap_or_default();
        let sep = sep(&q);
        *lock(&self.last) = Some(Last { at: self.now(), list, sizes, removable, home: q.home, sep });
    }

    async fn measure(&self, paths: Vec<String>) -> HashMap<String, u64> {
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
        let Ok(st) = state(&self.slot) else { return HashMap::new() };
        let mut args: Vec<String> = vec!["-n".into(), "19".into(), "du".into(), "-sk".into()];
        args.extend(paths);
        let opts = ExecOpts { timeout: Some(Duration::from_secs(300)), scope: Some(self.ctx.scope().clone()), ..ExecOpts::default() };
        // some of it unreadable: du still prints the rest, and fails
        match st.proc.exec("nice", &args, opts).await {
            Ok(r) => core::parse_du(&r.stdout_text()),
            Err(err) => {
                tracing::warn!(error = %err, "accounts: harness disk du");
                HashMap::new()
            }
        }
    }
}

impl HarnessDisk for Disk {
    fn view(&self) -> Option<ReclaimGroup> {
        let me = &self.0;
        let stale = lock(&me.last).as_ref().is_none_or(|l| me.now() - l.at > core::FRESH_MS);
        if stale && state(&me.slot).is_ok() {
            me.look_soon();
        }
        let last = lock(&me.last);
        let l = last.as_ref()?;
        let v = core::view(&l.list, &l.sizes, &l.removable, &l.home, l.sep, l.at)?;
        serde_json::to_value(v).ok().and_then(|v| serde_json::from_value(v).ok())
    }

    /// v1 `clean`: the removable files of `ids` (every harness without), found again now, then a new measure.
    fn clean(&self, ids: Option<Vec<String>>, commands: Vec<String>) -> BoxFuture<'static, Result<Cleaned>> {
        let me = self.0.clone();
        Box::pin(async move {
            let q = query().await;
            let (_, scans) = listed(&me.ctx, &q);
            let scans: Vec<Scan> = scans.into_iter().filter(|s| ids.as_ref().is_none_or(|ids| ids.contains(&s.id))).collect();
            let now = me.now();
            let out = tokio::task::spawn_blocking(move || {
                let mut out = Cleaned::default();
                for f in find(&scans, now, &commands).into_values().flatten() {
                    if std::fs::remove_file(&f.path).is_ok() {
                        out.removed += 1;
                        out.freed += f.bytes;
                    }
                }
                out
            })
            .await
            .unwrap_or_default();
            if out.removed > 0 {
                me.look_soon();
            }
            Ok(out)
        })
    }
}

/// The folders' query for this computer.
async fn query() -> FolderQuery {
    let platform = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        _ => "linux",
    };
    let home = crate::folders::user_home_now().to_string_lossy().into_owned();
    let tmps = if platform == "win32" {
        Vec::new()
    } else {
        let mut t = vec!["/tmp".to_owned()];
        let os = std::env::temp_dir().to_string_lossy().trim_end_matches('/').to_owned();
        if !os.is_empty() && !t.contains(&os) {
            t.push(os);
        }
        t
    };
    FolderQuery { uid: uid(&home).await, home, platform: platform.into(), env: std::env::vars().collect(), tmps }
}

/// The user's id: the owner of their home folder.
#[cfg(unix)]
async fn uid(home: &str) -> Option<u32> {
    use std::os::unix::fs::MetadataExt as _;
    tokio::fs::metadata(home).await.ok().map(|m| m.uid())
}
#[cfg(not(unix))]
#[allow(clippy::unused_async)] // the same signature as the unix one, which awaits the metadata
async fn uid(_home: &str) -> Option<u32> {
    None
}

fn sep(q: &FolderQuery) -> char {
    if q.platform == "win32" { '\\' } else { '/' }
}

/// Each harness's declared folders.
fn listed(ctx: &Ctx, q: &FolderQuery) -> (Vec<Listed>, Vec<Scan>) {
    let mut list = Vec::new();
    let mut scans = Vec::new();
    for h in wisp_runtime_api::harnesses(ctx) {
        let Some(f) = h.folders(q) else { continue };
        let info = h.info();
        list.push(Listed {
            id: info.id.clone(),
            name: info.name.clone(),
            parts: f.parts.into_iter().map(|p| (p.label, p.path)).collect(),
            how: f.how,
        });
        scans.push(Scan { id: info.id.clone(), crash: f.crash, cwd: f.cwd });
    }
    (list, scans)
}

/// What may go now, by harness: crash dumps over an hour old and cwd files over a day old that no command names.
/// Blocking.
fn find(scans: &[Scan], now: i64, commands: &[String]) -> HashMap<String, Vec<Removable>> {
    let mut out = HashMap::new();
    for s in scans {
        let mut files = Vec::new();
        for dir in &s.crash {
            let dir = Path::new(dir);
            let old = |at: i64| now - at >= core::CRASH_MIN_MS;
            if dir.file_name().is_some_and(|n| n == "Crashpad") {
                for part in core::CRASHPAD_PARTS {
                    let mut got = Vec::new();
                    walk(&dir.join(part), 0, &old, &mut got);
                    files.extend(got);
                }
            } else {
                walk(dir, 0, &old, &mut files);
            }
        }
        for dir in &s.cwd {
            let Ok(rd) = std::fs::read_dir(dir) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !core::is_cwd_file(&name, &s.id) || core::named(&name, commands) {
                    continue;
                }
                let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
                if m.is_file() && mtime(&m).is_some_and(|at| now - at >= core::CWD_MIN_MS) {
                    files.push(Removable { path: e.path().to_string_lossy().into_owned(), bytes: m.len() });
                }
            }
        }
        if !files.is_empty() {
            out.insert(s.id.clone(), files);
        }
    }
    out
}

/// The files under `dir` whose mtime `keep` takes, `lstat` only, never through a link; at most `WALK_MAX`.
fn walk(dir: &Path, depth: u32, keep: &dyn Fn(i64) -> bool, out: &mut Vec<Removable>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if out.len() >= core::WALK_MAX {
            return;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() && depth < core::WALK_DEPTH {
            walk(&e.path(), depth + 1, keep, out);
        } else if ft.is_file()
            && let Ok(m) = std::fs::symlink_metadata(e.path())
            && mtime(&m).is_some_and(keep)
        {
            out.push(Removable { path: e.path().to_string_lossy().into_owned(), bytes: m.len() });
        }
    }
}

fn mtime(m: &std::fs::Metadata) -> Option<i64> {
    let d = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(d.as_millis()).ok()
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fs::{self, File, FileTimes};
    use std::time::SystemTime;

    /// A folder of its own under the OS's temp folder, removed at the end.
    struct Tmp(std::path::PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("wisp-harness-disk-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn aged(path: &Path, bytes: usize, age: Duration) {
        fs::write(path, vec![0u8; bytes]).unwrap();
        let t = SystemTime::now() - age;
        File::options().write(true).open(path).unwrap().set_times(FileTimes::new().set_modified(t)).unwrap();
    }

    fn now() -> i64 {
        i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap()
    }

    /// v1 `removable`: a Crashpad's completed/pending/new dumps over an hour old (not its settings or a fresh dump), a
    /// `crashes` folder's old dumps, and `<id>-<hex>-cwd` files over a day old that no running command names.
    #[test]
    fn only_old_dumps_and_stale_unnamed_cwd_files_may_go() {
        let d = Tmp::new("find");
        let pad = d.path().join("Crashpad");
        for p in ["completed", "pending", "new", "attachments"] {
            fs::create_dir_all(pad.join(p)).unwrap();
        }
        let hour = Duration::from_secs(3600);
        aged(&pad.join("completed/a.dmp"), 10, hour * 2);
        aged(&pad.join("pending/b.dmp"), 20, hour * 2);
        aged(&pad.join("new/fresh.dmp"), 30, Duration::from_secs(60));
        aged(&pad.join("attachments/x"), 40, hour * 2);
        aged(&pad.join("settings.dat"), 50, hour * 2);
        let crashes = d.path().join("crashes");
        fs::create_dir_all(crashes.join("deep")).unwrap();
        aged(&crashes.join("deep/c.dmp"), 5, hour * 2);
        let tmp = d.path().join("tmp");
        fs::create_dir(&tmp).unwrap();
        aged(&tmp.join("claude-1a2b-cwd"), 1, hour * 30);
        aged(&tmp.join("claude-3c4d-cwd"), 1, hour * 30);
        aged(&tmp.join("claude-5e6f-cwd"), 1, hour * 2);
        aged(&tmp.join("other-1a2b-cwd"), 1, hour * 30);
        let scans = vec![Scan {
            id: "claude".into(),
            crash: vec![pad.to_string_lossy().into(), crashes.to_string_lossy().into(), d.path().join("missing").to_string_lossy().into()],
            cwd: vec![tmp.to_string_lossy().into()],
        }];
        let running = vec!["pwd -P >| /tmp/claude-3c4d-cwd".to_owned()];
        let found = find(&scans, now(), &running);
        let mut names: Vec<String> =
            found["claude"].iter().map(|f| Path::new(&f.path).file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["a.dmp", "b.dmp", "c.dmp", "claude-1a2b-cwd"]);
        assert_eq!(found["claude"].iter().map(|f| f.bytes).sum::<u64>(), 36);
    }

    /// A link in a crash folder is never followed: a dump folder linked to the home folder takes nothing from it.
    #[cfg(unix)]
    #[test]
    fn a_link_in_a_crash_folder_is_not_followed() {
        let d = Tmp::new("link");
        let elsewhere = d.path().join("keys");
        fs::create_dir(&elsewhere).unwrap();
        aged(&elsewhere.join("auth.json"), 9, Duration::from_secs(7200));
        let crashes = d.path().join("crashes");
        fs::create_dir(&crashes).unwrap();
        std::os::unix::fs::symlink(&elsewhere, crashes.join("link")).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("auth.json"), crashes.join("file-link")).unwrap();
        let scans = vec![Scan { id: "x".into(), crash: vec![crashes.to_string_lossy().into()], cwd: Vec::new() }];
        assert!(find(&scans, now(), &[]).is_empty());
    }

    #[test]
    fn the_windows_walk_sums_files_and_skips_nothing_else() {
        let d = Tmp::new("walk");
        fs::create_dir_all(d.path().join("a/b")).unwrap();
        fs::write(d.path().join("a/one"), [0u8; 100]).unwrap();
        fs::write(d.path().join("a/b/two"), [0u8; 23]).unwrap();
        assert_eq!(bytes_under(&d.path().join("a")), 123);
        assert_eq!(bytes_under(&d.path().join("missing")), 0);
    }
}
