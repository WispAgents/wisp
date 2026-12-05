//! Tasks as code from the terminal (ADR-0027, ADR-0029):
//!
//! - `wisp task spec <id>`: what was asked (YAML; `--json`); `wisp task export <id> > x.task.yml`: the
//!   spec to share (with the formula it ran under, nothing of its output); `wisp task formula <id>`: the
//!   effective formula it ran with, as a formula you can diff or apply.
//! - `wisp run -f x.task.yml`: a task from a spec file, on your code and accounts; its `formula:` inline, or files and
//!   modules it names (`formula: ./wisp.yml`, `module.team`), its names resolved against them (ADR-0111).
//! - `wisp run --formula f.yml "task"`, `wisp run <task> --formula f.yml`, `wisp "task" --formula f.yml`: one task under
//!   a formula, nothing applied (`resources.overlay` resolves it the same for the CLI, MCP and New task).
//! - `wisp rerun <id>`: the same ask from the same commit (`--from latest` for today's code), flags over
//!   the spec (`--agent`, `--model`, `--effort`, `--mode`, `--steps N`); `--formula f.yml` resolves its
//!   names in that formula instead (`--fill-from-snapshot` for the ones it doesn't have); several formulas
//!   are one rerun each; `--last N [--project P]` reruns your last tasks.
//! - `wisp run <name>`: a workflow, or a declared task (`k=v` and words fill its inputs or `{params}`).
use std::path::Path;

use serde_json::{Map, Value, json};
use wisp_cli_core::term::{BOLD, DIM, GREEN, RED, paint};
use wisp_resources_core::export::yaml;
use wisp_resources_core::formula::{self, documents, format_of};

use crate::client::{CliError, Client, Result};
use crate::code::{Files, Opts};
use crate::scripted::say;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// `wisp task setup`: what the task had → what it used.
fn setup_text(v: &Value) -> String {
    let mut out = Vec::new();
    let a = &v["available"];
    if a.is_null() {
        out.push(format!("Setup: {}", v["note"].as_str().unwrap_or("not recorded")));
    } else {
        let hv = if s(a, "harnessVersion").is_empty() { String::new() } else { format!(" v{}", s(a, "harnessVersion")) };
        let hc = if s(a, "harnessChangedSince").is_empty() {
            String::new()
        } else {
            format!("  · changed since: {}", s(a, "harnessChangedSince"))
        };
        out.push(format!(
            "Harness: {}{hv} {} ({} mode{}){hc}",
            s(a, "harness"),
            s(a, "model"),
            a["mode"].as_str().unwrap_or_default(),
            if a.pointer("/permissions/untrusted") == Some(&json!(true)) { ", untrusted repo" } else { "" }
        ));
        out.push("Skills:".into());
        for k in a["skills"].as_array().into_iter().flatten() {
            let n = v.pointer(&format!("/used/skills/{}", s(k, "name"))).and_then(Value::as_u64).unwrap_or(0);
            out.push(format!(
                "  {}  {}  {}{}",
                s(k, "name"),
                if k["outside"] == true { "outside wisp" } else { "from wisp" },
                s(k, "hash"),
                if n > 0 { format!("  → used {n}×") } else { String::new() }
            ));
        }
        out.push("MCP servers:".into());
        for m in a["mcpServers"].as_array().into_iter().flatten() {
            let probe = match s(m, "probe") {
                "ok" => format!("v{} · {} tools", s(m, "version"), m["tools"].as_array().map_or(0, Vec::len)),
                "failed" => format!("not probed: {}", s(m, "why")),
                other => other.to_owned(),
            };
            let since =
                if s(m, "changedSince").is_empty() { String::new() } else { format!("  · changed since: {}", s(m, "changedSince")) };
            out.push(format!("  {}  {}  ({probe}){since}", s(m, "name"), s(m, "at")));
        }
    }
    out.push("Used:".into());
    for (k, n) in v.pointer("/used/mcpTools").and_then(Value::as_object).into_iter().flatten() {
        out.push(format!("  {k}  {n}×"));
    }
    for (k, n) in v.pointer("/used/builtin").and_then(Value::as_object).into_iter().flatten() {
        out.push(format!("  {k} (built-in)  {n}×"));
    }
    for b in v.pointer("/used/blocked").and_then(Value::as_array).into_iter().flatten() {
        out.push(format!("  blocked: {} {}", s(b, "tool"), s(b, "detail")));
    }
    out.join("\n")
}

/// `wisp task spec|export|formula|setup <id>`.
pub async fn task(c: &Client, o: &Opts) -> Result<i32> {
    // one task: a second was dropped without a word (`task spec <id1> <id2>` showed id1; QA 2026-11-30)
    let (verb, id) = match o.words.as_slice() {
        [v, id] => (v.as_str(), id.as_str()),
        [v, _, _, ..] => {
            return Err(CliError::Usage(format!("wisp task {v} takes one task, not {}: wisp task {v} <task>", o.words[1..].join(" "))));
        }
        _ => return Err(CliError::said("wisp task spec|export|formula <id>")),
    };
    match verb {
        "setup" => {
            let v = c.cmd("runtime.setup", json!({ "id": id })).await?;
            say(&if o.json { serde_json::to_string_pretty(&v).unwrap_or_default() } else { setup_text(&v) });
        }
        "spec" => {
            let spec = c.cmd("runtime.spec", json!({ "id": id })).await?;
            say(&if o.json { serde_json::to_string_pretty(&spec).unwrap_or_default() } else { yaml(&spec) });
        }
        "export" => {
            let mut spec = c.cmd("runtime.spec", json!({ "id": id })).await?;
            if let Some(b) = spec.get_mut("base").and_then(Value::as_object_mut) {
                b.remove("worktree");
            }
            let hash = spec.as_object_mut().and_then(|o| o.remove("formula"));
            if let Some(o) = spec.as_object_mut() {
                o.remove("lineage");
            }
            let mut doc = Map::new();
            doc.insert("wisp".into(), json!(1));
            doc.insert("task".into(), spec);
            if let Some(h) = hash.as_ref().and_then(Value::as_str)
                && let Ok(snap) = c.cmd("runtime.snapshot", json!({ "of": h })).await
                && snap["formula"].as_object().is_some_and(|f| !f.is_empty())
            {
                doc.insert("formula".into(), snap["formula"].clone());
            }
            let doc = Value::Object(doc);
            say(if o.json { serde_json::to_string_pretty(&doc).unwrap_or_default() } else { yaml(&doc) }.trim_end());
        }
        "formula" => {
            // a task that isn't there says so (4), as `task spec` does; it said "no formula snapshot" (QA 2026-11-30)
            c.cmd("runtime.get", json!({ "id": id })).await.map_err(CliError::not_found)?;
            let snap = c.cmd("runtime.snapshot", json!({ "of": id })).await?;
            let mut doc = Map::new();
            doc.insert("wisp".into(), json!(1));
            if let Some(f) = snap["formula"].as_object() {
                for (k, v) in f.iter().filter(|(k, _)| *k == "agents" || *k == "connectors") {
                    doc.insert(k.clone(), v.clone());
                }
            }
            if o.json {
                say(&serde_json::to_string_pretty(&Value::Object(doc)).unwrap_or_default());
            } else {
                say(&format!("# the formula {id} ran with (@{})\n{}", s(&snap, "hash"), yaml(&Value::Object(doc)).trim_end()));
            }
        }
        other => return Err(CliError::said(format!("wisp task {other}: spec, export or formula"))),
    }
    Ok(0)
}

