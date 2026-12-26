//! Settings → Worktrees and the hourly sweep (v1 services/worktrees.js): looks (git status only in a
//! folder that moved, du at most every 6 h), the view, Clean up now, and the sweep that prunes every repo
//! tasks know and removes what wisp-worktrees-core's policy picks. Removals re-check right before.
//!
//! size-ok: the pane, Clean up now and the sweep share one look cache and one per-repo lock

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use tokio::sync::{Mutex, Semaphore};
use wisp_kernel::Call;
use wisp_proc::ExecOpts;
use wisp_worktrees_api::{
    CleanArgs, CleanOut, CleanedRecord, Disk, ItemRow, LeftoverRow, Progress, RemoveOpts, Standing, SweepOut, Worktree, WorktreesView,
};
use wisp_worktrees_core::build;
use wisp_worktrees_core::sweep::{self, DiskLimits, Policy, TaskSnap, TreeSnap};

use crate::engine::Engine;
use crate::error::{Result, WtError};
use crate::fsx;
use crate::ports::{Port, TaskInfo};

#[derive(Debug, Clone, Copy)]
struct Look {
    only: Option<u32>,
    touched: i64,
    used: i64,
}

#[derive(Debug, Default)]
struct Seen {
    at: i64,
    trees: HashMap<String, Look>,
    sizes: HashMap<String, u64>,
    /// each worktree's build output (path, bytes), from the same du (ADR-0144)
    builds: build::Builds,
    sized: i64,
    leftovers: Vec<String>,
    disk: Option<Disk>,
    /// when `disk` was read (ms; 0: never)
    disk_at: i64,
    /// a folder came or went since the last du
    changed: bool,
}

enum Job {
    Task(String, bool),
    Leftover(String),
    /// a worktree's build output (its path): the folder stays
    Build(String),
}

impl Job {
    /// The key a pane knows the job by (`Progress`): what Clean up was given.
    fn key(&self) -> &str {
        match self {
            Job::Task(id, _) => id,
            Job::Leftover(name) => name,
            Job::Build(path) => path,
        }
    }
}

pub struct Cleanup {
    pub engine: Arc<Engine>,
    pub port: Arc<dyn Port>,
    /// the call background work speaks as (the plugin's own root call)
    pub call: Call,
    seen: Mutex<Seen>,
    queue: Mutex<VecDeque<Job>>,
    cleaning: std::sync::Mutex<Option<Progress>>,
    scanning: Mutex<()>,
    /// a `du` under way (it runs beside the looks, never inside one)
    sizing: Mutex<()>,
    /// the folders tasks were asked about, by path (`folder.rs`), and the one measured now
    pub(crate) folders: std::sync::Mutex<HashMap<String, crate::folder::Measured>>,
    pub(crate) measuring: Mutex<()>,
    /// the longest a look runs (`sweep::LOOK_MAX_MS`; a test's shorter)
    look_max: std::sync::atomic::AtomicU64,
    /// a look started or ended, or a clean-up moved: the pane's rows are republished (`pane::publish`)
    pub changed: tokio::sync::Notify,
    /// a clean-up that ended and wasn't told yet: the publish loop emits it (`worktrees.cleaned`), and This computer
    /// samples again at once instead of showing the folders for up to a minute
    cleaned: std::sync::Mutex<Option<CleanedRecord>>,
}

impl std::fmt::Debug for Cleanup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cleanup").finish_non_exhaustive()
    }
}

fn dir_of(e: &Engine) -> String {
    format!("{}/worktrees", e.home.trim_end_matches('/'))
}

/// A worktree's build output in bytes (0: none found).
fn build_bytes(b: &build::Builds, tree: &str) -> u64 {
    b.get(&build::key(tree)).map_or(0, |v| v.iter().map(|(_, n)| n).sum())
}

/// A task's folders that are wisp's (foreign ones are never counted or touched).
fn own_trees<'a>(e: &Engine, t: &'a TaskInfo) -> Vec<&'a Worktree> {
    t.trees.iter().map(|x| &x.worktree).filter(|w| !w.path.is_empty() && !e.foreign(w)).collect()
}

