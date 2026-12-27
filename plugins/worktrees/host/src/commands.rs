//! The plugin's commands (each one's id is its permission: `worktrees.create` → `worktrees:create`).
//! Handlers are thin: the work is in `Engine`, `Cleanup`, `done` and `trust`.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use wisp_kernel::{Call, Ctx, Result as WireResult, Setup};
use wisp_worktrees_api as api;
use wisp_worktrees_core::sweep::{self, DiskLimits};

use crate::ahead::Idle;
use crate::{State, done, prepare, trust};
use wisp_worktrees_core::offer;

/// After a new folder: sizes are stale, and past the cap one sweep comes a few minutes on.
async fn after_add(st: &Arc<State>, ctx: &Ctx, call: &Call, wt: &api::Worktree, session: &str) -> WireResult<()> {
    let (engine, cleanup, _) = st.parts(ctx).await?;
    ctx.emit(call, &api::WorktreeAdded { root: wt.root.clone(), path: wt.path.clone(), session_id: Some(session.to_owned()) });
    cleanup.added().await;
    if cleanup.past_cap().await && !st.cap_pending.swap(true, Ordering::SeqCst) {
        let (st, clock) = (st.clone(), engine.clock.clone());
        ctx.spawn(async move {
            clock.sleep(sweep::CAP_DELAY_MS).await;
            st.cap_pending.store(false, Ordering::SeqCst);
            cleanup.sweep(DiskLimits::default()).await;
        });
    }
    Ok(())
}

/// `worktrees.warm`: the project's remote fetched behind, and its worktree made ahead (ADR-0198) when asked.
async fn warm(st: &Arc<State>, ctx: &Ctx, call: Call, args: api::WarmArgs) -> WireResult<()> {
    let mine = crate::source::my_project(ctx, &call, &args.path).await?;
    let (e, _, _) = st.parts(ctx).await?;
    let ahead = args.ahead && ctx.setting(crate::ahead::MAKE_AHEAD).as_ref().and_then(serde_json::Value::as_bool) == Some(true);
    let (st2, ctx2, path) = (st.clone(), ctx.clone(), mine.to_string_lossy().into_owned());
    // answered at once: the fetch goes on behind (git's own lock shares one in flight, fresh for 60 s)
    ctx.spawn(async move {
        if let Ok(here) = e.repo(&call, &path).await
            && let Err(err) = here.base(&call, true).await
        {
            tracing::debug!(error = %err.message, "worktrees.warm: fetch");
        }
        if ahead {
            make_ahead(&st2, &ctx2, &call, &path, &args.mode).await;
        }
    });
    Ok(())
}

/// The project's worktree made ahead, when it has none that is still at its base; another project's goes.
async fn make_ahead(st: &Arc<State>, ctx: &Ctx, call: &Call, path: &str, mode: &str) {
    let path = &crate::fsx::norm(path).await;
    let Ok((e, _, port)) = st.parts(ctx).await else { return };
    let mut make = st.ahead.typed(path, e.clock.now_ms());
    for s in st.ahead.take_others(path) {
        crate::ahead::drop_spare(&e, call, &s).await;
    }
    if let Some(s) = st.ahead.get(path)
        && crate::ahead::behind(&e, call, &s).await
        && let Some(old) = st.ahead.take(path)
    {
        make = st.ahead.typed(path, e.clock.now_ms());
        crate::ahead::drop_spare(&e, call, &old).await;
    }
    if !make {
        return;
    }
    let made = async {
        let root = e.repo(call, path).await.ok()?.info().root.clone();
        let set = port.settings().await;
        let hold = trust::setup_hold(&e, &set.trust, &root, set.project_ask.as_deref(), mode).await;
        crate::ahead::make(&e, call, path, mode, hold).await
    }
    .await;
    let made_at = made.as_ref().map(|s| s.made_at);
    if let Some(late) = st.ahead.done(path, made) {
        return crate::ahead::drop_spare(&e, call, &late).await;
    }
    let Some(made_at) = made_at else { return };
    let (st, call, path) = (st.clone(), call.clone(), path.to_owned());
    ctx.spawn(async move {
        loop {
            match st.ahead.idle(&path, made_at, e.clock.now_ms()) {
                Idle::Gone => return,
                Idle::Wait(ms) => e.clock.sleep(ms).await,
                Idle::Over(s) => return crate::ahead::drop_spare(&e, &call, &s).await,
            }
        }
    });
}

