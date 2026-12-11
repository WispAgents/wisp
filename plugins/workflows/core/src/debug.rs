//! Reading a run back (ADR-0204), all pure: why a step stands where it does ([`why`]), what it was sent and gave
//! ([`inspect`]), when each step waited and worked ([`timeline`]), what an edited workflow would have done with the
//! outputs a run recorded ([`replay`], [`simulate`]), flow tests ([`run_tests`]), two runs side by side ([`diff`]), a
//! run started again from one step with what came before it kept ([`Run::rerun_from`]), and a run as OpenTelemetry spans
//! ([`otlp`]).
//!
//! size-ok: the six read-backs of one run, each small, with their tests

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map, Value, json};
use wisp_workflows_api::{FlowTest, StepState, WorkflowSpec};

use crate::trace::{self, TraceEntry, TraceKind};
use crate::{NEEDS_FAILED, Node, NodeRun, RUN_STOPPED, Run, STOPPED, expr};

fn state_word(s: StepState) -> &'static str {
    match s {
        StepState::Waiting => "waiting",
        StepState::Running => "running",
        StepState::Done => "done",
        StepState::Failed => "failed",
        StepState::Skipped => "skipped",
    }
}

/// What step `step`'s output schema says of the field `field` a read takes (`.output.<field>`): `None` when it gives it.
/// The usual surprise (ADR-0204, a real run: a fan-out over `find.output.failures` made nothing): a step with no
/// output schema answers in prose, so its output is `{ text }` and no other field is ever there.
pub fn schema_hint(spec: &WorkflowSpec, step: &str, field: &str) -> Option<String> {
    let s = spec.tasks.get(step)?;
    if field == "text" {
        return None;
    }
    match &s.output {
        None => Some(format!(
            "{step} has no output schema, so its output is only its answer's text (.output.text): give {step} an output schema with {field} to read .output.{field}"
        )),
        Some(schema) => {
            let props = schema.get("properties").and_then(Value::as_object)?;
            (!props.contains_key(field))
                .then(|| format!("{step}'s output schema has no {field} (it has {})", props.keys().cloned().collect::<Vec<_>>().join(", ")))
        }
    }
}

/// The steps `step` waits on, all the way up.
fn upstream(spec: &WorkflowSpec, step: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<String> = spec.tasks.get(step).map(|s| s.needs.clone()).unwrap_or_default();
    while let Some(n) = todo.pop() {
        if seen.insert(n.clone()) {
            todo.extend(spec.tasks.get(&n).map(|s| s.needs.clone()).unwrap_or_default());
        }
    }
    seen
}

/// `tasks.<step>.output.<field>` of a path, as `(step, Some(field))` (`(step, None)`: the step's state or whole output).
fn step_path(path: &str) -> Option<(String, Option<String>)> {
    let dotted = path.replace('[', ".").replace(']', "");
    let mut parts = dotted.split('.').filter(|x| !x.is_empty());
    if parts.next() != Some("tasks") {
        return None;
    }
    let step = parts.next()?.to_owned();
    let field = (parts.next() == Some("output")).then(|| parts.next().map(str::to_owned)).flatten();
    Some((step, field))
}

/// What a workflow reads that it can't get, found before it runs (ADR-0204): a step it doesn't wait on (it may not
/// have ended), or a field its output schema doesn't give (no schema: only `.output.text`).
pub fn lint(spec: &WorkflowSpec) -> Vec<String> {
    let mut out = Vec::new();
    for (name, s) in &spec.tasks {
        let up = upstream(spec, name);
        let texts = std::iter::once(("prompt", &s.prompt))
            .chain(s.steps.iter().map(|t| ("steps", t)))
            .chain([("foreach", &s.foreach), ("if", &s.when)]);
        let mut said = BTreeSet::new();
        for (field, text) in texts {
            let es = if field == "foreach" || field == "if" { vec![text.clone()] } else { expr::exprs(text) };
            for e in es.iter().filter(|e| !e.trim().is_empty()) {
                for p in expr::paths(e) {
                    let Some((step, f)) = step_path(&p) else { continue };
                    let line = if !spec.tasks.contains_key(&step) {
                        Some(format!("{name}'s {field} reads tasks.{step}: there is no step {step}"))
                    } else if !up.contains(&step) {
                        Some(format!(
                            "{name}'s {field} reads {step}, but {name} doesn't need it: add {step} to its needs, or it may read nothing"
                        ))
                    } else {
                        f.and_then(|f| schema_hint(spec, &step, &f)).map(|h| format!("{name}'s {field} reads {p}, but {h}"))
                    };
                    if let Some(l) = line.filter(|l| said.insert(l.clone())) {
                        out.push(l);
                    }
                }
            }
        }
    }
    out
}

fn ended(s: StepState) -> bool {
    matches!(s, StepState::Done | StepState::Failed | StepState::Skipped)
}

/// The nodes `target` names: that node, else every node of that step; all of them for `""`.
fn named<'a>(run: &'a Run, target: &str) -> Result<Vec<&'a Node>, String> {
    if target.is_empty() {
        return Ok(run.nodes.iter().collect());
    }
    let exact: Vec<&Node> = run.nodes.iter().filter(|n| n.id == target).collect();
    if !exact.is_empty() {
        return Ok(exact);
    }
    let of: Vec<&Node> = run.nodes.iter().filter(|n| n.step == target).collect();
    if of.is_empty() {
        let all: Vec<&str> = run.nodes.iter().map(|n| n.id.as_str()).collect();
        return Err(format!("no step {target} in this run (its steps: {})", all.join(", ")));
    }
    Ok(of)
}

/// The steps that need `step`, directly or through others.
pub fn downstream(spec: &WorkflowSpec, step: &str) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    let mut grew = true;
    while grew {
        grew = false;
        for (name, s) in &spec.tasks {
            if !out.contains(name) && s.needs.iter().any(|n| n == step || out.contains(n)) {
                out.insert(name.clone());
                grew = true;
            }
        }
    }
    out
}

/// The last trace entry of `kind` for `node`.
fn last_of<'a>(trace: &'a [TraceEntry], node: &str, kind: TraceKind) -> Option<&'a TraceEntry> {
    trace.iter().rev().find(|e| e.node == node && e.kind == kind)
}

