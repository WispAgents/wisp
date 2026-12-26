//! git.service@1 and the git.* commands on real repos (v1 test/stage.test.js, test/hunks.test.js,
//! test/overlaps.test.js, test/clone.test.js, and docs/v1-edge-cases.md → Git).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::range_plus_one,
    clippy::format_push_string,
    clippy::needless_pass_by_value,
    clippy::needless_lifetimes,
    clippy::elidable_lifetime_names,
    clippy::option_option,
    clippy::doc_markdown,
    clippy::map_unwrap_or,
    clippy::format_collect
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use wisp_git_api::commands::{ChangesArgs, CommitArgs, RevertArgs, StageArgs};
use wisp_git_api::{Body, Changes, CloneRequest, GitService, MergeTree, WorktreeAdd};
use wisp_git_core::hunks::{hunk_key, hunks_of};

fn files(c: &Changes) -> &[wisp_git_api::FileDiff] {
    match &c.body {
        Body::Inline { files } => files,
        Body::Blob { .. } => panic!("inline expected"),
    }
}

fn edit(dir: &std::path::Path) {
    let mut lines: Vec<String> = (1..=30).map(|i| format!("line {i}")).collect();
    lines[1] = "LINE 2".into();
    lines[24] = "LINE 25".into();
    write(dir, "a.txt", &format!("{}\n", lines.join("\n")));
    write(dir, "new.txt", "hi\n");
}

#[tokio::test]
async fn every_method_checks_its_permission_first() {
    let t = tmp("perm");
    let dir = repo(&t);
    let (_, s) = service();
    let o = owner();
    assert!(s.repo(&stranger(), &o, dir.to_str().unwrap()).await.is_err(), "git:repo refused");
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    let st = stranger();
    assert_eq!(r.status(&st).await.unwrap_err().code, wisp_kernel::Code::Forbidden);
    assert!(r.commit(&st, wisp_git_api::CommitRequest { message: "x".into(), all: true, ..Default::default() }).await.is_err());
    assert!(r.worktree_add(&st, WorktreeAdd::default()).await.is_err());
    assert!(r.on_change(&st, &o, Arc::new(|_| {})).is_err());
    // every trait method is in the permission table
    for m in [
        "status",
        "changes",
        "change_stats",
        "diff",
        "worktree_add",
        "worktree_remove",
        "commit",
        "push",
        "sync_base",
        "on_change",
        "touch",
    ] {
        assert!(wisp_git_api::permission(m).is_some(), "{m}");
    }
}

#[tokio::test]
async fn a_handle_is_cached_per_path_and_released_with_its_owner_scope() {
    let t = tmp("cache");
    let dir = repo(&t);
    let (svc, s) = service();
    let (a, b) = (owner(), owner());
    let r1 = s.repo(&user(), &a, dir.to_str().unwrap()).await.unwrap();
    let r2 = s.repo(&user(), &b, dir.join(".").to_str().unwrap()).await.unwrap();
    assert_eq!(r1.info(), r2.info());
    assert_eq!(svc.cached(), 1);
    a.cancel();
    tokio::task::yield_now().await;
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert_eq!(svc.cached(), 1, "b still holds it");
    b.cancel();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert_eq!(svc.cached(), 0);
    let o = owner();
    assert!(s.repo(&user(), &o, t.0.to_str().unwrap()).await.is_err(), "outside a repo: not found");
}

#[tokio::test]
async fn status_and_info_from_a_subfolder() {
    let t = tmp("status");
    let dir = repo(&t);
    write(&dir, "sub/x.txt", "x\n");
    write(&dir, "a.txt", "changed\n");
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.join("sub").to_str().unwrap()).await.unwrap();
    assert_eq!(r.info().sub, "sub", "a launch from a subfolder keeps it (edge case Git 5)");
    assert_eq!(r.info().root, dir.display().to_string());
    let st = r.status(&user()).await.unwrap();
    assert_eq!((st.branch.as_str(), st.dirty()), ("main", 2));
    assert_eq!(st.upstream.as_deref(), Some("origin/main"));
    assert!(st.head.len() >= 40);
}

/// Edge case Git 4: origin/HEAD, origin/main, origin/master, else HEAD with no remote; no commits: None.
#[tokio::test]
async fn base_order() {
    let t = tmp("base");
    let dir = repo(&t);
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    let b = r.base(&user(), true).await.unwrap().unwrap();
    assert_eq!((b.reference.as_str(), b.branch.as_str(), b.remote.as_deref()), ("origin/main", "main", Some("origin")));
    let lone = t.0.join("lone");
    std::fs::create_dir_all(&lone).unwrap();
    git(&lone, &["init", "-q", "-b", "trunk"]);
    let r = s.repo(&user(), &o, lone.to_str().unwrap()).await.unwrap();
    assert_eq!(r.base(&user(), false).await.unwrap(), None, "a repo with no commits gets no worktree");
    write(&lone, "f", "1");
    git(&lone, &["add", "-A"]);
    git(&lone, &["-c", "user.email=a@b", "-c", "user.name=a", "commit", "-q", "-m", "x"]);
    let b = r.base(&user(), false).await.unwrap().unwrap();
    assert_eq!((b.branch.as_str(), b.remote), ("trunk", None));
}

/// Edge case Git 10: from the merge-base, untracked whole, generated flagged; a later base commit is
/// never the work's.
#[tokio::test]
async fn changes_from_the_merge_base_with_untracked_and_stage_state() {
    let t = tmp("changes");
    let dir = repo(&t);
    git(&dir, &["checkout", "-q", "-b", "wisp/x"]);
    edit(&dir);
    write(&dir, "Cargo.lock", "lock\n");
    let (svc, _) = service();
    let args = ChangesArgs {
        path: dir.display().to_string(),
        base: "origin/main".into(),
        reveal: vec![],
        mask: true,
        stage_state: true,
        inline: true,
        ..Default::default()
    };
    let c = wisp_git::commands::changes(&svc, args.clone()).await.unwrap().unwrap();
    let paths: Vec<&str> = files(&c).iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["Cargo.lock", "a.txt", "new.txt"]);
    let a = &files(&c)[1];
    assert_eq!((a.add, a.del, hunks_of(&a.rows).len()), (2, 2, 2));
    assert_eq!(a.hunk_stage.as_ref().map(Vec::len), Some(2));
    assert!(files(&c)[0].generated);
    assert_eq!(files(&c)[2].unstaged, Some(true), "untracked counts as unstaged");
    assert_eq!(c.base, "origin/main");
    // stats_only returns the exact same file stats without serialising diff rows or running stage reads
    let summary = wisp_git::commands::changes(&svc, ChangesArgs { stats_only: true, ..args }).await.unwrap().unwrap();
    assert_eq!(summary.stats, c.stats);
    assert!(files(&summary).is_empty());
    assert_eq!(summary.staged, None);
}