/// The spares a stopped server left, of every project.
pub(crate) async fn drop_left(ctx: &Ctx, e: &crate::Engine, port: &dyn crate::Port, before: i64) {
    if !crate::ahead::any_left(e).await {
        return;
    }
    for (_, root) in port.projects().await {
        crate::ahead::drop_left(e, &ctx.root_call(), &root, before).await;
    }
}

pub async fn create(st: &Arc<State>, ctx: &Ctx, call: &Call, args: api::CreateArgs) -> WireResult<Option<api::Worktree>> {
    let (engine, _, port) = st.parts(ctx).await?;
    let Ok(here) = engine.repo(call, &args.cwd).await else {
        return Ok(None);
    };
    let set = port.settings().await;
    let hold = trust::setup_hold(&engine, &set.trust, &here.info().root, set.project_ask.as_deref(), &args.mode).await;
    // a recurring run's kept folder another task is working in: that run gets a fresh one (ADR-0108)
    let in_use: Vec<String> = if args.reuse.is_some() {
        port.tasks().await.into_iter().filter(|t| t.busy).flat_map(|t| t.trees.into_iter().map(|x| x.worktree.path)).collect()
    } else {
        Vec::new()
    };
    // a worktree made ahead while it was typed (ADR-0198), else a fresh one
    let got = crate::ahead::claim(&engine, &st.ahead, call, &args, hold.as_ref()).await;
    if let Some(over) = got.over {
        let (e, call) = (engine.clone(), ctx.root_call());
        ctx.spawn(async move { crate::ahead::drop_spare(&e, &call, &over).await });
    }
    let wt = match got.wt {
        Some(w) => Some(w),
        None => engine.create(call, &args, hold, &in_use).await?,
    };
    if let Some(w) = &wt {
        after_add(st, ctx, call, w, &args.session_id).await?;
    }
    Ok(wt)
}

/// Bring in: the offer's paths become tasks in their folders (foreign: never cleaned up); the offer is looked
/// for again after, so what's left of it stays offered.
pub async fn bring_in(st: &Arc<State>, ctx: &Ctx, args: api::BringInArgs) -> WireResult<api::BringInOut> {
    let (_, _, p) = st.parts(ctx).await?;
    let offers = st.offers.lock().await.clone();
    let out = bring(p.as_ref(), &offers, args).await?;
    if !out.created.is_empty() {
        // v1 bring-in.js: how many came in (each task here starts fresh: none resumed a harness session)
        let props = serde_json::json!({ "n": out.created.len(), "resumed": 0 });
        let a =
            wisp_telemetry_api::TrackArgs { event: "worktrees_brought_in".into(), props: props.as_object().cloned().unwrap_or_default() };
        if let Err(err) = ctx.run::<wisp_telemetry_api::Track>(&ctx.root_call(), a).await {
            tracing::warn!(error = %err.message, "worktrees: telemetry.track");
        }
    }
    st.look_for_offers(ctx).await;
    st.refresh(ctx).await;
    Ok(out)
}

/// What Bring in does with the port: the project's folder, the offer's paths only, one task each.
pub async fn bring(p: &dyn crate::Port, offers: &[api::Offer], args: api::BringInArgs) -> WireResult<api::BringInOut> {
    let Some(root) = p.projects().await.into_iter().find(|(n, _)| *n == args.project).map(|(_, r)| r) else {
        return Err(crate::error::WtError::NotFound(format!("no project {}", args.project)).into());
    };
    let Some(o) = offers.iter().find(|o| o.project == args.project) else {
        return Ok(api::BringInOut { created: Vec::new(), skipped: args.paths });
    };
    let (take, skipped) = offer::takes(o, &args.paths);
    let mut created = Vec::new();
    for item in take {
        if let Some(id) = p.bring_in(item.clone(), root.clone()).await {
            created.push(id);
        }
    }
    Ok(api::BringInOut { created, skipped })
}

/// Keep a task's folders (the cleanup and Done leave them), or stop keeping them; an unknown task is `NotFound`.
pub async fn keep(p: &dyn crate::Port, args: api::KeepArgs) -> WireResult<()> {
    if !p.tasks().await.iter().any(|t| t.id == args.id) {
        return Err(crate::error::WtError::NotFound(format!("no task {}", args.id)).into());
    }
    p.set_kept(args.id, args.keep).await;
    Ok(())
}

