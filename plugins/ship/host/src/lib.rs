//! wisp-ship: the wisp.ship plugin. Ship it commits what a worktree task left, pushes its branch and
//! opens (or updates) its PR; it follows the PR (checks, reviews, conflicts), sends the task a follow-up
//! to merge its base in when it conflicts, and squash-merges the exact head that was reviewed. git runs
//! only through `git.service@^1`, gh only through the kernel's proc service, all of it async.

mod agent;
pub mod count;
pub mod draft;
pub mod error;
pub mod flow;
pub mod follow;
mod forge_cmd;
pub mod forges;
pub mod gh;
pub mod ops;
pub mod pasted;
pub mod run_wire;
pub mod runs;
pub mod ship;
pub mod steward;
pub mod tasks;
pub mod wire;

use std::sync::Arc;

use wisp_git_api::GitServiceV1;
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup};
use wisp_proc::Proc;
use wisp_ship_api as api;
use wisp_ship_core::follow::PR_TICK_MS;
use wisp_ship_core::recheck::BOOT_DELAY_MS;

/// The started ship, once its services are there. Each start puts its own (switched off and on, the
/// new one's tasks and writer replace the old one's).
#[derive(Debug, Default)]
pub struct Cell(std::sync::RwLock<Option<Arc<Ship>>>, Arc<wire::Known>);

impl Cell {
    pub fn get(&self) -> Option<Arc<Ship>> {
        self.0.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }
    /// Each session's ship slot as last read or written (the writer's and the followers' shared view).
    pub(crate) fn known(&self) -> Arc<wire::Known> {
        self.1.clone()
    }
    fn set(&self, ship: Arc<Ship>) {
        *self.0.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ship);
    }
}

pub type Slot = Arc<Cell>;

pub use error::ShipError;
pub use ops::Shipper;
pub use ship::{Out, Ship, Sink};
pub use tasks::Tasks;

#[derive(Debug, Default)]
pub struct ShipPlugin {
    slot: Slot,
}

impl ShipPlugin {
    pub fn new() -> Self {
        Self::default()
    }
    /// The running Ship (after start), for an install's own wiring and tests.
    pub fn ship(&self) -> Option<Arc<Ship>> {
        self.slot.get()
    }
}

/// Each announcement as its event, after the call that made it.
fn sink(ctx: &Ctx) -> ship::Sink {
    let ctx = ctx.clone();
    Arc::new(move |out| {
        let call = ctx.root_call();
        match out {
            Out::Step { session, shipping } => {
                ctx.emit(&call, &api::ShipStep { session, shipping });
            }
            Out::ToShip { session, to_ship } => {
                ctx.emit(&call, &api::ToShipChanged { session, to_ship });
            }
            Out::PrOpened { session, repo, pr } => {
                ctx.emit(&call, &api::PrOpened { session, repo, pr });
            }
            Out::PrChanged { session, pr, news } => {
                ctx.emit(&call, &api::PrChanged { session, pr, news });
            }
            Out::Merged { session, prs, sync } => {
                ctx.emit(&call, &api::PrMerged { session, prs, sync });
            }
            Out::FollowUp { session, prompt } => {
                ctx.emit(&call, &api::FollowUpWanted { session: session.clone(), prompt: prompt.clone() });
                wire::send_follow_up(&ctx, session, prompt);
            }
            Out::Fix { .. } => {}
            Out::RunChanged { session, run } => {
                ctx.emit(&call, &api::RunChanged { session, run });
            }
            Out::Wake { session, prompt } => run_wire::wake(&ctx, session, prompt),
        }
    })
}

/// A ship error for task `id`, with v1's reason when runtime has the task but ship doesn't follow it: it runs in its
/// project's own folder, with no worktree to ship from (`ShipError::untracked`, audit B #2).
async fn why(ctx: &wisp_kernel::Ctx, call: &wisp_kernel::Call, id: &str, e: error::ShipError) -> wisp_kernel::WireError {
    let exists = matches!(e, error::ShipError::NotFound(_)) && wire::session(ctx, call, id).await.is_some();
    e.untracked(exists).into()
}

fn get(slot: &Slot) -> Result<Arc<Ship>> {
    slot.get().ok_or_else(|| wisp_kernel::WireError::unavailable("wisp.ship is starting"))
}

