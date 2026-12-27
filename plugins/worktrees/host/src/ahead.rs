//! A worktree made ahead (ADR-0198, ADR-0293, `worktrees.makeAhead`): while you type a task in New task, its project gets
//! one spare worktree, made from the base and prepared (its ignored files copied, its setup run) as a task's would be.
//! Send's `worktrees.create` takes it when it still fits (the same folder launched from, the base unmoved, the same setup
//! hold), waiting for one still being made, and only renames its branch to the task's; else a fresh one is made.
//! There is one spare, for the project typed in last. It goes `KEEP_MS` after the last typing; one a stopped server left
//! behind goes at the next start.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use tokio::sync::watch;
use wisp_kernel::Call;
use wisp_worktrees_api::{CreateArgs, TrustItem, Worktree};

use crate::engine::Engine;

/// The switch.
pub const MAKE_AHEAD: &str = "worktrees.makeAhead";
/// How long after the last typing a spare waits for its Send.
pub const KEEP_MS: i64 = 3 * 60_000;
/// The spare's own id in its folder and branch names (`<project>-ahead-<n>`, `wisp/ahead-<n>`).
const TAG: &str = "ahead-";
const BRANCH: &str = "wisp/ahead-";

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

#[derive(Debug, Default)]
struct Inner {
    spares: HashMap<String, Spare>,
    /// those being made: dropped once there (or given up on), which wakes a Send that waits
    making: HashMap<String, watch::Sender<()>>,
    /// when each folder's task was last typed
    typed: HashMap<String, i64>,
    /// the folder typed for last
    latest: String,
}

/// The spares by the folder launched from, and those being made.
#[derive(Debug, Default)]
pub struct Ahead {
    inner: Mutex<Inner>,
}

/// What becomes of a spare its Send hasn't taken.
#[derive(Debug)]
pub enum Idle {
    /// taken, or gone already
    Gone,
    /// typed for lately: look again in this many ms
    Wait(u64),
    /// taken out: it goes
    Over(Box<Spare>),
}

impl Ahead {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A task is typed for `cwd`: true when its spare is to be made now (there is none, and none being made).
    pub fn typed(&self, cwd: &str, now: i64) -> bool {
        let mut m = self.inner();
        m.typed.insert(cwd.to_owned(), now);
        cwd.clone_into(&mut m.latest);
        if m.spares.contains_key(cwd) || m.making.contains_key(cwd) {
            return false;
        }
        m.making.insert(cwd.to_owned(), watch::channel(()).0);
        true
    }

    /// The spare made (or not) for `cwd`. Handed back when another folder is typed for by now and no Send waits for it.
    pub fn done(&self, cwd: &str, spare: Option<Spare>) -> Option<Spare> {
        let mut m = self.inner();
        let waited = m.making.remove(cwd).is_some_and(|tx| tx.receiver_count() > 0);
        let spare = spare?;
        if m.latest != cwd && !waited {
            return Some(spare);
        }
        m.spares.insert(cwd.to_owned(), spare);
        None
    }

    /// Waits for the spare being made for `cwd`, when one is.
    pub async fn made(&self, cwd: &str) {
        let rx = self.inner().making.get(cwd).map(watch::Sender::subscribe);
        if let Some(mut rx) = rx {
            // nothing is ever sent: it ends as the sender goes
            let _ = rx.changed().await;
        }
    }

    pub fn get(&self, cwd: &str) -> Option<Spare> {
        self.inner().spares.get(cwd).cloned()
    }

    /// The spare for `cwd`, taken out.
    pub fn take(&self, cwd: &str) -> Option<Spare> {
        self.inner().spares.remove(cwd)
    }

    /// The spares of every folder but `cwd`, taken out.
    pub fn take_others(&self, cwd: &str) -> Vec<Spare> {
        self.inner().spares.extract_if(|k, _| k != cwd).map(|x| x.1).collect()
    }

    /// The spare for `cwd` made at `made_at`, at `now`.
    pub fn idle(&self, cwd: &str, made_at: i64, now: i64) -> Idle {
        let mut m = self.inner();
        if m.spares.get(cwd).is_none_or(|s| s.made_at != made_at) {
            return Idle::Gone;
        }
        let left = m.typed.get(cwd).copied().unwrap_or(made_at) + KEEP_MS - now;
        match u64::try_from(left) {
            Ok(ms) if ms > 0 => Idle::Wait(ms),
            _ => m.spares.remove(cwd).map_or(Idle::Gone, |s| Idle::Over(Box::new(s))),
        }
    }
}

/// Whether a spare made for `spare_cwd` with `spare_hold` can be `args`' worktree: a plain new task from the same folder
/// with the same setup hold (a fork, a recurring run's kept folder or another folder gets a fresh one).
#[must_use]
pub fn fits(spare: &Spare, cwd: &str, args: &CreateArgs, hold: Option<&Vec<TrustItem>>) -> bool {
    spare.cwd == cwd && plain(args) && spare.hold.as_ref() == hold
}

/// A new task from where its project is now: no fork, no rerun of an older commit, no recurring run's kept folder.
fn plain(args: &CreateArgs) -> bool {
    args.from.is_none() && args.at.is_none() && args.reuse.is_none()
}

/// The spare's id: its folder is `<project>-ahead-<now>`.
#[must_use]
pub fn spare_id(now_ms: i64) -> String {
    format!("{TAG}{now_ms:x}")
}

