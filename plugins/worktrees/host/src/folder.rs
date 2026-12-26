//! `worktrees.folder`: what one task's folder takes on the disk and, of it, its build output. Measured when it's asked
//! for, behind the answer and one at a time, so a folder that isn't wisp's (a task in the project's own folder) and a
//! worktree the hourly look hasn't sized yet have a size too.

use std::path::Path;
use std::sync::{Arc, PoisonError};

use wisp_worktrees_api::FolderSize;
use wisp_worktrees_core::build;

use crate::{Cleanup, fsx};

/// A size is read again when it's this old.
const FRESH_MS: i64 = 600_000;
/// The longest a `du` of one folder runs: a big project takes minutes on a busy disk.
const DU_MAX: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Debug, Default)]
pub(crate) struct Measured {
    at: i64,
    /// bytes, and of them the build output; None: never measured, or it couldn't be
    found: Option<(u64, u64)>,
    busy: bool,
}

/// The folder to measure for a task that works in `cwd`: its repository, or a folder of wisp's own. Never your home or
/// what holds it, and nothing else: reading all of it takes long, and macOS asks you about each app's folders.
async fn measurable(cwd: &str, home: &str, user_home: &str) -> Option<String> {
    let (cwd, home, user) = (fsx::real(cwd).await, fsx::real(home).await, fsx::real(user_home).await);
    if !Path::new(&cwd).is_absolute() || !fsx::exists(&cwd).await {
        return None;
    }
    for p in Path::new(&cwd).ancestors().take_while(|p| !Path::new(&user).starts_with(p)) {
        if fsx::exists(p.join(".git")).await {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    let wisps = Path::new(&cwd) != Path::new(&home) && Path::new(&cwd).starts_with(&home);
    wisps.then_some(cwd)
}

impl Cleanup {
    /// The size of the folder a task works in, as last measured; measured again behind when that's old.
    pub async fn folder(self: &Arc<Self>, cwd: &str) -> FolderSize {
        let Some(path) = measurable(cwd, &self.engine.home, &self.engine.user_home).await else { return FolderSize::default() };
        let trees = fsx::real(&fsx::join(&self.engine.home, "worktrees")).await;
        let now = self.engine.clock.now_ms();
        let (due, found, busy) = {
            let mut all = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
            let m = all.entry(path.clone()).or_default();
            let due = !m.busy && (m.at == 0 || now - m.at > FRESH_MS);
            m.busy |= due;
            (due, m.found, m.busy)
        };
        let own = Path::new(&path).starts_with(&trees);
        if due {
            self.measure(path);
        }
        FolderSize { bytes: found.map(|f| f.0), build: found.map(|f| f.1), own, measuring: found.is_none() && busy }
    }

    fn measure(self: &Arc<Self>, path: String) {
        let (me, owner) = (self.clone(), self.engine.owner.clone());
        tokio::spawn(async move {
            let read = async {
                let _one = me.measuring.lock().await;
                me.du_out(&path, build::DEPTH - 1, DU_MAX).await
            };
            let out = tokio::select! {
                () = owner.cancelled() => return,
                out = read => out,
            };
            let found = out.and_then(|out| {
                let (sizes, builds) = build::parse_du(&out, &fsx::parent(&path));
                let key = build::key(&path);
                let built = builds.get(&key).map_or(0, |v| v.iter().map(|(_, n)| n).sum());
                sizes.get(&key).map(|n| (*n, built))
            });
            let at = me.engine.clock.now_ms().max(1);
            me.folders.lock().unwrap_or_else(PoisonError::into_inner).insert(path, Measured { at, found, busy: false });
        });
    }

    /// Something was removed: what was measured before isn't so any more.
    pub(crate) fn forget_folders(&self) {
        self.folders.lock().unwrap_or_else(PoisonError::into_inner).retain(|_, m| m.busy);
    }
}
