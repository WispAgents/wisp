//! Ending a turn and landing its task (v1 runner.js `#finishTurn`, `release`), applied in one transaction:
//! the turn's head (status, answer, stats, captured edits), the task's state, then `turn.ended` always and
//! `turn.finished` when someone should hear of it. The decisions are `wisp_runtime_core::land`'s.

use std::sync::Arc;

use serde_json::json;
use wisp_runtime_api::events::{TurnEnded, TurnFinished};
use wisp_runtime_api::harness::Harness;
use wisp_runtime_api::model::{Session, Turn, TurnStatus};
use wisp_runtime_core::activity::{Effect, Head};
use wisp_runtime_core::land::{self, Ending, Facts};
use wisp_runtime_core::queue::{self, Queue};

use crate::drive::Drive;
use crate::error::Result;
use crate::host::Emitted;
use crate::runtime::Runtime;

impl Runtime {
    /// The run's result is in: flush its activity, end the turn, land the task.
    pub(crate) async fn finish(self: &Arc<Self>, d: &mut Drive, e: Effect) {
        d.finished = true;
        d.coal.flush().await;
        // what the turn read, known before its row is written: a title or preview from its answer masks it (ADR-0050)
        self.env_remember(&d.sid, &d.head.env_values);
        if let Some(l) = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(&d.sid) {
            l.finished = true;
        }
        let n_events = u32::try_from(d.seq).unwrap_or(u32::MAX);
        match self.end_turn(&d.sid, &d.tid, &d.head, e, n_events).await {
            Ok(parkable) => d.parkable = parkable,
            Err(err) => tracing::warn!(task = %d.sid, %err, "a turn's end was not recorded"),
        }
    }