/// The task head's figures come from `--numstat` (`Repo::change_stats`), never a full diff read and thrown away: the
/// same counts, statuses and order as the full read, over a commit past the base, a rename, a delete, a binary, a
/// generated file, a staged edit and untracked files.
#[tokio::test]
async fn change_stats_from_numstat_are_the_full_reads_counts() {
    let t = tmp("numstat");
    let dir = repo(&t);
    let body: String = (1..=40).map(|i| format!("keep {i}\n")).collect();
    write(&dir, "moved.txt", &body);
    write(&dir, "gone.txt", "bye\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "more"]);
    git(&dir, &["push", "-q", "origin", "main"]);
    git(&dir, &["checkout", "-q", "-b", "wisp/n"]);
    edit(&dir);
    git(&dir, &["mv", "moved.txt", "renamed.txt"]);
    git(&dir, &["rm", "-q", "gone.txt"]);
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-q", "-m", "work"]);
    std::fs::write(dir.join("pic.bin"), [0u8, 1, 2, 0, 3]).unwrap();
    write(&dir, "dist/out.js", "x\ny\n");
    write(&dir, "a b.txt", "spaced\n");
    let (svc, s) = service();
    let args = ChangesArgs { path: dir.display().to_string(), base: "origin/main".into(), inline: true, ..Default::default() };
    let full = wisp_git::commands::changes(&svc, args.clone()).await.unwrap().unwrap();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    let stats = r.change_stats(&user(), "origin/main").await.unwrap().unwrap();
    assert_eq!(stats, full.stats);
    let paths: Vec<&str> = stats.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a b.txt", "a.txt", "dist/out.js", "gone.txt", "new.txt", "pic.bin", "renamed.txt"]);
    assert_eq!(stats.iter().map(|f| f.status).collect::<String>(), "AMADAAR");
    assert!(stats[5].binary && stats[2].generated);
    // the command's stats-only answer is the same read
    let only = wisp_git::commands::changes(&svc, ChangesArgs { stats_only: true, ..args }).await.unwrap().unwrap();
    assert_eq!(only.stats, full.stats);
    assert_eq!(r.change_stats(&stranger(), "origin/main").await.unwrap_err().code, wisp_kernel::Code::Forbidden);
}

/// Diffs on demand: a read with `rowsMax` sends rows up to it and holds the rest (counts and stage state kept); a held
/// file's own read (`only`, a renamed file's old path with it) gives the rows the full read has, as a rename still.
#[tokio::test]
async fn rows_past_rows_max_are_held_and_a_held_files_own_read_matches_the_full_read() {
    let t = tmp("held");
    let dir = repo(&t);
    let body: String = (1..=40).map(|i| format!("keep {i}\n")).collect();
    write(&dir, "moved.txt", &body);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "more"]);
    git(&dir, &["push", "-q", "origin", "main"]);
    git(&dir, &["checkout", "-q", "-b", "wisp/h"]);
    edit(&dir);
    git(&dir, &["mv", "moved.txt", "renamed.txt"]);
    write(&dir, "renamed.txt", &body.replace("keep 20\n", "kept 20\n"));
    let (svc, _) = service();
    let args =
        ChangesArgs { path: dir.display().to_string(), base: "origin/main".into(), stage_state: true, inline: true, ..Default::default() };
    let full = wisp_git::commands::changes(&svc, args.clone()).await.unwrap().unwrap();
    let a_rows = files(&full).iter().find(|f| f.path == "a.txt").unwrap().rows.len();
    // room for a.txt's rows only: new.txt (untracked) and renamed.txt come held, their counts and stage state kept
    let held = wisp_git::commands::changes(&svc, ChangesArgs { rows_max: Some(u32::try_from(a_rows).unwrap()), ..args.clone() })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(held.stats, full.stats);
    let look: Vec<(&str, bool, bool)> = files(&held).iter().map(|f| (f.path.as_str(), f.held, f.rows.is_empty())).collect();
    assert_eq!(look, [("a.txt", false, false), ("new.txt", true, true), ("renamed.txt", true, true)]);
    for (h, f) in files(&held).iter().zip(files(&full)) {
        assert_eq!((h.add, h.del, h.status, h.staged, h.unstaged), (f.add, f.del, f.status, f.staged, f.unstaged), "{}", f.path);
    }
    // each held file's own read: the full read's rows and hunk stage; the rename stays one (its old path asked too)
    for (path, from) in [("new.txt", None), ("renamed.txt", Some("moved.txt"))] {
        let only: Vec<String> = std::iter::once(path).chain(from).map(String::from).collect();
        let one = wisp_git::commands::changes(&svc, ChangesArgs { only, ..args.clone() }).await.unwrap().unwrap();
        let want = files(&full).iter().find(|f| f.path == path).unwrap();
        let got: Vec<&wisp_git_api::FileDiff> = files(&one).iter().collect();
        assert_eq!(got.len(), 1, "{path}: only it");
        assert_eq!(
            (&got[0].rows, &got[0].from, got[0].status, &got[0].hunk_stage),
            (&want.rows, &want.from, want.status, &want.hunk_stage),
            "{path}"
        );
        assert!(!got[0].held);
    }
}

/// QA r1 #3: Changes on a task with no repo (a scratch folder) was refused with "<path> isn’t in a git repo", which
/// the app showed as an error toast with the internal path. No repo is a normal answer: none (git can't tell).
#[tokio::test]
async fn changes_in_a_folder_with_no_repo_is_none_not_an_error() {
    let t = tmp("norepo");
    let dir = t.0.join("scratch");
    std::fs::create_dir_all(&dir).unwrap();
    let (svc, _) = service();
    let a = ChangesArgs {
        path: dir.display().to_string(),
        base: "HEAD".into(),
        reveal: vec![],
        mask: true,
        stage_state: true,
        inline: true,
        ..Default::default()
    };
    assert_eq!(wisp_git::commands::changes(&svc, a).await.unwrap(), None);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // v1's stage round trip, step by step
async fn stage_a_hunk_unstage_it_commit_and_refuse_a_stale_key() {
    let t = tmp("stage");
    let dir = repo(&t);
    edit(&dir);
    let (svc, _) = service();
    let d = dir.display().to_string();
    let a = ChangesArgs {
        path: d.clone(),
        base: "HEAD".into(),
        reveal: vec![],
        mask: false,
        stage_state: true,
        inline: true,
        ..Default::default()
    };
    let c = wisp_git::commands::changes(&svc, a).await.unwrap().unwrap();
    let a = files(&c).iter().find(|f| f.path == "a.txt").unwrap().clone();
    let key1 = hunk_key(&hunks_of(&a.rows)[1].rows);
    let stale = wisp_git::commands::stage(
        &svc,
        StageArgs { dir: d.clone(), base: "HEAD".into(), path: "a.txt".into(), hunk: Some(0), key: Some(key1.clone()), unstage: false },
    )
    .await;
    assert!(stale.unwrap_err().to_string().contains("changed since you looked"));
    wisp_git::commands::stage(
        &svc,
        StageArgs { dir: d.clone(), base: "HEAD".into(), path: "a.txt".into(), hunk: Some(1), key: Some(key1), unstage: false },
    )
    .await
    .unwrap();
    let cached = git(&dir, &["diff", "--cached"]);
    assert!(cached.contains("+LINE 25") && !cached.contains("+LINE 2\n"));
    let again = wisp_git::commands::stage(
        &svc,
        StageArgs { dir: d.clone(), base: "HEAD".into(), path: "a.txt".into(), hunk: Some(1), key: None, unstage: false },
    )
    .await;
    assert!(again.unwrap_err().to_string().contains("nothing left to stage"));
    wisp_git::commands::stage(
        &svc,
        StageArgs { dir: d.clone(), base: "HEAD".into(), path: "a.txt".into(), hunk: Some(1), key: None, unstage: true },
    )
    .await
    .unwrap();
    assert_eq!(git(&dir, &["diff", "--cached"]), "");
    let nothing = wisp_git::commands::commit(&svc, CommitArgs { dir: d.clone(), message: "x".into(), all: false }).await;
    assert!(nothing.unwrap_err().to_string().contains("Nothing is staged"));
    wisp_git::commands::stage(
        &svc,
        StageArgs { dir: d.clone(), base: "HEAD".into(), path: "new.txt".into(), hunk: None, key: None, unstage: false },
    )
    .await
    .unwrap();
    let done = wisp_git::commands::commit(&svc, CommitArgs { dir: d.clone(), message: "Add new.txt".into(), all: false }).await.unwrap();
    assert!(done.sha.len() >= 7);
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]), "Add new.txt");
}

