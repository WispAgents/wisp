//! Ship it wired to runtime: which tasks it follows (a session with a worktree, from `session.changed`
//! and at start), whether each is running or asking, a turn's end (recheck what's left to ship, finish
//! a conflict fix), its slot kept on the session (`ext["wisp.ship"]`, one writer so the latest state
//! lands last) and the list row's fields from that slot (`runtime.summary@1`), and the follow-ups it
//! asks for sent as the task's next turn.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use wisp_kernel::{Call, Ctx, Setup};
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::events::{SessionChanged, SessionDeleted, TurnActivity, TurnEnded, TurnStarted};
use wisp_runtime_api::model::{Session, SessionState, Turn};
use wisp_runtime_api::points::{SUMMARY, SummaryField};
use wisp_ship_api::PLUGIN;
use wisp_ship_core::slot::{self, Facts};

use crate::follow::TurnEnd;
use crate::{Ship, Slot};

const WORKTREES: &str = "wisp.worktrees";

/// The slot each session holds now, as last read or written: a write that says the same is skipped.
#[derive(Debug, Default)]
pub struct Known(Mutex<HashMap<String, Value>>);

impl Known {
    fn set(&self, id: &str, v: Value) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_owned(), v);
    }
    fn get(&self, id: &str) -> Option<Value> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned()
    }
    fn forget(&self, id: &str) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }
}

/// What ship reads of a session.
pub fn facts_of(s: &Session) -> Facts {
    Facts {
        session: s.id.0.clone(),
        cwd: s.cwd.clone(),
        worktree: slot::worktree_of(s.ext_of(WORKTREES)),
        archived: s.archived,
        // a subagent's task (not a crew member's): its lead ships
        child: s.parent_id.is_some() && s.ext_of("wisp.crew").is_null(),
        updated_at: s.updated_at,
    }
}

/// Follows the session as it is now: starts, updates or drops its task, and says whether it runs.
pub fn follow_session(ship: &Ship, known: &Known, s: &Session) {
    let id = s.id.as_str();
    let kept = s.ext_of(PLUGIN);
    known.set(id, kept.clone());
    let mut fresh = false;
    // in one step: a pull request opened while this looked at the row was lost, and merging said there was none.
    // A task already followed keeps its (now empty) state: dropped, the next event would restore it from the
    // slot, which still held what it had before (B56: a detached PR came back, so detaching it twice worked twice)
    ship.tasks.follow(id, |had| {
        fresh = had.is_none();
        slot::sync(had.or_else(|| slot::restore(id, kept)), &facts_of(s))
    });
    // running comes from turn.started / turn.ended once followed: a read taken mid-turn that lands after
    // the turn's end must not mark an idle task running again
    if fresh {
        ship.tasks.set_live(id, s.state == SessionState::Running);
    }
    ship.tasks.set_asking(id, s.state == SessionState::Waiting);
}

pub(crate) async fn session(ctx: &Ctx, call: &Call, id: &str) -> Option<Session> {
    ctx.run::<rt::Get>(call, rt::IdArgs { id: id.into() }).await.ok()
}

/// Asks the runtime whether task `id` is still working when ship's own flag says it is. The flag is cleared by the
/// `turn.ended` handler after it reads the session, so a Ship sent the moment a turn ends (the runtime already
/// shows it ended) was refused "Still working" (macOS CI, `ship_without_a_body_writes_the_tasks_answer_into_the_pr`).
pub(crate) async fn settle_live(ctx: &Ctx, call: &Call, ship: &Ship, id: &str) {
    if ship.tasks.is_live(id)
        && let Some(s) = session(ctx, call, id).await
    {
        settle_from(ship, &s);
    }
}

/// The runtime's word wins over ship's flag: a session that isn't running is no longer live.
pub fn settle_from(ship: &Ship, s: &Session) {
    if s.state != SessionState::Running {
        ship.tasks.set_live(s.id.as_str(), false);
    }
}

