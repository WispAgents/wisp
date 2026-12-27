//! The commands that read a task (get, list, usage, search, cards), the ext slots a plugin writes,
//! `runtime.exec`, and what agents read of the user's tasks.

use wisp_kernel::{Setup, WireError};
use wisp_runtime_api::commands as c;

use super::{Slot, rt, track};

pub(super) fn reads(s: &mut Setup, slot: &Slot) {
    cmd!(s, slot, c::ResumeCommand, |r, call, a| r.resume_line(a.id.as_str()).await.map(|command| c::ResumeLine { command }));
    // runtime.get, runtime.list, runtime.search, runtime.turns, runtime.activity and runtime.presentation answer with .env values
    // masked (ADR-0050)
    crate::env_view::register(s, slot);
    crate::full_output::register(s, slot);
    cmd!(s, slot, c::Cold, |r, call, a| r.cold(a.id.as_str()).await);
    cmd!(s, slot, c::ReadyBlocks, |r, call, a| r.ready_blocks(a.id.as_str(), a.blocks).await);
    cmd!(s, slot, c::SetExt, |r, call, a| {
        own_slot(&call, &a.plugin)?;
        r.set_ext(a.id.as_str(), &a.plugin, a.value, a.expect.as_ref().map(|e| &e.value)).await.map(|()| c::Ack {})
    });
    cmd!(s, slot, c::Usage, |r, call, a| {
        // the clamp keeps a peer's odd offset to a real time zone (UTC-14..UTC+14)
        let tz = a.tz_offset_min.unwrap_or(0).clamp(-840, 840);
        let from = wisp_runtime_core::usage::window_start(r.now(), a.days.unwrap_or(7).clamp(1, 366), tz);
        let turns = r.repo.turns_since(from).await?;
        // where each task ran, for the per-project breakdown (v1 usage.js By project)
        // from the list in memory (perf audit 2026-11-19 #4: every task was decoded for this)
        let cwd: std::collections::HashMap<String, String> =
            r.lock_list().values().map(|x| (x.id.as_str().to_owned(), x.cwd.clone())).collect();
        Ok(wisp_runtime_core::usage::breakdown(&turns, from, r.now(), tz, &|id| cwd.get(id).cloned()))
    });
    cmd!(s, slot, c::RewindPreviewOf, |r, call, a| r.rewind_preview(&a).await);
    cmd!(s, slot, c::Rewind, |r, call, a| r.rewind(a).await);
    cmd!(s, slot, c::RewindUndo, |r, call, a| r.rewind_undo(a.id.as_str()).await);
    // Continue on…'s preview: what a hand-off to `agent` would carry, built by the hand-off's own note (ADR-0125)
    cmd!(s, slot, c::HandoffPreview, |r, call, a| r.handoff_preview(a.id.as_str(), &a.agent).await);
    // a vendor not answering (ADR-0168): the outages, and moving their stuck tasks to another vendor when asked
    cmd!(s, slot, c::VendorDown, |r, call, _a| Ok(r.vendor_down()));
    cmd!(s, slot, c::MoveStuck, |r, call, a| r.move_stuck(a).await);
    exec(s, slot);
    cmd!(s, slot, c::AppState, |r, call, a| r.app_state(a.id.as_str(), a.turn_id.as_str(), &a.block, a.state).await.map(|()| c::Ack {}));
    cmd!(s, slot, c::TurnSetExt, |r, call, a| {
        own_slot(&call, &a.plugin)?;
        r.turn_set_ext(a.id.as_str(), a.turn_id.as_str(), &a.plugin, a.value).await.map(|()| c::Ack {})
    });
    cmd!(s, slot, c::Note, |r, call, a| r
        .note(a.id.as_str(), a.turn_id.as_ref().map(wisp_runtime_api::TurnId::as_str), &a.label, a.tone)
        .await
        .map(|()| c::Ack {}));
    cmd!(s, slot, c::Settle, |r, call, a| r.settle(a.id.as_str(), a.quiet).await.map(|()| c::Ack {}));
    // an agent's card carries no plugin's fields (review r194 round 3 #4): the plugins write those
    cmd!(s, slot, c::Card, |r, call, a| {
        if call.caller().set.starts_with("agent:") && !a.ext.is_empty() {
            return Err(wisp_kernel::WireError::forbidden(
                "Refused: a task an agent starts can't set a task's ext. Say so in your report; the user can start it in wisp.",
            ));
        }
        r.card(a).await
    });
    cmd!(s, slot, c::Import, |r, call, a| r.import_v1(a.dir.map(Into::into)).await);
}

