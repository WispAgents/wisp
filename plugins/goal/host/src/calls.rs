//! The goal's calls to other plugins, through their typed commands (`wisp-runtime-api`, `wisp-later-api`).

use serde_json::{Value, json};
use wisp_goal_api::{GoalState, PLUGIN};
use wisp_goal_core::Scheduled;
use wisp_kernel::{Call, Command, Ctx, Result, WireError};
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::model::{Session, Turn};

/// `runtime.get`: the task.
pub(crate) async fn task_of(ctx: &Ctx, call: &Call, id: &str) -> Result<Session> {
    ctx.run::<rt::Get>(call, rt::IdArgs { id: id.into() }).await
}

/// `runtime.turns`: the task's turns.
pub(crate) async fn turns_of(ctx: &Ctx, call: &Call, id: &str) -> Result<Vec<Turn>> {
    ctx.run::<rt::Turns>(call, rt::TurnsArgs { id: id.into(), before: None, limit: None, masked: None }).await
}

/// `runtime.setExt`: the task's goal state written whole (`goal.set`: the user's new goal, or none).
pub(crate) async fn put(ctx: &Ctx, call: &Call, id: &str, st: &GoalState) -> Result<()> {
    let value = to_value(st)?;
    // set-ext: whole the user's new goal (or none) replaces the slot: a round that read the old one loses at its `put_if`
    let a = rt::SetExtArgs { id: id.into(), plugin: PLUGIN.into(), value, expect: None };
    ctx.run::<rt::SetExt>(call, a).await.map(|_| ())
}

/// `runtime.setExt` only if the task's goal slot still holds `was` (its raw value as read; `Null`: none), checked in
/// the write's own transaction: a drop, a new goal or another round that landed since wins (refused: `conflict`).
pub(crate) async fn put_if(ctx: &Ctx, call: &Call, id: &str, st: &GoalState, was: &Value) -> Result<()> {
    let value = to_value(st)?;
    let a = rt::SetExtArgs { id: id.into(), plugin: PLUGIN.into(), value, expect: Some(rt::ExtExpect { value: was.clone() }) };
    ctx.run::<rt::SetExt>(call, a).await.map(|_| ())
}

fn to_value(st: &GoalState) -> Result<Value> {
    serde_json::to_value(st).map_err(|e| WireError::internal(e.to_string()))
}

/// The goal slot as the task holds it (`Null`: none): what a conditional write expects.
pub(crate) fn raw_of(task: &Session) -> Value {
    task.ext.get(PLUGIN).cloned().unwrap_or(Value::Null)
}

/// The goal state as `put` stores it: what a later conditional write over it expects.
pub(crate) fn raw(st: &GoalState) -> Value {
    serde_json::to_value(st).unwrap_or(Value::Null)
}

/// The goal state a task carries (`ext["wisp.goal"]`).
pub(crate) fn state_of(task: &Session) -> Option<GoalState> {
    task.ext.get(PLUGIN).and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// The task's spec (`ext["wisp.runtime"].spec`).
pub(crate) fn spec_of(task: &Session) -> Value {
    task.ext.get("wisp.runtime").and_then(|r| r.get("spec")).cloned().unwrap_or_default()
}

/// A judge's run: its profile's harness and model, a crew member's, `harness/model/effort`, or the harness itself.
pub(crate) async fn pick_of(ctx: &Ctx, judge: &str, task: &str) -> rt::RunPick {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    // an agent the task's own formula declares (run under `--formula`, a task file's `formula:`, never applied): it
    // resolves as the task's agent did (audit G2: "no harness critic" four rounds running)
    let snap = ctx.run::<rt::SnapshotOf>(&ctx.root_call(), wisp_runtime_api::spec::HashArgs { of: task.to_owned() }).await;
    if let Some(p) = snap.ok().and_then(|s| formula_agent(&s.formula, judge).cloned()) {
        let field = |k: &str| p.get(k).and_then(serde_json::Value::as_str).and_then(some);
        return rt::RunPick { agent: field("harness"), model: field("model"), effort: field("effort") };
    }
    let profiles = ctx.run::<rt::Profiles>(&ctx.root_call(), json!({})).await.unwrap_or_default();
    if let Some(p) = profiles.iter().find(|p| p.name == judge) {
        return rt::RunPick { agent: some(&p.spec.harness), model: some(&p.spec.model), effort: some(&p.spec.effort) };
    }
    // a crew member, by id (as the goal editor sends it) or name, brings their harness, model and effort (B44)
    if !judge.contains('/') {
        let crew = ctx.run::<wisp_crew_api::commands::List>(&ctx.root_call(), wisp_crew_api::commands::NoArgs {}).await.unwrap_or_default();
        if let Some(m) = crew.iter().map(|v| &v.member).find(|m| m.id == judge || m.name == judge) {
            return rt::RunPick { agent: some(&m.agent), model: some(&m.model), effort: some(&m.effort) };
        }
    }
    // a harness with its model and effort (`claude/opus/high`, the goal editor's judge), else the harness alone
    let mut parts = judge.splitn(3, '/');
    let (agent, model, effort) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    rt::RunPick { agent: some(agent), model: some(model), effort: some(effort) }
}

/// What a judge is called in what people read: a crew member's name for their id, any other as it's written.
pub(crate) async fn called(ctx: &Ctx, judge: &str) -> String {
    let crew = ctx.run::<wisp_crew_api::commands::List>(&ctx.root_call(), wisp_crew_api::commands::NoArgs {}).await.unwrap_or_default();
    name_in(crew.iter().map(|v| (v.member.id.as_str(), v.member.name.as_str())), judge)
}

fn name_in<'a>(crew: impl Iterator<Item = (&'a str, &'a str)>, judge: &str) -> String {
    crew.filter(|(_, name)| !name.is_empty()).find(|(id, _)| *id == judge).map_or(judge, |(_, name)| name).to_owned()
}

