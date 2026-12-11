//! `wisp <command>` for the curated verbs that talk to a running wisp (one starts if none answers), all
//! on v2's commands (ADR-0031): launch, ls, show, wait, reply, btw, stop, ship, merge, recipes, run,
//! plugin, crew.
use std::time::Duration;

use serde_json::{Value, json};

use crate::args::Parsed;
use crate::client::{CliError, Client, Result};
use crate::scripted::{self as sc, need, out};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The flags each command here reads, besides the ones every command takes (`words::GLOBAL_FLAGS`). None: it reads
/// launch flags or its own verbs' (`run`, `plugin`, `crew`, a launch), checked where they're read. `--host` is
/// `wisp serve`'s alone: on any of these it's refused, never ignored.
pub fn own_flags(cmd: &str) -> Option<&'static [&'static str]> {
    Some(match cmd {
        // `--agent`, `--crew`, `--workflow`, `--formula`, `--since`, `--project`: the history list (`history_cli::ls`)
        "ls" | "list" => &[
            "--state",
            "--limit",
            "--all",
            "-a",
            "--watch",
            "--repo",
            "--agent",
            "--crew",
            "--workflow",
            "--formula",
            "--since",
            "--project",
            // `ls --repo`'s (`repo_cli::log`)
            "--path",
            "--grep",
        ],
        "show" => &["--watch", "--context"],
        "wait" => &["--timeout"],
        "reply" => &["--queue", "--mode", "-m", "--agent", "-a", "--model", "--effort", "--wait", "-w", "--timeout", "--detach", "-d"],
        "ship" => &["--draft", "--steward"],
        "merge" => &["--admin"],
        "btw" | "stop" | "held" | "recipes" | "attach" => &[],
        _ => return None,
    })
}

/// A flag `cmd` doesn't read (`wisp ls --stat done`, `wisp ls --bogus`): its usage, refused before anything runs, as
/// `wisp mcp --x` is. The list it would have shown, unfiltered, was the silent wrong answer. Text after `--` is words.
pub fn refused_flag(p: &Parsed, cmd: &str) -> Option<String> {
    // one of wisp's flags kept among the words (`btw last does --model x matter`: the question's, `args::prompt_flags`)
    // is a word, never a flag to refuse (QA round 43)
    let kept = |a: &String| p.words.contains(a) && crate::args::takes_value(a.split_once('=').map_or(a.as_str(), |(k, _)| k)).is_some();
    let argv: Vec<String> = p.argv.iter().filter(|a| !kept(a)).cloned().collect();
    let bad = crate::words::stray_flag(cmd, own_flags(cmd)?, &argv)?;
    Some(format!("  ✗ wisp {cmd} doesn't take {bad}\n{}", crate::words::usage(cmd)))
}