/// A merged task's folder goes the way every removal does, through the worktrees plugin (`worktrees.remove`: strict,
/// its per-folder lock, the turns' claims, the folders working tasks are in), never by git behind its back. Keep
/// worktree on (`kept` in worktrees' slot) keeps it; the branch is left to ship (it deletes it only once the folder
/// went). The record removed is the task's own slot when it is that folder (with when wisp made it).
pub fn tidier(ctx: &Ctx) -> crate::ops::Tidier {
    use wisp_ship_core::decide::Tidied;
    use wisp_worktrees_api as wt;
    let ctx = ctx.clone();
    Arc::new(move |call, id, w| {
        let ctx = ctx.clone();
        Box::pin(async move {
            let slot = session(&ctx, &call, &id).await.map_or(Value::Null, |s| s.ext_of(WORKTREES).clone());
            if slot.get("kept").and_then(Value::as_bool) == Some(true) {
                return Tidied::Kept;
            }
            let worktree = serde_json::from_value::<wt::Worktree>(slot).ok().filter(|x| x.path == w.path).unwrap_or_else(|| wt::Worktree {
                cwd: w.path.clone(),
                path: w.path.clone(),
                branch: w.branch.clone(),
                base: w.base.clone(),
                base_ref: w.base_ref.clone(),
                head: w.head.clone(),
                remote: w.remote.clone(),
                root: w.root.clone(),
                foreign: w.foreign,
                ..wt::Worktree::default()
            });
            let opts = wt::RemoveOpts { strict: true, branch: wt::BranchMode::Keep, force: false };
            match ctx.run::<wt::Remove>(&call, wt::RemoveArgs { worktree, opts }).await {
                Ok(r) if r.removed => Tidied::Removed,
                Ok(r) if r.busy => Tidied::Busy,
                Ok(r) if r.foreign => Tidied::Failed("it isn't wisp's".into()),
                Ok(wt::Removed { dirty: Some(n), .. }) => Tidied::Dirty(n),
                // kept with no reason given: in use again by the time worktrees held its lock (a turn started)
                Ok(_) => Tidied::Busy,
                Err(e) => Tidied::Failed(e.message),
            }
        })
    })
}

/// `runtime.summary@1`: Ship it's fields on the task's row.
struct Row;

impl SummaryField for Row {
    fn plugin(&self) -> &str {
        PLUGIN
    }
    fn fields(&self, session: &Session, _last: Option<&Turn>, out: &mut BTreeMap<String, Value>) {
        slot::row_fields(session.ext_of(PLUGIN), out);
    }
}

/// The one writer of the slot: ids come in as tasks change; each write takes the task as it is then.
fn start_writer(ctx: &Ctx, ship: &Arc<Ship>, known: &Arc<Known>) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    ship.tasks.on_change(Arc::new(move |id| {
        let _ = tx.send(id.to_owned());
    }));
    let (cx, ship, known) = (ctx.clone(), ship.clone(), known.clone());
    ctx.spawn(async move {
        while let Some(first) = rx.recv().await {
            let mut ids = vec![first];
            while let Ok(more) = rx.try_recv() {
                if !ids.contains(&more) {
                    ids.push(more);
                }
            }
            for id in ids {
                let Some(task) = ship.tasks.get(&id) else { continue };
                let value = slot::ext_of(&task);
                let was = known.get(&id);
                if was.as_ref().is_some_and(|w| slot::same_news(w, &value)) {
                    continue;
                }
                known.set(&id, value.clone());
                let review = slot::new_head(was.as_ref(), &value);
                let risk = slot::new_open_heads(was.as_ref(), &value);
                // set-ext: whole this loop is the slot's one writer, and the value is ship's own task state, not a read
                let a = rt::SetExtArgs { id: id.as_str().into(), plugin: PLUGIN.into(), value, expect: None };
                if let Err(e) = cx.run::<rt::SetExt>(&cx.root_call(), a).await {
                    known.forget(&id);
                    tracing::warn!(error = %e.message, task = %id, "ship: keeping its slot on the task");
                } else {
                    if review {
                        ask_review(&cx, &id);
                    }
                    if risk {
                        ask_risk(&cx, &id);
                    }
                }
            }
        }
    });
}

