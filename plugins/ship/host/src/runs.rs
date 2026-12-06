//! GitHub Actions runs on a task (ADR-0176): attaching one (`wisp_run`, a pasted link, `wisp ship run`), the tick
//! that reads the unfinished ones, and the follow-up that wakes the task when one it waits on ends. gh runs in the
//! task's folder, as it does for the task's PRs.

use std::time::Duration;

use futures::future::join_all;
use wisp_ship_api::{AttachedRun, ShipTask};
use wisp_ship_core::Refusal;
use wisp_ship_core::runs::{self, LOG_JOBS, LOG_LINES, NEWEST_WITHIN_MS, RUN_FIELDS, RunRef};
use wisp_ship_core::text::log_tail;
use wisp_ship_core::time::parse_ms;

use crate::error::{Result, ShipError};
use crate::gh::{Gh, strings};
use crate::ship::{Out, Ship};

/// What `wisp_run` names: a run, or a workflow's newest run.
#[derive(Debug, Clone)]
pub enum Wanted {
    Run(RunRef),
    /// `repo` ("" for the task's), the workflow, the branch ("" for any)
    Newest {
        repo: String,
        workflow: String,
        branch: String,
    },
}

/// `wisp_run`'s answer when the setting is off.
pub const OFF: &str = "Following GitHub Actions runs is off (Settings → General → Follow GitHub Actions runs). Ask the user to switch it on, or use resume_later to check back.";

impl Gh {
    /// `gh run view <id> -R <repo> --json …` (no `-R` when the repo isn't known: the folder's).
    pub async fn run_view(&self, cwd: &str, repo: &str, id: u64, now: i64) -> Result<AttachedRun> {
        let mut args = strings(&["run", "view", &id.to_string(), "--json", RUN_FIELDS]);
        if !repo.is_empty() {
            args.extend(strings(&["-R", repo]));
        }
        let out = self.run(cwd, &args, None).await?;
        let j: serde_json::Value =
            serde_json::from_str(&out).map_err(|e| ShipError::Gh(format!("gh said something that isn't JSON: {e}")))?;
        Ok(runs::run_of(&j, repo, now))
    }

    /// The newest run of `workflow` (on `branch`), with when it was made.
    async fn newest_run(&self, cwd: &str, repo: &str, workflow: &str, branch: &str) -> Result<Option<(u64, String)>> {
        let mut args = strings(&["run", "list", "--workflow", workflow, "--limit", "1", "--json", "databaseId,createdAt"]);
        if !repo.is_empty() {
            args.extend(strings(&["-R", repo]));
        }
        if !branch.is_empty() {
            args.extend(strings(&["--branch", branch]));
        }
        let out = self.run(cwd, &args, None).await?;
        let j: serde_json::Value =
            serde_json::from_str(&out).map_err(|e| ShipError::Gh(format!("gh said something that isn't JSON: {e}")))?;
        let first = j.as_array().and_then(|a| a.first());
        Ok(first.and_then(|r| {
            let id = r.get("databaseId")?.as_u64()?;
            Some((id, r.get("createdAt").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned()))
        }))
    }

    /// `gh run rerun` (`--failed`: only the failed jobs) or `gh run cancel`.
    async fn run_act(&self, cwd: &str, r: &AttachedRun, act: &[&str]) -> Result<()> {
        let mut args = strings(&["run"]);
        args.extend(strings(act));
        args.insert(2, r.id.to_string());
        args.extend(strings(&["-R", &r.repo]));
        self.run(cwd, &args, Some(Duration::from_secs(60))).await.map(|_| ())
    }
}

fn refused(e: ShipError) -> ShipError {
    match e {
        ShipError::Gh(m) => Refusal::Invalid(format!("gh could not read that run: {m}").chars().take(300).collect()).into(),
        other => other,
    }
}