impl Cleanup {
    pub fn new(engine: Arc<Engine>, port: Arc<dyn Port>, call: Call) -> Arc<Self> {
        let seen = Seen { changed: true, ..Seen::default() };
        engine.watch(port.clone());
        Arc::new(Self {
            engine,
            port,
            call,
            seen: Mutex::new(seen),
            queue: Mutex::new(VecDeque::new()),
            cleaning: std::sync::Mutex::new(None),
            scanning: Mutex::new(()),
            sizing: Mutex::new(()),
            folders: std::sync::Mutex::default(),
            measuring: Mutex::new(()),
            look_max: sweep::LOOK_MAX_MS.into(),
            changed: tokio::sync::Notify::new(),
            cleaned: std::sync::Mutex::new(None),
        })
    }

    /// The longest a look may run from now on (a test's).
    pub fn set_look_max(&self, ms: u64) {
        self.look_max.store(ms, std::sync::atomic::Ordering::Relaxed);
    }

    /// The clean-up that ended since the last ask, once.
    pub fn take_cleaned(&self) -> Option<CleanedRecord> {
        self.cleaned.lock().ok().and_then(|mut c| c.take())
    }

    fn cleaning(&self) -> Option<Progress> {
        self.cleaning.lock().ok().and_then(|c| c.clone())
    }

    /// The clean-up under way, as `worktrees.cleaning` tells it.
    pub fn progress(&self) -> Option<Progress> {
        self.cleaning()
    }

    /// Changes the clean-up under way (none: nothing) and tells the pane.
    fn step(&self, f: impl FnOnce(&mut Progress)) {
        if let Ok(mut c) = self.cleaning.lock()
            && let Some(p) = c.as_mut()
        {
            f(p);
        }
        self.changed.notify_one();
    }

    fn set_cleaning(&self, v: Option<Progress>) {
        if v.is_none() {
            self.forget_folders();
        }
        if let Ok(mut c) = self.cleaning.lock() {
            *c = v;
        }
        self.changed.notify_one();
    }

    /// A new folder: sizes are stale.
    pub async fn added(&self) {
        self.seen.lock().await.changed = true;
    }

    /// `du` of wisp's worktrees in a task of its own (one at a time; stopped with the plugin): the sizes land when it ends,
    /// and the pane is told.
    fn size_all(self: &Arc<Self>, dir: String, now: i64) -> tokio::task::JoinHandle<()> {
        let me = self.clone();
        let owner = self.engine.owner.clone();
        tokio::spawn(async move {
            let Ok(_one) = me.sizing.try_lock() else { return };
            tokio::select! {
                () = owner.cancelled() => {}
                z = me.du(&dir) => {
                    if let Some((z, b)) = z {
                        let mut s = me.seen.lock().await;
                        s.sizes = z;
                        s.builds = b;
                        s.sized = now;
                        s.changed = false;
                    }
                    me.changed.notify_one();
                }
            }
        })
    }

    /// Each worktree's size and its build output, in one `du` a few levels deep (it reads every file either way).
    async fn du(&self, dir: &str) -> Option<(HashMap<String, u64>, build::Builds)> {
        let out = self.du_out(dir, build::DEPTH, std::time::Duration::from_secs(120)).await?;
        Some(build::parse_du(&out, dir))
    }

    /// What `du` says of `dir`, `depth` levels deep.
    pub(crate) async fn du_out(&self, dir: &str, depth: u32, max: std::time::Duration) -> Option<String> {
        // Windows has no `du`: the same answer from a walk, off the async threads
        if cfg!(windows) {
            let d = dir.to_owned();
            return tokio::task::spawn_blocking(move || crate::du_walk::walk(&d, depth)).await.ok();
        }
        let r = self
            .engine
            .proc
            .exec("du", &["-k".into(), "-d".into(), depth.to_string(), dir.into()], ExecOpts { timeout: Some(max), ..ExecOpts::default() })
            .await
            .ok()?;
        Some(r.stdout_text())
    }

    /// The free and total of the disk `dir` is on: read on the nearest folder that's there (a fresh home has no
    /// worktrees folder yet, and `df` of a missing path answers nothing: audit C3).
    async fn disk(&self, dir: &str) -> Option<Disk> {
        let mut at = std::path::PathBuf::from(dir);
        while !fsx::exists(&at).await {
            if !at.pop() {
                return None;
            }
        }
        let r = self
            .engine
            .proc
            .exec(
                "df",
                &["-Pk".into(), at.to_string_lossy().into_owned()],
                ExecOpts { timeout: Some(std::time::Duration::from_secs(10)), ..ExecOpts::default() },
            )
            .await
            .ok()?;
        sweep::parse_df(&r.stdout_text())
    }

