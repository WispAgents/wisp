//! Edit from here (ADR-0256): the task's conversation back to just before one of the user's messages. The turns that
//! leave move to `runtime_removed_turn` (kept, counted in usage, brought back by `rewind_undo` until the next message),
//! and the agent goes on from the ones that stay: on a copy of its conversation cut there when its harness can, else in
//! a new conversation told what they were.
//!
//! What it's about to do is written on the task first (`rewinding`), so one a restart cut short is finished at the next
//! start (`take_up_rewind`), never left with the files back and the conversation not.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value, json};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands::{RewindArgs, RewindHow, RewindPreview, RewindPreviewArgs, RewindUndone, Rewound};
use wisp_runtime_api::events::SessionRewound;
use wisp_runtime_api::harness::HarnessRun;
use wisp_runtime_api::model::{Session, SessionState, Turn, TurnStatus};
use wisp_runtime_api::points::GoingBack;
use wisp_runtime_core::queue::Run;

use super::{SLOT, slot, str_at, with_slot};
use crate::error::{Result, RuntimeError};
use crate::host::Emitted;
use crate::runtime::Runtime;

/// The switch (Settings), off by default.
pub(crate) const SETTING: &str = "runtime.rewind";
/// The rewind being made: `{turnId, idx, at, since, how, kept?, undo?, resumeId?, resumeAt?}`.
const DOING: &str = "rewinding";
/// The last one made, until the next message: `{at, idx, messages, undo?, kept?, was}`.
const DONE: &str = "rewound";
/// Where the next run cuts its conversation: `{agent, id, at}`.
const CUT: &str = "resumeFrom";
/// The next run is told every turn that stays.
const TELL: &str = "tellAll";
/// ... and they were a call's ([`talked`]).
const CALLED: &str = "call";
/// The task's own slot a rewind changes, as it was: put back by an undo.
const PUT_BACK: [&str; 4] = ["children", CUT, TELL, "next"];

fn own(t: &Turn, k: &str) -> Option<String> {
    t.ext.get(SLOT)?.get(k)?.as_str().filter(|x| !x.is_empty()).map(str::to_owned)
}

fn helpers_of(turns: &[Turn]) -> Vec<(String, String)> {
    turns
        .iter()
        .filter_map(|t| t.ext.get(SLOT)?.get("delegations")?.as_array())
        .flatten()
        .map(|d| (str_at(d, "sessionId"), str_at(d, "name")))
        .filter(|(id, _)| !id.is_empty())
        .collect()
}

fn compacted(t: &Turn) -> bool {
    t.by.as_deref() == Some("compact") || t.stats.as_ref().and_then(|s| s.compactions).unwrap_or(0) > 0
}

/// The task's next run is told every turn that stays (`handoff.rs`).
pub(crate) fn tells_all(s: &Session) -> bool {
    s.resume_id.is_none() && slot(s).is_some_and(|m| m.contains_key(TELL))
}

/// What it's told was a call.
pub(crate) fn tells_call(s: &Session) -> bool {
    tells_all(s) && slot(s).is_some_and(|m| m.get(TELL) == Some(&json!(CALLED)))
}

/// Its agent only talked: the next run works, in a conversation of its own that is told what was said. A harness that hears
/// wisp's rules only as its conversation starts would never hear them in the old one.
pub(crate) fn talked(s: &mut Session) {
    s.resume_id = None;
    with_slot(&mut s.ext, |m| {
        m.remove("talk");
        m.remove("works");
        m.insert(TELL.into(), json!(CALLED));
    });
}

/// The conversation the next run of `s` works on a cut copy of, and where it's cut.
fn cut_of(s: &Session) -> Option<(String, String)> {
    let c = slot(s)?.get(CUT)?;
    (str_at(c, "agent") == s.agent).then(|| (str_at(c, "id"), str_at(c, "at")))
}

/// `s` as its next run reads it: resuming the conversation that run cuts.
pub(crate) fn as_resumed(s: &Session) -> Session {
    let resume_id = s.resume_id.clone().or_else(|| cut_of(s).map(|c| c.0));
    Session { resume_id, ..s.clone() }
}

