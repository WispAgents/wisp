//! GitHub Actions runs on a task (ADR-0172), pure: a run's reference as the agent or a person gives it, gh's JSON to
//! the row, when to ask GitHub again, when the task wakes, and the words the agent and the card read.

use std::fmt::Write as _;

use serde_json::Value;
use wisp_ship_api::{AttachedRun, RunJob, ShipTask};

use crate::decide::Refusal;
use crate::time::parse_ms;

/// `gh run view --json` fields.
pub const RUN_FIELDS: &str =
    "databaseId,number,attempt,workflowName,displayTitle,event,headBranch,headSha,url,status,conclusion,createdAt,startedAt,updatedAt,jobs";
/// Runs one task follows at most.
pub const MAX_RUNS: usize = 10;
/// Jobs kept per run (a huge matrix is cut: the card shows the first ones, the counts say the rest).
pub const MAX_JOBS: usize = 40;
/// A queued or running run is read this often...
pub const RUN_POLL_MS: i64 = 15_000;
/// ...and this often once it has run for [`SLOW_AFTER_MS`].
pub const RUN_SLOW_POLL_MS: i64 = 60_000;
pub const SLOW_AFTER_MS: i64 = 10 * 60_000;
/// Past this many unfinished runs across tasks, each one's interval stretches so the reads stay under
/// about [`READS_PER_HOUR`].
pub const STRETCH_FROM: usize = 30;
pub const READS_PER_HOUR: i64 = 1_500;
/// The wake follow-up carries the log tail of this many failed jobs, this many lines each.
pub const LOG_JOBS: usize = 2;
pub const LOG_LINES: usize = 60;
/// `wisp_run { workflow }` right after `gh workflow run`: a run created this long ago still counts as the new one.
pub const NEWEST_WITHIN_MS: i64 = 2 * 60_000;

/// A run as named: `owner/repo` and GitHub's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRef {
    pub repo: String,
    pub id: u64,
}

impl RunRef {
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://github.com/{}/actions/runs/{}", self.repo, self.id)
    }
}

/// A run's link (any tail), `owner/repo#id`, or `owner/repo` with a bare id. None for anything else.
#[must_use]
pub fn parse_ref(s: &str, repo: &str) -> Option<RunRef> {
    let s = s.trim();
    if let Some(url) = crate::links::run_links(s).into_iter().next() {
        let tail = url.strip_prefix("https://github.com/")?;
        let mut p = tail.split('/');
        let (owner, name) = (p.next()?, p.next()?);
        let id = p.nth(2)?.parse().ok()?;
        return Some(RunRef { repo: format!("{owner}/{name}"), id });
    }
    let (r, id) = match s.split_once('#') {
        Some((r, id)) if !r.trim().is_empty() => (r.trim(), id.trim()),
        Some((_, id)) => (repo.trim(), id.trim()),
        None => (repo.trim(), s.strip_prefix('#').unwrap_or(s)),
    };
    let id: u64 = id.parse().ok().filter(|n| *n > 0)?;
    let mut parts = r.split('/');
    let ok = |x: Option<&str>| x.is_some_and(crate::links::name);
    (ok(parts.next()) && ok(parts.next()) && parts.next().is_none()).then(|| RunRef { repo: r.to_owned(), id })
}

/// `owner/repo` of a GitHub link (`https://github.com/o/r/...`), or "".
#[must_use]
pub fn repo_of(url: &str) -> String {
    let Some(tail) = url.strip_prefix("https://github.com/") else { return String::new() };
    let mut p = tail.split('/');
    match (p.next(), p.next()) {
        (Some(o), Some(r)) if !o.is_empty() && !r.is_empty() => format!("{o}/{r}"),
        _ => String::new(),
    }
}

