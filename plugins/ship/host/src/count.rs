//! The task head's Changes +n −n, counted here and carried on the task's row (`changed`), so the head shows it with
//! the row and never waits on a git read of its own. Counted with each recheck (a turn's end, a ship, the boot drain),
//! and again when the worktree changes: an edit in a running turn, or a write through git.service (the Changes pane's
//! Revert, stage or commit, a ship's own commit) in a folder ship counts.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::mpsc::UnboundedSender;
use wisp_git_api::{ChangeFn, Repo, RepoChange, Subscription};
use wisp_kernel::Call;
use wisp_runtime_api::model::{Activity, Step, ToolKind};
use wisp_ship_core::recheck::Begin;

use crate::ops::exists;
use crate::ship::Ship;

/// The folders ship counts: each repo's writes are heard once (one subscription per main checkout), and a write's
/// folder (git's canonical path of the handle that wrote) names the tasks to count again.
#[derive(Default)]
pub struct Watch {
    roots: HashMap<String, Subscription>,
    paths: HashMap<String, BTreeSet<String>>,
    to: Option<UnboundedSender<String>>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").field("roots", &self.roots.len()).field("paths", &self.paths.len()).finish_non_exhaustive()
    }
}

fn lock(w: &Mutex<Watch>) -> std::sync::MutexGuard<'_, Watch> {
    w.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A turn's steps that may have changed files: an edit, or a command run (a formatter, a codegen, `git checkout`).
pub fn touches_files(items: &[Step]) -> bool {
    items.iter().any(|s| matches!(&s.activity, Activity::Tool { tool: ToolKind::Edit | ToolKind::Run, .. }))
}

impl Ship {
    /// Where a task to count again goes (the plugin's loop runs `recount`); set once, when it starts.
    pub fn on_recount(&self, to: UnboundedSender<String>) {
        lock(&self.watch).to = Some(to);
    }

    /// The task's worktree may have changed: count it again soon (nothing before the plugin started).
    pub fn ask_recount(&self, session: &str) {
        if let Some(to) = &lock(&self.watch).to {
            let _ = to.send(session.to_owned());
        }
    }

    /// The task is gone: its folder no longer names it.
    pub(crate) fn unwatch(&self, session: &str) {
        let mut w = lock(&self.watch);
        w.paths.retain(|_, s| {
            s.remove(session);
            !s.is_empty()
        });
    }

    /// The task's worktree is `repo`'s folder: a write there counts it again. Its repo's writes are heard once.
    fn follow_repo(&self, call: &Call, repo: &Arc<dyn Repo>, session: &str) {
        let info = repo.info();
        let mut w = lock(&self.watch);
        if w.paths.get(&info.path).is_some_and(|s| s.contains(session)) && w.roots.contains_key(&info.root) {
            return;
        }
        // a worktree that moved: its old folder no longer names the task
        w.paths.retain(|_, s| {
            s.remove(session);
            !s.is_empty()
        });
        w.paths.entry(info.path.clone()).or_default().insert(session.to_owned());
        if w.roots.contains_key(&info.root) {
            return;
        }
        let watch = Arc::clone(&self.watch);
        let heard: ChangeFn = Arc::new(move |c: RepoChange| {
            let w = lock(&watch);
            if let (Some(to), Some(ids)) = (&w.to, w.paths.get(&c.path)) {
                for id in ids {
                    let _ = to.send(id.clone());
                }
            }
        });
        match repo.on_change(call, &self.shipper.owner, heard) {
            Ok(sub) => {
                w.roots.insert(info.root.clone(), sub);
            }
            Err(e) => tracing::debug!(error = %e.message, root = %info.root, "ship: following a repo's writes"),
        }
    }

    /// Counts what the task's own worktree holds against its base and keeps it on the task, so the row carries it; a
    /// folder that's gone has none. A git failure keeps the figures it had.
    pub(crate) async fn count_changed(&self, call: &Call, session: &str) {
        let Ok(task) = self.task(session) else { return };
        let Some(wt) = task.repos.first().filter(|_| !task.child).map(|r| r.worktree.clone()) else { return };
        let next = if exists(&wt.path).await {
            let counted = match self.shipper.repo(call, &wt.path).await {
                Ok(repo) => {
                    self.follow_repo(call, &repo, session);
                    self.shipper.changed(call, &repo, &wt).await
                }
                Err(e) => Err(e),
            };
            match counted {
                Ok(c) => c,
                Err(e) => {
                    tracing::debug!(error = %e, task = session, "ship: counting the worktree's changes");
                    return;
                }
            }
        } else {
            None
        };
        self.tasks.update(session, |t| t.changed = next);
    }

    /// The worktree changed: its figures are counted again, never what it has to ship (that waits for the turn's
    /// end). One count at a time per task; any asked for meanwhile make one more after it.
    pub async fn recount(&self, call: &Call, session: &str) {
        if self.tasks.get(session).is_none_or(|t| t.repos.is_empty() || t.child) {
            return;
        }
        let gate = || self.counting.lock().unwrap_or_else(PoisonError::into_inner);
        if gate().begin(session, false, false, self.shipper.now()) != Begin::Run {
            return;
        }
        loop {
            self.count_changed(call, session).await;
            if !gate().end(session) {
                return;
            }
            let _ = gate().begin(session, false, false, self.shipper.now());
        }
    }
}