    /// One look; a look already under way is joined, not repeated. It ends within `look_max` (audit B #18: a look that
    /// never ended kept the pane on "still looking…" 40+ minutes): one that runs past it keeps what the last look had.
    pub async fn scan(self: &Arc<Self>) {
        let Ok(one) = self.scanning.try_lock() else {
            let _wait = self.scanning.lock().await;
            return;
        };
        // the pane says it's looking, with the worktrees known now, from the start of the look (audit B #18: it showed
        // the last look's 13 of 41 for minutes, and no sign of looking, until the look ended)
        self.changed.notify_one();
        let max = std::time::Duration::from_millis(self.look_max.load(std::sync::atomic::Ordering::Relaxed));
        if tokio::time::timeout(max, self.look()).await.is_err() {
            tracing::warn!(after_ms = max.as_millis(), "worktrees: a look ran too long; it ends with what the last one had");
            let mut s = self.seen.lock().await;
            s.at = self.engine.clock.now_ms().max(1);
        }
        // the look is over before the pane is told: the rows republished now say it isn't looking (told while the look
        // still held its turn, they said it was, and nothing told the pane again)
        drop(one);
        self.changed.notify_one();
    }

    async fn look(self: &Arc<Self>) {
        let now = self.engine.clock.now_ms();
        let dir = dir_of(&self.engine);
        // a folder with no size yet (a leftover that came since the last du) makes one due too: else it showed no size and
        // no build output for up to 6 h, the hours a disk fills in
        let here = fsx::entries(&dir).await;
        let new_folder = {
            let s = self.seen.lock().await;
            here.iter().any(|(n, d)| *d && !s.sizes.contains_key(&build::key(&fsx::join(&dir, n))))
        };
        let (prev_trees, sized, changed) = {
            let s = self.seen.lock().await;
            (s.trees.clone(), s.sized, s.changed || new_folder)
        };
        // the sizes on their own (audit E6: `du` over ~60 worktrees, given 120 s, came before every other part of a look
        // cut at 90 s, so no look ever ended): they land when du does; the look waits for them at most half its time
        let sizing = sweep::du_due(changed, sized, now, self.port.machine_short()).then(|| self.size_all(dir.clone(), now));
        let wait = std::time::Duration::from_millis(self.look_max.load(std::sync::atomic::Ordering::Relaxed) / 2);
        let disk = self.disk(&dir).await;
        let tasks = self.port.tasks().await;
        let known: HashSet<String> = tasks.iter().flat_map(|t| own_trees(&self.engine, t)).map(|w| w.path.clone()).collect();
        let leftovers: Vec<String> =
            fsx::entries(&dir).await.into_iter().filter(|(n, d)| *d && !known.contains(&fsx::join(&dir, n))).map(|(n, _)| n).collect();
        let mut all: Vec<(Worktree, i64)> =
            tasks.iter().flat_map(|t| own_trees(&self.engine, t).into_iter().map(|w| (w.clone(), t.updated_at))).collect();
        for name in &leftovers {
            let path = fsx::join(&dir, name);
            all.push((self.leftover(&path).await, 0));
        }
        let found = self.look_all(all, &prev_trees).await;
        // the sizes, when du ends soon after the rest (its own task keeps going past this, and writes them then)
        if let Some(h) = sizing {
            let _ = tokio::time::timeout(wait, h).await;
        }
        let mut s = self.seen.lock().await;
        s.trees = found;
        s.leftovers = leftovers;
        if disk.is_some() {
            s.disk_at = self.engine.clock.now_ms().max(1);
        }
        s.disk = disk.or(s.disk);
        s.at = self.engine.clock.now_ms().max(1);
    }

