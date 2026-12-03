//! A task's worktree follows the branch its agent checked out. wisp makes the worktree on `wisp/<task>`, and an
//! agent often makes its own branch there (`fix/stop-all`) and opens its PR from it. The slot's `branch` is what
//! Ship pushes, what a merge deletes and what an archived folder comes back on, so after each turn it says the
//! branch the folder is on now. A detached HEAD (a rebase, a bisect) says nothing: the slot keeps its branch.

use std::sync::Arc;

use serde_json::{Value, json};
use wisp_kernel::{Ctx, Setup};
use wisp_runtime_api::ext::update_ext;
use wisp_worktrees_api::EXT;

use crate::State;
use crate::archived::tree_of;
use crate::engine::Engine;
use crate::fsx;

/// On `turn.ended`: the slot's branch is the one the agent left the folder on, so Ship pushes it, a merge deletes it
/// and an archived folder comes back on it.
pub fn register(s: &mut Setup, st: &Arc<State>) {
    let st = st.clone();
    s.on::<wisp_runtime_api::events::TurnEnded, _, _>(move |ctx, e| {
        let st = st.clone();
        async move {
            if let Ok((engine, _, _)) = st.parts(&ctx).await {
                follow(&ctx, &engine, e.session_id.as_str()).await;
            }
        }
    });
}

/// The slot with `branch` set to `live`, or None when there's nothing to change (no worktree, a detached HEAD,
/// the same branch).
pub fn followed(slot: &Value, live: &str) -> Option<Value> {
    let wt = tree_of(Some(slot))?;
    if live.is_empty() || wt.branch == live {
        return None;
    }
    let mut v = slot.clone();
    v.as_object_mut()?.insert("branch".into(), json!(live));
    Some(v)
}

/// After a turn of task `id`: its slot's branch is the one its folder is on now. A folder that's gone (archived,
/// tidied) keeps its branch; a read git can't answer changes nothing.
pub async fn follow(ctx: &Ctx, e: &Engine, id: &str) {
    let call = ctx.root_call();
    let Ok(task) = ctx.run::<wisp_runtime_api::commands::Get>(&call, wisp_runtime_api::commands::IdArgs { id: id.into() }).await else {
        return;
    };
    let Some(wt) = tree_of(Some(task.ext_of(EXT))) else { return };
    if !fsx::exists(&wt.path).await {
        return;
    }
    let Ok(repo) = e.repo(&call, &wt.path).await else { return };
    let Ok(st) = repo.status(&call).await else { return };
    let live = st.branch;
    if let Err(err) = update_ext(ctx, &call, id, EXT, |slot, _| Ok(followed(slot, &live))).await {
        tracing::warn!(error = %err.message, task = id, "worktrees: following the worktree's branch");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn slot(branch: &str) -> Value {
        json!({ "path": "/h/.wisp/worktrees/app-1", "cwd": "/h/.wisp/worktrees/app-1", "branch": branch, "base": "main",
            "baseRef": "origin/main", "root": "/src/app", "createdAt": 1, "kept": true })
    }

    /// The agent's own branch replaces wisp's in the slot; everything else in it stays (`kept` too).
    #[test]
    fn the_slot_takes_the_branch_the_agent_checked_out() {
        let v = followed(&slot("wisp/task-1"), "fix/stop-all").unwrap();
        assert_eq!(v["branch"], json!("fix/stop-all"));
        assert_eq!(v["kept"], json!(true));
        assert_eq!(v["path"], slot("wisp/task-1")["path"]);
    }

    /// Same branch, a detached HEAD (""), or no worktree: nothing is written.
    #[test]
    fn same_branch_detached_head_or_no_worktree_change_nothing() {
        assert!(followed(&slot("wisp/task-1"), "wisp/task-1").is_none());
        assert!(followed(&slot("wisp/task-1"), "").is_none());
        assert!(followed(&Value::Null, "fix/x").is_none());
        assert!(followed(&json!({ "path": "" }), "fix/x").is_none());
    }
}
