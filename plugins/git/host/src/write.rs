//! The writes of a repo handle. Each announces itself to `on_change` subscribers. Worktree adds and
//! removes take turns per repo (edge case Git 3); the user's checkout is only ever fast-forwarded.
//!
//! size-ok: every repo write takes the same per-repo turn and announces itself the same way

use std::path::{Path, PathBuf};
use std::sync::Arc;

use wisp_git_api::{
    Applied, ApplyRequest, CommitRequest, FetchRequest, Loses, PushRequest, StageRequest, Synced, WorktreeAdd, WorktreeEntry,
};
use wisp_git_core::{SNAPSHOT_ENV, porcelain};

use crate::error::{GitError, Result};
use crate::repo::Inner;
use crate::run::{Opts, args, check, read_args};

fn snapshot_env(index: &Path) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = SNAPSHOT_ENV.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    env.push(("GIT_INDEX_FILE".into(), index.to_string_lossy().into_owned()));
    env
}

impl Inner {
    /// A whole-remote fetch is shared while fresh (`max_age_ms`), and a second caller waits for the one
    /// in flight. Offline is fine: what we have is used. A refspec fetch always runs.
    pub async fn fetch(&self, req: FetchRequest) -> Result<()> {
        let remote = req.remote.unwrap_or_else(|| "origin".into());
        if let Some(spec) = req.refspec {
            let _ = self.git.exec(&self.dir, &args(&["fetch", "--quiet", &remote, &spec]), Opts::timeout(30)).await?;
        } else {
            let mut clock = self.shared.fetching.lock().await;
            let key = format!("{}\0{remote}", self.info.root);
            if !clock.due(&key, (self.now)(), i64::try_from(req.max_age_ms).unwrap_or(i64::MAX)) {
                return Ok(());
            }
            let _ = self.git.exec(&self.root, &args(&["fetch", "--quiet", &remote]), Opts::timeout(20)).await?;
        }
        self.notify("fetched");
        Ok(())
    }

    pub async fn worktree_add(&self, req: WorktreeAdd) -> Result<WorktreeEntry> {
        let _turn = self.shared.worktrees.lock().await;
        if let Some(parent) = Path::new(&req.path).parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        // several workers write the files (git uses them from 100 files up): a fifth faster on 2,000 files (ADR-0243)
        let mut a = args(&["-c", "checkout.workers=4", "worktree", "add", "--quiet"]);
        match &req.start {
            Some(start) => a.extend(args(&["--no-track", "-b", &req.branch, &req.path, start])),
            None => a.extend(args(&[&req.path, &req.branch])),
        }
        self.git.run(&self.root, &a, Opts::timeout(120)).await?;
        let head = self.git.quiet(Path::new(&req.path), &["rev-parse", "HEAD"]).await;
        self.notify("worktrees");
        Ok(WorktreeEntry { path: req.path, head, branch: req.branch, ..WorktreeEntry::default() })
    }

