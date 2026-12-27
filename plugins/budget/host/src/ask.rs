//! Ask near the limit in the `before:run` guard (v1 server/guard.js; the rule is budget core's `ask`): a run that
//! would take its account's window past your line is refused when you started it (the message says how to go ahead:
//! `confirmLimit`, the CLI's `--yes`), and held until the window resets when nobody did (an automation). A yes
//! moves that window's line up a step until its reset (`Budget::ack`). The runs it learns from are every turn's
//! end (`turn.ended`), kept 30 days, at most 200 per harness, in `budget_meta` (`runs`).

use std::collections::BTreeMap;

use serde_json::json;
pub use wisp_budget_api::AskHold;
use wisp_budget_core::ask::{self, Kind, Run};
use wisp_budget_core::drain::units_of;
use wisp_kernel::{Ctx, Verdict};
use wisp_runtime_api::events::TurnEnded;
use wisp_runtime_api::hooks::{BeforeRunCtx, RunKind};
use wisp_runtime_api::model::Held;

use crate::{PLUGIN_ID, State, account_of, lock, now};

pub const SETTING: &str = "budget.limitHold";
/// The `held.kind` of a turn Ask near the limit holds.
pub const HOLD_KIND: &str = "ask";
const KEEP: usize = 200;

/// Runs per harness, newest last.
pub type Runs = BTreeMap<String, Vec<Run>>;

/// A run ended: it counts for the next estimates (newest 200 within 30 days).
pub fn learn(runs: &mut Runs, e: &TurnEnded, at: i64) -> bool {
    let (units, _) = units_of(e.cost_usd, e.tokens);
    if e.agent.is_empty() || units <= 0.0 {
        return false;
    }
    let list = runs.entry(e.agent.clone()).or_default();
    list.retain(|r| r.at > at - ask::LOOKBACK_MS);
    list.push(Run {
        at,
        account: account_of(e.account.as_deref().unwrap_or_default()),
        session: e.session_id.0.clone(),
        units,
        first: e.first,
        inner: e.inner,
    });
    let extra = list.len().saturating_sub(KEEP);
    list.drain(..extra);
    true
}

fn ask_line(ctx: &Ctx) -> Option<f64> {
    let v = ctx.setting(SETTING);
    ask::line(v.as_ref().and_then(|v| v.as_str()))
}

impl State {
    /// The window a run of `agent` on `account` (in task `session`) would take past its line, with the windows the
    /// rule read. `turn`: the run being started, counted as running until it ends (None: a send only asked about).
    /// `unattended`: nobody is there to say yes (a crew job, an automation).
    #[allow(clippy::too_many_arguments)]
    fn hold_of(
        &self,
        ctx: &Ctx,
        agent: &str,
        account: &str,
        session: &str,
        kind: Kind,
        together: u32,
        turn: Option<&str>,
        unattended: bool,
    ) -> Option<(ask::Hold, Vec<ask::Win>)> {
        let line = ask_line(ctx)?;
        let account = account_of(account);
        let at = now(ctx);
        let runs = lock(&self.runs).get(agent).cloned().unwrap_or_default();
        let mine: Vec<f64> = runs.iter().filter(|r| r.session == session).map(|r| r.units).collect();
        let units = ask::units(&runs, kind, &mine);
        // runs going on this account count at half what they'll likely take. Never this task's own: a task runs one
        // turn at a time, so its last one has ended even when its `turn.ended` hasn't reached us yet (a yes right
        // after it was taken as crossing a higher step: serve_budget's crew run went at a used-up window)
        let running = running_units(lock(&self.running).values(), agent, &account, session);
        let b = lock(&self.budget);
        let list = b.windows_now(agent, &account, at);
        let rate = |w: &wisp_budget_api::WindowNow| ask::rate(b.rate(agent, &account, &w.id), w, &runs, &account);
        // your yes was for your sends: an automation never runs on a window that's used up
        let acked = |w: &wisp_budget_api::WindowNow| {
            if unattended && w.used >= 1.0 { 0.0 } else { b.acked(agent, &account, &w.id, w.resets_at, at) }
        };
        // a launch's runs starting at once (Try it two ways' pair) are asked about as one: v1 `together`
        let wins = ask::windows(&list, Some(line), ask::together(units, together), running, &rate, &acked);
        drop(b);
        if let (Some(u), Some(t)) = (units, turn) {
            let r = crate::Running { agent: agent.to_owned(), account: account.clone(), session: session.to_owned(), units: u[1] };
            lock(&self.running).insert(t.to_owned(), r);
        }
        ask::hold_for(&wins).map(|h| (h, wins))
    }

