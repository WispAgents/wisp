//! wisp-workflows-core: the workflow runner's decisions, without IO (ADR-0028).
//!
//! - [`check`]: names that don't exist, cycles, bad expressions.
//! - [`expand`]: a matrix step becomes one node per combination (`audit[agent=codex]`).
//! - [`Run::next`]: what starts now (needs met, `if` true, under the concurrency and the budget), what is
//!   skipped, and whether the run is over. The host makes the tasks and reports how each ended.
//! - [`output_of`]: a step's result from its answer: an `output` block's value, else the hero's status
//!   with the answer's stats and text.
//!
//! size-ok: one runner's decisions with their tests (the scheduler, checks, expansion and outputs)

/// The expressions live in the api crate (pure), so other plugins evaluate `if:` the same way (ADR-0043).
pub use wisp_workflows_api::expr;

/// Reading a run back: why a step stands where it does, its timeline, a replay, a diff, an export (ADR-0202).
pub mod debug;
/// Changing a run while it goes: skip, retry, add, change, limits (ADR-0121).
mod edit;
/// A run's trace: every decision, with what it read (ADR-0202).
pub mod trace;

pub use trace::{TraceEntry, TraceKind};

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use wisp_workflows_api::{StepSpec, StepState, WorkflowSpec};

/// Why a step was skipped when one it needs failed (it carries down the chain; a retry opens it again).
pub const NEEDS_FAILED: &str = "a task it needs failed";
/// Why a step that hadn't started was left out when you stopped its run (a retry of a step it needs starts it again).
pub const RUN_STOPPED: &str = "the run was stopped";
/// Why a step was cut when wisp stopped in the middle of its run (the host's restart says so on the view).
pub const STOPPED: &str = "wisp stopped";
/// Why a step the budget left out was skipped (its start: the amount follows).
const BUDGET_SPENT: &str = "the run's budget";

/// One task to run: a step, or one combination of its matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// `audit` or `audit[agent=codex]`
    pub id: String,
    /// the step it comes from
    pub step: String,
    pub matrix: Map<String, Value>,
    pub spec: StepSpec,
    /// a `foreach` step not made yet: once its needs end, it becomes one node per item
    pub fanout: bool,
}

/// At most this many runs from one `foreach` (the rest are left out, and the step says so).
pub const MAX_FOREACH: usize = 64;

/// What's wrong with a workflow, one line each.
pub fn check(w: &WorkflowSpec) -> Vec<String> {
    let mut out = Vec::new();
    if w.tasks.is_empty() {
        out.push("a workflow needs tasks".to_owned());
    }
    for (name, s) in &w.tasks {
        out.extend(step_problems(w, name, s));
        let mut texts: Vec<String> = vec![s.when.clone(), s.foreach.clone()];
        // the fields a step runs with read expressions too (`agent: ${{ matrix.a }}` passed and started tasks on
        // "no harness ${{ matrix.a }}"; workflows QA 2026-12-01)
        // (`title` and `project` too: left as typed; workflows QA round 14)
        for f in [&s.agent, &s.model, &s.effort, &s.mode, &s.on, &s.title, &s.project] {
            texts.extend(expr::exprs(f));
        }
        texts.extend(expr::exprs(&s.prompt));
        texts.extend(s.steps.iter().flat_map(|x| expr::exprs(x)));
        for e in texts.iter().filter(|e| !e.trim().is_empty()) {
            if let Err(why) = expr::eval(e, &json!({})) {
                out.push(format!("tasks.{name}: {why}"));
            }
            for p in expr::paths(e) {
                // (`inputs.ids[0]` as `inputs.ids.0`: it was refused as naming no input; workflows QA round 20)
                let dotted = p.replace('[', ".").replace(']', "");
                let mut parts = dotted.split('.');
                match (parts.next(), parts.next()) {
                    (Some("tasks"), Some(t)) if !w.tasks.contains_key(t) => out.push(format!("tasks.{name}: `{p}` names no task")),
                    (Some("tasks"), Some(t)) if !s.needs.iter().any(|n| n == t) && !depends(w, name, t) => {
                        out.push(format!("tasks.{name}: reads tasks.{t} but doesn't need it (add needs: [{t}])"));
                    }
                    // what a step gives is its output, state and task (`tasks.a.outputs.n`, `tasks.a.result` passed and read
                    // nothing; workflows QA round 9)
                    (Some("tasks"), Some(t))
                        if !matches!(
                            p.split('.').nth(2).map(|x| x.split('[').next().unwrap_or(x)),
                            None | Some("output" | "state" | "task")
                        ) =>
                    {
                        out.push(format!(
                            "tasks.{name}: `{p}` reads nothing: a step gives tasks.{t}.output (.output.<field>), .state and .task"
                        ));
                    }
                    // a field its output schema doesn't declare reads nothing (`output.cuont` for `count`; workflows QA
                    // round 8): only for a schema that lists its properties, and never `text`
                    (Some("tasks"), Some(t)) if undeclared(w, t, &p).is_some() => {
                        out.push(format!("tasks.{name}: `{p}`: {}", undeclared(w, t, &p).unwrap_or_default()));
                    }
                    // a trigger's event has on, key, at, summary, subject and payload (the event's own data):
                    // `inputs.event.issue.number` read nothing (workflows QA round 23)
                    (Some("inputs"), Some("event"))
                        if !w.inputs.contains_key("event")
                            && parts
                                .clone()
                                .next()
                                .is_some_and(|x| !matches!(x, "on" | "key" | "at" | "summary" | "subject" | "payload")) =>
                    {
                        out.push(format!("tasks.{name}: `{p}`: a trigger's event gives on, key, at, summary, subject and payload (its data: inputs.event.payload…)"));
                    }
                    // `inputs.event`: what a trigger's run is given, declared or not (it had to be `inputs: { event: {} }`,
                    // which no doc said; workflows QA 2026-12-01)
                    (Some("inputs"), Some(i)) if !w.inputs.contains_key(i) && i != "event" => {
                        out.push(format!("tasks.{name}: `{p}` names no input"));
                    }
                    (Some("matrix"), Some(m)) if !s.matrix.contains_key(m) => out.push(format!("tasks.{name}: `{p}` isn't in its matrix")),
                    (Some("tasks" | "inputs" | "matrix"), _) => {}
                    (Some("item" | "index"), _) if !s.foreach.trim().is_empty() => {}
                    (Some("item" | "index"), _) => out.push(format!("tasks.{name}: `{p}` is a foreach step's (add foreach:)")),
                    _ => out.push(format!("tasks.{name}: `{p}` reads nothing (tasks., inputs., matrix., or item in a foreach)")),
                }
            }
        }
    }
    out.extend(workflow_problems(w));
    if let Some(cycle) = cycle(w) {
        out.push(format!("these tasks need each other: {}", cycle.join(" → ")));
    }
    out
}

/// A value as JSON, cut to 120 characters (the `text` an answer carries left out: it's the words, not the fields).
fn short_json(v: &Value) -> String {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("text");
    }
    let t = v.to_string();
    if t.chars().count() > 120 { format!("{}…", t.chars().take(119).collect::<String>()) } else { t }
}

/// The output schema keywords wisp checks (and the ones that only describe).
const CHECKED: [&str; 11] =
    ["type", "properties", "required", "items", "enum", "minimum", "maximum", "description", "title", "default", "anyOf"];

/// What's wrong with a step's `output` schema: a required field it doesn't list (no answer could pass), a type that
/// isn't one (`int` checked nothing; workflows QA round 9).
fn schema_problems(name: &str, schema: Option<&Value>) -> Vec<String> {
    const TYPES: [&str; 7] = ["string", "number", "integer", "boolean", "array", "object", "null"];
    const WORDS: [&str; 6] = ["type", "properties", "required", "items", "enum", "anyOf"];
    let Some(schema) = schema.filter(|s| !s.is_null()) else { return Vec::new() };
    // a JSON Schema, not a shorthand (`{ verdict: string }`, `string` were sent as one and never checked; workflows
    // QA round 12)
    if !schema.as_object().is_some_and(|o| o.keys().any(|k| WORDS.contains(&k.as_str()))) {
        return vec![format!(
            "tasks.{name}.output: {schema} isn't a JSON Schema: write {{ type: object, required: [verdict], properties: {{ verdict: {{ type: string }} }} }}"
        )];
    }
    let mut out = Vec::new();
    let props = schema.get("properties").and_then(Value::as_object);
    if let Some(props) = props {
        for r in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !props.contains_key(r) {
                out.push(format!("tasks.{name}.output: requires {r}, which its properties don't list"));
            }
        }
    }
    // keywords wisp checks; any other is said rather than ignored (`require:`, `pattern`, `minItems` passed and checked
    // nothing; workflows QA round 16)
    let mut walk: Vec<(String, &Value)> = vec![(String::new(), schema)];
    while let Some((at, v)) = walk.pop() {
        let Some(o) = v.as_object() else { continue };
        for k in o.keys().filter(|k| !CHECKED.contains(&k.as_str())) {
            out.push(format!("tasks.{name}.output{at}: {k} isn't something wisp checks ({})", CHECKED[..7].join(", ")));
        }
        for (pk, pv) in o.get("properties").and_then(Value::as_object).into_iter().flatten() {
            walk.push((format!("{at}.{pk}"), pv));
        }
        if let Some(i) = o.get("items") {
            walk.push((format!("{at}[]"), i));
        }
    }
    let mut types: Vec<(String, &Value)> = vec![(String::new(), schema)];
    for (k, p) in props.into_iter().flatten() {
        types.push((format!(".{k}"), p));
        if let Some(i) = p.get("items") {
            types.push((format!(".{k}[]"), i));
        }
    }
    for (at, v) in types {
        if let Some(t) = v.get("type").and_then(Value::as_str).filter(|t| !TYPES.contains(t)) {
            out.push(format!("tasks.{name}.output{at}: type {t} isn't one ({})", TYPES.join(", ")));
        }
    }
    out
}

/// A project given as a relative path (`./x`, `../x`, `svc/api`): a project is a name or a whole path (`svc/api` passed
/// and every run failed "isn't a full path"; workflows QA round 20).
fn relative_path(p: &str) -> bool {
    let p = p.trim();
    !p.is_empty()
        && !p.contains("${{")
        && !p.starts_with('/')
        && !p.starts_with('~')
        && !p.get(1..3).is_some_and(|d| d == ":\\" || d == ":/")
        && (p.starts_with("./") || p.starts_with("../") || p == "." || p == ".." || p.contains('/') || p.contains('\\'))
}

/// Whether `text` opens a `${{` it doesn't close.
fn unclosed(text: &str) -> bool {
    let mut rest = text;
    while let Some(i) = rest.find("${{") {
        let after = &rest[i + 3..];
        let Some(j) = after.find("}}") else { return true };
        rest = &after[j + 2..];
    }
    false
}