/// `wisp wait <id>`: a task that isn't there is said at once ([`sc::wait_run_or`]: or it's an agent's workflow run).
async fn wait(c: &Client, f: &crate::args::Flags, args: &[String], limit: std::time::Duration) -> Result<i32> {
    let id = need(args.first(), "session id")?;
    if let Err(e) = c.cmd("runtime.get", json!({ "id": id })).await {
        return sc::wait_run_or(c, id, limit, e, f.json).await;
    }
    let w = sc::wait(c, id, limit).await?;
    // a workflow run's task: the run as `wisp run <wf> --wait` prints it, its steps and why (workflows QA round 8)
    let held = w.pointer("/ext/wisp.workflows/runs").and_then(Value::as_array).is_some_and(|runs| {
        runs.iter().any(|r| r.get("id").and_then(Value::as_str) == Some(id) && r.get("held").and_then(Value::as_bool) == Some(true))
    });
    if held && w.get("timedOut").is_none() {
        // the task can land before the run's last view is written (a `stop` right after the start printed it
        // `running`; workflows QA round 12): that view, a moment later
        let run_state = |t: &Value| {
            t.pointer("/ext/wisp.workflows/runs")
                .and_then(Value::as_array)
                .and_then(|r| r.iter().find(|r| r.get("id").and_then(Value::as_str) == Some(id)))
                .and_then(|r| r.get("state"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let ended = |t: &Value| run_state(t).is_some_and(|s| matches!(s.as_str(), "done" | "failed" | "stopped"));
        let w = if ended(&w) {
            w
        } else {
            tokio::time::timeout(std::time::Duration::from_secs(10), crate::attach::until(c, id, ended))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or(w)
        };
        return Ok(crate::tasks_cli::ended_run(&w, id, f.json));
    }
    sc::shown(c, f, id, Some(w)).await
}

/// Whether `--timeout` is read, so a bad value is a usage error before anything runs: `wisp wait`, and a launch or a
/// reply with `--wait` (a reply's was dropped to no wait at all).
pub fn validates_timeout(cmd: &str, wait: bool) -> bool {
    cmd == "wait" || (wait && matches!(cmd, "launch" | "reply"))
}

#[allow(clippy::many_single_char_names)]
pub async fn run(p: &Parsed, cmd: &str, args: &[String], cwd: &str, port: u16) -> Result<i32> {
    let f = &p.flags;
    if let Some(said) = refused_flag(p, cmd) {
        eprintln!("{said}");
        return Ok(crate::cli::USAGE_EXIT);
    }
    // a bad --timeout is said before anything starts, launches or is sent
    let limit = match sc::wait_timeout(f.timeout.as_deref()) {
        Ok(d) => d,
        Err(e) if validates_timeout(cmd, f.wait) => {
            eprintln!("  ✗ {e}");
            return Ok(crate::cli::USAGE_EXIT);
        }
        Err(_) => Duration::ZERO,
    };
    let c = Client::connect(port, true).await?;
    // `wisp show last`, `stop last`, `merge last`, …: the newest task (QA round 14 #7)
    let typed = args;
    let resolved: Vec<String>;
    // and a short id (`wisp show 01a22ed16ccf`, as a trailer or a `.wisp/tasks/` file names it): the task it starts
    // (`stop A B` resolves each itself, so an unknown A never stops B being stopped)
    let args = if matches!(cmd, "show" | "stop" | "wait" | "reply" | "btw" | "held" | "ship" | "merge")
        && !(cmd == "stop" && args.len() > 1)
        && args.first().is_some_and(|a| {
            a == "last" || crate::args::short_id(a) || (crate::args::plain_ref(a) && a.bytes().any(|b| b.is_ascii_uppercase()))
        }) {
        resolved = std::iter::once(sc::task_id(&c, &args[0]).await?).chain(args[1..].iter().cloned()).collect();
        &resolved[..]
    } else {
        args
    };
    // one task each: a second id was dropped without a word (QA 2026-11-30); `stop` takes several
    if matches!(cmd, "show" | "wait") && args.len() > 1 {
        // as typed: `last` read as its whole id (QA 2026-11-30)
        return Err(CliError::Usage(format!("wisp {cmd} takes one task, not {}: wisp {cmd} <task>", typed.join(" "))));
    }
    // the ones that wait exit with how the task ended (`sc::wait_exit`); every other command 0 when it worked
    match cmd {
        "launch" => return launch(&c, p, args, cwd, limit).await,
        "wait" => return wait(&c, f, args, limit).await,
        // `reply --wait` exits as `wisp wait` does, within --timeout (it waited a fixed 30 minutes and exited 0)
        "reply" => return sc::reply(&c, f, args, limit).await,
        "run" => return recipe_run(&c, p, args, cwd, limit).await,
        _ => {}
    }
    let done: Result<()> = match cmd {
        // its options only: `wisp list all TODOs in the repo` printed the list, `ls running` listed every state (QA round 55)
        "ls" | "list" if !args.is_empty() => Err(CliError::Usage(format!(
            "wisp {cmd} takes options, not {:?} (--state running, --limit N, --all); a task that says this: {} -- {cmd} {}",
            args[0],
            crate::words::hint_head(),
            args.join(" ")
        ))),
        "ls" | "list" => sc::ls(&c, f).await,
        "show" => sc::show(&c, f, need(args.first(), "session id")?, None).await,
        "btw" => {
            let id = need(args.first(), "session id")?;
            let q = args[1..].join(" ");
            let r =
                c.cmd("runtime.btw", json!({ "id": id, "question": need(Some(&q), "question")? })).await.map_err(CliError::not_found)?;
            sc::btw_out(f, &sc::btw_answer(&c, id, s(&r, "id")).await?)
        }
        // each task named (`wisp stop A B` stopped only A, QA 2026-11-30), `last` and short ids too
        "stop" if args.len() > 1 => return stop_each(&c, f, args).await,
        "stop" => stop(&c, f, args).await,
        "held" => held(&c, f, args).await,
        "ship" => {
            let id = need(args.first(), "session id")?;
            let task = c.cmd("runtime.get", json!({ "id": id })).await?;
            let mut a = json!({ "session": id, "title": s(&task, "title"), "draft": f.draft });
            if let Some(m) = &f.steward {
                a["steward"] = json!(m);
            }
            let pr = c.cmd("ship.ship", a).await?;
            let draft = if f.draft { " (draft)" } else { "" };
            out(
                f,
                &pr,
                &format!("  ✓ shipped{draft}: {}", pr.pointer("/pr/url").or_else(|| pr.get("url")).and_then(Value::as_str).unwrap_or("")),
            );
            Ok(())
        }
        "merge" => {
            let id = need(args.first(), "session id")?;
            let had_tree = c
                .cmd("runtime.get", json!({ "id": id }))
                .await
                .is_ok_and(|t| t.pointer("/ext/wisp.worktrees/path").is_some_and(Value::is_string));
            let r = c.cmd("ship.merge", json!({ "session": id, "admin": f.admin })).await?;
            out(f, &r, &merged_words(&r, had_tree));
            Ok(())
        }
        "recipes" => recipes(&c, f).await,
        "plugin" | "plugins" => crate::plugin_cmd::run(&c, p, args).await,
        "crew" => crate::plugin_cmd::crew(&c, p, args).await,
        other => Err(CliError::said(format!("unknown command {other}"))),
    };
    done.map(|()| 0)
}

/// `wisp stop A B …`: every one tried (an unknown first id left the rest running), each said, the worst code; `--json`
/// one array of `{id, stopped}` or `{id, error}` (it printed `{}` per task, naming none) (QA 2026-11-30).
async fn stop_each(c: &Client, f: &crate::args::Flags, args: &[String]) -> Result<i32> {
    let mut code = 0;
    let mut rows = Vec::new();
    for a in args {
        let done = match sc::whole_id(c, a).await {
            Ok(id) => c.cmd("runtime.stop", json!({ "id": id })).await.map(|_| id).map_err(CliError::not_found),
            Err(e) => Err(e),
        };
        match done {
            Ok(id) => {
                if !f.json {
                    crate::say(&format!("  ✓ stopped {id}"));
                }
                rows.push(json!({ "id": id, "stopped": true }));
            }
            Err(e) => {
                if !f.json {
                    eprintln!("  ✗ {a}: {e}");
                }
                code = code.max(e.exit_code());
                rows.push(json!({ "id": a, "error": e.to_string() }));
            }
        }
    }
    if f.json {
        crate::say(&serde_json::to_string_pretty(&rows).unwrap_or_default());
    }
    Ok(code)
}

/// `--compare a[:model],b`: one task per harness, the same ask (ADR-0027: compare is reruns side by side).
#[allow(clippy::many_single_char_names)] // c, p, f as in the rest of the CLI
/// With `--wait`: the code a wait exits with, the worst of the runs' ([`sc::wait_exit`]).
async fn launch(c: &Client, p: &Parsed, args: &[String], cwd: &str, limit: Duration) -> Result<i32> {
    let f = &p.flags;
    // under a formula, `--agent` may name one of its agents: resources.overlay checks it with the formula's (ADR-0111)
    if f.formula.is_empty()
        && let Some(no) = sc::unknown_agent(c, f.agent.as_deref()).await
    {
        return Err(CliError::said(no.trim().trim_start_matches("✗ ")));
    }
    // `wisp run "<prompt>"` (one quoted argument after `run`) is that prompt, as with `--wait` (it sent "run <prompt>";
    // workflows QA rounds 12, 14)
    let prompt = match args {
        [run, one] if run == "run" && one.contains(char::is_whitespace) => one.clone(),
        _ => args.join(" "),
    };
    // a factory runs its own builders side by side (`stations.build.agents`), its own way (ADR-0114)
    if f.factory.is_some() && (f.compare.is_some() || !f.tries.is_empty()) {
        return Err(CliError::said("--factory runs its own stations: compare builders with stations.build.agents in the factory"));
    }
    if !f.tries.is_empty() {
        // Try it two ways: one harness, run B with what --try names changed (ADR-0056)
        return crate::trial_cli::launch(c, f, &prompt, cwd, limit).await;
    }
    let mut made = Vec::new();
    // `--formula f.yml` is the shell's own path (where you typed it), whatever `--cwd` names for the task
    let shell_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(cwd));
    let here = shell_dir.as_path();
    let o = crate::code::Opts::default();
    // `@Ada …`: Ada's job, as New task gives it (the app's `@` menu)
    if let Some(jobs) = crate::mention_cli::jobs(c, f, &prompt).await? {
        made = jobs;
    } else if f.compare.is_some() {
        // every run's harness, before any is made: `--compare bogus,nope` made two tasks that never started (QA
        // 2026-11-30); under a formula its agents are checked by the overlay
        if f.formula.is_empty() {
            for r in &crate::args::compare_runs(f) {
                if let Some(no) = sc::unknown_agent(c, Some(&r.agent)).await {
                    return Err(CliError::Usage(no.trim().trim_start_matches("✗ ").to_owned()));
                }
            }
        }
        // one group for the runs: the task's More then offers Compare runs (v1 compare.js, F-comp-30)
        let group = format!("g-{}", crate::services::hex(&rand::random::<[u8; 8]>()));
        for r in &crate::args::compare_runs(f) {
            let mut a = sc::launch_args(f, &prompt, cwd);
            sc::in_project(c, &mut a).await;
            a["ext"] = json!({ "wisp.runtime": { "group": group } });
            a["agent"] = json!(r.agent);
            // `--formula`: each run under it, nothing applied (ADR-0111)
            crate::tasks_cli::with_formula(c, &mut a, &f.formula, &o, here).await?;
            // each run's own model: `--model` is the `--agent` run's, never another harness's
            match (&r.model, a.as_object_mut()) {
                (Some(m), _) => a["model"] = json!(m),
                (None, Some(o)) => drop(o.remove("model")),
                (None, None) => {}
            }
            made.push(c.cmd("runtime.create", a).await?);
        }
    } else {
        let mut a = sc::launch_args(f, &prompt, cwd);
        sc::in_project(c, &mut a).await;
        let home =
            crate::services::home(std::env::var("WISP_HOME").ok().as_deref(), std::env::var_os("HOME").map(std::path::PathBuf::from));
        crate::termctx_cli::attach(c, p, &mut a, &prompt, cwd, &home).await;
        // `--formula f.yml[,g.yml]`: the same overlay `wisp run --formula` gives, nothing applied (ADR-0111)
        crate::tasks_cli::with_formula(c, &mut a, &f.formula, &o, here).await?;
        made.push(c.cmd("runtime.create", a).await?);
    }
    if !f.wait {
        let lines: Vec<String> =
            made.iter().map(|m| format!("  ◌ launched: {}  {}", s(m, "id"), crate::client::attach_cmd(s(m, "id")))).collect();
        out(f, &json!(made), &lines.join("\n"));
        return Ok(0);
    }
    // one deadline for all the runs (each waited the whole --timeout in turn), and with --json one array of them (it
    // printed a document per run, back to back) (QA 2026-11-30)
    let until = std::time::Instant::now() + limit;
    let mut code = 0;
    let mut docs = Vec::new();
    for m in &made {
        let id = s(m, "id").to_owned();
        if !f.json {
            eprintln!("  ◌ launched: {id} — waiting…");
        }
        let left = until.saturating_duration_since(std::time::Instant::now());
        let w = if f.factory.is_some() { sc::wait_factory(c, &id, left).await? } else { sc::wait(c, &id, left).await? };
        if f.json && made.len() > 1 {
            let (doc, exit) = sc::shown_doc(c, &id, w).await?;
            docs.push(doc);
            code = code.max(exit);
        } else {
            code = code.max(sc::shown(c, f, &id, Some(w)).await?);
        }
    }
    if !docs.is_empty() {
        crate::say(&serde_json::to_string_pretty(&docs).unwrap_or_default());
    }
    Ok(code)
}

/// `wisp recipes`: the declared tasks (`tasks:` in a formula; recipes are tasks with `{params}`).
async fn recipes(c: &Client, f: &crate::args::Flags) -> Result<()> {
    let list = c.cmd("automations.tasks", json!({})).await?;
    let lines: Vec<String> = list
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let params = wisp_automations_params(s(r, "prompt"));
            let prompt: String = s(r, "prompt").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
            format!("{:<24}  {:<20}  {prompt}", s(r, "name"), params)
        })
        .collect();
    out(
        f,
        &list,
        &if lines.is_empty() {
            "No declared tasks yet: add some under tasks: in a formula (wisp apply -f).".into()
        } else {
            lines.join("\n")
        },
    );
    Ok(())
}

