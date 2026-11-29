//! `trigger_fired` (ADR-0149): a trigger started, queued, held or failed to start a run, for wisp's anonymous usage
//! stats (ADR-0021: only fixed values). What started it is its source's family (`issue`, `chat`, `webhook`…), never the
//! trigger's name, project or event; a source a plugin of the user's own adds is `other`.

use serde_json::{Map, Value, json};
use wisp_automations_api::{Target, TriggerSpec};
use wisp_kernel::{Call, Ctx};

/// The source families the built-in plugins have.
const FAMILIES: &[&str] = &[
    "schedule", "once", "webhook", "manual", "issue", "pr", "ci", "chat", "task", "crew", "goal", "git", "files", "terminal", "usage",
    "machine", "linear", "workflow", "trigger", "later",
];

/// The outcomes worth counting: a decision that runs (or would) something. `skipped`, `nothing` and `batched` come
/// for every event a trigger saw, and say nothing of use.
const OUTCOMES: &[&str] = &["started", "queued", "held", "awaiting", "failed"];

/// The event's properties, or None when it isn't one to count.
pub fn props(spec: &TriggerSpec, result: &str, hub: bool) -> Option<Map<String, Value>> {
    if !OUTCOMES.contains(&result) {
        return None;
    }
    let family = spec.on.split('.').next().unwrap_or_default();
    let on = if FAMILIES.contains(&family) { family } else { "other" };
    let target = match spec.target() {
        Target::Crew(_) => "crew",
        Target::Workflow(_) => "workflow",
        Target::FollowUp => "follow_up",
        Target::Task(_) | Target::Prompt(_) => "task",
    };
    let v = json!({ "on": on, "target": target, "result": result, "hub": hub });
    v.as_object().cloned()
}

/// Whether this wisp is a team's hub box (the grid starts it with `WISP_HUB=1`).
fn on_hub() -> bool {
    std::env::var("WISP_HUB").is_ok_and(|v| v == "1") && std::env::var("WISP_SANDBOX").map_or(true, |v| v != "1")
}

/// Sends it, off the trigger's way (a stats call never holds a run up, and its failure is nobody's).
pub fn fired(ctx: &Ctx, call: &Call, spec: &TriggerSpec, result: &str) {
    let Some(props) = props(spec, result, on_hub()) else { return };
    let (c, call) = (ctx.clone(), call.clone());
    ctx.spawn(async move {
        let _ = c.run::<wisp_telemetry_api::Track>(&call, wisp_telemetry_api::TrackArgs { event: "trigger_fired".into(), props }).await;
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn spec(on: &str, crew: &str) -> TriggerSpec {
        TriggerSpec { on: on.into(), crew: crew.into(), prompt: "x".into(), ..TriggerSpec::default() }
    }

    #[test]
    fn a_fired_trigger_says_its_family_target_and_outcome_only() {
        let p = props(&spec("issue.opened", "triager"), "started", true).unwrap();
        assert_eq!(Value::Object(p), json!({ "on": "issue", "target": "crew", "result": "started", "hub": true }));
        let p = props(&spec("chat.message", ""), "queued", false).unwrap();
        assert_eq!((p["on"].as_str(), p["target"].as_str()), (Some("chat"), Some("task")));
        assert_eq!(props(&spec("acme.secret-thing", ""), "started", false).unwrap()["on"], "other", "a user's source isn't named");
        for quiet in ["skipped", "nothing", "batched", "declined"] {
            assert!(props(&spec("webhook", ""), quiet, false).is_none(), "{quiet}");
        }
    }
}
