//! The GitHub CLI, through the kernel's proc service (async, never blocking): PR view, create, ready,
//! merge, a PR's inline comments, a failing job's log. Never waits on a prompt nobody can see.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use wisp_proc::{Env, ExecOpts, Proc};
use wisp_ship_api::{CheckItem, Forge, ForgeError, ForgeFuture, MergeAsk, NewPr, OpenThread, PrAt, PrDetail, PrLink, PrSummary, Remote};
use wisp_ship_core::decide::{blocked_text, created_url, merge_blocked, merge_plan, pr_create_args};
use wisp_ship_core::{DETAIL_FIELDS, PR_FIELDS, pr_detail_of, pr_summary, pull_coords, threads_of};

use wisp_ship_core::text::check_log_job;

use crate::error::{Result, ShipError};

/// gh's default; git pushes inside it take longer than a view.
const GH_TIMEOUT: Duration = Duration::from_secs(120);

/// Never wait on a credential or confirmation prompt nobody can see (edge case Git 1).
pub const QUIET_ENV: [(&str, &str); 5] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GIT_EDITOR", "true"),
    ("GIT_OPTIONAL_LOCKS", "0"),
];

#[derive(Clone)]
pub struct Gh {
    proc: Proc,
    bin: String,
}

impl std::fmt::Debug for Gh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gh").field("bin", &self.bin).finish_non_exhaustive()
    }
}

/// What a failed gh said: its `error:`/`fatal:` line, else its last three lines, else how it ended.
pub fn why(stderr: &str, fallback: &str) -> String {
    let lines: Vec<&str> = stderr.trim().lines().filter(|l| !l.trim().is_empty()).collect();
    if let Some(l) = lines.iter().find(|l| {
        let low = l.to_ascii_lowercase();
        low.starts_with("fatal") || low.starts_with("error")
    }) {
        return (*l).to_owned();
    }
    if lines.is_empty() { fallback.to_owned() } else { lines[lines.len().saturating_sub(3)..].join(" ") }
}

impl Gh {
    pub fn new(proc: Proc, bin: impl Into<String>) -> Self {
        Self { proc, bin: bin.into() }
    }

    /// Runs gh in `cwd`; its stdout, trimmed.
    pub async fn run(&self, cwd: &str, args: &[String], timeout: Option<Duration>) -> Result<String> {
        let env = QUIET_ENV.iter().fold(Env::default(), |e, (k, v)| e.with(*k, *v));
        let opts = ExecOpts { cwd: Some(PathBuf::from(cwd)), env, timeout: Some(timeout.unwrap_or(GH_TIMEOUT)), ..ExecOpts::default() };
        let out = self.proc.exec(&self.bin, args, opts).await.map_err(|e| ShipError::Gh(e.to_string()))?;
        if out.exit.success() {
            return Ok(out.stdout_text().trim().to_owned());
        }
        let ended = if out.timed_out {
            format!("gh {} timed out", args.first().map_or("", String::as_str))
        } else {
            format!("gh exited with {}", out.exit.shell_code())
        };
        Err(ShipError::Gh(why(&out.stderr_text(), &ended)))
    }

    async fn json(&self, cwd: &str, args: &[String]) -> Result<Value> {
        let out = self.run(cwd, args, None).await?;
        serde_json::from_str(&out).map_err(|e| ShipError::Gh(format!("gh said something that isn't JSON: {e}")))
    }

    /// `gh pr view <ref>` (a number in `cwd`'s repo, a URL, or a branch).
    async fn pr_view(&self, cwd: &str, pr_ref: &str) -> Result<PrSummary> {
        let args = strings(&["pr", "view", pr_ref, "--json", PR_FIELDS]);
        Ok(pr_summary(&self.json(cwd, &args).await?, 0))
    }