/// Why a node that hasn't started waits: its needs, its fan-out, and what the next look would decide.
fn why_waiting(run: &Run, n: &Node, needs: &[&Node], reasons: &mut Vec<String>, reads: &mut Vec<Value>) -> String {
    let open: Vec<String> = needs
        .iter()
        .filter(|m| !ended(run.runs[&m.id].state))
        .map(|m| format!("{} ({})", m.id, state_word(run.runs[&m.id].state)))
        .collect();
    if !open.is_empty() {
        reasons.push(format!("it needs {} to end first", open.join(", ")));
        format!("waits for {}", open.join(", "))
    } else if n.fanout {
        reasons.push(format!("a foreach ({}): one step per item is made once its needs end", n.spec.foreach.trim()));
        "waits to fan out".to_owned()
    } else {
        // what would happen at the next look
        let scope = run.scope(n);
        if !n.spec.when.trim().is_empty() {
            let read = trace::read_of("if", &n.spec.when, &scope);
            let yes = read.get("value").is_some_and(crate::expr::truthy);
            reasons.push(format!("its if ({}) is {} now", n.spec.when.trim(), if yes { "true" } else { "false: it will be skipped" }));
            reads.push(read);
        }
        let limit = run.spec.concurrency as usize;
        let running: Vec<&str> = run.nodes.iter().filter(|m| run.runs[&m.id].state == StepState::Running).map(|m| m.id.as_str()).collect();
        if limit > 0 && running.len() >= limit {
            reasons.push(format!("concurrency {limit}: {} running ({})", running.len(), running.join(", ")));
        }
        if let Some(b) = run.spec.budget.as_ref().and_then(|b| b.get("usd")).and_then(Value::as_f64).filter(|b| run.cost() >= *b) {
            reasons.push(format!("the budget (${b}) is spent (${:.2}): it will be skipped", run.cost()));
        }
        if reasons.is_empty() {
            reasons.push("its needs ended: it starts at the runner's next look".into());
        }
        "ready".to_owned()
    }
}

/// A read that came back empty says why, and what in the workflow would fix it.
fn read_hints(spec: &WorkflowSpec, reads: &[Value], reasons: &mut Vec<String>) {
    for p in reads.iter().flat_map(|r| r.get("paths").and_then(Value::as_array).cloned().unwrap_or_default()) {
        let Some(empty) = p.get("empty").and_then(Value::as_str) else { continue };
        let path = p.get("path").and_then(Value::as_str).unwrap_or_default();
        let line = format!("{path} read nothing: {empty}");
        if !reasons.contains(&line) {
            reasons.push(line);
        }
        if let Some(h) = step_path(path).and_then(|(step, f)| schema_hint(spec, &step, &f?)).filter(|h| !reasons.contains(h)) {
            reasons.push(h);
        }
    }
}

/// A failed step's reasons: its why, what its output schema missed, what it read, its tries.
fn why_failed(n: &Node, r: &NodeRun, trace: &[TraceEntry], reasons: &mut Vec<String>, reads: &mut Vec<Value>) -> String {
    reasons.push(r.why.clone());
    if let Some(f) = last_of(trace, &n.id, TraceKind::Finished)
        && let Some(m) = f.data.get("missing").and_then(Value::as_array).filter(|m| !m.is_empty())
    {
        let list: Vec<String> = m.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        reasons.push(format!("its output schema wanted {} (the step's own answer was fine otherwise)", list.join(", ")));
    }
    if let Some(f) = last_of(trace, &n.id, TraceKind::Failed) {
        reads.extend(f.data.get("reads").and_then(Value::as_array).cloned().unwrap_or_default());
    }
    reasons.push(format!(
        "{} {} of {} allowed{}",
        r.attempts.max(1),
        if r.attempts.max(1) == 1 { "try" } else { "tries" },
        n.spec.retries + 1,
        if n.spec.optional { "; it is optional, so the run goes on" } else { "" }
    ));
    "failed".to_owned()
}

/// Why one node stands where it does, in words, with what it read.
fn why_node(run: &Run, n: &Node, trace: &[TraceEntry]) -> Value {
    let r = &run.runs[&n.id];
    let mut reasons: Vec<String> = Vec::new();
    let mut reads: Vec<Value> = Vec::new();
    let needs: Vec<&Node> = run.nodes.iter().filter(|m| n.spec.needs.contains(&m.step)).collect();
    let summary = match r.state {
        StepState::Waiting => why_waiting(run, n, &needs, &mut reasons, &mut reads),
        StepState::Running => {
            if let Some(h) = last_of(trace, &n.id, TraceKind::Held).filter(|h| h.at >= r.started_at.unwrap_or(0)) {
                reasons.push(format!("its task waits before it starts: {}", h.why));
            }
            reasons.push(format!("try {} of {}", r.attempts, n.spec.retries + 1));
            if let Some(t) = &r.task {
                reasons.push(format!("its task {t} works (wisp_get {t} reads it)"));
            }
            if let Some(m) = n.spec.timeout {
                reasons.push(format!("it fails past {m} min"));
            }
            "works".to_owned()
        }
        StepState::Done => {
            if let Some(src) = last_of(trace, &n.id, TraceKind::Finished).and_then(|f| f.data.get("source")).and_then(Value::as_str) {
                reasons.push(format!("its output came from its {src}"));
            }
            if r.attempts > 1 {
                reasons.push(format!("it took {} tries", r.attempts));
            }
            if r.why.starts_with("kept from") {
                reasons.push(r.why.clone());
            }
            "done".to_owned()
        }
        StepState::Failed => why_failed(n, r, trace, &mut reasons, &mut reads),
        StepState::Skipped => {
            reasons.push(r.why.clone());
            if r.why == NEEDS_FAILED {
                let failed: Vec<String> = needs
                    .iter()
                    .filter(|m| {
                        let x = &run.runs[&m.id];
                        (x.state == StepState::Failed && !m.spec.optional) || (x.state == StepState::Skipped && x.why == NEEDS_FAILED)
                    })
                    .map(|m| format!("{} ({})", m.id, run.runs[&m.id].why))
                    .collect();
                if !failed.is_empty() {
                    reasons.push(format!("because of {}", failed.join(", ")));
                }
            }
            let recorded = last_of(trace, &n.id, TraceKind::Skipped).and_then(|e| e.data.get("reads")).and_then(Value::as_array).cloned();
            match recorded {
                Some(r) => reads.extend(r),
                // no trace (a run from before it): the `if` read again against the outputs the view kept
                None if r.why.starts_with("if: ") => reads.push(trace::read_of("if", &n.spec.when, &run.scope(n))),
                None => {}
            }
            "skipped".to_owned()
        }
    };
    // who reads it, and who it held back
    let after: Vec<String> = run
        .nodes
        .iter()
        .filter(|m| m.spec.needs.contains(&n.step))
        .map(|m| format!("{} ({})", m.id, state_word(run.runs[&m.id].state)))
        .collect();
    read_hints(&run.spec, &reads, &mut reasons);
    let reasons: Vec<String> = reasons.into_iter().filter(|x| !x.is_empty()).collect();
    // the line a reader sees first: its state and the first reason (`fix: skipped: foreach … gave no items`)
    let line = match (r.state, reasons.first()) {
        (StepState::Skipped | StepState::Failed, Some(first)) => format!("{}: {summary}: {first}", n.id),
        _ => format!("{}: {summary}", n.id),
    };
    let mut out = json!({
        "node": n.id, "step": n.step, "state": state_word(r.state), "summary": line, "reasons": reasons, "attempts": r.attempts,
    });
    if let Some(o) = out.as_object_mut() {
        if !reads.is_empty() {
            o.insert("reads".into(), Value::Array(reads));
        }
        if let Some(t) = &r.task {
            o.insert("task".into(), json!(t));
        }
        if !after.is_empty() {
            o.insert("before".into(), json!(after));
        }
    }
    out
}