    /// Removes the worktree and its folder, then forgets what git calls prunable. A large `node_modules`
    /// takes a while: five minutes. git's refusal (a locked worktree, the main one) is the answer, and the folder
    /// stays; only a folder git doesn't know as a worktree (or one already gone) is removed by hand, and never the
    /// repo's own checkout or `.git` (the common one too, when this repo was opened at a linked worktree).
    pub async fn worktree_remove(&self, path: &str) -> Result<()> {
        let _turn = self.shared.worktrees.lock().await;
        let real = wisp_proc::canonical(path).await.ok();
        let root = wisp_proc::canonical(&self.root).await.unwrap_or_else(|_| self.root.clone());
        // the repo's own `.git` wherever this was opened (`<main>/.git` from a linked worktree), and the checkout it's in
        let common = match self.git.quiet(&self.root, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).await.trim() {
            "" => None,
            c => wisp_proc::canonical(c).await.ok(),
        };
        let main = common.as_deref().filter(|c| c.ends_with(".git")).and_then(std::path::Path::parent);
        if let Some(real) = &real
            && (root.starts_with(real)
                || real.starts_with(root.join(".git"))
                || common.as_deref().is_some_and(|c| c.starts_with(real) || real.starts_with(c))
                || main.is_some_and(|m| m.starts_with(real))
                || tokio::fs::metadata(real.join(".git")).await.is_ok_and(|m| m.is_dir()))
        {
            return Err(GitError::Refused(format!("{path} is a repository's own checkout, not a worktree: it is never removed.")));
        }
        // saves an interrupted Ship set aside live in the worktree's own git dir, which the removal deletes: put back
        // first (an older copy of a save the folder has newer is dropped), and only what wouldn't move keeps the
        // worktree: another try or deleting the folder clears that. Only the worktree's own (its top is the folder): a
        // stray folder inside another checkout would find that checkout's
        if let Some(real) = &real {
            let top = self.git.quiet(real, &["rev-parse", "--show-toplevel"]).await;
            let own = !top.trim().is_empty() && wisp_proc::canonical(top.trim()).await.is_ok_and(|t| &t == real);
            if own && let Some(aside) = crate::catch_up::restore_aside(&self.git, real, false).await {
                return Err(GitError::Refused(format!(
                    "{path} has history saves an interrupted Ship set aside that couldn't be put back: they are in {}. Try again, or delete that folder to drop them.",
                    aside.display()
                )));
            }
        }
        let r = self.git.exec(&self.root, &args(&["worktree", "remove", "--force", path]), Opts::timeout(300)).await?;
        if let Err(e) = check(&r) {
            let why = r.stderr_text();
            if real.is_some() && !why.contains("is not a working tree") {
                return Err(e);
            }
        }
        match tokio::fs::remove_dir_all(path).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        let _ = self.git.exec(&self.root, &args(&["worktree", "prune"]), Opts::timeout(60)).await?;
        self.notify("worktrees");
        Ok(())
    }

    pub async fn worktree_prune(&self) -> Result<()> {
        let _turn = self.shared.worktrees.lock().await;
        let _ = self.git.exec(&self.root, &args(&["worktree", "prune"]), Opts::timeout(60)).await?;
        Ok(())
    }

    /// Only the paths git has something for move (v1 stageFile). Paths are Changes' frame: relative to
    /// `dir`, the subfolder a monorepo checkout was opened at (git's pathspecs are relative to it too).
    pub async fn stage(&self, req: StageRequest) -> Result<bool> {
        let list: Vec<&str> = req.paths.iter().map(String::as_str).filter(|p| !p.is_empty()).collect();
        let has = if req.unstage {
            porcelain::paths(&self.git.quiet(&self.dir, &["diff", "--relative", "--cached", "--name-only", "--no-renames", "-z"]).await)
        } else {
            let mut v = porcelain::paths(&self.git.quiet(&self.dir, &["diff", "--relative", "--name-only", "--no-renames", "-z"]).await);
            v.extend(porcelain::paths(&self.git.quiet(&self.dir, &["ls-files", "--others", "--exclude-standard", "-z"]).await));
            v
        };
        let go: Vec<&str> = list.into_iter().filter(|p| has.iter().any(|h| h == p)).collect();
        if go.is_empty() {
            return Ok(false);
        }
        let mut a = if req.unstage { args(&["restore", "--staged", "--"]) } else { args(&["add", "-A", "--"]) };
        a.extend(go.iter().map(|s| (*s).to_owned()));
        self.git.run(&self.dir, &a, Opts::timeout(60)).await?;
        self.notify("status");
        Ok(true)
    }

    /// `git apply` from stdin: as it is, else (with `three_way`) a three-way merge against the blobs it
    /// came from; conflicts are the files left with markers.
    pub async fn apply(&self, req: ApplyRequest) -> Result<Applied> {
        if req.patch.trim().is_empty() {
            return Ok(Applied::default());
        }
        let run = |three: bool| {
            let mut a = args(&["apply", "--binary", "--whitespace=nowarn"]);
            if req.cached {
                a.push("--cached".into());
            }
            if req.reverse {
                a.push("-R".into());
            }
            if three {
                a.push("--3way".into());
            }
            a.push("-".into());
            let o =
                Opts { input: Some(req.patch.clone().into_bytes()), timeout: Some(std::time::Duration::from_secs(120)), ..Opts::default() };
            async move { self.git.run(&self.dir, &a, o).await }
        };
        let first = run(false).await;
        if first.is_ok() || !req.three_way {
            self.notify("status");
            return Ok(match first {
                Ok(_) => Applied { applied: true, ..Applied::default() },
                Err(e) => Applied { error: Some(e.to_string()), ..Applied::default() },
            });
        }
        let out = match run(true).await {
            Ok(_) => Applied { applied: true, merged: true, ..Applied::default() },
            Err(e) => {
                let conflicts =
                    porcelain::paths(&self.git.quiet(&self.dir, &["diff", "--relative", "--name-only", "--diff-filter=U"]).await);
                if conflicts.is_empty() {
                    Applied { error: Some(e.to_string()), ..Applied::default() }
                } else {
                    Applied { applied: true, conflicts, ..Applied::default() }
                }
            }
        };
        self.notify("status");
        Ok(out)
    }