/// The agent named `name` in a task's formula snapshot: `agents` as a list of `{name, …spec}` (the profile it resolved)
/// or a map of name → spec (the formula's own section).
pub(crate) fn formula_agent<'a>(formula: &'a serde_json::Value, name: &str) -> Option<&'a serde_json::Value> {
    match formula.get("agents")? {
        serde_json::Value::Array(a) => a.iter().find(|p| p.get("name").and_then(serde_json::Value::as_str) == Some(name)),
        serde_json::Value::Object(m) => m.get(name),
        _ => None,
    }
    .filter(|p| p.get("harness").and_then(serde_json::Value::as_str).is_some_and(|h| !h.is_empty()))
}

/// The task's scheduled entries (`later.list`), as the goal reads them.
pub(crate) async fn scheduled(ctx: &Ctx, id: &str) -> Vec<Scheduled> {
    let list = ctx
        .run::<wisp_later_api::List>(&ctx.root_call(), wisp_later_api::SessionArgs { session_id: id.to_owned() })
        .await
        .unwrap_or_default();
    list.into_iter().map(|l| Scheduled { id: l.id, by: l.by, remind: l.remind, set_at: l.set_at }).collect()
}

/// A goal state write that was refused: logged, as the turn's other refusals are (the goal carries on).
pub(crate) fn warn_put(id: &str, r: Result<()>) {
    if let Err(err) = r {
        tracing::warn!(task = %id, "goal: {}", err.message);
    }
}

/// A judge's quick run, here or on the sandbox's machine: `machines.route` is typed, the command it carries is
/// named for the peer to run (its args as the JSON the peer reads). Its answer: the text, what it did, its model.
pub(crate) async fn quick(ctx: &Ctx, machine: Option<&str>, a: rt::QuickArgs) -> Result<rt::QuickResult> {
    let Some(machine) = machine else { return ctx.run::<rt::Quick>(&ctx.root_call(), a).await };
    let args = serde_json::to_value(&a).map_err(|e| WireError::internal(e.to_string()))?;
    let r = wisp_machines_api::RouteArgs {
        id: Some(machine.to_owned()),
        cmd: <rt::Quick as Command>::ID.to_owned(),
        args,
        mid: format!("judge-{}", wisp_kernel::ids::uuid7()),
    };
    let out = ctx.run::<wisp_machines_api::Route>(&ctx.root_call(), r).await?;
    let text = out.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
    // a peer's answer in the shape it sends; only its text is sure to be there
    Ok(serde_json::from_value::<rt::QuickResult>(out).unwrap_or(rt::QuickResult {
        text,
        json: None,
        agent: String::new(),
        model: String::new(),
        cost_usd: None,
        activity: Vec::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::name_in;

    #[test]
    fn a_crew_member_who_checks_is_called_by_name() {
        let crew = [("0bd4", "Fixer"), ("064a", "")];
        assert_eq!(name_in(crew.into_iter(), "0bd4"), "Fixer");
        assert_eq!(name_in(crew.into_iter(), "064a"), "064a");
        assert_eq!(name_in(crew.into_iter(), "claude/opus/high"), "claude/opus/high");
    }
}
