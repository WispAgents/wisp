//! A worktree made ahead (ADR-0198, `worktrees.makeAhead`, off by default): while you type a task in New task, its
//! project gets one spare worktree, made from the base and prepared (its ignored files copied, its setup run) as a task's
//! would be. Send's `worktrees.create` takes it when it still fits (the same folder launched from, the base unmoved, the
//! same setup hold) and only renames its branch to the task's; otherwise it goes and a fresh one is made as before.
//! A spare nobody took goes after `KEEP_MS`; one a stopped server left behind goes when that project's next is made.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use wisp_kernel::Call;
use wisp_worktrees_api::{CreateArgs, TrustItem, Worktree};

use crate::engine::Engine;

/// The switch (off by default, D-0023).
pub const MAKE_AHEAD: &str = "worktrees.makeAhead";
/// How long a spare waits for its Send.
pub const KEEP_MS: u64 = 10 * 60_000;
/// The spare's own id in its folder and branch names (`<project>-ahead-<n>`, `wisp/ahead-<n>`).
const TAG: &str = "ahead-";

/// A project's spare worktree, and what it was made for.
#[derive(Debug, Clone)]
pub struct Spare {
    pub wt: Worktree,
    /// the folder launched from (`WarmArgs::path`)
    pub cwd: String,
    /// the setup steps held back until the project is trusted, when it was made
    pub hold: Option<Vec<TrustItem>>,
    pub made_at: i64,
}

/// The spares, one per folder launched from, and those being made.
#[derive(Debug, Default)]
pub struct Ahead {
    spares: Mutex<HashMap<String, Spare>>,
    making: Mutex<HashSet<String>>,
}

impl Ahead {
    fn spares(&self) -> std::sync::MutexGuard<'_, HashMap<String, Spare>> {
        self.spares.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts making the spare for `cwd`: false when there is one, or it's being made.
    pub fn begin(&self, cwd: &str) -> bool {
        if self.spares().contains_key(cwd) {
            return false;
        }
        self.making.lock().unwrap_or_else(PoisonError::into_inner).insert(cwd.to_owned())
    }

    /// The spare made (or not) for `cwd`.
    pub fn done(&self, cwd: &str, spare: Option<Spare>) {
        if let Some(s) = spare {
            self.spares().insert(cwd.to_owned(), s);
        }
        self.making.lock().unwrap_or_else(PoisonError::into_inner).remove(cwd);
    }

    /// The spare for `cwd`, taken out.
    pub fn take(&self, cwd: &str) -> Option<Spare> {
        self.spares().remove(cwd)
    }

    /// The spare for `cwd` taken out when it's still the one made at `made_at` (it waited `KEEP_MS` for nothing).
    pub fn take_if(&self, cwd: &str, made_at: i64) -> Option<Spare> {
        let mut m = self.spares();
        if m.get(cwd).is_some_and(|s| s.made_at == made_at) { m.remove(cwd) } else { None }
    }

    /// The folders of the spares there are.
    pub fn paths(&self) -> Vec<String> {
        self.spares().values().map(|s| s.wt.path.clone()).collect()
    }
}

/// Whether a spare made for `spare_cwd` with `spare_hold` can be `args`' worktree: a plain new task from the same folder
/// with the same setup hold (a fork, a recurring run's kept folder or another folder gets a fresh one).
#[must_use]
pub fn fits(spare: &Spare, cwd: &str, args: &CreateArgs, hold: Option<&Vec<TrustItem>>) -> bool {
    spare.cwd == cwd && args.from.is_none() && args.at.is_none() && args.reuse.is_none() && spare.hold.as_ref() == hold
}

/// The spare's id: its folder is `<project>-ahead-<now>`.
#[must_use]
pub fn spare_id(now_ms: i64) -> String {
    format!("{TAG}{now_ms:x}")
}

