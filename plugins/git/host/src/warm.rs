//! A refreshed copy of a checkout's index, for its next snapshots (ADR-0243). A new worktree's index is as old as its
//! files, so git can't trust its stat cache (the racy-clean rule) and every `add -A` through a plain copy hashes the
//! whole tree again. The copy is refreshed once, after the agent has its prompt, and used while the index it came from is
//! unchanged. It only ever has what the user's index has, with fresher stats: never what a snapshot added.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::repo::Inner;
use crate::run::{Opts, args, read_args};

/// Longer than the second git's timestamps are compared by: refreshed sooner, the copy is as racy as its source.
const SETTLE: Duration = Duration::from_millis(1500);

/// Which index a copy came from: git replaces the file on every write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp(SystemTime, u64);

/// How long a snapshot is used again: far under the two weeks after which `git gc` may drop a commit no branch has.
const AGAIN: Duration = Duration::from_secs(24 * 60 * 60);

/// A checkout's last snapshot, and what says the folder is still what it holds.
#[derive(Debug)]
pub struct Last {
    /// the snapshot's own index: what `add -A` left, in the checkout's git dir. Its own file, gone with this
    index: PathBuf,
    /// the user's index it started from
    from: Option<Stamp>,
    pub head: String,
    /// None: the folder was HEAD's tree
    pub commit: Option<String>,
    at: std::time::Instant,
}

const LAST: &str = "wisp-last-";

/// What a server that is gone left there: nothing knows what those hold any more.
async fn forget_older(git_dir: &Path) {
    let Ok(mut dir) = tokio::fs::read_dir(git_dir).await else { return };
    while let Ok(Some(f)) = dir.next_entry().await {
        if f.file_name().to_string_lossy().starts_with(LAST) {
            let _ = tokio::fs::remove_file(f.path()).await;
        }
    }
}

impl Drop for Last {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.index);
    }
}

async fn stamp(index: &Path) -> Option<Stamp> {
    let m = tokio::fs::metadata(index).await.ok()?;
    Some(Stamp(m.modified().ok()?, m.len()))
}

/// The copy's place: in the checkout's own git dir, so it goes with its worktree.
fn kept(git_dir: &Path) -> PathBuf {
    git_dir.join("wisp-index")
}

impl Inner {
    pub(crate) async fn index_stamp(&self, git_dir: &Path) -> Option<Stamp> {
        stamp(&git_dir.join("index")).await
    }

    /// Keeps a snapshot for the next one: `index`, the temporary one it was made through, moves into the git dir.
    pub(crate) async fn keep_last(&self, git_dir: &Path, index: &Path, from: Option<Stamp>, head: &str, commit: Option<String>) {
        if self.shared.last(Path::new(&self.info.top)).is_none() {
            forget_older(git_dir).await;
        }
        let own = git_dir.join(format!("{LAST}{}", wisp_kernel::ids::uuid7()));
        // with its mtime: git's racy-clean rule reads it
        if !wisp_proc::copy_index(index.to_path_buf(), own.clone()).await {
            return;
        }
        let last = Last { index: own, from, head: head.to_owned(), commit, at: std::time::Instant::now() };
        self.shared.set_last(Path::new(&self.info.top), last);
    }

    /// The last snapshot, when the folder is still exactly what it holds: nothing edited, removed or new beside its own
    /// index, and the user's index as it was. One git process where a snapshot takes three. The caller compares HEAD.
    pub(crate) async fn unchanged(&self) -> Option<Arc<Last>> {
        let top = Path::new(&self.info.top);
        let last = self.shared.last(top)?;
        if last.at.elapsed() > AGAIN || stamp(&last.index).await.is_none() {
            return None;
        }
        if stamp(&last.index.with_file_name("index")).await != last.from {
            return None;
        }
        let env = vec![("GIT_INDEX_FILE".to_owned(), last.index.to_string_lossy().into_owned())];
        let ran = self.git.exec(top, &read_args(&["ls-files", "-m", "-o", "--exclude-standard"]), Opts { env, ..Opts::default() }).await;
        ran.is_ok_and(|r| r.exit.success() && r.stdout.is_empty()).then_some(last)
    }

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