    /// The turn's end, written. true: it ended cleanly and its process may take the task's next turn (ADR-0183: a
    /// turn that failed, was stopped, ran on a harness the task left, waits for a limit or a fallback, or left its task
    /// Done or archived never is).
    async fn end_turn(self: &Arc<Self>, sid: &str, tid: &str, head: &Head, e: Effect, n_events: u32) -> Result<bool> {
        let Effect::Finish { text, is_error, stopped, stats, auth_failed, stop_reason } = e else {
            return Ok(false);
        };
        // a lead's delegates elsewhere are asked (left to right) before its lock: never a machine's link under it
        let (far, _guard) = (self.far_ahead(sid).await, self.task_lock(sid).await);
        let mut s = self.repo.session(sid).await?;
        let mut turn = self.ending_turn(tid).await?;
        let (stopping, interrupted, in_place) =
            self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(sid).map_or((false, false, false), |l| {
                (l.stopping || l.interrupting, l.interrupting, l.interrupting && l.in_place && !l.stopping)
            });
        let h = self.harness(&turn.agent).ok();
        let harness = h.as_ref().map(|h| h.info().name.clone()).unwrap_or_default();
        let auth_failed = auth_failed || said_signed_out(h.as_deref(), is_error && !stopping, &text);
        if auth_failed {
            self.host.signed_out().iter().for_each(|p| p.turn_failed(&turn.agent));
        }
        let ending = Ending {
            stopped: stopped || stopping,
            interrupted,
            is_error,
            text: &text,
            harness: &harness,
            changes: &head.changes,
            // you hung up as it spoke: no run of yours was stopped, and there is none to pick back up
            reason: s.talks().then_some(("Cut short", "The call ended while it was answering.")),
            signed_out: auth_failed,
        };
        let blocks = self.host.blocks();
        let chat_mode = self.chat_mode(&s);
        let (status, mut presentation) = land::end_presentation(&ending, |t| {
            if chat_mode {
                wisp_runtime_core::blocks::presentation_chat(t, &blocks)
            } else {
                wisp_runtime_core::blocks::presentation(t, &blocks)
            }
        });
        // a usage limit first (v1 `#atLimit`), then a refusal (v1 `#refused`, never at a limit)
        let ours = s.parent_id.is_none() && !(stopped || stopping);
        let limited = ours && is_error && self.at_limit(&s, &mut turn, &text, &mut presentation).await;
        if ours && !limited {
            refuse(&mut turn, &mut presentation, &text, &stop_reason, is_error, head.changes.len(), &harness, h.as_deref());
        }
        turn.status = status;
        turn.ended_at = Some(self.now());
        turn.stats = stats.as_ref().map(land::turn_stats);
        turn.text = head.text.clone().or_else(|| (!text.is_empty()).then(|| text.clone()));
        turn.is_error = status == TurnStatus::Error;
        turn.changed_files = u32::try_from(head.changes.len()).ok().filter(|n| *n > 0);
        turn.n_events = n_events;
        turn.resume_id.clone_from(&head.resume_id);
        keep_facts(&mut turn, head, auth_failed);
        // where this turn left the conversation (a harness that shares one conversation across turns): a fork from it
        // resumes there, not with the turns after it
        if let Some(at) = &head.resume_at {
            keep_in_slot(&mut turn, [("resumeAt", json!(at))]);
        }
        turn.presentation = Some(presentation);
        self.prepare_done(&mut s, &mut turn, status).await;
        // the task's conversation, unless it was handed to another harness while this turn ran (`runtime.setAgent`):
        // that one doesn't resume this harness's conversation
        if head.resume_id.is_some() && s.agent == turn.agent {
            s.resume_id.clone_from(&head.resume_id);
            crate::more::has_conversation(&mut s);
        }
        // v1 runner.js:1812: a question the turn left open goes with it (no stale ask in review); a setup card's agent
        // reads that it was taken back, and the turn says so (audit G GS5: never silently)
        let card = crate::more::open_card_action(&s);
        self.cancel_asks(&mut s);
        // a lead: its delegates still at work hold it in Working; all of them done, their reports are queued now
        let waits_on = self.lead_turn_ends(&mut s, &mut turn, stopped || stopping, &far).await;
        let (mut landing, later_by) = self.landing(&s, &turn, stopped || stopping, interrupted, waits_on.is_some());
        if let Some(names) = waits_on.filter(|_| landing.state == wisp_runtime_api::model::SessionState::Running && !landing.handing) {
            Self::note_waits(&mut s, &names);
        }
        // a fallback you set carries on first; only with none left does it wait for the reset
        let fallback = self.moves_on(&s, &mut turn, &mut landing).await;
        let waits = fallback.is_none() && self.waits_reset(&s, &mut turn, &mut landing);
        // background commands still running end with its CLI: its agent hears so on its next turn
        crate::more::keep_stopped_background(&mut s, &head.background);
        self.apply_landing(&mut s, &landing, later_by.as_deref());
        let (s0, t0, l) = (s.clone(), turn.clone(), &landing); // its events ride on the write (ADR-0074)
        self.persist_emitting(&mut s, vec![turn.clone()], |sum| Self::end_events(&s0, &t0, interrupted, l, sum, &text)).await?;
        // a delegate's turn ended (a child, or a crew job a lead handed out): its lead may have waited on it last
        if let Some(lead) = crate::more::lead_of(&s) {
            self.spawn_check_lead(&lead);
        }
        let falls_back = fallback.map(|next| self.spawn_fallback(&s.id, next)).is_some();
        self.spawn_outage_check(&s, &turn); // stuck on its vendor: an outage the phone hears of once (ADR-0168)
        if let (true, Some(l)) = (waits, turn.limit.as_ref()) {
            let (rt, sid, agent, until) = (self.clone(), s.id.0.clone(), turn.agent.clone(), l.until);
            tokio::spawn(async move { rt.schedule_reset(&sid, &agent, until).await });
        }
        if let Some(id) = landing.run_after
            && let Some(step) = self.host.after_steps().into_iter().find(|a| a.id() == id)
        {
            let (s2, t2) = (s.clone(), turn.clone());
            tokio::spawn(async move {
                if let Err(err) = step.run(s2, t2).await {
                    tracing::warn!(%err, "an after-turn step failed");
                }
            });
        }
        if let Some(action) = card {
            let label = format!("The card asking to {action} was taken back: the turn ended before you answered. Nothing changed.");
            self.add_row(sid, tid, crate::more::answer_row(label)).await?;
        }
        if landing.handing {
            self.release_linger(sid);
        }
        // interrupted in place (ADR-0183), the process ended its turn itself and stays
        // a follow-up waiting to run next (`landing.handing`) is the one it takes: never a reason to let it go
        // an error result is the interrupt's own when it came in place (Claude Code: `error_during_execution` mid-tool)
        Ok(keeps_process(&s, &turn, stopped || ((is_error || stopping) && !in_place), in_place) && !falls_back && !waits)
    }

