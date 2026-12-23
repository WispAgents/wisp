//! `ship.agent.run`: the `wisp_run` tool (ADR-0176), the same way for GitHub Actions runs.
//!
//! `ship.agent.pr`: the `wisp_pr` tool (v1 POST /internal/prs). The agent attaches a GitHub PR to its task, or
//! detaches one; it shows on the task's PR row like one Ship it opened, and wisp follows its checks and reviews.
//! A subagent's PR goes on its lead's task (unless it's a crew member's own), where the user looks. Answers
//! `{ text }`, or `{ error }` for a refusal the agent reads.

use serde_json::Value;
use wisp_kernel::caps::capped_refusal;
use wisp_kernel::{Setup, WireError};
use wisp_runtime_api::commands as rt;
use wisp_ship_api as api;

use wisp_ship_core::runs;

use crate::runs::Wanted;
use crate::{Ship, Slot, get, track};

fn said(text: String) -> api::AgentText {
    api::AgentText { text: Some(text), error: None }
}

fn refused(error: impl Into<String>) -> api::AgentText {
    api::AgentText { text: None, error: Some(error.into()) }
}

/// The PR as the agent gave it: a string, or a number.
fn pr_ref(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// `#12` or `12`: a number in the task's own repo (all a capped task may name; a URL could be any repo of theirs).
fn is_number(r: &str) -> bool {
    let d = r.strip_prefix('#').unwrap_or(r);
    !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
}

/// What `wisp_run` names, from its arguments: a workflow's newest run, a run's link, `owner/repo#id`, or an id (with
/// `repo`, else the task's repo as gh finds it in the task's folder).
fn wanted(a: &api::AgentRunArgs) -> Result<Wanted, String> {
    if !a.workflow.trim().is_empty() {
        return Ok(Wanted::Newest {
            repo: a.repo.trim().to_owned(),
            workflow: a.workflow.trim().to_owned(),
            branch: a.branch.trim().to_owned(),
        });
    }
    let r = pr_ref(&a.run);
    if let Some(x) = runs::parse_ref(&r, &a.repo) {
        return Ok(Wanted::Run(x));
    }
    match r.strip_prefix('#').unwrap_or(&r).parse::<u64>() {
        Ok(id) if id > 0 && a.repo.trim().is_empty() => Ok(Wanted::Run(runs::RunRef { repo: String::new(), id })),
        _ => Err("Give a run's link (https://github.com/owner/repo/actions/runs/123), its id, or a workflow (release.yml).".into()),
    }
}

pub(crate) fn register(s: &mut Setup, slot: &Slot) {
    register_run(s, slot);
    let sl = slot.clone();
    s.command::<api::AgentPr, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = get(&sl)?;
            let Ok(own) = ctx.run::<rt::Get>(&call, rt::IdArgs { id: a.session.as_str().into() }).await else {
                return Ok(refused("no such session"));
            };
            let pr = pr_ref(&a.pr);
            if call.caller().set.starts_with("agent:capped") && !a.remove && !is_number(&pr) {
                return Ok(said(capped_refusal("read a PR by URL: give its number in this task’s repo")));
            }
            // the agent's token reads its own task; its lead is read as wisp.ship
            let root = ctx.root_call();
            let lead = match &own.parent_id {
                Some(p) if own.ext_of("wisp.crew").is_null() => ctx.run::<rt::Get>(&root, rt::IdArgs { id: p.clone() }).await.ok(),
                _ => None,
            };
            let agent = own.agent.clone();
            let t = lead.unwrap_or(own);
            let id = t.id.to_string();
            crate::pasted::ensure_followed(&ship, &t);
            let had: Vec<String> =
                ship.tasks.get(&id).map(|t| wisp_ship_core::pr_wait::prs(&t).map(|p| p.url.clone()).collect()).unwrap_or_default();
            let got = ship.attach(&root, &id, &pr, a.remove).await;
            if let (Ok(x), false) = (&got, a.remove) {
                let set = ctx.setting("ship.steward");
                let on = ship.steward_new(&id, &x.pr, had.contains(&x.pr.url), set.as_ref().and_then(Value::as_str)).await;
                if let Err(e) = on {
                    tracing::warn!(error = %e, task = %id, "ship: the Steward of a PR the agent opened");
                }
            }
            let out = match got {
                Ok(x) if a.wait && !a.remove => said(format!("{} {}", x.text, wait_text(&ship, &id, &x.pr))),
                Ok(x) => said(x.text),
                Err(e) => refused(WireError::from(e).message),
            };
            track(&ctx, "wisp_pr", serde_json::json!({ "agent": agent, "remove": a.remove, "wait": a.wait }));
            Ok(out)
        }
    });
}

