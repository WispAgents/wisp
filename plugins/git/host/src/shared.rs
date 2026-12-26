//! What every handle on one repo (its main checkout) shares: the worktree-add queue (edge case Git 3),
//! the fetch clock (edge case Git 4) and the `on_change` subscribers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use wisp_git_api::{ChangeFn, RepoChange, Subscription};
use wisp_git_core::base::FetchClock;
use wisp_kernel::CancellationToken;

use crate::warm::{Last, Stamp};

pub type Now = Arc<dyn Fn() -> i64 + Send + Sync>;

pub struct RootState {
    /// `git worktree add` reads every other worktree's files under .git/worktrees: two at once in one
    /// repo can catch the other half-made. Adds and removes take turns.
    pub worktrees: tokio::sync::Mutex<()>,
    /// held across a whole-remote fetch, so a second caller waits for the one in flight, then reuses it
    pub fetching: tokio::sync::Mutex<FetchClock>,
    /// per checkout (its git dir) snapshotted here: which index its refreshed copy came from, None before there is one
    warm: Mutex<HashMap<PathBuf, Option<Stamp>>>,
    /// per checkout (its top): its last snapshot, for the next one to be told from (`Inner::unchanged`)
    last: Mutex<HashMap<PathBuf, Arc<Last>>>,
    watchers: Mutex<Vec<(CancellationToken, ChangeFn)>>,
}

impl std::fmt::Debug for RootState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RootState").finish_non_exhaustive()
    }
}

impl RootState {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            worktrees: tokio::sync::Mutex::new(()),
            fetching: tokio::sync::Mutex::new(FetchClock::default()),
            warm: Mutex::new(HashMap::new()),
            last: Mutex::new(HashMap::new()),
            watchers: Mutex::new(Vec::new()),
        })
    }

    /// Notes a snapshot of this checkout; true for its first here.
    pub fn first_snapshot(&self, git_dir: &Path) -> bool {
        self.warm.lock().is_ok_and(|mut w| {
            let first = !w.contains_key(git_dir);
            w.entry(git_dir.to_path_buf()).or_default();
            first
        })
    }

    pub fn warmed(&self, git_dir: &Path) -> Option<Stamp> {
        self.warm.lock().ok()?.get(git_dir).copied().flatten()
    }

    pub fn set_warmed(&self, git_dir: &Path, from: Stamp) {
        if let Ok(mut w) = self.warm.lock() {
            w.insert(git_dir.to_path_buf(), Some(from));
        }
    }

    pub fn last(&self, top: &Path) -> Option<Arc<Last>> {
        self.last.lock().ok()?.get(top).cloned()
    }

    pub fn set_last(&self, top: &Path, last: Last) {
        if let Ok(mut m) = self.last.lock() {
            m.insert(top.to_path_buf(), Arc::new(last));
        }
    }

    /// A subscription ending when it is disposed or dropped, or when `owner` is cancelled.
    pub fn subscribe(&self, owner: &CancellationToken, cb: ChangeFn) -> Subscription {
        let token = owner.child_token();
        if let Ok(mut w) = self.watchers.lock() {
            w.retain(|(t, _)| !t.is_cancelled());
            w.push((token.clone(), cb));
        }
        Subscription::new(token)
    }

    /// Tells every live subscriber. Callbacks run outside the lock, so one may subscribe again.
    pub fn notify(&self, change: &RepoChange) {
        let live: Vec<ChangeFn> = match self.watchers.lock() {
            Ok(mut w) => {
                w.retain(|(t, _)| !t.is_cancelled());
                w.iter().map(|(_, cb)| cb.clone()).collect()
            }
            Err(_) => Vec::new(),
        };
        for cb in live {
            cb(change.clone());
        }
    }
}