/// Why path `p` (`tasks.<t>.output.<field>…`) reads a field step `t`'s output schema doesn't declare, if it does.
fn undeclared(w: &WorkflowSpec, t: &str, p: &str) -> Option<String> {
    // (`output[0]` is `output.0`: the bracket form skipped every check below; workflows QA round 19)
    let dotted = p.replace('[', ".").replace(']', "");
    let mut parts = dotted.split('.').filter(|x| !x.is_empty()).skip(2);
    if parts.next() != Some("output") {
        return None;
    }
    let raw = parts.next()?;
    let field = raw.split('[').next()?;
    let step = w.tasks.get(t)?;
    // a matrix or foreach step's output is the list of its runs: a field of it reads nothing (`output.text` read empty;
    // workflows QA round 14), an index reads one run
    if !step.matrix.is_empty() || !step.foreach.trim().is_empty() {
        let index = field.is_empty() || field.bytes().all(|b| b.is_ascii_digit());
        // one run of it gives .matrix (its item), .state and .output (`output[0].item.path` read nothing; workflows QA
        // round 18)
        if index
            && let Some(next) =
                parts.next().map(|x| x.split('[').next().unwrap_or(x)).filter(|x| !matches!(*x, "matrix" | "state" | "output"))
        {
            return Some(format!("one run of {t} gives .matrix (its item: .matrix.item), .state and .output, not .{next}"));
        }
        return (!index).then(|| {
            format!("{t} runs once per {} and its output is the list of those runs: read tasks.{t}.output (all of them) or tasks.{t}.output[0].output.{field}", if step.matrix.is_empty() { "item" } else { "combination" })
        });
    }
    let props = step.output.as_ref()?.get("properties")?.as_object()?;
    if field != "text" && !props.contains_key(field) {
        let known: Vec<&str> = props.keys().map(String::as_str).collect();
        return Some(format!("{t}'s output has no {field} (its schema says {})", known.join(", ")));
    }
    // deeper: a nested object's declared fields (`output.meta.langg` read nothing; workflows QA round 15)
    let mut at = props.get(field)?;
    let mut path = field.to_owned();
    for part in parts.map(|x| x.split('[').next().unwrap_or(x)).filter(|x| !x.is_empty() && !x.bytes().all(|b| b.is_ascii_digit())) {
        let inner =
            at.get("properties").and_then(Value::as_object).or_else(|| at.pointer("/items/properties").and_then(Value::as_object))?;
        if !inner.contains_key(part) {
            let known: Vec<&str> = inner.keys().map(String::as_str).collect();
            return Some(format!("{t}'s output.{path} has no {part} (its schema says {})", known.join(", ")));
        }
        path = format!("{path}.{part}");
        at = &inner[part];
    }
    None
}

/// What's wrong with one step by itself: its name, prompt, needs, mode, effort, folder, output schema and expressions.
fn step_problems(w: &WorkflowSpec, name: &str, s: &StepSpec) -> Vec<String> {
    let mut out = Vec::new();
    // a step's name is read in `${{ tasks.<name>… }}`: a dot splits it (`lint.js` could be declared and never read;
    // workflows QA round 23)
    if name.contains('.') || name.contains('[') {
        out.push(format!(
            "tasks.{name}: a step's name can't hold . or [ (it's read as tasks.<name>.output): try {}",
            name.replace(['.', '['], "-")
        ));
    }
    if s.prompt.trim().is_empty() {
        out.push(format!("tasks.{name}: needs a prompt"));
    }
    for n in &s.needs {
        if !w.tasks.contains_key(n) {
            out.push(format!("tasks.{name}.needs: no task named {n}"));
        }
        if n == name {
            out.push(format!("tasks.{name}.needs: a task can't need itself"));
        }
    }
    // what fails only when the step starts, said here (workflows QA round 4: `mode: yolo`, `project: ../repo2`)
    if !s.mode.is_empty() && !s.mode.contains("${{") && !matches!(s.mode.as_str(), "plan" | "edits" | "auto") {
        out.push(format!("tasks.{name}.mode: {} isn't one (plan, edits or auto)", s.mode));
    }
    // an effort a harness takes (`effort: ultra` reached its argv; workflows QA round 17)
    if !s.effort.is_empty()
        && !s.effort.contains("${{")
        && !matches!(s.effort.as_str(), "minimal" | "low" | "medium" | "high" | "xhigh" | "max")
    {
        out.push(format!("tasks.{name}.effort: {} isn't one (minimal, low, medium, high, xhigh, max)", s.effort));
    }
    if relative_path(&s.project) {
        out.push(format!("tasks.{name}.project: {} is relative: name a project, or its whole path", s.project));
    }
    out.extend(schema_problems(name, s.output.as_ref()));
    // a prompt that names a file (`@prompts/review.md`) was sent as those words; `${file(…)}` reads it (workflows
    // QA round 21)
    if s.prompt.trim().starts_with('@') && !s.prompt.trim().contains(char::is_whitespace) {
        let path = s.prompt.trim().trim_start_matches('@');
        out.push(format!(
            "tasks.{name}.prompt: {} is sent as those words; to send the file, write prompt: \"${{file(\"{path}\")}}\"",
            s.prompt.trim()
        ));
    }
    // a `${{` with no `}}` passed and failed the run at start (workflows QA round 12)
    for (field, text) in [("prompt", &s.prompt), ("if", &s.when), ("foreach", &s.foreach), ("agent", &s.agent), ("model", &s.model)] {
        if unclosed(text) {
            out.push(format!("tasks.{name}.{field}: a ${{{{ without its }}}}"));
        }
    }
    if !s.foreach.trim().is_empty() && !s.matrix.is_empty() {
        out.push(format!("tasks.{name}: foreach or matrix, not both"));
    }
    out
}

/// What's wrong with the workflow itself, beside its steps: `on:`, input declarations, budget, its folder.
fn workflow_problems(w: &WorkflowSpec) -> Vec<String> {
    let mut out = Vec::new();
    // `on:` starts nothing yet (README "Not yet"): said, with what does (`on: { schedule }` passed and never ran;
    // workflows QA rounds 1, 12)
    if let Some(on) = w.on.as_ref().filter(|o| !o.is_null()) {
        out.push(format!(
            "on: {on}: a workflow doesn't start itself yet; a trigger starts it (triggers: {{ nightly: {{ on: schedule, cron: \"every day at 9\", workflow: <this workflow> }} }})"
        ));
    }
    // an input declaration agrees with itself: a `choice` lists its options, a default is one of them and of its type
    // (`default: qa` outside `options`, `type: number, default: "three"` went in; workflows QA round 15)
    for (k, v) in &w.inputs {
        // the words a declaration uses that wisp doesn't read, typos too (they made it a default; workflows QA round 20)
        if let Some(o) = v.as_object() {
            let declared = is_declaration(o);
            for word in o.keys().filter(|w| !INPUT_WORDS.contains(&w.as_str())) {
                let near = INPUT_WORDS.iter().find(|x| near_word(word, x));
                if declared || near.is_some() {
                    let hint = near.map_or_else(|| format!(" (it reads {})", INPUT_WORDS.join(", ")), |n| format!(" (did you mean {n}?)"));
                    out.push(format!("inputs.{k}: {word} isn't something wisp reads{hint}"));
                }
            }
        }
        // `pr: number` is a default of the text "number", not a type (workflows QA round 17)
        if let Some(t) = v.as_str().filter(|t| matches!(*t, "string" | "number" | "integer" | "boolean" | "array" | "object" | "choice")) {
            out.push(format!("inputs.{k}: {t} would be its default text; for a type, write {k}: {{ type: {t} }}"));
        }
        let Some(o) = v.as_object().filter(|o| is_declaration(o)) else { continue };
        let ty = o.get("type").and_then(Value::as_str);
        // a type wisp reads (`type: list`, `type: int` checked nothing; workflows QA round 16)
        if let Some(t) = ty.filter(|t| !matches!(*t, "string" | "number" | "integer" | "boolean" | "choice" | "array" | "object")) {
            out.push(format!("inputs.{k}: type {t} isn't one (string, number, integer, boolean, choice, array, object)"));
        }
        let options = o.get("options").or_else(|| o.get("enum")).and_then(Value::as_array);
        if ty == Some("choice") && options.is_none_or(Vec::is_empty) {
            out.push(format!("inputs.{k}: a choice lists its options (options: [a, b])"));
        }
        if let Some(d) = o.get("default").filter(|d| !d.is_null()) {
            if options.is_some_and(|opts| !opts.contains(d)) {
                out.push(format!("inputs.{k}: its default {d} isn't one of its options"));
            }
            let fits = match ty {
                Some("number" | "integer") => d.is_number(),
                Some("boolean") => d.is_boolean(),
                Some("string") => d.is_string(),
                _ => true,
            };
            if !fits {
                out.push(format!("inputs.{k}: its default {d} isn't a {}", ty.unwrap_or_default()));
            }
        }
    }
    // a budget is `{ usd: <number> }` (`budget: 5`, `{ dollars: 5 }`, `{ usd: "5" }` meant none; workflows QA round 8)
    if let Some(b) = w.budget.as_ref().filter(|b| !b.is_null()) {
        let usd = b.get("usd").and_then(Value::as_f64);
        let only = b.as_object().is_some_and(|o| o.keys().all(|k| k == "usd"));
        if usd.is_none() || !only {
            out.push(format!("budget: {b} isn't one: write {{ usd: <dollars> }}"));
        }
    }
    // the workflow's own folder too (`project: ./sub` passed and failed at start; workflows QA round 6)
    if relative_path(&w.project) {
        out.push(format!("project: {} is relative: name a project, or its whole path", w.project));
    }
    out
}

/// Whether `a` (transitively) needs `b`.
fn depends(w: &WorkflowSpec, a: &str, b: &str) -> bool {
    let mut stack = vec![a.to_owned()];
    let mut seen = Vec::new();
    while let Some(x) = stack.pop() {
        if seen.contains(&x) {
            continue;
        }
        if let Some(s) = w.tasks.get(&x) {
            for n in &s.needs {
                if n == b {
                    return true;
                }
                stack.push(n.clone());
            }
        }
        seen.push(x);
    }
    false
}

/// How many steps deep `name` is (0: it needs none); a cycle (refused by `check`) stops at the task count.
pub fn depth(w: &WorkflowSpec, name: &str, seen: usize) -> usize {
    if seen > w.tasks.len() {
        return seen;
    }
    w.tasks.get(name).map_or(0, |s| s.needs.iter().map(|n| 1 + depth(w, n, seen + 1)).max().unwrap_or(0))
}