    /// Strips plugin-internal blocks (`TurnOutcome::prepare`), names the task from its answer's `topic` (the first
    /// answer, or the first to give one while the task still has its prompt's title),
    /// and keeps media attachments referenced by the final blocks.
    async fn prepare_done(self: &Arc<Self>, s: &mut Session, turn: &mut Turn, status: TurnStatus) {
        if status == TurnStatus::Done && turn.by.as_deref() != Some("compact") {
            for o in self.host.outcomes() {
                o.prepare(s, turn);
            }
        }
        if status == TurnStatus::Done
            && title_auto(s)
            && let Some(p) = turn.presentation.as_ref()
            && let Some(t) = land::topic_title(p)
            && (turn.idx == 0 || self.titled_by_prompt(s).await)
        {
            s.title = t;
        }
        // the answer says what the task is about (ADR-0243): a call of `wisp_tag` before the work isn't needed
        if status == TurnStatus::Done
            && let Some(p) = turn.presentation.as_ref().filter(|p| !p.tags.is_empty())
        {
            s.tags.clone_from(&p.tags);
        }
        if let Some(p) = turn.presentation.as_mut() {
            self.keep_media(s, turn.id.as_str(), &mut p.blocks).await;
            self.keep_docs(s, &mut p.blocks).await;
            self.keep_walks(s, &mut p.blocks).await;
        }
    }

    /// Whether the task still bears the title wisp made from its first ask: its first answer named no topic (a
    /// question asked first, a harness that left it out), so the first later answer that does names it. A title a
    /// topic already gave stays; only a rename or Regenerate title changes it.
    async fn titled_by_prompt(&self, s: &Session) -> bool {
        let first = self.turns(s.id.as_str(), Some(1), Some(1)).await.ok().and_then(|mut t| t.pop());
        first.is_some_and(|t| t.idx == 0 && land::auto_title(&wisp_runtime_core::prompt::mentions::plain_mentions(&t.prompt)) == s.title)
    }

    /// Writes `landing`'s state, unread, archive, For later and timestamp onto `s`.
    fn apply_landing(&self, s: &mut Session, landing: &land::Landing, later_by: Option<&str>) {
        s.state = landing.state;
        s.unread = landing.unread;
        if landing.archive {
            s.archived = true;
        }
        let now = self.now();
        if landing.for_later {
            let own = s.ext.entry("wisp.runtime".into()).or_insert_with(|| json!({}));
            if !own.is_object() {
                *own = json!({});
            }
            if let Some(o) = own.as_object_mut() {
                o.insert("forLater".into(), json!({ "at": now, "by": later_by.unwrap_or("wisp") }));
            }
        }
        s.updated_at = now;
    }

    fn landing(&self, s: &Session, turn: &Turn, stopped: bool, interrupted: bool, owes: bool) -> (land::Landing, Option<String>) {
        let picked = self
            .host
            .outcomes()
            .into_iter()
            .find_map(|o| o.outcome(s, turn).map(|x| (x, o.id().strip_prefix("wisp.").unwrap_or(o.id()).to_owned())));
        let (outcome, by) = match picked {
            Some((o, by)) => (o, Some(by)),
            None => (wisp_runtime_api::points::Outcome::default(), None),
        };
        let facts = Facts {
            stopped,
            interrupted,
            follow_up_waits: !s.queue.is_empty() && !s.queue_held,
            owes,
            compact: turn.by.as_deref() == Some("compact"),
            sub: s.parent_id.is_some(),
            ..Facts::default()
        };
        let end = wisp_runtime_api::points::TurnEnd { stopped, is_error: turn.is_error };
        let mut steps = self.host.after_steps();
        steps.sort_by_key(|a| a.order());
        (land::land(facts, outcome, || steps.iter().find(|a| a.wants(s, turn, end)).map(|a| a.id().to_owned())), by)
    }