/// `wisp_pr` with `wait`: wait on the PR's checks, or say they already finished.
fn wait_text(ship: &Ship, id: &str, pr: &wisp_ship_api::PrSummary) -> String {
    match ship.wait_on(id, pr) {
        Ok(true) => "wisp resumes you when its checks finish: end your turn now.".into(),
        Ok(false) if pr.is_open() => {
            format!("Its checks already finished ({}): nothing to wait for.", wisp_ship_core::pr_wait::tally(pr))
        }
        Ok(false) => format!("It is {}: nothing to wait for.", pr.state.to_lowercase()),
        Err(e) => format!("wisp could not wait on it: {}", WireError::from(e).message),
    }
}

/// `ship.agent.run`: the `wisp_run` tool (ADR-0176). Like `wisp_pr`: a subagent's run goes on its lead's task.
fn register_run(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.command::<api::AgentRun, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = get(&sl)?;
            let Ok(own) = ctx.run::<rt::Get>(&call, rt::IdArgs { id: a.session.as_str().into() }).await else {
                return Ok(refused("no such session"));
            };
            let want = match wanted(&a) {
                Ok(w) => w,
                Err(e) => return Ok(refused(e)),
            };
            // a capped task names runs of its own repo only: an id, or a workflow, never another repo's link
            let other_repo = matches!(&want, Wanted::Run(r) if !r.repo.is_empty()) || !a.repo.trim().is_empty();
            if call.caller().set.starts_with("agent:capped") && !a.remove && other_repo {
                return Ok(said(capped_refusal("read a run by URL or repo: give its id, or its workflow, in this task’s repo")));
            }
            let root = ctx.root_call();
            let lead = match &own.parent_id {
                Some(p) if own.ext_of("wisp.crew").is_null() => ctx.run::<rt::Get>(&root, rt::IdArgs { id: p.clone() }).await.ok(),
                _ => None,
            };
            let agent = own.agent.clone();
            let t = lead.unwrap_or(own);
            let id = t.id.to_string();
            crate::pasted::ensure_followed(&ship, &t);
            let out = if a.remove {
                let Wanted::Run(r) = &want else { return Ok(refused("Give the run's link or id to detach it.")) };
                match ship.detach_run(&id, r) {
                    Ok(gone) => said(format!("Stopped following {}.", runs::label(&gone))),
                    Err(e) => refused(WireError::from(e).message),
                }
            } else {
                match ship.attach_run(&id, &want, a.wake.unwrap_or(true)).await {
                    Ok(run) => said(runs::attach_text(&run, ship.shipper.now())),
                    Err(e) => refused(WireError::from(e).message),
                }
            };
            track(&ctx, "wisp_run", serde_json::json!({ "agent": agent, "remove": a.remove, "workflow": !a.workflow.is_empty() }));
            Ok(out)
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capped_task_names_a_pr_by_its_number_only() {
        assert!(is_number("12") && is_number("#12"));
        assert!(!is_number("https://github.com/o/r/pull/12") && !is_number("#") && !is_number(""));
        assert_eq!(pr_ref(&serde_json::json!(7)), "7");
        assert_eq!(pr_ref(&serde_json::json!(" #7 ")), "#7");
    }

    #[test]
    fn wisp_run_takes_a_link_an_id_or_a_workflow() {
        // wisp.mcp always sets `session`
        let a = |mut v: serde_json::Value| {
            v["session"] = "s".into();
            serde_json::from_value::<api::AgentRunArgs>(v).unwrap()
        };
        let link = wanted(&a(serde_json::json!({ "run": "https://github.com/o/r/actions/runs/5/job/1" }))).unwrap();
        assert!(matches!(link, Wanted::Run(r) if r.repo == "o/r" && r.id == 5));
        let bare = wanted(&a(serde_json::json!({ "run": 42 }))).unwrap();
        assert!(matches!(bare, Wanted::Run(r) if r.repo.is_empty() && r.id == 42), "the task's own repo, as gh finds it");
        let with_repo = wanted(&a(serde_json::json!({ "run": "#42", "repo": "o/r" }))).unwrap();
        assert!(matches!(with_repo, Wanted::Run(r) if r.repo == "o/r"));
        let newest = wanted(&a(serde_json::json!({ "workflow": " release.yml ", "branch": "main" }))).unwrap();
        assert!(matches!(newest, Wanted::Newest { workflow, branch, .. } if workflow == "release.yml" && branch == "main"));
        for bad in [serde_json::json!({}), serde_json::json!({ "run": "https://github.com/o/r/pull/1" }), serde_json::json!({ "run": "0" })]
        {
            assert!(wanted(&a(bad)).is_err());
        }
    }
}