    /// The window this run would take past its line, with the windows the rule read.
    fn ask_hold(&self, ctx: &Ctx, c: &BeforeRunCtx) -> Option<(ask::Hold, Vec<ask::Win>)> {
        let kind = if c.kind == RunKind::First { Kind::First } else { Kind::FollowUp };
        let unattended = wisp_budget_core::windows::unattended(c.by.as_deref());
        let account = c.account.as_deref().unwrap_or_default();
        self.hold_of(ctx, &c.agent, account, &c.session_id.0, kind, c.together, Some(&c.turn_id.0), unattended)
    }

    /// A yes to `wins`: each window it crosses asks again only higher up, or after its reset. Never lower: Start now
    /// on a held automation (asked at your first line) keeps the step your own sends reached.
    fn ack_all(&self, ctx: &Ctx, agent: &str, account: &str, wins: &[ask::Win]) {
        let at = now(ctx);
        let mut b = lock(&self.budget);
        for w in wins.iter().filter(|w| ask::hold_for(std::slice::from_ref(*w)).is_some()) {
            let line = w.line.unwrap_or(0.0);
            if line > b.acked(agent, account, &w.id, w.resets_at, at) {
                b.ack(agent, account, &w.id, w.resets_at, line);
            }
        }
    }

    /// A send you're making (New task, a follow-up, a crew job): asked before the task or turn is made, so a send
    /// near the limit makes nothing and the box keeps your words (v1 launcher.js / composer.js `holdNow`, the server's
    /// 409 `hold`). None: it goes. A yes (`confirm`) goes on to the turn, whose own guard remembers it: remembering it
    /// here too took one yes as two steps (90% then 95%), and a few yeses as past the last one.
    pub(crate) fn ask_send(&self, ctx: &Ctx, s: &Send<'_>) -> Option<AskHold> {
        if s.agent.is_empty() || s.agent == "auto" {
            return None; // wisp picks the harness later: the turn's own guard asks then
        }
        let kind = if s.first { Kind::First } else { Kind::FollowUp };
        if s.confirm {
            return None;
        }
        let (h, _) = self.hold_of(ctx, s.agent, s.account, s.session, kind, s.together.max(1), None, false)?;
        let account = account_of(s.account);
        Some(AskHold {
            agent: s.agent.to_owned(),
            account,
            window: h.id.clone(),
            label: h.label.clone(),
            used: h.used,
            line: h.line,
            to: h.to,
            resets_at: h.resets_at,
            why: ask::message(&h),
        })
    }

    /// The guard's half: None lets it run.
    pub(crate) fn ask(&self, ctx: &Ctx, mut c: BeforeRunCtx) -> Option<Verdict<BeforeRunCtx>> {
        // a subagent runs inside a task you already said yes to
        if c.parent_id.is_some() || matches!(c.by.as_deref(), Some("wisp" | "compact")) {
            return None;
        }
        let (h, wins) = self.ask_hold(ctx, &c)?;
        let account = account_of(c.account.as_deref().unwrap_or_default());
        if c.confirm_limit {
            // you said yes: each window it crosses asks again only higher up, or after its reset
            self.ack_all(ctx, &c.agent, &account, &wins);
            return None;
        }
        lock(&self.running).remove(&c.turn_id.0);
        if wisp_budget_core::windows::unattended(c.by.as_deref()) {
            let until = ask::until(&h, now(ctx));
            lock(&self.asked).push(Asked {
                task: c.session_id.0.clone(),
                turn: c.turn_id.0.clone(),
                until,
                agent: c.agent.clone(),
                account: account.clone(),
            });
            let why = ask::said(&h);
            c.hold = Some(Held {
                by: PLUGIN_ID.into(),
                kind: HOLD_KIND.into(),
                until: Some(until),
                data: json!({ "window": h.id, "label": h.label, "used": h.used, "to": h.to, "line": h.line, "why": why }),
            });
            return Some(Verdict::Modify { ctx: c });
        }
        Some(Verdict::Veto { code: wisp_budget_api::VETO_CODE.into(), message: ask::message(&h), then: Vec::new() })
    }

    /// Held automations whose window has reset start now.
    pub(crate) fn ask_due(&self, at: i64) -> Vec<crate::early::Due> {
        take(&mut lock(&self.asked), |a| a.until <= at)
    }

    /// Held automations on `agent@account`, whose plan reset early: they start now, before their old reset.
    pub(crate) fn ask_freed(&self, agent: &str, account: &str) -> Vec<crate::early::Due> {
        take(&mut lock(&self.asked), |a| a.agent == agent && a.account == account)
    }
}

/// A send asked about before it's made.
pub struct Send<'a> {
    pub agent: &'a str,
    pub account: &'a str,
    /// the task it goes to ('' for a new one)
    pub session: &'a str,
    /// a new task's first run (else a follow-up)
    pub first: bool,
    /// runs of this send starting at once on this account (Try it two ways)
    pub together: u32,
    /// you said yes to going past the line
    pub confirm: bool,
}