#[tokio::test]
async fn a_picture_comes_as_it_was_and_as_it_is_and_nothing_else_does() {
    use wisp_git_api::commands::PictureArgs;
    let t = tmp("picture");
    let dir = repo(&t);
    let png = |b: u8| [&b"\x89PNG\r\n\x1a\n"[..], &[b; 40], &[0, 1]].concat();
    std::fs::write(dir.join("logo.png"), png(1)).unwrap();
    std::fs::write(dir.join("keys.txt"), "secret\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "with a logo"]);
    std::fs::write(dir.join("logo.png"), png(2)).unwrap();
    std::fs::write(dir.join("new.png"), png(3)).unwrap();
    std::fs::write(dir.join("keys.txt"), "other\n").unwrap();
    let (svc, _) = service();
    let of = |path: &str| {
        wisp_git::commands::picture(&svc, PictureArgs { dir: dir.display().to_string(), base: "HEAD".into(), path: path.into() })
    };
    let r = of("logo.png").await.unwrap();
    assert!(r.was.as_deref().is_some_and(|x| x.starts_with("iVBORw0KGgoBAQ")), "{r:?}");
    assert!(r.now.as_deref().is_some_and(|x| x.starts_with("iVBORw0KGgoCAg")), "{r:?}");
    let r = of("new.png").await.unwrap();
    assert!(r.was.is_none() && r.now.is_some(), "a new one had nothing before");
    let r = of("keys.txt").await.unwrap();
    assert!(r.was.is_none() && r.now.is_none(), "only pictures are sent");
    assert!(of("../../etc/logo.png").await.is_err(), "nothing outside the folder");
}

#[tokio::test]
async fn revert_a_hunk_then_undo_it_and_revert_a_new_file() {
    let t = tmp("revert");
    let dir = repo(&t);
    edit(&dir);
    let (svc, _) = service();
    let d = dir.display().to_string();
    let r = wisp_git::commands::revert(
        &svc,
        RevertArgs { dir: d.clone(), base: "HEAD".into(), path: "a.txt".into(), hunk: Some(0), ..Default::default() },
    )
    .await
    .unwrap();
    let text = std::fs::read_to_string(dir.join("a.txt")).unwrap();
    assert!(text.contains("\nline 2\n") && text.contains("LINE 25"));
    let mut lines: Vec<String> = (1..=30).map(|i| format!("line {i}")).collect();
    lines[1] = "LINE 2".into();
    lines[24] = "LINE 25".into();
    let before = format!("{}\n", lines.join("\n"));
    let undo = RevertArgs {
        dir: d.clone(),
        base: "HEAD".into(),
        path: "a.txt".into(),
        restore: Some(Some(before.clone())),
        hash: r.hash,
        ..Default::default()
    };
    wisp_git::commands::revert(&svc, undo).await.unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), before);
    wisp_git::commands::revert(&svc, RevertArgs { dir: d.clone(), base: "HEAD".into(), path: "new.txt".into(), ..Default::default() })
        .await
        .unwrap();
    assert!(!dir.join("new.txt").exists(), "an added file goes");
    let out = wisp_git::commands::revert(
        &svc,
        RevertArgs { dir: d.clone(), base: "HEAD".into(), path: "../escape".into(), ..Default::default() },
    )
    .await;
    assert!(out.is_err(), "nothing outside the folder");
}

/// Edge case Git 3: adds into one repo take turns, so five at once all land.
#[tokio::test]
async fn worktree_adds_take_turns_and_remove_cleans_up() {
    let t = tmp("wt");
    let dir = repo(&t);
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    let mut jobs = Vec::new();
    for i in 0..5 {
        let (r, at) = (r.clone(), t.0.join(format!("wts/w{i}")).display().to_string());
        jobs.push(tokio::spawn(async move {
            r.worktree_add(&user(), WorktreeAdd { path: at, branch: format!("wisp/t-{i}"), start: Some("origin/main".into()) }).await
        }));
    }
    for j in jobs {
        let w = j.await.unwrap().unwrap();
        assert!(w.head.len() >= 40);
    }
    assert_eq!(r.worktrees(&user()).await.unwrap().len(), 6);
    let gone = t.0.join("wts/w0").display().to_string();
    r.worktree_remove(&user(), &gone).await.unwrap();
    assert!(!std::path::Path::new(&gone).exists());
    assert_eq!(r.worktrees(&user()).await.unwrap().len(), 5);
    assert!(r.branch_delete(&user(), "wisp/t-0").await.unwrap());

    // git refuses (a locked worktree): its error, and the folder stays (it was deleted by hand anyway)
    let locked = t.0.join("wts/w1").display().to_string();
    let lock = std::process::Command::new("git").args(["worktree", "lock", &locked]).current_dir(&dir).output().unwrap();
    assert!(lock.status.success());
    assert!(r.worktree_remove(&user(), &locked).await.is_err());
    assert!(std::path::Path::new(&locked).is_dir(), "git said no: the folder stays");
    // never the repo's own checkout
    assert!(r.worktree_remove(&user(), dir.to_str().unwrap()).await.is_err());
    assert!(dir.join(".git").is_dir());
    // nor, from a repo opened at a linked worktree, the main checkout's `.git` (the common dir) or the checkout
    let linked = s.repo(&user(), &o, &t.0.join("wts/w2").display().to_string()).await.unwrap();
    assert!(linked.worktree_remove(&user(), dir.join(".git").to_str().unwrap()).await.is_err(), "the common dir");
    assert!(linked.worktree_remove(&user(), dir.to_str().unwrap()).await.is_err(), "the main checkout");
    assert!(dir.join(".git/HEAD").is_file(), "the repo's .git stays");
    // a folder git doesn't know as a worktree goes by hand, as before
    let stray = t.0.join("wts/stray");
    std::fs::create_dir_all(&stray).unwrap();
    r.worktree_remove(&user(), stray.to_str().unwrap()).await.unwrap();
    assert!(!stray.exists());
}

/// Edge case Git 9 and v1 overlaps: merge-tree's exit codes, touched files, base_merged's checks.
#[tokio::test]
async fn merge_tree_touched_and_base_merged() {
    let t = tmp("mt");
    let dir = repo(&t);
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    git(&dir, &["checkout", "-q", "-b", "a"]);
    write(&dir, "a.txt", "mine\n");
    git(&dir, &["commit", "-qam", "a"]);
    git(&dir, &["checkout", "-q", "-b", "b", "main"]);
    write(&dir, "a.txt", "theirs\n");
    git(&dir, &["commit", "-qam", "b"]);
    assert_eq!(r.merge_tree(&user(), "a", "b").await.unwrap(), MergeTree::Conflict { files: vec!["a.txt".into()] });
    assert_eq!(r.merge_tree(&user(), "a", "main").await.unwrap(), MergeTree::Clean);
    write(&dir, "u.txt", "new\n");
    let touched = r.touched(&user(), "main").await.unwrap().unwrap();
    assert_eq!(touched.files, ["a.txt", "u.txt"]);
    assert!(r.base_merged(&user(), "a").await.unwrap().why.unwrap().contains("not merged"));
    assert!(r.base_merged(&user(), "main").await.unwrap().ok);
}