/// A `why` with what running steps' tasks ask you (`asks`: node id → the question on its task, `runtime.get`'s
/// `ask`). A step whose task waits on an answer (a permission prompt, a question) isn't working: said first, on the
/// step and in the run's summary (a real run: `find` "works" for 6 min, its Bash call waiting on Allow).
pub fn with_asks(why: &mut Value, asks: &BTreeMap<String, String>) {
    if asks.is_empty() {
        return;
    }
    let mut waiting = Vec::new();
    for st in why.get_mut("steps").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(q) = st.get("node").and_then(Value::as_str).and_then(|n| asks.get(n)).cloned() else { continue };
        let node = st.get("node").and_then(Value::as_str).unwrap_or_default().to_owned();
        let line = format!("its task waits on your answer: {} (answer it on the task)", trace::cut_text(&q, 200));
        if let Some(r) = st.get_mut("reasons").and_then(Value::as_array_mut) {
            // it doesn't work while it waits on you
            r.retain(|x| !x.as_str().is_some_and(|x| x.starts_with("its task ") && x.contains(" works (")));
            r.insert(0, json!(line));
        }
        st["summary"] = json!(format!("{node}: waits on you: {}", trace::cut_text(&q, 120)));
        waiting.push(format!("{node} ({})", trace::cut_text(&q, 120)));
    }
    if let (Some(sum), false) = (why.get_mut("summary").and_then(Value::as_array_mut), waiting.is_empty()) {
        sum.insert(0, json!(format!("waiting on you: {}", waiting.join("; "))));
    }
}

/// `workflows.why`: why each node of `target` stands where it does (`""`: the run, with its root causes first).
pub fn why(run: &Run, target: &str, trace: &[TraceEntry]) -> Result<Value, String> {
    let nodes = named(run, target)?;
    let steps: Vec<Value> = nodes.iter().map(|n| why_node(run, n, trace)).collect();
    if !target.is_empty() {
        return Ok(json!({ "steps": steps }));
    }
    // the run: what failed by itself (the root causes), what that held back, what still goes
    let roots: Vec<String> = run
        .nodes
        .iter()
        .filter(|n| {
            let r = &run.runs[&n.id];
            r.state == StepState::Failed && r.why != "stopped" && r.why != STOPPED
        })
        .map(|n| format!("{} failed: {}", n.id, run.runs[&n.id].why))
        .collect();
    let held: Vec<String> = run
        .nodes
        .iter()
        .filter(|n| run.runs[&n.id].state == StepState::Skipped && run.runs[&n.id].why == NEEDS_FAILED)
        .map(|n| n.id.clone())
        .collect();
    let skipped_if: Vec<String> = run
        .nodes
        .iter()
        .filter(|n| run.runs[&n.id].state == StepState::Skipped && run.runs[&n.id].why.starts_with("if: "))
        .map(|n| format!("{} ({})", n.id, run.runs[&n.id].why))
        .collect();
    // skipped for another reason (a foreach given no items): as much a surprise when the run ends done
    let skipped_other: Vec<String> = run
        .nodes
        .iter()
        .filter(|n| {
            let r = &run.runs[&n.id];
            r.state == StepState::Skipped && r.why != NEEDS_FAILED && !r.why.starts_with("if: ") && r.why != STOPPED && r.why != "stopped"
        })
        .map(|n| format!("{} ({})", n.id, run.runs[&n.id].why))
        .collect();
    // a step that started with a read that gave nothing ran on nothing (`report` summarised `[]`)
    let empty_in: Vec<String> = run
        .nodes
        .iter()
        .filter_map(|n| {
            let reads = last_of(trace, &n.id, TraceKind::Started)?.data.get("reads")?.as_array()?.clone();
            let empty: Vec<String> = reads
                .iter()
                .filter(|r| r.get("value").is_some_and(|v| v.is_null() || v == &json!([]) || v == &json!("") || v == &json!({})))
                .filter_map(|r| r.get("expr").and_then(Value::as_str).map(str::to_owned))
                .collect();
            (!empty.is_empty()).then(|| format!("{} read {} as empty", n.id, empty.join(", ")))
        })
        .collect();
    // stopped (by you, or wisp stopping): neither a failure of its own nor done
    let stopped: Vec<String> = run
        .nodes
        .iter()
        .filter(|n| matches!(run.runs[&n.id].why.as_str(), "stopped" | STOPPED | RUN_STOPPED))
        .map(|n| format!("{} ({})", n.id, if run.runs[&n.id].state == StepState::Failed { "cut while it worked" } else { "never ran" }))
        .collect();
    let going: Vec<String> = run
        .nodes
        .iter()
        .filter(|n| matches!(run.runs[&n.id].state, StepState::Running | StepState::Waiting))
        .map(|n| format!("{} ({})", n.id, state_word(run.runs[&n.id].state)))
        .collect();
    let mut summary = Vec::new();
    if !roots.is_empty() {
        summary.push(roots.join("; "));
    }
    if !held.is_empty() {
        summary.push(format!("that held back {}", held.join(", ")));
    }
    if !skipped_if.is_empty() {
        summary.push(format!("skipped by their if: {}", skipped_if.join(", ")));
    }
    if !skipped_other.is_empty() {
        summary.push(format!("skipped: {}", skipped_other.join(", ")));
    }
    if !empty_in.is_empty() {
        summary.push(format!("ran on nothing: {}", empty_in.join("; ")));
    }
    if !stopped.is_empty() {
        let cut = run.nodes.iter().find(|n| run.runs[&n.id].why == STOPPED && run.runs[&n.id].state == StepState::Failed);
        summary.push(match cut {
            Some(c) => format!(
                "wisp stopped while it went (a restart or a quit): {}; workflows edit {{ retry: [{}] }} picks it up where it was",
                stopped.join(", "),
                c.step
            ),
            None => format!("it was stopped: {}", stopped.join(", ")),
        });
    }
    if !going.is_empty() {
        summary.push(format!("still going: {}", going.join(", ")));
    }
    if summary.is_empty() {
        summary.push("every step ended done".into());
    }
    // what the workflow reads that it can't get: often the root of a skip or an empty read
    let warnings = lint(&run.spec);
    Ok(json!({ "summary": summary, "roots": roots, "warnings": warnings, "steps": steps }))
}

