//! `crew.explain` (ADR-0202): what a member's next job runs with and where each value comes from, what wakes it, and
//! why it isn't taking work now. Everything `start` would use, read without starting anything.

use serde_json::{Value, json};
use wisp_crew_api::Member;

use crate::run::job_body;

/// One value and where it came from.
fn from(value: &str, set: &str, unset: &str) -> Value {
    if value.is_empty() { json!({ "value": Value::Null, "from": unset }) } else { json!({ "value": value, "from": set }) }
}

/// The member's next job as `start` would make it. `live`: its jobs running now; `note`: the crew note its agent reads
/// first (`note::crew_note`); `now`: the clock, for the next check-in.
pub fn explain(m: &Member, live: u32, note: &str, now: i64) -> Value {
    let (agent, model, effort, mode) = job_body(m, None);
    let auto = agent.is_empty() || agent == "auto";
    let harness = if auto {
        json!({ "value": "auto", "from": "the member is on Auto: wisp picks the harness and model per job" })
    } else {
        from(&agent, "the member", "")
    };
    let model = if auto {
        json!({ "value": Value::Null, "from": "Auto picks it" })
    } else {
        from(&model, "the member", "the harness's default model")
    };
    let effort = if auto {
        json!({ "value": Value::Null, "from": "Auto picks it" })
    } else {
        from(&effort, "the member", "the harness's default level")
    };
    let mode = from(&mode, "the member (a lead that delegates may cap it lower)", "edits (wisp's default)");
    let place = if !m.sandbox.is_empty() {
        format!("a sandbox ({})", m.sandbox)
    } else if !m.machine.is_empty() {
        format!("the machine {}", m.machine)
    } else {
        "this computer".to_owned()
    };
    let folder = if m.cwd.is_empty() { "no folder set: the job runs in wisp's default folder".to_owned() } else { m.cwd.clone() };
    let cap = m.parallel.max(1);
    let mut blocked: Vec<String> = Vec::new();
    if m.paused {
        blocked.push("paused: no job starts and no check-in runs until you resume it".into());
    }
    if let Some(h) = &m.held {
        let until = h.until.filter(|u| *u > now).map(|u| format!(" for {} more min", (u - now + 59_999) / 60_000)).unwrap_or_default();
        blocked.push(format!("held{until}: {}", h.why));
    }
    if live >= cap {
        blocked.push(format!("busy: {live} job{} running, at its limit of {cap}; new ones queue", if live == 1 { "" } else { "s" }));
    }
    if let Some(s) = &m.spell {
        blocked.push(format!("in a spell ({}): its jobs follow that spell", s.name));
    }
    let checkins = if m.cron.is_empty() {
        json!({ "schedule": Value::Null, "next": m.wake_at, "why": if m.wake_at.is_some() { "a one-off wake-up is set" } else { "no check-in schedule: it works only when given a job, mentioned or woken" } })
    } else {
        json!({ "schedule": m.cron, "next": m.wake_at, "done": m.checkins, "last": m.last_checkin_at })
    };
    let wakes: Vec<Value> =
        m.wakes.iter().map(|w| json!({ "on": w.on, "if": w.cond, "prompt": crate::text::clip(&w.prompt, 120) })).collect();
    let fallbacks: Vec<String> =
        m.fallbacks.iter().map(|f| if f.model.is_empty() { f.agent.clone() } else { format!("{} {}", f.agent, f.model) }).collect();
    let mut summary = vec![format!(
        "{}'s next job runs on {}{} in {mode_s} mode, on {place}, in {folder}",
        m.name,
        if auto { "Auto".to_owned() } else { agent.clone() },
        model["value"].as_str().map(|v| format!(" {v}")).unwrap_or_default(),
        mode_s = mode["value"].as_str().unwrap_or("edits"),
    )];
    summary.extend(blocked.iter().map(|b| format!("not taking work: {b}")));
    if !m.queue.is_empty() {
        summary.push(format!("{} job{} waiting in its queue", m.queue.len(), if m.queue.len() == 1 { "" } else { "s" }));
    }
    json!({
        "member": m.name,
        "summary": summary,
        "job": { "harness": harness, "model": model, "effort": effort, "mode": mode, "fallbacks": fallbacks, "on": place, "folder": folder, "dirs": m.dirs },
        "runs": { "live": live, "limit": cap, "queued": m.queue.len(), "blocked": blocked },
        "checkins": checkins,
        "wakes": wakes,
        "team": m.team.iter().map(|t| t.name.clone()).collect::<Vec<_>>(),
        "kit": m.kit.iter().map(|k| k.name.clone()).collect::<Vec<_>>(),
        "note": note,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use wisp_crew_api::{Held, Member};

    use super::*;

    #[test]
    fn explain_says_what_the_next_job_runs_on_and_why_it_takes_no_work() {
        let m = Member {
            name: "Ada".into(),
            agent: "claude".into(),
            mode: "plan".into(),
            cwd: "/src/app".into(),
            parallel: 1,
            paused: true,
            held: Some(Held { at: None, why: "usage limit".into(), until: Some(120_000), agent: None, load: false }),
            ..Member::default()
        };
        let v = explain(&m, 1, "You are Ada.", 0);
        assert_eq!(v["job"]["harness"]["value"], "claude");
        assert_eq!(v["job"]["model"]["from"], "the harness's default model", "{v}");
        assert_eq!(v["job"]["mode"]["value"], "plan");
        let blocked: Vec<&str> = v["runs"]["blocked"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        assert!(blocked[0].starts_with("paused"), "{blocked:?}");
        assert_eq!(blocked[1], "held for 2 more min: usage limit");
        assert!(blocked[2].starts_with("busy: 1 job running, at its limit of 1"), "{blocked:?}");
        assert_eq!(v["summary"][0], "Ada's next job runs on claude in plan mode, on this computer, in /src/app");
        assert!(v["checkins"]["why"].as_str().unwrap().starts_with("no check-in schedule"));
        // on Auto, the model is Auto's to pick, not a missing setting
        let auto = Member { name: "Bo".into(), agent: "auto".into(), model: "opus".into(), ..Member::default() };
        let v = explain(&auto, 0, "", 0);
        assert_eq!(v["job"]["model"]["from"], "Auto picks it");
        assert_eq!(v["runs"]["blocked"], json!([]));
    }
}