    async fn look_all(&self, all: Vec<(Worktree, i64)>, prev: &HashMap<String, Look>) -> HashMap<String, Look> {
        let gate = Arc::new(Semaphore::new(sweep::LOOKS));
        let mut set = tokio::task::JoinSet::new();
        for (wt, used) in all {
            let Some(touched) = fsx::mtime_ms(&wt.path).await else {
                continue;
            };
            let was = prev.get(&wt.path).map(|l| (l.only, l.touched, l.used));
            if !sweep::needs_look(was, touched, used) {
                if let Some(l) = prev.get(&wt.path) {
                    set.spawn(std::future::ready((wt.path, *l)));
                }
                continue;
            }
            let (e, call, gate) = (self.engine.clone(), self.call.clone(), gate.clone());
            set.spawn(async move {
                let _p = gate.acquire_owned().await;
                let only = e.folder_only(&call, &wt).await.ok();
                (wt.path, Look { only, touched, used })
            });
        }
        let mut out = HashMap::new();
        while let Some(r) = set.join_next().await {
            if let Ok((p, l)) = r {
                out.insert(p, l);
            }
        }
        out
    }

    /// A folder no task knows: git says which repo it belongs to. Without one, only the folder goes.
    async fn leftover(&self, path: &str) -> Worktree {
        let dot = fsx::read_opt(fsx::join(path, ".git")).await;
        let root = dot.as_deref().and_then(wisp_worktrees_core::removal::leftover_root).unwrap_or_else(|| path.to_owned());
        Worktree { path: path.to_owned(), cwd: path.to_owned(), root, ..Worktree::default() }
    }

    /// A folder whose `.git` is a folder: a full clone someone put in wisp's worktrees folder, never a leftover to remove.
    async fn a_clone(path: &str) -> bool {
        tokio::fs::metadata(fsx::join(path, ".git")).await.is_ok_and(|m| m.is_dir())
    }

    async fn snaps(&self, tasks: &[TaskInfo]) -> Vec<TaskSnap> {
        // the folders working tasks are in: a task sharing one (a recurring run's kept folder) is in use too, whatever
        // its own state says, so no plan picks it
        let mut working = HashSet::new();
        for t in tasks.iter().filter(|t| t.busy) {
            for w in own_trees(&self.engine, t) {
                working.insert(fsx::norm(&w.path).await);
            }
        }
        let s = self.seen.lock().await;
        let mut out = Vec::with_capacity(tasks.len());
        for t in tasks {
            let mut shared = false;
            if !t.busy && !working.is_empty() {
                for w in own_trees(&self.engine, t) {
                    shared |= working.contains(&fsx::norm(&w.path).await);
                }
            }
            let mut trees = Vec::new();
            for w in own_trees(&self.engine, t) {
                let l = s.trees.get(&w.path);
                let on_disk = fsx::exists(&w.path).await;
                trees.push(TreeSnap {
                    path: w.path.clone(),
                    branch: w.branch.clone(),
                    on_disk,
                    only: l.map(|l| l.only),
                    touched: l.map_or(0, |l| l.touched),
                    size: s.sizes.get(&build::key(&w.path)).copied(),
                });
            }
            let prs = || t.trees.iter().filter_map(|x| x.pr.as_ref());
            out.push(TaskSnap {
                id: t.id.clone(),
                title: t.title.clone(),
                project: t.project.clone(),
                done: t.done,
                busy: t.busy || shared,
                kept: t.kept,
                parked: t.parked,
                pr_open: prs().any(|p| p.state == "OPEN"),
                pr_ended: prs().any(|p| p.state == "MERGED" || p.state == "CLOSED"),
                updated_at: t.updated_at,
                created_at: t.created_at,
                trees,
            });
        }
        out
    }

    async fn policy(&self) -> (Policy, crate::ports::WtSettings) {
        let st = self.port.settings().await;
        (Policy::from_settings(st.cleanup.as_deref(), st.max.as_deref(), st.cleanup_from), st)
    }

    /// The disk's free and total, read now (one df). They need no look: a reader of the last view (This computer's
    /// sample) reads them when there are none or they're a minute old, never "— free" until a look has run (audit C3).
    async fn read_disk(&self, now: i64) {
        let disk = self.disk(&dir_of(&self.engine)).await;
        let mut s = self.seen.lock().await;
        if disk.is_some() {
            s.disk_at = now.max(1);
        }
        s.disk = disk.or(s.disk);
    }