fn wisp_automations_params(prompt: &str) -> String {
    let mut out = Vec::new();
    let mut rest = prompt;
    while let Some(a) = rest.find('{') {
        let Some(b) = rest[a..].find('}') else { break };
        out.push(rest[a..=a + b].to_owned());
        rest = &rest[a + b + 1..];
    }
    out.join(" ")
}

/// `wisp run <name> [values]` reached here: no workflow or declared task has that name, so it's a task.
#[allow(clippy::many_single_char_names)] // c, p, a, m, w as in the rest of the CLI
async fn recipe_run(c: &Client, p: &Parsed, args: &[String], cwd: &str, limit: std::time::Duration) -> Result<i32> {
    // one quoted argument is the prompt (`wisp run "add a pow function"` sent "run add a pow function"; workflows QA
    // round 12); words typed bare keep `run` (`wisp run the tests`)
    // (the line as typed: the words here are split by then)
    // (a flag's value is no word: `--timeout 30`, `--factory fc` left "30"/"fc" in and the prompt got `run …`; workflows
    // QA round 15)
    let mut typed: Vec<&String> = Vec::new();
    let mut it = p.argv.iter().skip_while(|a| *a != "run").skip(1);
    while let Some(a) = it.next() {
        if a == "--" {
            typed.extend(it.by_ref());
            break;
        }
        if a.starts_with('-') {
            let key = a.split_once('=').map_or(a.as_str(), |(k, _)| k);
            let named = key == "--factory" && it.clone().next().is_some_and(|v| crate::args::factory_name(v));
            if !a.contains('=') && (crate::args::takes_value(key) == Some(true) || named) {
                it.next();
            }
            continue;
        }
        typed.push(a);
    }
    let prompt = match typed.as_slice() {
        [one] if one.contains(char::is_whitespace) => (*one).clone(),
        _ => std::iter::once("run".to_owned()).chain(args.iter().cloned()).collect::<Vec<_>>().join(" "),
    };
    let mut a = sc::launch_args(&p.flags, &prompt, cwd);
    sc::in_project(c, &mut a).await;
    let m = c.cmd("runtime.create", a).await?;
    let id = s(&m, "id").to_owned();
    // `--wait` (and `--timeout`) as a launch reads them, a factory's to its end (it exited 0 at once; workflows QA
    // round 11)
    if p.flags.wait {
        if !p.flags.json {
            eprintln!("  ◌ launched: {id} — waiting…");
        }
        let w = if p.flags.factory.is_some() { sc::wait_factory(c, &id, limit).await? } else { sc::wait(c, &id, limit).await? };
        return sc::shown(c, &p.flags, &id, Some(w)).await;
    }
    out(&p.flags, &m, &format!("  ◌ launched: {prompt}  ({id})\n    {}", crate::client::attach_cmd(&id)));
    Ok(0)
}