/// `workflows.inspect`: each try of each node of `target`: the prompt as sent, what each `${{ }}` read, what it gave and
/// where that came from; and which later steps read it, and what they got.
pub fn inspect(run: &Run, target: &str, trace: &[TraceEntry]) -> Result<Value, String> {
    let nodes = named(run, target)?;
    let mut out = Vec::new();
    for n in nodes {
        let r = &run.runs[&n.id];
        let mut tries: Vec<Value> = Vec::new();
        let mut held: Vec<Value> = Vec::new();
        for e in trace.iter().filter(|e| e.node == n.id) {
            match e.kind {
                TraceKind::Started => {
                    let mut t = e.data.clone();
                    if let Some(o) = t.as_object_mut() {
                        o.insert("startedAt".into(), json!(e.at));
                    }
                    tries.push(t);
                }
                TraceKind::Finished => {
                    let end = json!({ "at": e.at, "why": e.why, "ok": e.data.get("ok"), "output": e.data.get("output"),
                        "source": e.data.get("source"), "cost": e.data.get("cost"), "missing": e.data.get("missing"), "state": e.data.get("state") });
                    match tries.last_mut().and_then(Value::as_object_mut) {
                        Some(t) if !t.contains_key("ended") => {
                            t.insert("ended".into(), end);
                        }
                        _ => tries.push(json!({ "ended": end })),
                    }
                }
                TraceKind::Held => held.push(json!({ "at": e.at, "why": e.why })),
                TraceKind::Skipped | TraceKind::Failed | TraceKind::Stopped | TraceKind::Edited | TraceKind::Fanned => {
                    tries.push(json!({ "event": e.kind, "at": e.at, "why": e.why, "reads": e.data.get("reads") }));
                }
            }
        }
        // the later steps that read this one, and what they got
        let mut readers: Vec<Value> = Vec::new();
        for e in trace.iter().filter(|e| e.kind == TraceKind::Started || e.kind == TraceKind::Skipped) {
            for rd in e.data.get("reads").and_then(Value::as_array).into_iter().flatten() {
                let hits: Vec<&Value> = rd
                    .get("paths")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|p| p.get("step").and_then(Value::as_str) == Some(n.step.as_str()))
                    .collect();
                for p in hits {
                    readers.push(json!({ "node": e.node, "field": rd.get("field"), "expr": rd.get("expr"), "path": p.get("path"),
                        "got": p.get("value"), "empty": p.get("empty") }));
                }
            }
        }
        let mut one = json!({
            "node": n.id, "step": n.step, "state": state_word(r.state), "why": r.why, "task": r.task, "attempts": r.attempts,
            "cost": r.cost, "output": trace::cut(&r.output, trace::PROMPT_CHARS), "tries": tries, "readBy": readers,
        });
        if !held.is_empty()
            && let Some(o) = one.as_object_mut()
        {
            o.insert("held".into(), Value::Array(held));
        }
        if tries.is_empty()
            && let Some(o) = one.as_object_mut()
        {
            o.insert("note".into(), json!("no trace for it: it never started, or the run is older than its trace"));
        }
        out.push(one);
    }
    Ok(json!({ "steps": out }))
}

/// When a step ended. One that never ran (skipped, failed before it started) ended when that was decided: as its last
/// need ended, so the steps after it were ready then (a real run: `report` after a skipped `fix` read as ready at the
/// run's start, waiting 14 s). Not when its trace entry was written: that lags by however long the run loop took to get
/// to it, and a skip written 2 s after its need ended took the critical path through it (`a, b, c`, not `a, c`). A step
/// with no needs (or a trace older than its needs) falls back to its trace entry.
fn never_ran_end(run: &Run, trace: &[TraceEntry], n: &Node, depth: usize) -> Option<i64> {
    let r = &run.runs[&n.id];
    let decided = || trace.iter().rev().find(|e| e.node == n.id && matches!(e.kind, TraceKind::Skipped | TraceKind::Failed)).map(|e| e.at);
    if r.ended_at.is_some() || r.started_at.is_some() {
        return r.ended_at.or_else(decided);
    }
    let decided = decided()?;
    // a workflow is a DAG; the depth only bounds a broken one
    let needs = run
        .nodes
        .iter()
        .filter(|m| depth < run.nodes.len() && n.spec.needs.contains(&m.step))
        .filter_map(|m| never_ran_end(run, trace, m, depth + 1))
        .max();
    Some(needs.map_or(decided, |at| at.min(decided)))
}