/// A run after a rewind works on a copy of the conversation that ends where the last turn that stays did. The mark stays
/// until a run has its own conversation (`has_conversation`): one that never got that far doesn't bring back what left.
pub(crate) fn cut_run(s: &Session, run: &mut HarnessRun) {
    if let Some((id, at)) = cut_of(s).filter(|_| s.resume_id.is_none()) {
        run.resume_id = Some(id);
        run.resume_at = Some(at);
        (run.fork, run.fork_keep) = (true, true);
    }
}

/// The task has a conversation of its own again.
pub(crate) fn has_conversation(s: &mut Session) {
    if slot(s).is_some_and(|m| m.contains_key(CUT) || m.contains_key(TELL)) {
        with_slot(&mut s.ext, |m| {
            m.remove(CUT);
            m.remove(TELL);
        });
    }
}

/// The task goes on without the conversations it had: none to cut, and none an undo gives back.
pub(crate) fn left_conversation(s: &mut Session) {
    with_slot(&mut s.ext, |m| {
        m.remove(CUT);
        if let Some(was) = m.get_mut(DONE).and_then(|d| d.get_mut("was")) {
            was["resumeId"] = Value::Null;
            was[CUT] = Value::Null;
        }
    });
}

/// Whether the task's own turns say less than the conversation its last one names holds (a rewind took some out).
pub(crate) fn is_cut(s: &Session) -> bool {
    s.resume_id.is_none() && slot(s).is_some_and(|m| m.contains_key(CUT))
}

/// The next message goes: what the last rewind took out can't come back any more. `{messages, at}` for its turn.
pub(crate) fn sent_after(s: &mut Session) -> Option<Value> {
    slot(s)?.get(DONE)?;
    let done = with_slot(&mut s.ext, |m| m.remove(DONE))?;
    Some(json!({ "messages": done.get("messages"), "at": done.get("at") }))
}

struct Plan {
    turn: Turn,
    keep: Vec<Turn>,
    gone: Vec<Turn>,
    how: RewindHow,
}

impl Runtime {
    fn can_rewind(&self) -> Result<()> {
        if self.host.setting(SETTING).and_then(|v| v.as_bool()) == Some(true) {
            return Ok(());
        }
        Err(RuntimeError::Invalid("Edit from here is off: turn it on in Settings, or with `wisp settings set runtime.rewind true`.".into()))
    }

    async fn rewind_plan(&self, s: &Session, turn: &str) -> Result<Plan> {
        if s.parent_id.is_some() && slot(s).is_none_or(|m| !m.contains_key("sideOf")) {
            return Err(RuntimeError::Invalid("A subagent’s conversation is its lead’s: go back in the lead’s task.".into()));
        }
        if s.talks() {
            return Err(RuntimeError::Invalid("A call can’t go back.".into()));
        }
        let mut keep = self.repo.turns(s.id.as_str(), None, None).await?;
        let Some(at) = keep.iter().position(|t| t.id.as_str() == turn) else {
            return Err(RuntimeError::Conflict("That message isn’t in the conversation any more.".into()));
        };
        if keep[at].by.as_deref().is_some_and(|b| !b.is_empty()) {
            return Err(RuntimeError::Invalid("Only a message you sent can be edited from.".into()));
        }
        let gone = keep.split_off(at);
        let turn = gone[0].clone();
        let how = match keep.last() {
            None => RewindHow::Fresh,
            // the point is in the conversation the task goes on with, and nothing since rewrote it
            Some(last)
                if last.agent == s.agent
                    && last.resume_id.is_some()
                    && own(last, "resumeAt").is_some()
                    && !gone.iter().any(compacted)
                    && self.harness(&s.agent).is_ok_and(|h| h.info().fork) =>
            {
                RewindHow::Native
            }
            Some(_) => RewindHow::Told,
        };
        Ok(Plan { turn, keep, gone, how })
    }

    fn at_work(&self, s: &Session) -> bool {
        matches!(self.run_state(s.id.as_str()), Run::Running { .. })
            || s.state == SessionState::Running
            || self.claims.count(s.id.as_str()) > 0
    }