/// The ship, following task `id` now if it doesn't yet: ship learns the tasks with a worktree in a pass after it starts
/// (`wire::boot`, 1.5 s on), so `wisp ship <id>` with wisp not running (the CLI starts it) was refused "Ship it works on
/// worktree sessions" for a task that has one (QA 2026-12-02).
async fn ready(ctx: &Ctx, call: &wisp_kernel::Call, slot: &Slot, id: &str) -> Result<Arc<Ship>> {
    let ship = get(slot)?;
    if ship.tasks.get(id).is_none()
        && let Some(s) = wire::session(ctx, call, id).await
    {
        wire::follow_session(&ship, &slot.known(), &s);
    }
    Ok(ship)
}

fn commands(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.command::<api::Track, _, _>(move |_ctx, _call, task| {
        let sl = sl.clone();
        async move {
            get(&sl)?.tasks.put(task);
            Ok(())
        }
    });
    let sl = slot.clone();
    s.command::<api::View, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = ready(&ctx, &call, &sl, &a.session).await?;
            let d = if a.draft.title.is_empty() { draft::draft_for(&ctx, &call, &a.session).await } else { a.draft };
            match ship.view(&call, &a.session, &d).await {
                Ok(v) => Ok(v),
                Err(e) => Err(why(&ctx, &call, &a.session, e).await),
            }
        }
    });
    let sl = slot.clone();
    s.command::<api::ShipIt, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = ready(&ctx, &call, &sl, &a.session).await?;
            if let Err(e) = Ship::steward_mode_ok(&a.steward) {
                return Err(why(&ctx, &call, &a.session, e).await);
            }
            if a.save_task {
                save_task_before_ship(&ctx, &call, &ship, &a.session).await;
            }
            let a = drafted(&ctx, &call, a).await;
            wire::settle_live(&ctx, &call, &ship, &a.session).await;
            let out = match ship.ship_all(&call, &a.session, &a.title, &a.body, a.draft).await {
                Ok(o) => o,
                Err(e) => return Err(why(&ctx, &call, &a.session, e).await),
            };
            track(&ctx, "ship", serde_json::json!({ "draft": a.draft }));
            steward_after_ship(&ctx, &ship, &a.session, &a.steward);
            Ok(out)
        }
    });
    let sl = slot.clone();
    s.command::<api::Write, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = ready(&ctx, &call, &sl, &a.session).await?;
            // where the agent reads the diff: the task's worktree, else its folder
            let task = match ship.task(&a.session) {
                Ok(t) => t,
                Err(e) => return Err(why(&ctx, &call, &a.session, e).await),
            };
            let folder = Ship::gh_dir(&task).await;
            let base = task.repos.first().map(|r| r.worktree.base_ref.clone()).unwrap_or_default();
            let diff = draft::diff_of(&ship, &call, &folder, &base).await;
            let d = draft::write_for(&ctx, &call, &a.session, &folder, &diff).await?;
            track(&ctx, "ship_write", serde_json::json!({}));
            Ok(d)
        }
    });
    pr_commands(s, slot);
}

/// What a shipped task's PR can do after it's open: refresh, details, merge, attach, fix conflicts, recheck.
fn pr_commands(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.command::<api::Refresh, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move { Ok(ready(&ctx, &call, &sl, &a.session).await?.refresh(&call, &a.session).await?) }
    });
    let sl = slot.clone();
    s.command::<api::Details, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move { Ok(ready(&ctx, &call, &sl, &a.session).await?.details(&a.session).await?) }
    });
    let sl = slot.clone();
    s.command::<api::Merge, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let out = match ready(&ctx, &call, &sl, &a.session).await?.merge_all(&call, &a.session, a.admin).await {
                Ok(o) => o,
                Err(e) => return Err(why(&ctx, &call, &a.session, e).await),
            };
            track(&ctx, "merge", serde_json::json!({ "admin": a.admin }));
            Ok(out)
        }
    });
    let sl = slot.clone();
    s.command::<api::Attach, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = ready(&ctx, &call, &sl, &a.session).await?;
            // a task that works in its project's own folder is followed for its PRs alone, as `wisp_pr` does
            if ship.tasks.get(&a.session).is_none()
                && let Some(s) = wire::session(&ctx, &call, &a.session).await
            {
                pasted::ensure_followed(&ship, &s);
            }
            Ok(ship.attach(&call, &a.session, &a.pr, a.remove).await?)
        }
    });
    let sl = slot.clone();
    s.command::<api::FixConflicts, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = ready(&ctx, &call, &sl, &a.session).await?;
            // as Ship does: a click the moment a turn ended found ship's live flag not yet cleared by `turn.ended`,
            // and was refused "try again in a moment" (CI: fix_conflicts_spends_no_turn_when_git_sees_no_conflict)
            wire::settle_live(&ctx, &call, &ship, &a.session).await;
            ship.fix_conflicts(&call, &a.session, true)
                .await?
                .ok_or_else(|| wisp_kernel::WireError::conflict("Could not start the fix: try again in a moment."))
        }
    });
    let sl = slot.clone();
    s.command::<api::Recheck, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move { Ok(ready(&ctx, &call, &sl, &a.session).await?.recheck(&call, &a.session, a.lazy).await?) }
    });
}

