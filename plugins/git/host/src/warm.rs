//! A refreshed copy of a checkout's index, for its next snapshots (ADR-0243). A new worktree's index is as old as its
//! files, so git can't trust its stat cache (the racy-clean rule) and every `add -A` through a plain copy hashes the
//! whole tree again. The copy is refreshed once, after the agent has its prompt, and used while the index it came from is
//! unchanged. It only ever has what the user's index has, with fresher stats: never what a snapshot added.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::repo::Inner;
use crate::run::{Opts, args};

/// Longer than the second git's timestamps are compared by: refreshed sooner, the copy is as racy as its source.
const SETTLE: Duration = Duration::from_millis(1500);

/// Which index a copy came from: git replaces the file on every write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp(SystemTime, u64);

async fn stamp(index: &Path) -> Option<Stamp> {
    let m = tokio::fs::metadata(index).await.ok()?;
    Some(Stamp(m.modified().ok()?, m.len()))
}

/// The copy's place: in the checkout's own git dir, so it goes with its worktree.
fn kept(git_dir: &Path) -> PathBuf {
    git_dir.join("wisp-index")
}

impl Inner {
    /// The index a snapshot starts from: the refreshed copy while it is current, else the user's own.
    pub async fn seed(&self, git_dir: &Path) -> PathBuf {
        let index = git_dir.join("index");
        let now = stamp(&index).await;
        if now.is_some() && self.shared.warmed(git_dir) == now { kept(git_dir) } else { index }
    }

    /// Refreshes the copy in the background when the user's index changed since it was made.
    pub fn warm(self: &Arc<Self>, git_dir: PathBuf) {
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(SETTLE).await;
            let index = git_dir.join("index");
            let Some(from) = stamp(&index).await else { return };
            if me.shared.warmed(&git_dir) == Some(from) {
                return;
            }
            let tmp = git_dir.join(format!("wisp-index-{}", wisp_kernel::ids::uuid7()));
            if wisp_proc::copy_index(index, tmp.clone()).await {
                let env = vec![("GIT_INDEX_FILE".to_owned(), tmp.to_string_lossy().into_owned())];
                // exit 1 only says some files differ
                let ran = me
                    .git
                    .exec(Path::new(&me.info.top), &args(&["update-index", "-q", "--refresh"]), Opts { env, ..Opts::default() })
                    .await;
                if ran.is_ok_and(|r| matches!(r.exit.code, Some(0 | 1))) && tokio::fs::rename(&tmp, kept(&git_dir)).await.is_ok() {
                    me.shared.set_warmed(&git_dir, from);
                    return;
                }
            }
            let _ = tokio::fs::remove_file(&tmp).await;
        });
    }
}