/// The agent profiles a formula declares, by name.
fn profiles_in(files: &[String], cwd: &Path) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    for f in files {
        let (text, name) =
            formula::Source::load(&mut Files { cwd: cwd.to_owned() }, f, None).map_err(|e| CliError::said(tidy_paths(&e)))?;
        // said as a person would write it (audit I14: "/private/tmp/q/proj/../f/e.task.yml")
        let name = tidy_path(&name);
        for doc in documents(&text, format_of(&name)).map_err(CliError::said)? {
            for a in doc.get("agents").and_then(Value::as_array).into_iter().flatten() {
                if let Some(n) = a.get("name").and_then(Value::as_str) {
                    let mut spec = a.clone();
                    if let Some(o) = spec.as_object_mut() {
                        o.remove("name");
                    }
                    out.insert(n.to_owned(), spec);
                }
            }
            if let Some(m) = doc.get("agents").and_then(Value::as_object) {
                for (n, spec) in m {
                    out.insert(n.clone(), spec.clone());
                }
            }
        }
    }
    Ok(out)
}

/// `runtime.create`'s args from a spec, the flags over it, and the profile it names.
fn start_args(spec: &Value, o: &Opts, profile: Option<Value>, formula: Option<Value>) -> Value {
    let mut a = Map::new();
    for k in
        ["prompt", "agent", "model", "effort", "mode", "cwd", "dirs", "worktree", "goal", "factory", "notes", "crew", "team", "connectors"]
    {
        if let Some(v) = spec.get(k).filter(|v| !v.is_null() && **v != json!("") && **v != json!([])) {
            a.insert(k.to_owned(), v.clone());
        }
    }
    let mut steps: Vec<Value> = spec.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    if let Some(n) = o.steps {
        steps.truncate(n.saturating_sub(1));
    }
    if !steps.is_empty() {
        a.insert("steps".into(), Value::Array(steps));
    }
    if o.from.as_deref() != Some("latest")
        && let Some(sha) = spec.pointer("/base/sha").and_then(Value::as_str)
    {
        a.insert("base".into(), json!({ "sha": sha }));
    }
    if let Some(p) = profile {
        a.insert("profile".into(), p);
    }
    if let Some(f) = formula {
        a.insert("formula".into(), f);
    }
    // the flags beat the spec
    for (k, v) in &o.over {
        a.insert(k.clone(), v.clone());
        if k == "agent" {
            a.remove("profile");
        }
    }
    Value::Object(a)
}

/// A task file's `formula:` read here (ADR-0111): files beside it (`./wisp.yml`, a list), a module of its folder's
/// `.wisp/` (`module.team`, under the names it has inside it), or a formula inline (as `wisp task export` writes it).
/// Each file is evaluated as `.wisp/` is. A file named twice, or the task file itself, is refused.
fn task_formula(doc: &Value, file: &Path, o: &Opts, kinds: &[wisp_resources_api::KindInfo]) -> Result<Vec<wisp_resources_api::Resource>> {
    use wisp_resources_core::overlay::{self as ov, FormulaRef};
    let dir = file.parent().map_or_else(|| Path::new(".").to_path_buf(), Path::to_path_buf);
    let mut out: Vec<wisp_resources_api::Resource> = Vec::new();
    let mut add = |more: Vec<wisp_resources_api::Resource>| {
        for r in more {
            if let Some(had) = out.iter_mut().find(|x| x.kind == r.kind && x.name == r.name) {
                had.spec = wisp_resources_core::plan::merge(&had.spec, &r.spec);
            } else {
                out.push(r);
            }
        }
    };
    let refs = ov::formula_refs(doc.get("formula")).map_err(|e| CliError::said(format!("{}: {e}", file.display())))?;
    let files: Vec<String> =
        refs.iter().filter_map(|r| if let FormulaRef::File(f) = r { Some(dir.join(f).display().to_string()) } else { None }).collect();
    let lexical = |p: &str| -> String {
        let mut out = std::path::PathBuf::new();
        for c in Path::new(p).components() {
            match c {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    out.pop();
                }
                other => out.push(other),
            }
        }
        out.display().to_string()
    };
    let spelled: Vec<String> = files.iter().map(|f| lexical(f)).collect();
    if let Some(e) = ov::looping_files(&lexical(&file.display().to_string()), &spelled) {
        return Err(CliError::said(format!("{}: {e}", file.display())));
    }
    for r in refs {
        match r {
            FormulaRef::Inline(v) => add(ov::inline_resources(&v)),
            FormulaRef::File(f) => add(crate::code::load_evaluated(&[dir.join(&f).display().to_string()], o, kinds, &dir)?.resources),
            FormulaRef::Module(m) => {
                let folder = dir.join(".wisp");
                if !folder.is_dir() {
                    return Err(CliError::said(format!("{}: formula: module.{m}: no .wisp/ folder in {}", file.display(), dir.display())));
                }
                let cfg = crate::folder::config(o, kinds, &folder)?;
                let Some(rs) = ov::module_resources(&cfg, &m) else {
                    let has: Vec<&str> = cfg.modules.iter().map(|(n, _)| n.as_str()).filter(|n| !n.contains('.')).collect();
                    let has = if has.is_empty() { "it declares none".to_owned() } else { format!("it has {}", has.join(", ")) };
                    return Err(CliError::said(format!("{}: formula: no module named {m} in {}: {has}", file.display(), folder.display())));
                };
                add(rs);
            }
        }
    }
    Ok(out)
}