    /// The PR in full for the panel. Its inline threads are a second call that may fail (an old gh, no
    /// access): the rest still shows.
    async fn pr_detail(&self, cwd: &str, pr_ref: &str) -> Result<PrDetail> {
        let j = self.json(cwd, &strings(&["pr", "view", pr_ref, "--json", DETAIL_FIELDS])).await?;
        let url = j.get("url").and_then(Value::as_str).unwrap_or_default();
        let raw = match pull_coords(url) {
            Some((o, r, n)) => self
                .json(cwd, &[String::from("api"), format!("repos/{o}/{r}/pulls/{n}/comments?per_page=100")])
                .await
                .unwrap_or(Value::Null),
            None => Value::Null,
        };
        let threads = threads_of(raw.as_array().map_or(&[][..], Vec::as_slice));
        Ok(pr_detail_of(&j, threads, 0))
    }

    /// A failing Actions job's log (`--log-failed`), "" when gh can't read it.
    pub async fn job_log(&self, cwd: &str, owner: &str, repo: &str, job: &str) -> String {
        let args =
            [String::from("run"), "view".into(), "--job".into(), job.into(), "--log-failed".into(), "-R".into(), format!("{owner}/{repo}")];
        self.run(cwd, &args, Some(Duration::from_secs(60))).await.unwrap_or_default()
    }
}

/// The Steward's reads (ADR-0132): a PR's checks, its review threads, a check's latest run on the base.
impl Gh {
    /// The PR's checks, failing first (`statusCheckRollup` only: no comments call).
    async fn pr_checks(&self, cwd: &str, pr_ref: &str) -> Result<Vec<CheckItem>> {
        let j = self.json(cwd, &strings(&["pr", "view", pr_ref, "--json", "statusCheckRollup"])).await?;
        Ok(wisp_ship_core::check_list(j.get("statusCheckRollup")))
    }

    /// The PR's review threads as GraphQL has them (resolved and outdated ones too: the core picks).
    async fn review_threads(&self, cwd: &str, owner: &str, repo: &str, number: u64) -> Result<Value> {
        let args = [
            String::from("api"),
            "graphql".into(),
            "-f".into(),
            format!("query={}", wisp_ship_core::steward::THREADS_QUERY),
            "-F".into(),
            format!("o={owner}"),
            "-F".into(),
            format!("r={repo}"),
            "-F".into(),
            format!("n={number}"),
        ];
        self.json(cwd, &args).await
    }

    /// Whether the signed-in user opened the PR (false when gh can't tell).
    async fn opened_by_me(&self, cwd: &str, owner: &str, repo: &str, number: u64) -> bool {
        let q = "query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){pullRequest(number:$n){viewerDidAuthor}}}";
        let vars = [format!("query={q}"), format!("o={owner}"), format!("r={repo}"), format!("n={number}")];
        let mut args = strings(&["api", "graphql"]);
        for (i, v) in vars.into_iter().enumerate() {
            args.push(if i == 0 { "-f" } else { "-F" }.into());
            args.push(v);
        }
        let got = self.json(cwd, &args).await.ok();
        got.is_some_and(|j| j["data"]["repository"]["pullRequest"]["viewerDidAuthor"].as_bool() == Some(true))
    }

    /// Whether `check`'s latest run on `base` failed too (false when gh can't tell).
    async fn base_fails(&self, cwd: &str, owner: &str, repo: &str, base: &str, check: &str) -> bool {
        use wisp_ship_core::steward::{base_failed, encode};
        let path = format!("repos/{owner}/{repo}/commits/{}/check-runs?check_name={}&per_page=1", encode(base), encode(check));
        self.json(cwd, &[String::from("api"), path]).await.is_ok_and(|j| base_failed(&j))
    }
}

fn said(e: ShipError) -> ForgeError {
    match e {
        ShipError::Blocked(m) => ForgeError::Blocked(m),
        e => ForgeError::Said(e.to_string()),
    }
}