fn s(j: &Value, k: &str) -> String {
    j.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn n(j: &Value, k: &str) -> u64 {
    j.get(k).and_then(Value::as_u64).unwrap_or_default()
}

/// `completed`, `in_progress`… as GitHub's REST API spells them (gh's JSON says `COMPLETED` for some fields).
fn word(j: &Value, k: &str) -> String {
    s(j, k).to_ascii_lowercase()
}

fn job_of(j: &Value) -> RunJob {
    let failed_step = j
        .get("steps")
        .and_then(Value::as_array)
        .and_then(|steps| steps.iter().find(|st| matches!(word(st, "conclusion").as_str(), "failure" | "timed_out")))
        .map(|st| s(st, "name"))
        .unwrap_or_default();
    RunJob {
        id: n(j, "databaseId"),
        name: s(j, "name"),
        status: word(j, "status"),
        conclusion: word(j, "conclusion"),
        started_at: s(j, "startedAt"),
        completed_at: s(j, "completedAt"),
        url: s(j, "url"),
        failed_step,
    }
}

/// gh's `run view --json` to the row; `repo` when the link doesn't say it. Waking, when it was attached and when it
/// woke are the caller's ([`refreshed`] keeps them).
#[must_use]
pub fn run_of(j: &Value, repo: &str, now: i64) -> AttachedRun {
    let url = s(j, "url");
    let from_url = repo_of(&url);
    let jobs = j.get("jobs").and_then(Value::as_array).map(|a| a.iter().take(MAX_JOBS).map(job_of).collect()).unwrap_or_default();
    AttachedRun {
        repo: if from_url.is_empty() { repo.to_owned() } else { from_url },
        id: n(j, "databaseId"),
        number: n(j, "number"),
        attempt: u32::try_from(n(j, "attempt")).unwrap_or(u32::MAX).max(1),
        workflow: s(j, "workflowName"),
        title: s(j, "displayTitle"),
        event: s(j, "event"),
        branch: s(j, "headBranch"),
        sha: s(j, "headSha"),
        url,
        status: word(j, "status"),
        conclusion: word(j, "conclusion"),
        created_at: s(j, "createdAt"),
        started_at: s(j, "startedAt"),
        updated_at: s(j, "updatedAt"),
        jobs,
        wake: false,
        woke: 0,
        checked_at: now,
        attached_at: now,
    }
}

/// A fresh read of a run the task already follows: what GitHub says now, what wisp decided before.
#[must_use]
pub fn refreshed(prev: &AttachedRun, mut fresh: AttachedRun) -> AttachedRun {
    fresh.wake = prev.wake;
    fresh.woke = prev.woke;
    fresh.attached_at = prev.attached_at;
    if fresh.repo.is_empty() {
        fresh.repo.clone_from(&prev.repo);
    }
    fresh
}

/// Adds a run, or replaces the one the task has with the same id. Refused past [`MAX_RUNS`].
pub fn attach(task: &mut ShipTask, run: AttachedRun) -> Result<(), Refusal> {
    if let Some(had) = task.runs.iter_mut().find(|r| r.id == run.id && r.repo.eq_ignore_ascii_case(&run.repo)) {
        let wake = run.wake;
        *had = refreshed(had, run);
        had.wake = wake;
        return Ok(());
    }
    if task.runs.len() >= MAX_RUNS {
        return Err(Refusal::Invalid(format!("This task already follows {MAX_RUNS} runs: detach one first (wisp_run with remove: true).")));
    }
    task.runs.push(run);
    Ok(())
}

/// Takes a run off the task; refused when the task doesn't have it.
pub fn detach(task: &mut ShipTask, r: &RunRef) -> Result<AttachedRun, Refusal> {
    let at = task
        .runs
        .iter()
        .position(|x| x.id == r.id && (r.repo.is_empty() || x.repo.eq_ignore_ascii_case(&r.repo)))
        .ok_or_else(|| Refusal::Invalid(format!("This task doesn't follow run {}.", r.id)))?;
    Ok(task.runs.remove(at))
}

/// How long to wait before reading an unfinished run again, given how many unfinished runs wisp follows in all.
#[must_use]
pub fn interval(r: &AttachedRun, now: i64, unfinished: usize) -> i64 {
    let ran = parse_ms(&r.started_at).or_else(|| parse_ms(&r.created_at)).unwrap_or(r.attached_at);
    let base = if now - ran >= SLOW_AFTER_MS { RUN_SLOW_POLL_MS } else { RUN_POLL_MS };
    if unfinished <= STRETCH_FROM {
        return base;
    }
    // n runs every `every` ms is n * 3_600_000 / every reads an hour: keep that under READS_PER_HOUR
    let floor = i64::try_from(unfinished).unwrap_or(i64::MAX).saturating_mul(3_600_000) / READS_PER_HOUR;
    base.max(floor)
}

/// Is this run due for a read at `now`? Never once it ended.
#[must_use]
pub fn due(r: &AttachedRun, now: i64, unfinished: usize) -> bool {
    !r.is_done() && now - r.checked_at >= interval(r, now, unfinished)
}

/// The run just ended and the task should hear of it (waking on, this attempt not told yet).
#[must_use]
pub fn wakes(r: &AttachedRun) -> bool {
    r.wake && r.is_done() && r.woke < r.attempt.max(1)
}

/// The run's tone, as the PR chips have theirs: `pending`, `pass`, `fail`, or `neutral` (cancelled, skipped).
#[must_use]
pub fn tone(r: &AttachedRun) -> &'static str {
    if !r.is_done() {
        return "pending";
    }
    match r.conclusion.as_str() {
        "success" => "pass",
        "failure" | "timed_out" | "startup_failure" | "action_required" => "fail",
        _ => "neutral",
    }
}