/// `wisp stop <id>`: a task that already ended says so, nothing ran to stop (it said "✓ stopped"; workflows QA round
/// 14); `--json` names the task, as `stop A B` does (it echoed the empty reply, `{}`; QA 2026-11-30).
async fn stop(c: &Client, f: &crate::args::Flags, args: &[String]) -> Result<()> {
    let id = sc::whole_id(c, need(args.first(), "session id")?).await?;
    let was = c.cmd("runtime.get", json!({ "id": id })).await.map_err(CliError::not_found)?;
    if !matches!(s(&was, "state"), "running" | "waiting") {
        let said = format!("  nothing to stop: {id} isn't running ({})", s(&was, "state"));
        out(f, &json!({ "id": id, "stopped": false, "state": s(&was, "state") }), &said);
        return Ok(());
    }
    c.cmd("runtime.stop", json!({ "id": id })).await.map_err(CliError::not_found)?;
    out(f, &json!({ "id": id, "stopped": true }), "  ✓ stopped");
    Ok(())
}

/// `wisp held <id> start|without|skip`: a turn held before it started (audit D4: the only way was `wisp runtime
/// release <id> <turn-id> <action>`, its turn dug out of `runtime.turns`).
async fn held(c: &Client, f: &crate::args::Flags, args: &[String]) -> Result<()> {
    let id = need(args.first(), "session id")?;
    let action = args.get(1).map(String::as_str).filter(|a| crate::args::HELD_ACTIONS.contains(a)).ok_or_else(|| {
        CliError::Usage(format!("wisp held {id} start|without|skip{}", args.get(1).map_or(String::new(), |a| format!(": not {a}"))))
    })?;
    let r = c.cmd("runtime.held", json!({ "id": id, "action": action })).await?;
    let said = match action {
        "start" => "  ✓ started",
        "without" => "  ✓ started without the repo's own programs",
        _ => "  ✓ skipped",
    };
    out(f, &r, said);
    Ok(())
}