#[tokio::test]
async fn on_change_hears_writes_until_disposed() {
    let t = tmp("watch");
    let dir = repo(&t);
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    let n = Arc::new(AtomicUsize::new(0));
    let m = n.clone();
    let sub = r
        .on_change(
            &user(),
            &o,
            Arc::new(move |c| {
                assert_eq!(c.kind, "head");
                m.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
    write(&dir, "z", "z");
    r.commit(&user(), wisp_git_api::CommitRequest { message: "z".into(), all: true, ..Default::default() }).await.unwrap().unwrap();
    assert_eq!(n.load(Ordering::SeqCst), 1);
    sub.dispose();
    r.touch(&user(), "head").unwrap();
    assert_eq!(n.load(Ordering::SeqCst), 1, "disposed");
}

#[tokio::test]
async fn clone_reuses_the_same_repo_and_suffixes_another() {
    let t = tmp("clone");
    let dir = repo(&t);
    let (_, s) = service();
    let url = format!("file://{}", t.0.join("origin.git").display());
    let parent = t.0.join("clones").display().to_string();
    let a = s.clone_repo(&user(), CloneRequest { url: url.clone(), parent: parent.clone() }).await.unwrap();
    assert!(!a.existed && std::path::Path::new(&a.dir).join("a.txt").exists());
    let b = s.clone_repo(&user(), CloneRequest { url: url.clone(), parent: parent.clone() }).await.unwrap();
    assert_eq!((b.dir.as_str(), b.existed), (a.dir.as_str(), true));
    let bad = s.clone_repo(&user(), CloneRequest { url: format!("file://{}/missing.git", t.0.display()), parent: parent.clone() }).await;
    assert!(bad.unwrap_err().message.contains("Couldn’t clone"));
    drop(dir);
}

/// A turn's rollback: the folder comes back as the checkpoint had it (a changed file restored, a new file
/// gone, an untracked file then untracked again) and a commit made since leaves the branch.
#[tokio::test]
async fn restore_puts_the_folder_and_the_branch_back_at_a_checkpoint() {
    let t = tmp("restore");
    let dir = repo(&t);
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    write(&dir, "notes.txt", "mine, untracked\n");
    let head = r.rev_parse(&user(), "HEAD").await.unwrap().unwrap();
    let snap = r.snapshot(&user()).await.unwrap().expect("untracked notes: a snapshot");
    // the turn: edits a tracked file, adds one, commits, and leaves another untracked
    edit(&dir);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "agent work"]);
    write(&dir, "later.txt", "made after\n");
    // who counts the folder (the task head's Changes figures) hears the rollback
    let heard = Arc::new(AtomicUsize::new(0));
    let h = heard.clone();
    let _sub = r
        .on_change(
            &user(),
            &o,
            Arc::new(move |c| {
                if c.kind == "status" {
                    h.fetch_add(1, Ordering::SeqCst);
                }
            }),
        )
        .unwrap();
    r.restore(&user(), &snap, &head).await.unwrap();
    assert_eq!(heard.load(Ordering::SeqCst), 1, "the restore told its watchers");
    assert_eq!(r.rev_parse(&user(), "HEAD").await.unwrap().unwrap(), head, "the commit left the branch");
    assert!(!dir.join("new.txt").exists() && !dir.join("later.txt").exists(), "files made since are gone");
    assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "mine, untracked\n");
    let st = git(&dir, &["status", "--porcelain"]);
    assert_eq!(st.trim(), "?? notes.txt", "untracked again, nothing else changed: {st}");
    assert!(r.restore(&stranger(), &snap, &head).await.is_err(), "git:restore is checked");
}

/// ADR-0256: what a restore would lose is said first: every file that differs, whoever changed it, the commits made since,
/// those a remote has, and a branch that no longer holds the commit it was on.
#[tokio::test]
async fn what_a_restore_loses_is_said_before_it_does() {
    let t = tmp("loses");
    let dir = repo(&t);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    let head = r.rev_parse(&user(), "HEAD").await.unwrap().unwrap();
    let none = r.restore_loses(&user(), &head, &head).await.unwrap();
    assert_eq!(none, wisp_git_api::Loses::default(), "nothing changed");
    edit(&dir);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "agent work"]);
    write(&dir, "later.txt", "mine\n");
    let l = r.restore_loses(&user(), &head, &head).await.unwrap();
    assert!(l.files.contains(&"later.txt".to_owned()) && l.files.contains(&"new.txt".to_owned()), "{l:?}");
    assert_eq!((l.commits, l.pushed, l.moved), (1, 0, false));
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/work"]);
    git(&dir, &["fetch", "-q", "origin"]);
    assert_eq!(r.restore_loses(&user(), &head, &head).await.unwrap().pushed, 1);
    let ahead = r.rev_parse(&user(), "HEAD").await.unwrap().unwrap();
    git(&dir, &["checkout", "-q", "-B", "other", &head]);
    assert!(r.restore_loses(&user(), &ahead, &ahead).await.unwrap().moved, "another branch, without that commit");
}

/// v1 services/places.js: a task's folder on another computer is that computer's checkout of the same repo, found
/// (a project's folder, else the usual repo folders) or cloned.
#[tokio::test]
async fn a_folders_repo_and_the_other_computers_checkout_of_it_found_or_cloned_v1_run_on_checkout() {
    let t = tmp("place");
    let dir = repo(&t);
    let origin = t.0.join("origin.git");
    let s = svc();
    std::fs::create_dir_all(dir.join("web/src")).unwrap();
    // here: the task's folder (a subfolder) names its repo and its checkout's top
    let o = s.origin_at(&dir.join("web/src").to_string_lossy()).await;
    assert_eq!((o.origin.as_str(), o.root.as_str()), (origin.to_str().unwrap(), dir.to_str().unwrap()));
    assert_eq!(s.origin_at(&t.0.to_string_lossy()).await, wisp_git_api::Origin::default(), "not a repo: nothing");
    // there: a project folder with that origin is used as it is
    let url = format!("file://{}", origin.to_string_lossy());
    let home = t.0.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let parent = home.join("code").to_string_lossy().into_owned();
    let known = s
        .checkout(
            wisp_git_api::CheckoutArgs { url: url.clone(), known: vec![dir.to_string_lossy().into_owned()] },
            &home.to_string_lossy(),
            parent.clone(),
        )
        .await
        .unwrap();
    assert_eq!((known.dir.as_str(), known.existed), (dir.to_str().unwrap(), true));
    // none known, none in the usual folders: a fresh clone where clones go
    let fresh =
        s.checkout(wisp_git_api::CheckoutArgs { url: url.clone(), known: vec![] }, &home.to_string_lossy(), parent.clone()).await.unwrap();
    assert!(!fresh.existed && fresh.dir.starts_with(&parent), "{fresh:?}");
    // asked again: the clone it made is found in the usual folders, not cloned twice
    let again = s.checkout(wisp_git_api::CheckoutArgs { url, known: vec![] }, &home.to_string_lossy(), parent).await.unwrap();
    assert_eq!((again.dir.as_str(), again.existed), (fresh.dir.as_str(), true));
}

/// A task with no folder (or a relative one) opens no repo: `canonicalize("src")` would be the server's own
/// folder's `src`, and every checkpoint, restore and commit would act on the server's repo.
#[tokio::test]
async fn a_repo_is_never_opened_in_the_servers_own_folder() {
    let (_, s) = service();
    let o = owner();
    // the test's own folder is in a git repo with a `src`: each of these would open it
    for path in ["", " ", ".", "src", "./src"] {
        let Err(e) = s.repo(&user(), &o, path).await else { panic!("{path:?} opened the server's own repo") };
        assert!(e.message.contains("no such folder"), "{path:?}: {e:?}");
    }
}

/// A clean folder is told by one `status`; every way of not being clean still gives a snapshot, whatever the
/// folder was the time before and whatever the user's own settings hide from `git status`.
#[tokio::test]
async fn a_snapshot_is_none_only_while_the_folder_is_clean() {
    let t = tmp("clean");
    let dir = repo(&t);
    write(&dir, "a.txt", "a\n");
    write(&dir, ".gitignore", "out/\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "a"]);
    git(&dir, &["config", "status.showUntrackedFiles", "no"]);
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    let shows = |snap: &str, path: &str| git(&dir, &["show", &format!("{snap}:{path}")]);

    assert_eq!(r.snapshot(&user()).await.unwrap(), None, "a fresh checkout");
    write(&dir, "out/built.js", "x\n");
    assert_eq!(r.snapshot(&user()).await.unwrap(), None, "ignored files only");
    write(&dir, "new.txt", "new\n");
    let snap = r.snapshot(&user()).await.unwrap().expect("an untracked file, hidden by the user's own setting");
    assert_eq!(shows(&snap, "new.txt"), "new");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "new"]);
    assert_eq!(r.snapshot(&user()).await.unwrap(), None, "clean again after a commit");
    write(&dir, "a.txt", "b\n");
    let snap = r.snapshot(&user()).await.unwrap().expect("an edit after a clean time");
    assert_eq!(shows(&snap, "a.txt"), "b");
    git(&dir, &["add", "a.txt"]);
    let snap = r.snapshot(&user()).await.unwrap().expect("the edit, staged");
    assert_eq!(shows(&snap, "a.txt"), "b");
}