    /// What putting the files back before `t` loses, or why they can't be.
    async fn files_back(&self, s: &Session, t: &Turn) -> std::result::Result<GoingBack, String> {
        let own_tree = s.ext.get("wisp.worktrees").and_then(|w| w.get("path")).and_then(Value::as_str) == Some(s.cwd.as_str());
        if !own_tree || slot(s).is_some_and(|m| m.contains_key("sideOf")) {
            return Err("It works in your project’s folder, not in a worktree of its own.".into());
        }
        let shares = |x: &wisp_runtime_api::model::Summary| x.cwd == s.cwd && x.id != s.id && !x.archived;
        let other = self.lock_list().values().find(|x| shares(x) && x.parent_id.as_ref() != Some(&s.id)).map(|x| x.title.clone());
        if let Some(title) = other {
            return Err(format!("“{title}” works in the same folder."));
        }
        for part in self.host.run_parts() {
            if let Some(kept) = t.ext.get(part.id())
                && let Some(r) = part.going_back(s, kept).await
            {
                return r;
            }
        }
        Err("Its files weren’t kept before this message.".into())
    }

    pub async fn rewind_preview(&self, a: &RewindPreviewArgs) -> Result<RewindPreview> {
        self.can_rewind()?;
        let s = self.repo.session(a.id.as_str()).await?;
        let p = self.rewind_plan(&s, a.turn_id.as_str()).await?;
        let (files, no_files) = match self.files_back(&s, &p.turn).await {
            Ok(f) => (Some(f), None),
            Err(why) => (None, Some(why)),
        };
        let mut helpers: Vec<String> =
            helpers_of(&p.gone).into_iter().filter(|(id, _)| self.run_state(id) != Run::Idle).map(|(_, name)| name).collect();
        helpers.dedup();
        Ok(RewindPreview {
            messages: u32::try_from(p.gone.len()).unwrap_or(u32::MAX),
            agent: self.harness(&s.agent).map_or_else(|_| s.agent.clone(), |h| h.info().name.clone()),
            how: p.how,
            running: self.at_work(&s),
            helpers,
            queued: u32::try_from(s.queue.len()).unwrap_or(u32::MAX),
            files,
            no_files,
        })
    }

    pub async fn rewind(self: &Arc<Self>, a: RewindArgs) -> Result<Rewound> {
        self.can_rewind()?;
        let id = a.id.as_str();
        let s = self.repo.session(id).await?;
        // refused before anything stops
        let p = self.rewind_plan(&s, a.turn_id.as_str()).await?;
        if a.files {
            self.files_back(&s, &p.turn).await.map_err(RuntimeError::Conflict)?;
        }
        if self.at_work(&s) {
            if !a.stop {
                return Err(RuntimeError::Conflict("It’s working. Stop it first, or go back with `stop`.".into()));
            }
            self.stop(id, false).await?;
        }
        // its helpers off the task's lock: one ending takes it
        let (far, here): (Vec<String>, Vec<String>) =
            helpers_of(&p.gone).into_iter().map(|h| h.0).collect::<BTreeSet<_>>().into_iter().partition(|k| k.contains('|'));
        self.stop_far(&far);
        for kid in here.iter().filter(|k| self.run_state(k) != Run::Idle) {
            self.stop_and_wait(kid).await;
        }
        self.stop_and_wait(id).await;

        let guard = self.task_lock(id).await;
        let mut s = self.repo.session(id).await?;
        if self.at_work(&s) || self.run_state(id) != Run::Idle {
            return Err(RuntimeError::Conflict("It started working again. Try once more.".into()));
        }
        let p = self.rewind_plan(&s, a.turn_id.as_str()).await?;
        let last = p.keep.last();
        let mut doing = json!({
            "turnId": p.turn.id, "idx": p.turn.idx, "at": self.now(), "since": p.turn.started_at, "how": p.how,
            "state": s.state, "resumeId": last.and_then(|t| t.resume_id.clone()), "resumeAt": last.and_then(|t| own(t, "resumeAt")),
        });
        if a.files {
            // again under the lock: a commit pushed or another task in the folder meanwhile refuses it
            self.files_back(&s, &p.turn).await.map_err(RuntimeError::Conflict)?;
            let (part, kept) = self.kept_on(&p.turn).ok_or_else(|| RuntimeError::Conflict("Its files weren’t kept.".into()))?;
            let undo = part.before_turn(&s).await.map(|(_, v)| v);
            if undo.is_none() {
                return Err(RuntimeError::Conflict("Its files as they are now couldn’t be kept, so they weren’t put back.".into()));
            }
            doing["kept"] = json!({ "part": part.id(), "to": kept });
            doing["undo"] = json!(undo);
        }
        with_slot(&mut s.ext, |m| m.insert(DOING.into(), doing));
        // a start looks at the tasks that were at work: this one is found among them
        let was = std::mem::replace(&mut s.state, SessionState::Running);
        self.persist(&mut s, Vec::new()).await?;
        if a.files
            && let Err(why) = self.files_to(&s, "kept").await
        {
            with_slot(&mut s.ext, |m| m.remove(DOING));
            s.state = was;
            self.persist(&mut s, Vec::new()).await?;
            return Err(RuntimeError::Conflict(format!("The files couldn’t be put back, so nothing changed: {why}")));
        }
        self.finish_rewind(&mut s).await?;
        drop(guard);
        Ok(Rewound {
            text: p.turn.prompt.clone(),
            attachments: p.turn.attachments.clone(),
            messages: u32::try_from(p.gone.len()).unwrap_or(u32::MAX),
            how: p.how,
            files: a.files,
        })
    }

