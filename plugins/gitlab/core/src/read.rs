//! GitLab's answers as ship's pull request model.

use std::fmt::Write as _;

use serde_json::Value;
use wisp_ship_api::time::parse_ms;
use wisp_ship_api::{CheckItem, Checks, Note, OpenThread, PrDetail, PrFile, PrMore, PrSummary, Reviewer, Thread, ThreadNote};

use crate::hosts::At;

/// The panel lists this many files, as for a GitHub pull request.
const MAX_FILES: usize = 300;
/// The check that stands for the whole pipeline.
pub const PIPELINE: &str = "pipeline";

fn text(j: &Value, key: &str) -> String {
    j[key].as_str().unwrap_or_default().to_owned()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// Mergeability GitLab hasn't worked out yet: never a conflict, never "can't merge".
pub fn checking(status: &str) -> bool {
    matches!(status, "unchecked" | "checking" | "preparing" | "approvals_syncing" | "")
}

fn merge_state(status: &str) -> &'static str {
    match status {
        "mergeable" => "CLEAN",
        "conflict" => "DIRTY",
        "need_rebase" => "BEHIND",
        "draft_status" => "DRAFT",
        s if checking(s) => "UNKNOWN",
        _ => "BLOCKED",
    }
}

/// A title without the mark that makes it a draft.
pub fn undrafted(title: &str) -> &str {
    let mut t = title.trim();
    while let Some(cut) =
        ["draft:", "[draft]", "(draft)"].iter().find(|m| t.get(..m.len()).is_some_and(|s| s.eq_ignore_ascii_case(m))).map(|m| m.len())
    {
        t = t[cut..].trim_start();
    }
    t
}

/// What `GET …/merge_requests/:iid` and its sub-resources said, together.
#[derive(Debug, Clone, Default)]
pub struct Mr {
    pub mr: Value,
    /// `…/approvals`; null when it couldn't be read
    pub approvals: Value,
    /// its head pipeline's jobs, retried ones left out
    pub jobs: Vec<Value>,
}

/// The head commit's pipeline: `(project id, pipeline id)`, to read its jobs. One for an older push isn't its own; a
/// merged-results pipeline runs on a commit of its own (`refs/merge-requests/5/merge`).
pub fn pipeline(mr: &Value) -> Option<(u64, u64)> {
    let p = &mr["head_pipeline"];
    let merged =
        p["ref"].as_str().is_some_and(|r| r.starts_with("refs/merge-requests/") && (r.ends_with("/merge") || r.ends_with("/train")));
    if p["sha"] != mr["sha"] && !merged {
        return None;
    }
    Some((p["project_id"].as_u64()?, p["id"].as_u64()?))
}

/// fail | pending | pass | skip. What waits for a person or a timer holds nothing up here.
fn state(status: &str) -> &'static str {
    match status {
        "success" => "pass",
        "failed" | "canceled" => "fail",
        "manual" | "skipped" | "scheduled" => "skip",
        _ => "pending",
    }
}

/// Failing first, then running, then the rest.
pub fn checks(m: &Mr) -> Vec<CheckItem> {
    if pipeline(&m.mr).is_none() {
        return Vec::new();
    }
    let p = &m.mr["head_pipeline"];
    let whole = p["status"].as_str().unwrap_or_default();
    let mut out: Vec<CheckItem> = m
        .jobs
        .iter()
        .map(|j| {
            let status = j["status"].as_str().unwrap_or_default();
            let state = match state(status) {
                "fail" if j["allow_failure"] == true => "skip",
                // a stage behind a job somebody has to start
                "pending" if status == "created" && whole == "manual" => "skip",
                s => s,
            };
            let started_at = j["started_at"].as_str().and_then(parse_ms);
            let ended = j["finished_at"].as_str().and_then(parse_ms);
            CheckItem {
                name: text(j, "name"),
                workflow: text(j, "stage"),
                state: state.into(),
                url: text(j, "web_url"),
                ms: started_at.zip(ended).map(|(a, b)| b - a),
                started_at,
            }
        })
        .collect();
    // a child pipeline, an external status, or jobs this account can't read: only the pipeline says it
    let state = state(whole);
    if out.is_empty() || (matches!(state, "fail" | "pending") && !out.iter().any(|c| c.state == state)) {
        out.push(CheckItem {
            name: PIPELINE.into(),
            workflow: String::new(),
            state: state.into(),
            url: text(p, "web_url"),
            ms: None,
            started_at: None,
        });
    }
    out.sort_by_key(|c| ["fail", "pending", "pass"].iter().position(|s| *s == c.state).unwrap_or(3));
    out
}