/// The refreshed copy of the index (`warm.rs`) changes how fast a snapshot is, never what it holds: an edit after
/// it was made, a file ignored since a snapshot that had it, and an ignored file staged by force since.
#[tokio::test]
async fn a_snapshot_through_the_refreshed_index_holds_the_same() {
    let t = tmp("warm");
    let dir = repo(&t);
    write(&dir, "a.txt", "a\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "a"]);
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    let names = |snap: &str| git(&dir, &["ls-tree", "-r", "--name-only", snap]);

    write(&dir, "out/built.js", "x\n");
    let snap = r.snapshot(&user()).await.unwrap().expect("a new file");
    assert!(names(&snap).contains("out/built.js"));
    let copy = dir.join(".git/wisp-index");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !copy.exists() {
        assert!(std::time::Instant::now() < until, "no refreshed copy was made");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    write(&dir, ".gitignore", "out/\n");
    write(&dir, "a.txt", "b\n");
    let snap = r.snapshot(&user()).await.unwrap().expect("an edit");
    assert_eq!(git(&dir, &["show", &format!("{snap}:a.txt")]), "b");
    assert!(!names(&snap).contains("out/built.js"), "ignored now: {}", names(&snap));

    git(&dir, &["add", "-f", "out/built.js"]);
    let snap = r.snapshot(&user()).await.unwrap().expect("a staged file");
    assert!(names(&snap).contains("out/built.js"), "staged by force: {}", names(&snap));
}

/// A snapshot of a folder nothing changed in is the last one again; whatever changed since, by any hand, gives a new one
/// that holds it. Each is asked twice, so the second is told from the first.
#[tokio::test]
async fn a_snapshot_is_used_again_only_while_nothing_changed() {
    let t = tmp("again");
    let dir = repo(&t);
    write(&dir, "a.txt", "a\n");
    write(&dir, "gone.txt", "g\n");
    write(&dir, "sub/s.txt", "s\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "a"]);
    let (_, s) = service();
    let o = owner();
    // from a subfolder: its snapshots are the whole checkout's
    let r = s.repo(&user(), &o, dir.join("sub").to_str().unwrap()).await.unwrap();
    let show = |snap: &str, path: &str| git(&dir, &["show", &format!("{snap}:{path}")]);
    let names = |snap: &str| git(&dir, &["ls-tree", "-r", "--name-only", snap]);
    let twice = async || {
        let one = r.snapshot(&user()).await.unwrap();
        assert_eq!(r.snapshot(&user()).await.unwrap(), one, "nothing changed between the two");
        one
    };

    write(&dir, "a.txt", "b\n");
    let first = twice().await.expect("an edit");
    write(&dir, "a.txt", "c\n");
    let snap = twice().await.expect("an edit of the same size, at once");
    assert_eq!((show(&first, "a.txt"), show(&snap, "a.txt")), ("b".to_owned(), "c".to_owned()));
    write(&dir, "new.txt", "n\n");
    assert!(names(&twice().await.expect("a new file")).contains("new.txt"));
    std::fs::remove_file(dir.join("gone.txt")).unwrap();
    assert!(!names(&twice().await.expect("a file gone")).contains("gone.txt"));
    std::fs::remove_file(dir.join("new.txt")).unwrap();
    assert!(!names(&twice().await.expect("the new file gone")).contains("new.txt"));
    write(&dir, ".gitignore", "out/\n");
    write(&dir, "out/x.js", "x\n");
    assert!(!names(&twice().await.expect("an ignored file")).contains("out/x.js"));
    git(&dir, &["add", "-f", "out/x.js"]);
    assert!(names(&twice().await.expect("staged by force")).contains("out/x.js"));
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "all"]);
    assert_eq!(twice().await, None, "clean after a commit");
    git(&dir, &["reset", "-q", "--soft", "HEAD~1"]);
    let snap = twice().await.expect("the branch moved under the same files");
    assert_eq!(git(&dir, &["rev-parse", &format!("{snap}^")]), git(&dir, &["rev-parse", "HEAD"]));
    let kept = std::fs::read_dir(dir.join(".git"))
        .unwrap()
        .filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("wisp-last-"));
    assert_eq!(kept.count(), 1, "only the last one's index is kept");
}

/// Git's racy-clean rule vs the snapshot's scratch index (round 188): an entry whose mtime isn't older than the
/// index's own is re-read. The scratch copy keeps the real index's mtime (`wisp_proc::copy_index`); a copy with a
/// fresh mtime (Linux's `fs::copy`) calls the same-size edit made in the index's own second clean, and the
/// snapshot is HEAD's tree. Stamps pinned; ctime can't be, so `core.trustctime false`.
#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_sees_a_same_size_edit_in_the_index_s_own_second() {
    let t = tmp("racy");
    let dir = repo(&t);
    git(&dir, &["config", "core.trustctime", "false"]);
    let then = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let stamp = |p: &std::path::Path| std::fs::File::options().write(true).open(p).unwrap().set_modified(then).unwrap();
    write(&dir, "m.js", "a - b\n");
    stamp(&dir.join("m.js"));
    git(&dir, &["add", "m.js"]);
    git(&dir, &["commit", "-qm", "m"]);
    stamp(&dir.join(".git/index"));
    write(&dir, "m.js", "a + b\n"); // same size, same mtime
    stamp(&dir.join("m.js"));
    let (_, s) = service();
    let o = owner();
    let r = s.repo(&user(), &o, dir.to_str().unwrap()).await.unwrap();
    let snap = r.snapshot(&user()).await.unwrap().expect("the edit: a snapshot");
    assert_eq!(git(&dir, &["show", &format!("{snap}:m.js")]), "a + b");
}

/// Audit doc13: a monorepo checkout opened at `packages/web` listed diff rows from the repo's top
/// (`packages/web/src/a.ts`) and untracked files from the subfolder (`src/new.ts`); Revert then wrote
/// `packages/web/packages/web/src/a.ts`. Every path is now the subfolder's, and every command resolves it there.
#[tokio::test]
async fn a_subdir_checkout_lists_stages_reverts_and_undoes_in_one_path_frame() {
    let t = tmp("subdir");
    let dir = repo(&t);
    write(&dir, "packages/web/src/a.ts", "export const a = 1;\n");
    write(&dir, "packages/api/b.ts", "b\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "web"]);
    let web = dir.join("packages/web");
    write(&web, "src/a.ts", "export const a = 2;\n");
    write(&web, "src/new.ts", "new\n");
    write(&dir, "packages/api/b.ts", "b changed\n");
    let (svc, s) = service();
    let d = web.display().to_string();
    let args = ChangesArgs { path: d.clone(), base: "HEAD".into(), stage_state: true, inline: true, ..Default::default() };
    let c = wisp_git::commands::changes(&svc, args.clone()).await.unwrap().unwrap();
    let paths: Vec<&str> = files(&c).iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["src/a.ts", "src/new.ts"], "one frame, the subfolder's (its sibling package unseen)");
    // the GitRepo service reads in that frame too: touched files, and a Changes path's bytes at a rev
    let o = owner();
    let r = s.repo(&user(), &o, &d).await.unwrap();
    assert_eq!(r.touched(&user(), "HEAD").await.unwrap().unwrap().files, ["src/a.ts", "src/new.ts"]);
    assert_eq!(r.show(&user(), "HEAD", "src/a.ts").await.unwrap().as_deref(), Some(&b"export const a = 1;\n"[..]));
    // a.ts by its hunk (a patch `git apply` reads in the subfolder), new.ts whole
    for (p, hunk) in [("src/a.ts", Some(0)), ("src/new.ts", None)] {
        let s = StageArgs { dir: d.clone(), base: "HEAD".into(), path: p.into(), hunk, key: None, unstage: false };
        wisp_git::commands::stage(&svc, s).await.unwrap();
    }
    let c = wisp_git::commands::changes(&svc, args.clone()).await.unwrap().unwrap();
    assert!(files(&c).iter().all(|f| f.staged == Some(true) && f.unstaged == Some(false)), "{:?}", files(&c));
    assert_eq!(c.staged, Some(2));
    let s = StageArgs { dir: d.clone(), base: "HEAD".into(), path: "src/a.ts".into(), hunk: None, key: None, unstage: true };
    wisp_git::commands::stage(&svc, s).await.unwrap();
    let revert = RevertArgs { dir: d.clone(), base: "HEAD".into(), path: "src/a.ts".into(), ..Default::default() };
    let r = wisp_git::commands::revert(&svc, revert).await.unwrap();
    assert_eq!(std::fs::read_to_string(web.join("src/a.ts")).unwrap(), "export const a = 1;\n");
    assert!(!web.join("packages").exists(), "no packages/web/packages/web");
    let undo = RevertArgs {
        dir: d.clone(),
        base: "HEAD".into(),
        path: "src/a.ts".into(),
        restore: Some(Some("export const a = 2;\n".into())),
        hash: r.hash,
        ..Default::default()
    };
    wisp_git::commands::revert(&svc, undo).await.unwrap();
    assert_eq!(std::fs::read_to_string(web.join("src/a.ts")).unwrap(), "export const a = 2;\n");
    assert!(!web.join("packages").exists());
    let out = wisp_git::commands::revert(
        &svc,
        RevertArgs { dir: d.clone(), base: "HEAD".into(), path: "../api/b.ts".into(), ..Default::default() },
    )
    .await;
    assert!(out.is_err(), "nothing outside the checkout's folder");
    assert_eq!(std::fs::read_to_string(dir.join("packages/api/b.ts")).unwrap(), "b changed\n");
}