    /// Settings → Worktrees. `look`: start a look when the last is stale (false: read the last only; the first look
    /// ever starts either way, and the disk is read when it's unknown or a minute old).
    pub async fn view(self: &Arc<Self>, look: bool) -> WorktreesView {
        let now = self.engine.clock.now_ms();
        let (at, disk_at) = {
            let s = self.seen.lock().await;
            (s.at, s.disk_at)
        };
        let stale = now - at > sweep::FRESH_MS;
        let scanning = self.scanning.try_lock().is_err();
        if !scanning && (disk_at == 0 || now - disk_at > sweep::FRESH_MS) {
            self.read_disk(now).await;
        }
        // a look when asked for one and the last is stale, and the first one ever even when not (the last view's
        // reader would otherwise wait for a Worktrees pane to open before wisp's folders get a size)
        if !scanning && ((look && stale) || at == 0) {
            let me = self.clone();
            let owner = self.engine.owner.clone();
            tokio::spawn(async move {
                tokio::select! { () = owner.cancelled() => {}, () = me.scan() => {} }
            });
        }
        let tasks = self.port.tasks().await;
        let snaps = self.snaps(&tasks).await;
        let (p, st) = self.policy().await;
        let builds = {
            let seen = self.seen.lock().await;
            (seen.sized != 0).then(|| seen.builds.clone())
        };
        let items: Vec<ItemRow> = snaps
            .iter()
            .filter(|s| s.held_count() > 0)
            .map(|s| {
                let status = sweep::standing(s);
                let build = builds
                    .as_ref()
                    .filter(|_| s.size().is_some())
                    .map(|b| s.trees.iter().filter(|t| t.on_disk).map(|t| build_bytes(b, &t.path)).sum());
                ItemRow {
                    id: s.id.clone(),
                    title: s.title.clone(),
                    project: s.project.clone(),
                    branch: s.trees.first().map(|t| t.branch.clone()).unwrap_or_default(),
                    status,
                    only: s.only(),
                    size: s.size(),
                    used_at: s.used_at(),
                    clean_at: (status == Standing::Idle).then(|| sweep::clean_at(s, &p)).flatten(),
                    build,
                }
            })
            .collect();
        let seen = self.seen.lock().await;
        let dir = dir_of(&self.engine);
        let mut leftovers = Vec::new();
        for name in &seen.leftovers {
            let path = fsx::join(&dir, name);
            if fsx::exists(&path).await {
                let l = seen.trees.get(&path);
                leftovers.push(LeftoverRow {
                    name: name.clone(),
                    size: seen.sizes.get(&build::key(&path)).copied(),
                    only: l.and_then(|l| l.only),
                    used_at: l.map_or(0, |l| l.touched),
                    build: builds.as_ref().filter(|_| seen.sizes.contains_key(&build::key(&path))).map(|b| build_bytes(b, &path)),
                });
            }
        }
        let sized: Vec<u64> = items.iter().filter_map(|x| x.size).chain(leftovers.iter().filter_map(|x| x.size)).collect();
        let ready = items.iter().filter(|x| x.status == Standing::Idle && now - x.used_at >= sweep::MIN_IDLE).count();
        WorktreesView {
            cleanup: st.cleanup.clone().unwrap_or_else(|| sweep::CLEANUP_DEFAULT.into()),
            max: st.max.clone().unwrap_or_else(|| sweep::MAX_DEFAULT.into()),
            size: (!sized.is_empty()).then(|| sized.iter().sum()),
            items,
            leftovers,
            disk: seen.disk,
            ready: u32::try_from(ready).unwrap_or(u32::MAX),
            looking: seen.at == 0 || self.scanning.try_lock().is_err(),
            cleaning: self.cleaning(),
            last: st.last,
        }
    }

    /// Clean up now / one task / named leftovers. Runs in the background; `view` shows `cleaning`.
    pub async fn clean(self: &Arc<Self>, args: CleanArgs) -> Result<CleanOut> {
        if self.seen.lock().await.at == 0 {
            self.scan().await; // what it finds stale, the removal reads again
        }
        if args.build {
            return self.clean_build(args).await;
        }
        let tasks = self.port.tasks().await;
        let snaps = self.snaps(&tasks).await;
        let known = self.seen.lock().await.leftovers.clone();
        let picked = sweep::pick_clean(&snaps, args.ids.as_deref(), &args.leftovers, &known, args.force, self.engine.clock.now_ms())
            .map_err(|e| match e {
                sweep::PickError::NotALeftover(n) => WtError::Invalid(format!("Not a leftover worktree: {n}")),
                sweep::PickError::InUse => WtError::Conflict("That worktree is in use or holds uncommitted work.".into()),
            })?;
        let queued = picked.jobs.len() + args.leftovers.len();
        {
            let mut q = self.queue.lock().await;
            q.extend(picked.jobs.into_iter().map(|(id, f)| Job::Task(id, f)));
            q.extend(args.leftovers.into_iter().map(Job::Leftover));
        }
        if queued > 0 && self.claim_or_grow(self.queue.lock().await.len(), queued) {
            let me = self.clone();
            tokio::spawn(async move { me.work_claimed(false).await });
        }
        Ok(CleanOut { queued: u32::try_from(queued).unwrap_or(u32::MAX), skipped: picked.skipped })
    }