/// Not now: the project is remembered as dismissed (its offer isn't made again).
pub async fn dismiss(p: &dyn crate::Port, project: &str) {
    let mut set = p.settings().await;
    if !set.dismissed.iter().any(|d| d == project) {
        set.dismissed.push(project.to_owned());
        p.save_settings(set).await;
    }
}

macro_rules! handle {
    ($s:expr, $st:expr, $cmd:ty, |$p:ident, $ctx:ident, $call:ident, $args:ident| $body:expr) => {{
        let st = $st.clone();
        $s.command::<$cmd, _, _>(move |$ctx, $call, $args| {
            let $p = st.clone();
            async move { $body }
        });
    }};
}

/// `worktrees.viewLast`: the last look as it is, no look started and nothing republished (a frequent reader: the
/// Machine page's sample, perf audit 2026-11-18 #4).
pub fn view_last(s: &mut Setup, st: &Arc<State>) {
    handle!(s, st, api::ViewLast, |st, ctx, _call, _args| {
        let (_, c, _) = st.parts(&ctx).await?;
        Ok(c.view(false).await)
    });
}

/// `worktrees.folder`: the task's folder as last measured, measured behind when that's old.
pub fn folder(s: &mut Setup, st: &Arc<State>) {
    handle!(s, st, api::Folder, |st, ctx, call, args| {
        let (_, c, _) = st.parts(&ctx).await?;
        let task =
            ctx.run::<wisp_runtime_api::commands::Get>(&call, wisp_runtime_api::commands::IdArgs { id: args.id.as_str().into() }).await?;
        Ok(c.folder(&task.cwd).await)
    });
}