    /// The part that kept the folder before `t` ran, and what it kept.
    fn kept_on(&self, t: &Turn) -> Option<(Arc<dyn wisp_runtime_api::points::RunPart>, Value)> {
        self.host.run_parts().into_iter().find_map(|p| t.ext.get(p.id()).cloned().map(|v| (p, v)))
    }

    /// The folder to what the rewind under way kept (`kept`: before the message).
    async fn files_to(&self, s: &Session, which: &str) -> std::result::Result<(), String> {
        let Some(k) = slot(s).and_then(|m| m.get(DOING)).and_then(|d| d.get(which)).filter(|k| !k.is_null()) else { return Ok(()) };
        let (name, to) = (str_at(k, "part"), k.get("to").cloned().unwrap_or_default());
        match self.host.run_parts().into_iter().find(|p| p.id() == name) {
            Some(p) => p.go_back(s, &to).await,
            None => Err(format!("{name} is off")),
        }
    }

    /// The conversation's side of the rewind on `s`, from what `rewinding` says: done twice, it's done once.
    async fn finish_rewind(self: &Arc<Self>, s: &mut Session) -> Result<()> {
        let Some(d) = slot(s).and_then(|m| m.get(DOING)).cloned() else { return Ok(()) };
        let id = s.id.as_str().to_owned();
        let (idx, at) = (d["idx"].as_u64().unwrap_or(0), d["at"].as_i64().unwrap_or(0));
        let gone: Vec<Turn> = self.repo.turns(&id, None, None).await?.into_iter().filter(|t| u64::from(t.idx) >= idx).collect();
        if !gone.is_empty() {
            self.repo
                .store
                .write(move |w| {
                    for t in &gone {
                        w.del("turn", t.id.as_str())?;
                        let row = json!({ "id": t.id, "session_id": t.session_id, "batch": at, "idx": t.idx, "started_at": t.started_at, "body": t });
                        if let Value::Object(row) = row {
                            w.upsert("removed_turn", row)?;
                        }
                    }
                    Ok(())
                })
                .await?;
        }
        let gone = self.repo.removed_turns(&id, Some(at)).await?;
        let kept: BTreeSet<String> = helpers_of(&self.repo.turns(&id, None, None).await?).into_iter().map(|h| h.0).collect();
        let left: BTreeSet<String> = helpers_of(&gone).into_iter().map(|h| h.0).filter(|k| !kept.contains(k)).collect();
        self.usage.forget(&id);
        let resume = s.resume_id.take();
        let agent = s.agent.clone();
        with_slot(&mut s.ext, |m| {
            let mut was = json!({ "resumeId": resume, "state": d["state"] });
            for k in PUT_BACK {
                was[k] = m.get(k).cloned().unwrap_or(Value::Null);
            }
            m.remove(DOING);
            for k in [CUT, TELL, "next"] {
                m.remove(k);
            }
            match d["how"].as_str() {
                Some("native") => drop(m.insert(CUT.into(), json!({ "agent": agent, "id": d["resumeId"], "at": d["resumeAt"] }))),
                Some("told") => drop(m.insert(TELL.into(), json!(true))),
                _ => {}
            }
            // the agent has never heard of the helpers a message that left made: the next one by that name is new
            if let Some(Value::Object(kids)) = m.get_mut("children") {
                kids.retain(|_, v| v.as_str().is_none_or(|k| !left.contains(k)));
            }
            m.insert(
                DONE.into(),
                json!({ "at": at, "idx": idx, "since": d["since"], "messages": gone.len(), "kept": d["kept"], "undo": d["undo"], "was": was }),
            );
        });
        // what waited was written after what left: it waits for the next message
        s.queue_held = !s.queue.is_empty();
        self.cancel_asks(s);
        s.state = SessionState::Review;
        s.unread = false;
        s.updated_at = self.now();
        self.persist(s, Vec::new()).await?;
        self.host.emit(Emitted::Rewound(SessionRewound {
            session_id: SessionId(id),
            since: d["since"].as_i64().unwrap_or(0),
            at,
            undone: false,
        }));
        Ok(())
    }

