//! GitHub Actions runs wired to wisp (ADR-0174): the Runs card's and the CLI's commands, the setting, the line the
//! agent reads in its system prompt (`runtime.prompt@1`), pasted run links, and the wake follow-up sent as the task's
//! next turn unless the task is Done or archived by then.

use std::sync::Arc;

use wisp_kernel::{Call, Ctx, Result, Setup, WireError};
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::model::{Session, SessionState};
use wisp_runtime_api::points::{PROMPT, PromptPart};
use wisp_ship_api as api;
use wisp_ship_core::runs::{self, RunRef};

use crate::runs::{OFF, Wanted};
use crate::{Ship, Slot, ready, track};

/// Follow GitHub Actions runs (`ship.runs`): off unless switched on (D-0023).
pub const RUNS: &str = "ship.runs";

/// The setting as stored: on only when `true`.
pub fn runs_on(v: Option<&serde_json::Value>) -> bool {
    matches!(v, Some(serde_json::Value::Bool(true)))
}

/// What the agent is told, while the setting is on.
pub const PROMPT_LINE: &str = "- Waiting on a GitHub Actions run (a release, a deploy, `gh workflow run`)? Attach it to this task with \
`wisp_run` (its link, its id, or `workflow` for the newest run of one) and end your turn: wisp resumes you when it ends, \
with the failed jobs' logs. Don't sleep, poll or `gh run watch` it, and don't spend resume_later on it.";

/// `runtime.prompt@1`: the `wisp_run` line, only while following runs is on.
struct Line(Arc<std::sync::atomic::AtomicBool>);

impl PromptPart for Line {
    fn id(&self) -> &'static str {
        "wisp.ship.runs"
    }
    fn part(&self, _session: &Session) -> String {
        if self.0.load(std::sync::atomic::Ordering::Relaxed) { PROMPT_LINE.to_owned() } else { String::new() }
    }
}

/// The flag the prompt line reads: the started ship's, mirrored each tick (the point is contributed before the ship
/// exists).
pub(crate) type Flag = Arc<std::sync::atomic::AtomicBool>;

/// The task to change, followed now if it wasn't (a task with no worktree, no PR and no run yet).
async fn task_ship(ctx: &Ctx, call: &Call, slot: &Slot, id: &str) -> Result<Arc<Ship>> {
    let ship = ready(ctx, call, slot, id).await?;
    if !ship.runs_on() {
        return Err(WireError::conflict(OFF));
    }
    if ship.tasks.get(id).is_none() {
        let s = ctx.run::<rt::Get>(call, rt::IdArgs { id: id.into() }).await?;
        crate::pasted::ensure_followed(&ship, &s);
    }
    Ok(ship)
}

fn run_ref(a: &api::RunArgs) -> Result<RunRef> {
    runs::parse_ref(&a.run, "").ok_or_else(|| WireError::invalid("Give the run's link, or owner/repo#id."))
}

pub(crate) fn register(s: &mut Setup, slot: &Slot, flag: &Flag) {
    s.contribute(&PROMPT, Arc::new(Line(flag.clone())) as Arc<dyn PromptPart>);
    let sl = slot.clone();
    s.command::<api::RunAttach, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = task_ship(&ctx, &call, &sl, &a.session).await?;
            let run = ship.attach_run(&a.session, &Wanted::Run(run_ref(&a)?), a.wake.unwrap_or(true)).await?;
            track(&ctx, "ship.run_attach", serde_json::json!({ "wake": run.wake }));
            Ok(run)
        }
    });
    let sl = slot.clone();
    s.command::<api::RunDetach, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            ready(&ctx, &call, &sl, &a.session).await?.detach_run(&a.session, &run_ref(&a)?)?;
            Ok(())
        }
    });
    let sl = slot.clone();
    s.command::<api::RunWake, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move { Ok(ready(&ctx, &call, &sl, &a.session).await?.set_run_wake(&a.session, &run_ref(&a)?, a.wake.unwrap_or(true))?) }
    });
    let sl = slot.clone();
    s.command::<api::RunRerun, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = ready(&ctx, &call, &sl, &a.session).await?;
            let run = ship.rerun_run(&a.session, &run_ref(&a)?, a.failed.unwrap_or(true)).await?;
            track(&ctx, "ship.run_rerun", serde_json::json!({ "failed": a.failed.unwrap_or(true) }));
            Ok(run)
        }
    });
    let sl = slot.clone();
    s.command::<api::RunCancel, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move { Ok(ready(&ctx, &call, &sl, &a.session).await?.cancel_run(&a.session, &run_ref(&a)?).await?) }
    });
}

/// The wake follow-up, sent unless the task is Done or archived by now (its row and card still show the result).
pub(crate) fn wake(ctx: &Ctx, session: String, prompt: String) {
    let c = ctx.clone();
    ctx.spawn(async move {
        let call = c.root_call();
        match c.run::<rt::Get>(&call, rt::IdArgs { id: session.as_str().into() }).await {
            Ok(s) if s.archived || s.state == SessionState::Done => return,
            Ok(_) => {}
            Err(_) => return,
        }
        crate::wire::send_follow_up(&c, session, prompt);
    });
}

/// A pasted run link attaches the run (ADR-0174, the rules of ADR-0145): without waking, since whoever pasted it is
/// there. How many attached.
pub async fn attach_links(ship: &Ship, id: &str, text: &str) -> u32 {
    if !ship.runs_on() {
        return 0;
    }
    let has = |r: &RunRef| ship.tasks.get(id).is_some_and(|t| t.runs.iter().any(|x| x.id == r.id && x.repo.eq_ignore_ascii_case(&r.repo)));
    let mut attached = 0;
    for url in runs_in(text) {
        let Some(r) = runs::parse_ref(&url, "") else { continue };
        if has(&r) {
            continue;
        }
        if ship.attach_run(id, &Wanted::Run(r), false).await.is_ok() {
            attached += 1;
        }
    }
    attached
}

/// The run links in a prompt.
pub fn runs_in(text: &str) -> Vec<String> {
    wisp_ship_core::links::run_links(text)
}

/// The runs tick, beside the PR tick: the setting read each time (switching it on starts following the runs already
/// attached), then the due runs read. Lives with the plugin's scope.
pub(crate) fn start(ctx: &Ctx, ship: &Arc<Ship>, flag: Flag) -> Result<()> {
    let clock = ctx.clock()?;
    let (ship, cx) = (ship.clone(), ctx.clone());
    let set = move |ship: &Ship, flag: &Flag, cx: &Ctx| {
        let on = runs_on(cx.setting(RUNS).as_ref());
        ship.set_runs_on(on);
        flag.store(on, std::sync::atomic::Ordering::Relaxed);
    };
    set(&ship, &flag, &cx);
    ctx.spawn(async move {
        loop {
            clock.sleep(wisp_ship_core::follow::PR_TICK_MS).await;
            set(&ship, &flag, &cx);
            // 4 reads a second at most: 20 per 5 s tick
            ship.poll_runs(20).await;
        }
    });
    Ok(())
}
