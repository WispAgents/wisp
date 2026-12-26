//! A task's folder is measured when it's asked for: one in the project's own folder said "Not measured" for good, and a new
//! worktree did for as long as the computer was busy.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use wisp_kernel::{Call, Caller, CancellationToken};
use wisp_worktrees::cleanup::Cleanup;
use wisp_worktrees::{Engine, MemPort, WtSettings};
use wisp_worktrees_api::FolderSize;

fn cleanup(dir: &Path) -> Arc<Cleanup> {
    let git = wisp_git::service(wisp_proc::local(), None, Arc::new(|| 1_000_000), None);
    let engine = Engine::new(
        Arc::new(wisp_git::Service(git)),
        wisp_proc::local(),
        wisp_testkit::FakeClock::at(1_000_000).service(),
        dir.join("u/.wisp").to_string_lossy().into_owned(),
        dir.join("u").to_string_lossy().into_owned(),
        "macos",
        Vec::new(),
        CancellationToken::new(),
    );
    let port = MemPort::new(Vec::new(), WtSettings::default());
    port.short.store(true, std::sync::atomic::Ordering::Relaxed);
    Cleanup::new(Arc::new(engine), port, Call::new_root(Caller::user()))
}

async fn size(c: &Arc<Cleanup>, p: &Path) -> FolderSize {
    let p = p.to_string_lossy().into_owned();
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let f = c.folder(&p).await;
            if !f.measuring {
                return f;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("measured")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tasks_folder_is_measured_with_its_builds_wherever_it_works() {
    let dir = std::env::temp_dir().join(format!("wisp-wt-folder-{}", std::process::id()));
    let (repo, tree, plain) = (dir.join("u/code/web"), dir.join("u/.wisp/worktrees/web-1"), dir.join("u/Documents"));
    let scratch = dir.join("u/.wisp/scratch/1");
    std::fs::create_dir_all(&scratch).unwrap();
    for r in [&repo, &tree] {
        std::fs::create_dir_all(r.join("app/target/debug")).unwrap();
        std::fs::create_dir_all(r.join("src")).unwrap();
        std::fs::write(r.join("app/target/debug/big"), vec![1u8; 200_000]).unwrap();
        std::fs::write(r.join("src/a.rs"), vec![1u8; 50_000]).unwrap();
    }
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(tree.join(".git"), "gitdir: /x").unwrap();
    std::fs::create_dir_all(&plain).unwrap();
    let c = cleanup(&dir);

    assert_eq!(c.folder(&repo.to_string_lossy()).await, FolderSize { measuring: true, ..FolderSize::default() }, "answered at once");
    let f = size(&c, &repo).await;
    let (all, build) = (f.bytes.unwrap(), f.build.unwrap());
    assert!(build >= 200_000 && all >= build + 50_000, "{f:?}");
    assert!(!f.own, "the project's folder");
    assert_eq!(size(&c, &repo.join("src")).await, f, "a task further in has the same project");

    let t = size(&c, &tree).await;
    assert!(t.own && t.build.unwrap() >= 200_000, "a worktree has its size on a busy computer too: {t:?}");

    let s = size(&c, &scratch).await;
    assert!(s.own && s.bytes.is_some() && s.build == Some(0), "a folder wisp made for a task with no project: {s:?}");

    for p in [plain, dir.join("u"), dir.clone(), dir.join("u/.wisp"), dir.join("u/gone")] {
        assert_eq!(size(&c, &p).await, FolderSize::default(), "never measured: {p:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