/// `resources.overlay`'s answer for a task under `resources` (ADR-0111): the overlay, the task resolved (a declared
/// goal inlined, one declared agent its own); a name that names nothing is said, with what there is, and nothing starts.
pub async fn resolve(c: &Client, args: Value) -> Result<Value> {
    let out = c.cmd("resources.overlay", args).await?;
    let problems: Vec<&str> = out.get("problems").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if !problems.is_empty() {
        return Err(CliError::said(problems.join("\n  ✗ ")));
    }
    Ok(out)
}

/// `runtime.create`'s args from a resolved task: its formula overlay on it, the flags over it, `--steps N` cutting it.
pub fn create_args(task: &Value, overlay: &Value, o: &Opts, cwd: &Path) -> Value {
    let mut a = task.as_object().cloned().unwrap_or_default();
    if a.get("cwd").and_then(Value::as_str).is_none_or(str::is_empty) {
        a.insert("cwd".into(), json!(cwd.display().to_string()));
    }
    if overlay.as_object().is_some_and(|m| !m.is_empty()) {
        a.insert("formula".into(), overlay.clone());
    }
    if let (Some(n), Some(Value::Array(steps))) = (o.steps, a.get_mut("steps")) {
        steps.truncate(n.saturating_sub(1));
    }
    for (k, v) in &o.over {
        a.insert(k.clone(), v.clone());
    }
    Value::Object(a)
}

/// `wisp run -f x.task.yml`. Its `formula:` may be inline (as `wisp task export` writes it) or name formula files and
/// modules (ADR-0111); the names in its task are resolved against them and this wisp, an unknown one refused.
pub async fn run_file(c: &Client, o: &Opts, flags: &crate::args::Flags, cwd: &Path) -> Result<i32> {
    let limit = crate::scripted::wait_limit(o.timeout.as_deref().or(flags.timeout.as_deref()))?;
    let f = o.files.first().ok_or_else(|| CliError::said("wisp run -f x.task.yml"))?;
    let (text, name) = formula::Source::load(&mut Files { cwd: cwd.to_owned() }, f, None).map_err(CliError::said)?;
    let doc = documents(&text, format_of(&name)).map_err(CliError::said)?.into_iter().next().unwrap_or_default();
    let Some(spec) = doc.get("task") else {
        return Err(CliError::said(format!("{name} has no task: (a formula? wisp apply -f {name})")));
    };
    let mut spec = spec.clone();
    if spec.get("cwd").and_then(Value::as_str).is_none_or(|p| !Path::new(p).is_dir()) {
        // the sharer's folder isn't here: run it in this one
        spec["cwd"] = json!(cwd.display().to_string());
        if let Some(o) = spec.as_object_mut() {
            o.remove("base");
        }
    }
    let kinds = crate::code::formula_kinds(c).await?;
    let resources = task_formula(&doc, Path::new(&name), o, &kinds).map_err(|e| CliError::said(tidy_paths(&e.to_string())))?;
    let task = start_args(&spec, o, None, None);
    let at = Path::new(&name).file_name().map_or_else(|| name.clone(), |n| n.to_string_lossy().into_owned());
    let out = resolve(c, json!({ "resources": resources, "task": task, "name": at })).await?;
    let made = c.cmd("runtime.create", create_args(&out["task"], &out["overlay"], o, cwd)).await?;
    started(
        o.json || flags.json,
        o.wait || flags.wait,
        s(&made, "id"),
        &format!("  ◌ started {}  {}", s(&made, "id"), crate::client::attach_cmd(s(&made, "id"))),
    );
    // `--wait`, as every run form takes it (audit I8): through its goal's judging, then what it did
    if o.wait || flags.wait {
        return crate::scripted::wait_shown(c, flags, s(&made, "id"), limit).await;
    }
    Ok(0)
}

/// What a `wisp run` that started task `id` says: its line, or with `--json` `{"id": …}` (it printed the line on stdout),
/// and nothing on stdout when `--wait` prints the waited task (one JSON document, QA 2026-11-30).
fn started(json: bool, wait: bool, id: &str, line: &str) {
    match (json, wait) {
        (false, _) => say(line),
        (true, false) => say(&serde_json::to_string_pretty(&json!({ "id": id })).unwrap_or_default()),
        (true, true) => eprintln!("{line}"),
    }
}

/// A path with its `.` and `..` steps walked (`/a/proj/../f/e.yml` is `/a/f/e.yml`); a URL or a name stays as it is.
pub fn tidy_path(p: &str) -> String {
    if p.contains("://") || !(p.contains("/./") || p.contains("/../") || p.starts_with("./")) {
        return p.to_owned();
    }
    let abs = p.starts_with('/');
    let mut out: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." if out.last().is_some_and(|l| *l != "..") => {
                out.pop();
            }
            ".." if abs => {}
            other => out.push(other),
        }
    }
    let joined = out.join("/");
    if abs { format!("/{joined}") } else { joined }
}

/// Every path in a refusal tidied (`tidy_path`), word by word.
pub fn tidy_paths(said: &str) -> String {
    said.split(' ').map(|w| if w.contains("/../") || w.contains("/./") { tidy_path(w) } else { w.to_owned() }).collect::<Vec<_>>().join(" ")
}