/// What a run ended as, in words.
#[must_use]
pub fn outcome(r: &AttachedRun) -> &'static str {
    match r.conclusion.as_str() {
        "success" => "passed",
        "failure" | "startup_failure" => "failed",
        "timed_out" => "timed out",
        "cancelled" => "was cancelled",
        "skipped" => "was skipped",
        "action_required" => "needs someone to approve it",
        "neutral" => "ended neutral",
        "stale" => "went stale",
        _ => "ended",
    }
}

/// Jobs that ended badly, in the run's order.
pub fn failed_jobs(r: &AttachedRun) -> impl Iterator<Item = &RunJob> {
    r.jobs.iter().filter(|j| matches!(j.conclusion.as_str(), "failure" | "timed_out" | "startup_failure"))
}

/// `#4821`, or the id when GitHub gave no number.
#[must_use]
pub fn label(r: &AttachedRun) -> String {
    let wf = if r.workflow.is_empty() { "run" } else { r.workflow.as_str() };
    format!("{wf} #{}", if r.number > 0 { r.number } else { r.id })
}

/// `6m 40s`, `45s`, `1h 2m`.
#[must_use]
pub fn span(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

/// How long the run has run (to its last update once it ended, else to `now`), when GitHub said when it started.
#[must_use]
pub fn elapsed(r: &AttachedRun, now: i64) -> Option<String> {
    let start = parse_ms(&r.started_at).or_else(|| parse_ms(&r.created_at))?;
    let end = if r.is_done() { parse_ms(&r.updated_at).unwrap_or(now) } else { now };
    Some(span(end - start))
}

/// `running, 3 of 5 jobs done` / `failed after 6m 40s` / `queued`.
#[must_use]
pub fn state_line(r: &AttachedRun, now: i64) -> String {
    if r.is_done() {
        return match elapsed(r, now) {
            Some(e) => format!("{} after {e}", outcome(r)),
            None => outcome(r).to_owned(),
        };
    }
    let done = r.jobs.iter().filter(|j| j.status == "completed").count();
    match r.status.as_str() {
        "queued" | "requested" | "pending" => "queued".to_owned(),
        "waiting" => "waiting for approval".to_owned(),
        _ if r.jobs.is_empty() => "running".to_owned(),
        _ => format!("running, {done} of {} jobs done", r.jobs.len()),
    }
}

/// What `wisp_run` answers.
#[must_use]
pub fn attach_text(r: &AttachedRun, now: i64) -> String {
    let on = if r.branch.is_empty() { String::new() } else { format!(" on {}", r.branch) };
    let mut out = format!("Following {}{on}: {}. The user sees it on the task.", label(r), state_line(r, now));
    if r.is_done() {
        out.push_str(" It already ended, so nothing will wake you.");
    } else if r.wake {
        out.push_str(
            " End your turn: wisp resumes you when it finishes, with the failed jobs' logs. Don't sleep, poll or gh run watch it.",
        );
    }
    out
}

/// The follow-up that wakes the task: each run that ended, its failed jobs and their log tails (`logs`: a job's id
/// and its tail, at most [`LOG_JOBS`] per run).
#[must_use]
pub fn wake_text(ended: &[(AttachedRun, Vec<(u64, String)>)], now: i64) -> String {
    let mut out = String::new();
    for (r, logs) in ended {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let sha: String = r.sha.chars().take(7).collect();
        let at = match (r.branch.is_empty(), sha.is_empty()) {
            (false, false) => format!(" on `{}` (`{sha}`)", r.branch),
            (false, true) => format!(" on `{}`", r.branch),
            _ => String::new(),
        };
        let took = elapsed(r, now).map(|e| format!(" after {e}")).unwrap_or_default();
        let _ = write!(out, "GitHub run finished: **{}**{at} **{}**{took}. {}", label(r), outcome(r), r.url);
        let failed: Vec<&RunJob> = failed_jobs(r).collect();
        if !failed.is_empty() {
            let names: Vec<String> =
                failed
                    .iter()
                    .map(|j| {
                        if j.failed_step.is_empty() {
                            format!("`{}`", j.name)
                        } else {
                            format!("`{}` → step `{}`", j.name, j.failed_step)
                        }
                    })
                    .collect();
            let _ = write!(out, "\nFailed: {}.", names.join(", "));
            let passed: Vec<&str> = r.jobs.iter().filter(|j| j.conclusion == "success").map(|j| j.name.as_str()).collect();
            if !passed.is_empty() {
                let _ = write!(out, " Passed: {}.", passed.join(", "));
            }
            for (id, log) in logs.iter().filter(|(_, l)| !l.trim().is_empty()) {
                let name = r.jobs.iter().find(|j| j.id == *id).map_or("a job", |j| j.name.as_str());
                let _ = write!(out, "\n\nThe end of `{name}`'s log:\n```\n{}\n```", log.trim_end());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