/// What the runs going on `agent@account` add to a run's estimate: half their likely units each, never those of the
/// run's own task (`session`; '' for a new one).
pub(crate) fn running_units<'a>(runs: impl Iterator<Item = &'a crate::Running>, agent: &str, account: &str, session: &str) -> f64 {
    runs.filter(|r| r.agent == agent && r.account == account && (session.is_empty() || r.session != session)).map(|r| r.units / 2.0).sum()
}

/// An automation Ask near the limit holds: its task and turn, until when, and the account it waits on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub task: String,
    pub turn: String,
    pub until: i64,
    pub agent: String,
    pub account: String,
}

/// The held runs `go` picks, out of the list: ((agent, account), (task, turn)).
pub fn take(asked: &mut Vec<Asked>, go: impl Fn(&Asked) -> bool) -> Vec<crate::early::Due> {
    let (due, keep): (Vec<Asked>, Vec<Asked>) = asked.drain(..).partition(|a| go(a));
    *asked = keep;
    due.into_iter().map(|a| ((a.agent, a.account), (a.task, a.turn), crate::early::Origin::Ask { until: a.until })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(cost: f64, first: bool) -> TurnEnded {
        TurnEnded {
            session_id: "t1".into(),
            turn_id: "u1".into(),
            status: wisp_runtime_api::model::TurnStatus::Done,
            interrupted: false,
            error_text: None,
            cost_usd: Some(cost),
            changed_files: None,
            agent: "claude".into(),
            model: "opus".into(),
            account: None,
            tokens: None,
            input_tokens: None,
            output_tokens: None,
            cache_tokens: None,
            cache_read_tokens: None,
            first,
            inner: false,
            harness_version: None,
            untold: false,
        }
    }

    /// F-auto-12: an early reset of one account frees the automations Ask near the limit held on it, and only them;
    /// the others wait for their own reset.
    #[test]
    fn an_early_reset_frees_only_the_runs_held_on_that_account() {
        let a = |task: &str, agent: &str, account: &str| Asked {
            task: task.into(),
            turn: format!("{task}-1"),
            until: 99,
            agent: agent.into(),
            account: account.into(),
        };
        let mut asked = vec![a("t1", "codex", "default"), a("t2", "codex", "work"), a("t3", "claude", "default")];
        let freed = take(&mut asked, |x| x.agent == "codex" && x.account == "default");
        let from = crate::early::Origin::Ask { until: 99 };
        assert_eq!(freed, vec![(("codex".to_owned(), "default".to_owned()), ("t1".to_owned(), "t1-1".to_owned()), from)]);
        assert_eq!(asked.iter().map(|x| x.task.as_str()).collect::<Vec<_>>(), ["t2", "t3"]);
        assert!(take(&mut asked, |x| x.until <= 98).is_empty(), "the old reset hasn't come");
    }

    /// A follow-up's estimate never counts its own task's last turn as going: a task runs one turn at a time, so it
    /// has ended even when its `turn.ended` comes late (`serve_budget`'s flaky crew run: a yes right after a turn was
    /// taken as crossing the last step, and a crew job ran at a used-up window).
    #[test]
    fn a_follow_up_never_counts_its_own_tasks_last_turn_as_running() {
        let r = |agent: &str, account: &str, session: &str| crate::Running {
            agent: agent.into(),
            account: account.into(),
            session: session.into(),
            units: 0.2,
        };
        let runs = [r("claude", "default", "t1"), r("claude", "default", "t2"), r("claude", "work", "t3"), r("codex", "default", "t4")];
        let add = |session: &str| running_units(runs.iter(), "claude", "default", session);
        assert!((add("t1") - 0.1).abs() < 1e-9, "t1's own turn is out, t2's counts at half");
        assert!((add("") - 0.2).abs() < 1e-9, "a new task: both runs on claude@default, at half");
        assert!((add("t9") - 0.2).abs() < 1e-9);
    }

    #[test]
    fn every_run_that_did_work_is_learned_newest_200_within_30_days() {
        let mut runs = Runs::new();
        assert!(!learn(&mut runs, &ended(0.0, true), 1), "no work: nothing to learn");
        assert!(learn(&mut runs, &ended(0.4, true), 1));
        let r = &runs["claude"][0];
        assert_eq!((r.account.as_str(), r.session.as_str(), r.units, r.first), ("default", "t1", 0.4, true));
        for i in 0..250 {
            learn(&mut runs, &ended(0.1, false), 10 + i);
        }
        assert_eq!(runs["claude"].len(), 200);
        learn(&mut runs, &ended(0.1, false), 40 * 24 * 3_600_000);
        assert_eq!(runs["claude"].len(), 1, "older than 30 days: gone");
    }
}