/// `wisp run --formula f.yml "task"` (a prompt), or `wisp run <task> --formula f.yml [k=v…] [words…]` (a task the formula
/// declares, by its name: its spec with `tasks.default` under it, nothing applied, ADR-0111). Its agents, projects,
/// harnesses, skills, teams and connectors are that task's alone (the task's snapshot records what it ran with); a goal
/// it names from the formula is inlined. No `--agent` and one agent declared: that one.
pub async fn run_overlay(c: &Client, o: &Opts, flags: &crate::args::Flags, cwd: &Path) -> Result<i32> {
    let limit = crate::scripted::wait_limit(o.timeout.as_deref().or(flags.timeout.as_deref()))?;
    let st = crate::cli::style();
    let kinds = crate::code::formula_kinds(c).await?;
    let loaded = crate::code::load_evaluated(&o.formulas, o, &kinds, cwd)?;
    // `-d`/`--detach` is the launch flag it is everywhere (audit I8: "release takes no values: \"-d\" is left over");
    // this command returns with the id anyway
    let mut all: Vec<String> = o.words.iter().filter(|w| !matches!(w.as_str(), "-d" | "--detach")).cloned().collect();
    formula_name(&mut all, &loaded.resources, o)?;
    let first = all.first().map_or("", String::as_str);
    let declared = loaded.resources.iter().any(|r| r.kind == "task" && r.name == first && r.name != "default");
    // a workflow the formula declares runs as that workflow, nothing applied (it launched one agent on its name;
    // workflows QA round 4)
    if !declared && let Some(w) = loaded.resources.iter().find(|r| r.kind == "workflow" && r.name == first) {
        let mut inputs = Map::new();
        for word in &all[1..] {
            match word.split_once('=') {
                Some((k, v)) if !k.is_empty() => {
                    if inputs.contains_key(k) {
                        return Err(CliError::Usage(format!("{k} given twice: once (a list as {k}=a,b)")));
                    }
                    missing_input_file([(&k.to_owned(), &json!(v))])?;
                    inputs.insert(k.to_owned(), input_value(&json!(v)));
                }
                _ => return Err(CliError::Usage(format!("wisp run {first} --formula … takes name=value inputs, not {word:?}"))),
            }
        }
        // what `validate -f` says of it first: an agent or machine it names that isn't there (`on: buildbox` ran here
        // and ended done; workflows QA round 14)
        let plan = c.cmd("resources.plan", json!({ "resources": loaded.resources })).await?;
        let mine: Vec<&str> = plan
            .get("problems")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|p| p.starts_with(&format!("workflows.{first}")) || p.starts_with(&format!("workflow.{first}")))
            .collect();
        if !mine.is_empty() {
            return Err(CliError::said(format!("{first} can't run: {}", mine.join("; "))));
        }
        let here = flags.cwd.clone().unwrap_or_else(|| cwd.to_owned()).display().to_string();
        let a = json!({ "name": first, "spec": w.spec, "inputs": inputs, "project": o.project, "cwd": here });
        let v = c.cmd("workflows.run", a).await?;
        // `--wait`, `--json`, `--timeout` given before `run` count too
        let mut said = o.clone();
        said.wait |= flags.wait;
        said.json |= flags.json;
        said.timeout = o.timeout.clone().or_else(|| flags.timeout.clone());
        return follow_run(c, &v, first, &said).await;
    }
    let args = if declared {
        let (mut params, mut words) = (Map::new(), Vec::new());
        for w in &all[1..] {
            match w.split_once('=') {
                Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') => {
                    params.insert(k.to_owned(), json!(v));
                }
                _ => words.push(w.clone()),
            }
        }
        json!({ "resources": loaded.resources, "run": first, "params": params, "words": words, "name": o.formulas.join(",") })
    } else {
        // one word (and `k=v` inputs) names something the formula declares; one it doesn't is a slip, never a prompt (`run
        // bdy --formula f.yml` started a task "bdy"; workflows QA round 16). A prompt is words or quoted.
        if !first.is_empty() && !first.contains(char::is_whitespace) && all[1..].iter().all(|w| w.contains('=')) {
            let names: Vec<String> = loaded
                .resources
                .iter()
                .filter(|r| matches!(r.kind.as_str(), "task" | "workflow") && r.name != "default")
                .map(|r| r.name.clone())
                .collect();
            let near = names.iter().find(|n| crate::words::one_edit(n, first)).map(|n| format!(" (did you mean {n}?)")).unwrap_or_default();
            return Err(CliError::Usage(format!(
                "{} declares no task or workflow named {first}{near}: it declares {}. A task in words: wisp run --formula {} \"…\"",
                o.formulas.join(", "),
                if names.is_empty() { "none".to_owned() } else { names.join(", ") },
                o.formulas.join(",")
            )));
        }
        let prompt = all.join(" ");
        if prompt.trim().is_empty() {
            return Err(CliError::said("wisp run --formula f.yml \"what to do\" (or the name of a task it declares)"));
        }
        json!({ "resources": loaded.resources, "task": { "prompt": prompt }, "name": o.formulas.join(",") })
    };
    let out = resolve(c, args).await?;
    let mut create = create_args(&out["task"], &out["overlay"], o, cwd);
    // a project's task gets its own worktree, as `wisp "…" --formula` and `wisp run <task>` do (audit G9: it ran in
    // place in the user's checkout); a task that says `worktree:` keeps its word
    crate::scripted::in_project(c, &mut create).await;
    let made = c.cmd("runtime.create", create).await?;
    let left: Vec<&str> = out.get("left").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if !left.is_empty() {
        say(&format!("  {}", paint(&st, DIM, &format!("not for one task (wisp apply -f to keep them): {}", left.join(", ")))));
    }
    let id = s(&made, "id").to_owned();
    let what = if declared { format!("{first} ") } else { String::new() };
    let line =
        format!("  {} started {what}{id} under {}  {}", paint(&st, GREEN, "◌"), o.formulas.join(", "), crate::client::attach_cmd(&id));
    started(o.json || flags.json, o.wait || flags.wait, &id, &line);
    if o.wait || flags.wait {
        // through its goal's judging, until it's done or asks you (audit I11), then what it did, as `wisp wait` says it
        return crate::scripted::wait_shown(c, flags, &id, limit).await;
    }
    Ok(0)
}

/// `--formula f.yml[,g.yml]` on a plain launch (`wisp "…" --formula f.yml`, `wisp mcp`'s `wisp_launch`): the same
/// overlay `wisp run --formula` gives, nothing applied; `a` (its `runtime.create` args) resolved under it.
pub async fn with_formula(c: &Client, a: &mut Value, formulas: &[String], o: &Opts, cwd: &Path) -> Result<()> {
    if formulas.is_empty() {
        return Ok(());
    }
    let kinds = crate::code::formula_kinds(c).await?;
    let loaded = crate::code::load_evaluated(formulas, o, &kinds, cwd)?;
    let out = resolve(c, json!({ "resources": loaded.resources, "task": a.clone(), "name": formulas.join(",") })).await?;
    *a = create_args(&out["task"], &out["overlay"], &Opts::default(), cwd);
    Ok(())
}