/// `workflows.timeline`: when each node became ready (its needs ended), started and ended; how long it waited and
/// worked; the chain of steps that set the run's length (its critical path); the slowest and the costliest.
pub fn timeline(run: &Run, trace: &[TraceEntry], started_at: i64, ended_at: Option<i64>) -> Value {
    let end_of = |n: &Node| never_ran_end(run, trace, n, 0);
    let mut rows: Vec<Value> = Vec::new();
    let now = ended_at.unwrap_or_else(|| run.now.max(started_at));
    for n in &run.nodes {
        let r = &run.runs[&n.id];
        let needs: Vec<&Node> = run.nodes.iter().filter(|m| n.spec.needs.contains(&m.step)).collect();
        let ready = needs.iter().filter_map(|m| end_of(m)).max().unwrap_or(started_at).max(started_at);
        let wait = r.started_at.map(|s| (s - ready).max(0));
        let work = r.started_at.map(|s| (r.ended_at.unwrap_or(now) - s).max(0));
        rows.push(json!({
            "id": n.id, "step": n.step, "phase": n.spec.phase, "state": state_word(r.state), "readyAt": ready,
            "startedAt": r.started_at, "endedAt": r.ended_at, "waitMs": wait, "workMs": work, "cost": r.cost,
            "attempts": r.attempts, "agent": n.spec.agent,
        }));
    }
    // the critical path: from the step that ended last, back through the need that ended last before it
    let mut path: Vec<String> = Vec::new();
    let mut at = run.nodes.iter().filter(|n| end_of(n).is_some()).max_by_key(|n| end_of(n));
    while let Some(n) = at {
        path.push(n.id.clone());
        // on a tie, the need that ran: a step skipped as another ended adds nothing to the path
        at = run
            .nodes
            .iter()
            .filter(|m| n.spec.needs.contains(&m.step) && end_of(m).is_some())
            .max_by_key(|m| (end_of(m), run.runs[&m.id].started_at.is_some()));
    }
    path.reverse();
    for row in &mut rows {
        let on = row.get("id").and_then(Value::as_str).is_some_and(|id| path.iter().any(|p| p == id));
        if let Some(o) = row.as_object_mut() {
            o.insert("critical".into(), json!(on));
        }
    }
    let pick = |key: &str| {
        rows.iter()
            .filter(|r| r.get(key).and_then(Value::as_f64).is_some_and(|x| x > 0.0))
            .max_by(|a, b| a[key].as_f64().unwrap_or(0.0).total_cmp(&b[key].as_f64().unwrap_or(0.0)))
            .and_then(|r| r.get("id").cloned())
    };
    let (slowest, costliest, waited) = (pick("workMs"), pick("cost"), pick("waitMs"));
    let waits: i64 = rows.iter().filter_map(|r| r.get("waitMs").and_then(Value::as_i64)).sum();
    json!({
        "startedAt": started_at, "endedAt": ended_at, "totalMs": now - started_at, "cost": run.cost(),
        "steps": rows, "criticalPath": path, "slowest": slowest, "costliest": costliest, "waitedLongest": waited, "waitMs": waits,
    })
}

/// What a step answers in a simulation: done with an output, or failed with why.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    pub output: Value,
    pub why: String,
}

impl Outcome {
    /// From a test's `outputs` entry: `{ ok: false, why }` (or `{ ok, output }`), else the value is the output.
    pub fn from_value(v: &Value) -> Self {
        if let Some(o) = v.as_object().filter(|o| !o.is_empty() && o.keys().all(|k| matches!(k.as_str(), "ok" | "output" | "why"))) {
            return Self {
                ok: o.get("ok").and_then(Value::as_bool).unwrap_or(true),
                output: o.get("output").cloned().unwrap_or(Value::Null),
                why: o.get("why").and_then(Value::as_str).unwrap_or("it failed").to_owned(),
            };
        }
        Self { ok: true, output: v.clone(), why: String::new() }
    }
}

/// What the runner does with these outcomes, with no agent: each step started is answered by its outcome (by node id,
/// else by step name); one with none counts as done with no output, and is marked `assumed`. Returns the run as it
/// ended and, per node, the prompt it would have been sent.
pub fn simulate(
    spec: WorkflowSpec,
    inputs: &BTreeMap<String, Value>,
    outcomes: &BTreeMap<String, Outcome>,
) -> (Run, BTreeMap<String, String>, BTreeSet<String>) {
    let mut run = Run::new(spec, inputs);
    let mut prompts: BTreeMap<String, String> = BTreeMap::new();
    let mut assumed: BTreeSet<String> = BTreeSet::new();
    let mut now = 1;
    for _ in 0..10_000 {
        let acts = run.next(now);
        let mut any = false;
        for a in acts {
            if let crate::Action::Start { node, prompt, steps } = a {
                any = true;
                let all = std::iter::once(prompt).chain(steps).collect::<Vec<_>>().join("\n\n");
                prompts.insert(node.clone(), all);
                run.started(&node, &format!("sim-{node}"));
                let step = run.nodes.iter().find(|n| n.id == node).map(|n| n.step.clone()).unwrap_or_default();
                now += 1;
                run.now = now;
                if let Some(o) = outcomes.get(&node).or_else(|| outcomes.get(&step)) {
                    run.finished(&node, o.ok, o.output.clone(), &o.why, 0.0);
                } else {
                    assumed.insert(node.clone());
                    if let Some(r) = run.runs.get_mut(&node) {
                        r.state = StepState::Done;
                    }
                    run.note(&node, TraceKind::Finished, "", json!({ "ok": true, "state": "done", "assumed": true }));
                }
                run.ended_at(&node, now);
            }
        }
        if run.over() || !any {
            break;
        }
        now += 1;
    }
    (run, prompts, assumed)
}

/// The outcomes a run recorded: each node that ended done (with its output) or failed by itself. What was skipped,
/// stopped or cut recorded none: a replay that starts it counts it as needing an agent.
pub fn recorded_outcomes(run: &Run) -> BTreeMap<String, Outcome> {
    run.nodes
        .iter()
        .filter_map(|n| {
            let r = &run.runs[&n.id];
            match r.state {
                StepState::Done => Some((n.id.clone(), Outcome { ok: true, output: r.output.clone(), why: String::new() })),
                StepState::Failed if !matches!(r.why.as_str(), "stopped" | STOPPED) => {
                    Some((n.id.clone(), Outcome { ok: false, output: r.output.clone(), why: r.why.clone() }))
                }
                _ => None,
            }
        })
        .collect()
}

/// The prompt each node was last sent, from the trace.
pub fn sent_prompts(trace: &[TraceEntry]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for e in trace.iter().filter(|e| e.kind == TraceKind::Started) {
        let p = e.data.get("prompt").and_then(Value::as_str).unwrap_or_default();
        let steps: Vec<&str> = e.data.get("steps").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        out.insert(e.node.clone(), std::iter::once(p).chain(steps).collect::<Vec<_>>().join("\n\n"));
    }
    out
}

/// The first line two texts differ at, as `line n: "a" → "b"`.
fn first_change(a: &str, b: &str) -> Option<String> {
    if a == b {
        return None;
    }
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    for i in 0..la.len().max(lb.len()) {
        let (x, y) = (la.get(i).copied().unwrap_or(""), lb.get(i).copied().unwrap_or(""));
        if x != y {
            return Some(format!("line {}: {:?} → {:?}", i + 1, trace::cut_text(x, 120), trace::cut_text(y, 120)));
        }
    }
    Some("whitespace only".into())
}

