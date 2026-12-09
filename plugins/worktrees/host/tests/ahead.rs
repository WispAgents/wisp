//! A worktree made ahead (ADR-0198) over real repos in temp folders and the real git service: Send takes it under the
//! task's own branch, a base that moved since makes a fresh one instead (the spare goes), and spares a stopped server
//! left behind go when the project's next is made.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use wisp_kernel::{Call, Caller, CancellationToken};
use wisp_worktrees::Engine;
use wisp_worktrees::ahead::{self, Ahead};
use wisp_worktrees_api::CreateArgs;

static N: AtomicU32 = AtomicU32::new(0);

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tmp(name: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("wisp-wta-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Tmp(wisp_proc::canonical_blocking(&d).unwrap())
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(dir).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// `<t>/src/app` on `main`, one commit, no remote.
fn repo(t: &Tmp) -> PathBuf {
    let dir = t.0.join("src/app");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    for (k, v) in [("user.email", "qa@wisp.test"), ("user.name", "QA"), ("commit.gpgsign", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    dir
}

fn engine(t: &Tmp) -> Engine {
    let git = wisp_git::service(wisp_proc::local(), None, Arc::new(|| 1_000_000), None);
    Engine::new(
        Arc::new(wisp_git::Service(git)),
        wisp_proc::local(),
        wisp_testkit::FakeClock::at(1_000_000).service(),
        t.0.join("h").to_string_lossy().into_owned(),
        t.0.join("u").to_string_lossy().into_owned(),
        "macos",
        Vec::new(),
        CancellationToken::new(),
    )
}

fn user() -> Call {
    Call::new_root(Caller::user())
}

fn task(root: &Path, id: &str) -> CreateArgs {
    CreateArgs { session_id: id.into(), cwd: root.to_string_lossy().into_owned(), title: "Fix the login".into(), ..CreateArgs::default() }
}

fn branches(root: &Path) -> String {
    git(root, &["branch", "--format=%(refname:short)"])
}

/// Send takes the spare: the same folder, its branch renamed to the task's, checked out there.
#[tokio::test]
async fn send_takes_the_worktree_made_ahead_under_its_own_branch() {
    let t = tmp("take");
    let root = repo(&t);
    let e = engine(&t);
    let call = user();
    // keyed as `warm` keys it (on Windows `join("src/app")` mixes separators)
    let cwd = wisp_worktrees::fsx::norm(&root.to_string_lossy()).await;
    let st = Arc::new(Ahead::default());
    assert!(st.begin(&cwd));
    let spare = ahead::make(&e, &call, &cwd, "auto", None).await.expect("a spare");
    assert!(spare.wt.path.contains("-ahead-"), "{}", spare.wt.path);
    assert!(Path::new(&spare.wt.path).join("a.txt").exists());
    st.done(&cwd, Some(spare.clone()));

    let wt = ahead::claim(&e, &st, &call, &task(&root, "01a2b3c4d5e6"), None).await.expect("taken");
    assert_eq!(wt.path, spare.wt.path, "the folder made ahead");
    assert!(wt.branch.starts_with("wisp/fix-the-login-"), "{}", wt.branch);
    assert_eq!(git(Path::new(&wt.path), &["symbolic-ref", "--short", "HEAD"]), wt.branch, "checked out under its new name");
    assert!(!branches(&root).contains("wisp/ahead-"), "no spare branch left: {}", branches(&root));
    assert!(st.take(&cwd).is_none(), "taken once");
}

/// The base moved since the spare was made: Send gets none (a fresh one is made from where the base is now), and the
/// spare's folder and branch go.
#[tokio::test]
async fn a_spare_behind_its_base_goes() {
    let t = tmp("moved");
    let root = repo(&t);
    let e = engine(&t);
    let call = user();
    // keyed as `warm` keys it (on Windows `join("src/app")` mixes separators)
    let cwd = wisp_worktrees::fsx::norm(&root.to_string_lossy()).await;
    let st = Arc::new(Ahead::default());
    let spare = ahead::make(&e, &call, &cwd, "auto", None).await.expect("a spare");
    st.done(&cwd, Some(spare.clone()));
    std::fs::write(root.join("b.txt"), "two\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "more"]);

    assert!(ahead::claim(&e, &st, &call, &task(&root, "01a2b3c4d5e7"), None).await.is_none());
    assert!(!Path::new(&spare.wt.path).exists(), "its folder went");
    assert!(!branches(&root).contains("wisp/ahead-"), "and its branch: {}", branches(&root));
}

/// A fork (or anything but a plain new task from its folder) never takes it, and the spare goes.
#[tokio::test]
async fn a_fork_never_takes_the_spare() {
    let t = tmp("fork");
    let root = repo(&t);
    let e = engine(&t);
    let call = user();
    // keyed as `warm` keys it (on Windows `join("src/app")` mixes separators)
    let cwd = wisp_worktrees::fsx::norm(&root.to_string_lossy()).await;
    let st = Arc::new(Ahead::default());
    let spare = ahead::make(&e, &call, &cwd, "auto", None).await.expect("a spare");
    st.done(&cwd, Some(spare.clone()));
    let fork = CreateArgs { from: Some(cwd.clone()), ..task(&root, "01a2b3c4d5e8") };
    assert!(ahead::claim(&e, &st, &call, &fork, None).await.is_none());
    assert!(!Path::new(&spare.wt.path).exists());
}

/// A spare a stopped server left (in no map) goes, folder and branch, when the project's next one is made.
#[tokio::test]
async fn a_spare_left_by_a_stopped_server_goes() {
    let t = tmp("left");
    let root = repo(&t);
    let e = engine(&t);
    let call = user();
    // keyed as `warm` keys it (on Windows `join("src/app")` mixes separators)
    let cwd = wisp_worktrees::fsx::norm(&root.to_string_lossy()).await;
    let old = ahead::make(&e, &call, &cwd, "auto", None).await.expect("a spare");
    let task_wt = e.create(&call, &task(&root, "01a2b3c4d5e9"), None, &[]).await.unwrap().expect("a task's");
    ahead::drop_left(&e, &call, &cwd, &[]).await;
    assert!(!Path::new(&old.wt.path).exists(), "the leftover spare went");
    assert!(!branches(&root).contains("wisp/ahead-"), "{}", branches(&root));
    assert!(Path::new(&task_wt.path).exists(), "a task's folder stays");
}