/// One rerun of `id`'s spec, under `formula` (a file) or as it ran (its snapshot).
async fn rerun_one(c: &Client, id: &str, formula: Option<&String>, o: &Opts, cwd: &Path) -> Result<std::result::Result<String, String>> {
    let spec = c.cmd("runtime.spec", json!({ "id": id })).await?;
    let snap = c.cmd("runtime.snapshot", json!({ "of": id })).await.ok();
    let asked = s(&spec, "agent").to_owned();
    let from_snapshot = || {
        snap.as_ref().and_then(|x| x.pointer("/formula/agents")).and_then(Value::as_array).and_then(|a| a.first()).map(|p| {
            let mut p = p.clone();
            if let Some(o) = p.as_object_mut() {
                o.remove("name");
            }
            p
        })
    };
    let (profile, overlay) = match formula {
        None => (from_snapshot(), None),
        Some(f) => {
            let mine = profiles_in(std::slice::from_ref(f), cwd)?;
            match mine.get(&asked) {
                Some(p) => {
                    let mut named = p.as_object().cloned().unwrap_or_default();
                    named.insert("name".into(), json!(asked));
                    (Some(p.clone()), Some(json!({ "agents": [named] })))
                }
                None if asked.is_empty() || o.over.contains_key("agent") => (None, None),
                None if o.fill => (from_snapshot(), None),
                None => {
                    return Ok(Err(format!(
                        "{f} has no agent named {asked}: add it, or --fill-from-snapshot to use the one {id} ran with"
                    )));
                }
            }
        }
    };
    let mut args = start_args(&spec, o, profile, overlay);
    args["lineage"] = json!({ "rerunOf": id });
    let made = c.cmd("runtime.create", args).await?;
    Ok(Ok(s(&made, "id").to_owned()))
}

/// `wisp rerun <id>… | --last N [--project P]`.
pub async fn rerun(c: &Client, o: &Opts, cwd: &Path) -> Result<i32> {
    // a bad count or --from was dropped and every step rerun from the old commit (QA 2026-11-30)
    if let Some(bad) = o.bad.first() {
        return Err(CliError::Usage(bad.clone()));
    }
    if let Some(from) = o.from.as_deref().filter(|f| *f != "latest" && *f != "base") {
        return Err(CliError::Usage(format!("--from {from}: latest (the code as it is now) or base (where it ran, the default)")));
    }
    let limit = crate::scripted::wait_limit(o.timeout.as_deref())?;
    let st = crate::cli::style();
    let mut ids: Vec<String> = Vec::new();
    // a short id (a trailer's) is the task it starts
    for w in o.words.iter().skip(1) {
        ids.push(crate::scripted::task_id(c, w).await?);
    }
    if let Some(n) = o.last {
        // `--project`: the project `ls` shows, its worktree tasks included (a task's cwd is its worktree; it matched only
        // the ones run in the folder itself, QA round 31)
        let list = match &o.project {
            Some(p) => c.cmd("runtime.history", json!({ "project": p })).await?,
            None => c.cmd("runtime.list", json!({})).await?,
        };
        ids.extend(
            list.as_array()
                .into_iter()
                .flatten()
                .filter(|t| t.get("parentId").is_none_or(Value::is_null))
                .take(n)
                .map(|t| s(t, "id").to_owned()),
        );
    }
    // each task once: `rerun last --last 1` reran it twice, two paid runs (QA round 36)
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    if ids.is_empty() {
        return Err(CliError::said("wisp rerun <id> (or --last N): nothing to rerun"));
    }
    let formulas: Vec<Option<&String>> = if o.formulas.is_empty() { vec![None] } else { o.formulas.iter().map(Some).collect() };
    let mut failed = 0;
    let mut made: Vec<(String, String, String)> = Vec::new();
    // `--json`: one object per rerun, as it was made (and how it ended, with --wait); it printed the lines (QA 2026-11-30)
    let mut rows: Vec<Value> = Vec::new();
    let talk = |line: String| {
        if !o.json {
            say(&line);
        }
    };
    for id in &ids {
        // a workflow run's task: the workflow runs again, as it ran (it reran the run's held task as a prompt, "Run the
        // workflow workflow: a, b", and its agent did the work alone; workflows QA 2026-12-01)
        refuse_run_flags(c, id, o).await?;
        if let Some((new, wf)) = rerun_workflow(c, id).await? {
            // `--wait` follows it as `wisp run <wf> --wait` does, its steps and why (a `Reruns` table said neither;
            // workflows QA round 9)
            if o.wait && ids.len() == 1 {
                return follow_run(c, &json!({ "id": new }), &wf, o).await;
            }
            talk(format!("  {} {id} → {new}  (the workflow again)", paint(&st, GREEN, "◌")));
            rows.push(json!({ "of": id, "id": new, "workflow": true }));
            made.push((id.clone(), "workflow".to_owned(), new));
            continue;
        }
        for f in &formulas {
            let label = f.map_or_else(|| "as it ran".to_owned(), String::clone);
            match rerun_one(c, id, *f, o, cwd).await? {
                Ok(new) => {
                    talk(format!("  {} {id} → {new}  ({label})", paint(&st, GREEN, "◌")));
                    rows.push(json!({ "of": id, "id": new, "formula": label }));
                    made.push((id.clone(), label, new));
                }
                Err(why) => {
                    failed += 1;
                    talk(format!("  {} {id}: {why}", paint(&st, RED, "✗")));
                    rows.push(json!({ "of": id, "formula": label, "error": why }));
                }
            }
        }
    }
    // --wait: each until it settles or --timeout, exiting as `wisp wait` does with the worst of them (it waited without
    // a limit and exited 0 whatever they did; QA 2026-11-30)
    let mut code = i32::from(failed > 0);
    if o.wait && !made.is_empty() {
        talk(format!("\n{}", paint(&st, BOLD, "Reruns")));
        let until = std::time::Instant::now() + limit;
        for (of, label, id) in &made {
            let left = until.saturating_duration_since(std::time::Instant::now());
            // a rerun of a factory's task waits for the factory (it returned when the first station ended; workflows
            // QA round 11)
            let factory = c.cmd("runtime.get", json!({ "id": of })).await.is_ok_and(|t| t.pointer("/ext/wisp.factory").is_some());
            let w = if factory { crate::scripted::wait_factory(c, id, left).await? } else { crate::scripted::wait(c, id, left).await? };
            let late = w.get("timedOut").and_then(Value::as_bool) == Some(true);
            let seen = if late { w.get("last").filter(|l| !l.is_null()).cloned().unwrap_or_default() } else { w.clone() };
            let state = if late { format!("{}, still running", s(&seen, "state")) } else { s(&w, "state").to_owned() };
            talk(format!("  {of}  {}  {}  {}", paint(&st, DIM, label), state, id));
            if let Some(r) = rows.iter_mut().find(|r| r["id"] == json!(id)) {
                r["state"] = json!(s(&seen, "state"));
                r["timedOut"] = json!(late);
            }
            code = code.max(crate::scripted::wait_exit(&seen, None, late));
        }
    } else if let [(_, label, id)] = made.as_slice()
        && label == "workflow"
    {
        // a workflow run is followed with `wait` (`attach` prints nothing for one; workflows QA round 7)
        talk(format!("  {}", paint(&st, DIM, &format!("wisp wait {id} waits for it · wisp workflows status {id} says where it is"))));
    } else if let Some(hint) = rerun_hint(&made.iter().map(|(_, _, id)| id.as_str()).collect::<Vec<_>>()) {
        talk(format!("  {}", paint(&st, DIM, &hint)));
    }
    if o.json {
        say(&serde_json::to_string_pretty(&rows).unwrap_or_default());
    }
    Ok(code)
}

