//! Each host answer below is the example of GitLab's API documentation (`fixtures/`), changed where a test says so.
#![allow(clippy::unwrap_used)]

use serde_json::json;

use super::*;
use crate::Hosts;

const URL: &str = "https://gitlab.com/marcel.amirault/test-project/-/merge_requests/133";

fn at() -> At {
    Hosts::default().merge_request(URL).unwrap()
}

fn read(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn mr() -> Mr {
    Mr {
        mr: read(include_str!("../../fixtures/merge_request.json")),
        approvals: read(include_str!("../../fixtures/approvals.json")),
        jobs: read(include_str!("../../fixtures/pipeline_jobs.json")).as_array().cloned().unwrap(),
    }
}

fn job(name: &str, status: &str, allow: bool) -> Value {
    json!({ "name": name, "stage": "test", "status": status, "allow_failure": allow, "web_url": "https://gitlab.com/a/b/-/jobs/1" })
}

fn states(m: &Mr) -> Vec<(String, String)> {
    checks(m).into_iter().map(|c| (c.name, c.state)).collect()
}

fn pairs(a: &[(&str, &str)]) -> Vec<(String, String)> {
    a.iter().map(|(n, s)| ((*n).to_owned(), (*s).to_owned())).collect()
}

#[test]
fn a_merge_request_is_ships_summary() {
    let s = summary(&at(), &mr());
    assert_eq!((s.number, s.url.as_str(), s.title.as_str(), s.state.as_str()), (133, URL, "Manual job rules", "OPEN"));
    assert_eq!((s.branch.as_str(), s.base.as_str(), s.draft), ("manual-job-rules", "main", false));
    assert_eq!(s.head, "e82eb4a098e32c796079ca3915e07487fc4db24c");
    assert_eq!((s.merge_state.as_str(), s.conflict), ("CLEAN", false));
    assert_eq!(s.review, "REVIEW_REQUIRED", "one approval is left");
    assert_eq!((s.checks.pass, s.checks.fail, s.checks.pending), (0, 2, 0));
}

#[test]
fn each_merge_status_is_githubs_word_and_a_conflict_only_once_gitlab_has_checked() {
    let of = |status: &str, conflicts: bool| {
        let mut m = mr();
        m.mr["detailed_merge_status"] = json!(status);
        m.mr["has_conflicts"] = json!(conflicts);
        let s = summary(&at(), &m);
        (s.merge_state, s.conflict)
    };
    assert_eq!(of("conflict", true), ("DIRTY".into(), true));
    assert_eq!(of("ci_must_pass", true), ("BLOCKED".into(), true), "the first thing in the way isn't always the conflict");
    assert_eq!(of("checking", true), ("UNKNOWN".into(), false));
    assert_eq!(of("need_rebase", false), ("BEHIND".into(), false));
    assert_eq!(of("not_approved", false), ("BLOCKED".into(), false));
}

#[test]
fn reviews_read_from_approvals_and_requested_changes() {
    let of = |status: &str, approvals: Value| {
        let mut m = mr();
        m.mr["detailed_merge_status"] = json!(status);
        m.approvals = approvals;
        review(&m)
    };
    let by = json!([{ "user": { "username": "root" } }]);
    assert_eq!(of("requested_changes", json!({ "approved_by": by })), "CHANGES_REQUESTED");
    assert_eq!(of("mergeable", json!({ "approvals_left": 0, "approved_by": by })), "APPROVED");
    assert_eq!(of("mergeable", json!({ "approved": false, "approved_by": [] })), "", "Community Edition: nobody has to approve");
    assert_eq!(of("mergeable", Value::Null), "", "approvals this account can't read");
}

#[test]
fn jobs_are_checks_and_what_may_fail_or_waits_for_a_person_is_skipped() {
    let mut m = mr();
    m.mr["head_pipeline"]["status"] = json!("manual");
    m.jobs = vec![
        job("lint", "success", false),
        job("deploy", "manual", false),
        job("after", "created", false),
        job("flaky", "failed", true),
        job("test", "failed", false),
        job("e2e", "running", false),
    ];
    let want = pairs(&[("test", "fail"), ("e2e", "pending"), ("lint", "pass"), ("deploy", "skip"), ("after", "skip"), ("flaky", "skip")]);
    assert_eq!(states(&m), want);
}

#[test]
fn the_pipeline_speaks_for_what_its_jobs_dont_show() {
    let mut m = mr();
    m.jobs = vec![job("lint", "success", false)];
    assert_eq!(states(&m), pairs(&[("pipeline", "fail"), ("lint", "pass")]), "a child pipeline failed");
    m.mr["head_pipeline"]["status"] = json!("running");
    assert_eq!(states(&m), pairs(&[("pipeline", "pending"), ("lint", "pass")]), "the next jobs aren't there yet");
    m.jobs.clear();
    m.mr["head_pipeline"]["status"] = json!("success");
    assert_eq!(states(&m), pairs(&[("pipeline", "pass")]), "jobs this account can't read");
}

#[test]
fn an_older_pushs_pipeline_isnt_this_heads() {
    let mut m = mr();
    assert_eq!(pipeline(&m.mr), Some((15_513_260, 538_317_940)), "a merged-results pipeline has a commit of its own");
    m.mr["head_pipeline"]["ref"] = json!("manual-job-rules");
    assert_eq!((pipeline(&m.mr), states(&m)), (None, Vec::new()));
    m.mr["head_pipeline"]["sha"] = m.mr["sha"].clone();
    assert!(pipeline(&m.mr).is_some());
    m.mr["head_pipeline"] = Value::Null;
    assert_eq!(states(&m), Vec::new(), "a project without CI");
}

/// The documentation's discussions: a thread, a comment, then a comment on the diff.
fn talk() -> Vec<Value> {
    read(include_str!("../../fixtures/discussions.json")).as_array().cloned().unwrap()
}

fn on_head(m: &mut Mr, d: &mut Value) {
    m.mr["diff_refs"]["head_sha"] = d["notes"][0]["position"]["head_sha"].clone();
    d["notes"][0]["resolvable"] = json!(true);
    d["notes"][0]["resolved"] = json!(false);
}

#[test]
fn an_open_comment_on_the_diff_is_a_thread_to_answer() {
    let mut m = mr();
    let mut talk = talk();
    let last = talk.len() - 1;
    on_head(&mut m, &mut talk[last]);
    let open = open_threads(&m.mr, &talk);
    assert_eq!(open.len(), 1, "a comment on the merge request itself isn't one: {open:?}");
    assert_eq!(
        (open[0].path.as_str(), open[0].line, &open[0].comments),
        ("package.json", Some(27), &vec![("root".to_owned(), "diff comment".to_owned())])
    );

    let gone = |change: &dyn Fn(&mut Value)| {
        let mut t = talk.clone();
        change(&mut t[last]);
        open_threads(&m.mr, &t).is_empty()
    };
    assert!(gone(&|d| d["notes"][0]["resolved"] = json!(true)));
    assert!(gone(&|d| d["notes"][0]["position"]["head_sha"] = json!("older")), "the line changed since");
    assert!(gone(&|d| d["notes"][0]["author"] = json!({ "username": "project_12_bot_ab", "id": 3 })), "only a bot in it");
}

#[test]
fn the_panel_gets_files_people_and_words() {
    let mut m = mr();
    let mut talk = talk();
    let last = talk.len() - 1;
    on_head(&mut m, &mut talk[last]);
    talk.push(json!({ "id": "x", "notes": [{ "id": 9, "system": true, "body": "approved this merge request", "author": { "username": "root" }, "created_at": "2018-03-05T09:17:22.520Z" }] }));
    let files = read(include_str!("../../fixtures/diffs.json")).as_array().cloned().unwrap();
    let mut reviewers = read(include_str!("../../fixtures/reviewers.json")).as_array().cloned().unwrap();
    reviewers[1]["state"] = json!("requested_changes");
    let d = detail(&at(), &m, &talk, &files, &reviewers).more;
    assert_eq!((d.author.as_str(), d.changed_files, d.additions, d.deletions), ("marcel.amirault", 1, 2, 2));
    assert_eq!(d.files[0], PrFile { path: "README".into(), additions: 1, deletions: 1 });
    let who: Vec<_> = d.reviewers.iter().map(|r| (r.author.as_str(), r.state.as_str())).collect();
    assert_eq!(who, [("user2", "CHANGES_REQUESTED"), ("root", "APPROVED")]);
    assert_eq!(d.threads.len(), 1);
    assert!(!d.threads[0].outdated);
    assert!(d.notes.iter().all(|n| n.body != "approved this merge request"), "what GitLab logs isn't somebody's word");
    assert_eq!(d.notes[0].url, format!("{URL}#note_1126"));
}

#[test]
fn the_diff_is_gits_own_shape() {
    let mut files = read(include_str!("../../fixtures/diffs.json")).as_array().cloned().unwrap();
    files.push(
        json!({ "old_path": "new.txt", "new_path": "new.txt", "new_file": true, "b_mode": "100644", "diff": "@@ -0,0 +1 @@\n+hi\n" }),
    );
    files.push(json!({ "old_path": "a.png", "new_path": "b.png", "renamed_file": true, "diff": "" }));
    let d = diff(&files);
    assert!(d.starts_with("diff --git a/README b/README\n--- a/README\n+++ b/README\n@@ -1 +1 @@\n-Title\n+README\ndiff --git"), "{d}");
    assert!(d.contains("new file mode 100644\n--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+hi\n"), "{d}");
    assert!(d.ends_with("diff --git a/a.png b/b.png\nrename from a.png\nrename to b.png\n"), "{d}");
}

#[test]
fn a_trace_reads_as_plain_lines() {
    let trace = "\u{1b}[0Ksection_start:1560896352:script\r\u{1b}[0K\u{1b}[32;1m$ make test\u{1b}[0;m\r\n10%\r50%\r100%\nsection_end:1560896353:script\r\u{1b}[0K\n\u{1b}[31;1mERROR: Job failed: exit code 1\u{1b}[0;m\n";
    assert_eq!(plain_log(trace), "$ make test\n100%\n\nERROR: Job failed: exit code 1\n");
}

#[test]
fn a_draft_loses_its_mark_and_nothing_else() {
    for t in ["Draft: feat: x", "[Draft] feat: x", "draft: Draft: feat: x", "(DRAFT)feat: x"] {
        assert_eq!(undrafted(t), "feat: x", "{t}");
    }
    assert_eq!(undrafted("Drafting board"), "Drafting board");
    assert_eq!(undrafted("été"), "été");
}

#[test]
fn the_base_is_judged_by_its_last_pipeline_that_ended() {
    let p = |id: u64, status: &str| json!({ "id": id, "status": status });
    assert_eq!(last_ended(&[p(3, "running"), p(2, "failed"), p(1, "success")]), Some((2, true)));
    assert_eq!(last_ended(&[p(3, "running")]), None);
}