    /// What a turn's end tells, in order: `turn.ended`, `task.finished`/`failed`, `turn.finished` if someone should hear.
    fn end_events(
        s: &Session,
        turn: &Turn,
        interrupted: bool,
        l: &land::Landing,
        summary: &wisp_runtime_api::model::Summary,
        text: &str,
    ) -> Vec<Emitted> {
        let error_text = (turn.status == TurnStatus::Error).then(|| text.to_owned());
        let cost = turn.stats.as_ref().and_then(|x| x.cost_usd);
        let mut out = vec![Emitted::Ended(TurnEnded {
            session_id: s.id.clone(),
            turn_id: turn.id.clone(),
            status: turn.status,
            interrupted,
            error_text,
            cost_usd: cost,
            changed_files: turn.changed_files,
            agent: turn.agent.clone(),
            model: turn.model.clone(),
            account: turn.account.clone().or_else(|| s.account.clone()),
            tokens: turn.stats.as_ref().and_then(|x| {
                // cache reads and writes aside: harnesses count them differently, and Drain watch only compares a
                // harness's runs with its own. Codex turns stored before cached input was split out counted their cached input in
                // `input_tokens` (it is in `cache_read_tokens` now), so a Codex harness's history reads higher for a
                // while after the upgrade
                let t = x.input_tokens.unwrap_or(0) + x.output_tokens.unwrap_or(0);
                (t > 0).then_some(t)
            }),
            input_tokens: turn.stats.as_ref().and_then(|x| x.input_tokens),
            output_tokens: turn.stats.as_ref().and_then(|x| x.output_tokens),
            cache_tokens: turn.stats.as_ref().and_then(|x| x.cache_tokens),
            cache_read_tokens: turn.stats.as_ref().and_then(cache_reads),
            first: turn.idx == 0,
            inner: s.parent_id.is_some() || matches!(turn.by.as_deref(), Some("wisp" | "compact")),
            untold: (s.state == wisp_runtime_api::model::SessionState::Running && l.run_after.is_none())
                || (s.parent_id.is_some() && s.side_of().is_none())
                || crate::more::waited_for(s).is_some()
                || s.talks(),
            harness_version: harness_version(turn),
        })];
        match turn.status {
            TurnStatus::Done => out.push(Emitted::Task("task.finished", crate::host::fact(s, Some(&turn.id), "done", text, cost))),
            TurnStatus::Error => out.push(Emitted::Task("task.failed", crate::host::fact(s, Some(&turn.id), "error", text, cost))),
            _ => {}
        }
        if l.notify {
            out.push(Emitted::Finished(TurnFinished {
                session_id: s.id.clone(),
                turn_id: turn.id.clone(),
                status: turn.status,
                interrupted,
                summary: summary.clone(),
            }));
        }
        out
    }

    /// A turn that failed before its process ran (the spawn failed).
    pub(crate) async fn finish_now(self: &Arc<Self>, sid: &str, tid: &str, why: &str) -> Result<()> {
        let e = Effect::Finish {
            text: why.to_owned(),
            is_error: true,
            stopped: false,
            stats: None,
            auth_failed: false,
            stop_reason: String::new(),
        };
        self.end_turn(sid, tid, &Head::default(), e, 0).await.map(drop)
    }

    /// A task's last turn failed in its harness's signed-out words but was saved before wisp read them on a failed end
    /// (an older wisp): it's landed again as signed out (plain words, the sign-in card, the row's Signed out), never the
    /// raw API error as the task's line (QA desktop r3; r2 #6 fixed new runs only).
    pub(crate) async fn repair_signed_out(self: &Arc<Self>, id: &str) -> Result<()> {
        let _guard = self.task_lock(id).await;
        let Some(mut t) = self.repo.turns(id, None, Some(1)).await?.pop() else { return Ok(()) };
        let marked = t.ext.get("wisp.runtime").and_then(|r| r.get("authFailed")).and_then(serde_json::Value::as_bool) == Some(true);
        let text = t.text.clone().unwrap_or_default();
        let Ok(h) = self.harness(&t.agent) else { return Ok(()) };
        if t.status != TurnStatus::Error || marked || !said_signed_out(Some(h.as_ref()), true, &text) {
            return Ok(());
        }
        let ending = Ending {
            stopped: false,
            interrupted: false,
            is_error: true,
            text: &text,
            harness: &h.info().name,
            changes: &[],
            reason: None,
            signed_out: true,
        };
        let (_, p) = land::end_presentation(&ending, |_| wisp_runtime_api::model::Presentation::default());
        t.presentation = Some(p);
        keep_in_slot(&mut t, [("authFailed", json!(true))]);
        let mut s = self.repo.session(id).await?;
        self.persist(&mut s, vec![t]).await.map(drop)
    }