/// `workflows.replay`: the recorded run's outputs through `spec` (the run's own when none), with no agent: per node
/// what it did then and would do now, and whether its prompt changes. A node the replay starts that recorded no
/// outcome would need an agent (`needsAgent`).
pub fn replay(recorded: &Run, trace: &[TraceEntry], spec: Option<WorkflowSpec>) -> Value {
    let spec = spec.unwrap_or_else(|| recorded.spec.clone());
    let given: BTreeMap<String, Value> = recorded.inputs.clone().into_iter().collect();
    let was = sent_prompts(trace);
    // a step whose prompt changes isn't answered by what it recorded: its agent would answer the new prompt (a real
    // replay: `find` given an output schema "failed" on its old prose); dropped until no prompt that changed is answered
    let mut outcomes = recorded_outcomes(recorded);
    let mut stale: BTreeSet<String> = BTreeSet::new();
    let (sim, prompts, assumed) = loop {
        let (sim, prompts, assumed) = simulate(spec.clone(), &given, &outcomes);
        let changed: Vec<String> = prompts
            .iter()
            .filter(|(id, p)| outcomes.contains_key(*id) && was.get(*id).is_some_and(|w| w != *p))
            .map(|(id, _)| id.clone())
            .collect();
        if changed.is_empty() {
            break (sim, prompts, assumed);
        }
        for id in changed {
            outcomes.remove(&id);
            stale.insert(id);
        }
    };
    let mut steps = Vec::new();
    let mut changes = Vec::new();
    for n in &sim.nodes {
        let r = &sim.runs[&n.id];
        let then = recorded.runs.get(&n.id).map_or("not in the run", |x| state_word(x.state));
        let now = state_word(r.state);
        let prompt_change = match (was.get(&n.id), prompts.get(&n.id)) {
            (Some(a), Some(b)) => first_change(a, b),
            _ => None,
        };
        let needs_agent = assumed.contains(&n.id);
        if then != now || prompt_change.is_some() || needs_agent {
            let mut line = format!("{}: {then} → {now}", n.id);
            if !r.why.is_empty() && now != "done" {
                let _ = write!(line, " ({})", r.why);
            }
            if let Some(c) = &prompt_change {
                let _ = write!(line, "; its prompt changes at {c}");
            }
            if stale.contains(&n.id) {
                line.push_str(
                    "; what it recorded answered the old prompt, so this assumes it ends done with no output (a real run asks its agent)",
                );
            } else if needs_agent {
                line.push_str("; it recorded no output, so this assumes it ends done (a real run asks its agent)");
            }
            changes.push(line);
        }
        steps.push(json!({
            "id": n.id, "was": then, "now": now, "why": r.why, "needsAgent": needs_agent, "promptChange": prompt_change,
            "prompt": prompts.get(&n.id),
        }));
    }
    for (id, x) in &recorded.runs {
        if !sim.runs.contains_key(id) {
            changes.push(format!("{id}: {} → not in the workflow now", state_word(x.state)));
        }
    }
    let state = if sim.ok() { "done" } else { "failed" };
    if let Some(first) = sim.nodes.iter().find(|n| stale.contains(&n.id) || assumed.contains(&n.id)) {
        changes.push(format!(
            "what the agents answer now is unknown from {}: workflows rerun from {} runs it for real, keeping what came before",
            first.id, first.step
        ));
    }
    if changes.is_empty() {
        changes.push("nothing changes: every step does what it did".into());
    }
    json!({ "state": state, "changes": changes, "steps": steps })
}

/// `workflows.test`: each flow test of a workflow run with no agent; a test passes when every step it names ended in
/// the state it expects and every prompt it names holds its text.
pub fn run_tests(spec: &WorkflowSpec, tests: &[FlowTest]) -> Value {
    let mut out = Vec::new();
    let mut passed = 0;
    for t in tests {
        let outcomes: BTreeMap<String, Outcome> = t.outputs.iter().map(|(k, v)| (k.clone(), Outcome::from_value(v))).collect();
        let (run, prompts, assumed) = simulate(spec.clone(), &t.inputs, &outcomes);
        let mut failures: Vec<String> = Vec::new();
        for k in t.outputs.keys() {
            if !run.nodes.iter().any(|n| n.id == *k || n.step == *k) && !spec.tasks.contains_key(k) {
                failures.push(format!("outputs.{k}: no such step"));
            }
        }
        for (k, want) in &t.expect {
            let nodes: Vec<&Node> = run.nodes.iter().filter(|n| n.id == *k || n.step == *k).collect();
            if nodes.is_empty() {
                let there: Vec<&str> = run.nodes.iter().filter(|n| k.starts_with(&format!("{}[", n.step))).map(|n| n.id.as_str()).collect();
                failures.push(if there.is_empty() {
                    format!("expect.{k}: no such step (in this run)")
                } else {
                    format!(
                        "expect.{k}: no such run of {} (its runs: {}; they count from 1)",
                        there[0].split('[').next().unwrap_or_default(),
                        there.join(", ")
                    )
                });
                continue;
            }
            for n in nodes {
                let r = &run.runs[&n.id];
                let got = state_word(r.state);
                if got != want.trim() {
                    let why = if r.why.is_empty() { String::new() } else { format!(": {}", r.why) };
                    failures.push(format!("{}: expected {want}, got {got}{why}", n.id));
                }
            }
        }
        for (k, text) in &t.prompts {
            let hit: Vec<(&String, &String)> = prompts.iter().filter(|(id, _)| *id == k || id.starts_with(&format!("{k}["))).collect();
            if hit.is_empty() {
                failures.push(format!("prompts.{k}: it never started"));
            }
            for (id, p) in hit {
                if !p.contains(text.as_str()) {
                    failures.push(format!("{id}'s prompt lacks {text:?} (it was {:?})", trace::cut_text(p, 200)));
                }
            }
        }
        let ok = failures.is_empty();
        if ok {
            passed += 1;
        }
        let path: Vec<String> = run.nodes.iter().map(|n| format!("{} {}", n.id, state_word(run.runs[&n.id].state))).collect();
        out.push(json!({ "name": t.name, "ok": ok, "failures": failures, "path": path, "assumed": assumed }));
    }
    json!({ "passed": passed, "failed": tests.len() - passed, "tests": out, "warnings": lint(spec) })
}