/// final4 F1: wisp's history push puts a commit of `.wisp/` files on the task branch's remote tip. Before Ship's push,
/// `catch_up` merges exactly those in (the agent's unpushed commit stays, and both reach the remote with no force),
/// and refuses, changing nothing, when the remote has anything else.
#[tokio::test]
async fn catch_up_merges_only_the_history_the_remote_branch_has() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup");
    let dir = repo(&t);
    let origin = t.0.join("origin.git");
    let ask = catch_up_ask;
    git(&dir, &["checkout", "-q", "-b", "wisp/task"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), ask()).await.unwrap(), CaughtUp::Even, "not on the remote yet");
    write(&dir, "b.txt", "shipped\n");
    git(&dir, &["add", "b.txt"]);
    git(&dir, &["commit", "-q", "-m", "shipped"]);
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]);
    assert_eq!(r.catch_up(&user(), ask()).await.unwrap(), CaughtUp::Even);
    // the history push, from elsewhere: a commit of just .wisp/ files on the remote tip
    let other = t.0.join("other");
    git(&t.0, &["clone", "-q", "-b", "wisp/task", origin.to_str().unwrap(), other.to_str().unwrap()]);
    for (k, v) in [("user.email", "qa@wisp.test"), ("user.name", "QA"), ("commit.gpgsign", "false")] {
        git(&other, &["config", k, v]);
    }
    write(&other, ".wisp/tasks/x.task.yml", "saved\n");
    git(&other, &["add", "-f", ".wisp"]);
    git(&other, &["commit", "-q", "-m", SAVE_MESSAGE]);
    git(&other, &["push", "-q", "origin", "wisp/task"]);
    let history = git(&other, &["rev-parse", "HEAD"]);
    // the agent's commit, not pushed
    write(&dir, "a.txt", "agent\n");
    git(&dir, &["commit", "-q", "-am", "agent"]);
    let agent = git(&dir, &["rev-parse", "HEAD"]);
    assert_eq!(r.catch_up(&user(), ask()).await.unwrap(), CaughtUp::Merged);
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]);
    let on_remote = git(&origin, &["rev-list", "wisp/task"]);
    assert!(on_remote.lines().any(|l| l == history) && on_remote.lines().any(|l| l == agent), "{on_remote}");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
    // someone else's code on the remote branch: refused, nothing merged, and the push is still refused
    git(&other, &["pull", "-q", "--no-rebase", "origin", "wisp/task"]);
    write(&other, "src/c.txt", "theirs\n");
    git(&other, &["add", "src/c.txt"]);
    git(&other, &["commit", "-q", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "wisp/task"]);
    write(&dir, "a.txt", "agent again\n");
    git(&dir, &["commit", "-q", "-am", "agent again"]);
    let head = git(&dir, &["rev-parse", "HEAD"]);
    assert_eq!(r.catch_up(&user(), ask()).await.unwrap(), CaughtUp::Diverged { files: vec!["src/c.txt".into()] });
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
    let push =
        std::process::Command::new("git").args(["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]).current_dir(&dir).output().unwrap();
    assert!(!push.status.success(), "a non-fast-forward, never forced");
}

/// A history push's commit message, as wisp-history's push writes it.
const SAVE_MESSAGE: &str = "wisp: save task \"Fix it\" to the repo's history\n\nIts spec, report and transcript in .wisp/ (task x).";

/// Ship's ask: only the history push's own commits, only the folders a save writes.
fn catch_up_ask() -> wisp_git_api::CatchUpRequest {
    wisp_git_api::CatchUpRequest {
        remote: "origin".into(),
        branch: "wisp/task".into(),
        only: ".wisp".into(),
        within: vec!["tasks".into(), "history".into()],
        also: vec![".gitattributes".into()],
        subject_start: "wisp: save task \"".into(),
        subject_end: "\" to the repo's history".into(),
    }
}

/// A repo on `wisp/task`, pushed, and a second clone of it (elsewhere: where the history push came from).
fn task_and_elsewhere(t: &Tmp) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = repo(t);
    git(&dir, &["checkout", "-q", "-b", "wisp/task"]);
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]);
    let other = t.0.join("other");
    git(&t.0, &["clone", "-q", "-b", "wisp/task", t.0.join("origin.git").to_str().unwrap(), other.to_str().unwrap()]);
    for (k, v) in [("user.email", "qa@wisp.test"), ("user.name", "QA"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
        git(&other, &["config", k, v]);
    }
    (dir, other)
}

/// `f` = `text` committed with `message` in `other` and pushed to the task branch: its sha.
fn pushed_from(other: &std::path::Path, f: &str, text: &str, message: &str) -> String {
    write(other, f, text);
    git(other, &["add", "-f", f]);
    git(other, &["commit", "-q", "-m", message]);
    git(other, &["push", "-q", "origin", "wisp/task"]);
    git(other, &["rev-parse", "HEAD"])
}

/// final5 F2: the same history file saved here (newer) and pushed from an earlier save: a conflict on wisp's own files
/// only, so HEAD's copy wins and the merge lands (no "Pull or merge them in"); the next push is a fast-forward.
#[tokio::test]
async fn catch_up_keeps_the_newer_local_save_when_the_history_conflicts() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-conflict");
    let (dir, other) = task_and_elsewhere(&t);
    let theirs = pushed_from(&other, ".wisp/tasks/x/r.md", "pushed\n", SAVE_MESSAGE);
    write(&dir, ".wisp/tasks/x/r.md", "NEWER-LOCAL\n");
    git(&dir, &["add", ".wisp/tasks/x/r.md"]);
    git(&dir, &["commit", "-q", "-m", "agent, with its save"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Merged);
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x/r.md")).unwrap(), "NEWER-LOCAL\n");
    assert_eq!(git(&dir, &["show", "HEAD:.wisp/tasks/x/r.md"]), "NEWER-LOCAL");
    git(&dir, &["merge-base", "--is-ancestor", &theirs, "HEAD"]);
    assert!(!dir.join(".git/MERGE_HEAD").exists(), "never left mid-merge");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]);
}

/// final5 F1: `.wisp/` gitignored, a newer save on disk only: git would overwrite an ignored file in the merge without
/// a word. It's put back, a pending change for the next history push, and the merge still lands.
#[tokio::test]
async fn catch_up_never_overwrites_an_ignored_newer_save() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-ignored");
    let (dir, other) = task_and_elsewhere(&t);
    write(&dir, ".gitignore", ".wisp/\n");
    git(&dir, &["add", ".gitignore"]);
    git(&dir, &["commit", "-q", "-m", "ignore .wisp"]);
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]);
    git(&other, &["pull", "-q", "--no-rebase", "origin", "wisp/task"]);
    let theirs = pushed_from(&other, ".wisp/tasks/x/r.md", "pushed\n", SAVE_MESSAGE);
    write(&dir, ".wisp/tasks/x/r.md", "NEWER-LOCAL\n");
    write(&dir, "a.txt", "agent\n");
    git(&dir, &["commit", "-q", "-am", "agent"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Merged);
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x/r.md")).unwrap(), "NEWER-LOCAL\n");
    git(&dir, &["merge-base", "--is-ancestor", &theirs, "HEAD"]);
    assert_eq!(git(&dir, &["status", "--porcelain"]), "M .wisp/tasks/x/r.md", "the newer save, still to push");
}

