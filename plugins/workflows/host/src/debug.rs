//! Debugging a run (ADR-0202): its trace kept in `workflows_trace` as it goes (one row per decision, on the run's own
//! topic), and the read-backs: `why`, `inspect`, `timeline`, `replay`, `test`, `diff`, `export`, `rerun`. A run is read
//! where it is: going here (a copy from its driver), ended here (kept to start again), or from its view on its task.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::oneshot;
use wisp_kernel::{Call, Ctx, Result, WireError};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as r;
use wisp_store::{Col, Cond, EntityDef, Query, Row, Store};
use wisp_workflows_api::{DiffArgs, ExportArgs, ReplayArgs, RerunArgs, RunArgs, Started, StepArgs, TestArgs, WorkflowSpec};
use wisp_workflows_core::debug as d;
use wisp_workflows_core::{Run, TraceEntry};

use crate::run::{Ctl, RunCtx, State};

/// A run's trace is kept this long (ms): 30 days.
const KEEP_MS: i64 = 30 * 24 * 3_600_000;

pub(crate) const MIGRATION: &str = "CREATE TABLE workflows_trace (
       id INTEGER PRIMARY KEY, run TEXT NOT NULL, seq INTEGER NOT NULL, at INTEGER NOT NULL, node TEXT NOT NULL,
       kind TEXT NOT NULL, why TEXT NOT NULL, body TEXT NOT NULL) STRICT;
     CREATE UNIQUE INDEX workflows_trace_seq ON workflows_trace (run, seq);
     CREATE INDEX workflows_trace_at ON workflows_trace (at);";

/// Each run's trace on a topic of its own: a client that opens a run's inspector follows it live, and nothing else
/// syncs it.
fn topics(r: &Row) -> Vec<String> {
    vec![trace_topic(r.get("run").and_then(Value::as_str).unwrap_or_default())]
}

/// Run `id`'s trace topic: `plugin:wisp.workflows:trace.<id>` (a topic's name is lowercase letters, digits, `.`, `_`
/// and `-`).
pub(crate) fn trace_topic(id: &str) -> String {
    let name: String =
        id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("plugin:wisp.workflows:trace.{}", if name.is_empty() { "-" } else { &name })
}

pub(crate) const TRACE: EntityDef = EntityDef {
    kind: "workflows_trace",
    table: "workflows_trace",
    key: "id",
    columns: &[
        ("id", Col::Int),
        ("run", Col::Text),
        ("seq", Col::Int),
        ("at", Col::Int),
        ("node", Col::Text),
        ("kind", Col::Text),
        ("why", Col::Text),
        ("body", Col::Text),
    ],
    json_columns: &["body"],
    parent: Some("run"),
    seq: Some("seq"),
    topics,
};

#[allow(clippy::needless_pass_by_value)] // for map_err
fn store_err(e: wisp_store::StoreError) -> WireError {
    WireError::internal(format!("store: {e}"))
}

/// Keeps what the run decided since the last flush (one write per look, only when there's something).
pub(crate) async fn flush(ctx: &Ctx, rc: &mut RunCtx, run: &mut Run) {
    let entries = run.take_trace();
    if entries.is_empty() {
        return;
    }
    let Ok(store) = ctx.service::<Store>() else { return };
    let rows: Vec<Row> = entries
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            let mut r = Row::new();
            r.insert("run".into(), json!(rc.id));
            r.insert("seq".into(), json!(rc.trace_seq + i64::try_from(i).unwrap_or(0)));
            r.insert("at".into(), json!(e.at));
            r.insert("node".into(), json!(e.node));
            r.insert("kind".into(), serde_json::to_value(e.kind).unwrap_or_default());
            r.insert("why".into(), json!(e.why));
            r.insert("body".into(), e.data);
            r
        })
        .collect();
    let n = i64::try_from(rows.len()).unwrap_or(0);
    match store.write(move |w| w.append(TRACE.kind, rows).map(drop)).await {
        Ok(()) => rc.trace_seq += n,
        Err(e) => tracing::warn!(error = %e, run = rc.id, "workflows: keeping the run's trace"),
    }
}

/// The trace of run `id` as kept, oldest first.
pub(crate) async fn read_trace(store: &Store, id: &str) -> Result<Vec<TraceEntry>> {
    let id = id.to_owned();
    let rows = store.read_async(move |r| r.query(TRACE.kind, &Query::new().eq("run", id.as_str()).asc("seq"))).await.map_err(store_err)?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            Some(TraceEntry {
                at: r.get("at").and_then(Value::as_i64).unwrap_or(0),
                node: text("node"),
                kind: serde_json::from_value(r.get("kind")?.clone()).ok()?,
                why: text("why"),
                data: r.get("body").cloned().unwrap_or(Value::Null),
            })
        })
        .collect())
}