    /// The conversation the running turn's CLI named, on the task at once: `end_turn` writes it too, but a crash or a
    /// restart before the turn's end lost it there, and the follow-up began a conversation that knew nothing of the
    /// task. Not once the turn ended, nor for a task handed to another harness meanwhile.
    pub(crate) async fn keep_conversation(self: &Arc<Self>, sid: &str, tid: &str, id: &str) {
        let _guard = self.task_lock(sid).await;
        let (Ok(s), Ok(t)) = (self.repo.session(sid).await, self.repo.turn(tid).await) else { return };
        if t.status != TurnStatus::Running || s.agent != t.agent || s.resume_id.as_deref() == Some(id) {
            return;
        }
        // on the shared activity window (ADR-0083): it rides that commit instead of opening one of its own. The agent is
        // tested in it: a task handed over before the window closes doesn't get the old harness's conversation back
        let ops = vec![
            wisp_store::PatchOp::Test { path: "/agent".into(), value: t.agent.into() },
            wisp_store::PatchOp::Add { path: "/body/resumeId".into(), value: id.into() },
        ];
        if let Err(err) = self.coalescer().patch("session", sid, ops) {
            tracing::warn!(task = %sid, %err, "a running task's conversation was not recorded");
        }
    }

    /// A turn a crash or restart left running never finished: it shows stopped (v1 `restartReason`).
    pub(crate) async fn end_unfinished(self: &Arc<Self>, mut s: Session, mut t: Turn) -> Result<()> {
        // its setup card goes with the run that asked (ADR-0113): nobody is left to read the answer
        // (a plain question stays: only the card goes, so only its id is closed)
        if let Some(ask) = crate::more::ask_id(&s).filter(|_| crate::more::open_setup(&s).is_some()) {
            self.asks().remove(&ask);
            self.close_ask(&ask);
        }
        let taken = crate::more::take_setup_card(&mut s).map(|action| {
            format!("wisp restarted while this was running, so its card asking to {action} was taken back: nothing changed. Follow up to pick it back up.")
        });
        let ending = Ending {
            stopped: true,
            interrupted: false,
            is_error: false,
            text: "",
            harness: "",
            changes: &[],
            reason: Some(("Stopped", taken.as_deref().unwrap_or("wisp restarted while this was running. Follow up to pick it back up."))),
            signed_out: false,
        };
        let (status, p) = land::end_presentation(&ending, |_| wisp_runtime_api::model::Presentation::default());
        t.status = status;
        t.presentation = Some(p);
        t.ended_at = Some(t.started_at);
        s.state = wisp_runtime_api::model::SessionState::Review;
        self.persist(&mut s, vec![t]).await?;
        Ok(())
    }

    /// The run let go: the live entry goes, and the next queued follow-up starts (unless a Stop held them).
    pub(crate) async fn release_run(self: &Arc<Self>, sid: &str) {
        let next = {
            let _guard = self.task_lock(sid).await;
            // let go under the task's lock (audit C2): a follow-up deciding in between found the task idle and started
            // a turn of its own beside the queue's next, on the same turn index
            let stopped = self.live.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(sid).is_some_and(|l| l.stopping);
            self.pending_interrupt.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(sid);
            // ADR-0217: follow-ups sent to join the turn that its CLI never took go back to the front of the queue, in the
            // order sent (held, as the rest of the queue, when the run was stopped)
            let unjoined = self.joining.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(sid).unwrap_or_default();
            let Ok(mut s) = self.repo.session(sid).await else {
                return;
            };
            let requeued = !unjoined.is_empty();
            if requeued {
                let at = s.queue.iter().position(|q| !q.now).unwrap_or(s.queue.len());
                s.queue.splice(at..at, unjoined.into_iter().map(|q| wisp_runtime_api::model::QueueItem { now: true, ..q }));
                s.queue_held |= stopped;
            }
            let mut held = s.queue_held;
            // nothing starts past an open setup card (ADR-0113), also when the run it was asked during ends after it:
            // its answer starts the queue (`answer_setup`)
            let next = if crate::more::open_setup(&s).is_some() {
                None
            } else {
                queue::next_after_release(&mut Queue { items: &mut s.queue, held: &mut held })
            };
            if (next.is_some() || requeued) && self.persist(&mut s, Vec::new()).await.is_err() {
                return;
            }
            // the next run is a queued follow-up's own: a later implicit follow-up waits behind it (audit I3); an explicit
            // direct one (`queue: Some(false)`, as the reply box sends) still interrupts it (runtime.rs `follow_up`)
            {
                let mut fq = self.from_queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if next.is_some() {
                    fq.insert(sid.to_owned());
                } else {
                    fq.remove(sid);
                }
            }
            // claimed under the task's lock, before its start is spawned: a delete (it takes the lock) either came
            // first (no row: nothing starts) or finds this claim and waits for it; claimed in the spawned task, a
            // delete in between waited on nothing and the start's `folder_ready` could bring a worktree back for it
            let waits =
                next.is_none() && s.parent_id.is_none() && s.ext_of("wisp.runtime").get(wisp_runtime_core::owed::WAITS_ON).is_some();
            (next.map(|n| ((self.claims.claim(sid), self.mark_starting(sid)), s, n)), waits)
        };
        match next {
            (Some((claim, s, n)), _) => self.spawn_start(s, n, claim),
            // a lead waiting on its delegates let go: one may have ended while its run was still on
            (None, true) => self.spawn_check_lead(sid),
            (None, false) => {}
        }
    }

