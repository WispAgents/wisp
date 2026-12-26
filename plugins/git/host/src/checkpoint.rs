//! A turn's rollback (v1's per-turn checkpoint): just before a turn runs, the folder as it is is kept
//! (`snapshot`, or HEAD when nothing is changed) on the turn as `ext["wisp.git"].checkpoint = {to, head}`;
//! `git.restoreTurn` puts the folder and the branch back there. Nothing of the user's is touched to keep it:
//! the snapshot is a commit no branch points at, made through a temporary index.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisp_git_api::GitService;
use wisp_kernel::{BoxFuture, Command, Ctx, Setup, WireError};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::events::TurnEnded;
use wisp_runtime_api::model::{Ext, Session};
use wisp_runtime_api::points::{GoingBack, RUN, RunPart};

use crate::service::{GitServiceImpl, Service};

pub const EXT: &str = "wisp.git";

/// Where a turn's rollback goes: the folder (`to`) and the branch (`head`) as they were.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Checkpoint {
    pub to: String,
    pub head: String,
}

/// The checkpoint a turn keeps, from its ext.
pub fn of_turn(ext: &Ext) -> Option<Checkpoint> {
    serde_json::from_value(ext.get(EXT)?.get("checkpoint")?.clone()).ok()
}

/// The checkpoint in git's slot of a turn.
fn at_of(kept: &Value) -> Option<Checkpoint> {
    serde_json::from_value(kept.get("checkpoint")?.clone()).ok()
}

struct Keep {
    ctx: Ctx,
    svc: Service,
    /// the folder of each running turn's task, for its end
    at: Folders,
}

type Folders = Arc<Mutex<HashMap<String, String>>>;

impl RunPart for Keep {
    fn id(&self) -> &str {
        EXT
    }
    fn before_turn(&self, session: &Session) -> BoxFuture<'static, Option<(String, Value)>> {
        let (ctx, svc, cwd) = (self.ctx.clone(), self.svc.clone(), session.cwd.clone());
        if let Ok(mut m) = self.at.lock() {
            m.insert(session.id.0.clone(), cwd.clone());
        }
        Box::pin(async move {
            let call = ctx.root_call();
            // not a repo: nothing to keep, and nothing to say
            let repo = svc.repo(&call, ctx.scope(), &cwd).await.ok()?;
            // a repo with no commit yet: the same
            // together: the turn waits for both
            let (head, snap) = tokio::join!(repo.rev_parse(&call, "HEAD"), repo.snapshot(&call));
            let head = match head {
                Ok(head) => head?,
                Err(err) => {
                    tracing::warn!(error = %err.message, cwd = %cwd, "git: no checkpoint for this turn (HEAD)");
                    return None;
                }
            };
            let to = match snap {
                Ok(snap) => snap.unwrap_or_else(|| head.clone()),
                // as before: HEAD alone (the branch comes back; the uncommitted work isn't in it)
                Err(err) => {
                    tracing::warn!(error = %err.message, cwd = %cwd, "git: the turn's checkpoint is HEAD alone (snapshot failed)");
                    head.clone()
                }
            };
            Some((EXT.to_owned(), json!({ "checkpoint": Checkpoint { to, head } })))
        })
    }
    fn going_back(&self, session: &Session, kept: &Value) -> BoxFuture<'static, Option<Result<GoingBack, String>>> {
        let (ctx, svc, cwd, cp) = (self.ctx.clone(), self.svc.clone(), session.cwd.clone(), at_of(kept));
        Box::pin(async move {
            let cp = cp?;
            let call = ctx.root_call();
            let l = match svc.repo(&call, ctx.scope(), &cwd).await {
                Ok(repo) => repo.restore_loses(&call, &cp.to, &cp.head).await,
                Err(e) => Err(e),
            };
            Some(match l {
                Ok(l) if l.moved => Err("Its branch was rebased or switched since.".to_owned()),
                Ok(l) if l.pushed > 0 => Err("Commits made since are pushed already.".to_owned()),
                Ok(l) => Ok(GoingBack { files: l.files, commits: l.commits }),
                Err(e) => {
                    tracing::warn!(error = %e.message, cwd = %cwd, "git: what going back loses");
                    Err("Git no longer has the files as they were.".to_owned())
                }
            })
        })
    }
    fn go_back(&self, session: &Session, kept: &Value) -> BoxFuture<'static, Result<(), String>> {
        let (ctx, svc, cwd, cp) = (self.ctx.clone(), self.svc.clone(), session.cwd.clone(), at_of(kept));
        Box::pin(async move {
            let cp = cp.ok_or("no checkpoint")?;
            let call = ctx.root_call();
            let repo = svc.repo(&call, ctx.scope(), &cwd).await.map_err(|e| e.message)?;
            repo.restore(&call, &cp.to, &cp.head).await.map_err(|e| e.message)?;
            if let Err(err) = repo.touch(&call, "restore") {
                tracing::warn!(error = %err.message, cwd = %cwd, "git: touch after going back");
            }
            Ok(())
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct RestoreTurnArgs {
    /// the task
    pub id: String,
    pub turn: String,
    /// put the folder back as it was just before that restore (its answer's `undo`), not to the turn's checkpoint.
    /// Additive (2026-11-18).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub undo: Option<Checkpoint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Restored {
    pub restored: bool,
    /// the folder as it was just before this restore: send it back as `undo` to undo it. Additive (2026-11-18).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<Checkpoint>,
}

/// `git.restoreTurn`: the task's folder back as it was just before `turn` ran.
#[derive(Debug)]
pub struct RestoreTurn;
impl Command for RestoreTurn {
    const ID: &'static str = "git.restoreTurn";
    type Args = RestoreTurnArgs;
    /// typed: the generated CLI refuses a flag it doesn't take (#1161)
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <RestoreTurnArgs as ts_rs::TS>::docs().unwrap_or_default(),
            <RestoreTurnArgs as ts_rs::TS>::inline(&ts_rs::Config::default())
        ))
    }
    type Out = Restored;
}