fn cycle(w: &WorkflowSpec) -> Option<Vec<String>> {
    w.tasks.keys().find(|k| depends(w, k, k)).map(|k| {
        let mut path = vec![k.clone()];
        let mut cur = k.clone();
        for _ in 0..w.tasks.len() {
            let Some(next) = w.tasks.get(&cur).and_then(|s| s.needs.iter().find(|n| depends(w, n, k) || *n == k)).cloned() else { break };
            path.push(next.clone());
            if next == *k {
                break;
            }
            cur = next;
        }
        path
    })
}

/// Every node: a step, or one per combination of its matrix (keys in order).
pub fn expand(w: &WorkflowSpec) -> Vec<Node> {
    let mut out = Vec::new();
    // in the order they can run: a step after every step it needs (then by name), so the view reads top to bottom
    let mut order: Vec<(&String, &StepSpec)> = w.tasks.iter().collect();
    order.sort_by_key(|(name, _)| (depth(w, name, 0), (*name).clone()));
    for (name, s) in order {
        let mut combos: Vec<Map<String, Value>> = vec![Map::new()];
        // `exclude:` lists combinations left out, as a CI matrix's (it was read as a third dimension and the excluded run
        // still happened; workflows QA round 15)
        let exclude: Vec<Map<String, Value>> =
            s.matrix.get("exclude").into_iter().flatten().filter_map(|e| e.as_object().cloned()).collect();
        for (k, vals) in s.matrix.iter().filter(|(k, _)| *k != "exclude") {
            combos = combos
                .into_iter()
                .flat_map(|c| {
                    vals.iter().map(move |v| {
                        let mut c = c.clone();
                        c.insert(k.clone(), v.clone());
                        c
                    })
                })
                .collect();
        }
        combos.retain(|c| !exclude.iter().any(|e| e.iter().all(|(k, v)| c.get(k) == Some(v))));
        for m in combos {
            let id = if m.is_empty() {
                name.clone()
            } else {
                format!(
                    "{name}[{}]",
                    m.iter()
                        .map(|(k, v)| format!("{k}={}", v.as_str().map_or_else(|| v.to_string(), str::to_owned)))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            };
            let mut spec = s.clone();
            // a matrix key that is a spec field sets it (`agent: [claude, codex]`)
            for (k, v) in &m {
                if let Some(t) = v.as_str() {
                    match k.as_str() {
                        "agent" => t.clone_into(&mut spec.agent),
                        "model" => t.clone_into(&mut spec.model),
                        "effort" => t.clone_into(&mut spec.effort),
                        "mode" => t.clone_into(&mut spec.mode),
                        "on" => t.clone_into(&mut spec.on),
                        _ => {}
                    }
                }
            }
            let fanout = !spec.foreach.trim().is_empty();
            out.push(Node { id, step: name.clone(), matrix: m, spec, fanout });
        }
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeRun {
    pub state: StepState,
    pub task: Option<String>,
    pub attempts: u32,
    pub output: Value,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub why: String,
    pub cost: f64,
}

/// What the host does next.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// make the task: its args (prompt and steps filled in)
    Start { node: String, prompt: String, steps: Vec<String> },
    /// stop its task: it ran past its timeout
    Stop { node: String, task: String },
}

/// A run of a workflow: each node's state.
#[derive(Debug, Clone)]
pub struct Run {
    pub spec: WorkflowSpec,
    pub inputs: Map<String, Value>,
    pub nodes: Vec<Node>,
    pub runs: BTreeMap<String, NodeRun>,
    /// what the runner decided, in order, not kept yet by the host (it takes them with [`Run::take_trace`])
    pub trace: Vec<TraceEntry>,
    /// the time of the last look (ms): what a step's end is recorded at
    pub now: i64,
}

impl Run {
    pub fn new(spec: WorkflowSpec, given: &BTreeMap<String, Value>) -> Self {
        let mut inputs: Map<String, Value> = spec.inputs.iter().map(|(k, v)| (k.clone(), input_default(v))).collect();
        for (k, v) in given {
            // a list input typed `a,b` is that list (only JSON was taken; workflows QA round 16)
            let list = spec.inputs.get(k).and_then(input_type).is_some_and(|t| t == "array");
            // and a declared boolean or number given as text is that value (MCP's `"false"` stayed text; workflows QA
            // round 17); a list from a file's lines too
            let ty = spec.inputs.get(k).and_then(input_type);
            // (JSON text for a list or object is its JSON, as the CLI reads it: MCP's `"[3,4]"` reached the agent as
            // `["[3","4]"]`; workflows QA round 21)
            let json_text =
                v.as_str().map(str::trim).filter(|t| (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('{') && t.ends_with('}')));
            let parsed = json_text.and_then(|t| serde_json::from_str::<Value>(t).ok()).filter(|_| matches!(ty, Some("array" | "object")));
            let v = match v.as_str() {
                _ if parsed.is_some() => parsed.clone().unwrap_or_default(),
                Some(t) if list => json!(t.split([',', '\n']).map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>()),
                Some("true") if ty == Some("boolean") => json!(true),
                Some("false") if ty == Some("boolean") => json!(false),
                // a whole number stays whole (`pr=1234` reached the prompt as `1234.0`; workflows QA round 18)
                Some(t) if matches!(ty, Some("number" | "integer")) => t
                    .trim()
                    .parse::<i64>()
                    .map(|n| json!(n))
                    .or_else(|_| t.trim().parse::<f64>().map(|n| json!(n)))
                    .unwrap_or_else(|_| v.clone()),
                _ => v.clone(),
            };
            inputs.insert(k.clone(), v);
        }
        let nodes = expand(&spec);
        let runs = nodes.iter().map(|n| (n.id.clone(), NodeRun::default())).collect();
        Self { spec, inputs, nodes, runs, trace: Vec::new(), now: 0 }
    }

    /// Records an entry of the run's trace (ADR-0202).
    pub fn note(&mut self, node: &str, kind: TraceKind, why: &str, data: Value) {
        self.trace.push(TraceEntry { at: self.now, node: node.to_owned(), kind, why: why.to_owned(), data });
    }

    /// The entries recorded since the last take, for the host to keep.
    pub fn take_trace(&mut self) -> Vec<TraceEntry> {
        std::mem::take(&mut self.trace)
    }

    /// A run as its view kept it (`report` rows, each with its whole `output` as `out`), to pick back up after wisp
    /// stopped in the middle of it: what ended stays ended, with its output for the steps after it to read, and the
    /// steps the stop cut (failed or skipped "wisp stopped") wait to start again. A `foreach` step's items come back as
    /// they were made. Before, a cut run could only start over (workflows QA 2026-12-01).
    pub fn restore(spec: WorkflowSpec, given: &BTreeMap<String, Value>, steps: &[Value]) -> Self {
        Self::rebuild(spec, given, steps, false)
    }

    /// A run as its view shows it, every step as it stood (one working or cut included): what `why`, `timeline` and
    /// `replay` read for a run that isn't going here (ADR-0202).
    pub fn from_view(spec: WorkflowSpec, given: &BTreeMap<String, Value>, steps: &[Value]) -> Self {
        Self::rebuild(spec, given, steps, true)
    }

    fn rebuild(spec: WorkflowSpec, given: &BTreeMap<String, Value>, steps: &[Value], all: bool) -> Self {
        let mut run = Self::new(spec, given);
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let mut fanned: Vec<String> = Vec::new();
        for s in steps {
            let id = text(s, "id");
            if !run.runs.contains_key(&id) {
                // an item of a foreach step: made as fan_out made it, before its step's placeholder
                let Some(at) = run.nodes.iter().position(|n| n.fanout && n.step == text(s, "step")) else { continue };
                let base = run.nodes[at].clone();
                let matrix = s.get("matrix").and_then(Value::as_object).cloned().unwrap_or_default();
                run.nodes.insert(at, Node { id: id.clone(), step: base.step.clone(), matrix, spec: base.spec, fanout: false });
                run.runs.insert(id.clone(), NodeRun::default());
                if !fanned.contains(&base.id) {
                    fanned.push(base.id);
                }
            }
            let cut = text(s, "why") == STOPPED;
            let Some(r) = run.runs.get_mut(&id) else { continue };
            let state: StepState = serde_json::from_value(s.get("state").cloned().unwrap_or_default()).unwrap_or_default();
            if !all && (cut || state == StepState::Running) {
                continue;
            }
            r.state = state;
            r.task = s.get("task").and_then(Value::as_str).map(str::to_owned);
            r.attempts = s.get("attempts").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
            r.output = s.get("out").cloned().unwrap_or_default();
            r.why = text(s, "why");
            r.cost = s.get("cost").and_then(Value::as_f64).unwrap_or(0.0);
            r.started_at = s.get("startedAt").and_then(Value::as_i64);
            r.ended_at = s.get("endedAt").and_then(Value::as_i64);
        }
        run.nodes.retain(|n| !fanned.contains(&n.id));
        run.runs.retain(|id, _| !fanned.contains(id));
        run
    }

    /// What expressions read: `tasks.<step>` (a matrix step's output is the list of its runs'),
    /// `inputs`, and the node's own `matrix`.
    pub fn scope(&self, node: &Node) -> Value {
        let mut tasks = Map::new();
        for step in self.spec.tasks.keys() {
            let mine: Vec<(&Node, &NodeRun)> =
                self.nodes.iter().filter(|n| &n.step == step).filter_map(|n| self.runs.get(&n.id).map(|r| (n, r))).collect();
            let state_of = |r: &NodeRun| serde_json::to_value(r.state).unwrap_or_default();
            let v = if mine.len() == 1
                && mine[0].0.matrix.is_empty()
                && self.spec.tasks.get(step).is_none_or(|s| s.foreach.trim().is_empty())
            {
                json!({ "state": state_of(mine[0].1), "output": mine[0].1.output, "task": mine[0].1.task })
            } else {
                let all_done = mine.iter().all(|(_, r)| r.state == StepState::Done);
                // a foreach given no items made no runs: its output is no runs, `[]` (it gave one fake skipped run;
                // workflows QA round 15)
                let runs: Vec<Value> = mine
                    .iter()
                    .filter(|(n, _)| !n.fanout)
                    .map(|(n, r)| json!({ "matrix": n.matrix, "state": state_of(r), "output": r.output }))
                    .collect();
                // all skipped (a foreach given no items, an `if` false) is skipped, not failed: a read of it, and an
                // `if` on its state, said failed (ADR-0202, a real run)
                let all_skipped = !mine.is_empty() && mine.iter().all(|(_, r)| r.state == StepState::Skipped);
                let state = if all_done {
                    "done"
                } else if all_skipped {
                    "skipped"
                } else {
                    "failed"
                };
                json!({ "state": state, "output": runs })
            };
            tasks.insert(step.clone(), v);
        }
        let item = node.matrix.get("item").cloned().unwrap_or(Value::Null);
        let index = node.matrix.get("index").cloned().unwrap_or(Value::Null);
        json!({ "tasks": tasks, "inputs": self.inputs, "matrix": node.matrix, "item": item, "index": index })
    }

    /// Whether node `m` keeps the steps that need it from running: it failed (and has to succeed), or it was skipped
    /// because one it needs failed (a failure carries down the chain; a step you skip doesn't).
    fn blocks(&self, m: &Node) -> bool {
        let r = &self.runs[&m.id];
        (r.state == StepState::Failed && !m.spec.optional) || (r.state == StepState::Skipped && r.why == NEEDS_FAILED)
    }

    fn ended(s: StepState) -> bool {
        matches!(s, StepState::Done | StepState::Failed | StepState::Skipped)
    }

    pub fn over(&self) -> bool {
        self.runs.values().all(|r| Self::ended(r.state))
    }

    /// done: every step that had to succeed did (a required one the budget left out didn't: the run said done and
    /// `--wait` exited 0; workflows QA 2026-12-01).
    pub fn ok(&self) -> bool {
        self.nodes.iter().all(|n| {
            self.runs.get(&n.id).is_some_and(|r| {
                n.spec.optional
                    || (r.state != StepState::Failed
                        && !(r.state == StepState::Skipped && (r.why.starts_with(BUDGET_SPENT) || r.why == RUN_STOPPED)))
            })
        })
    }

    /// What the run left out without failing, one line per step: a `foreach` past [`MAX_FOREACH`] items (it ran 64 of
    /// 70 and ended done, the rest said only on one item's `why`; workflows QA round 5).
    pub fn left_out(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in &self.nodes {
            let Some(why) = self.runs.get(&n.id).map(|r| r.why.as_str()).filter(|w| w.contains("items left out")) else { continue };
            let line = format!("{}: {why}", n.step);
            if !out.contains(&line) {
                out.push(line);
            }
        }
        out
    }

    pub fn cost(&self) -> f64 {
        self.runs.values().map(|r| r.cost).sum()
    }

    fn budget(&self) -> Option<f64> {
        self.spec.budget.as_ref().and_then(|b| b.get("usd")).and_then(Value::as_f64)
    }

    /// What to start or stop now (`now` in ms, for timeouts). Nodes whose `if` is false, whose needs
    /// failed or that the budget leaves out are marked skipped here.
    pub fn next(&mut self, now: i64) -> Vec<Action> {
        self.now = self.now.max(now);
        let mut out = Vec::new();
        for n in &self.nodes {
            let r = &self.runs[&n.id];
            if let (StepState::Running, Some(at), Some(min), Some(task)) = (r.state, r.started_at, n.spec.timeout, r.task.clone())
                && now - at > i64::try_from(min).unwrap_or(i64::MAX).saturating_mul(60_000)
            {
                out.push(Action::Stop { node: n.id.clone(), task });
            }
        }
        let limit = if self.spec.concurrency == 0 { usize::MAX } else { self.spec.concurrency as usize };
        loop {
            let mut changed = self.fan_out();
            for i in 0..self.nodes.len() {
                let n = self.nodes[i].clone();
                if self.runs[&n.id].state != StepState::Waiting {
                    continue;
                }
                // a foreach not made yet: fan_out makes it once it may start; only its skip is decided here
                let fanout_ready =
                    n.fanout && self.nodes.iter().filter(|m| n.spec.needs.contains(&m.step)).all(|m| Self::ended(self.runs[&m.id].state));
                if n.fanout && !fanout_ready {
                    continue;
                }
                let needs: Vec<&NodeRun> =
                    self.nodes.iter().filter(|m| n.spec.needs.contains(&m.step)).map(|m| &self.runs[&m.id]).collect();
                if !needs.iter().all(|r| Self::ended(r.state)) {
                    continue;
                }
                let scope = self.scope(&n);
                let skip = self.skip_reason(&n, &scope);
                if let Some((why, data)) = skip {
                    let Some(r) = self.runs.get_mut(&n.id) else { continue };
                    r.state = StepState::Skipped;
                    r.why.clone_from(&why);
                    self.note(&n.id, TraceKind::Skipped, &why, data);
                    changed = true;
                    continue;
                }
                if n.fanout {
                    continue;
                }
                let running = self.runs.values().filter(|r| r.state == StepState::Running).count();
                if running >= limit {
                    continue;
                }
                match (
                    expr::interpolate(&n.spec.prompt, &scope),
                    n.spec.steps.iter().map(|s| expr::interpolate(s, &scope)).collect::<Result<Vec<_>, _>>(),
                ) {
                    (Ok(prompt), Ok(steps)) => {
                        if let Err(e) = self.fill_fields(i, &scope) {
                            let Some(r) = self.runs.get_mut(&n.id) else { continue };
                            r.state = StepState::Failed;
                            r.why.clone_from(&e);
                            self.note(&n.id, TraceKind::Failed, &e, json!({ "reads": step_reads(&n.spec, &scope) }));
                            changed = true;
                            continue;
                        }
                        // the output is asked for on the turn it's read from, the last (`steps:` asked it on the first and
                        // judged the last; workflows QA round 17)
                        let (prompt, steps) = match steps.split_last() {
                            Some((last, before)) => {
                                let mut all = before.to_vec();
                                all.push(with_output_ask(last.clone(), n.spec.output.as_ref()));
                                (prompt, all)
                            }
                            None => (with_output_ask(prompt, n.spec.output.as_ref()), steps),
                        };
                        // a retry is told what went wrong (it got the same prompt; workflows QA round 7)
                        let why = &self.runs[&n.id].why;
                        let prompt =
                            if why.starts_with("try ") { format!("{prompt}\n\n(Your last try didn't do: {why}.)") } else { prompt };
                        let Some(r) = self.runs.get_mut(&n.id) else { continue };
                        r.state = StepState::Running;
                        r.attempts += 1;
                        r.started_at = Some(now);
                        let attempt = r.attempts;
                        let filled = &self.nodes[i].spec;
                        let data = json!({
                            "attempt": attempt,
                            "prompt": trace::cut_text(&prompt, trace::PROMPT_CHARS),
                            "steps": steps.iter().map(|s| trace::cut_text(s, trace::PROMPT_CHARS)).collect::<Vec<_>>(),
                            "reads": step_reads(&n.spec, &scope),
                            "agent": filled.agent, "model": filled.model, "effort": filled.effort, "mode": filled.mode,
                            "needs": n.spec.needs, "matrix": n.matrix,
                        });
                        self.note(&n.id, TraceKind::Started, "", data);
                        out.push(Action::Start { node: n.id.clone(), prompt, steps });
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        let Some(r) = self.runs.get_mut(&n.id) else { continue };
                        r.state = StepState::Failed;
                        r.why.clone_from(&e);
                        self.note(&n.id, TraceKind::Failed, &e, json!({ "reads": step_reads(&n.spec, &scope) }));
                    }
                }
                changed = true;
            }
            if !changed {
                break;
            }
        }
        out
    }

    /// Why node `n`, whose needs ended, won't run: a need failed, its `if` is false, the budget is spent (with what
    /// that read, for its trace).
    fn skip_reason(&self, n: &Node, scope: &Value) -> Option<(String, Value)> {
        let failed = self.nodes.iter().any(|m| n.spec.needs.contains(&m.step) && self.blocks(m));
        if failed {
            let which: Vec<&str> =
                self.nodes.iter().filter(|m| n.spec.needs.contains(&m.step) && self.blocks(m)).map(|m| m.id.as_str()).collect();
            Some((NEEDS_FAILED.to_owned(), json!({ "needs": which })))
        } else if !n.spec.when.trim().is_empty()
            && (!n.fanout || !reads_item(&n.spec.when))
            && !expr::eval(&n.spec.when, scope).is_ok_and(|v| expr::truthy(&v))
        {
            let read = trace::read_of("if", &n.spec.when, scope);
            Some((format!("if: {} was false", n.spec.when.trim()), json!({ "reads": [read] })))
        } else if self.budget().is_some_and(|b| self.cost() >= b) {
            // as set (`$0.025` read `$0.03`; workflows QA 2026-12-01)
            let data = json!({ "budget": self.budget(), "cost": self.cost() });
            Some((format!("{BUDGET_SPENT} (${}) is spent", self.budget().unwrap_or(0.0)), data))
        } else {
            None
        }
    }

    /// A node's `agent`, `model`, `effort`, `mode` and `on` with their `${{ … }}` filled in from `scope`.
    fn fill_fields(&mut self, i: usize, scope: &Value) -> Result<(), String> {
        let spec = &mut self.nodes[i].spec;
        for f in [&mut spec.agent, &mut spec.model, &mut spec.effort, &mut spec.mode, &mut spec.on, &mut spec.title, &mut spec.project] {
            if f.contains("${{") {
                *f = expr::interpolate(f, scope)?;
            }
        }
        Ok(())
    }

    /// Each `foreach` step whose needs ended (none failed, its `if` true) becomes one node per item of its list. An
    /// empty list skips it; a value that isn't a list fails it.
    fn fan_out(&mut self) -> bool {
        let Some(i) = self.nodes.iter().position(|n| {
            n.fanout
                && self.runs[&n.id].state == StepState::Waiting
                && self.nodes.iter().filter(|m| n.spec.needs.contains(&m.step)).all(|m| Self::ended(self.runs[&m.id].state))
                && !self.nodes.iter().any(|m| n.spec.needs.contains(&m.step) && self.blocks(m))
                && (n.spec.when.trim().is_empty()
                    || reads_item(&n.spec.when)
                    || expr::eval(&n.spec.when, &self.scope(n)).is_ok_and(|v| expr::truthy(&v)))
        }) else {
            return false;
        };
        let n = self.nodes[i].clone();
        let scope = self.scope(&n);
        let got = expr::eval(&n.spec.foreach, &scope);
        let read = trace::read_of("foreach", &n.spec.foreach, &scope);
        let fail = |run: &mut Self, state: StepState, why: String| {
            if let Some(r) = run.runs.get_mut(&n.id) {
                r.state = state;
                r.why.clone_from(&why);
            }
            let kind = if state == StepState::Skipped { TraceKind::Skipped } else { TraceKind::Failed };
            run.note(&n.id, kind, &why, json!({ "reads": [read.clone()] }));
            true
        };
        let items = match got {
            Ok(Value::Array(a)) => a,
            Ok(Value::Null) => Vec::new(),
            Ok(other) => {
                return fail(self, StepState::Failed, format!("foreach: {} gave {}, not a list", n.spec.foreach.trim(), kind_of(&other)));
            }
            Err(e) => return fail(self, StepState::Failed, format!("foreach: {e}")),
        };
        if items.is_empty() {
            return fail(self, StepState::Skipped, format!("foreach: {} gave no items", n.spec.foreach.trim()));
        }
        let left_out = items.len().saturating_sub(MAX_FOREACH);
        let made: Vec<Node> = items
            .into_iter()
            .take(MAX_FOREACH)
            .enumerate()
            .map(|(k, item)| {
                let mut matrix = Map::new();
                matrix.insert("item".into(), item);
                matrix.insert("index".into(), json!(k));
                Node { id: format!("{}[{}]", n.id, k + 1), step: n.step.clone(), matrix, spec: n.spec.clone(), fanout: false }
            })
            .collect();
        self.runs.remove(&n.id);
        // what was left out is said once, on the first item (every item's line said it instead of its result;
        // workflows QA round 6), and in the run's notes ([`Run::left_out`])
        for (k, m) in made.iter().enumerate() {
            let why =
                if left_out > 0 && k == 0 { format!("{left_out} more items left out (at most {MAX_FOREACH})") } else { String::new() };
            self.runs.insert(m.id.clone(), NodeRun { why, ..NodeRun::default() });
        }
        let ids: Vec<String> = made.iter().map(|m| m.id.clone()).collect();
        self.nodes.splice(i..=i, made);
        let why = format!("{} items", ids.len());
        self.note(&n.id, TraceKind::Fanned, &why, json!({ "nodes": ids, "leftOut": left_out, "reads": [read] }));
        true
    }

    /// The host made the node's task.
    pub fn started(&mut self, node: &str, task: &str) {
        if let Some(r) = self.runs.get_mut(node) {
            r.task = Some(task.to_owned());
        }
    }

    /// The node's task ended: done with its output, or failed (tried again while it has retries).
    pub fn finished(&mut self, node: &str, ok: bool, output: Value, why: &str, cost: f64) {
        let retries = self.nodes.iter().find(|n| n.id == node).map_or(0, |n| n.spec.retries);
        // a done step whose output lacks what its schema requires failed (tried again while it has retries)
        let missing = if ok {
            missing_output(self.nodes.iter().find(|n| n.id == node).and_then(|n| n.spec.output.as_ref()), &output)
        } else {
            Vec::new()
        };
        // what it needs, and what it gave (it said "lacks verdict" for a "maybe"; workflows QA round 10)
        let lacking = (!missing.is_empty()).then(|| {
            let gave = short_json(&output);
            format!("its output needs {} (it gave {gave})", missing.join(", "))
        });
        let ok = ok && lacking.is_none();
        let why = lacking.as_deref().unwrap_or(why);
        let recorded = trace::cut(&output, trace::PROMPT_CHARS);
        if let Some(r) = self.runs.get_mut(node) {
            r.cost += cost;
            r.output = output;
            if ok {
                r.state = StepState::Done;
            } else if r.attempts <= retries {
                r.state = StepState::Waiting;
                r.task = None;
                r.why = format!("try {} failed: {why}", r.attempts);
            } else {
                r.state = StepState::Failed;
                why.clone_into(&mut r.why);
                // an output its schema refused is none: the next steps read nothing, never the refused value (an
                // optional step's `verdict: maybe` reached the next prompt; workflows QA round 16)
                if lacking.is_some() {
                    r.output = Value::Null;
                }
            }
            let (state, attempt, total) = (r.state, r.attempts, r.cost);
            let data = json!({
                "ok": ok, "state": state, "attempt": attempt, "output": recorded, "cost": cost, "totalCost": total,
                "missing": missing, "retries": retries,
            });
            self.note(node, TraceKind::Finished, if ok { "" } else { why }, data);
        }
    }

    /// When the node's task ended (the view's durations).
    pub fn ended_at(&mut self, node: &str, now: i64) {
        if let Some(r) = self.runs.get_mut(node) {
            if Self::ended(r.state) {
                r.ended_at = Some(now);
            } else {
                // tried again: its next try starts the clock over
                r.ended_at = None;
            }
        }
    }

    /// You stopped the run: nothing new starts, and the tasks still working are returned to stop.
    pub fn stop(&mut self, now: i64) -> Vec<String> {
        self.now = self.now.max(now);
        let mut tasks = Vec::new();
        let mut cut: Vec<(String, &'static str)> = Vec::new();
        for (id, r) in &mut self.runs {
            match r.state {
                StepState::Running => {
                    if let Some(t) = r.task.clone() {
                        tasks.push(t);
                    }
                    r.state = StepState::Failed;
                    "stopped".clone_into(&mut r.why);
                    r.ended_at = Some(now);
                    cut.push((id.clone(), "stopped while it worked"));
                }
                StepState::Waiting => {
                    r.state = StepState::Skipped;
                    RUN_STOPPED.clone_into(&mut r.why);
                    cut.push((id.clone(), RUN_STOPPED));
                }
                _ => {}
            }
        }
        for (id, why) in cut {
            self.note(&id, TraceKind::Stopped, why, Value::Null);
        }
        tasks
    }

    /// Each node's state, for the parent task (`ext["wisp.workflows"].steps`).
    pub fn report(&self) -> Value {
        Value::Array(
            self.nodes
                .iter()
                .map(|n| {
                    let r = &self.runs[&n.id];
                    json!({
                        "id": n.id, "step": n.step, "title": n.spec.title, "phase": n.spec.phase, "agent": n.spec.agent,
                        "needs": n.spec.needs, "item": n.matrix.get("item"), "matrix": n.matrix, "fanout": n.fanout,
                        "state": r.state, "task": r.task, "attempts": r.attempts, "why": r.why, "output": r.output,
                        "startedAt": r.started_at, "endedAt": r.ended_at, "cost": r.cost,
                    })
                })
                .collect(),
        )
    }
}

/// What every `${{ }}` of a step read: its prompt, its later prompts and the fields it runs with.
fn step_reads(s: &StepSpec, scope: &Value) -> Vec<Value> {
    let mut out = trace::reads_in("prompt", &s.prompt, scope);
    for (i, x) in s.steps.iter().enumerate() {
        out.extend(trace::reads_in(&format!("steps[{i}]"), x, scope));
    }
    for (f, v) in
        [("agent", &s.agent), ("model", &s.model), ("effort", &s.effort), ("mode", &s.mode), ("title", &s.title), ("project", &s.project)]
    {
        out.extend(trace::reads_in(f, v, scope));
    }
    if !s.when.trim().is_empty() {
        out.push(trace::read_of("if", &s.when, scope));
    }
    out
}

fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "nothing",
        Value::Bool(_) => "a yes/no",
        Value::Number(_) => "a number",
        Value::String(_) => "a text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// What a step with an `output` schema is asked at the end of its prompt: to end with an `output` block of that shape
/// (the next steps read its fields).
pub fn with_output_ask(prompt: String, schema: Option<&Value>) -> String {
    let Some(schema) = schema.filter(|s| !s.is_null()) else { return prompt };
    format!(
        "{prompt}\n\nEnd your answer with this wisp block, its value matching the JSON Schema below (the next steps of the workflow read it):\n```wisp\n{{\"blocks\":[{{\"type\":\"output\",\"value\":<the value>}}]}}\n```\nSchema: {schema}"
    )
}

/// A step's result from its last turn (`Turn` as JSON): an `output` block's value, else what its
/// answer says: the hero's status and title, the stats as numbers, the answer's text.
pub fn output_of(turn: &Value) -> Value {
    let blocks = turn.pointer("/presentation/blocks").and_then(Value::as_array).cloned().unwrap_or_default();
    if let Some(o) = blocks.iter().find(|b| b.get("type").and_then(Value::as_str) == Some("output")) {
        let mut v = o.get("value").or_else(|| o.get("data")).cloned().unwrap_or(Value::Null);
        // an object keeps the answer's text beside its fields (`.text` read nothing once a step gave an output
        // block: the `explore-plan-build` starter's plan got "What exploring found: ."; workflows QA round 3)
        if let (Value::Object(m), Some(t)) = (&mut v, turn.get("text").and_then(Value::as_str)) {
            m.entry("text").or_insert_with(|| json!(without_blocks(t)));
        }
        return v;
    }
    let mut out = Map::new();
    if let Some(h) = blocks.iter().find(|b| b.get("type").and_then(Value::as_str) == Some("hero")) {
        for k in ["status", "title", "summary"] {
            if let Some(v) = h.get(k) {
                out.insert(k.into(), v.clone());
            }
        }
    }
    for b in blocks.iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("stats")) {
        for i in b.get("items").and_then(Value::as_array).into_iter().flatten() {
            if let Some(l) = i.get("label").and_then(Value::as_str) {
                out.insert(l.replace(' ', "_"), i.get("value").cloned().unwrap_or(Value::Null));
            }
        }
    }
    if let Some(t) = blocks.iter().find(|b| b.get("type").and_then(Value::as_str) == Some("tests")) {
        for k in ["passed", "failed", "skipped"] {
            if let Some(v) = t.get(k) {
                out.insert(k.into(), v.clone());
            }
        }
        if let Some(f) = t.get("failures") {
            out.insert("failures".into(), f.clone());
        }
    }
    if let Some(t) = turn.get("text").and_then(Value::as_str) {
        out.insert("text".into(), json!(without_blocks(t)));
    }
    Value::Object(out)
}

/// An answer's words without its ```` ```wisp ```` blocks: what the next step reads as `.text` (it got the raw block
/// JSON; workflows QA round 6).
pub fn without_blocks(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        let t = line.trim_start();
        if !inside && t.starts_with("```wisp") {
            inside = true;
            continue;
        }
        if inside {
            if t.starts_with("```") {
                inside = false;
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_owned()
}

/// The fields a step's `output` schema requires that its output lacks (the run went on as if it had them: `fix` "gave
/// no items" read the same as no new issues; workflows QA round 6).
pub fn missing_output(schema: Option<&Value>, output: &Value) -> Vec<String> {
    let Some(schema) = schema else { return Vec::new() };
    // the output itself: its type, its enum, a list's items (`enum: [yes, no]` took "maybe", `type: array` an object;
    // workflows QA round 19)
    let whole = json!({ "properties": { "output": schema } });
    let top = flat_missing(&whole, &json!({ "output": output }));
    if !top.is_empty() {
        // ("output as one of yes, no" said of the whole: "it as one of yes, no")
        return top.into_iter().map(|m| format!("it {}", m.strip_prefix("output ").unwrap_or(&m))).collect();
    }
    let mut out = flat_missing(schema, output);
    // the nested parts too: an object property's own fields, each item of a list of objects (`meta.count`,
    // `files[].path` went unchecked; workflows QA round 15)
    for (k, p) in schema.get("properties").and_then(Value::as_object).into_iter().flatten() {
        match output.get(k) {
            Some(v @ Value::Object(_)) if p.get("properties").is_some() || p.get("required").is_some() => {
                out.extend(missing_output(Some(p), v).into_iter().map(|m| format!("{k}.{m}")));
            }
            Some(Value::Array(items)) => {
                if let Some(item) = p.get("items").filter(|i| i.get("properties").is_some() || i.get("required").is_some()) {
                    for (i, v) in items.iter().enumerate() {
                        out.extend(missing_output(Some(item), v).into_iter().map(|m| format!("{k}[{i}].{m}")));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// [`missing_output`] at one level: required fields, types, enums, ranges and item types.
fn flat_missing(schema: &Value, output: &Value) -> Vec<String> {
    let req = schema.get("required").and_then(Value::as_array);
    let mut out: Vec<String> = req
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|k| output.get(*k).is_none_or(Value::is_null))
        .map(str::to_owned)
        .collect();
    // a field of the wrong type is as good as missing (`"count": "2"` for an integer, `"items": "a.js, b.js"` for a
    // list; workflows QA round 7)
    for (k, p) in schema.get("properties").and_then(Value::as_object).into_iter().flatten() {
        let (Some(v), Some(want)) = (output.get(k).filter(|v| !v.is_null()), p.get("type").and_then(Value::as_str)) else { continue };
        let fits = match want {
            "string" => v.is_string(),
            "number" => v.is_number(),
            // (3.0 too, as JSON Schema reads it; workflows QA round 23)
            "integer" => v.is_i64() || v.is_u64() || v.as_f64().is_some_and(|f| f.fract() == 0.0),
            "boolean" => v.is_boolean(),
            "array" => v.is_array(),
            "object" => v.is_object(),
            _ => true,
        };
        if !fits {
            out.push(format!("{k} as {}", a_type(want)));
        }
    }
    // what a property allows beyond its type: one of `enum`, within `minimum`/`maximum`, and a list's `items` type (a
    // judge's `verdict: "maybe"` skipped both branches; workflows QA round 8)
    for (k, p) in schema.get("properties").and_then(Value::as_object).into_iter().flatten() {
        let Some(v) = output.get(k).filter(|v| !v.is_null()) else { continue };
        if let Some(allowed) = p.get("enum").and_then(Value::as_array).filter(|a| !a.contains(v)) {
            let list: Vec<String> = allowed.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_owned)).collect();
            out.push(format!("{k} as one of {}", list.join(", ")));
        }
        if let Some(n) = v.as_f64()
            && (p.get("minimum").and_then(Value::as_f64).is_some_and(|m| n < m)
                || p.get("maximum").and_then(Value::as_f64).is_some_and(|m| n > m))
        {
            out.push(format!("{k} within its minimum and maximum"));
        }
        if let (Some(list), Some(want)) = (v.as_array(), p.pointer("/items/type").and_then(Value::as_str)) {
            let bad = list.iter().any(|x| match want {
                "string" => !x.is_string(),
                "number" => !x.is_number(),
                "integer" => !(x.is_i64() || x.is_u64()),
                "boolean" => !x.is_boolean(),
                "object" => !x.is_object(),
                _ => false,
            });
            if bad {
                let of = match want {
                    "string" => "texts",
                    "number" => "numbers",
                    "integer" => "whole numbers",
                    "boolean" => "true or false values",
                    _ => "objects",
                };
                out.push(format!("{k} as a list of {of}"));
            }
        }
    }
    out
}

fn a_type(t: &str) -> &'static str {
    match t {
        "string" => "a text",
        "number" => "a number",
        "integer" => "a whole number",
        "boolean" => "true or false",
        "array" => "a list",
        _ => "an object",
    }
}

/// An input's declared default: its value, or for one written as a declaration (`{ required: true, description: … }`,
/// `{ type: number, default: 3 }`, the way GitHub Actions writes them) its `default`, none (required) without one. The
/// declaration itself reached prompts as JSON (workflows QA round 13).
pub fn input_default(v: &Value) -> Value {
    match v.as_object() {
        // `required: false` with no default is optional: empty, never asked for (it was asked for; workflows QA round 14)
        Some(o) if is_declaration(o) => o
            .get("default")
            .cloned()
            .unwrap_or_else(|| if o.get("required").and_then(Value::as_bool) == Some(false) { json!("") } else { Value::Null }),
        _ => v.clone(),
    }
}

/// The values an input declares it takes (`{ type: choice, options: [dev, staging] }`), if it lists them.
pub fn input_options(v: &Value) -> Option<&Vec<Value>> {
    v.as_object().filter(|o| is_declaration(o)).and_then(|o| o.get("options").or_else(|| o.get("enum"))).and_then(Value::as_array)
}

/// The range an input declares (`minimum`, `maximum`), if it's written as a declaration.
pub fn input_range(v: &Value) -> (Option<f64>, Option<f64>) {
    let o = v.as_object().filter(|o| is_declaration(o));
    (o.and_then(|o| o.get("minimum")).and_then(Value::as_f64), o.and_then(|o| o.get("maximum")).and_then(Value::as_f64))
}

/// The type an input declares (`{ type: number }`), if it's written as a declaration.
pub fn input_type(v: &Value) -> Option<&str> {
    v.as_object().filter(|o| is_declaration(o)).and_then(|o| o.get("type")).and_then(Value::as_str)
}

fn is_declaration(o: &Map<String, Value>) -> bool {
    // (`options` too, a `choice`'s: it reached prompts as JSON; workflows QA round 14; and JSON Schema's words, `enum`,
    // `items`, `minimum`…: the declaration was its default and `required` was ignored; workflows QA round 19)
    // any of its own words makes it one; a word it doesn't read (`pattern`, `requried`) is said by validate, never
    // turns the declaration into its default (workflows QA round 20)
    !o.is_empty() && o.keys().any(|k| matches!(k.as_str(), "required" | "default" | "type" | "options" | "enum" | "description" | "items"))
}

/// The words an input declaration may use.
// (`properties` too: an object input's fields, as an output schema's; workflows QA round 21)
const INPUT_WORDS: [&str; 12] =
    ["required", "default", "description", "type", "options", "enum", "items", "minimum", "maximum", "title", "examples", "properties"];

/// Whether `a` is a word one letter off `b` (a typo's distance: one changed, added or dropped, or two swapped).
fn near_word(a: &str, b: &str) -> bool {
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if x == y || x.len().abs_diff(y.len()) > 1 {
        return false;
    }
    if x.len() == y.len() {
        let diff: Vec<usize> = (0..x.len()).filter(|i| x[*i] != y[*i]).collect();
        return diff.len() == 1 || (diff.len() == 2 && diff[1] == diff[0] + 1 && x[diff[0]] == y[diff[1]] && x[diff[1]] == y[diff[0]]);
    }
    let (long, short) = if x.len() > y.len() { (&x, &y) } else { (&y, &x) };
    (0..long.len()).any(|i| long[..i] == short[..i] && long[i + 1..] == short[i..])
}

/// Whether a condition reads the item a `foreach` gives (decided per item, once the fan-out is made: it was decided
/// before, with no item, and skipped the whole step; workflows QA round 7).
fn reads_item(when: &str) -> bool {
    expr::paths(when).iter().any(|p| p == "item" || p == "index" || p.starts_with("item.") || p.starts_with("item["))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn step(prompt: &str, needs: &[&str]) -> StepSpec {
        StepSpec { prompt: prompt.into(), needs: needs.iter().map(|s| (*s).to_owned()).collect(), ..StepSpec::default() }
    }

    fn wf(steps: Vec<(&str, StepSpec)>) -> WorkflowSpec {
        WorkflowSpec { tasks: steps.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(), ..WorkflowSpec::default() }
    }

    fn starts(a: &[Action]) -> Vec<String> {
        a.iter().filter_map(|x| if let Action::Start { node, .. } = x { Some(node.clone()) } else { None }).collect()
    }

    #[test]
    fn checks_names_cycles_and_what_expressions_read() {
        let mut bad = step("Fix ${{ tasks.tests.output.failures }}", &[]);
        bad.when = "${{ inputs.nope }}".into();
        let w = wf(vec![("a", step("x", &["b"])), ("b", step("y", &["a"])), ("fix", bad), ("c", step("z", &["ghost"]))]);
        let got = check(&w);
        assert!(got.iter().any(|p| p.contains("need each other")), "{got:?}");
        assert!(got.iter().any(|p| p == "tasks.c.needs: no task named ghost"), "{got:?}");
        assert!(got.iter().any(|p| p.contains("names no task")), "{got:?}");
        assert!(got.iter().any(|p| p.contains("`inputs.nope` names no input")), "{got:?}");
        assert_eq!(check(&wf(vec![("t", step("x", &[])), ("f", step("fix ${{ tasks.t.output.text }}", &["t"]))])), Vec::<String>::new());
    }

    /// workflows QA 2026-12-01: `agent: ${{ matrix.a }}` passed the check and started tasks on "no harness ${{ … }}";
    /// `model: ${{ inputs.m }}` passed with no input m.
    #[test]
    fn a_steps_fields_read_expressions_and_are_checked() {
        let mut s = step("go", &[]);
        s.agent = "${{ matrix.a }}".into();
        s.model = "${{ inputs.m }}".into();
        s.matrix.insert("a".into(), vec![json!("claude"), json!("codex")]);
        let w = wf(vec![("x", s)]);
        assert!(check(&w).iter().any(|p| p.contains("`inputs.m` names no input")), "{:?}", check(&w));
        let mut w = w;
        w.inputs.insert("m".into(), json!("opus"));
        assert_eq!(check(&w), Vec::<String>::new());
        let mut r = Run::new(w, &BTreeMap::new());
        let started = starts(&r.next(0));
        assert_eq!(started.len(), 2, "{started:?}");
        let agents: Vec<&str> = r.nodes.iter().map(|n| n.spec.agent.as_str()).collect();
        assert_eq!(agents, ["claude", "codex"]);
        assert!(r.nodes.iter().all(|n| n.spec.model == "opus"));
    }

    /// workflows QA 2026-12-01: a run wisp's stop cut could only start over. Rebuilt from its view, what ended stays
    /// (with its output for later steps), a foreach's items come back, and the cut steps start again.
    #[test]
    fn a_cut_run_is_restored_from_its_view() {
        let list = step("list", &[]);
        let mut each = step("lint ${{ item }}", &["list"]);
        each.foreach = "${{ tasks.list.output.files }}".into();
        let sum = step("sum ${{ tasks.list.output.files }}", &["each"]);
        let w = wf(vec![("list", list), ("each", each), ("sum", sum)]);
        let mut r = Run::new(w.clone(), &BTreeMap::new());
        r.next(0);
        r.finished("list", true, json!({ "files": ["a", "b"] }), "", 0.1);
        r.next(1);
        r.finished("each[1]", true, json!({ "text": "ok" }), "", 0.1);
        let mut view: Vec<Value> = r.report().as_array().unwrap().clone();
        for v in &mut view {
            let out = v["output"].take();
            v["out"] = out;
            if v["state"] == "running" {
                v["state"] = json!("failed");
                v["why"] = json!(STOPPED);
            }
        }
        let mut back = Run::restore(w, &BTreeMap::new(), &view);
        assert_eq!(back.runs["list"].state, StepState::Done);
        assert_eq!(back.runs["list"].output, json!({ "files": ["a", "b"] }));
        assert_eq!(back.runs["each[1]"].state, StepState::Done);
        assert_eq!(back.runs["each[2]"].state, StepState::Waiting, "cut: starts again");
        assert!(!back.nodes.iter().any(|n| n.fanout), "the foreach's items came back in its place");
        assert_eq!(starts(&back.next(2)), ["each[2]"]);
    }

    #[test]
    fn a_foreach_past_its_cap_says_so_for_the_run() {
        let mut each = step("lint ${{ item }}", &["list"]);
        each.foreach = "${{ tasks.list.output.files }}".into();
        let mut r = Run::new(wf(vec![("list", step("list", &[])), ("each", each)]), &BTreeMap::new());
        r.next(0);
        let files: Vec<Value> = (0..70).map(|i| json!(format!("f{i}"))).collect();
        r.finished("list", true, json!({ "files": files }), "", 0.0);
        r.next(1);
        assert_eq!(r.left_out(), ["each: 6 more items left out (at most 64)"]);
    }

    #[test]
    fn a_steps_output_lacking_a_required_field_fails_it_and_text_has_no_blocks() {
        let mut list = step("list", &[]);
        list.output = Some(json!({ "type": "object", "required": ["issues"] }));
        let mut r = Run::new(wf(vec![("list", list)]), &BTreeMap::new());
        r.next(0);
        r.finished("list", true, json!({ "text": "none today" }), "", 0.0);
        assert_eq!((r.runs["list"].state, r.runs["list"].why.as_str()), (StepState::Failed, "its output needs issues (it gave {})"));
        assert_eq!(without_blocks("Done.\n```wisp\n{\"blocks\":[]}\n```\nBye"), "Done.\nBye");
    }

    #[test]
    fn a_foreach_if_on_its_item_is_decided_per_item_and_types_are_checked() {
        let mut each = step("do ${{ item.n }}", &["list"]);
        each.foreach = "${{ tasks.list.output.items }}".into();
        each.when = "${{ item.ok }}".into();
        let mut r = Run::new(wf(vec![("list", step("list", &[])), ("each", each)]), &BTreeMap::new());
        r.next(0);
        r.finished("list", true, json!({ "items": [{ "ok": true, "n": 1 }, { "ok": "false", "n": 2 }] }), "", 0.0);
        let started = starts(&r.next(1));
        assert_eq!(started, ["each[1]"], "the false one skipped, the true one ran");
        assert_eq!(r.runs["each[2]"].state, StepState::Skipped);
        let schema = json!({ "properties": { "count": { "type": "integer" }, "items": { "type": "array" } } });
        assert_eq!(missing_output(Some(&schema), &json!({ "count": "2", "items": [] })), ["count as a whole number"]);
    }

    #[test]
    fn enums_ranges_items_budget_and_undeclared_fields_are_checked() {
        let schema = json!({ "properties": { "verdict": { "enum": ["APPROVE", "REJECT"] }, "score": { "type": "number", "minimum": 0, "maximum": 10 }, "files": { "type": "array", "items": { "type": "string" } } } });
        let got = missing_output(Some(&schema), &json!({ "verdict": "maybe", "score": 42, "files": [1] }));
        assert_eq!(got, ["files as a list of texts", "score within its minimum and maximum", "verdict as one of APPROVE, REJECT"]);
        let mut a = step("x", &[]);
        a.output = Some(json!({ "properties": { "count": { "type": "integer" } } }));
        let mut w = wf(vec![("a", a), ("b", step("n ${{ tasks.a.output.cuont }} ${{ tasks.a.output.text }}", &["a"]))]);
        w.budget = Some(json!(5));
        let got = check(&w);
        assert!(got.iter().any(|p| p.contains("a's output has no cuont")), "{got:?}");
        assert!(!got.iter().any(|p| p.contains("no text")), "{got:?}");
        assert!(got.iter().any(|p| p.starts_with("budget: 5 isn't one")), "{got:?}");
    }

    #[test]
    fn what_a_step_gives_and_its_schema_are_checked() {
        let mut a = step("x", &[]);
        a.output = Some(json!({ "required": ["m"], "properties": { "n": { "type": "int" } } }));
        let w = wf(vec![("a", a), ("b", step("${{ tasks.a.outputs.n }} ${{ tasks.a.result }} ${{ tasks.a.state }}", &["a"]))]);
        let got = check(&w);
        assert_eq!(got.iter().filter(|p| p.contains("reads nothing: a step gives")).count(), 2, "{got:?}");
        assert!(got.iter().any(|p| p.contains("requires m, which its properties don't list")), "{got:?}");
        assert!(got.iter().any(|p| p.contains("output.n: type int isn't one")), "{got:?}");
    }

    #[test]
    fn an_unclosed_expression_and_a_shorthand_schema_are_said() {
        let mut a = step("go ${{ inputs.x", &[]);
        a.output = Some(json!({ "verdict": "string" }));
        let got = check(&wf(vec![("a", a)]));
        assert!(got.iter().any(|p| p.contains("tasks.a.prompt: a ${{ without its }}")), "{got:?}");
        assert!(got.iter().any(|p| p.contains("isn't a JSON Schema")), "{got:?}");
    }

    #[test]
    fn inputs_written_as_declarations_give_their_default() {
        assert_eq!(input_default(&json!({ "required": true, "description": "the PR" })), Value::Null);
        assert_eq!(input_default(&json!({ "type": "number", "default": 3 })), json!(3));
        assert_eq!(input_default(&json!("v1")), json!("v1"));
        assert_eq!(input_default(&json!({ "a": 1 })), json!({ "a": 1 }), "an object value that isn't a declaration");
        assert_eq!(input_type(&json!({ "type": "number", "default": 3 })), Some("number"));
        assert_eq!(input_default(&json!({ "required": false, "description": "a note" })), json!(""), "optional");
        let env = json!({ "type": "choice", "options": ["dev", "staging"], "default": "staging" });
        assert_eq!((input_default(&env), input_options(&env).map(Vec::len)), (json!("staging"), Some(2)));
    }

    #[test]
    fn a_field_of_a_matrix_steps_output_is_said() {
        let mut m = step("try", &[]);
        m.matrix.insert("agent".into(), vec![json!("claude"), json!("codex")]);
        let w = wf(vec![
            ("m", m),
            ("j", step("${{ tasks.m.output.text }} ${{ tasks.m.output[0].output.text }} ${{ tasks.m.output }}", &["m"])),
        ]);
        let got = check(&w);
        assert_eq!(got.iter().filter(|p| p.contains("output is the list of those runs")).count(), 1, "{got:?}");
    }

    #[test]
    fn nested_output_and_matrix_exclude() {
        let schema = json!({ "type": "object", "required": ["meta", "files"], "properties": {
            "meta": { "type": "object", "required": ["count"], "properties": { "count": { "type": "integer" } } },
            "files": { "type": "array", "items": { "type": "object", "required": ["path"], "properties": { "path": { "type": "string" } } } } } });
        let got = missing_output(Some(&schema), &json!({ "meta": {}, "files": [{ "x": 1 }] }));
        assert_eq!(got, ["files[0].path", "meta.count"]);
        let mut plan = step("plan", &[]);
        plan.output = Some(schema.clone());
        let w = wf(vec![
            ("plan", plan),
            (
                "b",
                step(
                    "${{ tasks.plan.output.meta.langg }} ${{ tasks.plan.output.meta.count }} ${{ tasks.plan.output.files[0].path }}",
                    &["plan"],
                ),
            ),
        ]);
        let problems = check(&w);
        assert_eq!(problems.iter().filter(|p| p.contains("has no")).count(), 1, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("output.meta has no langg")), "{problems:?}");
        let mut m = step("try", &[]);
        m.matrix.insert("agent".into(), vec![json!("claude"), json!("codex")]);
        m.matrix.insert("effort".into(), vec![json!("low"), json!("high")]);
        m.matrix.insert("exclude".into(), vec![json!({ "agent": "codex", "effort": "high" })]);
        let ids: Vec<String> = expand(&wf(vec![("m", m)])).into_iter().map(|n| n.id).collect();
        assert_eq!(ids.len(), 3, "{ids:?}");
        assert!(!ids.iter().any(|i| i.contains("exclude") || i.contains("agent=codex,effort=high")), "{ids:?}");
    }

    #[test]
    fn input_declarations_are_checked() {
        let mut w = wf(vec![("a", step("x", &[]))]);
        w.inputs.insert("env".into(), json!({ "type": "choice", "options": ["staging", "prod"], "default": "qa" }));
        w.inputs.insert("n".into(), json!({ "type": "number", "default": "three" }));
        w.inputs.insert("c".into(), json!({ "type": "choice" }));
        let got = check(&w);
        assert_eq!(got.len(), 3, "{got:?}");
    }

    #[test]
    fn round_19_bracket_paths_schema_inputs_and_whole_outputs() {
        let mut each = step("x ${{ item }}", &["list"]);
        each.foreach = "${{ tasks.list.output }}".into();
        let w = wf(vec![("list", step("l", &[])), ("each", each), ("sum", step("${{ tasks.each.output[0].item.path }}", &["each"]))]);
        assert!(check(&w).iter().any(|p| p.contains("not .item")), "{:?}", check(&w));
        assert_eq!(input_default(&json!({ "type": "array", "items": { "type": "string" }, "required": true })), Value::Null);
        assert_eq!(input_options(&json!({ "enum": ["a", "b"], "default": "a" })).map(Vec::len), Some(2));
        assert_eq!(input_range(&json!({ "type": "integer", "minimum": 1 })), (Some(1.0), None));
        let yes_no = json!({ "type": "string", "enum": ["yes", "no"] });
        assert_eq!(missing_output(Some(&yes_no), &json!("maybe")), ["it as one of yes, no"]);
        assert_eq!(missing_output(Some(&yes_no), &json!("yes")), Vec::<String>::new());
        assert_eq!(missing_output(Some(&json!({ "type": "array" })), &json!({ "a": 1 })), ["it as a list"]);
    }

    #[test]
    fn declarations_with_other_words_and_typos() {
        let mut w = wf(vec![("a", step("x", &[]))]);
        w.inputs.insert("br".into(), json!({ "type": "string", "pattern": "^feat/", "required": true }));
        w.inputs.insert("t".into(), json!({ "requried": true, "type": "string" }));
        w.inputs.insert("cfg".into(), json!({ "a": 1 }));
        let got = check(&w);
        assert!(got.iter().any(|p| p == "inputs.br: pattern isn't something wisp reads (it reads required, default, description, type, options, enum, items, minimum, maximum, title, examples, properties)"), "{got:?}");
        assert!(got.iter().any(|p| p.contains("inputs.t: requried isn't something wisp reads (did you mean required?)")), "{got:?}");
        assert!(!got.iter().any(|p| p.starts_with("inputs.cfg")), "a plain object default: {got:?}");
        assert_eq!(input_default(&json!({ "type": "string", "pattern": "x", "required": true })), Value::Null);
    }

    #[test]
    fn a_wrong_mode_or_a_relative_project_is_said_at_check() {
        let mut s = step("x", &[]);
        s.mode = "yolo".into();
        s.project = "../repo2".into();
        let got = check(&wf(vec![("a", s)]));
        assert!(got.iter().any(|p| p.contains("mode: yolo isn't one")), "{got:?}");
        assert!(got.iter().any(|p| p.contains("is relative")), "{got:?}");
    }

    #[test]
    fn a_three_step_run_with_a_condition_and_a_matrix() {
        let mut fix = step("Fix: ${{ tasks.tests.output.failures }}", &["tests"]);
        fix.when = "${{ tasks.tests.output.failed > 0 }}".into();
        let mut audit = step("Audit on ${{ matrix.agent }}", &["tests"]);
        audit.matrix.insert("agent".into(), vec![json!("claude"), json!("codex")]);
        let report = step("Report: ${{ tasks.audit.output }}", &["fix", "audit"]);
        let w = WorkflowSpec {
            concurrency: 2,
            ..wf(vec![("tests", step("Run the tests", &[])), ("fix", fix), ("audit", audit), ("report", report)])
        };
        assert_eq!(check(&w), Vec::<String>::new());
        let mut r = Run::new(w, &BTreeMap::new());
        assert_eq!(starts(&r.next(0)), ["tests"]);
        r.started("tests", "T1");
        assert_eq!(r.next(1), Vec::new(), "nothing else is ready");
        r.finished("tests", true, json!({ "failed": 0 }), "", 0.5);
        let a = r.next(2);
        assert_eq!(starts(&a), ["audit[agent=claude]", "audit[agent=codex]"]);
        assert_eq!(r.runs["fix"].state, StepState::Skipped, "failed > 0 is false");
        assert!(a.iter().any(|x| matches!(x, Action::Start { prompt, .. } if prompt == "Audit on codex")));
        assert_eq!(r.nodes.iter().find(|n| n.id == "audit[agent=codex]").unwrap().spec.agent, "codex");
        r.finished("audit[agent=claude]", true, json!({ "status": "done" }), "", 0.0);
        r.finished("audit[agent=codex]", false, Value::Null, "harness failed", 0.0);
        assert_eq!(r.next(3), Vec::new(), "report needs audit, which failed");
        assert_eq!(r.runs["report"].state, StepState::Skipped);
        assert!(r.over() && !r.ok());
    }

    #[test]
    fn retries_timeouts_concurrency_and_budget() {
        let mut flaky = step("x", &[]);
        flaky.retries = 1;
        flaky.timeout = Some(1);
        let w = WorkflowSpec { concurrency: 1, budget: Some(json!({ "usd": 1 })), ..wf(vec![("a", flaky), ("b", step("y", &[]))]) };
        let mut r = Run::new(w, &BTreeMap::new());
        assert_eq!(starts(&r.next(0)), ["a"], "one at a time");
        r.started("a", "T1");
        assert!(matches!(r.next(61_000).as_slice(), [Action::Stop { node, .. }] if node == "a"), "past its timeout");
        r.finished("a", false, Value::Null, "timed out", 0.7);
        assert_eq!(starts(&r.next(62_000)), ["a"], "its retry");
        r.finished("a", true, json!({}), "", 0.4);
        r.next(63_000);
        assert_eq!(r.runs["b"].state, StepState::Skipped, "the budget is spent: {:?}", r.runs["b"]);
        assert!(r.runs["b"].why.contains("($1)"), "{}", r.runs["b"].why);
        assert!(!r.ok(), "a required step the budget left out fails the run");
    }

    #[test]
    fn outputs_come_from_the_answer() {
        let t = json!({ "text": "ok", "presentation": { "blocks": [{ "type": "hero", "status": "done", "title": "Tests" }, { "type": "tests", "passed": 4, "failed": 1, "failures": [{ "name": "x" }] }] } });
        assert_eq!(
            output_of(&t),
            json!({ "status": "done", "title": "Tests", "passed": 4, "failed": 1, "failures": [{ "name": "x" }], "text": "ok" })
        );
        let o = json!({ "presentation": { "blocks": [{ "type": "output", "value": { "n": 3 } }] } });
        assert_eq!(output_of(&o), json!({ "n": 3 }));
    }

    #[test]
    fn foreach_fans_out_over_an_earlier_steps_list_at_run_time() {
        let mut plan = step("List the files", &[]);
        plan.output = Some(json!({ "type": "object", "properties": { "files": { "type": "array" } } }));
        let mut fix = step("Fix ${{ item }} (#${{ index }})", &["plan"]);
        fix.foreach = "${{ tasks.plan.output.files }}".into();
        fix.phase = "Build".into();
        let report = step("Sum up ${{ tasks.fix.output }}", &["fix"]);
        let w = wf(vec![("plan", plan), ("fix", fix), ("report", report)]);
        assert_eq!(check(&w), Vec::<String>::new());
        let mut r = Run::new(w, &BTreeMap::new());
        let a = r.next(0);
        assert_eq!(starts(&a), ["plan"]);
        assert!(
            matches!(&a[0], Action::Start { prompt, .. } if prompt.contains("\"type\":\"output\"") && prompt.contains("files")),
            "{a:?}"
        );
        r.started("plan", "T1");
        assert_eq!(r.next(1), Vec::new(), "fix waits on plan");
        r.finished("plan", true, json!({ "files": ["a.rs", "b.rs", "c.rs"] }), "", 0.1);
        let a = r.next(2);
        assert_eq!(starts(&a), ["fix[1]", "fix[2]", "fix[3]"]);
        assert!(a.iter().any(|x| matches!(x, Action::Start { prompt, .. } if prompt == "Fix b.rs (#1)")), "{a:?}");
        for (k, ok) in [("fix[1]", true), ("fix[2]", true), ("fix[3]", false)] {
            r.finished(k, ok, json!({ "text": k }), "no", 0.0);
        }
        assert_eq!(starts(&r.next(3)), Vec::<String>::new(), "a fix failed: report is skipped");
        assert_eq!(r.runs["report"].state, StepState::Skipped);
        assert!(r.over() && !r.ok());
        let view = r.report();
        assert_eq!(view[1]["phase"], "Build");
        assert_eq!(view[1]["item"], "a.rs");
    }

    #[test]
    fn a_later_step_reads_every_foreach_run() {
        let mut each = step("x ${{ item }}", &["a"]);
        each.foreach = "${{ tasks.a.output.items }}".into();
        let w = wf(vec![("a", step("a", &[])), ("each", each), ("sum", step("${{ tasks.each.output }}", &["each"]))]);
        let mut r = Run::new(w, &BTreeMap::new());
        r.next(0);
        r.finished("a", true, json!({ "items": [1, 2] }), "", 0.0);
        r.next(1);
        r.finished("each[1]", true, json!({ "n": 1 }), "", 0.0);
        r.finished("each[2]", true, json!({ "n": 2 }), "", 0.0);
        let a = r.next(2);
        assert!(matches!(&a[..], [Action::Start { prompt, .. }] if prompt.contains("\"n\":1") && prompt.contains("\"n\":2")), "{a:?}");
    }

    #[test]
    fn an_empty_foreach_skips_and_a_non_list_fails() {
        let mut each = step("x ${{ item }}", &["a"]);
        each.foreach = "${{ tasks.a.output.items }}".into();
        let w = wf(vec![("a", step("a", &[])), ("each", each), ("after", step("after", &["each"]))]);
        let mut r = Run::new(w.clone(), &BTreeMap::new());
        r.next(0);
        r.finished("a", true, json!({ "items": [] }), "", 0.0);
        assert_eq!(starts(&r.next(1)), ["after"], "skipped isn't failed: after still runs");
        assert_eq!(r.runs["each"].state, StepState::Skipped);
        let mut r = Run::new(w, &BTreeMap::new());
        r.next(0);
        r.finished("a", true, json!({ "items": "nope" }), "", 0.0);
        r.next(1);
        assert_eq!(r.runs["each"].state, StepState::Failed);
        assert!(r.runs["each"].why.contains("not a list"), "{:?}", r.runs["each"]);
        let bad = wf(vec![("a", step("x ${{ item }}", &[]))]);
        assert!(check(&bad).iter().any(|p| p.contains("foreach")), "{:?}", check(&bad));
    }

    /// build failed, so test was skipped, and deploy (which needs only test) still ran: a skip by cascade was read as
    /// satisfied, as a skip by `if` is.
    #[test]
    fn a_failure_cascades_through_the_steps_it_skips() {
        let w = wf(vec![("build", step("build", &[])), ("test", step("test", &["build"])), ("deploy", step("deploy", &["test"]))]);
        let mut r = Run::new(w, &BTreeMap::new());
        assert_eq!(starts(&r.next(0)), ["build"]);
        r.started("build", "T1");
        r.finished("build", false, Value::Null, "it ended error", 0.0);
        assert_eq!(starts(&r.next(1)), Vec::<String>::new(), "deploy doesn't start");
        assert_eq!((r.runs["test"].state, r.runs["deploy"].state), (StepState::Skipped, StepState::Skipped));
        assert_eq!(r.runs["deploy"].why, "a task it needs failed");
        assert!(r.over() && !r.ok());
        // a step skipped by its `if` still lets the ones after it run
        let mut gated = step("test", &["build"]);
        gated.when = "${{ inputs.run_tests }}".into();
        let mut w = wf(vec![("build", step("build", &[])), ("test", gated), ("deploy", step("deploy", &["test"]))]);
        w.inputs.insert("run_tests".into(), json!(false));
        let mut r = Run::new(w, &BTreeMap::new());
        r.next(0);
        r.finished("build", true, json!({}), "", 0.0);
        assert_eq!(starts(&r.next(1)), ["deploy"], "test's if was false: deploy runs");
        assert_eq!(r.runs["test"].state, StepState::Skipped);
    }

    #[test]
    fn stopping_a_run_stops_whats_working_and_skips_the_rest() {
        let w = wf(vec![("a", step("a", &[])), ("b", step("b", &["a"]))]);
        let mut r = Run::new(w, &BTreeMap::new());
        r.next(0);
        r.started("a", "T1");
        assert_eq!(r.stop(5), ["T1"]);
        assert_eq!(r.runs["a"].state, StepState::Failed);
        assert_eq!(r.runs["b"].state, StepState::Skipped);
        assert!(r.over() && !r.ok());
    }
}