    /// The new commit's sha, or None when nothing was staged (a merge's conclusion always commits).
    pub async fn commit(&self, req: CommitRequest) -> Result<Option<String>> {
        if req.all {
            self.git.run(&self.dir, &args(&["add", "-A"]), Opts::timeout(120)).await?;
        }
        if !req.no_edit {
            let r = self.git.exec(&self.dir, &args(&["diff", "--cached", "--quiet"]), Opts::default()).await?;
            match r.exit.code {
                Some(0) => return Ok(None),
                Some(1) => {}
                _ => crate::run::check(&r)?,
            }
        }
        let mut a = args(&["commit", "--quiet"]);
        if req.no_verify {
            a.push("--no-verify".into());
        }
        if req.no_edit {
            a.push("--no-edit".into());
        } else {
            let message = req.message.trim();
            if message.is_empty() {
                return Err(GitError::Refused("A commit message is required.".into()));
            }
            a.extend(args(&["-m", message]));
            if !req.body.trim().is_empty() {
                a.extend(args(&["-m", req.body.trim()]));
            }
        }
        self.git.run(&self.dir, &a, Opts::timeout(120)).await?;
        let sha = self.git.read(&self.dir, &["rev-parse", "HEAD"]).await?;
        self.notify("head");
        Ok(Some(sha))
    }

    pub async fn push(&self, req: PushRequest) -> Result<()> {
        let mut a = args(&["push", "--quiet"]);
        if req.set_upstream {
            a.push("-u".into());
        }
        a.push(req.remote.clone());
        if req.delete {
            a.push("--delete".into());
        }
        a.push(req.refspec.clone());
        self.git.run(&self.dir, &a, Opts::timeout(120)).await?;
        self.notify("branches");
        Ok(())
    }

    pub async fn branch_rename(&self, from: &str, to: &str) -> Result<()> {
        self.git.run(&self.root, &args(&["branch", "-m", from, to]), Opts::default()).await?;
        self.notify("branches");
        Ok(())
    }

    pub async fn branch_delete(&self, name: &str) -> Result<bool> {
        let r = self.git.exec(&self.root, &args(&["branch", "-D", name]), Opts::default()).await?;
        if r.exit.success() {
            self.notify("branches");
        }
        Ok(r.exit.success())
    }

    /// Fast-forwards the user's `base` to origin's (edge case Git 8): `merge --ff-only` when it is
    /// checked out, else the ref is moved with a fast-forward-only fetch. Never anything more.
    pub async fn sync_base(&self, base: &str) -> Result<Synced> {
        let go = async {
            self.git.run(&self.root, &args(&["fetch", "--quiet", "origin"]), Opts::timeout(60)).await?;
            let current = self.git.quiet(&self.root, &["symbolic-ref", "--quiet", "--short", "HEAD"]).await;
            if current == base {
                self.git.run(&self.root, &args(&["merge", "--ff-only", "--quiet", &format!("origin/{base}")]), Opts::default()).await?;
            } else {
                self.git.run(&self.root, &args(&["fetch", "--quiet", "origin", &format!("{base}:{base}")]), Opts::timeout(60)).await?;
            }
            Ok::<(), GitError>(())
        };
        let out = match go.await {
            Ok(()) => Synced { ok: true, text: format!("Local {base} is up to date with origin/{base}.") },
            // one line, in words, the files named (audit A #16: the toast stopped at git's colon)
            Err(e) => Synced { ok: false, text: wisp_git_api::not_updated(base, &e.to_string()) },
        };
        self.notify("branches");
        Ok(out)
    }