/// What changed between two workflows, field by field.
fn spec_diff(sa: &WorkflowSpec, sb: &WorkflowSpec) -> Vec<String> {
    let mut spec_changes: Vec<String> = Vec::new();
    for name in sa.tasks.keys().chain(sb.tasks.keys()).collect::<BTreeSet<_>>() {
        match (sa.tasks.get(name), sb.tasks.get(name)) {
            (Some(_), None) => spec_changes.push(format!("{name}: removed")),
            (None, Some(_)) => spec_changes.push(format!("{name}: added")),
            (Some(x), Some(y)) if x != y => {
                let (vx, vy) = (serde_json::to_value(x).unwrap_or_default(), serde_json::to_value(y).unwrap_or_default());
                let empty = Map::new();
                let (ox, oy) = (vx.as_object().unwrap_or(&empty), vy.as_object().unwrap_or(&empty));
                for k in ox.keys().chain(oy.keys()).collect::<BTreeSet<_>>() {
                    let (p, q) = (ox.get(k).unwrap_or(&Value::Null), oy.get(k).unwrap_or(&Value::Null));
                    if p != q {
                        let show = |v: &Value| if v.is_null() { "none".to_owned() } else { trace::cut_text(&v.to_string(), 80) };
                        let words = match (p.as_str(), q.as_str()) {
                            (Some(p), Some(q)) if p.contains('\n') || q.contains('\n') => first_change(p, q).unwrap_or_default(),
                            _ => format!("{} → {}", show(p), show(q)),
                        };
                        spec_changes.push(format!("{name}.{k}: {words}"));
                    }
                }
            }
            _ => {}
        }
    }
    for (k, p, q) in [
        ("concurrency", json!(sa.concurrency), json!(sb.concurrency)),
        ("budget", json!(sa.budget), json!(sb.budget)),
        ("project", json!(sa.project), json!(sb.project)),
    ] {
        if p != q {
            spec_changes.push(format!("{k}: {p} → {q}"));
        }
    }
    spec_changes
}

/// The steps that fanned out differently in `a` and `b`, a line each; the node ids they cover.
fn fan_diff(a: &Run, b: &Run, lines: &mut Vec<String>, steps: &mut Vec<Value>) -> BTreeSet<String> {
    // a step that fanned out differently (no items in one, two runs in the other) is one line, not a node "not in it"
    // per side (a real diff: `fix: skipped → not in it`, `fix[1]: not in it → done`)
    let nodes_of = |r: &Run, step: &str| -> Vec<String> {
        r.nodes
            .iter()
            .filter(|n| n.step == step && !(n.fanout && r.nodes.iter().any(|m| m.step == step && !m.fanout)))
            .map(|n| n.id.clone())
            .collect()
    };
    let mut fanned: BTreeSet<String> = BTreeSet::new();
    for step in a.spec.tasks.keys().filter(|k| b.spec.tasks.contains_key(*k)) {
        let (na, nb) = (nodes_of(a, step), nodes_of(b, step));
        if na == nb {
            continue;
        }
        let say = |r: &Run, ns: &[String]| match ns {
            [one] if r.runs[one].state == StepState::Skipped => format!("skipped ({})", r.runs[one].why),
            _ => {
                let each: Vec<String> = ns.iter().map(|id| format!("{id} {}", state_word(r.runs[id].state))).collect();
                format!("{} run{} ({})", ns.len(), if ns.len() == 1 { "" } else { "s" }, each.join(", "))
            }
        };
        lines.push(format!("{step}: {} → {}", say(a, &na), say(b, &nb)));
        steps.push(json!({ "id": step, "a": say(a, &na), "b": say(b, &nb), "changes": ["fanned out differently"] }));
        fanned.extend(na.into_iter().chain(nb));
    }
    fanned
}

/// What a run is for a diff: its workflow, inputs, steps and trace.
#[derive(Debug)]
pub struct Side<'a> {
    pub id: &'a str,
    pub run: &'a Run,
    pub trace: &'a [TraceEntry],
}

/// `workflows.diff`: two runs side by side: what changed in the workflow, its inputs, and each step (state, agent,
/// tries, cost, its prompt's first change, its output).
#[allow(clippy::many_single_char_names)] // a and b are the two runs, as the command names them
pub fn diff(a: &Side<'_>, b: &Side<'_>) -> Value {
    let (sa, sb) = (&a.run.spec, &b.run.spec);
    let spec_changes = spec_diff(sa, sb);
    let mut input_changes = Vec::new();
    for k in a.run.inputs.keys().chain(b.run.inputs.keys()).collect::<BTreeSet<_>>() {
        let (p, q) = (a.run.inputs.get(k).unwrap_or(&Value::Null), b.run.inputs.get(k).unwrap_or(&Value::Null));
        if p != q {
            input_changes.push(format!("{k}: {p} → {q}"));
        }
    }
    let (pa, pb) = (sent_prompts(a.trace), sent_prompts(b.trace));
    let ids: BTreeSet<&String> = a.run.runs.keys().chain(b.run.runs.keys()).collect();
    let mut steps = Vec::new();
    let mut lines = Vec::new();
    let fanned = fan_diff(a.run, b.run, &mut lines, &mut steps);
    let empty = NodeRun::default();
    for id in ids.into_iter().filter(|id| !fanned.contains(*id)) {
        let (x, y) = (a.run.runs.get(id), b.run.runs.get(id));
        let (rx, ry) = (x.unwrap_or(&empty), y.unwrap_or(&empty));
        let mut what: Vec<String> = Vec::new();
        let word = |r: Option<&NodeRun>| r.map_or("not in it", |r| state_word(r.state));
        if word(x) != word(y) {
            let why = if ry.why.is_empty() { String::new() } else { format!(" ({})", ry.why) };
            what.push(format!("{} → {}{why}", word(x), word(y)));
        }
        let agent = |run: &Run| run.nodes.iter().find(|n| n.id == *id).map(|n| n.spec.agent.clone()).unwrap_or_default();
        let (ga, gb) = (agent(a.run), agent(b.run));
        if ga != gb {
            what.push(format!("agent {ga} → {gb}"));
        }
        if rx.attempts != ry.attempts {
            what.push(format!("tries {} → {}", rx.attempts, ry.attempts));
        }
        if (rx.cost - ry.cost).abs() > 0.005 {
            what.push(format!("cost ${:.2} → ${:.2}", rx.cost, ry.cost));
        }
        if let (Some(p), Some(q)) = (pa.get(id), pb.get(id))
            && let Some(c) = first_change(p, q)
        {
            what.push(format!("prompt changes at {c}"));
        }
        if rx.output != ry.output && x.is_some() && y.is_some() {
            what.push(format!(
                "output {} → {}",
                trace::cut_text(&rx.output.to_string(), 100),
                trace::cut_text(&ry.output.to_string(), 100)
            ));
        }
        if !what.is_empty() {
            lines.push(format!("{id}: {}", what.join("; ")));
        }
        steps.push(json!({ "id": id, "a": word(x), "b": word(y), "changes": what }));
    }
    let mut summary = Vec::new();
    if !spec_changes.is_empty() {
        summary.push(format!("the workflow changed ({})", spec_changes.len()));
    }
    if !input_changes.is_empty() {
        summary.push(format!("inputs changed: {}", input_changes.join(", ")));
    }
    if lines.is_empty() && summary.is_empty() {
        summary.push("the two runs did the same".into());
    }
    json!({ "a": a.id, "b": b.id, "summary": summary, "workflow": spec_changes, "inputs": input_changes, "stepChanges": lines, "steps": steps })
}