    /// Starts a queued turn on its own task, on the plugin's scope. A sync step on purpose: a run's end starting the
    /// next run would otherwise make the run's future contain itself, and its `Send` couldn't be proven.
    /// `claim`: the start's claim and its starting mark, both taken under the task's lock where it was decided.
    pub(crate) fn spawn_start(
        self: &Arc<Self>,
        s: Session,
        n: wisp_runtime_api::model::QueueItem,
        claim: (crate::claims::Claim, crate::runtime::Starting),
    ) {
        let rt = self.clone();
        let sid = s.id.0.clone();
        self.host.spawn(Box::pin(async move {
            let (claim, starting) = claim;
            if let Err(err) = rt.start_claimed(s, n, claim).await {
                drop(starting);
                rt.from_queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&sid);
                tracing::warn!(task = %sid, %err, "the next queued follow-up did not start");
                if !matches!(err, crate::error::RuntimeError::NoTask(_)) {
                    let _guard = rt.task_lock(&sid).await;
                    if rt.run_state(&sid) == queue::Run::Idle
                        && let Ok(mut cur) = rt.repo.session(&sid).await
                        && cur.state == wisp_runtime_api::model::SessionState::Running
                    {
                        cur.state = wisp_runtime_api::model::SessionState::Review;
                        cur.unread = true;
                        let _ = rt.persist(&mut cur, Vec::new()).await;
                    }
                }
            }
        }));
    }
}

/// What the turn's end keeps in runtime's slot on it, merged: what the turn already keeps there (its delegations, a
/// checkpoint) stays (replaced, a lead forgot the delegates it owed).
pub(crate) fn keep_in_slot<const N: usize>(turn: &mut Turn, fields: [(&str, serde_json::Value); N]) {
    let own = turn.ext.entry("wisp.runtime".to_owned()).or_insert_with(|| json!({}));
    if !own.is_object() {
        *own = json!({});
    }
    if let Some(o) = own.as_object_mut() {
        for (k, v) in fields {
            o.insert(k.to_owned(), v);
        }
    }
}

/// The first answer may name the task: its title is still the prompt's, and it isn't one of Compare's runs (they're
/// one ask, and one run's answer shouldn't name it: v1 runner.js `!session.groupId`).
pub(crate) fn title_auto(s: &Session) -> bool {
    crate::group::group_of(s).is_none()
        && s.ext.get("wisp.runtime").and_then(|v| v.get("titleAuto")).and_then(serde_json::Value::as_bool).unwrap_or(false)
}

/// v1 runner.js `#refused`: a turn the model turned down says so, and the card offers another vendor's harness;
/// never for a subagent's run (its lead reads the answer as it is), nor a stopped one.
#[allow(clippy::too_many_arguments, reason = "the turn's end, as the refusal check reads it")]
fn refuse(
    turn: &mut Turn,
    p: &mut wisp_runtime_api::model::Presentation,
    text: &str,
    stop_reason: &str,
    is_error: bool,
    changes: usize,
    name: &str,
    h: Option<&dyn Harness>,
) {
    let ended = wisp_runtime_core::refused::Ended {
        text,
        stop_reason,
        is_error,
        changes,
        agent: &turn.agent,
        model: &turn.model,
        name,
        home: h.and_then(Harness::vendor),
    };
    if let Some((r, blocks)) = wisp_runtime_core::refused::refused(&ended, &p.blocks) {
        turn.refusal = Some(r);
        p.blocks = blocks;
    }
}

