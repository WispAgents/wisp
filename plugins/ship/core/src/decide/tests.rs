//! v1 test/ship.test.js at the decider level: refusals, the unpushed count after a squash merge,
//! tasks across repos, wisp_pr attach/detach, merge plans.

use wisp_ship_api::{PrSummary, RepoStatus, ShipRepo, ShipTask, Worktree};

use super::*;

fn wt(branch: &str) -> Worktree {
    Worktree {
        path: format!("/w/{branch}"),
        root: "/r".into(),
        branch: branch.into(),
        base: "main".into(),
        base_ref: "origin/main".into(),
        remote: Some("origin".into()),
        ..Worktree::default()
    }
}

fn pr(n: u64, state: &str) -> PrSummary {
    PrSummary {
        number: n,
        url: format!("https://github.com/acme/repo/pull/{n}"),
        state: state.into(),
        head: format!("h{n}"),
        ..PrSummary::default()
    }
}

fn st(dirty: u32, ahead: u32, unpushed: u32) -> RepoStatus {
    RepoStatus { exists: true, dirty, ahead, unpushed }
}

#[test]
fn ship_refuses_what_it_cannot_ship() {
    assert_eq!(commit_message("  ", "b"), Err(Refusal::Invalid("A commit message is required.".into())));
    assert_eq!(commit_message(" fix: x ", " body "), Ok(("fix: x".into(), "body".into())));
    assert!(push_target(0, &wt("b")).is_err_and(|e| e.message().contains("no changes")));
    let no_remote = Worktree { remote: None, ..wt("b") };
    assert_eq!(push_target(1, &no_remote), Err(Refusal::Invalid("This repo has no origin remote to push to.".into())));
    assert_eq!(push_target(1, &wt("b")), Ok("origin".into()));
    assert!(NO_TREE.contains("worktree sessions"));
    assert_eq!(push_refspec(&wt("wisp/x")), "HEAD:refs/heads/wisp/x");
}

/// final4 F1: someone else's commits on the remote branch are refused in words, naming what they change.
#[test]
fn a_branch_the_remote_moved_past_is_refused_in_words() {
    let files: Vec<String> = ["src/a.rs", "src/b.rs", "src/c.rs", "src/d.rs"].map(str::to_owned).to_vec();
    let e = diverged("origin", "wisp/x", &files);
    assert!(matches!(e, Refusal::Conflict(_)));
    assert_eq!(
        e.message(),
        "origin/wisp/x has commits this branch doesn't (they change src/a.rs, src/b.rs, src/c.rs and 1 more). Pull or merge them in, then ship again: wisp never force-pushes."
    );
    assert!(diverged("origin", "wisp/x", &files[..1]).message().contains("(they change src/a.rs)."));
    assert!(diverged("origin", "wisp/x", &[]).message().starts_with("origin/wisp/x has commits this branch doesn't. Pull"));
}

#[test]
fn an_open_pr_is_updated_by_the_push_a_closed_one_gets_a_new_pr() {
    assert_eq!(reuse_pr(Some(&pr(3, "OPEN"))), Some(3));
    assert_eq!(reuse_pr(Some(&pr(3, "MERGED"))), None);
    assert_eq!(reuse_pr(None), None);
    let args = pr_create_args(&wt("wisp/x"), " fix ", "", true);
    assert_eq!(args, ["pr", "create", "--base", "main", "--head", "wisp/x", "--title", "fix", "--body", " ", "--draft"]);
    assert_eq!(
        created_url("Creating pull request for wisp/x into main\n\nhttps://github.com/acme/repo/pull/1\n"),
        "https://github.com/acme/repo/pull/1"
    );
}