    /// Clean up's build-output-only form: the named tasks' folders (None: every one not in use) and leftovers lose their
    /// build output; the folders, branches and changes stay (ADR-0144).
    async fn clean_build(self: &Arc<Self>, args: CleanArgs) -> Result<CleanOut> {
        let tasks = self.port.tasks().await;
        let dir = dir_of(&self.engine);
        let known = self.seen.lock().await.leftovers.clone();
        let mut trees = Vec::new();
        let mut skipped = Vec::new();
        // no ids: every task's, but only when no leftovers are named (as `pick_clean`): one leftover's Remove took the
        // build output of every task folder on the machine before this
        let every = args.ids.is_none() && args.leftovers.is_empty();
        for t in tasks.iter().filter(|t| if every { true } else { args.ids.as_ref().is_some_and(|ids| ids.contains(&t.id)) }) {
            if t.busy {
                skipped.push(t.id.clone());
                continue;
            }
            trees.extend(own_trees(&self.engine, t).into_iter().map(|w| w.path.clone()));
        }
        for name in &args.leftovers {
            if !sweep::valid_leftover(name) || !known.contains(name) {
                return Err(WtError::Invalid(format!("Not a leftover worktree: {name}")));
            }
            trees.push(fsx::join(&dir, name));
        }
        let builds = self.seen.lock().await.builds.clone();
        trees.retain(|t| build_bytes(&builds, t) > 0);
        let queued = trees.len();
        self.queue.lock().await.extend(trees.into_iter().map(Job::Build));
        if queued > 0 && self.claim_or_grow(self.queue.lock().await.len(), queued) {
            let me = self.clone();
            tokio::spawn(async move { me.work_claimed(false).await });
        }
        Ok(CleanOut { queued: u32::try_from(queued).unwrap_or(u32::MAX), skipped })
    }

    /// A worktree's build output, each folder checked again right before it goes: still inside the worktree, named as
    /// build output, ignored by git there, a `target` cargo's (its `CACHEDIR.TAG`), and no task working in it.
    async fn trim(&self, tree: &str) -> (bool, u64) {
        let busy = self.port.tasks().await.iter().any(|t| t.busy && own_trees(&self.engine, t).iter().any(|w| w.path == tree))
            || self.port.extra_in_use(tree.to_owned()).await;
        if busy || Self::a_clone(tree).await {
            return (false, 0);
        }
        let list = self.seen.lock().await.builds.get(&build::key(tree)).cloned().unwrap_or_default();
        let mut freed = 0;
        let at = build::key(tree);
        for (path, bytes) in list {
            let Some(rel) = path.strip_prefix(at.as_str()).and_then(|r| r.strip_prefix('/')) else { continue };
            if !build::removable(rel) || !fsx::exists(&path).await {
                continue;
            }
            if rel.rsplit('/').next() == Some("target") && !fsx::exists(fsx::join(&path, "CACHEDIR.TAG")).await {
                continue;
            }
            let ignored = self
                .engine
                .proc
                .exec(
                    "git",
                    &["-C".into(), tree.into(), "check-ignore".into(), "-q".into(), rel.into()],
                    ExecOpts { timeout: Some(std::time::Duration::from_secs(10)), ..ExecOpts::default() },
                )
                .await
                .is_ok_and(|r| r.exit.success());
            if !ignored {
                continue;
            }
            fsx::rm_rf(&path).await;
            if !fsx::exists(&path).await {
                freed += bytes;
            }
        }
        let mut s = self.seen.lock().await;
        s.builds.remove(&build::key(tree));
        if let Some(z) = s.sizes.get_mut(&build::key(tree)) {
            *z = z.saturating_sub(freed);
        }
        (freed > 0, freed)
    }