    /// At start: the rewind of `id` the last stop cut short, if one was, finished, its files first.
    pub(crate) async fn take_up_rewind(self: &Arc<Self>, id: &str) -> Result<()> {
        let _g = self.task_lock(id).await;
        let mut s = self.repo.session(id).await?;
        if slot(&s).is_none_or(|m| !m.contains_key(DOING)) {
            return Ok(());
        }
        if let Err(why) = self.files_to(&s, "kept").await {
            tracing::warn!(task = id, why, "runtime: a rewind a restart cut short is dropped: its files couldn't be put back");
            with_slot(&mut s.ext, |m| m.remove(DOING));
            s.state = SessionState::Review;
            return self.persist(&mut s, Vec::new()).await.map(drop);
        }
        self.finish_rewind(&mut s).await
    }

    /// `runtime.rewindUndo`: the messages the last rewind took out, back, with the conversation the agent had. The files go
    /// back too when nothing changed them since; changed, they stay.
    pub async fn rewind_undo(self: &Arc<Self>, id: &str) -> Result<RewindUndone> {
        let _g = self.task_lock(id).await;
        let mut s = self.repo.session(id).await?;
        let none =
            || RuntimeError::Conflict("There’s nothing to bring back: a message was sent since, or it was brought back already.".into());
        let done = slot(&s).and_then(|m| m.get(DONE)).cloned().ok_or_else(none)?;
        if self.at_work(&s) {
            return Err(none());
        }
        let at = done["at"].as_i64().unwrap_or(0);
        let back = self.repo.removed_turns(id, Some(at)).await?;
        let mut kept = false;
        if let (Some(k), Some(undo)) = (done.get("kept").filter(|k| !k.is_null()), done.get("undo").filter(|k| !k.is_null())) {
            let name = str_at(k, "part");
            if let Some(p) = self.host.run_parts().into_iter().find(|p| p.id() == name) {
                let same = matches!(p.going_back(&s, &k["to"]).await, Some(Ok(c)) if c == GoingBack::default());
                kept = !same || p.go_back(&s, undo).await.is_err();
            }
        }
        let rows = back.clone();
        let known = self.env_known(id).await.ok().map(|v| v.0);
        self.repo
            .store
            .write(move |w| {
                for t in &rows {
                    w.del("removed_turn", t.id.as_str())?;
                    crate::repo::save_turn(w, t, known.as_deref()).map_err(|e| wisp_store::StoreError::Internal(e.to_string()))?;
                }
                Ok(())
            })
            .await?;
        self.usage.forget(id);
        let was = &done["was"];
        s.resume_id = was["resumeId"].as_str().map(str::to_owned);
        with_slot(&mut s.ext, |m| {
            m.remove(DONE);
            for k in PUT_BACK {
                match was.get(k).filter(|v| !v.is_null()) {
                    Some(v) => drop(m.insert(k.into(), v.clone())),
                    None => drop(m.remove(k)),
                }
            }
        });
        s.state = match serde_json::from_value(was["state"].clone()) {
            Ok(SessionState::Done) => SessionState::Done,
            _ => SessionState::Review,
        };
        s.updated_at = self.now();
        self.persist(&mut s, Vec::new()).await?;
        self.host.emit(Emitted::Rewound(SessionRewound {
            session_id: s.id.clone(),
            since: done["since"].as_i64().unwrap_or(0),
            at,
            undone: true,
        }));
        debug_assert!(back.iter().all(|t| t.status != TurnStatus::Running));
        Ok(RewindUndone { messages: u32::try_from(back.len()).unwrap_or(u32::MAX), kept })
    }
}