/// GitHub, the forge for every remote and link no other claims: it's never asked whether it does.
impl Forge for Gh {
    fn name(&self) -> &'static str {
        "gh"
    }
    fn claims(&self, _remote: &Remote) -> bool {
        true
    }
    fn link(&self, url: &str) -> Option<PrLink> {
        pull_coords(url).map(|(_, repo, _)| PrLink { url: url.to_owned(), repo })
    }
    fn view<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrSummary> {
        Box::pin(async move { self.pr_view(&at.dir, &at.pr).await.map_err(said) })
    }
    fn detail<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrDetail> {
        Box::pin(async move { self.pr_detail(&at.dir, &at.pr).await.map_err(said) })
    }
    fn checks<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<CheckItem>> {
        Box::pin(async move { self.pr_checks(&at.dir, &at.pr).await.map_err(said) })
    }
    fn log<'a>(&'a self, dir: &'a str, url: &'a str) -> ForgeFuture<'a, String> {
        Box::pin(async move {
            let Some((owner, repo, job)) = check_log_job(url) else { return Ok(String::new()) };
            Ok(self.job_log(dir, &owner, &repo, &job).await)
        })
    }
    fn fails_on_base<'a>(&'a self, at: &'a PrAt, base: &'a str, check: &'a str) -> ForgeFuture<'a, bool> {
        Box::pin(async move {
            let Some((o, r, _)) = pull_coords(&at.pr) else { return Ok(false) };
            Ok(self.base_fails(&at.dir, &o, &r, base, check).await)
        })
    }
    fn threads<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<OpenThread>> {
        Box::pin(async move {
            let Some((o, r, n)) = pull_coords(&at.pr) else { return Ok(Vec::new()) };
            let j = self.review_threads(&at.dir, &o, &r, n).await.map_err(said)?;
            Ok(wisp_ship_core::steward::threads_from(&j))
        })
    }
    fn is_mine<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, bool> {
        Box::pin(async move {
            let Some((o, r, n)) = pull_coords(&at.pr) else { return Ok(false) };
            Ok(self.opened_by_me(&at.dir, &o, &r, n).await)
        })
    }
    fn diff<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, String> {
        Box::pin(async move { self.run(&at.dir, &strings(&["pr", "diff", &at.pr]), Some(Duration::from_secs(60))).await.map_err(said) })
    }
    fn create<'a>(&'a self, new: &'a NewPr) -> ForgeFuture<'a, PrSummary> {
        Box::pin(async move {
            let out = self.run(&new.dir, &pr_create_args(new), None).await.map_err(said)?;
            self.pr_view(&new.dir, &created_url(&out)).await.map_err(said)
        })
    }
    fn merge<'a>(&'a self, at: &'a PrAt, ask: &'a MergeAsk) -> ForgeFuture<'a, ()> {
        Box::pin(async move {
            let plan = merge_plan(&ask.pr, &at.pr, ask.admin);
            if let Some(ready) = plan.ready {
                self.run(&at.dir, &ready, None).await.map_err(said)?;
            }
            // gh's branch-rules refusal is typed, so the UI asks to bypass or wait; any other failure is as it was
            self.run(&at.dir, &plan.merge, None).await.map(|_| ()).map_err(|e| match e {
                ShipError::Gh(m) if merge_blocked(&m) => ForgeError::Blocked(blocked_text(ask.pr.number)),
                e => said(e),
            })
        })
    }
}

impl Gh {
    /// Where `~/.ssh/config` sends the alias `host` of a remote (`ssh -G`, which connects to nothing).
    pub async fn ssh_host(&self, host: &str) -> Option<String> {
        if host.starts_with('-') {
            return None;
        }
        let opts = ExecOpts { timeout: Some(Duration::from_secs(5)), ..ExecOpts::default() };
        let out = self.proc.exec("ssh", &strings(&["-G", host]), opts).await.ok().filter(|o| o.exit.success())?;
        let text = out.stdout_text();
        let to = text.lines().find_map(|l| l.strip_prefix("hostname "))?.trim().to_ascii_lowercase();
        (!to.is_empty() && to != host).then_some(to)
    }
}

pub fn strings(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}