    /// The folder as it is (untracked included, ignored not) as a commit on top of HEAD that no branch
    /// points at, through a temporary index: the user's index and folder are only read. None when it
    /// is HEAD's tree, or outside a repo with commits.
    pub async fn snapshot(self: &Arc<Self>) -> Result<Option<String>> {
        // one call for the three: each one is a process, and a turn waits for all of them
        let what = ["rev-parse", "--absolute-git-dir", "HEAD^{commit}", "HEAD^{tree}"];
        // beside it: whether the folder is still what the last snapshot holds, which is then this one too
        let (asked, last) = tokio::join!(self.git.quiet(&self.dir, &what), self.unchanged());
        let mut lines = asked.lines();
        let (Some(git_dir), Some(head), Some(head_tree)) = (lines.next(), lines.next(), lines.next()) else {
            // no commit yet: nothing to keep. With one, a turn must not pass HEAD off as the folder's checkpoint
            return match self.rev_parse("HEAD").await? {
                None => Ok(None),
                Some(_) => Err(GitError::Refused("git couldn't read this folder's HEAD and git dir".into())),
            };
        };
        if let Some(last) = last.filter(|l| l.head == head) {
            return Ok(last.commit.clone());
        }
        let git_dir = PathBuf::from(git_dir);
        // a new task's folder is a fresh checkout: one `status` says so, sparing the copied index and its tree
        if self.shared.first_snapshot(&git_dir) && self.is_clean().await {
            self.warm(git_dir);
            return Ok(None);
        }
        let from = self.index_stamp(&git_dir).await;
        let index = temp_index();
        let made = self.commit_through(&git_dir, &index, head, head_tree).await;
        if let Ok(commit) = &made {
            self.keep_last(&git_dir, &index, from, head, commit.clone()).await;
        }
        let _ = tokio::fs::remove_file(&index).await;
        self.warm(git_dir);
        made
    }

    /// The folder's tree through `index`, as a commit on `head`; None when it is `head`'s own tree.
    async fn commit_through(&self, git_dir: &Path, index: &Path, head: &str, head_tree: &str) -> Result<Option<String>> {
        let tree = self.tree_in(git_dir, index).await?;
        if tree == head_tree {
            return Ok(None);
        }
        let o = Opts { env: SNAPSHOT_ENV.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(), ..Opts::default() };
        let sha = self.git.run(&self.dir, &args(&["commit-tree", &tree, "-p", head, "-m", "wisp: work in progress"]), o).await;
        sha.map(Some)
    }

    /// Nothing staged, edited or untracked, whatever the user's `status.*` settings hide. A status that fails is a no.
    async fn is_clean(&self) -> bool {
        let status = ["status", "--porcelain", "-z", "--untracked-files=normal", "--ignore-submodules=none"];
        self.git.read(&self.dir, &status).await.is_ok_and(|out| out.is_empty())
    }

    /// The folder back as `to` has it, the branch back at `head` (see `Repo::restore`). Untracked files `to`
    /// doesn't hold are removed first (`read-tree -u` leaves untracked files alone); then the tree is read
    /// into the index and the folder, and a mixed reset puts the index and the branch at `head`, so what
    /// was untracked then is untracked again. All of it in this checkout's own folder (`top`): a task's worktree,
    /// never the repository's main checkout (`root`), which audit A tasks #1 found reset, its untracked files gone.
    pub async fn restore(&self, to: &str, head: &str) -> Result<()> {
        let Some(to) = self.rev_parse(to).await? else {
            return Err(GitError::Refused(format!("no checkpoint {to} in this repo")));
        };
        let Some(head) = self.rev_parse(head).await? else {
            return Err(GitError::Refused(format!("no commit {head} in this repo")));
        };
        let root = std::path::Path::new(&self.info.top).to_path_buf();
        let held = self.git.raw(&root, &["ls-tree", "-r", "-z", "--name-only", &to]).await?;
        let held: std::collections::HashSet<&[u8]> = held.split(|b| *b == 0).filter(|p| !p.is_empty()).collect();
        let loose = self.git.raw(&root, &["ls-files", "-z", "--others", "--exclude-standard"]).await?;
        for p in loose.split(|b| *b == 0).filter(|p| !p.is_empty() && !held.contains(p)) {
            let rel = String::from_utf8_lossy(p).into_owned();
            if rel.split('/').any(|c| c == "..") {
                continue;
            }
            let _ = tokio::fs::remove_file(root.join(&rel)).await;
        }
        self.git.run(&root, &args(&["read-tree", "--reset", "-u", &to]), Opts::default()).await?;
        self.git.run(&root, &args(&["reset", "--quiet", "--mixed", &head]), Opts::default()).await?;
        // the folder is what it was: whoever counts it (the task head's Changes figures) counts it again
        self.notify("status");
        Ok(())
    }