/// Edge case Git 8: squash with --match-head-commit, ready a draft first.
#[test]
fn merge_squashes_the_reviewed_head_and_readies_a_draft_first() {
    let p = merge_plan(&pr(1, "OPEN"), "1", false).unwrap_or_else(|_| MergePlan { ready: None, merge: Vec::new() });
    assert_eq!(p.ready, None);
    assert_eq!(p.merge, ["pr", "merge", "1", "--squash", "--match-head-commit", "h1"]);
    let draft = PrSummary { draft: true, ..pr(2, "OPEN") };
    assert_eq!(merge_plan(&draft, "2", false).ok().and_then(|p| p.ready), Some(vec!["pr".into(), "ready".into(), "2".into()]));
    assert_eq!(merge_plan(&pr(4, "MERGED"), "4", false), Err(Refusal::Invalid("PR #4 is merged.".into())));
    assert_eq!(merge_plan(&pr(4, "CLOSED"), "4", false), Err(Refusal::Invalid("PR #4 is closed.".into())));
    assert!(cleans_up(&wt("x")));
    assert!(!cleans_up(&Worktree { foreign: true, ..wt("x") }), "a foreign worktree is never ours to tidy");
}

/// A merge the base branch's rules hold is told apart from any other gh failure, and `admin` bypasses it.
#[test]
fn a_merge_held_by_branch_rules_is_recognised_and_admin_bypasses_it() {
    let gh = "X Pull request WispAgents/wisp#1064 is not mergeable: the base branch policy prohibits the merge. To have the pull request merged after all the requirements have been met, add the `--auto` flag.";
    assert!(merge_blocked(gh));
    assert!(!merge_blocked("GraphQL: Head branch was modified. Review and try the merge again."));
    let p = merge_plan(&pr(1064, "OPEN"), "1064", true).map(|p| p.merge).unwrap_or_default();
    assert_eq!(p.last().map(String::as_str), Some("--admin"));
    assert!(p.iter().any(|a| a == "--match-head-commit"), "a bypass still merges only the reviewed head");
    assert_eq!(blocked_text(1064), "PR #1064 can't merge yet: the base branch's rules (required checks or reviews) aren't met.");
}

/// A merged task's folder that stays says why: kept, working, holding work, or not removable.
#[test]
fn a_merge_says_why_the_folder_stayed() {
    assert_eq!(tidy_note("/w/x", &Tidied::Removed), None);
    assert_eq!(tidy_note("/w/x", &Tidied::Kept).as_deref(), Some("The worktree /w/x was kept: Keep worktree is on for its task."));
    assert!(tidy_note("/w/x", &Tidied::Busy).is_some_and(|n| n.contains("still working")));
    assert!(tidy_note("/w/x", &Tidied::Dirty(2)).is_some_and(|n| n.contains("2 changes")));
    assert!(tidy_note("/w/x", &Tidied::Failed("locked".into())).is_some_and(|n| n.contains("(locked)")));
}

/// Edge case Git 6 (v1 "after its PR merged elsewhere, new changes on the task show Ship it again").
#[test]
fn unpushed_counts_from_the_merged_head_else_the_remote_branch_else_ahead() {
    let w = wt("wisp/x");
    let merged = pr(1, "MERGED");
    assert_eq!(merged_head(Some(&merged)), Some("h1"));
    assert_eq!(merged_head(Some(&pr(1, "OPEN"))), None);
    assert_eq!(unpushed_from(&w, Some("h1")), ["h1", "refs/remotes/origin/wisp/x"]);
    assert_eq!(unpushed_from(&Worktree { remote: None, ..w.clone() }, None), Vec::<String>::new());
    // squash-merged, remote branch deleted: the squashed commit itself is not new
    assert_eq!(repo_status(true, 0, Some(1), &[Some(0), None]), st(0, 1, 0));
    // a follow-up commit after the merge: only it is new
    assert_eq!(repo_status(true, 0, Some(2), &[Some(1), None]), st(0, 2, 1));
    // the merged head isn't in this clone: the remote branch counts
    assert_eq!(repo_status(true, 0, Some(2), &[None, Some(2)]), st(0, 2, 2));
    // neither: unpushed is ahead
    assert_eq!(repo_status(true, 1, Some(3), &[None, None]), st(1, 3, 3));
    assert_eq!(repo_status(false, 9, Some(9), &[Some(9)]), RepoStatus::default());
    // and it shows Ship it again
    assert!(pending(&st(0, 2, 1), Some(&merged)));
    assert!(!pending(&st(0, 1, 0), Some(&merged)));
}