impl Plugin for ShipPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        commands(s, &self.slot);
        follow_commands(s, &self.slot);
        agent::register(s, &self.slot);
        run_wire::register(s, &self.slot);
        let known = wire::register(s, &self.slot);
        let slot = self.slot.clone();
        s.on_start(move |ctx| {
            let known = known.clone();
            async move {
                let proc = ctx.service::<Proc>()?;
                let shipper = Shipper {
                    git: ctx.use_service::<GitServiceV1>()?,
                    // `WISP_GH_BIN` as wisp.github, wisp.history and wisp.accounts read it (a test's fake gh, a gh off PATH)
                    gh: gh::Gh::new(
                        (*proc).clone(),
                        std::env::var("WISP_GH_BIN").ok().filter(|b| !b.is_empty()).unwrap_or_else(|| "gh".into()),
                    ),
                    more: forges::more(&ctx),
                    owner: ctx.scope().clone(),
                    clock: ctx.clock()?,
                    tidier: wire::tidier(&ctx),
                };
                let ship = Arc::new(Ship::new(shipper, Arc::new(Tasks::default()), sink(&ctx)));
                ship.set_review_port(review_port(&ctx));
                slot.set(ship.clone());
                wire::start(&ctx, &ship, &known);
                run_wire::start(&ctx, &ship)?;
                start_timers(&ctx, &ship, known)
            }
        });
        Ok(())
    }
}

/// What follows a PR after it's open: a failing check's log, and `ship.steward` (the dialog's toggle, the PR row's
/// Stop, `wisp_ship_steward`, ADR-0132).
fn follow_commands(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.command::<api::CheckLog, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move { Ok(ready(&ctx, &call, &sl, &a.session).await?.check_log(&a.session, &a.url).await?) }
    });
    let sl = slot.clone();
    s.command::<api::PrDiff, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move { Ok(ready(&ctx, &call, &sl, &a.session).await?.pr_diff(&a.session, &a.url).await?) }
    });
    let sl = slot.clone();
    s.command::<api::SetSteward, _, _>(move |ctx, call, a| {
        let sl = sl.clone();
        async move {
            let ship = ready(&ctx, &call, &sl, &a.session).await?;
            let st = ship.set_steward_on(&a.session, &a.pr, &a.mode)?;
            if st.is_some() {
                look_soon(&ctx, &ship, &a.session);
            }
            track(&ctx, "ship.steward", serde_json::json!({ "mode": a.mode }));
            Ok(st)
        }
    });
}

/// The dialog's Keep it green (ADR-0132): set once the PR is there, so its first look has a PR to read.
fn steward_after_ship(ctx: &Ctx, ship: &Arc<Ship>, session: &str, mode: &str) {
    if mode.is_empty() {
        return;
    }
    match ship.set_steward(session, mode) {
        Ok(Some(_)) => look_soon(ctx, ship, session),
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e, task = session, "ship: the Steward"),
    }
}

/// The Steward's first look right after it's switched on, off the command's way (gh takes a few seconds).
fn look_soon(ctx: &Ctx, ship: &Arc<Ship>, session: &str) {
    let (ship, call, id) = (ship.clone(), ctx.root_call(), session.to_owned());
    ctx.spawn(async move {
        if let Err(e) = ship.refresh(&call, &id).await {
            tracing::warn!(error = %e, task = %id, "ship: the Steward's first look");
        }
    });
}

/// wisp.review for the Steward's `review`: its view of the task, and a review by another vendor asked for when the
/// head isn't read yet (`review.maybe` is quiet when one is running or done for that head).
fn review_port(ctx: &Ctx) -> steward::ReviewPort {
    let ctx = ctx.clone();
    Arc::new(move |call, id, head| {
        let c = ctx.clone();
        Box::pin(async move {
            let view = c.run::<wisp_review_api::View>(&call, wisp_review_api::ViewArgs { id: id.clone() }).await.ok().flatten();
            let read = view.as_ref().is_some_and(|v| v.head == head && v.status != wisp_review_api::Status::Running);
            if read {
                return steward::ReviewSaid { view, why: String::new() };
            }
            let a = wisp_review_api::MaybeArgs { id, force: false, pick: Some("other-vendor".into()) };
            let why = match c.run::<wisp_review_api::MaybeReview>(&call, a).await {
                Ok(m) => m.why,
                Err(e) => e.message,
            };
            steward::ReviewSaid { view, why }
        })
    })
}