/// The next seq of run `id`'s trace (a run picked back up after wisp stopped).
pub(crate) async fn next_seq(ctx: &Ctx, id: &str) -> i64 {
    let Ok(store) = ctx.service::<Store>() else { return 0 };
    let id = id.to_owned();
    store
        .read_async(move |r| r.query(TRACE.kind, &Query::new().eq("run", id.as_str()).desc("seq").limit(1)))
        .await
        .ok()
        .and_then(|rows| rows.first().and_then(|r| r.get("seq").and_then(Value::as_i64)))
        .map_or(0, |s| s + 1)
}

/// At start: traces older than [`KEEP_MS`] go, a few hundred rows a write.
pub(crate) async fn prune(ctx: &Ctx) {
    let (Ok(store), Ok(clock)) = (ctx.service::<Store>(), ctx.clock()) else { return };
    let cutoff = clock.now_ms() - KEEP_MS;
    for _ in 0..100 {
        let old = store
            .read_async(move |r| r.query(TRACE.kind, &Query::new().select(&["id"]).cond("at", Cond::Lt(json!(cutoff))).limit(500)))
            .await
            .unwrap_or_default();
        if old.is_empty() {
            return;
        }
        let ids: Vec<i64> = old.iter().filter_map(|r| r.get("id").and_then(Value::as_i64)).collect();
        if let Err(e) = store
            .write(move |w| {
                for id in ids {
                    w.del(TRACE.kind, id)?;
                }
                Ok(())
            })
            .await
        {
            tracing::warn!(error = %e, "workflows: dropping old traces");
            return;
        }
    }
}

/// A run read back: its view, the run as it stands, and its trace.
pub(crate) struct Loaded {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) state: String,
    pub(crate) view: Value,
    pub(crate) run: Run,
    pub(crate) trace: Vec<TraceEntry>,
    pub(crate) started_at: i64,
    pub(crate) ended_at: Option<i64>,
}

/// Run `id` wherever it is: going here (its driver sends a copy), ended here, or as its task's view keeps it.
pub(crate) async fn load(ctx: &Ctx, call: &Call, st: &State, id: &str) -> Result<Loaded> {
    let store = ctx.service::<Store>()?;
    let Some(view) = crate::run::full_view(ctx, call, st, id).await? else {
        return Err(WireError::unavailable(format!("workflow run {id} is starting: ask again in a moment")));
    };
    let mut live: Option<Run> = None;
    if let Some((_, ctl)) = st.live_run(id) {
        let (tx, rx) = oneshot::channel();
        if ctl.send(Ctl::Peek(tx)).is_ok() {
            live = rx.await.ok();
        }
    }
    let mut trace = read_trace(&store, id).await?;
    let run = if let Some(mut r) = live.or_else(|| st.ended_copy(id)) {
        // what it decided since its last flush
        trace.extend(r.take_trace());
        r
    } else {
        let spec: WorkflowSpec = serde_json::from_value(view.get("now").or_else(|| view.get("spec")).cloned().unwrap_or_default())
            .map_err(|e| WireError::internal(format!("run {id}'s view has no workflow: {e}")))?;
        let inputs: BTreeMap<String, Value> = serde_json::from_value(view.get("inputs").cloned().unwrap_or_default()).unwrap_or_default();
        let steps = view.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut r = Run::from_view(spec, &inputs, &steps);
        r.now = view.get("endedAt").and_then(Value::as_i64).or_else(|| ctx.clock().ok().map(|c| c.now_ms())).unwrap_or(0);
        r
    };
    let text = |k: &str| view.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    Ok(Loaded {
        id: id.to_owned(),
        name: text("workflow"),
        state: text("state"),
        started_at: view.get("startedAt").and_then(Value::as_i64).unwrap_or(0),
        ended_at: view.get("endedAt").and_then(Value::as_i64),
        view,
        run,
        trace,
    })
}

/// The head every read-back starts with: which run, of what, where it stands.
fn head(l: &Loaded, body: Value) -> Value {
    let mut out = json!({ "id": l.id, "workflow": l.name, "state": l.state });
    if let (Some(o), Value::Object(b)) = (out.as_object_mut(), body) {
        o.extend(b);
    }
    out
}

fn bad(why: String) -> WireError {
    WireError::invalid(why)
}

pub(crate) async fn why(ctx: &Ctx, call: &Call, st: &State, a: StepArgs) -> Result<Value> {
    let l = load(ctx, call, st, &a.id).await?;
    let mut body = d::why(&l.run, a.step.as_deref().unwrap_or(""), &l.trace).map_err(bad)?;
    d::with_asks(&mut body, &asks(ctx, call, &l.run).await);
    Ok(head(&l, body))
}

/// What each running step's task asks you now (a permission prompt, a question), by node.
async fn asks(ctx: &Ctx, call: &Call, run: &Run) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for n in &run.nodes {
        let x = &run.runs[&n.id];
        let (wisp_workflows_api::StepState::Running, Some(task)) = (x.state, &x.task) else { continue };
        let Ok(t) = ctx.run::<r::Get>(call, r::IdArgs { id: SessionId(task.clone()) }).await else { continue };
        if let Some(q) = t.ext.get("wisp.runtime").and_then(|v| v.get("ask")).and_then(|a| a.get("question")).and_then(Value::as_str) {
            out.insert(n.id.clone(), q.to_owned());
        }
    }
    out
}

