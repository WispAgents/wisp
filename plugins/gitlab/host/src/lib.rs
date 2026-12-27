//! wisp-gitlab: a `ship.forge` for merge requests on gitlab.com and self-hosted GitLab (ADR-0265), over its REST API
//! v4. Off until `gitlab.enabled`: then ship's own dialog, card, panel, Steward, `wisp_pr` and CLI work on them.

mod api;
mod git;

use std::sync::Arc;

use serde_json::{Value, json};
use wisp_gitlab_core::read::{self, Mr};
use wisp_gitlab_core::{At, Hosts, hosts, words};
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup};
use wisp_ship_api::{
    CheckItem, FORGE, Forge, ForgeFuture, ForgeResult, MergeAsk, NewPr, OpenThread, PrAt, PrDetail, PrLink, PrSummary, Remote,
};

use api::{Api, said};

/// Pages of 100 read of a merge request's jobs, discussions and files.
const PAGES: u32 = 3;
/// Its whole diff.
const DIFF_PAGES: u32 = 10;
/// How long a merge waits for GitLab to work out whether it can (it does that anew after a push or a title change).
const CHECK_TRIES: u32 = 10;
const CHECK_MS: u64 = 1000;

#[derive(Debug, Default)]
pub struct GitlabPlugin;

impl Plugin for GitlabPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let gitlab = Gitlab { api: Api { ctx: s.ctx() } };
        s.contribute(&FORGE, Arc::new(gitlab) as Arc<dyn Forge>);
        s.on_start(|ctx| async move {
            git::sign_in(&ctx).await;
            Ok(())
        });
        Ok(())
    }
}

struct Gitlab {
    api: Api,
}

impl Gitlab {
    /// The servers it answers for; None while it's off.
    fn hosts(&self) -> Option<Hosts> {
        let ctx: &Ctx = &self.api.ctx;
        let on = ctx.setting("gitlab.enabled").and_then(|v| v.as_bool()) == Some(true);
        on.then(|| Hosts::parse(ctx.setting("gitlab.hosts").as_ref().and_then(Value::as_str).unwrap_or_default()))
    }

    /// Which merge request `at` names: its link, its number, or its branch.
    async fn locate(&self, at: &PrAt) -> ForgeResult<At> {
        let hosts = self.hosts().ok_or_else(|| said("GitLab is off: switch it on in Settings."))?;
        if at.pr.contains("://") {
            return hosts.merge_request(&at.pr).ok_or_else(|| said(format!("{} isn't a merge request's link.", at.pr)));
        }
        let (site, project) = at.remote.as_ref().and_then(|r| hosts.of_remote(r)).ok_or_else(|| said("This repo isn't on GitLab."))?;
        if let Ok(n) = at.pr.parse() {
            return Ok(At { site, project, n });
        }
        let found = self.find(&At { site, project, n: 0 }, &format!("source_branch={}", hosts::encode(&at.pr))).await?;
        found.ok_or_else(|| said(format!("No open merge request for {}.", at.pr)))
    }

    /// The project's newest open merge request that fits `query`.
    async fn find(&self, at: &At, query: &str) -> ForgeResult<Option<At>> {
        let list = self.api.get(&at.site, &at.project, &format!("{}/merge_requests?state=opened&per_page=1&{query}", at.api())).await?;
        Ok(list[0]["iid"].as_u64().map(|n| At { n, ..at.clone() }))
    }

    async fn read(&self, at: &At) -> ForgeResult<Mr> {
        let mr = self.api.get(&at.site, &at.project, &at.mr()).await?;
        let approvals = async {
            if mr["state"] != "opened" {
                return Value::Null;
            }
            self.api.get(&at.site, &at.project, &format!("{}/approvals", at.mr())).await.unwrap_or_default()
        };
        let jobs = async {
            let Some((project, id)) = read::pipeline(&mr) else { return Vec::new() };
            // a fork's jobs may be out of this account's sight: the pipeline's own state is on the merge request
            self.api.list(&at.site, &at.project, &format!("/projects/{project}/pipelines/{id}/jobs"), PAGES).await.unwrap_or_default()
        };
        let (approvals, jobs) = futures::join!(approvals, jobs);
        Ok(Mr { mr, approvals, jobs })
    }