/// A run reruns as it ran: `--from` and `--formula` are a task's (they were dropped; workflows QA round 12).
async fn refuse_run_flags(c: &Client, id: &str, o: &Opts) -> Result<()> {
    if (o.from.is_some() || !o.formulas.is_empty())
        && let Some(name) = run_task_workflow(c, id).await
    {
        // (its workflow named: it said `wisp run <name>`; workflows QA round 13)
        return Err(CliError::Usage(format!(
            "{id} is a workflow run: it reruns as it ran (wisp rerun {id}); for the workflow as it is now, wisp run {name} [k=v…]"
        )));
    }
    Ok(())
}

/// The workflow `id`'s run is of, when `id` is the task a run was made for (`wisp run <workflow>`'s).
async fn run_task_workflow(c: &Client, id: &str) -> Option<String> {
    let t = c.cmd("runtime.get", json!({ "id": id })).await.ok()?;
    let runs = t.pointer("/ext/wisp.workflows/runs").and_then(Value::as_array)?;
    runs.iter().find(|r| s(r, "id") == id && r.get("held").and_then(Value::as_bool) == Some(true)).map(|r| s(r, "workflow").to_owned())
}

/// `id` is the task a workflow run was made for (`wisp run <workflow>`): that workflow started again with the inputs
/// and folder it had, its new run's id. None: not a run's task.
async fn rerun_workflow(c: &Client, id: &str) -> Result<Option<(String, String)>> {
    let t = c.cmd("runtime.get", json!({ "id": id })).await?;
    // its run's view: the one made for this task (a held run's id is its task's)
    let runs = t.pointer("/ext/wisp.workflows/runs").and_then(Value::as_array);
    let Some(v) = runs.into_iter().flatten().find(|r| s(r, "id") == s(&t, "id") && r.get("held").and_then(Value::as_bool) == Some(true))
    else {
        return Ok(None);
    };
    let Some(spec) = v.get("now").or_else(|| v.get("spec")).filter(|s| s.is_object()) else { return Ok(None) };
    // the inputs it declares (a trigger's `event` was the trigger's, not one to give it by hand)
    let declared = spec.get("inputs").and_then(Value::as_object);
    let inputs: Map<String, Value> = v
        .get("inputs")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(k, _)| declared.is_some_and(|d| d.contains_key(*k)))
        .map(|(k, x)| (k.clone(), x.clone()))
        .collect();
    let mut a = json!({ "name": s(v, "workflow"), "spec": spec, "inputs": inputs });
    if !s(v, "project").is_empty() {
        a["project"] = json!(s(v, "project"));
    }
    let started = c.cmd("workflows.run", a).await?;
    Ok(Some((s(&started, "id").to_owned(), s(v, "workflow").to_owned())))
}

/// What to do next after reruns: one is followed by its id (audit H10: a single rerun got the several-runs hint),
/// several are compared with `--wait`.
pub fn rerun_hint(made: &[&str]) -> Option<String> {
    match made {
        [] => None,
        [one] => Some(format!("{} follows it", crate::client::attach_cmd(one))),
        _ => Some("wisp attach <id> to follow one; --wait waits for all and compares".to_owned()),
    }
}

/// `wisp run <name> [k=v…] [words…]`: a workflow, else a declared task. None: neither has that name.
#[allow(clippy::many_single_char_names)]
pub async fn run_named(c: &Client, words: &[String], o: &Opts, f: &crate::args::Flags, cwd: &std::path::Path) -> Result<Option<i32>> {
    let Some(name) = words.first() else { return Ok(None) };
    // a bad `--timeout` is said before anything starts (`--timeout abc` started the run, then exited 2; workflows QA
    // round 11)
    if o.wait {
        crate::scripted::wait_limit(o.timeout.as_deref())?;
    }
    let mut kv = Map::new();
    let mut rest = Vec::new();
    for w in &words[1..] {
        match w.split_once('=') {
            Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') => {
                // given twice: said (the last one won silently, a list's first item lost; workflows QA round 23)
                if kv.contains_key(k) {
                    return Err(CliError::Usage(format!("{k} given twice: once (a list as {k}=a,b)")));
                }
                kv.insert(k.to_owned(), json!(v));
            }
            _ => rest.push(w.clone()),
        }
    }
    let project = o.project.clone();
    // words besides a workflow's inputs reach none of it: refused before it starts (they were dropped without a word;
    // workflows QA 2026-12-01). A declared task takes them as its text.
    // a launch's flags reach none of a workflow's steps (each names its agent): said, never dropped (`--agent codex`
    // ran claude; workflows QA round 10)
    let launch =
        [("--agent", f.agent.is_some()), ("--model", f.model.is_some()), ("--effort", f.effort.is_some()), ("--mode", f.mode.is_some())];
    if let Some((flag, _)) = launch.iter().find(|(_, on)| *on)
        && workflow_named(c, name).await
    {
        return Err(CliError::Usage(format!(
            "wisp run {name}: a workflow's steps name their own agent, model and mode, so it takes no {flag} (change the step in .wisp/, then wisp apply)"
        )));
    }
    // (`-d`/`--detach` is what a run does anyway: it returns with the id)
    rest.retain(|w| !matches!(w.as_str(), "-d" | "--detach"));
    if let Some(flag) = rest.iter().find(|w| w.starts_with('-'))
        && workflow_named(c, name).await
    {
        return Err(CliError::Usage(format!("wisp run {name} takes name=value inputs, --wait, --timeout and --json, not {flag}")));
    }
    if !rest.is_empty() && workflow_named(c, name).await {
        return Err(CliError::Usage(format!("wisp run {name} takes name=value inputs, not {:?}", rest.join(" "))));
    }
    // the folder it's run from (`-C` too) when the workflow names none: steps ran in an empty scratch folder
    let here = f.cwd.clone().unwrap_or_else(|| cwd.to_owned()).display().to_string();
    missing_input_file(&kv)?;
    let inputs: Map<String, Value> = kv.iter().map(|(k, v)| (k.clone(), input_value(v))).collect();
    match c.cmd("workflows.run", json!({ "name": name, "inputs": inputs, "project": project, "cwd": here })).await {
        Ok(v) => return follow_run(c, &v, name, o).await.map(Some),
        Err(e) if e.status() != 404 => return Err(e),
        Err(_) => {}
    }
    run_recipe(c, name, kv, rest, o, f).await
}