impl Ship {
    /// The run a `Wanted` names: read from GitHub. A workflow's newest run that isn't there yet (right after `gh
    /// workflow run`) is waited for, up to 10 s.
    async fn find(&self, task: &ShipTask, want: &Wanted) -> Result<AttachedRun> {
        let dir = Self::gh_dir(task).await;
        let now = self.shipper.now();
        match want {
            Wanted::Run(r) => self.shipper.gh.run_view(&dir, &r.repo, r.id, now).await.map_err(refused),
            Wanted::Newest { repo, workflow, branch } => {
                for i in 0..6 {
                    if let Some((id, made)) = self.shipper.gh.newest_run(&dir, repo, workflow, branch).await.map_err(refused)? {
                        let fresh = parse_ms(&made).is_some_and(|t| self.shipper.now() - t <= NEWEST_WITHIN_MS);
                        if fresh || i == 5 {
                            return self.shipper.gh.run_view(&dir, repo, id, self.shipper.now()).await.map_err(refused);
                        }
                    } else if i == 5 {
                        return Err(Refusal::Invalid(format!("No run of {workflow} started yet.")).into());
                    }
                    self.shipper.clock.sleep(2_000).await;
                }
                Err(Refusal::Invalid(format!("No run of {workflow} started yet.")).into())
            }
        }
    }

    /// Attach a run to the task (or update the one it has): the agent's tool, a pasted link, the CLI.
    pub async fn attach_run(&self, session: &str, want: &Wanted, wake: bool) -> Result<AttachedRun> {
        let task = self.task(session)?;
        let mut run = self.find(&task, want).await?;
        run.wake = wake;
        // already over when attached: nothing left to wake for
        if run.is_done() {
            run.woke = run.attempt;
        }
        let mut task = self.task(session)?;
        runs::attach(&mut task, run.clone())?;
        self.tasks.put(task);
        self.emit(Out::RunChanged { session: session.into(), run: run.clone() });
        Ok(run)
    }

    pub fn detach_run(&self, session: &str, r: &RunRef) -> Result<AttachedRun> {
        let mut task = self.task(session)?;
        let gone = runs::detach(&mut task, r)?;
        self.tasks.put(task);
        Ok(gone)
    }

    fn run_of(&self, session: &str, r: &RunRef) -> Result<AttachedRun> {
        self.task(session)?
            .runs
            .into_iter()
            .find(|x| x.id == r.id && (r.repo.is_empty() || x.repo.eq_ignore_ascii_case(&r.repo)))
            .ok_or_else(|| ShipError::NotFound(format!("This task doesn't follow run {}.", r.id)))
    }

    fn put_run(&self, session: &str, run: &AttachedRun) {
        self.tasks.update(session, |t| {
            if let Some(had) = t.runs.iter_mut().find(|x| x.id == run.id && x.repo == run.repo) {
                *had = run.clone();
            }
        });
        self.emit(Out::RunChanged { session: session.into(), run: run.clone() });
    }

    /// Wake the task when the run ends, or not.
    pub fn set_run_wake(&self, session: &str, r: &RunRef, on: bool) -> Result<AttachedRun> {
        let mut run = self.run_of(session, r)?;
        run.wake = on;
        self.put_run(session, &run);
        Ok(run)
    }

    /// `gh run rerun` (`failed`: its failed jobs only), then read again: the new attempt can wake the task.
    pub async fn rerun_run(&self, session: &str, r: &RunRef, failed: bool) -> Result<AttachedRun> {
        let run = self.run_of(session, r)?;
        let dir = Self::gh_dir(&self.task(session)?).await;
        let act: &[&str] = if failed { &["rerun", "--failed"] } else { &["rerun"] };
        self.shipper.gh.run_act(&dir, &run, act).await?;
        self.reread(session, &run, &dir).await
    }

    /// `gh run cancel`, then read again.
    pub async fn cancel_run(&self, session: &str, r: &RunRef) -> Result<AttachedRun> {
        let run = self.run_of(session, r)?;
        let dir = Self::gh_dir(&self.task(session)?).await;
        self.shipper.gh.run_act(&dir, &run, &["cancel"]).await?;
        self.reread(session, &run, &dir).await
    }