pub fn register(s: &mut Setup, st: &Arc<State>) {
    handle!(s, st, api::Create, |st, ctx, call, args| create(&st, &ctx, &call, args).await);
    handle!(s, st, api::Warm, |st, ctx, call, args| warm(&st, &ctx, call, args).await);
    handle!(s, st, api::Ensure, |st, ctx, call, args| {
        let (e, _, _) = st.parts(&ctx).await?;
        Ok(e.ensure(&call, &args.worktree).await?)
    });
    handle!(s, st, api::Remove, |st, ctx, call, args| {
        let (e, _, _) = st.parts(&ctx).await?;
        let r = e.remove(&call, &args.worktree, args.opts, None).await?;
        if r.removed {
            ctx.emit(
                &call,
                &api::WorktreeRemoved {
                    root: args.worktree.root.clone(),
                    path: args.worktree.path.clone(),
                    branch_deleted: r.branch_deleted,
                },
            );
        }
        Ok(r)
    });
    handle!(s, st, api::Status, |st, ctx, call, args| {
        let (e, _, _) = st.parts(&ctx).await?;
        Ok(e.status(&call, &args.worktree, args.merged.as_deref()).await?)
    });
    handle!(s, st, api::View, |st, ctx, _call, _args| {
        let (_, c, _) = st.parts(&ctx).await?;
        // the pane opened: Bring in's look starts now, so the answer says it's looking (audit B #18)
        let v = crate::pane::looking_for_offers(c.view(true).await, true);
        // look for Bring in offers again, and republish
        let (me, cx) = (st.clone(), ctx.clone());
        ctx.spawn(async move {
            me.look_for_offers(&cx).await;
            me.refresh(&cx).await;
        });
        Ok(v)
    });
    handle!(s, st, api::Clean, |st, ctx, _call, args| {
        let (_, c, _) = st.parts(&ctx).await?;
        let out = c.clean(args).await?;
        st.refresh(&ctx).await;
        Ok(out)
    });
    handle!(s, st, api::Keep, |st, ctx, _call, args| {
        let (_, _, p) = st.parts(&ctx).await?;
        keep(p.as_ref(), args).await?;
        st.refresh(&ctx).await;
        Ok(())
    });
    handle!(s, st, api::BringIn, |st, ctx, _call, args| bring_in(&st, &ctx, args).await);
    handle!(s, st, api::Dismiss, |st, ctx, _call, args| {
        let (_, _, p) = st.parts(&ctx).await?;
        dismiss(p.as_ref(), &args.project).await;
        st.offers.lock().await.retain(|o| o.project != args.project);
        st.refresh(&ctx).await;
        Ok(())
    });
    handle!(s, st, api::Sweep, |st, ctx, _call, _args| {
        let (_, c, _) = st.parts(&ctx).await?;
        Ok(c.sweep(DiskLimits::default()).await)
    });
    handle!(s, st, api::DoneFolders, |st, ctx, call, args| {
        let (e, _, p) = st.parts(&ctx).await?;
        Ok(done::list(&e, p.as_ref(), &call, &args.session_id, args.sizes).await)
    });
    handle!(s, st, api::DoneApply, |st, ctx, call, args| {
        let (e, _, p) = st.parts(&ctx).await?;
        Ok(done::apply(&e, p.as_ref(), &call, &args).await?)
    });
    handle!(s, st, api::DoneTidy, |st, ctx, call, args| {
        let (e, _, p) = st.parts(&ctx).await?;
        Ok(done::tidy(&e, p.as_ref(), &call, &args.session_id).await)
    });
    handle!(s, st, api::Trust, |st, ctx, _call, args| {
        let (e, _, p) = st.parts(&ctx).await?;
        let mut set = p.settings().await;
        set.trust.trust(&args.key, &args.ids, e.clock.now_ms());
        p.save_settings(set).await;
        Ok(match &args.worktree {
            Some(wt) => prepare::run_held(&e, wt).await,
            None => None,
        })
    });
    handle!(s, st, api::TrustPending, |st, ctx, _call, args| {
        let (e, _, p) = st.parts(&ctx).await?;
        let set = p.settings().await;
        let hooks = trust::hooks_of(&ctx, &args.agent);
        Ok(trust::pending(&set.trust, &args.dir, hooks.as_ref(), args.extra, &e.user_home).await)
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::{MemPort, Port};
    use api::{Offer, OfferItem};

    fn item(path: &str) -> OfferItem {
        OfferItem { path: path.into(), branch: "b".into(), name: "n".into(), dirty: 0, chat: false }
    }

    #[tokio::test]
    async fn keep_pins_a_tasks_worktree_and_an_unknown_task_is_not_found() {
        let port = MemPort::new(vec![crate::TaskInfo { id: "t1".into(), ..crate::TaskInfo::default() }], crate::WtSettings::default());
        keep(port.as_ref(), api::KeepArgs { id: "t1".into(), keep: true }).await.unwrap();
        assert!(port.tasks().await[0].kept);
        keep(port.as_ref(), api::KeepArgs { id: "t1".into(), keep: false }).await.unwrap();
        assert!(!port.tasks().await[0].kept);
        assert!(keep(port.as_ref(), api::KeepArgs { id: "nope".into(), keep: true }).await.is_err());
    }

    /// Bring in makes one task per offered path, in the project's folder, and skips a path the offer doesn't
    /// hold; an unknown project is `NotFound`; Not now is remembered once.
    #[tokio::test]
    async fn bring_in_makes_tasks_of_the_offers_paths_and_not_now_is_remembered() {
        let port = MemPort::new(Vec::new(), crate::WtSettings::default());
        *port.projects.lock().unwrap() = vec![("app".into(), "/src/app".into())];
        let offers = vec![Offer {
            project: "app".into(),
            name: "app".into(),
            from: "git".into(),
            items: vec![item("/src/app-a"), item("/src/app-b")],
            detached: 0,
        }];
        let out = bring(
            port.as_ref(),
            &offers,
            api::BringInArgs { project: "app".into(), paths: vec!["/src/app-b".into(), "/tmp/other".into()] },
        )
        .await
        .unwrap();
        assert_eq!(out.created.len(), 1);
        assert_eq!(out.skipped, ["/tmp/other"]);
        assert_eq!(*port.brought.lock().unwrap(), [("/src/app-b".to_owned(), "/src/app".to_owned())]);
        let none = bring(port.as_ref(), &offers, api::BringInArgs { project: "web".into(), paths: vec![] }).await;
        assert!(none.is_err(), "no such project");
        dismiss(port.as_ref(), "app").await;
        dismiss(port.as_ref(), "app").await;
        assert_eq!(port.settings().await.dismissed, ["app"]);
    }
}