    /// Takes the one clean-up slot for `total` jobs: false when one runs. Taken before a clean's answer goes, so the
    /// view says Cleaning at once (a spawned worker took it a moment later: CI on Linux read "done" in that gap, and the
    /// pane showed nothing under way for it).
    fn claim(&self, total: usize) -> bool {
        self.claim_or_grow(total, 0)
    }

    /// `claim`, or, when a clean-up runs, counts the `added` jobs it will take from the queue in its total (they were
    /// left out of it: the pane read "8 of 3").
    fn claim_or_grow(&self, total: usize, added: usize) -> bool {
        let Ok(mut c) = self.cleaning.lock() else { return false };
        if let Some(p) = c.as_mut() {
            p.total = p.total.saturating_add(u32::try_from(added).unwrap_or(u32::MAX));
            drop(c);
            self.changed.notify_one();
            return false;
        }
        *c = Some(Progress { total: u32::try_from(total).unwrap_or(u32::MAX), ..Progress::default() });
        true
    }

    async fn work(&self, auto: bool) -> Option<CleanedRecord> {
        let total = self.queue.lock().await.len();
        if !self.claim(total) {
            return None;
        }
        self.work_claimed(auto).await
    }

    /// The queue's jobs, with the slot already taken (`claim`).
    async fn work_claimed(&self, auto: bool) -> Option<CleanedRecord> {
        let (mut count, mut freed) = (0u32, 0u64);
        loop {
            let Some(job) = self.queue.lock().await.pop_front() else {
                break;
            };
            let key = job.key().to_owned();
            self.step(|p| p.now = Some(key.clone()));
            let (gone, size) = self.run_job(job).await;
            if gone {
                count += 1;
                freed += size;
            }
            self.step(|p| {
                p.done += 1;
                p.total = p.total.max(p.done);
                p.now = None;
                if gone { p.finished.push(key) } else { p.kept.push(key) }
            });
        }
        let dir = dir_of(&self.engine);
        let disk = self.disk(&dir).await;
        let mut seen = self.seen.lock().await;
        if disk.is_some() {
            seen.disk_at = self.engine.clock.now_ms().max(1);
        }
        seen.disk = disk.or(seen.disk);
        if count == 0 {
            drop(seen);
            self.set_cleaning(None);
            return None;
        }
        seen.changed = true;
        drop(seen);
        let rec = CleanedRecord { at: self.engine.clock.now_ms(), count, freed, auto };
        if let Ok(mut c) = self.cleaned.lock() {
            *c = Some(rec);
        }
        // done only once its record is kept: whoever waits for the clean-up to end (the pane, worktrees.cleaned) then
        // reads it, never "nothing cleaned" (CI on macOS read it in the gap)
        self.set_cleaning(None);
        let mut st = self.port.settings().await;
        st.last = Some(rec);
        self.port.save_settings(st).await;
        tracing::info!(count, auto, "removed worktrees");
        Some(rec)
    }

    async fn run_job(&self, job: Job) -> (bool, u64) {
        let dir = dir_of(&self.engine);
        match job {
            Job::Build(tree) => self.trim(&tree).await,
            Job::Leftover(name) => {
                let path = fsx::join(&dir, &name);
                let size = self.seen.lock().await.sizes.get(&build::key(&path)).copied().unwrap_or(0);
                if Self::a_clone(&path).await {
                    return (false, 0);
                }
                let wt = self.leftover(&path).await;
                let r = self.engine.remove(&self.call, &wt, RemoveOpts { force: true, ..RemoveOpts::default() }, None).await;
                (r.is_ok_and(|r| r.removed), size)
            }
            Job::Task(id, force) => {
                let mark = self.engine.mark();
                let tasks = self.port.tasks().await;
                let Some(t) = tasks.iter().find(|t| t.id == id) else {
                    return (false, 0);
                };
                let size: u64 = {
                    let s = self.seen.lock().await;
                    own_trees(&self.engine, t).iter().filter_map(|w| s.sizes.get(&build::key(&w.path))).sum()
                };
                let mut gone = 0;
                for wt in own_trees(&self.engine, t) {
                    if !fsx::exists(&wt.path).await {
                        continue;
                    }
                    // re-check right before: a follow-up may have overtaken the cleanup
                    let busy = self.port.tasks().await.iter().any(|x| x.id == id && x.busy)
                        // a working task has it as one of its extra folders (`dirs`)
                        || self.port.extra_in_use(wt.path.clone()).await;
                    let (e, path) = (&self.engine, fsx::norm(&wt.path).await);
                    let still = move || !busy && !e.claimed_since(&path, mark);
                    let opts = RemoveOpts { force, strict: !force, ..RemoveOpts::default() };
                    if self.engine.remove(&self.call, wt, opts, Some(&still)).await.is_ok_and(|r| r.removed) {
                        gone += 1;
                        let mut s = self.seen.lock().await;
                        s.sizes.remove(&build::key(&wt.path));
                        s.trees.remove(&wt.path);
                    }
                }
                (gone > 0, size)
            }
        }
    }

