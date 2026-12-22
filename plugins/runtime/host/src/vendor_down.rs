//! A vendor not answering (ADR-0168, TRY-39). The list row says why a task's last turn stuck (`stuck`: the model at
//! capacity, the vendor's 5xx, the account turned away; `wisp_runtime_core::outage`). Three or more on one harness in
//! half an hour is an outage: `runtime.vendorDown` lists them, the phone and the channels hear of each once, and
//! `runtime.moveStuck` hands the stuck tasks to another vendor's harness when the user asks, each through the same
//! follow-up Continue on… sends (ADR-0125: summary context, the switch marked on its turn, so it can go back the same
//! way). Never by itself, never to the same vendor, never another account of it.

use std::sync::Arc;

use wisp_channels_api::{SendArgs, SendNotice, views::Msg};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands::{
    FollowUp, FollowUpArgs, HandoffContext, MoveSkipped, MoveStuckArgs, MovedStuck, OutageView, VendorDownView,
};
use wisp_runtime_api::model::{Session, Turn};
use wisp_runtime_core::outage::{self, Outage, Row, Stuck};
use wisp_runtime_core::refused::vendor_of;

use crate::calls;
use crate::error::{Result, RuntimeError};
use crate::runtime::Runtime;

/// A row's `stuck` as the core reads it.
fn stuck_of(v: Option<&serde_json::Value>) -> Option<Stuck> {
    match v.and_then(serde_json::Value::as_str)? {
        "capacity" => Some(Stuck::Capacity),
        "server" => Some(Stuck::Server),
        "auth" => Some(Stuck::Auth),
        _ => None,
    }
}

impl Runtime {
    fn on(&self) -> bool {
        self.host.setting(outage::SETTING).and_then(|v| v.as_bool()) == Some(true)
    }

    /// Every harness that isn't answering, from the list in memory (no store read: it runs on each stuck turn).
    fn outages_now(&self) -> Vec<Outage> {
        let rows = self.lock_list().values().cloned().collect::<Vec<_>>();
        let read: Vec<Row<'_>> = rows
            .iter()
            .filter_map(|r| {
                let stuck = stuck_of(r.fields.get("stuck"))?;
                let at = r.fields.get("endedAt").and_then(serde_json::Value::as_i64).unwrap_or(r.updated_at);
                Some(Row { id: r.id.as_str(), agent: &r.agent, stuck, at, child: r.parent_id.is_some(), archived: r.archived })
            })
            .collect();
        outage::outages(&read, self.now())
    }

    fn name_of(&self, agent: &str) -> String {
        self.harness(agent).map_or_else(|_| agent.to_owned(), |h| h.info().name.clone())
    }

    /// `runtime.vendorDown`. Empty while Settings → Vendor down is off.
    pub fn vendor_down(&self) -> VendorDownView {
        if !self.on() {
            return VendorDownView::default();
        }
        let outages = self
            .outages_now()
            .into_iter()
            .map(|o| OutageView {
                name: self.name_of(&o.agent),
                class: o.class.id().to_owned(),
                tasks: o.tasks.into_iter().map(SessionId).collect(),
                since: o.since,
                last: o.last,
                agent: o.agent,
            })
            .collect();
        VendorDownView { outages }
    }

    /// A turn ended: stuck on its vendor and making an outage the phone hasn't heard of, it hears once. Again only
    /// after one whole window passes with the outage still on (its first failure then is after the last notice).
    /// Never a subagent's run (its lead reads it).
    pub(crate) fn spawn_outage_check(self: &Arc<Self>, s: &Session, turn: &Turn) {
        if !self.on() || s.parent_id.is_some() || outage::stuck_turn(turn).is_none() {
            return;
        }
        let agent = turn.agent.as_str();
        let Some(o) = self.outages_now().into_iter().find(|o| o.agent == agent) else { return };
        {
            let mut told = self.outage_told.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if told.get(agent).is_some_and(|at| *at >= o.since) {
                return;
            }
            told.insert(agent.to_owned(), self.now());
        }
        let (title, text) = outage::notice(&self.name_of(agent), &o);
        let host = self.host.clone();
        tokio::spawn(async move {
            let args = SendArgs { msg: Msg { title, text, actions: Vec::new() }, session_id: None };
            if let Err(err) = calls::run::<SendNotice>(&*host, args).await {
                tracing::debug!(error = %err.message, "runtime: a vendor down, no channel to tell");
            }
        });
    }

    /// `runtime.moveStuck`: each task stuck on `a.agent` (all of them, or `a.ids`) gets one follow-up on `a.to` with
    /// its latest turn. Refused whole when `a.to` isn't another vendor's harness that's here.
    pub async fn move_stuck(&self, a: MoveStuckArgs) -> Result<MovedStuck> {
        let to =
            a.to.agent
                .clone()
                .filter(|t| !t.is_empty())
                .ok_or_else(|| RuntimeError::Invalid("to.agent: pick the harness to move them to".into()))?;
        let to_h = self.harness(&to)?;
        let from_h = self.harness(&a.agent).ok();
        let from_home = from_h.as_ref().and_then(|h| h.vendor().map(str::to_owned));
        let to_vendor = vendor_of(a.to.model.as_deref().unwrap_or_default(), to_h.vendor());
        let rows = self.lock_list().values().cloned().collect::<Vec<_>>();
        let stuck: Vec<_> = rows
            .iter()
            .filter(|r| r.agent == a.agent && !r.archived && r.parent_id.is_none())
            .filter_map(|r| Some((r, stuck_of(r.fields.get("stuck"))?)))
            .collect();
        // the vendor that's down: what its stuck tasks ran (their model), else what the harness runs
        let from_vendor = stuck.iter().find_map(|(r, _)| vendor_of(&r.model, from_home.as_deref())).or(from_home);
        if !outage::may_take(&a.agent, from_vendor.as_deref(), &to, to_vendor.as_deref()) {
            return Err(RuntimeError::Invalid(format!(
                "to: {} runs {} too, or its vendor isn't known; pick a harness on another vendor",
                to_h.info().name,
                from_vendor.as_deref().unwrap_or("the same vendor")
            )));
        }
        let wanted = |id: &str| a.ids.as_ref().is_none_or(|ids| ids.iter().any(|x| x.as_str() == id));
        let from_name = self.name_of(&a.agent);
        let mut out = MovedStuck::default();
        for (r, class) in stuck.iter().filter(|(r, _)| wanted(r.id.as_str())) {
            let args = FollowUpArgs {
                id: r.id.clone(),
                text: outage::move_text(&from_name, *class),
                run: Some(a.to.clone()),
                handoff: Some(HandoffContext::Summary),
                confirm_limit: a.confirm_limit,
                ..Default::default()
            };
            match calls::run::<FollowUp>(&*self.host, args).await {
                Ok(_) => out.moved.push(r.id.clone()),
                Err(err) => {
                    let held = err.details.as_ref().and_then(|d| d.get("reason")).and_then(|x| x.as_str()) == Some("budget_hold");
                    out.skipped.push(MoveSkipped { id: r.id.clone(), why: err.message, held });
                }
            }
        }
        // an id asked for that isn't stuck there (moved already, answered since): said, never sent
        for id in a.ids.iter().flatten().filter(|id| !stuck.iter().any(|(r, _)| r.id == **id)) {
            out.skipped.push(MoveSkipped { id: id.clone(), why: format!("not stuck on {from_name}"), held: false });
        }
        Ok(out)
    }
}