fn review(m: &Mr) -> &'static str {
    let status = m.mr["detailed_merge_status"].as_str().unwrap_or_default();
    if status == "requested_changes" {
        "CHANGES_REQUESTED"
    } else if status == "not_approved" || m.approvals["approvals_left"].as_u64().is_some_and(|n| n > 0) {
        "REVIEW_REQUIRED"
    } else if !list(&m.approvals["approved_by"]).is_empty() {
        "APPROVED"
    } else {
        ""
    }
}

pub fn summary(at: &At, m: &Mr) -> PrSummary {
    let mr = &m.mr;
    let status = mr["detailed_merge_status"].as_str().unwrap_or_default();
    let open = !matches!(mr["state"].as_str(), Some("closed" | "merged"));
    PrSummary {
        number: at.n,
        url: at.url(),
        title: undrafted(&text(mr, "title")).to_owned(),
        state: match mr["state"].as_str() {
            Some("merged") => "MERGED",
            Some("closed") => "CLOSED",
            _ => "OPEN",
        }
        .into(),
        draft: mr["draft"] == true,
        review: review(m).into(),
        merge_state: merge_state(status).into(),
        conflict: open && !checking(status) && (status == "conflict" || mr["has_conflicts"] == true),
        head: text(mr, "sha"),
        branch: text(mr, "source_branch"),
        base: text(mr, "target_branch"),
        merged_at: mr["merged_at"].as_str().map(str::to_owned),
        checks: Checks::of(&checks(m)),
        ..PrSummary::default()
    }
}

/// `author.bot`, or a project's or group's access token user where an older GitLab doesn't say.
fn bot(user: &Value) -> bool {
    let name = user["username"].as_str().unwrap_or_default();
    let numbered = |kind: &str| name.strip_prefix(kind).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()) && r.contains("_bot"));
    user["bot"] == true || numbered("project_") || numbered("group_") || matches!(name, "GitLabDuo" | "gitlab-bot" | "ghost")
}

/// A discussion's own notes: what GitLab logs in it (`system`) left out.
fn said(d: &Value) -> impl Iterator<Item = &Value> {
    list(&d["notes"]).iter().filter(|n| n["system"] != true)
}

/// Where a discussion on the code stands: path, line, and whether that line changed since.
fn place(d: &Value, head: &Value) -> Option<(String, Option<i64>, bool)> {
    let p = &list(&d["notes"]).first()?["position"];
    let path = p["new_path"].as_str().or_else(|| p["old_path"].as_str())?;
    // GitLab moves the position to the new head as long as the line is still there
    Some((path.to_owned(), p["new_line"].as_i64().or_else(|| p["old_line"].as_i64()), p["head_sha"] != *head))
}

/// What was asked and is still open: unresolved, on a line that's still there, with a person in it.
pub fn open_threads(mr: &Value, discussions: &[Value]) -> Vec<OpenThread> {
    let head = &mr["diff_refs"]["head_sha"];
    discussions
        .iter()
        .filter(|d| said(d).any(|n| n["resolvable"] == true && n["resolved"] != true))
        .filter_map(|d| {
            let (path, line, _) = place(d, head).filter(|(_, _, outdated)| !outdated)?;
            let comments: Vec<(String, String)> = said(d)
                .filter(|n| !bot(&n["author"]))
                .map(|n| (text(&n["author"], "username"), text(n, "body").trim().to_owned()))
                .collect();
            (!comments.is_empty()).then(|| OpenThread {
                id: text(d, "id"),
                path,
                line: line.and_then(|l| u32::try_from(l).ok()),
                comments,
                last_at: said(d).last().map(|n| text(n, "created_at")).unwrap_or_default(),
            })
        })
        .collect()
}

/// Lines added and removed in one file's diff.
fn counted(diff: &str) -> (u32, u32) {
    let hunks = diff.find("@@").map_or("", |i| &diff[i..]);
    let n = |c: char| u32::try_from(hunks.lines().filter(|l| l.starts_with(c)).count()).unwrap_or(u32::MAX);
    (n('+'), n('-'))
}