pub(crate) async fn inspect(ctx: &Ctx, call: &Call, st: &State, a: StepArgs) -> Result<Value> {
    let l = load(ctx, call, st, &a.id).await?;
    let body = d::inspect(&l.run, a.step.as_deref().unwrap_or(""), &l.trace).map_err(bad)?;
    Ok(head(&l, body))
}

pub(crate) async fn timeline(ctx: &Ctx, call: &Call, st: &State, id: &str) -> Result<Value> {
    let l = load(ctx, call, st, id).await?;
    Ok(head(&l, d::timeline(&l.run, &l.trace, l.started_at, l.ended_at)))
}

/// The workflow a replay or a test reads: written now, else a saved one by name.
async fn spec_named(ctx: &Ctx, spec: Option<WorkflowSpec>, name: &str) -> Result<Option<WorkflowSpec>> {
    if let Some(s) = spec {
        let problems = wisp_workflows_core::check(&s);
        if !problems.is_empty() {
            return Err(bad(format!("the workflow doesn't check: {}", problems.join("; "))));
        }
        return Ok(Some(s));
    }
    if name.trim().is_empty() {
        return Ok(None);
    }
    let store = ctx.service::<Store>()?;
    let all = crate::runnable(&store).await?;
    all.into_iter()
        .find(|w| w.name == name)
        .map(|w| Some(w.spec))
        .ok_or_else(|| WireError::not_found(format!("no workflow named {name} (wisp workflows list lists them)")))
}

pub(crate) async fn replay(ctx: &Ctx, call: &Call, st: &State, a: ReplayArgs) -> Result<Value> {
    let l = load(ctx, call, st, &a.id).await?;
    let spec = spec_named(ctx, a.spec, a.name.as_deref().unwrap_or("")).await?;
    Ok(head(&l, d::replay(&l.run, &l.trace, spec)))
}

pub(crate) async fn test(ctx: &Ctx, a: TestArgs) -> Result<Value> {
    let Some(spec) = spec_named(ctx, a.spec, &a.name).await? else {
        return Err(bad("name a saved workflow or pass spec".into()));
    };
    let tests: Vec<_> = spec.tests.iter().cloned().chain(a.tests).collect();
    if tests.is_empty() {
        return Err(bad(
            "it has no tests: add tests: [{ name, outputs: { <step>: <its output> }, expect: { <step>: done | skipped | failed } }] to it, or pass tests"
                .into(),
        ));
    }
    Ok(d::run_tests(&spec, &tests))
}

pub(crate) async fn diff(ctx: &Ctx, call: &Call, st: &State, a: DiffArgs) -> Result<Value> {
    let (x, y) = (load(ctx, call, st, &a.a).await?, load(ctx, call, st, &a.b).await?);
    Ok(d::diff(&d::Side { id: &x.id, run: &x.run, trace: &x.trace }, &d::Side { id: &y.id, run: &y.run, trace: &y.trace }))
}

pub(crate) async fn export(ctx: &Ctx, call: &Call, st: &State, a: ExportArgs) -> Result<Value> {
    let l = load(ctx, call, st, &a.id).await?;
    match a.format.as_deref().unwrap_or("json") {
        "json" => Ok(json!({
            "format": "wisp.workflows.run", "version": 1, "id": l.id, "workflow": l.name, "state": l.state,
            "view": l.view, "trace": l.trace,
        })),
        "otlp" => Ok(d::otlp(&l.id, &l.name, &l.run, &l.trace, l.started_at, l.ended_at)),
        other => Err(bad(format!("format {other} isn't one (json or otlp)"))),
    }
}

pub(crate) async fn rerun(ctx: &Ctx, call: &Call, st: &Arc<State>, a: RerunArgs) -> Result<Started> {
    let l = load(ctx, call, st, &a.id).await?;
    if l.state == "running" {
        return Err(bad(format!("run {} still goes: stop it first (wisp workflows stop {}), or retry a step in it", a.id, a.id)));
    }
    let spec = a.spec.unwrap_or_else(|| l.run.spec.clone());
    let seeded = Run::rerun_from(&l.run, &a.id, &a.from, spec.clone()).map_err(bad)?;
    let kept = seeded.runs.values().filter(|r| r.why.starts_with("kept from")).count();
    let agent = call.caller().session.is_some();
    let text = |k: &str| l.view.get(k).and_then(Value::as_str).map(str::to_owned).filter(|s| !s.is_empty());
    let args = RunArgs {
        name: l.name.clone(),
        spec: Some(spec),
        inputs: l.run.inputs.clone().into_iter().collect(),
        project: if agent { None } else { text("project") },
        pause: a.pause,
        triggered_by: None,
        ..RunArgs::default()
    };
    let mut started = crate::run::start_with(ctx, call, st, args, Some((seeded, format!("rerun of {} from {}", a.id, a.from)))).await?;
    started.said = format!("{} It reruns {} from {}: {kept} steps before it keep their outputs.", started.said, a.id, a.from);
    Ok(started)
}
