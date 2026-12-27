//! wisp.pad host (ADR-0278): the lines, and what they become.
//!
//! - **Lines** (`store.rs`, `pad.list`, `pad.put`): one row each on the `pad` topic. A client writes the lines it
//!   changed; which task a line runs as is only ever written here.
//! - **Running** (`run.rs`, `pad.run`, `pad.send`): a line is claimed before its task is made, so two presses start one.
//!   Its pull request merged: the line is done, and stays so when the task is deleted.
//! - **Asking** (`asks.rs`, `pad.ask`, `pad.sort`): one short read-only run (`runtime.quick`). It proposes; you decide.
//! - **Listening** (`hear.rs`, `pad.listen`, `pad.hear`, `pad.heard`, `pad.said`): a note that was spoken, and what an
//!   agent made of it (ADR-0299).
//! - **Agents** (`tool.rs`, `pad.suggest`): they read the project's lines and suggest new ones, which wait for you.
//!
//! resources: data-only (what you wrote down is your own state; nothing in it is setup to declare in wisp.yml).

mod asks;
mod hear;
mod run;
mod store;
mod tool;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hear::Ears;
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_pad_api::{self as api, Heard, Line, Said};
use wisp_pad_core::outline;
use wisp_runtime_api::events::SessionDeleted;
use wisp_ship_api::PrMerged;
use wisp_store::{Query, Store};

pub const PLUGIN_ID: &str = api::PLUGIN;

pub(crate) type Slot = Arc<OnceLock<Store>>;

pub(crate) fn state(slot: &Slot) -> Result<Store> {
    slot.get().cloned().ok_or_else(|| WireError::unavailable("wisp.pad is starting"))
}

pub(crate) fn now(ctx: &Ctx) -> i64 {
    ctx.clock().map_or(0, |c| c.now_ms())
}

pub(crate) fn db(e: &wisp_store::StoreError) -> WireError {
    WireError::internal(format!("pad: {e}"))
}

/// Why a line can't be kept as it came.
fn wrong(l: &Line) -> Option<String> {
    let id = l.id.len() <= 64 && l.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !id {
        return Some("A line needs an id of letters, digits and dashes.".into());
    }
    if l.text.chars().count() > api::TEXT_MAX {
        return Some(format!("A line holds at most {} characters.", api::TEXT_MAX));
    }
    (!l.ord.is_finite()).then(|| "A line's place must be a number.".into())
}

/// A line that was removed, as far as only the wisp knows it.
#[derive(Clone)]
struct Kept {
    id: String,
    task: Option<String>,
    heard: Option<Heard>,
    said: Vec<Said>,
}

/// Lines that were removed, the newest last: one put back runs as what it did, not again, and says what it heard.
type Gone = Arc<Mutex<VecDeque<Kept>>>;
/// How many are remembered: undo reaches 50 steps back.
const GONE: usize = 1_000;

fn lock(gone: &Gone) -> std::sync::MutexGuard<'_, VecDeque<Kept>> {
    gone.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn put(st: &Store, a: api::PutArgs, now: i64, gone: Gone) -> Result<api::Ack> {
    if let Some(why) = a.lines.iter().find_map(wrong) {
        return Err(WireError::invalid(why));
    }
    let kept = st
        .write(move |w| {
            let mut fresh = std::collections::BTreeMap::<String, usize>::new();
            let mut lines = Vec::new();
            for mut l in a.lines {
                if l.id.is_empty() {
                    l.id = wisp_kernel::ids::uuid7().replace('-', "");
                    let last =
                        store::in_write(w, &Query::new().eq("project", l.project.as_str()))?.iter().map(|x| x.ord).fold(0.0, f64::max);
                    #[allow(clippy::cast_precision_loss)] // lines in one call
                    let n = lines.len() as f64;
                    l.ord = last + 1024.0 * (n + 1.0);
                }
                let old = store::get(w, &l.id)?;
                l.depth = l.depth.min(api::DEPTH);
                if let Some(old) = &old {
                    l.at = old.at;
                    // the task was started here: a line written before the client knew doesn't lose it
                    l.task.clone_from(&old.task);
                    l.from = l.from.filter(|_| old.from.is_some());
                    hear::written(&mut l, old.heard.as_ref());
                } else {
                    let mut back = lock(&gone).iter().rev().find(|x| x.id == l.id).cloned();
                    let mut own = back.as_mut().and_then(|b| b.heard.take());
                    own.iter_mut().for_each(hear::stopped);
                    hear::written(&mut l, own.as_ref());
                    if let Some(b) = &back {
                        store::said_more(w, &l.id, &b.said)?;
                    }
                    (l.at, l.task, l.from) = (now, back.and_then(|b| b.task), None);
                    *fresh.entry(l.project.clone()).or_default() += 1;
                }
                if let Some(d) = &mut l.done
                    && d.at == 0
                {
                    d.at = now;
                }
                lines.push(l);
            }
            for (project, n) in fresh {
                if store::in_write(w, &Query::new().eq("project", project.as_str()))?.len() + n > api::LINES_MAX {
                    return Ok(false);
                }
            }
            for l in &lines {
                store::put(w, l)?;
            }
            for id in a.remove {
                if let Some(l) = store::get(w, &id)?.filter(|l| l.task.is_some() || l.heard.is_some()) {
                    let said = if l.heard.is_some() { store::said_in(w, &id)? } else { Vec::new() };
                    store::said_none(w, &id)?;
                    let mut gone = lock(&gone);
                    gone.push_back(Kept { id: id.clone(), task: l.task, heard: l.heard, said });
                    let over = gone.len().saturating_sub(GONE);
                    gone.drain(..over);
                }
                w.del(api::KIND, id)?;
            }
            Ok(true)
        })
        .await
        .map_err(|e| db(&e))?;
    if kept { Ok(api::Ack { ok: true }) } else { Err(WireError::invalid(format!("A project's Pad holds {} lines.", api::LINES_MAX))) }
}