/// `runtime.exec`, counted as `exec_action`.
fn exec(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.command::<c::Exec, _, _>(move |ctx, _call, a| {
        let slot = sl.clone();
        async move {
            let r = rt(&slot)?;
            let (code, output) = r.exec(a.id.as_str(), &a.command).await.map_err(WireError::from)?;
            let agent = r.get(a.id.as_str()).await.map(|x| x.agent).unwrap_or_default();
            track(&ctx, "exec_action", serde_json::json!({ "agent": agent, "exitCode": code })).await;
            Ok(c::ExecOut { code, output })
        }
    });
}

/// A plugin writes its own ext slot only (its id, or `<its id>.<name>`: one feature's own state beside the plugin's,
/// as wisp.share's `wisp.share.guest`, ADR-0181); the user and the kernel may write any.
fn own_slot(call: &wisp_kernel::Call, plugin: &str) -> crate::error::Result<()> {
    let caller = call.caller();
    let ok = matches!(caller.set.as_str(), "user:full" | "kernel") || caller.plugin.as_deref().is_some_and(|p| owns(p, plugin));
    if ok { Ok(()) } else { Err(WireError::forbidden(format!("{} may not write {plugin}'s slot", caller.set)).into()) }
}

/// `slot` is plugin `p`'s: its id, or a name under it after a dot (`wisp.share.guest`, never `wisp.shared`).
fn owns(p: &str, slot: &str) -> bool {
    slot == p || slot.strip_prefix(p).is_some_and(|rest| rest.len() > 1 && rest.starts_with('.'))
}

/// What agents read of the user's tasks (`wisp_sessions`, `wisp_session`), with their usage events.
pub(super) fn for_agents(s: &mut Setup, slot: &Slot) {
    let sl = slot.clone();
    s.command::<c::AgentSessions, _, _>(move |ctx, call, a| {
        let slot = sl.clone();
        async move {
            let r = rt(&slot)?;
            let capped = call.caller().set.starts_with("agent:capped");
            let out = r.agent_sessions(&a, capped, crate::env_view::on(&ctx)).await.map_err(WireError::from)?;
            let agent = r.get(&a.session).await.map(|x| x.agent).unwrap_or_default();
            track(&ctx, "wisp_sessions", serde_json::json!({ "agent": agent })).await;
            Ok(out)
        }
    });
    let sl = slot.clone();
    s.command::<c::AgentSession, _, _>(move |ctx, call, a| {
        let slot = sl.clone();
        async move {
            let r = rt(&slot)?;
            let capped = call.caller().set.starts_with("agent:capped");
            let text = r.agent_session(&a, capped).await.map_err(WireError::from)?;
            let of = a.of.trim().trim_start_matches("wisp:");
            // a task that isn't there says so (no values); only a real one's are read (and kept in memory)
            let there = r.lock_list().contains_key(of);
            let known = if there { r.env_known(of).await.ok().map(|v| v.0) } else { Some(Vec::new()) };
            let out = crate::env_view::mask_agent_text(&ctx, text, known.as_deref());
            let agent = r.get(&a.session).await.map(|x| x.agent).unwrap_or_default();
            track(&ctx, "wisp_session", serde_json::json!({ "agent": agent })).await;
            Ok(out)
        }
    });
}

#[cfg(test)]
mod slot_owner_tests {
    use super::owns;

    #[test]
    fn a_plugin_writes_its_own_slot_and_its_dotted_ones_only() {
        assert!(owns("wisp.share", "wisp.share"));
        assert!(owns("wisp.share", "wisp.share.guest"));
        for other in ["wisp.shared", "wisp.shar", "wisp.share.", "wisp.crew", "wisp", ""] {
            assert!(!owns("wisp.share", other), "{other}");
        }
    }
}