/// A workflow input typed `k=v`: a JSON list or object as such (`files='["a.js","b.js"]'` reached a `foreach` as text;
/// workflows QA round 9), anything else the text it is.
fn input_value(v: &Value) -> Value {
    // `@@x` is the text `@x` (workflows QA round 22)
    if let Some(t) = v.as_str().and_then(|t| t.strip_prefix("@@")) {
        return json!(format!("@{t}"));
    }
    // `issue=@issue.txt`: the file's words (they reached the agent as `@issue.txt`; workflows QA round 15)
    if let Some(path) = v.as_str().and_then(|t| t.strip_prefix('@')).filter(|p| !p.is_empty())
        && let Ok(text) = std::fs::read_to_string(path)
    {
        // a JSON file is its JSON, as typed inline (`cfg=@cfg.json` was refused as text; workflows QA round 18)
        return input_value(&json!(text.trim()));
    }
    match v.as_str().map(str::trim) {
        // `dry=false` is false, as `if: inputs.dry == false` reads it (it stayed the text "false"; workflows QA round 11)
        Some("true") => Value::Bool(true),
        Some("false") => Value::Bool(false),
        Some(t) if (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('{') && t.ends_with('}')) => {
            serde_json::from_str(t).unwrap_or_else(|_| v.clone())
        }
        _ => v.clone(),
    }
}

/// No name (or only `k=v` inputs) with a formula that declares one workflow and no task: that workflow (it printed the
/// usage, or took `version=2.0` for a name; workflows QA round 21); several: name one (round 22).
fn formula_name(all: &mut Vec<String>, resources: &[wisp_resources_api::Resource], o: &Opts) -> Result<()> {
    if !all.iter().all(|w| w.contains('=')) {
        return Ok(());
    }
    let workflows: Vec<&str> = resources.iter().filter(|r| r.kind == "workflow").map(|r| r.name.as_str()).collect();
    let tasks = resources.iter().any(|r| r.kind == "task" && r.name != "default");
    match workflows.as_slice() {
        [only] if !tasks => all.insert(0, (*only).to_owned()),
        [_, _, ..] => {
            return Err(CliError::Usage(format!(
                "{} declares {}: name one (wisp run <name> --formula …)",
                o.formulas.join(", "),
                workflows.join(", ")
            )));
        }
        _ => {}
    }
    Ok(())
}

/// A `k=@file` input whose file isn't there, said before anything starts (the run got "@nope.txt" as its text, a paid
/// run on it; workflows QA round 17).
fn missing_input_file<'a>(inputs: impl IntoIterator<Item = (&'a String, &'a Value)>) -> Result<()> {
    for (k, v) in inputs {
        if let Some(path) = v.as_str().and_then(|t| t.strip_prefix('@')).filter(|p| !p.is_empty() && !p.starts_with('@'))
            && !std::path::Path::new(path).is_file()
        {
            return Err(CliError::Usage(format!(
                "{k}=@{path}: no file {path} (`@file` passes a file's text; for the text \"@{path}\" itself, {k}=@@{path})"
            )));
        }
    }
    Ok(())
}

/// Whether `name` is a saved workflow or a starter.
async fn workflow_named(c: &Client, name: &str) -> bool {
    let has = |v: &Value| v.as_array().into_iter().flatten().any(|w| s(w, "name") == name);
    c.cmd("workflows.list", json!({})).await.is_ok_and(|v| has(&v)) || c.cmd("workflows.starters", json!({})).await.is_ok_and(|v| has(&v))
}

/// A workflow run as it ended, from its task `t`: each step's line (what it said, or why it didn't run) and the run's
/// notes, or `json` its own view; exit 0 done, 1 not. `wisp run <wf> --wait` and `wisp wait <run>` print it alike
/// (`wait` printed a header line only; workflows QA round 8).
pub fn ended_run(t: &Value, id: &str, json: bool) -> i32 {
    let st = crate::cli::style();
    let slot = t.pointer("/ext/wisp.workflows").cloned().unwrap_or_default();
    // the run's own view by its id (an agent's run isn't its task's top fields, which only a held run task has)
    let mine = slot.get("runs").and_then(Value::as_array).and_then(|r| r.iter().find(|r| s(r, "id") == id)).cloned();
    let w = match mine {
        Some(m) => json!({ "runs": [m.clone()], "steps": m["steps"], "notes": m["notes"], "state": m["state"], "workflow": m["workflow"] }),
        None => slot,
    };
    // `--json`: the run as it ended, each step's output with it (it printed text; workflows QA 2026-12-01)
    if json {
        // the run's own view (its `id` at the top, as `workflows status --json` gives it)
        let runs = w.get("runs").and_then(Value::as_array);
        let mut one = runs.into_iter().flatten().find(|r| s(r, "id") == id).cloned().unwrap_or_else(|| w.clone());
        if let Some(m) = one.as_object_mut() {
            m.remove("spec");
            m.remove("now");
        }
        say(&serde_json::to_string_pretty(&one).unwrap_or_default());
        return i32::from(s(&w, "state") != "done");
    }
    for step in w.get("steps").and_then(Value::as_array).into_iter().flatten() {
        let mark = match s(step, "state") {
            "done" => paint(&st, GREEN, "✓"),
            "failed" => paint(&st, RED, "✗"),
            _ => paint(&st, DIM, "–"),
        };
        // what it said, or why it didn't run (only ✓/✗ was printed)
        // (a done step's result, never a note beside it: a capped foreach's items each said "6 more left out")
        let why = if s(step, "state") == "done" {
            s(step, "said")
        } else {
            Some(s(step, "why")).filter(|w| !w.is_empty()).unwrap_or_else(|| s(step, "said"))
        };
        say(&format!("  {mark} {}{}", s(step, "id"), if why.is_empty() { String::new() } else { paint(&st, DIM, &format!("  {why}")) }));
    }
    // what the run says beside its steps (a foreach past its cap left items out)
    for n in w.get("notes").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        say(&format!("  {}", paint(&st, DIM, n)));
    }
    say(&format!("  {}", s(&w, "state")));
    i32::from(s(&w, "state") != "done")
}