/// final5 F3: a commit that only touches `.wisp/` but isn't the history push (a `worktree.json` whose `setup` runs
/// here) is never merged in on the user's behalf: Diverged, naming it, and HEAD where it was.
#[tokio::test]
async fn catch_up_refuses_a_wisp_folder_commit_that_isnt_the_history() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-setup");
    let (dir, other) = task_and_elsewhere(&t);
    pushed_from(&other, ".wisp/worktree.json", "{\"setup\":[\"make\"]}\n", "tweak setup");
    write(&dir, "a.txt", "agent\n");
    git(&dir, &["commit", "-q", "-am", "agent"]);
    let head = git(&dir, &["rev-parse", "HEAD"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Diverged { files: vec![".wisp/worktree.json".into()] });
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head);
    // the history push's subject on a file a save never writes: refused all the same
    git(&other, &["pull", "-q", "--no-rebase", "origin", "wisp/task"]);
    pushed_from(&other, ".wisp/sandbox.sh", "echo hi\n", SAVE_MESSAGE);
    let caught = r.catch_up(&user(), catch_up_ask()).await.unwrap();
    assert_eq!(caught, CaughtUp::Diverged { files: vec![".wisp/sandbox.sh".into(), ".wisp/worktree.json".into()] });
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
}

/// The LFS line a history save writes, as wisp-history's lfs store adds it.
const LFS_LINE: &str = ".wisp/history/*.zst filter=lfs diff=lfs merge=lfs -text\n";

/// final6 F1: the LFS store's save commit adds its line to `.gitattributes` beside `.wisp/`: merged in with the save,
/// so Ship's push isn't refused over wisp's own file.
#[tokio::test]
async fn catch_up_merges_a_save_s_gitattributes() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-lfs");
    let (dir, other) = task_and_elsewhere(&t);
    write(&other, ".gitattributes", LFS_LINE);
    write(&other, ".wisp/history/x.jsonl.zst", "zst\n");
    git(&other, &["add", "-f", ".gitattributes", ".wisp"]);
    git(&other, &["commit", "-q", "-m", SAVE_MESSAGE]);
    git(&other, &["push", "-q", "origin", "wisp/task"]);
    write(&dir, "a.txt", "agent\n");
    git(&dir, &["commit", "-q", "-am", "agent"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Merged);
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), LFS_LINE);
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]);
}

/// final6 F1: a `.gitattributes` both sides changed is the user's to merge, never resolved to HEAD's side like a
/// history file: Diverged, the merge undone, HEAD where it was.
#[tokio::test]
async fn catch_up_never_takes_ours_on_a_conflicting_gitattributes() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-lfs-conflict");
    let (dir, other) = task_and_elsewhere(&t);
    write(&other, ".gitattributes", &format!("*.png binary\n{LFS_LINE}"));
    write(&other, ".wisp/history/x.jsonl.zst", "zst\n");
    git(&other, &["add", "-f", ".gitattributes", ".wisp"]);
    git(&other, &["commit", "-q", "-m", SAVE_MESSAGE]);
    git(&other, &["push", "-q", "origin", "wisp/task"]);
    write(&dir, ".gitattributes", "*.txt text eol=lf\n");
    git(&dir, &["add", ".gitattributes"]);
    git(&dir, &["commit", "-q", "-m", "agent attrs"]);
    let head = git(&dir, &["rev-parse", "HEAD"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Diverged { files: vec![".gitattributes".into()] });
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head);
    assert!(!dir.join(".git/MERGE_HEAD").exists(), "the merge is undone");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
}

/// The history file was pushed from a clone without git-lfs (a plain blob), and here `filter.lfs` is set up (as on
/// GitHub's runners, in the system config): its clean filter makes the merged copy differ from the index, so a bare
/// `merge --abort` refuses. It's undone all the same, never left mid-merge. The filter is a stand-in for git-lfs,
/// so this runs where git-lfs isn't installed.
#[tokio::test]
async fn catch_up_undoes_the_merge_when_lfs_is_set_up_here_and_wasnt_there() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-lfs-here");
    let (dir, other) = task_and_elsewhere(&t);
    write(&other, ".gitattributes", &format!("*.png binary\n{LFS_LINE}"));
    write(&other, ".wisp/history/x.jsonl.zst", "zst\n");
    git(&other, &["add", "-f", ".gitattributes", ".wisp"]);
    git(&other, &["commit", "-q", "-m", SAVE_MESSAGE]);
    git(&other, &["push", "-q", "origin", "wisp/task"]);
    write(&dir, ".gitattributes", "*.txt text eol=lf\n");
    git(&dir, &["add", ".gitattributes"]);
    git(&dir, &["commit", "-q", "-m", "agent attrs"]);
    for (k, v) in [("filter.lfs.clean", "sed s/^/pointer:/"), ("filter.lfs.smudge", "cat"), ("filter.lfs.required", "true")] {
        git(&dir, &["config", k, v]);
    }
    let head = git(&dir, &["rev-parse", "HEAD"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Diverged { files: vec![".gitattributes".into()] });
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head);
    assert!(!dir.join(".git/MERGE_HEAD").exists(), "the merge is undone");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
}

/// final6 F3: a catch_up cut off mid-merge (wisp quit) leaves the set-aside saves in the git dir: the next one puts
/// them back first (the local save wins) and removes the folder.
#[tokio::test]
async fn catch_up_puts_back_saves_an_interrupted_run_set_aside() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-leftover");
    let (dir, other) = task_and_elsewhere(&t);
    let aside = dir.join(".git/wisp-aside");
    write(&aside.join("1-2"), ".wisp/tasks/x.task.yml", "LEFT-OVER\n");
    pushed_from(&other, ".wisp/tasks/y.task.yml", "pushed\n", SAVE_MESSAGE);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Merged);
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x.task.yml")).unwrap(), "LEFT-OVER\n");
    assert!(!aside.exists(), "the leftover folder is gone");
}

/// final6 F3: an untracked newer save is set aside on disk, under the git dir, and put back: no folder stays.
#[tokio::test]
async fn catch_up_sets_an_untracked_save_aside_on_disk_and_cleans_up() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-aside");
    let (dir, other) = task_and_elsewhere(&t);
    pushed_from(&other, ".wisp/tasks/x/r.md", "pushed\n", SAVE_MESSAGE);
    write(&dir, ".wisp/tasks/x/r.md", "NEWER-LOCAL\n");
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Merged);
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x/r.md")).unwrap(), "NEWER-LOCAL\n");
    assert!(!dir.join(".git/wisp-aside").exists(), "nothing left in the git dir");
}

/// final9 F1: while its merge runs, a catch_up's batch has the commit the merge brings beside it (seen from a
/// reference-transaction hook, which git runs for the merge's own HEAD update even with --no-verify), so a kill there
/// leaves the next restore able to tell theirs' copies from saves; a merge that lands leaves nothing in wisp-aside.
#[cfg(unix)]
#[tokio::test]
async fn catch_up_keeps_the_merge_s_commit_beside_its_batch_and_cleans_both_up() {
    use std::os::unix::fs::PermissionsExt;
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-theirs-record");
    let (dir, other) = task_and_elsewhere(&t);
    let theirs = pushed_from(&other, ".wisp/tasks/x/r.md", "pushed\n", SAVE_MESSAGE);
    write(&dir, ".wisp/tasks/x/r.md", "NEWER-LOCAL\n");
    let hook = dir.join(".git/hooks/reference-transaction");
    write(
        &dir,
        ".git/hooks/reference-transaction",
        "#!/bin/sh\ncat \"$(git rev-parse --git-dir)\"/wisp-aside/*.theirs >> \"$(git rev-parse --git-dir)\"/seen 2>/dev/null\nexit 0\n",
    );
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Merged);
    let seen = std::fs::read_to_string(dir.join(".git/seen")).unwrap_or_default();
    assert!(seen.contains(&theirs), "the batch's record named theirs mid-merge: {seen:?}");
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x/r.md")).unwrap(), "NEWER-LOCAL\n");
    assert!(!dir.join(".git/wisp-aside").exists(), "neither the batch nor its record is left");
}