/// What `wisp merge` did, as the page's toast says it (audit D9: only "✓ merged"): the PR, your local base branch, and
/// what became of the worktree (kept, and why, or removed).
pub fn merged_words(r: &Value, had_tree: bool) -> String {
    let n = r.pointer("/pr/number").and_then(Value::as_u64).map_or_else(String::new, |n| format!(" PR #{n}"));
    let mut lines = vec![format!("  ✓ merged{n}")];
    let kept: Vec<&str> = r.get("kept").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    // ship appends each kept note to the sync's text too (the event's readers see only that): said once, on its own line
    // (QA 2026-12-02: the worktree line came twice)
    let text = kept.iter().fold(r.pointer("/sync/text").and_then(Value::as_str).unwrap_or_default().to_owned(), |t, k| t.replace(k, ""));
    if let Some(t) = Some(text.trim()).filter(|t| !t.is_empty()) {
        let mark = if r.pointer("/sync/ok").and_then(Value::as_bool) == Some(false) { "!" } else { "·" };
        lines.push(format!("  {mark} {t}"));
    }
    if kept.is_empty() {
        // ship's tidy after a merge deletes the branch, here and on the remote (audit F orchestration F1: this said the
        // branch stays, which is the archive tidy's rule)
        if had_tree {
            lines.push("  · The worktree and its branch were removed, here and on the remote.".to_owned());
        }
    } else {
        lines.extend(kept.iter().map(|k| format!("  · {k}")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod merged_tests {
    use super::merged_words;
    use serde_json::json;

    /// Audit D9: the CLI said only "✓ merged"; it says what the toast says. Audit F orchestration F1: the branch is
    /// deleted with the worktree (ship's tidy), so it never says the branch stays.
    #[test]
    fn merge_says_the_pr_your_base_branch_and_the_worktree_audit_d9() {
        let r = json!({ "pr": { "number": 3 }, "sync": { "ok": true, "text": "Local main is up to date with origin/main." } });
        assert_eq!(
            merged_words(&r, true),
            "  ✓ merged PR #3\n  · Local main is up to date with origin/main.\n  · The worktree and its branch were removed, here and on the remote."
        );
        let kept = json!({ "pr": { "number": 1 }, "sync": { "ok": false, "text": "Local main has commits of its own." }, "kept": ["The worktree /w was kept: it has 1 uncommitted change."] });
        assert_eq!(
            merged_words(&kept, true),
            "  ✓ merged PR #1\n  ! Local main has commits of its own.\n  · The worktree /w was kept: it has 1 uncommitted change."
        );
        assert_eq!(merged_words(&json!({ "pr": { "number": 2 } }), false), "  ✓ merged PR #2", "in place: nothing about a worktree");
        // as ship answers: the kept note on the sync's text too, said once (QA 2026-12-02)
        let both = json!({ "pr": { "number": 1 }, "sync": { "ok": true, "text": "Local main is up to date with origin/main. The worktree /w was kept: it has 1 uncommitted change." }, "kept": ["The worktree /w was kept: it has 1 uncommitted change."] });
        assert_eq!(
            merged_words(&both, true),
            "  ✓ merged PR #1\n  · Local main is up to date with origin/main.\n  · The worktree /w was kept: it has 1 uncommitted change."
        );
        let only = json!({ "pr": { "number": 1 }, "sync": { "ok": true, "text": "The worktree /w was kept: it has 1 uncommitted change." }, "kept": ["The worktree /w was kept: it has 1 uncommitted change."] });
        assert_eq!(merged_words(&only, true), "  ✓ merged PR #1\n  · The worktree /w was kept: it has 1 uncommitted change.");
    }
}