    async fn files(&self, at: &At, pages: u32) -> ForgeResult<Vec<Value>> {
        self.api.list(&at.site, &at.project, &format!("{}/diffs", at.mr()), pages).await
    }

    async fn discussions(&self, at: &At) -> ForgeResult<Vec<Value>> {
        self.api.list(&at.site, &at.project, &format!("{}/discussions", at.mr()), PAGES).await
    }

    async fn open(&self, new: &NewPr) -> ForgeResult<PrSummary> {
        let (site, project) = self.hosts().and_then(|h| h.of_remote(&new.remote)).ok_or_else(|| said("This repo isn't on GitLab."))?;
        let mut at = At { site, project, n: 0 };
        let title = new.title.trim();
        let body = json!({
            "source_branch": new.branch,
            "target_branch": new.base,
            "title": if new.draft { format!("Draft: {title}") } else { title.to_owned() },
            "description": new.body.trim(),
        });
        let a = self.api.send(&at.site, "POST", &format!("{}/merge_requests", at.api()), Some(&body)).await?;
        if a.status == 409 {
            // somebody opened it already: the push updated it
            let query = format!("source_branch={}&target_branch={}", hosts::encode(&new.branch), hosts::encode(&new.base));
            at = self.find(&at, &query).await?.ok_or_else(|| said(words::said(&a.body)))?;
        } else if a.ok() {
            at.n = a.json()["iid"].as_u64().ok_or_else(|| said(format!("{} opened it but didn't say its number.", at.site.host)))?;
        } else {
            return Err(said(words::refused(&at.site, &at.project, a.status, &a.body, a.by_token)));
        }
        Ok(read::summary(&at, &self.read(&at).await?))
    }

    async fn squash(&self, at: &At, ask: &MergeAsk) -> ForgeResult<()> {
        if ask.admin {
            return Err(said("GitLab has no way past a project's merge rules."));
        }
        let pr = &ask.pr;
        if pr.draft {
            let title = json!({ "title": read::undrafted(&pr.title) });
            self.api.ask(&at.site, &at.project, "PUT", &at.mr(), Some(&title)).await?;
        }
        let body = json!({ "sha": pr.head, "squash": true, "should_remove_source_branch": false });
        for _ in 0..CHECK_TRIES {
            let a = self.api.send(&at.site, "PUT", &format!("{}/merge", at.mr()), Some(&body)).await?;
            if a.ok() {
                return Ok(());
            }
            if a.status == 409 {
                return Err(said(format!("!{} has new commits since you looked: look at them, then merge.", at.n)));
            }
            if !matches!(a.status, 401 | 405 | 406 | 422) {
                return Err(said(words::refused(&at.site, &at.project, a.status, &a.body, a.by_token)));
            }
            let mr = self.api.get(&at.site, &at.project, &at.mr()).await?;
            let status = mr["detailed_merge_status"].as_str().unwrap_or_default();
            if !read::checking(status) || a.status == 401 {
                return Err(said(match (words::held(at.n, status, &pr.base), a.status) {
                    (Some(why), _) => why,
                    (None, 401) => format!("This account may not merge into {} in {}.", pr.base, at.project),
                    (None, _) => format!("!{} can't merge: {}", at.n, words::said(&a.body)),
                }));
            }
            self.api.ctx.clock().map_err(|e| said(e.message))?.sleep(CHECK_MS).await;
        }
        Err(said(format!("GitLab is still working out whether !{} can merge: try again in a moment.", at.n)))
    }
}