async fn restore(ctx: &Ctx, svc: &Service, a: RestoreTurnArgs) -> Result<Restored, WireError> {
    let call = ctx.root_call();
    let task = ctx.run::<rt::Get>(&call, rt::IdArgs { id: SessionId(a.id.clone()) }).await?;
    let turns = ctx.run::<rt::Turns>(&call, rt::TurnsArgs { id: SessionId(a.id.clone()), before: None, limit: None, masked: None }).await?;
    let turn = turns.iter().find(|t| t.id.as_str() == a.turn.as_str()).ok_or_else(|| WireError::not_found("No such turn on this task."))?;
    let cp = match a.undo {
        Some(back) => back,
        None => of_turn(&turn.ext)
            .ok_or_else(|| WireError::invalid("This turn ran before checkpoints were kept: there's nothing to go back to."))?,
    };
    // the task's own folder, and only it (the repo resolved from it works in its checkout, a worktree's own)
    let repo = svc.repo(&call, ctx.scope(), &task.cwd).await?;
    // the folder as it is now, kept as a commit no branch points at: the restore can be undone
    let head = repo.rev_parse(&call, "HEAD").await?.unwrap_or_default();
    let now = repo.snapshot(&call).await?.unwrap_or_else(|| head.clone());
    repo.restore(&call, &cp.to, &cp.head).await?;
    if let Err(err) = repo.touch(&call, "restore") {
        tracing::warn!(error = %err.message, task = %a.id, "git: touch after a restore");
    }
    Ok(Restored { restored: true, undo: (!head.is_empty()).then_some(Checkpoint { to: now, head }) })
}

pub(crate) fn register(s: &mut Setup, svc: &Arc<GitServiceImpl>) {
    let at = Folders::default();
    let part: Arc<dyn RunPart> = Arc::new(Keep { ctx: s.ctx(), svc: Service(svc.clone()), at: at.clone() });
    s.contribute(&RUN, part);
    // the next turn's checkpoint is made as this one ends, while nobody waits: that turn then only has to see that the
    // folder is still the same (ADR-0243)
    let sv = Service(svc.clone());
    s.on::<TurnEnded, _, _>(move |ctx, e| {
        let cwd = at.lock().ok().and_then(|mut m| m.remove(&e.session_id.0));
        let sv = sv.clone();
        async move {
            let Some(cwd) = cwd else { return };
            let c = ctx.clone();
            ctx.spawn(async move {
                let call = c.root_call();
                // not a repo any more, or git failed: the next turn makes its own
                if let Ok(repo) = sv.repo(&call, c.scope(), &cwd).await {
                    let _ = repo.snapshot(&call).await;
                }
            });
        }
    });
    let sv = Service(svc.clone());
    s.command::<RestoreTurn, _, _>(move |ctx, _call, a| {
        let sv = sv.clone();
        async move { restore(&ctx, &sv, a).await }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_turns_checkpoint_is_read_from_its_ext() {
        let ext: Ext = serde_json::from_value(json!({ "wisp.git": { "checkpoint": { "to": "abc", "head": "def" } }, "other": 1 })).unwrap();
        assert_eq!(of_turn(&ext).unwrap(), Checkpoint { to: "abc".into(), head: "def".into() });
        assert!(of_turn(&Ext::new()).is_none(), "a turn from before checkpoints");
    }
}