    /// Every repo tasks know, once each: what's gone from disk, git forgets (edge-case extra).
    pub async fn prune(&self) {
        let tasks = self.port.tasks().await;
        let roots: Vec<&str> = tasks.iter().flat_map(|t| own_trees(&self.engine, t)).map(|w| w.root.as_str()).collect();
        for root in wisp_worktrees_core::prune_roots(roots) {
            if fsx::exists(&root).await
                && let Ok(repo) = self.engine.repo(&self.call, &root).await
            {
                let _ = repo.worktree_prune(&self.call).await;
            }
        }
    }

    /// The hourly look. Nothing while the machine is short (the next one catches up).
    pub async fn sweep(self: &Arc<Self>, limits: DiskLimits) -> SweepOut {
        if self.cleaning().is_some() {
            return SweepOut::default();
        }
        if self.port.machine_short() {
            return SweepOut { removed: 0, skipped: Some("busy".into()) };
        }
        self.scan().await;
        self.prune().await;
        let tasks = self.port.tasks().await;
        let snaps = self.snaps(&tasks).await;
        let (p, _) = self.policy().await;
        // a low disk takes build output first: nothing of anyone's work goes, and it's often most of the space (ADR-0144)
        let trimmed = self.trim_low(&snaps, limits).await;
        let disk = self.seen.lock().await.disk;
        let ids = sweep::plan_sweep(&snaps, &p, disk, limits, self.engine.clock.now_ms());
        if ids.is_empty() {
            return SweepOut { removed: trimmed, skipped: None };
        }
        let n = u32::try_from(ids.len()).unwrap_or(u32::MAX);
        self.queue.lock().await.extend(ids.into_iter().map(|id| Job::Task(id, false)));
        self.work(true).await;
        SweepOut { removed: n + trimmed, skipped: None }
    }

    /// Under `limits.low` free: the build output of left-over folders, then of idle tasks', oldest first, until
    /// `limits.enough` (`build::plan`). How many folders lost theirs.
    async fn trim_low(&self, snaps: &[TaskSnap], limits: DiskLimits) -> u32 {
        let now = self.engine.clock.now_ms();
        let dir = dir_of(&self.engine);
        let (cands, disk) = {
            let s = self.seen.lock().await;
            let mut c: Vec<build::Trim> = s
                .leftovers
                .iter()
                .map(|n| fsx::join(&dir, n))
                .map(|p| build::Trim {
                    bytes: build_bytes(&s.builds, &p),
                    used_at: s.trees.get(&p).map_or(0, |l| l.touched),
                    leftover: true,
                    tree: p,
                })
                .collect();
            for t in snaps.iter().filter(|t| !t.busy) {
                for tr in t.trees.iter().filter(|x| x.on_disk) {
                    c.push(build::Trim {
                        tree: tr.path.clone(),
                        bytes: build_bytes(&s.builds, &tr.path),
                        used_at: t.used_at(),
                        leftover: false,
                    });
                }
            }
            (c, s.disk)
        };
        let trees = build::plan(&cands, disk, limits.low, limits.enough, now);
        if trees.is_empty() {
            return 0;
        }
        let n = u32::try_from(trees.len()).unwrap_or(u32::MAX);
        self.queue.lock().await.extend(trees.into_iter().map(Job::Build));
        self.work(true).await;
        n
    }

    /// Is the count of task folders past the cap (a sweep comes a few minutes on)?
    pub async fn past_cap(&self) -> bool {
        let tasks = self.port.tasks().await;
        let (p, _) = self.policy().await;
        let mut count = 0;
        for t in &tasks {
            for w in own_trees(&self.engine, t) {
                count += usize::from(fsx::exists(&w.path).await);
            }
        }
        sweep::past_cap(count, &p)
    }
}