/// The open PR has a new head (Ship it pushed, a fix landed): review by another harness decides
/// whether to read it (the setting, the head it last read). Asked after the slot it reads is written.
fn ask_review(ctx: &Ctx, id: &str) {
    let (c, id) = (ctx.clone(), id.to_owned());
    ctx.spawn(async move {
        // wisp.review may be off or absent: then nobody reviews, as asked
        let _ = c.run::<wisp_review_api::MaybeReview>(&c.root_call(), wisp_review_api::MaybeArgs { id, force: false, pick: None }).await;
    });
}

/// An open PR has a new head: merge risk decides whether to judge it (the setting, the heads it judged). Asked after
/// the slot it reads is written.
fn ask_risk(ctx: &Ctx, id: &str) {
    let (c, id) = (ctx.clone(), id.to_owned());
    ctx.spawn(async move {
        // wisp.risk may be off or absent: then nobody judges, as asked
        let _ = c.run::<wisp_risk_api::Judge>(&c.root_call(), wisp_risk_api::JudgeArgs { id, force: false, url: None }).await;
    });
}

/// A follow-up ship asks for (merge the base in), queued behind a running turn, by wisp.
pub(crate) fn send_follow_up(ctx: &Ctx, session: String, prompt: String) {
    if prompt.is_empty() {
        return;
    }
    let c = ctx.clone();
    ctx.spawn(async move {
        let a = rt::FollowUpArgs {
            id: session.as_str().into(),
            text: prompt,
            queue: Some(true),
            by: Some("wisp".into()),
            ..rt::FollowUpArgs::default()
        };
        if let Err(e) = c.run::<rt::FollowUp>(&c.root_call(), a).await {
            tracing::warn!(error = %e.message, task = %session, "ship: sending the conflict fix");
        }
    });
}

/// A turn ended: a conflict fix pushes (or says why not), then what's left to ship is checked again
/// (more changes after a merge bring Ship it back).
async fn turn_ended(ctx: &Ctx, ship: &Arc<Ship>, known: &Known, e: &TurnEnded) {
    let call = ctx.root_call();
    let id = e.session_id.as_str();
    let s = session(ctx, &call, id).await;
    if let Some(s) = &s {
        follow_session(ship, known, s);
    }
    ship.tasks.set_live(id, false);
    if ship.tasks.get(id).is_none() {
        return;
    }
    let end = TurnEnd { interrupted: e.interrupted, queued: s.as_ref().is_some_and(|s| !s.queue.is_empty()), error: e.error_text.clone() };
    let _ = ship.finish_fix(&call, id, end.clone()).await;
    if let Err(e) = ship.finish_steward(&call, id, &end).await {
        tracing::warn!(error = %e, task = id, "ship: pushing the Steward's pass");
    }
    let _ = ship.recheck(&call, id, false).await;
}

/// Every task with a worktree or a ship slot, once the page has loaded; then the boot recheck drains them. One list
/// read and one slots read (perf audit 2026-11-18 #5: was `runtime.get` for every task, 5,000 reads after each start).
pub(crate) async fn boot(ctx: &Ctx, ship: &Arc<Ship>, known: &Known) {
    let call = ctx.root_call();
    let list = ctx.run::<rt::List>(&call, rt::ListArgs { archived: None, limit: None }).await.unwrap_or_default();
    let plugins = vec![PLUGIN.to_owned(), WORKTREES.to_owned(), "wisp.crew".to_owned()];
    let Ok(slots) = ctx.run::<rt::Slots>(&call, rt::SlotsArgs { plugins, all: false, having: Vec::new() }).await else { return };
    let mut ext: HashMap<String, BTreeMap<String, Value>> = slots.into_iter().map(|t| (t.id.0, t.ext)).collect();
    for row in &list {
        let Some(e) = ext.remove(row.id.as_str()) else { continue };
        // nothing to follow without either (`slot::sync`): a crew slot alone is only the `child` fact
        if e.contains_key(PLUGIN) || e.contains_key(WORKTREES) {
            follow_session(ship, known, &session_of(row, e));
        }
    }
}