    async fn reread(&self, session: &str, prev: &AttachedRun, dir: &str) -> Result<AttachedRun> {
        let now = self.shipper.now();
        let fresh = match self.shipper.gh.run_view(dir, &prev.repo, prev.id, now).await {
            Ok(f) => runs::refreshed(prev, f),
            // GitHub takes a moment to queue a rerun: say it's queued, the tick reads it for real
            Err(_) => AttachedRun { status: "queued".into(), conclusion: String::new(), checked_at: now, ..prev.clone() },
        };
        self.put_run(session, &fresh);
        Ok(fresh)
    }

    /// Unfinished runs across tasks (the poll's stretch counts them).
    fn unfinished(&self) -> usize {
        self.tasks.all().iter().flat_map(|t| t.runs.iter()).filter(|r| !r.is_done()).count()
    }

    /// The runs tick: reads every due run (at most `limit` per tick, oldest look first), then wakes the tasks whose runs
    /// ended. One tick at a time; nothing while the setting is off.
    pub async fn poll_runs(&self, limit: usize) {
        if !self.runs_on() || self.run_polling.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let now = self.shipper.now();
        let n = self.unfinished();
        let mut due: Vec<(String, AttachedRun)> = self
            .tasks
            .all()
            .into_iter()
            .filter(|t| !t.archived)
            .flat_map(|t| {
                let s = t.session;
                t.runs.into_iter().filter(|r| runs::due(r, now, n)).map(move |r| (s.clone(), r))
            })
            .collect();
        due.sort_by_key(|(_, r)| r.checked_at);
        due.truncate(limit);
        let reads = due.iter().map(|(s, r)| async move {
            let dir = match self.task(s) {
                Ok(t) => Self::gh_dir(&t).await,
                Err(_) => return None,
            };
            let got = self.shipper.gh.run_view(&dir, &r.repo, r.id, self.shipper.now()).await;
            Some((s.clone(), r.clone(), got, dir))
        });
        let mut woken: Vec<String> = Vec::new();
        for (session, prev, got, _) in join_all(reads).await.into_iter().flatten() {
            let fresh = match got {
                Ok(f) => runs::refreshed(&prev, f),
                Err(e) => {
                    tracing::warn!(task = %session, run = prev.id, error = %e, "ship: reading a run");
                    AttachedRun { checked_at: self.shipper.now(), ..prev.clone() }
                }
            };
            let changed = fresh.status != prev.status || fresh.conclusion != prev.conclusion || fresh.jobs != prev.jobs;
            self.tasks.update(&session, |t| {
                if let Some(had) = t.runs.iter_mut().find(|x| x.id == fresh.id && x.repo == fresh.repo) {
                    *had = fresh.clone();
                }
            });
            if changed {
                self.emit(Out::RunChanged { session: session.clone(), run: fresh.clone() });
            }
            if runs::wakes(&fresh) && !woken.contains(&session) {
                woken.push(session);
            }
        }
        for session in woken {
            self.wake(&session).await;
        }
        self.run_polling.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// Every run of the task that ended and should wake it goes in one follow-up, with its failed jobs' log tails.
    async fn wake(&self, session: &str) {
        let Ok(task) = self.task(session) else { return };
        let ended: Vec<AttachedRun> = task.runs.iter().filter(|r| runs::wakes(r)).cloned().collect();
        if ended.is_empty() {
            return;
        }
        let dir = Self::gh_dir(&task).await;
        let mut parts = Vec::new();
        for r in &ended {
            let mut logs = Vec::new();
            for j in runs::failed_jobs(r).take(LOG_JOBS) {
                let (owner, repo) = r.repo.split_once('/').unwrap_or_default();
                let out = self.shipper.gh.job_log(&dir, owner, repo, &j.id.to_string()).await;
                logs.push((j.id, log_tail(&out, LOG_LINES)));
            }
            parts.push((r.clone(), logs));
        }
        self.tasks.update(session, |t| {
            for r in t.runs.iter_mut().filter(|r| runs::wakes(r)) {
                r.woke = r.attempt.max(1);
            }
        });
        let prompt = runs::wake_text(&parts, self.shipper.now());
        self.emit(Out::Wake { session: session.into(), prompt });
    }
}