#[derive(Debug, Default)]
pub struct PadPlugin;

/// What a task's end does to the lines it ran as.
fn events(s: &mut Setup, slot: &Slot, gone: &Gone) {
    let sl = slot.clone();
    s.on::<PrMerged, _, _>(move |ctx, e| {
        let sl = sl.clone();
        async move {
            let Ok(st) = state(&sl) else { return };
            if let Err(err) = run::merged(&ctx, &st, &e.session, &e.prs).await {
                tracing::warn!(error = %err.message, task = %e.session, "pad: a merged line wasn't marked done");
            }
        }
    });
    let (sl, gone) = (slot.clone(), gone.clone());
    s.on::<SessionDeleted, _, _>(move |_ctx, e| {
        for x in lock(&gone).iter_mut().filter(|x| x.task.as_ref() == Some(&e.id.0)) {
            x.task = None;
        }
        let sl = sl.clone();
        async move {
            let Ok(st) = state(&sl) else { return };
            if let Err(err) = run::let_go(&st, e.id.0.clone()).await {
                tracing::warn!(error = %err.message, task = %e.id.0, "pad: a line still names a deleted task");
            }
        }
    });
}

fn listening(s: &mut Setup, slot: &Slot, ears: &Ears) {
    let (sl, e) = (slot.clone(), ears.clone());
    s.command::<api::ListenCmd, _, _>(move |ctx, _, a| {
        let (sl, e) = (sl.clone(), e.clone());
        async move { hear::listen(&ctx, &state(&sl)?, &e, a).await }
    });
    let (sl, e) = (slot.clone(), ears.clone());
    s.command::<api::HearCmd, _, _>(move |ctx, _, a| {
        let (sl, e) = (sl.clone(), e.clone());
        async move { hear::hear(&ctx, &state(&sl)?, &e, a).await }
    });
    let (sl, e) = (slot.clone(), ears.clone());
    s.command::<api::HeardCmd, _, _>(move |ctx, _, a| {
        let (sl, e) = (sl.clone(), e.clone());
        async move { hear::over(&ctx, &state(&sl)?, &e, a).await }
    });
    let sl = slot.clone();
    s.command::<api::SaidCmd, _, _>(move |_, _, a| {
        let sl = sl.clone();
        async move { Ok(hear::note(&state(&sl)?, &a.id).await?.1) }
    });
}

impl Plugin for PadPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let slot: Slot = Arc::new(OnceLock::new());
        let sl = slot.clone();
        s.command::<api::ListCmd, _, _>(move |_, _, a| {
            let sl = sl.clone();
            async move { store::all(&state(&sl)?, a.project).await.map_err(|e| db(&e)) }
        });
        let gone = Gone::default();
        let (sl, back) = (slot.clone(), gone.clone());
        s.command::<api::PutCmd, _, _>(move |ctx, _, a| {
            let (sl, back) = (sl.clone(), back.clone());
            async move { put(&state(&sl)?, a, now(&ctx), back).await }
        });
        let sl = slot.clone();
        s.command::<api::RunCmd, _, _>(move |ctx, call, a| {
            let sl = sl.clone();
            async move { run::start(&ctx, &call, &state(&sl)?, a).await }
        });
        let sl = slot.clone();
        s.command::<api::SendCmd, _, _>(move |ctx, call, a| {
            let sl = sl.clone();
            async move { run::send(&ctx, &call, &state(&sl)?, a).await }
        });
        let sl = slot.clone();
        s.command::<api::AskCmd, _, _>(move |ctx, call, a| {
            let sl = sl.clone();
            async move { asks::ask(&ctx, &call, &state(&sl)?, a).await }
        });
        let sl = slot.clone();
        s.command::<api::SortCmd, _, _>(move |ctx, call, a| {
            let sl = sl.clone();
            async move { asks::sort(&ctx, &call, &state(&sl)?, a).await }
        });
        let sl = slot.clone();
        s.command::<api::SuggestCmd, _, _>(move |ctx, call, a| {
            let sl = sl.clone();
            async move { tool::suggest(&ctx, &call, &state(&sl)?, a).await }
        });
        tool::register(s);
        events(s, &slot, &gone);
        let ears = Ears::default();
        listening(s, &slot, &ears);
        s.on_start(move |ctx| async move {
            let store = ctx.service::<Store>()?.as_ref().clone();
            store::install(&store).map_err(|e| db(&e))?;
            hear::resume(&ctx, &store, &ears).await?;
            let _ = slot.set(store);
            Ok(())
        });
        Ok(())
    }
}

/// These lines among their project's, in order: `(all, the places of ids)`.
pub(crate) async fn among(st: &Store, ids: &[String]) -> Result<(Vec<Line>, Vec<usize>)> {
    let first = ids.first().cloned().ok_or_else(|| WireError::invalid("Say which line."))?;
    let one = st.read_async(move |r| r.get(api::KIND, first)).await.map_err(|e| db(&e))?;
    let project = one.as_ref().and_then(|r| r.get("project")).and_then(serde_json::Value::as_str).map(str::to_owned);
    let Some(project) = project else { return Err(WireError::not_found("That line is gone.")) };
    let lines = store::all(st, Some(project)).await.map_err(|e| db(&e))?;
    let mut at: Vec<usize> = ids.iter().filter_map(|id| outline::at(&lines, id)).collect();
    at.sort_unstable();
    at.dedup();
    Ok((lines, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        assert_eq!(PadPlugin.manifest().id, PLUGIN_ID);
    }
}