    /// What `restore(to, head)` would lose of the folder and the branch as they are now.
    pub async fn restore_loses(&self, to: &str, head: &str) -> Result<Loses> {
        if self.rev_parse(to).await?.is_none() || self.rev_parse(head).await?.is_none() {
            return Err(GitError::Refused(format!("no checkpoint {to} in this repo")));
        }
        let Some(tree) = self.work_tree().await? else {
            return Err(GitError::Refused("this repo has no commit".into()));
        };
        let out = self.git.raw(&self.dir, &["diff", "--name-only", "-z", "--no-renames", "--no-ext-diff", to, &tree]).await?;
        let files = out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
        let commits = self.count(&format!("{head}..HEAD")).await?.unwrap_or(0);
        let mine = self.git.read(&self.dir, &["rev-list", "--count", "HEAD", "--not", head, "--remotes"]).await?;
        let mine: u32 = mine.trim().parse().unwrap_or(0);
        Ok(Loses { files, commits, pushed: commits.saturating_sub(mine), moved: !self.is_ancestor(head, "HEAD").await? })
    }

    /// A binary patch of the folder against `base`, untracked included; "" when nothing changed.
    pub async fn patch(&self, base: &str) -> Result<String> {
        let Some(tree) = self.work_tree().await? else {
            return Ok(String::new());
        };
        let out = self.git.raw(&self.dir, &["diff", "--binary", "--no-color", "--no-ext-diff", "--full-index", base, &tree]).await?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// The tree of the folder as it is, written through a temporary index seeded from the user's (a plain
    /// read, no lock): its stat cache spares `add` re-hashing every tracked file. A copy git can't read
    /// (no index yet, a failed copy) falls back to HEAD's tree, re-hashed whole.
    async fn work_tree(&self) -> Result<Option<String>> {
        if self.rev_parse("HEAD").await?.is_none() {
            return Ok(None);
        }
        let git_dir = self.git.quiet(&self.dir, &["rev-parse", "--absolute-git-dir"]).await;
        self.tree_through(Path::new(&git_dir)).await.map(Some)
    }

    async fn tree_through(&self, git_dir: &Path) -> Result<String> {
        let index = temp_index();
        let tree = self.tree_in(git_dir, &index).await;
        let _ = tokio::fs::remove_file(&index).await;
        tree
    }

    /// The folder's tree, written through `index` (made here, left for the caller to remove).
    async fn tree_in(&self, git_dir: &Path, index: &Path) -> Result<String> {
        let o = || Opts { env: snapshot_env(index), timeout: Some(std::time::Duration::from_secs(120)), ..Opts::default() };
        let seeded = !git_dir.as_os_str().is_empty()
            && wisp_proc::copy_index(self.seed(git_dir).await, index.to_path_buf()).await
            && self.git.run(&self.dir, &args(&["add", "-A"]), o()).await.is_ok();
        if !seeded {
            let _ = tokio::fs::remove_file(index).await;
            self.git.run(&self.dir, &args(&["read-tree", "HEAD"]), o()).await?;
            self.git.run(&self.dir, &args(&["add", "-A"]), o()).await?;
        }
        self.git.run(&self.dir, &read_args(&["write-tree"]), o()).await
    }
}

fn temp_index() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("wisp-index-{}-{}", std::process::id(), wisp_kernel::ids::uuid7()))
}