impl Run {
    /// A new run of `spec` that starts again from step `from`: every node before it (not `from`, nor a step that needs
    /// it) that ended done in `recorded` stays done with its output, so only `from` and what follows run (with the
    /// outputs before them as they were). Its `why` says where it was kept from.
    pub fn rerun_from(recorded: &Run, recorded_id: &str, from: &str, spec: WorkflowSpec) -> Result<Self, String> {
        if !spec.tasks.contains_key(from) {
            let all: Vec<&String> = spec.tasks.keys().collect();
            return Err(format!(
                "no step {from} in the workflow (its steps: {})",
                all.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        let again = downstream(&spec, from);
        let kept: Vec<Value> = recorded
            .nodes
            .iter()
            .filter(|n| n.step != from && !again.contains(&n.step) && spec.tasks.contains_key(&n.step))
            .filter_map(|n| {
                let r = &recorded.runs[&n.id];
                (r.state == StepState::Done).then(|| {
                    json!({ "id": n.id, "step": n.step, "matrix": n.matrix, "state": "done", "task": r.task, "attempts": r.attempts,
                        "out": r.output, "why": format!("kept from run {recorded_id}"), "cost": 0.0, "startedAt": r.started_at, "endedAt": r.ended_at })
                })
            })
            .collect();
        let given: BTreeMap<String, Value> = recorded.inputs.clone().into_iter().collect();
        let mut run = Self::restore(spec, &given, &kept);
        let names: Vec<String> = kept.iter().filter_map(|k| k.get("id").and_then(Value::as_str).map(str::to_owned)).collect();
        run.note("", TraceKind::Edited, &format!("rerun of {recorded_id} from {from}"), json!({ "kept": names, "from": from }));
        Ok(run)
    }
}

/// A stable 64-bit hash (FNV-1a) for span ids.
fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn ns(ms: i64) -> String {
    (i128::from(ms) * 1_000_000).to_string()
}

fn attr(k: &str, v: &Value) -> Value {
    let value = match v {
        Value::Bool(b) => json!({ "boolValue": b }),
        Value::Number(n) if n.is_i64() => json!({ "intValue": n.to_string() }),
        Value::Number(n) => json!({ "doubleValue": n.as_f64() }),
        Value::String(s) => json!({ "stringValue": s }),
        other => json!({ "stringValue": other.to_string() }),
    };
    json!({ "key": k, "value": value })
}

/// `workflows.export --format otlp`: the run as OpenTelemetry spans (OTLP/JSON, what a collector's `/v1/traces`
/// takes): one span for the run, one per step under it, each trace entry as an event of its step's span.
pub fn otlp(id: &str, name: &str, run: &Run, trace: &[TraceEntry], started_at: i64, ended_at: Option<i64>) -> Value {
    let trace_id = format!("{:016x}{:016x}", fnv(id), fnv(&format!("{id}/wisp")));
    let root = format!("{:016x}", fnv(&format!("{id}/run")));
    let end = ended_at.unwrap_or_else(|| run.now.max(started_at));
    let ok_word = |ok: bool| json!({ "code": if ok { 1 } else { 2 } });
    let mut spans = vec![json!({
        "traceId": trace_id, "spanId": root, "name": format!("workflow {name}"), "kind": 1,
        "startTimeUnixNano": ns(started_at), "endTimeUnixNano": ns(end),
        "attributes": [attr("wisp.run", &json!(id)), attr("wisp.workflow", &json!(name)), attr("wisp.cost_usd", &json!(run.cost()))],
        "status": ok_word(run.ok()),
    })];
    for n in &run.nodes {
        let r = &run.runs[&n.id];
        let Some(start) = r.started_at else { continue };
        let events: Vec<Value> = trace
            .iter()
            .filter(|e| e.node == n.id)
            .map(|e| {
                json!({ "timeUnixNano": ns(e.at), "name": serde_json::to_value(e.kind).unwrap_or_default(),
                    "attributes": [attr("why", &json!(e.why))] })
            })
            .collect();
        let mut attrs = vec![
            attr("wisp.step", &json!(n.step)),
            attr("wisp.state", &json!(state_word(r.state))),
            attr("wisp.attempts", &json!(r.attempts)),
            attr("wisp.cost_usd", &json!(r.cost)),
        ];
        if !n.spec.agent.is_empty() {
            attrs.push(attr("wisp.agent", &json!(n.spec.agent)));
        }
        if let Some(t) = &r.task {
            attrs.push(attr("wisp.task", &json!(t)));
        }
        if !r.why.is_empty() {
            attrs.push(attr("wisp.why", &json!(r.why)));
        }
        spans.push(json!({
            "traceId": trace_id, "spanId": format!("{:016x}", fnv(&format!("{id}/{}", n.id))), "parentSpanId": root,
            "name": n.id, "kind": 1, "startTimeUnixNano": ns(start), "endTimeUnixNano": ns(r.ended_at.unwrap_or(end)),
            "attributes": attrs, "events": events, "status": ok_word(r.state != StepState::Failed),
        }));
    }
    json!({ "resourceSpans": [{
        "resource": { "attributes": [attr("service.name", &json!("wisp"))] },
        "scopeSpans": [{ "scope": { "name": "wisp.workflows" }, "spans": spans }],
    }] })
}

/// Whether a skip's reason is one a stop made (no decision of the workflow's).
pub fn stopped_skip(why: &str) -> bool {
    why == RUN_STOPPED || why == STOPPED
}

#[cfg(test)]
#[path = "debug_tests.rs"]
mod tests;