/// A workflow run just started (`workflows.run`'s answer): said, and with `--wait` followed until it ends (each step's
/// result, or `--json` the run's view), exit 0 done, 1 failed or stopped, 124 timed out.
#[allow(clippy::many_single_char_names)] // c, v, o, s, t as in the rest of the CLI
async fn follow_run(c: &Client, v: &Value, name: &str, o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    let id = s(v, "id").to_owned();
    if !o.json {
        say(&format!("  {} workflow {name}: {id}", paint(&st, GREEN, "◌")));
    }

    if o.wait {
        // a stopped run ends the wait too (`workflows stop`, a restart: it waited for ever), and `--timeout`
        // bounds it, exit 124 (it was ignored; workflows QA round 2)
        let limit = crate::scripted::wait_limit(o.timeout.as_deref())?;
        let ended = crate::attach::until(c, &id, |s| {
            matches!(s.pointer("/ext/wisp.workflows/state").and_then(Value::as_str), Some("done" | "failed" | "stopped"))
        });
        let Ok(t) = tokio::time::timeout(limit, ended).await else {
            // `--json` says it as JSON too (it printed text; workflows QA round 3)
            if o.json {
                say(&json!({ "id": id, "workflow": name, "state": "running", "timedOut": true }).to_string());
            } else {
                say(&format!("  still running after {}s: wisp wait {id}", limit.as_secs()));
            }
            return Ok(124);
        };
        let t = t?;
        return Ok(ended_run(&t, &id, o.json));
    }
    // `--json` without `--wait`: its id as JSON (it printed text; workflows QA round 4); the hint is one that follows
    // a run (`wisp attach` printed nothing for it)
    if o.json {
        say(&json!({ "id": id, "workflow": name, "state": "running" }).to_string());
    } else {
        say(&format!("    wisp wait {id} waits for it · wisp workflows status {id} says where it is"));
    }
    Ok(0)
}

/// `wisp run <recipe> [field=value…] [words…]` (a declared task). `--wait`: until it needs you, then what it did.
#[allow(clippy::many_single_char_names)] // c, o, f as in the rest of the CLI
async fn run_recipe(
    c: &Client,
    name: &str,
    kv: Map<String, Value>,
    rest: Vec<String>,
    o: &Opts,
    f: &crate::args::Flags,
) -> Result<Option<i32>> {
    let st = crate::cli::style();
    // `wisp run <name>` alone, or with `field=value`s, asks for a recipe: one nobody has is said, never sent to an agent
    // as the prompt "nosuchrecipe" (audit A #16). Several plain words are a prompt (`wisp run the tests`).
    // One quoted argument with spaces (`wisp run "the tests"`) is a prompt too, never a recipe name.
    let named = (rest.is_empty() && !name.contains(char::is_whitespace)) || !kv.is_empty();
    // under a task (`--parent`): its folder, never the recipe's project (as `/name` in the task's reply box)
    let mut over = o.over.clone();
    if over.contains_key("parentId") {
        over.entry("project").or_insert(Value::Null);
    }
    match c.cmd("automations.task.run", json!({ "name": name, "params": kv, "words": rest, "over": over })).await {
        Ok(v) => {
            let id = s(&v, "id").to_owned();
            started(
                o.json || f.json,
                o.wait || f.wait,
                &id,
                &format!("  {} {name}: {id}  {}", paint(&st, GREEN, "◌"), crate::client::attach_cmd(&id)),
            );
            if o.wait || f.wait {
                // --wait: until the task needs you, then what it did, as `wisp wait` says it (audit A #16: it returned at once)
                let limit = crate::scripted::wait_limit(o.timeout.as_deref().or(f.timeout.as_deref()))?;
                return crate::scripted::wait_shown(c, f, &id, limit).await.map(Some);
            }
            Ok(Some(0))
        }
        // a slip, as main.rs says it: the usage with the `wisp -- …` escape, exit 2 (QA round 15 #2, audit A #16)
        Err(e) if e.status() == 404 && named => {
            eprintln!("  ✗ {}\n{}", crate::words::run_miss(name), crate::words::usage("run"));
            Ok(Some(crate::cli::USAGE_EXIT))
        }
        Err(e) if e.status() == 404 => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    /// Audit I14: task-file refusals printed "/private/tmp/qaI-orch/proj/../f/e.task.yml".
    #[test]
    fn a_refusal_says_a_path_as_a_person_writes_it_audit_i14() {
        assert_eq!(super::tidy_path("/private/tmp/q/proj/../f/e.task.yml"), "/private/tmp/q/f/e.task.yml");
        assert_eq!(super::tidy_path("/a/./b/../c.yml"), "/a/c.yml");
        assert_eq!(super::tidy_path("../f/e.yml"), "../f/e.yml");
        assert_eq!(super::tidy_path("https://x.dev/a/../b.yml"), "https://x.dev/a/../b.yml");
        assert_eq!(super::tidy_paths("no task in /p/proj/../f/e.task.yml (a formula?)"), "no task in /p/f/e.task.yml (a formula?)");
    }

    use super::rerun_hint;

    /// Audit H10: `wisp rerun <id> -d` printed "wisp attach <id> to follow one; --wait waits for all and compares" after
    /// one rerun. One names its id; only several get the compare hint.
    #[test]
    fn a_single_rerun_names_its_id_not_the_compare_hint_audit_h10() {
        assert_eq!(rerun_hint(&["01a2"]).as_deref(), Some("wisp attach 01a2 follows it"));
        assert!(rerun_hint(&["a", "b"]).is_some_and(|h| h.contains("--wait waits for all")));
        assert_eq!(rerun_hint(&[]), None);
    }
}