/// Fix a task's PR conflicts without asking (v1 `defaults.fixConflicts: 'on'`); off unless on.
pub const FIX_CONFLICTS: &str = "ship.fixConflicts";

/// The setting as stored: `true`, or v1's `"on"`.
pub fn fix_conflicts(v: Option<&serde_json::Value>) -> bool {
    matches!(v, Some(serde_json::Value::Bool(true))) || v.and_then(serde_json::Value::as_str) == Some("on")
}

/// The boot recheck once the page has loaded (the tasks with a worktree first), and the 5 s PR tick. Both die with the plugin's scope.
fn start_timers(ctx: &Ctx, ship: &Arc<Ship>, known: Arc<wire::Known>) -> Result<()> {
    let clock = ctx.clock()?;
    let (boot, call, bx) = (ship.clone(), ctx.root_call(), ctx.clone());
    let c = clock.clone();
    ctx.spawn(async move {
        c.sleep(BOOT_DELAY_MS).await;
        wire::boot(&bx, &boot, &known).await;
        let sleeper = c.clone();
        boot.boot(&call, Arc::new(move |ms| sleeper.sleep(ms))).await;
    });
    let (poller, call, cx) = (ship.clone(), ctx.root_call(), ctx.clone());
    ctx.spawn(async move {
        loop {
            clock.sleep(PR_TICK_MS).await;
            // v1 `defaults.fixConflicts`: read each tick, so switching it in Settings counts at the next look
            poller.set_auto_fix(fix_conflicts(cx.setting(FIX_CONFLICTS).as_ref()));
            poller.poll(&call).await;
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;

/// What's left empty filled from the draft the dialog would have shown (the task's answer): `wisp ship` and an agent's
/// ship tool send no body, and the PR opened with an empty description (QA 2026-12-02).
async fn drafted(ctx: &Ctx, call: &wisp_kernel::Call, mut a: api::ShipArgs) -> api::ShipArgs {
    if a.body.trim().is_empty() || a.title.trim().is_empty() {
        let d = draft::draft_for(ctx, call, &a.session).await;
        if a.title.trim().is_empty() {
            a.title = d.title;
        }
        if a.body.trim().is_empty() {
            a.body = d.body;
        }
    }
    a
}

/// A usage event (wisp.telemetry decides whether it goes), off the caller's way.
fn track(ctx: &wisp_kernel::Ctx, event: &'static str, props: serde_json::Value) {
    let c = ctx.clone();
    ctx.spawn(async move {
        let _ = c.run_json(&c.root_call(), "telemetry.track", serde_json::json!({ "event": event, "props": props })).await;
    });
}

/// When the user ticked "Save task to repo (.wisp/)" in Ship it, write the task files into each shipped repo's
/// worktree that has `.wisp/` right before committing so they land in the PR commit.
async fn save_task_before_ship(ctx: &wisp_kernel::Ctx, call: &wisp_kernel::Call, ship: &Ship, session: &str) {
    let Ok(task) = ship.task(session) else { return };
    if task.repos.is_empty() {
        return;
    }
    let repos: Vec<String> = if task.repos.len() == 1 {
        task.repos
            .iter()
            .filter(|r| flow::repo_has_wisp(&r.worktree.path) || flow::repo_has_wisp(&r.worktree.root))
            .map(|r| r.worktree.path.clone())
            .collect()
    } else {
        let statuses = ship.statuses(call, &task).await;
        task.repos
            .iter()
            .zip(statuses)
            .filter(|(r, st)| {
                (st.dirty > 0 || st.ahead > 0 || st.unpushed > 0)
                    && (flow::repo_has_wisp(&r.worktree.path) || flow::repo_has_wisp(&r.worktree.root))
            })
            .map(|(r, _)| r.worktree.path.clone())
            .collect()
    };
    for repo in repos {
        let args = wisp_history_api::TrackArgs { id: session.to_owned(), level: None, repo: Some(repo) };
        if let Err(e) = ctx.run::<wisp_history_api::Track>(call, args).await {
            tracing::warn!(task = session, error = %e.message, "ship: history.track before commit failed");
        }
    }
}