/// `.wisp/` gitignored, as history's `track:auto` leaves it, so `catch_up` merges in nothing of it.
fn ignore_wisp(dir: &std::path::Path, other: &std::path::Path) {
    write(dir, ".gitignore", ".wisp/\n");
    git(dir, &["add", ".gitignore"]);
    git(dir, &["commit", "-q", "-m", "ignore .wisp"]);
    git(dir, &["push", "-q", "origin", "HEAD:refs/heads/wisp/task"]);
    git(other, &["pull", "-q", "--no-rebase", "origin", "wisp/task"]);
}

/// Now, in ns since the epoch: a batch set aside this moment is named `<pid>-<this>`.
fn nanos_now() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
}

/// final7 F1, final8 F1: a leftover batch from an interrupted run is older than a save written since (history re-saves
/// `.wisp/` after every turn): the newer one stays in the worktree, and the old one, an earlier save of it, goes with
/// its batch (kept, it would refuse the worktree's removal forever).
#[tokio::test]
async fn catch_up_never_puts_a_leftover_over_a_newer_save() {
    let t = tmp("catchup-leftover-newer");
    let (dir, other) = task_and_elsewhere(&t);
    ignore_wisp(&dir, &other);
    let batch = dir.join(".git/wisp-aside/1-2");
    write(&batch, ".wisp/tasks/x.task.yml", "V2\n");
    write(&dir, ".wisp/tasks/x.task.yml", "V3\n");
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    r.catch_up(&user(), catch_up_ask()).await.unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x.task.yml")).unwrap(), "V3\n");
    assert!(!dir.join(".git/wisp-aside").exists(), "the older copy and its batch are gone");
}

/// final7 F1: `.wisp/` tracked, and the save committed after the batch was set aside (HEAD's copy is the newer one):
/// the leftover never lands over it as an uncommitted older change.
#[tokio::test]
async fn catch_up_never_puts_a_leftover_over_a_save_committed_since() {
    let t = tmp("catchup-leftover-committed");
    let (dir, _other) = task_and_elsewhere(&t);
    let batch = dir.join(".git/wisp-aside/1-2");
    write(&batch, ".wisp/tasks/x.task.yml", "V2\n");
    write(&dir, ".wisp/tasks/x.task.yml", "V3\n");
    git(&dir, &["add", ".wisp/tasks/x.task.yml"]);
    git(&dir, &["commit", "-q", "-m", "save v3"]);
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    r.catch_up(&user(), catch_up_ask()).await.unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x.task.yml")).unwrap(), "V3\n");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "", "no older v2 left uncommitted");
    assert!(!batch.exists(), "the older copy is dropped");
}

/// final7 F1: cut off after the merge: the worktree holds just what the merge wrote (the remote's older copy), so
/// the leftover, the newer local save, goes back over it and the folder goes.
#[tokio::test]
async fn catch_up_puts_a_leftover_back_over_what_its_merge_wrote() {
    use wisp_git_api::CaughtUp;
    let t = tmp("catchup-leftover-merged");
    let (dir, other) = task_and_elsewhere(&t);
    pushed_from(&other, ".wisp/tasks/x.task.yml", "pushed\n", SAVE_MESSAGE);
    git(&dir, &["fetch", "-q", "origin", "+refs/heads/wisp/task:refs/remotes/origin/wisp/task"]);
    git(&dir, &["merge", "-q", "--no-edit", "origin/wisp/task"]);
    let aside = dir.join(".git/wisp-aside");
    write(&aside.join(format!("1-{}", nanos_now())), ".wisp/tasks/x.task.yml", "LEFT-OVER\n");
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    assert_eq!(r.catch_up(&user(), catch_up_ask()).await.unwrap(), CaughtUp::Even);
    assert_eq!(std::fs::read_to_string(dir.join(".wisp/tasks/x.task.yml")).unwrap(), "LEFT-OVER\n");
    assert!(!aside.exists(), "the leftover folder is gone");
}

/// A linked worktree of `dir` at `wt` on a new `branch`, and its own git dir (`.git/worktrees/<name>`).
fn linked_worktree(dir: &std::path::Path, wt: &std::path::Path, branch: &str) -> std::path::PathBuf {
    git(dir, &["worktree", "add", "-q", "-b", branch, wt.to_str().unwrap()]);
    std::path::PathBuf::from(git(wt, &["rev-parse", "--absolute-git-dir"]))
}

/// final7 F2: saves an interrupted Ship set aside in a worktree's git dir go back when the folder is opened, not only
/// at its next Ship.
#[tokio::test]
async fn opening_a_worktree_puts_back_what_an_interrupted_ship_set_aside() {
    let t = tmp("aside-open");
    let dir = repo(&t);
    let wt = t.0.join("wts/a");
    let aside = linked_worktree(&dir, &wt, "wisp/a").join("wisp-aside");
    write(&aside.join("1-2"), ".wisp/tasks/x.task.yml", "LEFT-OVER\n");
    let (_, s) = service();
    let _r = s.repo(&user(), &owner(), wt.to_str().unwrap()).await.unwrap();
    let back = wt.join(".wisp/tasks/x.task.yml");
    // in the background, so the open itself never waits on it
    for _ in 0..200 {
        if back.is_file() && !aside.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(std::fs::read_to_string(&back).unwrap(), "LEFT-OVER\n");
    assert!(!aside.exists(), "nothing left in the worktree's git dir");
}

/// final7 F2, final8 F1: removing a worktree deletes its git dir. A set-aside save older than the folder's copy is
/// dropped and the worktree goes (Ship's post-merge tidy too); only one that won't move keeps it, refused in words that
/// name the folder to delete. One with nothing aside goes as before.
#[tokio::test]
async fn worktree_remove_drops_an_older_set_aside_save_and_keeps_only_what_wont_move() {
    let t = tmp("aside-remove");
    let dir = repo(&t);
    let wt = t.0.join("wts/a");
    let git_dir = linked_worktree(&dir, &wt, "wisp/a");
    write(&git_dir.join("wisp-aside/1-2"), ".wisp/tasks/x.task.yml", "V2\n");
    write(&wt, ".wisp/tasks/x.task.yml", "V3\n");
    let (_, s) = service();
    let r = s.repo(&user(), &owner(), dir.to_str().unwrap()).await.unwrap();
    r.worktree_remove(&user(), wt.to_str().unwrap()).await.unwrap();
    assert!(!wt.exists() && !git_dir.exists(), "the folder and its git dir are gone");

    let plain = t.0.join("wts/b");
    let plain_git = linked_worktree(&dir, &plain, "wisp/b");
    r.worktree_remove(&user(), plain.to_str().unwrap()).await.unwrap();
    assert!(!plain.exists() && !plain_git.exists());

    // a batch folder that can't be read (root reads anything: nothing to check there)
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let stuck = t.0.join("wts/c");
        let stuck_git = linked_worktree(&dir, &stuck, "wisp/c");
        let sub = stuck_git.join("wisp-aside/1-2/.wisp");
        write(&sub, "tasks/x.task.yml", "V2\n");
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&sub).is_err() {
            let e = r.worktree_remove(&user(), stuck.to_str().unwrap()).await.unwrap_err();
            assert!(e.message.contains(&stuck_git.join("wisp-aside").display().to_string()), "{}", e.message);
            assert!(e.message.contains("delete that folder") && !e.message.contains("ship again"), "{}", e.message);
            assert!(stuck.is_dir(), "the folder stays");
        }
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).unwrap();
        r.worktree_remove(&user(), stuck.to_str().unwrap()).await.unwrap();
        assert!(!stuck.exists(), "tried again, it goes");
    }
}