fn repo(name: &str, p: Option<PrSummary>) -> ShipRepo {
    ShipRepo { name: name.into(), worktree: wt(&format!("wisp/{name}")), pr: p }
}

/// v1 "one task across two repos: a worktree each, a PR each, merged together".
#[test]
fn a_task_across_repos_ships_only_those_with_news() {
    let repos = [repo("api", None), repo("web", None)];
    let sts = [st(1, 0, 0), st(1, 0, 0)];
    assert_eq!(to_ship(&sts, &repos), ToShip { dirty: 2, ahead: 0, unpushed: 0, repos: Some(2) });
    assert_eq!(ship_todo(&sts, &repos), Ok(vec![0, 1]));
    let shipped = [repo("api", Some(pr(1, "OPEN"))), repo("web", Some(pr(2, "OPEN")))];
    let clean = [st(0, 1, 0), st(0, 1, 0)];
    assert_eq!(to_ship(&clean, &shipped).repos, Some(0));
    assert_eq!(ship_todo(&clean, &shipped), Err(Refusal::Invalid("Nothing to ship: none of the task’s repos have new changes.".into())));
    // one repo always ships (git says why when there's nothing) and has no `repos` count
    assert_eq!(ship_todo(&[st(0, 0, 0)], &repos[..1]), Ok(vec![0]));
    assert_eq!(to_ship(&[st(1, 0, 0)], &repos[..1]).repos, None);
    assert_eq!(Refusal::Invalid("x".into()).in_repo("web", 2), Refusal::Invalid("web: x".into()));
    assert_eq!(Refusal::Invalid("x".into()).in_repo("web", 1), Refusal::Invalid("x".into()));
    let task = ShipTask { repos: shipped.to_vec(), ..ShipTask::default() };
    let s = shipping_start(&task, &[0, 1], 7);
    assert!(s.update);
    assert_eq!((s.of, s.step.as_str(), s.started_at), (Some(2), "start", 7));
    assert!(!shipping_start(&ShipTask { repos: repos.to_vec(), ..ShipTask::default() }, &[0], 0).update);
}

/// #1293: the agent made `fix/stop-all` in its worktree (made on `wisp/repo`) and opened its PR from it. Attached
/// while the worktree is on that branch, it's the task's own at once (the Steward's), not an attached one; a PR of a
/// branch the worktree isn't on stays attached.
#[test]
fn attach_takes_the_pr_of_the_branch_the_worktree_is_on_now_as_its_own() {
    let mut task = ShipTask { repos: vec![repo("repo", None)], ..ShipTask::default() };
    let pr = |n: u64, branch: &str| PrSummary {
        number: n,
        url: format!("https://github.com/acme/repo/pull/{n}"),
        state: "OPEN".into(),
        branch: branch.into(),
        ..PrSummary::default()
    };
    let live = ["fix/stop-all".to_owned()];
    assert_eq!(attach(&mut task, pr(7, "feat/other"), "repo".into(), &live), Ok(false));
    assert_eq!(attach(&mut task, pr(1293, "fix/stop-all"), "repo".into(), &live), Ok(true));
    assert_eq!(task.pr().map(|p| p.number), Some(1293));
    assert_eq!(task.prs.iter().map(|x| x.pr.number).collect::<Vec<_>>(), [7]);
    // git couldn't tell (""), or a PR without a branch: never own by accident
    let mut t2 = ShipTask { repos: vec![repo("repo", None)], ..ShipTask::default() };
    assert_eq!(attach(&mut t2, pr(8, ""), "repo".into(), &[String::new()]), Ok(false));
    assert!(t2.pr().is_none());
}