/// What ship reads of a task (`facts_of`, `follow_session`), from its list row and its slots.
pub(crate) fn session_of(row: &wisp_runtime_api::model::Summary, ext: BTreeMap<String, Value>) -> Session {
    Session {
        id: row.id.clone(),
        cwd: row.cwd.clone(),
        state: row.state,
        archived: row.archived,
        parent_id: row.parent_id.clone(),
        updated_at: row.updated_at,
        created_at: row.created_at,
        ext: ext.into_iter().collect(),
        ..Session::default()
    }
}

/// Subscribes and contributes; the returned `Known` goes to `start` once the ship is there.
pub(crate) fn register(s: &mut Setup, slot: &Slot) -> Arc<Known> {
    s.contribute(&SUMMARY, Arc::new(Row) as Arc<dyn SummaryField>);
    let known = slot.known();
    let (sl, kn) = (slot.clone(), known.clone());
    s.on::<SessionChanged, _, _>(move |ctx, e| {
        let (sl, kn) = (sl.clone(), kn.clone());
        async move {
            let Some(ship) = sl.get() else { return };
            if let Some(s) = session(&ctx, &ctx.root_call(), e.id.as_str()).await {
                follow_session(&ship, &kn, &s);
            }
        }
    });
    let (sl, kn) = (slot.clone(), known.clone());
    s.on::<SessionDeleted, _, _>(move |_ctx, e| {
        let (sl, kn) = (sl.clone(), kn.clone());
        async move {
            if let Some(ship) = sl.get() {
                ship.unwatch(e.id.as_str());
                ship.tasks.remove(e.id.as_str());
                ship.tasks.set_live(e.id.as_str(), false);
            }
            kn.forget(e.id.as_str());
        }
    });
    let sl = slot.clone();
    s.on::<TurnStarted, _, _>(move |ctx, e| {
        let sl = sl.clone();
        async move {
            if let Some(ship) = sl.get() {
                ship.tasks.set_live(e.session_id.as_str(), true);
                // a PR link in the prompt attaches that PR (ADR-0145): off the event's way, gh takes a while
                let c = ctx.clone();
                ctx.spawn(async move { crate::pasted::turn_started(&c, &ship, &e).await });
            }
        }
    });
    on_activity(s, slot);
    let (sl, kn) = (slot.clone(), known.clone());
    s.on::<TurnEnded, _, _>(move |ctx, e| {
        let (sl, kn) = (sl.clone(), kn.clone());
        async move {
            let Some(ship) = sl.get() else { return };
            // off the event's way: git and gh take a while
            let c = ctx.clone();
            ctx.spawn(async move { turn_ended(&c, &ship, &kn, &e).await });
        }
    });
    known
}

/// An edit (or a command) in a running turn: the head's Changes figures are counted again, as it works.
fn on_activity(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.on::<TurnActivity, _, _>(move |_ctx, e| {
        let sl = sl.clone();
        async move {
            if let Some(ship) = sl.get()
                && crate::count::touches_files(&e.items)
            {
                ship.ask_recount(e.session_id.as_str());
            }
        }
    });
}

/// Once the ship is there: the slot's writer.
pub(crate) fn start(ctx: &Ctx, ship: &Arc<Ship>, known: &Arc<Known>) {
    start_writer(ctx, ship, known);
    start_counter(ctx, ship);
}

/// The tasks whose worktree changed are counted again (`Ship::recount`), each off the others' way.
fn start_counter(ctx: &Ctx, ship: &Arc<Ship>) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    ship.on_recount(tx);
    let (cx, ship) = (ctx.clone(), ship.clone());
    ctx.spawn(async move {
        while let Some(id) = rx.recv().await {
            let (c, s) = (cx.clone(), ship.clone());
            cx.spawn(async move { s.recount(&c.root_call(), &id).await });
        }
    });
}