/// What a turn read from the cache (never its writes: input the provider read in full): Claude's per-model
/// `cacheRead` when it gives them (its subagents' in), else the reads its harness gave apart (`cache_read_tokens`; 0
/// when it gave only writes, as Copilot can), else, for a turn stored before the two were kept apart, `cache_tokens`.
fn cache_reads(st: &wisp_runtime_api::model::TurnStats) -> Option<u64> {
    let models = st.models.as_ref().filter(|m| !m.is_empty()).and_then(|models| {
        models.values().map(|m| m.get("cacheRead").and_then(serde_json::Value::as_u64)).try_fold(0u64, |a, x| x.map(|x| a + x))
    });
    let split = (st.cache_read_tokens.is_some() || st.cache_write_tokens.is_some()).then(|| st.cache_read_tokens.unwrap_or(0));
    models.or(split).or(st.cache_tokens)
}

/// A failed end in the harness's own signed-out words, with or without a result line: a CLI that died with a 401 on
/// stderr never said it in one, and its raw API error was the task's line in the list (QA desktop r2 #6).
fn said_signed_out(h: Option<&dyn wisp_runtime_api::Harness>, failed: bool, text: &str) -> bool {
    failed && h.is_some_and(|h| h.auth_failed(text))
}

/// The harness's version this turn (TRY-37): what its CLI said (`cli.version`, kept by [`keep_facts`]), else the version
/// wisp detected for it in this process (`setup::latest_versions`), else none.
fn harness_version(turn: &Turn) -> Option<String> {
    let said = turn.ext.get("wisp.runtime").and_then(|o| o["cli"]["version"].as_str()).and_then(version_number);
    said.or_else(|| crate::setup::latest_versions().get(&format!("harness:{}", turn.agent)).and_then(|v| version_number(v)))
}