/// v1 "wisp_pr: an agent attaches several PRs to its task; they are followed and merged like shipped ones".
#[test]
fn attach_and_detach() {
    let mut task = ShipTask { repos: vec![repo("repo", None)], ..ShipTask::default() };
    let ext = |n: u64, name: &str| PrSummary {
        number: n,
        url: format!("https://github.com/acme/{name}/pull/{n}"),
        state: "OPEN".into(),
        branch: format!("feat/{name}"),
        ..PrSummary::default()
    };
    assert_eq!(attach(&mut task, ext(901, "docs"), "docs".into(), &[]), Ok(false));
    assert_eq!(attach(&mut task, ext(902, "api"), "api".into(), &[]), Ok(false));
    assert_eq!(attach(&mut task, ext(901, "docs"), "docs".into(), &[]), Ok(false), "again: no duplicate");
    let listed: Vec<(String, u64)> = task.prs.iter().map(|x| (x.repo.clone(), x.pr.number)).collect();
    assert_eq!(listed, [("docs".into(), 901), ("api".into(), 902)]);
    assert!(task.pr().is_none(), "not the task's own PR");
    // the PR of the task's own branch becomes the one Ship it pushes to
    let own = PrSummary { branch: "wisp/repo".into(), ..ext(903, "repo") };
    assert_eq!(attach(&mut task, own, "repo".into(), &[]), Ok(true));
    assert_eq!(task.pr().map(|p| p.number), Some(903));
    assert_eq!(task.prs.len(), 2);
    assert!(detach(&mut task, "903").is_err_and(|e| e.message().contains("own branch")));
    assert!(
        detach(&mut task, "https://github.com/acme/nope/pull/1").is_err_and(|e| e.message() == "No PR like that is attached to this task.")
    );
    assert_eq!(detach(&mut task, "https://github.com/acme/api/pull/902").map(|p| p.number), Ok(902));
    let refs: Vec<(u64, String)> = prs_of(&task).into_iter().map(|r| (r.number, r.repo)).collect();
    assert_eq!(refs, [(903, "repo".into()), (901, "docs".into())], "own first, then attached");
    assert_eq!(normalize_ref(" #12 "), Ok("12".into()));
    assert!(normalize_ref("  ").is_err());
}

#[test]
fn at_most_twenty_attached() {
    let mut task = ShipTask::default();
    for n in 0..20 {
        assert_eq!(attach(&mut task, pr(n, "OPEN"), "r".into(), &[]), Ok(false));
    }
    assert!(attach(&mut task, pr(99, "OPEN"), "r".into(), &[]).is_err_and(|e| e.message().contains("at most 20")));
    assert_eq!(attach(&mut task, pr(3, "MERGED"), "r".into(), &[]), Ok(false), "updating one already there is fine");
}

/// Property: the sum is the sum, `repos` never exceeds the repo count, and a repo is pending exactly
/// when it is dirty or has commits its PR (or, with none, the base) lacks.
#[test]
fn to_ship_adds_up() {
    let mut seed: u64 = 11;
    let mut next = |m: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        u32::try_from(seed % m).unwrap_or(0)
    };
    let states = ["OPEN", "MERGED", "CLOSED"];
    for _ in 0..500 {
        let n = 1 + next(4) as usize;
        let sts: Vec<RepoStatus> = (0..n).map(|_| st(next(3), next(3), next(3))).collect();
        let repos: Vec<ShipRepo> =
            (0..n).map(|i| repo(&format!("r{i}"), (next(2) == 1).then(|| pr(1, states[next(3) as usize])))).collect();
        let t = to_ship(&sts, &repos);
        assert_eq!(t.dirty, sts.iter().map(|s| s.dirty).sum::<u32>());
        assert_eq!(t.ahead, sts.iter().map(|s| s.ahead).sum::<u32>());
        assert!(t.repos.unwrap_or(0) as usize <= n);
        for (s, r) in sts.iter().zip(&repos) {
            let follows = r.pr.as_ref().is_some_and(|p| p.state != "CLOSED");
            assert_eq!(pending(s, r.pr.as_ref()), s.dirty > 0 || if follows { s.unpushed > 0 } else { s.ahead > 0 });
        }
        if n > 1 {
            assert_eq!(ship_todo(&sts, &repos).map(|v| v.len()).unwrap_or(0), t.repos.unwrap_or(0) as usize);
        }
    }
}

#[test]
fn the_commit_carries_its_task() {
    assert_eq!(super::with_task("", "01a1bc"), "Wisp-Task: 01a1bc");
    assert_eq!(super::with_task("Why.", "01a1bc"), "Why.\n\nWisp-Task: 01a1bc");
    assert_eq!(super::with_task("Wisp-Task: x", "y"), "Wisp-Task: x", "once");
}