/// A folder name in wisp's worktrees folder that is a spare of the project `root` (`<basename>-ahead-<hex>`).
#[must_use]
pub fn is_spare_of(name: &str, root: &str) -> bool {
    let base = root.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    name.strip_prefix(base)
        .and_then(|r| r.strip_prefix('-'))
        .and_then(|r| r.strip_prefix(TAG))
        .is_some_and(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Makes the spare for `cwd`: a worktree as `worktrees.create` makes one, under a spare's id and branch.
pub async fn make(e: &Engine, call: &Call, cwd: &str, mode: &str, hold: Option<Vec<TrustItem>>) -> Option<Spare> {
    let made_at = e.clock.now_ms();
    let args = CreateArgs {
        session_id: spare_id(made_at),
        cwd: cwd.to_owned(),
        title: "ahead".into(),
        mode: mode.to_owned(),
        ..CreateArgs::default()
    };
    match e.create(call, &args, hold.clone(), &[]).await {
        Ok(Some(wt)) => Some(Spare { wt, cwd: cwd.to_owned(), hold, made_at }),
        Ok(None) => None,
        Err(err) => {
            tracing::debug!(error = %err, "worktrees: a worktree made ahead");
            None
        }
    }
}

/// Removes a spare nobody took: its folder and its branch.
pub async fn drop_spare(e: &Engine, call: &Call, s: &Spare) {
    let Ok(root) = e.repo(call, &s.wt.root).await else { return };
    if let Err(err) = root.worktree_remove(call, &s.wt.path).await {
        tracing::debug!(error = %err.message, path = %s.wt.path, "worktrees: a spare's folder");
    }
    let _ = root.branch_delete(call, &s.wt.branch).await;
}

/// Spares of `root` a stopped server left in wisp's worktrees folder (none of `live`): removed, folder and branch.
pub async fn drop_left(e: &Engine, call: &Call, root: &str, live: &[String]) {
    let dir = format!("{}/worktrees", e.home.trim_end_matches(['/', '\\']));
    let Ok(mut rd) = tokio::fs::read_dir(&dir).await else { return };
    let Ok(repo) = e.repo(call, root).await else { return };
    while let Ok(Some(ent)) = rd.next_entry().await {
        let name = ent.file_name().to_string_lossy().into_owned();
        let path = format!("{dir}/{name}");
        if !is_spare_of(&name, root) || live.contains(&path) {
            continue;
        }
        let _ = repo.worktree_remove(call, &path).await;
    }
    // their branches: `wisp/ahead-*` (git refuses to delete one a live spare has checked out)
    if let Ok(list) = repo.branches(call).await {
        for b in list.iter().filter(|b| !b.remote && b.name.starts_with("wisp/ahead-")) {
            let _ = repo.branch_delete(call, &b.name).await;
        }
    }
}

/// Takes the spare for `args`: its branch renamed to the task's, or None (and it goes) when it doesn't fit or the
/// rename fails.
pub async fn claim(e: &Engine, ahead: &Arc<Ahead>, call: &Call, args: &CreateArgs, hold: Option<&Vec<TrustItem>>) -> Option<Worktree> {
    // keyed by the folder as `fsx::norm` has it (a symlink or a trailing slash is the same folder)
    let cwd = crate::fsx::norm(&args.cwd).await;
    let spare = ahead.take(&cwd)?;
    let root = e.repo(call, &spare.wt.root).await.ok()?;
    // the base moved since it was made (a fetch, a commit on it): a fresh one starts from where it is now. Fetched as a
    // create would (shared while fresh, and New task's warm-up keeps it fresh while you type)
    let base_now = e.repo(call, &args.cwd).await.ok()?.base(call, true).await.ok().flatten().map(|b| b.sha);
    let fresh = base_now.as_deref().is_none_or(|sha| spare.wt.head.as_deref() == Some(sha));
    if !fits(&spare, &cwd, args, hold) || !fresh {
        drop_spare(e, call, &spare).await;
        return None;
    }
    let short = wisp_worktrees_core::naming::short_branch(&args.title, &args.session_id);
    let taken = root.rev_parse(call, &format!("refs/heads/{short}")).await.ok().flatten().is_some();
    let branch = wisp_worktrees_core::naming::branch_for(&args.title, &args.session_id, taken);
    if let Err(err) = root.branch_rename(call, &spare.wt.branch, &branch).await {
        tracing::debug!(error = %err.message, "worktrees: a spare's branch");
        drop_spare(e, call, &spare).await;
        return None;
    }
    Some(Worktree { branch, created_at: e.clock.now_ms(), tidy: args.tidy, ..spare.wt })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spare(cwd: &str) -> Spare {
        Spare { wt: Worktree::default(), cwd: cwd.into(), hold: None, made_at: 1 }
    }

    /// Only a plain new task from the same folder, with the same setup hold, takes the spare.
    #[test]
    fn a_spare_fits_a_plain_task_from_its_folder() {
        let s = spare("/r");
        let a = CreateArgs { session_id: "t".into(), cwd: "/r".into(), title: "x".into(), ..CreateArgs::default() };
        assert!(fits(&s, "/r", &a, None));
        assert!(!fits(&s, "/r/sub", &a, None), "another folder");
        assert!(!fits(&s, "/r", &CreateArgs { from: Some("/p".into()), ..a.clone() }, None), "a fork");
        assert!(!fits(&s, "/r", &CreateArgs { reuse: Some("k".into()), ..a.clone() }, None), "a recurring run");
        assert!(!fits(&s, "/r", &a, Some(&Vec::new())), "its setup held where the spare's ran");
    }

    #[test]
    fn a_spare_folder_is_known_by_its_project_and_tag() {
        assert!(is_spare_of(&format!("wisp-{}", spare_id(0x1a2b)), "/u/code/wisp"));
        assert!(!is_spare_of("wisp-ahead-", "/u/code/wisp"));
        assert!(!is_spare_of("wisp-01a25a81", "/u/code/wisp"), "a task's folder");
        assert!(!is_spare_of("other-ahead-1a", "/u/code/wisp"), "another project's");
        assert!(!is_spare_of("wisp-ahead-zz", "/u/code/wisp"));
    }

    #[test]
    fn one_spare_is_made_per_folder_at_a_time() {
        let a = Ahead::default();
        assert!(a.begin("/r"));
        assert!(!a.begin("/r"), "being made");
        a.done("/r", Some(spare("/r")));
        assert!(!a.begin("/r"), "there is one");
        assert!(a.take_if("/r", 2).is_none(), "another one's timer");
        assert!(a.take("/r").is_some());
        assert!(a.begin("/r"));
    }
}