/// `discussions`, `files` (`…/diffs`) and `reviewers` as GitLab lists them.
pub fn detail(at: &At, m: &Mr, discussions: &[Value], files: &[Value], reviewers: &[Value]) -> PrDetail {
    let head = &m.mr["diff_refs"]["head_sha"];
    let link = |n: &Value| n["id"].as_u64().map(|id| format!("{}#note_{id}", at.url())).unwrap_or_default();
    let stamp = |n: &Value| n["created_at"].as_str().and_then(parse_ms);
    let (mut threads, mut notes) = (Vec::new(), Vec::new());
    for d in discussions {
        let mut its = said(d).peekable();
        if its.peek().is_none() {
            continue;
        }
        if let Some((path, line, outdated)) = place(d, head) {
            let notes = its.map(|n| ThreadNote {
                author: text(&n["author"], "username"),
                bot: bot(&n["author"]),
                body: text(n, "body"),
                at: stamp(n),
                url: link(n),
            });
            threads.push(Thread { path, line, outdated, notes: notes.collect() });
        } else {
            notes.extend(its.map(|n| Note {
                kind: "comment".into(),
                state: None,
                author: text(&n["author"], "username"),
                bot: bot(&n["author"]),
                body: text(n, "body"),
                at: stamp(n),
                url: link(n),
            }));
        }
    }
    notes.sort_by_key(|n| n.at.unwrap_or(0));
    let mut stand: Vec<Reviewer> = reviewers
        .iter()
        .filter(|r| r["state"] == "requested_changes")
        .map(|r| Reviewer { author: text(&r["user"], "username"), state: "CHANGES_REQUESTED".into() })
        .collect();
    for a in list(&m.approvals["approved_by"]) {
        let author = text(&a["user"], "username");
        if !stand.iter().any(|r| r.author == author) {
            stand.push(Reviewer { author, state: "APPROVED".into() });
        }
    }
    let changed: Vec<PrFile> = files
        .iter()
        .map(|f| {
            let (additions, deletions) = counted(f["diff"].as_str().unwrap_or_default());
            PrFile { path: text(f, "new_path"), additions, deletions }
        })
        .collect();
    let more = PrMore {
        author: text(&m.mr["author"], "username"),
        body: text(&m.mr, "description"),
        additions: changed.iter().map(|f| f.additions).sum(),
        deletions: changed.iter().map(|f| f.deletions).sum(),
        // "1000+" past GitLab's own limit
        changed_files: m.mr["changes_count"]
            .as_str()
            .and_then(|n| n.trim_end_matches('+').parse().ok())
            .unwrap_or_else(|| u32::try_from(changed.len()).unwrap_or(u32::MAX)),
        files: changed.into_iter().take(MAX_FILES).collect(),
        check_list: checks(m),
        reviewers: stand,
        notes,
        threads,
        updated_at: m.mr["updated_at"].as_str().and_then(parse_ms),
    };
    PrDetail { pr: summary(at, m), more }
}

/// `…/diffs` as git writes a diff.
pub fn diff(files: &[Value]) -> String {
    let mut out = String::new();
    for f in files {
        let (old, new) = (text(f, "old_path"), text(f, "new_path"));
        let _ = writeln!(out, "diff --git a/{old} b/{new}");
        if f["new_file"] == true {
            let _ = writeln!(out, "new file mode {}", text(f, "b_mode"));
        } else if f["deleted_file"] == true {
            let _ = writeln!(out, "deleted file mode {}", text(f, "a_mode"));
        } else if f["renamed_file"] == true {
            let _ = writeln!(out, "rename from {old}\nrename to {new}");
        }
        let body = text(f, "diff");
        if body.is_empty() {
            continue;
        }
        if !body.starts_with("--- ") {
            let a = if f["new_file"] == true { "/dev/null".into() } else { format!("a/{old}") };
            let b = if f["deleted_file"] == true { "/dev/null".into() } else { format!("b/{new}") };
            let _ = writeln!(out, "--- {a}\n+++ {b}");
        }
        out.push_str(&body);
        if !body.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

/// A job's trace as plain lines: no colours, no section marks, a line redrawn with `\r` as it ended.
pub fn plain_log(trace: &str) -> String {
    let mut out = String::with_capacity(trace.len());
    for line in trace.lines() {
        let line = uncoloured(line);
        let line = line.trim_end_matches('\r');
        let line = line.rsplit('\r').find(|p| !p.is_empty() && !p.starts_with("section_")).unwrap_or_default();
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Without its escape sequences (`ESC [ … letter`).
fn uncoloured(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
        } else if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    out
}

/// The latest pipeline that ended, of a branch's list (newest first), and whether it failed.
pub fn last_ended(pipelines: &[Value]) -> Option<(u64, bool)> {
    let p = pipelines.iter().find(|p| matches!(p["status"].as_str(), Some("success" | "failed")))?;
    Some((p["id"].as_u64()?, p["status"] == "failed"))
}

#[cfg(test)]
mod tests;