/// The version's number from what a CLI prints (`codex-cli 0.58.0`, `2.1.30 (Claude Code)`, `v1.5.16`): the first run
/// that starts with digits and a dot, with what npm allows after it (`0.58.0-beta.1`); None without one. Burn-rate
/// watch keys on it and its Pin installs it, so one version is one name however the CLI said it.
fn version_number(v: &str) -> Option<String> {
    let start = v.char_indices().find(|(i, c)| c.is_ascii_digit() && v[*i..].chars().find(|c| !c.is_ascii_digit()) == Some('.'))?.0;
    let out: String = v[start..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')).collect();
    let out = out.trim_end_matches(['.', '-', '+']);
    out.contains('.').then(|| out.to_owned())
}

/// What the turn's slot keeps: its changes, what wisp can allow for Allow & retry (a Full auto run's refusals are its
/// harness's own: v1 #777), whether it failed signed out, and `cli`: what the CLI was this turn (version, catalog), for
/// the page's "since the last turn" line.
fn keep_facts(turn: &mut Turn, head: &Head, auth_failed: bool) {
    let blocked = wisp_runtime_core::activity::allowable(turn.mode, &head.blocked);
    if !head.changes.is_empty() || !blocked.is_empty() || auth_failed || head.cli.is_some() {
        keep_in_slot(
            turn,
            [("changes", json!(head.changes)), ("blocked", json!(blocked)), ("authFailed", json!(auth_failed)), ("cli", json!(head.cli))],
        );
    }
}

/// ADR-0183: a turn that ended done (or interrupted in place: `in_place`), without an error or a stop, on the task's own
/// harness, leaving the task neither Done nor archived: its process may take the task's next turn. A call's agent (ADR-0242)
/// is Done after every answer, and its next turn is a breath away.
fn keeps_process(s: &Session, turn: &Turn, failed: bool, in_place: bool) -> bool {
    (turn.status == TurnStatus::Done || (in_place && turn.status == TurnStatus::Stopped))
        && !failed
        && s.agent == turn.agent
        && (s.state != wisp_runtime_api::model::SessionState::Done || s.talks())
        && !s.archived
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use wisp_kernel::BoxFuture;
    use wisp_runtime_api::TurnId;
    use wisp_runtime_api::model::{QueueItem, Session, TurnStats};
    use wisp_runtime_api::points::RunPart;

    use super::cache_reads;
    use crate::{Recorder, Runtime, repo::Repo, schema};

    /// TRY-37: the version the CLI said this turn wins; without it, the one wisp detected; with neither, none
    #[test]
    fn a_turns_harness_version_is_what_its_cli_said_else_what_wisp_detected() {
        let mut t = wisp_runtime_api::model::Turn { agent: "burnver-test".into(), ..wisp_runtime_api::model::Turn::default() };
        assert_eq!(super::harness_version(&t), None);
        crate::setup::note_version("harness:burnver-test", "1.5.16");
        assert_eq!(super::harness_version(&t).as_deref(), Some("1.5.16"));
        t.ext.insert("wisp.runtime".into(), serde_json::json!({ "cli": { "type": "cli", "version": "1.5.17" } }));
        assert_eq!(super::harness_version(&t).as_deref(), Some("1.5.17"));
        t.ext.insert("wisp.runtime".into(), serde_json::json!({ "cli": { "type": "cli", "version": " " } }));
        assert_eq!(super::harness_version(&t).as_deref(), Some("1.5.16"), "a blank version is none");
        // one version is one name, however the CLI printed it
        t.ext.insert("wisp.runtime".into(), serde_json::json!({ "cli": { "type": "cli", "version": "codex-cli v0.58.0-beta.1 " } }));
        assert_eq!(super::harness_version(&t).as_deref(), Some("0.58.0-beta.1"));
        assert_eq!(super::version_number("2.1.30 (Claude Code)").as_deref(), Some("2.1.30"));
        assert_eq!(super::version_number("unknown"), None);
    }

    #[test]
    fn cache_reads_never_count_the_writes() {
        // Claude's first turn of a conversation: 30k written to the cache, nothing read from it
        let first =
            TurnStats { cache_tokens: Some(30_000), cache_read_tokens: Some(0), cache_write_tokens: Some(30_000), ..TurnStats::default() };
        assert_eq!(cache_reads(&first), Some(0));
        let both = TurnStats {
            cache_tokens: Some(15_000),
            cache_read_tokens: Some(10_000),
            cache_write_tokens: Some(5_000),
            ..TurnStats::default()
        };
        assert_eq!(cache_reads(&both), Some(10_000));
        // Copilot can say only what it wrote
        let writes = TurnStats { cache_tokens: Some(2_000), cache_write_tokens: Some(2_000), ..TurnStats::default() };
        assert_eq!(cache_reads(&writes), Some(0));
        // a turn stored before the two were apart: the sum is all it has
        assert_eq!(cache_reads(&TurnStats { cache_tokens: Some(7), ..TurnStats::default() }), Some(7));
    }

    /// Counts the runs whose folder was made ready.
    #[derive(Default)]
    struct Ready(AtomicUsize);
    impl RunPart for Ready {
        fn id(&self) -> &'static str {
            "test.ready"
        }
        fn ready(&self, _s: &Session, _turn: Option<&TurnId>) -> BoxFuture<'static, Result<(), String>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        }
    }

    /// The next queued follow-up claims its task when its run lets go, under the task's lock and before its start is
    /// spawned: a delete right after finds the claim and the start goes no further, not even its folder made ready
    /// (claimed only once the spawned start ran, the delete waited on nothing and `folder_ready` brought the deleted
    /// task's worktree back).
    #[tokio::test(flavor = "current_thread")]
    async fn the_next_queued_follow_up_is_claimed_before_its_start_is_spawned() {
        let store = wisp_store::Store::open(wisp_store::Location::Memory, Arc::new(wisp_store::SystemClock)).unwrap();
        schema::install(&store).unwrap();
        let ready = Arc::new(Ready::default());
        let host = Arc::new(Recorder { parts: vec![ready.clone()], ..Recorder::default() });
        let proc: wisp_proc::Proc = Arc::new(wisp_proc::sim::SimProc::new());
        let rt = Runtime::new(Repo::new(store), host, proc, Arc::new(wisp_store::SystemClock));
        let mut s = Session {
            id: "t1".into(),
            agent: "fake".into(),
            cwd: std::env::temp_dir().display().to_string(),
            queue: vec![QueueItem { id: "q1".into(), text: "next".into(), ..QueueItem::default() }],
            ..Session::default()
        };
        rt.persist(&mut s, Vec::new()).await.unwrap();
        rt.release_run("t1").await;
        // no await since: the spawned start hasn't run yet
        assert_eq!(rt.claims.count("t1"), 1, "claimed before its start was spawned");
        rt.delete("t1").await.unwrap();
        assert_eq!(rt.claims.count("t1"), 0, "the delete waited for it to let go");
        assert_eq!(ready.0.load(Ordering::SeqCst), 0, "the deleted task's folder was never made ready");
        assert!(rt.repo.session("t1").await.is_err(), "nothing put its row back");
    }
}