impl Forge for Gitlab {
    fn name(&self) -> &'static str {
        "GitLab"
    }
    fn claims(&self, remote: &Remote) -> bool {
        self.hosts().is_some_and(|h| h.of_remote(remote).is_some())
    }
    fn link(&self, url: &str) -> Option<PrLink> {
        let at = self.hosts()?.merge_request(url)?;
        Some(PrLink { url: at.url(), repo: at.project.rsplit('/').next().unwrap_or_default().to_owned() })
    }
    fn view<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrSummary> {
        Box::pin(async move {
            let at = self.locate(at).await?;
            Ok(read::summary(&at, &self.read(&at).await?))
        })
    }
    fn detail<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrDetail> {
        Box::pin(async move {
            let at = self.locate(at).await?;
            let reviewers = async { self.api.get(&at.site, &at.project, &format!("{}/reviewers", at.mr())).await.unwrap_or_default() };
            let (mr, talk, files, reviewers) = futures::join!(self.read(&at), self.discussions(&at), self.files(&at, PAGES), reviewers);
            // GitLab before 15.7 has no `/diffs`: the panel does without its files
            let files = files.unwrap_or_default();
            Ok(read::detail(&at, &mr?, &talk?, &files, reviewers.as_array().map_or(&[], Vec::as_slice)))
        })
    }
    fn checks<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<CheckItem>> {
        Box::pin(async move { Ok(read::checks(&self.read(&self.locate(at).await?).await?)) })
    }
    fn log<'a>(&'a self, _dir: &'a str, url: &'a str) -> ForgeFuture<'a, String> {
        Box::pin(async move {
            let Some(at) = self.hosts().and_then(|h| h.job(url)) else { return Ok(String::new()) };
            let a = self.api.ask(&at.site, &at.project, "GET", &format!("{}/jobs/{}/trace", at.api(), at.n), None).await?;
            Ok(read::plain_log(&String::from_utf8_lossy(&a.body)))
        })
    }
    fn fails_on_base<'a>(&'a self, at: &'a PrAt, base: &'a str, check: &'a str) -> ForgeFuture<'a, bool> {
        Box::pin(async move {
            let at = self.locate(at).await?;
            let path = format!("{}/pipelines?ref={}&per_page=20", at.api(), hosts::encode(base));
            let pipelines = self.api.get(&at.site, &at.project, &path).await?;
            let Some((id, failed)) = read::last_ended(pipelines.as_array().map_or(&[], Vec::as_slice)) else { return Ok(false) };
            if !failed || check == read::PIPELINE {
                return Ok(failed);
            }
            let jobs = self.api.list(&at.site, &at.project, &format!("{}/pipelines/{id}/jobs?scope[]=failed", at.api()), PAGES).await?;
            Ok(jobs.iter().any(|j| j["name"] == check))
        })
    }
    fn threads<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<OpenThread>> {
        Box::pin(async move {
            let at = self.locate(at).await?;
            let path = at.mr();
            let (mr, talk) = futures::join!(self.api.get(&at.site, &at.project, &path), self.discussions(&at));
            Ok(read::open_threads(&mr?, &talk?))
        })
    }
    fn is_mine<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, bool> {
        Box::pin(async move {
            let at = self.locate(at).await?;
            let path = at.mr();
            let (mr, me) = futures::join!(self.api.get(&at.site, &at.project, &path), self.api.get(&at.site, &at.project, "/user"));
            let (mr, me) = (mr?, me?);
            Ok(me["id"].is_u64() && me["id"] == mr["author"]["id"])
        })
    }
    fn diff<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, String> {
        Box::pin(async move { Ok(read::diff(&self.files(&self.locate(at).await?, DIFF_PAGES).await?)) })
    }
    fn create<'a>(&'a self, new: &'a NewPr) -> ForgeFuture<'a, PrSummary> {
        Box::pin(self.open(new))
    }
    fn merge<'a>(&'a self, at: &'a PrAt, ask: &'a MergeAsk) -> ForgeFuture<'a, ()> {
        Box::pin(async move { self.squash(&self.locate(at).await?, ask).await })
    }
}

#[cfg(test)]
mod tests;