/// When the spare in the folder `path` was made; None for any other folder (`<project>-ahead-<hex>`).
#[must_use]
pub fn made_at(path: &str) -> Option<i64> {
    let name = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next()?;
    i64::from_str_radix(name.rsplit_once(&format!("-{TAG}"))?.1, 16).ok()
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

/// The base moved since the spare was made (a fetch, a commit on it). Fetched as a create would (shared while fresh, and
/// New task's warm-up keeps it fresh while you type).
pub async fn behind(e: &Engine, call: &Call, s: &Spare) -> bool {
    let Ok(repo) = e.repo(call, &s.cwd).await else { return false };
    repo.base(call, true).await.ok().flatten().is_some_and(|b| s.wt.head.as_deref() != Some(b.sha.as_str()))
}

/// Spares of `root` made before `before` that a stopped server left: removed, folder and branch. A task's folder keeps the
/// name of the spare it took, so only one still on a spare's branch is a spare.
pub async fn drop_left(e: &Engine, call: &Call, root: &str, before: i64) {
    let Ok(repo) = e.repo(call, root).await else { return };
    let Ok(list) = repo.worktrees(call).await else { return };
    for w in list.iter().filter(|w| w.branch.starts_with(BRANCH) && made_at(&w.path).is_some_and(|at| at < before)) {
        if let Err(err) = repo.worktree_remove(call, &w.path).await {
            tracing::debug!(error = %err.message, path = %w.path, "worktrees: a spare left behind");
            continue;
        }
        let _ = repo.branch_delete(call, &w.branch).await;
    }
}

/// Whether wisp's worktrees folder has any folder named as a spare: without one no project is looked at.
pub async fn any_left(e: &Engine) -> bool {
    let dir = format!("{}/worktrees", e.home.trim_end_matches(['/', '\\']));
    let Ok(mut rd) = tokio::fs::read_dir(&dir).await else { return false };
    while let Ok(Some(ent)) = rd.next_entry().await {
        if made_at(&ent.file_name().to_string_lossy()).is_some() {
            return true;
        }
    }
    false
}

/// What Send got: the spare as its task's worktree, or a spare that didn't fit, to remove once Send has its own.
#[derive(Debug, Default)]
pub struct Claimed {
    pub wt: Option<Worktree>,
    pub over: Option<Spare>,
}

/// Takes the spare for `args`, once it's made: its branch renamed to the task's. A fork, a rerun or a recurring run leaves
/// it for the task being typed.
pub async fn claim(e: &Engine, ahead: &Ahead, call: &Call, args: &CreateArgs, hold: Option<&Vec<TrustItem>>) -> Claimed {
    if !plain(args) {
        return Claimed::default();
    }
    // keyed by the folder as `fsx::norm` has it (a symlink or a trailing slash is the same folder)
    let cwd = crate::fsx::norm(&args.cwd).await;
    ahead.made(&cwd).await;
    let Some(spare) = ahead.take(&cwd) else { return Claimed::default() };
    if !fits(&spare, &cwd, args, hold) || behind(e, call, &spare).await {
        return Claimed { wt: None, over: Some(spare) };
    }
    let Ok(root) = e.repo(call, &spare.wt.root).await else { return Claimed { wt: None, over: Some(spare) } };
    let short = wisp_worktrees_core::naming::short_branch(&args.title, &args.session_id);
    let taken = root.rev_parse(call, &format!("refs/heads/{short}")).await.ok().flatten().is_some();
    let branch = wisp_worktrees_core::naming::branch_for(&args.title, &args.session_id, taken);
    if let Err(err) = root.branch_rename(call, &spare.wt.branch, &branch).await {
        tracing::debug!(error = %err.message, "worktrees: a spare's branch");
        return Claimed { wt: None, over: Some(spare) };
    }
    Claimed { wt: Some(Worktree { branch, created_at: e.clock.now_ms(), tidy: args.tidy, ..spare.wt }), over: None }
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
    fn a_spare_folder_says_when_it_was_made() {
        assert_eq!(made_at(&format!("/h/worktrees/wisp-{}", spare_id(0x1a2b))), Some(0x1a2b));
        for other in ["/h/worktrees/wisp-ahead-", "/h/worktrees/wisp-01a25a81", "/h/worktrees/wisp-ahead-zz"] {
            assert_eq!(made_at(other), None, "{other}");
        }
    }

    #[test]
    fn one_spare_is_made_per_folder_at_a_time() {
        let a = Ahead::default();
        assert!(a.typed("/r", 1));
        assert!(!a.typed("/r", 2), "being made");
        assert!(a.done("/r", Some(spare("/r"))).is_none());
        assert!(!a.typed("/r", 3), "there is one");
        assert!(a.take("/r").is_some());
        assert!(a.typed("/r", 4));
    }

    #[test]
    fn it_goes_a_while_after_the_last_typing() {
        let a = Ahead::default();
        a.typed("/r", 1);
        a.done("/r", Some(spare("/r")));
        a.typed("/r", 100_000);
        assert!(matches!(a.idle("/r", 1, KEEP_MS + 1), Idle::Wait(99_999)), "typed since");
        assert!(matches!(a.idle("/r", 2, i64::MAX), Idle::Gone), "another one's timer");
        assert!(matches!(a.idle("/r", 1, 100_000 + KEEP_MS), Idle::Over(_)));
        assert!(matches!(a.idle("/r", 1, 100_000 + KEEP_MS), Idle::Gone));
    }

    #[test]
    fn only_the_project_typed_for_last_keeps_one() {
        let a = Ahead::default();
        a.typed("/a", 1);
        a.done("/a", Some(spare("/a")));
        a.typed("/b", 2);
        assert_eq!(a.take_others("/b").len(), 1);
        a.typed("/c", 3);
        assert!(a.done("/b", Some(spare("/b"))).is_some(), "made too late: it goes");
        assert!(a.done("/c", Some(spare("/c"))).is_none());
    }
}
