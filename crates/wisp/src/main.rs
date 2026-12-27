//! `wisp`: the one binary (ADR-0013). Parses the command line, then starts only what the command
//! needs: a scripted command talks to the running wisp, `serve` (and the default with nothing
//! running) runs the kernel and the edge here.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod args;
mod attach;
#[cfg(test)]
mod ci_tests;
mod cli;
mod client;
mod cloud_cli;
mod code;
mod commands;
mod context_text;
mod create_ask;
mod create_cli;
mod create_hook;
mod create_hub;
mod create_signin;
mod debug_said;
mod desktop;
mod events_cli;
mod extras;
mod folder;
mod fresh_cli;
mod grid_cli;
mod grid_init;
mod groups;
mod history_cli;
mod hook_cli;
mod hub_cli;
mod hub_sso_cli;
mod mcp_signin;
mod mcp_stdio;
mod mcp_tasks;
mod mention_cli;
mod notes_cli;
mod offload_cli;
mod own_box;
mod pad_cli;
mod plugin_cmd;
mod presets;
mod repo_cli;
mod said;
mod sandbox_dest_cli;
mod scripted;
mod secret_cli;
mod self_name;
mod serve;
mod services;
mod settings_store;
mod share_cli;
mod show_words;
mod socket;
mod tasks_cli;
mod termctx_cli;
mod trial_cli;
mod trigger_cli;
mod trim;
mod tui;
mod update_cli;
mod v1_formula;
mod words;
mod ws;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use args::{Action, Parsed};
use client::{CliError, Client, Result};
use scripted::say;
use serde_json::{Value, json};

fn main() {
    // before any thread: glibc's arenas are made per thread (ADR-0087)
    #[cfg(feature = "proc")]
    wisp_proc::tune_heap();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    // Claude Code's Bash hook runs on every command: answer before the runtime starts (ADR-0079)
    if offload_cli::fast_path(&argv) {
        return;
    }
    let user_home = services::user_home().unwrap_or_else(|| PathBuf::from("."));
    // the CLI's folder as every path in wisp is spelled (ADR-0071): `wisp "task"` in `C:\Users\RUNNER~1\…` runs in
    // the folder its project stores as `C:\Users\runneradmin\…`
    let cwd = services::plain(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let parsed = match args::parse(&argv, std::env::var("WISP_PORT").ok().as_deref(), &user_home, &cwd) {
        Ok(p) => p,
        // a usage error (`--limit abc`, `--port` with no value): said, exit 2 as every usage error
        Err(e) => {
            eprintln!("  ✗ {e}");
            std::process::exit(cli::USAGE_EXIT)
        }
    };
    words::remember_line(&parsed.argv, &parsed.words);
    match parsed.action {
        // `--json` (before or after `--version`): one JSON document, as every command gives it (QA 2026-11-30)
        Action::Version => return say(&version_words(argv.iter().any(|a| a == "--json"))),
        Action::Help => return say(args::HELP),
        Action::Run => {}
    }
    init_tracing();
    let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(worker_threads()).enable_all().build() {
        Ok(rt) => rt,
        Err(e) => die(&format!("runtime: {e}")),
    };
    let code = rt.block_on(run(parsed, &user_home, &cwd));
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    std::process::exit(code);
}

/// A dev tool shares the machine: a few workers are plenty (the blocking pool does compression).
fn worker_threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4))
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("WISP_LOG").unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).try_init();
}

fn die(msg: &str) -> ! {
    eprintln!("  ✗ {msg}");
    std::process::exit(1)
}

async fn run(p: Parsed, user_home: &Path, cwd: &Path) -> i32 {
    match dispatch(&p, user_home, cwd).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("  ✗ {e}");
            e.exit_code()
        }
    }
}

async fn dispatch(p: &Parsed, user_home: &Path, cwd: &Path) -> Result<i32> {
    // first, before anything answers, starts or writes: `--host` anywhere but serve was silently ignored
    if let Some(said) = words::host_refused(p) {
        eprintln!("  ✗ {said}");
        return Ok(cli::USAGE_EXIT);
    }
    let home = services::home(std::env::var("WISP_HOME").ok().as_deref(), Some(user_home.to_owned()));
    let f = &p.flags;
    let cwd_s = f.cwd.clone().unwrap_or_else(|| cwd.to_owned()).display().to_string();
    // scripted commands go to the advertised wisp unless --port was given
    let port = if f.port_given { f.port } else { client::discover(&home).unwrap_or(f.port) };
    // `--on <machine>`: every command from here runs on that peer (ADR-0041)
    if let Some(m) = &f.on
        && !(f.on_after_words && verb_owns_on(p, &home, port).await)
    {
        client::set_on(m);
    }
    if let Some(slip) = here_only(p).or_else(|| mcp_slip(p)).or_else(|| live_json(p)).or_else(|| no_json(p)) {
        eprintln!("  ✗ {slip}");
        return Ok(cli::USAGE_EXIT);
    }
    let rest = p.words.get(1..).unwrap_or_default();
    // a task this terminal left running that finished, asks or failed: one line before anything else
    if !matches!(p.command, Some("serve" | "mcp" | "grid" | "desktop" | "completions" | "sdk")) && Client::new(port).serves(&home).await {
        attach::notices(&Client::new(port), &home).await;
    }
    // `wisp import --help` (audit I IS10), `wisp destroy --help` (audit H1): the usage before any command runs; then a
    // built-in verb path its arm didn't take
    if let Some(code) = asked_help(p, &home, port).await.or_else(|| misused_verb_path(p, true)) {
        return Ok(code);
    }
    if let Some(code) = as_code(p, port, f.cwd.as_deref().unwrap_or(cwd), &home).await? {
        return Ok(code);
    }
    // the catalogue `live` read for words it didn't take, for `not_a_task` (read once)
    let mut cat = None;
    if let Some(code) = live(p, &home, port, &mut cat).await? {
        return Ok(code);
    }
    if f.help {
        say(args::HELP);
        return Ok(0);
    }
    if p.command.is_none()
        && let Some(code) = not_a_task(p, home.as_path(), port, cat).await
    {
        return Ok(code);
    }
    // a prompt with a flag no launch takes (`wisp "fix it" --mdoe plan`, audit H2) or a bad --mode/--effort/--model:
    // refused, nothing launched
    if let Some((said, code)) = launch_refusal(p, port).await {
        eprintln!("  ✗ {said}");
        return Ok(code);
    }
    // a group command with a verb it doesn't have (`wisp plugin frob`, `wisp mcp start`): its verbs, exit 2
    // a group that routed as a command (`mcp`, `skill`, `plugin`): its next word decides, however many follow (`wisp
    // mcp foo bar` would serve on stdin)
    if p.command.is_some()
        && let Some(u) = words::unknown_verb(&p.words[..p.words.len().min(2)], p.literal, &[])
    {
        eprintln!("{}", u.said(&p.words));
        return Ok(cli::USAGE_EXIT);
    }
    // a built-in verb path its arm didn't take (`computer on --try x`) is that command misused, never a task
    if let Some(code) = misused_verb_path(p, false) {
        return Ok(code);
    }
    setup_slip(p).or_else(|| lone_launch_flags(p)).map_or(Ok(()), |said| Err(CliError::Usage(said)))?;
    match p.command {
        Some("grid") => return extras::grid(&p.argv),
        Some("mcp") => return repo_cli::mcp(&p.argv, cwd, port).await,
        Some("skill") => {
            extras::skill(p.words.get(1).map(String::as_str), f, user_home, cwd)?;
            if p.words.get(1).map(String::as_str) == Some("install") {
                return repo_cli::skill_install(&p.argv, cwd);
            }
        }
        // this home's wisp already up (on this port, or on the one its server.json names): that one, never a refusal
        Some("serve") => match already_serving(&home, f.port).await {
            Some(url) => eprintln!("\n  ◌ wisp is already running at {url}\n"),
            None => serve_here(&home, f.port, f.host.as_deref(), false, None).await?,
        },
        Some("desktop") => {
            desktop::desktop(&home, user_home, port, desktop::reach(port, &home).await?, true).await?;
        }
        Some("plugin" | "plugins") if rest.first().map(String::as_str) == Some("new") => {
            let name = scripted::need(rest.get(1), "a plugin name")?;
            let dir = plugin_cmd::new_plugin(&home, name)?;
            let id = format!("user.{}", dir.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
            say(&format!("  ✓ {}\n    edit wisp-plugin.json, then: wisp plugin enable {id}", dir.display()));
            // listed at once, off (setup audit F18: `wisp plugin` and Settings → Plugins showed nothing until enabled)
            if let Ok(c) = Client::connect(port, false).await
                && let Err(e) = c.cmd("plugins.setEnabled", json!({ "id": id, "enabled": false })).await
            {
                eprintln!("  ◌ {id} isn't listed yet: {e}");
            }
        }
        // `-C dir` is where the folder is, as the parser looked; `~` is the user's home
        Some("add") => add(user_home, port, p.words.get(1), f.cwd.as_deref().unwrap_or(cwd), f.cwd.is_some()).await?,
        // `wisp run the tests`: no recipe of that name, so a prompt, launched as every prompt is (its title, attached in
        // a terminal; QA round 12 #2 printed the id where the title goes)
        // `wisp run foo`, no recipe or workflow of that name: one stray word is a slip (QA round 15 #2); more is a prompt
        Some("run") if p.words.len() == 2 && p.literal == args::Literal::No && !p.words[1].contains(char::is_whitespace) => {
            eprintln!("  ✗ {}\n{}", words::run_miss(&p.words[1]), words::usage("run"));
            return Ok(cli::USAGE_EXIT);
        }
        Some("run") if !(f.json || f.wait || !f.tries.is_empty() || f.compare.is_some()) => {
            return launch_and_open(p, &home, port, &cwd_s).await;
        }
        // `wisp wait` and `--wait` exit with how the task ended (`scripted::wait_exit`)
        Some(cmd) => return commands::run(p, cmd, rest, &cwd_s, port).await,
        None if !p.words.is_empty() && (f.json || f.wait || !f.tries.is_empty() || f.compare.is_some()) => {
            return commands::run(p, "launch", &p.words, &cwd_s, port).await;
        }
        None if !p.words.is_empty() => return launch_and_open(p, &home, port, &cwd_s).await,
        None => desktop::open(&home, user_home, port, f.open, f.browser).await?,
    }
    Ok(0)
}

/// QA round 9 #1 (`wisp computer on --grid …` started a task): words that start with a built-in verb path are that
/// command. `flags`: refuse a flag it doesn't take, before anything runs; else (past every arm, on the launch path)
/// refuse whatever it was given. Either way its usage, exit 2. None: not a verb path, or after `--` (a task on purpose).
/// `wisp <built-in> … --help` ([`words::asked_help`]): its usage, exit 0, before any command runs, whatever words
/// follow (audit I IS10, H1). A group's or a command's that's also a plugin's is `wisp help <it>` (audit G GS10, M5);
/// a plugin verb's (`wisp crew create --help`) is that verb's own, in `live`. The catalogue is read without starting
/// wisp (audit M3): the running one's, else the one it last left here, else the usage alone. None: not asked.
async fn asked_help(p: &Parsed, home: &Path, port: u16) -> Option<i32> {
    let usage = match words::asked_help(&p.words, p.literal, p.flags.help)? {
        words::AskedHelp::Usage(u) => u,
        words::AskedHelp::Catalogue => {
            let first = &p.words[0];
            let found = quiet_catalogue(home, port, None).await;
            if p.words.len() >= 2
                && let Some((cat, running)) = &found
                && let Some((v, _)) = cat.resolve(&p.words)
            {
                // a verb of its plugin: its flags; one listed before its plugin woke has none yet, and `live` wakes it
                if *running && v.info.args.is_none() && p.command.is_none() {
                    return None;
                }
                say(&wisp_cli_core::verbs::help_verb(v));
                return Some(0);
            }
            let one = found.as_ref().filter(|_| p.words.len() == 1).and_then(|(cat, _)| cli::help_one(cat, first));
            one.or_else(|| words::documented(first)).unwrap_or_else(|| words::usage(first))
        }
    };
    say(&usage);
    Some(0)
}

/// The catalogue for help and refusals, never starting wisp (audit M3: `wisp serve --bogus` started a background
/// daemon to say serve's usage): the running wisp's (`first`: only what [`cli::shown_for`] reads for it; None: all
/// [`cli::shown`] offers), else the one the last read left in `home`. `true`: from the running wisp.
/// `--json` on a live view in the terminal (`attach`, `show --watch`): its text went to stdout (QA 2026-11-30); a script
/// waits for the task or watches the list.
fn live_json(p: &Parsed) -> Option<String> {
    let live = matches!(p.command, Some("attach")) || (p.command == Some("show") && p.flags.watch);
    (live && p.flags.json && p.literal == args::Literal::No).then(|| {
        format!("wisp {} follows a task live in the terminal: for JSON, wisp wait <task> --json or wisp ls --watch --json", p.words[0])
    })
}

/// `--json` on a command with no JSON form (`graph` is Graphviz; `workspace`, `init`, `fmt`, `add`, `hook`, `secret` say lines): refused
/// rather than text on stdout a script then fails to parse (QA 2026-11-30). In a command's shape only: a prompt that
/// starts with the word is a prompt.
fn no_json(p: &Parsed) -> Option<String> {
    const ANSWERS_JSON: [&str; 6] = ["export", "version", "usage", "update", "schema", "shares"];
    let first = p.words.first()?.as_str();
    // followed by flags only counts too (`fmt --check --json` printed nothing on stdout)
    let flags_only = p.words[1..].iter().all(|w| w.starts_with('-'));
    // `add`, `hook`, `secret` say lines too (`secret rm NOPE --json` printed "✓ NOPE is removed"; QA 2026-11-30)
    // a group or plugin's name alone lists its verbs as text, as `help` and `skill` print theirs, and `history export`
    // writes JSONL (several documents) (QA 2026-11-30, round 24); one word that names no command is no task either
    // (wisp's own one-word commands that answer --json are theirs: `export`, `version`, `usage`, `update` …)
    let alone = p.words.len() == 1
        && p.command.is_none()
        && !first.contains(char::is_whitespace)
        && !ANSWERS_JSON.contains(&first)
        // `wisp events` is `events tail`, which answers --json (QA round 59)
        && first != "events"
        && (words::is_group(first) || !words::known(first))
        // a slip of a command says what was meant, which helps more (`wisp tsks --json`: did you mean wisp tasks?)
        && !matches!(words::not_a_task(&p.words, p.literal, &[]), Some(words::NotATask::Near(_)));
    let shaped = matches!(first, "graph" | "fmt" | "init") && flags_only
        || matches!(first, "workspace" | "hook" | "hooks" | "secret" | "secrets") && p.words.len() <= 3
        || matches!(first, "help" | "skill")
        || first == "history" && p.words.get(1).is_some_and(|w| w == "export")
        || p.command == Some("add")
        // scripts and type files, and a group's `help` (QA round 27: `completions zsh --json` printed the script)
        || matches!(p.command, Some("completions" | "sdk"))
        // a server, the MCP stdio loop, the app: no JSON document (`serve --json` started the server; QA round 54)
        || matches!(p.command, Some("serve" | "mcp" | "desktop" | "tui"))
        || first == "shell-init" && p.words.len() <= 2
        // a bundle or a link opens as lines and a choice (`open x.wisp-task --json` printed text; QA round 30)
        // (its own flags among the words: `open x.wisp-task --run --json` printed text, round 33)
        || first == "open" && opened_bundle(&p.words)
        || p.words.len() == 2 && p.words[1] == "help" && words::known(first)
        || alone;
    (p.flags.json && shaped && p.literal == args::Literal::No).then(|| format!("wisp {first} has no --json form"))
}

/// wisp's version, or `{"version": …}` for `--json`.
fn version_words(json: bool) -> String {
    if json { serde_json::json!({ "version": serve::VERSION }).to_string() } else { serve::VERSION.to_owned() }
}

/// What `wisp mcp` was given that it can't take. It takes `--repo <dir>` only: any other flag is a slip (`wisp mcp
/// tools --x` served on).
fn mcp_slip(p: &Parsed) -> Option<String> {
    if p.command != Some("mcp") {
        return None;
    }
    let bad = words::stray_flag("mcp", &["--repo"], &p.argv)?;
    Some(format!("wisp mcp doesn't take {bad}\n{}", words::usage("mcp")))
}

/// `--on <machine>` on a command that is this computer's own: refused, never run here as if it ran there (QA
/// 2026-11-30). `wisp mcp --on box` served here, so an editor set up that way acted on the wrong computer; `wisp
/// plugin new --on box` made the plugin here and listed it on box (so nowhere); `wisp --on box`, `desktop`, `serve`
/// opened or started this wisp; `wisp machines … --on box` listed and changed this computer's machines.
fn here_only(p: &Parsed) -> Option<String> {
    let on = p.flags.on.as_ref().filter(|_| p.literal == args::Literal::No)?;
    let first = p.words.first().map(String::as_str);
    let what = match (p.command, first) {
        (Some("mcp"), _) => "wisp mcp serves this computer's wisp: set your editor up on {on} (wisp mcp there)",
        (Some("serve" | "desktop"), _) | (None, None) => "wisp opens this computer's wisp: open it on {on}, or use --on with a command",
        (Some("plugin" | "plugins"), _) if p.words.get(1).map(String::as_str) == Some("new") => {
            "wisp plugin new makes the plugin on this computer: run it on {on}"
        }
        (_, Some("machines")) => "wisp machines is this computer's list of machines: drop --on {on}",
        // this computer's own setup: `--on box hook install` put the hook in this repo, `skill install` wrote ~/.claude
        // here, `computer status` said this computer's (QA 2026-11-30, round 22)
        // `import` reads this computer's file and folder: on another machine it mixed both (QA round 55)
        (_, Some(c @ ("hook" | "hooks" | "skill" | "computer" | "cloud" | "accounts" | "version" | "shell-init" | "import")))
            if p.words.len() <= 3 =>
        {
            return Some(format!("wisp {c} works on this computer: run it on {on}"));
        }
        // this repo's tracked history (`.wisp/tasks`): `--on bee ls --repo` listed this computer's (QA round 56)
        (_, Some(c @ ("ls" | "list" | "tasks"))) if p.argv.iter().any(|a| matches!(a.as_str(), "--repo" | "--touching" | "--tracked")) => {
            return Some(format!("wisp {c} --repo|--touching|--tracked reads this repo's history: run it on {on}"));
        }
        // this computer's repo and its .wisp/: `wisp --on box init` wrote files here (QA 2026-11-30)
        // (by its first word: they route as code verbs; in a command's shape, so `init the database schema` stays a prompt)
        (_, Some(c @ ("init" | "fmt" | "blame" | "track" | "untrack" | "log" | "tasks" | "workspace")))
            if p.words.len() <= if c == "workspace" { 3 } else { 2 } =>
        {
            return Some(format!("wisp {c} works on this computer's repo, not {on}'s: run it on {on}"));
        }
        _ => return None,
    };
    Some(what.replace("{on}", on))
}

/// Whether the words name a generated verb with an `on` field of its own (`automations trigger switch`, `accounts
/// watch ask`, `grid-client computer`, `crew create`): its `--on` after the words is its own, read from argv by the
/// verb, not the machine to run on. A fixed list of four verbs missed the rest: `--on false` was "no machine false"
/// and the verb couldn't be run at all (QA 2026-11-30). The catalogue as the running wisp lists it, else as it was
/// last left here; a verb listed before its plugin woke is asked for again, woken.
async fn verb_owns_on(p: &Parsed, home: &Path, port: u16) -> bool {
    if p.command.is_some() || p.literal != args::Literal::No {
        return false;
    }
    let Some((cat, running)) = quiet_catalogue(home, port, None).await else { return false };
    let Some((v, _)) = cat.resolve(&p.words) else { return false };
    if v.info.args.is_some() || !running {
        return v.spec.field("on").is_some();
    }
    let Ok(c) = Client::connect(port, false).await else { return false };
    let Ok(list) = c.cmd("cli.catalogue", json!({ "wake": v.info.id })).await else { return false };
    let Ok(list) = serde_json::from_value::<Vec<wisp_kernel::CommandInfo>>(list) else { return false };
    wisp_cli_core::verbs::Catalogue::new(list).by_id(&v.info.id).is_some_and(|w| w.spec.field("on").is_some())
}

async fn quiet_catalogue(home: &Path, port: u16, first: Option<&String>) -> Option<(wisp_cli_core::verbs::Catalogue, bool)> {
    if let Ok(c) = Client::connect(port, false).await
        && let Ok(full) = cli::catalogue(&c, home).await
    {
        let cat = match first {
            Some(_) => cli::shown_for(&c, full, first).await,
            None => cli::shown(&c, full).await,
        };
        return Some((cat, true));
    }
    cli::cached(home).map(|cat| (cat, false))
}

fn misused_verb_path(p: &Parsed, flags: bool) -> Option<i32> {
    if p.literal == args::Literal::Task || p.command.is_some() {
        return None;
    }
    // `wisp update --help`: a group alone with --help is `wisp help update`, never the command (it ran a check); `live`
    // answers it with the catalogue, as `wisp help` does (audit G GS10)
    if flags && p.flags.help && p.words.len() == 1 {
        return None;
    }
    let Some((cmd, verb)) = words::verb_path(&p.words) else {
        // past every arm, a built-in group's line its own command refused (`wisp sdk types`, `wisp crew ls extra`)
        let first = p.words.first().filter(|_| !flags && words::group_line(&p.words))?;
        eprintln!("  ✗ wisp {} isn't a {first} command", p.words.join(" "));
        eprintln!("{}", words::usage(first));
        return Some(cli::USAGE_EXIT);
    };
    if flags && p.flags.help {
        // `wisp computer on --help` is its usage, never the command
        say(&words::usage(cmd));
        return Some(0);
    }
    if flags {
        let bad = words::bad_flag(&p.words, &p.argv)?;
        eprintln!("  ✗ wisp {cmd} {verb} doesn't take {bad}");
    } else if p.words.len() > 2 {
        eprintln!("  ✗ wisp {cmd} {verb} doesn't take {}", p.words[2..].join(" "));
    } else {
        eprintln!("  ✗ wisp {cmd} {verb} needs more");
    }
    eprintln!("{}", words::usage(cmd));
    Some(cli::USAGE_EXIT)
}

/// Words on the launch path that aren't a task (`wisp tasks`, `wisp tsks`, `wisp runtime`): what they
/// say instead and the exit code; None: launch them. The catalogue is read only when the word isn't one
/// of the CLI's own (a plugin's name, or a typo of one).
async fn not_a_task(p: &Parsed, home: &Path, port: u16, mut cat: Option<wisp_cli_core::verbs::Catalogue>) -> Option<i32> {
    let first = p.words.first()?;
    // `wisp held x start`, `wisp merge x`: a task's command naming no task, never a prompt (nothing is launched)
    if let Some(w) = words::no_task(&p.words, p.literal) {
        // the way out every slip has (QA round 15): the words as a prompt
        let all = p.words.join(" ").replace('"', "\\\"");
        let wo = words::hint_head();
        eprintln!("  ✗ no task {w}\n  To start a task with these words: {wo} -- \"{all}\"   (or quote them as one: {wo} \"{all}\")");
        return Some(cli::USAGE_EXIT);
    }
    // a built-in group and another word (`wisp crew start`): its plugin verbs too, to name them
    let maybe_group = p.words.len() >= 2 && p.literal != args::Literal::Task && words::is_group(first);
    // read without starting wisp (audit M3: `wisp serve --bogus` started a background daemon to refuse it), and never
    // for a built-in no plugin adds verbs to: nothing answering, the built-in usage says it
    if cat.is_none()
        && !words::OWN_HELP.contains(&first.as_str())
        && ((words::command_shaped(&p.words, p.literal) && (!words::known(first) || words::is_group(first)))
            || maybe_group
            // a capitalised plugin name before its verb (`Runtime list`): its catalogue says (QA round 44)
            // and a short line at all: a plugin's name typed wrong before its verb (`machiens ls`, `gaol set last`)
            // launched (round 56); the catalogue says
            || (2..=4).contains(&p.words.len()))
    {
        cat = quiet_catalogue(home, port, Some(first)).await.map(|(c, _)| c);
    }
    let paths: Vec<Vec<String>> = cat
        .as_ref()
        .map(|c| c.verbs.iter().map(|v| std::iter::once(v.plugin.clone()).chain(v.words.iter().cloned()).collect()).collect())
        .unwrap_or_default();
    // QA round 10 #1: `wisp computer start` is a command typed wrong, never a task
    if let Some(u) = words::unknown_verb(&p.words, p.literal, &paths) {
        eprintln!("{}", u.said(&p.words));
        return Some(cli::USAGE_EXIT);
    }
    let plugins: Vec<String> = cat.as_ref().map(|c| c.plugins().iter().map(|(p, _)| (*p).to_owned()).collect()).unwrap_or_default();
    // a plugin's name in another case before one of its verbs (`wisp Runtime stop <id>` launched; QA round 44)
    let lower = plugin_line(&p.words, &plugins);
    // a short line only: `account login page needs a redesign for mobile users` was refused as `accounts login` (QA
    // round 57)
    // (three words at most: `Git status shows nothing`, `issue list is empty` are prompts; QA round 58)
    if p.literal == args::Literal::No
        && p.words.len() <= 3
        && *first != lower[0]
        && plugins.contains(&lower[0])
        && cat.as_ref().is_some_and(|c| c.resolve(&lower).is_some())
    {
        // the plugin's name only: a whole line would drop `--on`/`-C` and act here (QA round 45)
        eprintln!(
            "  ✗ wisp {} isn't a command: did you mean wisp {} {} …?   (a task that says this: {} -- {})",
            p.words.join(" "),
            lower[0],
            lower.get(1).map_or("", String::as_str),
            words::hint_start(&p.argv, &p.words),
            words::hint_tail(&p.argv, &p.words)
        );
        return Some(cli::USAGE_EXIT);
    }
    match words::not_a_task(&p.words, p.literal, &plugins)? {
        // a short id typed short after a verb that takes a task (`show 0123abcd`): no task by that id, as `resume`
        // says (it printed the verb's usage, exit 2; QA round 59)
        words::NotATask::Usage(w) if p.words.len() == 2 && short_id(&p.words[1]) && words::takes_task(&w) => {
            eprintln!("  ✗ no task {}: a task's id is 12 characters or more (wisp ls shows them)", p.words[1]);
            Some(cli::NOT_FOUND)
        }
        words::NotATask::Usage(w) => {
            // the flag it doesn't take, said (`blame a.rs:1 --bogus` printed only the usage; QA round 59)
            if let Some(bad) = p.strays.first() {
                eprintln!("  ✗ wisp {w} doesn't take {bad}");
            }
            eprintln!("{}", words::usage(&w));
            Some(cli::USAGE_EXIT)
        }
        words::NotATask::Plugin(w) => {
            // a flag before its verb names no verb (`wisp git --path . status` listed the verbs, exit 0; QA round 38)
            let flagged = p.argv.iter().skip_while(|a| **a != w).skip(1).any(|a| a.starts_with('-'));
            if flagged && p.words.len() > 1 || !p.strays.is_empty() {
                let help = cat.as_ref().and_then(|c| wisp_cli_core::verbs::help_plugin(c, &w)).unwrap_or_default();
                eprintln!("  ✗ wisp {w}: its verb first, then the flags (wisp {w} <verb> --flag …)\n{help}");
                Some(cli::USAGE_EXIT)
            } else if let Some(h) = cat.as_ref().and_then(|c| wisp_cli_core::verbs::help_plugin(c, &w)) {
                say(&h);
                Some(0)
            } else {
                eprintln!("{}", words::usage(&w));
                Some(cli::USAGE_EXIT)
            }
        }
        words::NotATask::Near(w) => {
            let line = words::hint_tail(&p.argv, &p.words);
            eprintln!(
                "  ✗ wisp {line} isn't a command: did you mean wisp {w}?   (a task that says this: {} -- {line})",
                words::hint_start(&p.argv, &p.words)
            );
            Some(cli::USAGE_EXIT)
        }
        words::NotATask::Instead(said) => {
            let line = words::hint_tail(&p.argv, &p.words);
            // in a wisp checkout, `npm run doctor` is the one that checks it (AGENTS.md)
            let said = if first == "doctor" && wisp_checkout(p.flags.cwd.clone()).is_some() {
                "npm run doctor (checks this checkout)".to_owned()
            } else {
                said
            };
            eprintln!(
                "  ✗ wisp {line} isn't a command: did you mean {said}?   (a task that says this: {} -- {line})",
                words::hint_start(&p.argv, &p.words)
            );
            Some(cli::USAGE_EXIT)
        }
        words::NotATask::Unknown(w) => {
            eprintln!(
                "  ✗ wisp {w} isn't a command: wisp help lists them   (a task that says this: {} -- {})",
                words::hint_start(&p.argv, &p.words),
                words::hint_tail(&p.argv, &p.words)
            );
            Some(cli::USAGE_EXIT)
        }
    }
}

/// The wisp checkout this folder is in (`tools/doctor.ts` beside `crates/wisp`), if any.
fn wisp_checkout(cwd: Option<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    let here = cwd.or_else(|| std::env::current_dir().ok())?;
    here.ancestors().find(|d| d.join("tools/doctor.ts").is_file() && d.join("crates/wisp").is_dir()).map(Path::to_path_buf)
}

/// Whether `word` could be a plugin's first word (`crew`, `runtime`, `grid-client`).
fn plugin_word(word: &str) -> bool {
    word.len() <= 32
        && word.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// The commands that follow a topic or read the catalogue (ADR-0022); None: not one of them.
/// wisp as code (ADR-0026, ADR-0027): apply, diff, validate, schema, export; task spec/export/formula,
/// rerun, run -f, run <workflow|task>. None: the words aren't one of them.
async fn as_code(p: &Parsed, port: u16, cwd: &Path, home: &Path) -> Result<Option<i32>> {
    // `rerun`/`resume`/`run` run here, before dispatch's own check: theirs first (`rerun --effort bogus` stored it)
    if words::steering(p).is_some()
        && let Some((said, code)) = launch_refusal(p, port).await
    {
        eprintln!("  ✗ {said}");
        return Ok(Some(code));
    }
    code_verbs(p, port, cwd, home).await
}

/// [`as_code`]'s commands.
/// `wisp plan|apply|…` with no `.wisp/` here, nor up to the repo's top, and no `-f`.
fn no_folder(verb: &str) -> CliError {
    CliError::Usage(format!("wisp {verb}: no .wisp/ here (looked up to the repo's top): wisp init sets one up, or wisp {verb} -f <file>"))
}

/// An id's first characters typed alone (`0123abcd`): 6 to 11 hex digits, one at least a digit.
fn short_id(w: &str) -> bool {
    (6..12).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_hexdigit()) && w.bytes().any(|b| b.is_ascii_digit())
}

/// The folder `ls --repo <dir>` names: relative to `-C`, and one that's there (a missing one listed this repo;
/// QA round 58).
fn repo_dir(p: &Parsed, cwd: &Path) -> Result<Option<String>> {
    let Some(d) = p.argv.iter().skip_while(|a| *a != "--repo").nth(1).filter(|d| !d.starts_with('-')) else {
        return Ok(None);
    };
    let d = p.flags.cwd.clone().unwrap_or_else(|| cwd.to_owned()).join(d);
    if !d.is_dir() {
        return Err(CliError::Usage(format!("--repo {}: no such folder", d.display())));
    }
    Ok(Some(d.display().to_string()))
}

async fn code_verbs(p: &Parsed, port: u16, cwd: &Path, home: &Path) -> Result<Option<i32>> {
    let words = &p.words;
    let Some(first) = words.first().map(String::as_str) else { return Ok(None) };
    if p.literal == args::Literal::Task {
        return Ok(None);
    }
    let o = command_opts(p, first)?;
    if let Some(code) = areas(first, p, &o, port, cwd).await? {
        return Ok(Some(code));
    }
    if let Some(code) = shared_and_cloud(first, p, &o, port, cwd).await? {
        return Ok(Some(code));
    }
    let connect = || Client::connect(port, true);
    let code = match first {
        // the whole folder, never a target: the words after it were dropped, so `wisp destroy projects.p1 --yes` removed
        // every declared resource, and `wisp plan the migration` planned instead of launching (QA 2026-11-30)
        "apply" | "diff" | "validate" | "plan" | "destroy" if !o.files.is_empty() || folder::folder(&o, cwd).is_some() => {
            match folder_words(first, &o.words) {
                FolderWords::Run => code::apply(&connect().await?, first, &o, cwd).await?,
                FolderWords::Refuse(said) => return Err(CliError::Usage(said)),
                FolderWords::Prompt => return Ok(None),
            }
        }
        // no folder to work on: said (it printed a usage line; workflows QA round 22); words after it are a prompt
        "apply" | "diff" | "validate" | "plan" | "destroy" if o.words.is_empty() => return Err(no_folder(first)),
        // a prompt that starts with init (`wisp init the database schema`) stays one; a flag goes to init, which refuses
        // the ones it doesn't take (`wisp init auto --force` launched an agent)
        "init" if o.words.len() <= 1 || o.words.iter().any(|w| w.starts_with('-')) => folder::init(cwd, &o)?,
        // `wisp create [preset] [key=value…]`: a well-known setup, step by step (`npm create vite`'s way); one stray
        // word is a slip that lists the presets, more words are a prompt (`wisp create a landing page`)
        "create" if create_cli::shaped(&o.words) => create_cli::run(port, &o, cwd).await?,
        "track" if o.words.len() == 1 => repo_cli::track(&connect().await?, &o, cwd).await?,
        "untrack" if o.words.len() == 1 => repo_cli::untrack_cmd(Client::connect(port, false).await.ok().as_ref(), &o, cwd).await?,
        "blame" if o.words.len() == 1 => repo_cli::blame_any(Client::connect(port, false).await.ok().as_ref(), &o, cwd).await?,
        "log" if o.words.len() <= 1 => repo_cli::log(&p.argv, &o, cwd)?,
        "tasks" if p.argv.iter().any(|a| a == "--touching" || a == "--tracked") => {
            repo_cli::log(&p.argv, &code::Opts { words: Vec::new(), ..o.clone() }, cwd)?
        }
        "ls" | "list" if p.argv.iter().any(|a| a == "--repo") => {
            // `ls --repo <dir>`: that repo's history (the folder was dropped and this one listed; QA round 57)
            let project = o.project.clone().or(repo_dir(p, cwd)?);
            repo_cli::log(&p.argv, &code::Opts { words: Vec::new(), project, ..o.clone() }, cwd)?
        }
        // `-d` as launches take it: resume returns with the new id already (it printed the usage)
        "resume" if undetached(&o.words).len() == 1 => {
            repo_cli::resume(&connect().await?, &code::Opts { words: undetached(&o.words), ..o }, &p.flags, cwd).await?
        }
        "secret" => secret_cli::run_at(port, &o.words).await?,
        "adopt" => repo_cli::adopt(&connect().await?, &p.argv, &o, cwd).await?,
        "fmt" if o.words.is_empty() => folder::fmt_cmd(&o, cwd)?,
        // a folder with .wisp/ only: one made here (`repo/sub/.wisp/`) hid the repo's own (QA 2026-11-30)
        "workspace" => match folder::folder(&o, cwd) {
            Some(dir) => folder::workspace_cmd(&dir, &o.words)?,
            // a verb it doesn't take is the command line's (2) wherever it's typed (it said "no .wisp/ here", 1)
            None if o.words.first().is_some_and(|v| !matches!(v.as_str(), "list" | "show" | "select" | "new")) => {
                return Err(CliError::Usage(format!("wisp workspace list|show|select|new, not {}", o.words[0])));
            }
            None => return Err(CliError::said("no .wisp/ here: wisp init makes one")),
        },
        // several output names (`wisp output m s`): each declared, else a prompt (it launched; QA 2026-11-30)
        "output" if folder::folder(&o, cwd).is_some() && o.words.len() > 1 => match declared_outputs(&o, port, cwd).await? {
            Some(have) if o.words.iter().all(|w| have.contains(w)) => folder_view(first, &o, port, cwd).await?,
            _ => return Ok(None),
        },
        "output" | "graph" | "mv" if folder::folder(&o, cwd).is_some() && view_shaped(first, &o.words) => {
            folder_view(first, &o, port, cwd).await?
        }
        "import" if o.words.len() == 1 && o.words[0].contains('.') && !o.words[0].contains('/') && !o.words[0].starts_with('.') => {
            let c = connect().await?;
            let ks = code::kinds(&c).await?;
            folder::import_address(&c, &ks, &folder::folder(&o, cwd).unwrap_or_else(|| cwd.join(".wisp")), &o.words[0]).await?
        }
        "schema" if o.words.is_empty() => code::schema(&connect().await?).await?,
        // a `<kind>.<name>` among the words of `mv` or `import` that the arms above didn't take (no `.wisp/` here, one
        // address, two to import): the command typed wrong, never a prompt (they launched runs; QA 2026-11-30)
        // only a kind wisp has: `import users from users.json`, `mv main.rs into src/bin` are prompts (QA round 31)
        "mv" | "import" if o.words.iter().any(|w| address_shaped(w)) => {
            let ks = code::kinds(&connect().await?).await?;
            let kind_of = |w: &String| w.split_once('.').is_some_and(|(k, _)| ks.iter().any(|x| x.named(k)));
            if o.words.iter().any(|w| address_shaped(w) && kind_of(w)) {
                return Err(address_slip(first));
            }
            return Ok(None);
        }
        "export" if o.words.iter().any(|w| w.contains('.')) && o.words.iter().all(|w| !w.contains(' ')) => {
            code::export_cmd(&connect().await?, &o).await?
        }
        // any words with no space in them: a name with a digit, a capital or `_` (`export projects repo2`, `export goals
        // Q3`) went past the slip check and launched a run (QA 2026-11-30)
        "export" if o.words.iter().all(|w| !w.contains(char::is_whitespace)) => match export_words(&o, port).await? {
            Some(code) => code,
            None => return Ok(None),
        },
        "ls" | "list" if history_cli::wants_history(&o) && !p.flags.watch => history_cli::ls(&connect().await?, &o, &p.flags, cwd).await?,
        "history" if o.words.first().map(String::as_str) == Some("export") => history_cli::export(&connect().await?, &o, cwd).await?,
        "import" if o.words.len() <= 1 => history_cli::import(&connect().await?, &o, home, cwd).await?,
        // `-d`/`--detach` as launches take it (audit C #12): a rerun returns with its id already, so it changes nothing
        "rerun"
            if {
                let w = undetached(&o.words);
                (w.len() == 1 && scripted::names_task(&w[0])) || o.last.is_some()
            } =>
        {
            let o = code::Opts { words: std::iter::once("rerun".to_owned()).chain(undetached(&o.words)).collect(), ..o };
            tasks_cli::rerun(&connect().await?, &o, cwd).await?
        }
        "run" if !o.files.is_empty() => tasks_cli::run_file(&connect().await?, &o, &p.flags, cwd).await?,
        // (no words too: a formula's only workflow; workflows QA round 21)
        "run" if !o.formulas.is_empty() => tasks_cli::run_overlay(&connect().await?, &o, &p.flags, cwd).await?,
        "run" if !o.words.is_empty() => match tasks_cli::run_named(&connect().await?, &o.words, &o, &p.flags, cwd).await? {
            Some(code) => code,
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    Ok(Some(code))
}

/// `wisp export <kind>[.name] …`, or the slip it is (a word that's no kind, a kind among other words); None: a prompt.
async fn export_words(o: &code::Opts, port: u16) -> Result<Option<i32>> {
    let c = Client::connect(port, true).await?;
    let ks = code::kinds(&c).await?;
    if !code::kind_words(&o.words, &ks) {
        // one word that's no kind, or a kind among them: a slip, named (audit C5); more words are a task
        if (o.words.len() == 1 || o.words.iter().any(|w| ks.iter().any(|k| k.named(w))))
            && let Some(e) = code::unknown_kinds(&o.words, &ks)
        {
            // the kinds there are, then the way out every slip has (QA round 15 #2)
            let all =
                std::iter::once("export").chain(o.words.iter().map(String::as_str)).collect::<Vec<_>>().join(" ").replace('"', "\\\"");
            // `export task <id>` is `task export <id>` typed the other way round
            let id = o.words.get(1).filter(|w| o.words.len() == 2 && scripted::names_task(w) && o.words[0].starts_with("task"));
            let hint = id.map(|i| format!("\n  A task's spec: wisp task export {i}")).unwrap_or_default();
            let wo = words::hint_head();
            eprintln!("  ✗ {e}{hint}\n  To start a task with these words: {wo} -- \"{all}\"   (or quote them as one: {wo} \"{all}\")");
            return Ok(Some(cli::USAGE_EXIT));
        }
        return Ok(None);
    }
    Ok(Some(code::export_cmd(&c, o).await?))
}

/// The outputs the folder declares (None: it can't be read).
async fn declared_outputs(o: &code::Opts, port: u16, cwd: &Path) -> Result<Option<Vec<String>>> {
    let c = Client::connect(port, true).await?;
    let ks = code::kinds(&c).await?;
    let dir = folder::folder(o, cwd).unwrap_or_default();
    Ok(folder::config(o, &ks, &dir).ok().map(|cfg| cfg.outputs.iter().map(|(k, _)| k.clone()).collect()))
}

/// `output [name]`, `graph`, `mv <kind>.<name> <kind>.<new>`: other words are a prompt (`wisp graph the dependencies`
/// drew the folder's graph; QA 2026-11-30).
fn view_shaped(cmd: &str, words: &[String]) -> bool {
    match cmd {
        "output" => words.len() <= 1,
        "graph" => words.is_empty(),
        _ => words.len() == 2 && words.iter().all(|w| w.contains('.') && !w.contains(' ')),
    }
}

/// `mv` or `import` with an address the arms didn't take: its usage.
fn address_slip(cmd: &str) -> CliError {
    CliError::Usage(
        if cmd == "mv" {
            "wisp mv <kind>.<name> <kind>.<new name>, in a folder with .wisp/"
        } else {
            "wisp import <kind>.<name>: one at a time"
        }
        .to_owned(),
    )
}

/// `agent.reviewer`: a kind (lowercase letters, `-`) and a name, no spaces.
fn address_shaped(w: &str) -> bool {
    w.split_once('.').is_some_and(|(k, n)| {
        !k.is_empty() && !n.is_empty() && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') && !w.contains(char::is_whitespace)
    })
}

/// What `wisp apply|diff|validate|plan|destroy` does with the words after it.
enum FolderWords {
    Run,
    /// `<kind>.<name>` targets: it works on the whole folder, which deleting the rest would destroy
    Refuse(String),
    /// a sentence: a prompt that starts with the word
    Prompt,
}

fn folder_words(cmd: &str, words: &[String]) -> FolderWords {
    if words.is_empty() {
        return FolderWords::Run;
    }
    if words.iter().all(|w| w.contains('.') && !w.contains(char::is_whitespace)) {
        // a file's name is `-f`'s (`validate f.yml` pointed at export; workflows QA round 10)
        let file = words.iter().find(|w| [".yml", ".yaml", ".json", ".toml"].iter().any(|x| w.ends_with(x)));
        if let Some(f) = file {
            return FolderWords::Refuse(format!("wisp {cmd} works on the whole folder; for a file, wisp {cmd} -f {f}"));
        }
        let to = if cmd == "destroy" {
            "remove one: delete it from the .wisp/ file, then wisp apply --prune"
        } else {
            "work on one: wisp export <kind>.<name>"
        };
        return FolderWords::Refuse(format!("wisp {cmd} works on the whole folder; it takes no {}. To {to}", words.join(" ")));
    }
    FolderWords::Prompt
}

/// `wisp output`, `wisp graph` and `wisp mv` over the declared folder.
/// The words without `-d`/`--detach` (what returning with the new id is, for verbs that already do).
/// The options after the command word, the global ones folded in, or the refusal of one said wrong ([`option_slip`]).
fn command_opts(p: &Parsed, first: &str) -> Result<code::Opts> {
    let start = p.argv.iter().position(|a| a == first).map_or(0, |i| i + 1);
    // `wisp ls -a` is --all (the parser said so); here `-a` would read as --agent
    let rest: Vec<String> =
        p.argv[start.min(p.argv.len())..].iter().filter(|a| !(matches!(first, "ls" | "list") && *a == "-a")).cloned().collect();
    let o = code::opts(&rest);
    // the launch flags typed before the command word are its too (`wisp --agent codex rerun <id>` ran on claude,
    // `--timeout 1s rerun --wait` waited 30m; QA round 44)
    let mut over = o.over.clone();
    for (k, v) in [("agent", &p.flags.agent), ("model", &p.flags.model), ("effort", &p.flags.effort), ("mode", &p.flags.mode)] {
        if let Some(v) = v {
            over.entry(k.to_owned()).or_insert_with(|| Value::String(v.clone()));
        }
    }
    let o = code::Opts {
        over,
        timeout: o.timeout.clone().or_else(|| p.flags.timeout.clone()),
        json: o.json || p.flags.json,
        yes: o.yes || p.flags.yes,
        dry_run: o.dry_run || p.flags.dry_run,
        wait: o.wait || p.flags.wait,
        // `wisp --grid <grid> computer on`: the flag before the command word counts too
        grid: o.grid.or_else(|| p.flags.grid.clone()),
        ..o
    };
    // `ls` with a history filter (`--since`, `--agent`, `--repo`) is read here, before `commands::run` checks its flags:
    // `ls --since 7d --agnet codex` dropped the typo (QA round 36)
    let ls = matches!(first, "ls" | "list").then(|| commands::refused_flag(p, "ls")).flatten();
    if let Some(w) = unknown_target(first, &o, &p.argv) {
        return Err(CliError::NotFound(format!("no task {w}")));
    }
    match option_slip(first, &o, &p.argv).or_else(|| ls.map(|s| s.trim_start().trim_start_matches('✗').trim_start().to_owned())) {
        Some(said) => Err(CliError::Usage(said)),
        None => Ok(o),
    }
}

/// `notes|fresh|share <word> --<its option>` where the word names no task: no task by it (exit 4), as `track` says.
/// It said "wisp fresh doesn't take --print", or offered to launch the line (QA round 60).
fn unknown_target<'a>(first: &str, o: &'a code::Opts, argv: &[String]) -> Option<&'a String> {
    let own: &[&str] = match first {
        "notes" => &["--set"],
        "fresh" => &["--print", "-f", "--file"],
        "share" => &["--to", "--level", "--out", "-o", "--access", "--expires", "--publish", "--password"],
        _ => return None,
    };
    let [w] = o.words.iter().filter(|w| !w.starts_with('-')).collect::<Vec<_>>()[..] else { return None };
    let flagged = argv.iter().any(|a| own.contains(&a.split_once('=').map_or(a.as_str(), |(k, _)| k)));
    // (a resource's address too: `share agent.reviewer --to cloud` said "no task"; CI on #1182)
    let bundle = w.ends_with(".wisp-task") || w.starts_with("http") || w.starts_with("gist:") || w.contains('/') || w.contains('.');
    (flagged && !bundle && !scripted::names_task(w)).then_some(w)
}

/// `open <bundle|link>` and its own flags only.
fn opened_bundle(words: &[String]) -> bool {
    let plain: Vec<&String> = words.iter().skip(1).filter(|w| !w.starts_with('-')).collect();
    plain.len() == 1 && (["http", "gist:"].iter().any(|s| plain[0].starts_with(s)) || plain[0].ends_with(".wisp-task"))
}

/// A launch flag with no task: `wisp -a ls` read `ls` as the harness and opened the app (QA round 44).
fn lone_launch_flags(p: &Parsed) -> Option<String> {
    let f = &p.flags;
    if !p.words.is_empty() || p.command.is_some() {
        return None;
    }
    // `-C` names the folder the app opens in, which must be there (`wisp -C ls` opened it in "ls"; QA round 45)
    if let Some(d) = f.cwd.as_ref().filter(|d| !d.is_dir()) {
        return Some(format!("-C {}: no such folder", d.display()));
    }
    // and `-d`, `--wait`, `--timeout`, `--json` alone opened the app, exit 0 (round 45)
    (f.agent.is_some()
        || f.model.is_some()
        || f.mode.is_some()
        || f.effort.is_some()
        || f.detach
        || f.wait
        || f.timeout.is_some()
        || f.json)
        .then(|| {
            "--agent, --model, --mode, --effort, -d, --wait and --json go with a task or a command: wisp --agent codex \"what to do\""
                .to_owned()
        })
}

/// `wisp skill [install]` and `wisp add` with an option they don't read, or (`skill install`) any word: it wrote into
/// the user's home whatever followed (`wisp skill install docs are wrong -d`, `--agnet codex` installed for claude; QA
/// round 33), and `add . --agent codex`, `skill --limit 2` dropped the option (round 35).
fn setup_slip(p: &Parsed) -> Option<String> {
    let first = p.command?;
    let install = first == "skill" && p.words.get(1).map(String::as_str) == Some("install");
    let own: &[&str] = match first {
        "skill" if install => &["--agent", "-a", "--project"],
        "skill" | "add" => &[],
        _ => return None,
    };
    let usage = if install { "skill install [--agent claude|codex|opencode|all] [--project]" } else { first };
    // a harness it installs for (`--agent cladue` exited 1 after a lookup; QA round 36)
    if install && let Some(a) = p.flags.agent.as_deref().filter(|a| !matches!(*a, "claude" | "codex" | "opencode" | "all")) {
        return Some(format!("wisp {usage}: --agent {a} isn't one (claude, codex, opencode, all): nothing was installed"));
    }
    let mut rest = p.argv.iter().skip_while(|a| *a != first).skip(1).take_while(|a| *a != "--");
    while let Some(a) = rest.next() {
        let key = a.split_once('=').map_or(a.as_str(), |(k, _)| k);
        if !a.starts_with('-') {
            if install && a != "install" {
                return Some(format!("wisp {usage}, not {a}: nothing was installed"));
            }
            continue;
        }
        if !own.contains(&key) && !EVERY_COMMAND.contains(&key) {
            let nothing = match first {
                "add" => ": nothing was added",
                _ if install => ": nothing was installed",
                _ => "",
            };
            return Some(format!("wisp {usage} doesn't take {key}{nothing}"));
        }
        if !a.contains('=') && key != "--project" && args::takes_value(key) == Some(true) {
            rest.next();
        }
    }
    None
}

/// A command's option said wrong: a switch given a value that is neither true nor false (`import --yes=maybe` acted as
/// --yes), a blank filter (`ls --crew=`), or an option `rerun`/`resume` don't read. `rerun` says its own `bad`.
fn option_slip(first: &str, o: &code::Opts, argv: &[String]) -> Option<String> {
    // `ls --repo` / `tasks --touching|--tracked` take their options only: words were dropped (`tasks fix the bug
    // --tracked`; QA round 56)
    let repo_log = matches!(first, "tasks" | "ls" | "list")
        && argv.iter().any(|a| a == "--repo" || (first == "tasks" && (a == "--touching" || a == "--tracked")));
    let log_word = log_stray(&o.words).filter(|_| repo_log).map(|w| format!("wisp {first} takes options here, not {w:?}"));
    // `skill install --project` is a switch there (a folder to every other command)
    o.bad
        .first()
        .filter(|_| words::known(first) && !matches!(first, "rerun" | "skill"))
        .cloned()
        .or(log_word)
        .or_else(|| steer_option_slip(first, o, argv))
}

/// A command on its target with an option it doesn't read: a typo or another case (`rerun last --form latest`,
/// `resume last --Mode plan`) skipped its route and launched the line as a prompt, and another command's was dropped
/// (`rerun last --print`, QA round 29; `fresh last --mode plan` ran in auto, `track last --print`, `open x.wisp-task
/// --run --print`, round 30). Refused, never launched or ignored.
fn steer_option_slip(first: &str, o: &code::Opts, argv: &[String]) -> Option<String> {
    let task = |w: Option<&String>| w.is_some_and(|w| scripted::names_task(w));
    // the target first: an unknown option's value follows it (`rerun last --form latest`)
    let target = o.words.iter().find(|w| !w.starts_with('-'));
    let bundle = target.is_some_and(|w| w.ends_with(".wisp-task") || w.starts_with("http") || w.starts_with("gist:"));
    let own: &[&str] = match first {
        "rerun" if task(target) || o.last.is_some() => &[
            "--from",
            "--formula",
            "--fill-from-snapshot",
            "--steps",
            "--last",
            "--project",
            "--agent",
            "-a",
            "--model",
            "--effort",
            "--mode",
            "-m",
            "--factory",
            "--wait",
            "-w",
            "--timeout",
        ],
        "resume" if task(target) => &["--agent", "-a", "--model", "--effort", "--mode", "-m", "--factory", "--wait", "-w", "--timeout"],
        "fresh" if task(target) => &["--print", "-f", "--file", "--wait", "-w", "--timeout"],
        "open" if bundle => &["--run", "--their-setup", "--import", "--compare", "--password", "--trust"],
        "open" if task(target) => &["--in", "--print", "--no-adopt"],
        "track" if task(target) => &["--level", "--project"],
        "untrack" if task(target) => &["--level"],
        "notes" if task(target) => &["--set"],
        "blame" if o.words.len() == 1 => &[],
        "log" if o.words.len() <= 1 => &["--touching", "--path", "--agent", "--grep", "--tracked", "--repo", "--project"],
        "adopt" => &["--track", "--hook", "--all", "--session", "--since"],
        // QA round 35: these took (and dropped) options other commands read
        "tasks" if argv.iter().any(|a| a == "--touching" || a == "--tracked") => {
            &["--touching", "--tracked", "--path", "--agent", "--grep", "--repo", "--project"]
        }
        "share" if task(target) => &["--to", "--level", "--out", "-o", "--access", "--expires", "--publish", "--password"],
        "shares" => &["--revoke", "--updates"],
        "usage" => &["--agent", "-a"],
        "fmt" => &["--check", "-f", "--file"],
        "secret" => &[],
        "history" if o.words.first().is_some_and(|w| w == "export") => {
            &["--since", "--project", "--agent", "--crew", "--workflow", "--formula"]
        }
        _ => return None,
    };
    // `--timeout` is how long `--wait` waits (launch, rerun and resume refuse it alone)
    if first == "fresh" && o.timeout.is_some() && !o.wait {
        return Some("--timeout is how long --wait waits: add --wait, or leave it out".to_owned());
    }
    // on both sides of the command word: `wisp --dry-run notes last --set goal=x` rewrote the goal (QA round 43)
    let at = argv.iter().position(|a| a == first).unwrap_or(0);
    let rest = argv[..at].iter().chain(argv.iter().skip(at + 1).take_while(|a| *a != "--"));
    let option = |a: &&String| {
        let b = a.as_bytes();
        b.len() >= 2 && b[0] == b'-' && (b[1].is_ascii_alphabetic() || b[1] == b'-' && b.get(2).is_some_and(u8::is_ascii_alphabetic))
    };
    // an option's value is never an option: a grid share id is base64url, and one in ~80 starts `-x`, so `wisp shares
    // --revoke -x…` was refused as an unknown option (CI flake in serve_grid's sign_in_share_import…, 2026-12-02)
    let mut valued = false;
    let bad = rest
        .filter(|a| !std::mem::replace(&mut valued, TAKES_A_VALUE.contains(&a.as_str())))
        .filter(option)
        .map(|a| a.split_once('=').map_or(a.as_str(), |(k, _)| k))
        .find(|k| !EVERY_COMMAND.contains(k) && !own.contains(k))?;
    let then = if matches!(first, "rerun" | "resume" | "fresh" | "open") { ". Nothing was launched" } else { "" };
    Some(format!("wisp {first} doesn't take {bad} (wisp {first} --help lists its options){then}"))
}

/// The options every command takes (where it runs, its output, how it waits).
/// `--wait`/`--timeout` only where a run is waited for (`open x.wisp-task --run --wait` returned at once; QA round 34).
const EVERY_COMMAND: [&str; 14] =
    ["--on", "--port", "-p", "--cwd", "-C", "--json", "-d", "--detach", "--yes", "-y", "--help", "-h", "--no-open", "--browser"];

/// The options `steer_option_slip` checks that take the next word as their value (`code::opts`, `args`): that word is
/// the option's, whatever it starts with. `--x=v` carries its own, so it's not here.
const TAKES_A_VALUE: [&str; 40] = [
    "--on",
    "--port",
    "-p",
    "--cwd",
    "-C",
    "-f",
    "--file",
    "--formula",
    "--profile",
    "--format",
    "--from",
    "--project",
    "--crew",
    "--workflow",
    "--since",
    "--level",
    "--to",
    "--out",
    "-o",
    "--in",
    "--access",
    "--expires",
    "--password",
    "--revoke",
    "--timeout",
    "--include",
    "--steps",
    "--last",
    "--factory",
    "--agent",
    "-a",
    "--model",
    "--effort",
    "--mode",
    "-m",
    "--set",
    "--touching",
    "--path",
    "--grep",
    "--repo",
];

/// The line as a plugin's: its name in lowercase or one edit off one (`machiens ls`, `gaol set last` launched; QA
/// round 56), its verb in lowercase.
fn plugin_line(words: &[String], plugins: &[String]) -> Vec<String> {
    let name = words.first().map(|w| w.to_lowercase()).unwrap_or_default();
    let near_name = plugins.iter().filter(|n| n.len() >= 4).find(|n| **n == name || words::one_edit(&name, n)).cloned();
    words
        .iter()
        .enumerate()
        .map(|(i, w)| match i {
            0 => near_name.clone().unwrap_or_else(|| w.to_lowercase()),
            1 => w.to_lowercase(),
            _ => w.clone(),
        })
        .collect()
}

/// A word `ls --repo` / `tasks --touching|--tracked` don't read: not one of their options or an option's value.
fn log_stray(words: &[String]) -> Option<String> {
    let mut it = words.iter();
    while let Some(w) = it.next() {
        if matches!(w.as_str(), "--touching" | "--path" | "--agent" | "--grep" | "--project") {
            it.next();
        } else if w == "--repo" {
            // its folder is optional (`ls --repo --grep x` took `--grep` for it; QA round 57)
            if it.clone().next().is_some_and(|v| !v.starts_with('-')) {
                it.next();
            }
        } else if !w.starts_with('-') {
            return Some(w.clone());
        }
    }
    None
}

fn undetached(words: &[String]) -> Vec<String> {
    words.iter().filter(|w| !matches!(w.as_str(), "-d" | "--detach")).cloned().collect()
}

async fn folder_view(first: &str, o: &code::Opts, port: u16, cwd: &Path) -> Result<i32> {
    let c = Client::connect(port, true).await?;
    let ks = code::kinds(&c).await?;
    let dir = folder::folder(o, cwd).unwrap_or_default();
    let cfg = folder::config(o, &ks, &dir)?;
    Ok(match first {
        "output" => folder::output(&cfg, o),
        "graph" => folder::graph(&cfg),
        _ => match o.words.as_slice() {
            [from, to] => {
                let (stored, kind) =
                    folder::stored_name(&cfg, from).ok_or_else(|| CliError::said(format!("{from} isn't declared here")))?;
                if folder::stored_name(&cfg, to).is_some() {
                    return Err(CliError::said(format!("{to} is declared already")));
                }
                let new_name = format!(
                    "{}{}",
                    stored.strip_suffix(from.split_once('.').map_or("", |(_, n)| n)).unwrap_or_default(),
                    to.split_once('.').map_or("", |(_, n)| n)
                );
                // the files first (it checks the kind), then wisp, and only once the folder declares the new name: wisp
                // was renamed first, so `mv agent.a skill.b` renamed it there and then refused, and a quoted or JSON
                // declaration the rewrite can't reach left wisp renamed and the files not, which `apply --prune` then
                // deleted (QA 2026-11-30)
                // a name a declaration can hold: `agent.` and `agent.[x` broke the file, `agent.critic.v2` made a dotted name
                let new = to.split_once('.').map_or("", |(_, n)| n);
                if new.is_empty() || !new.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
                    return Err(CliError::Usage(format!("{to}: a name is letters, digits, - and _")));
                }
                let before = folder::snapshot(&dir);
                let n = folder::mv(&dir, &cfg, from, to)?;
                // the files as they were if they no longer read: "Nothing changed" holds
                let after = match folder::config(o, &ks, &dir) {
                    Ok(a) => a,
                    Err(e) => {
                        folder::restore(&dir, &before);
                        return Err(e);
                    }
                };
                if folder::stored_name(&after, to).is_none() || folder::stored_name(&after, from).is_some() {
                    folder::restore(&dir, &before);
                    return Err(CliError::said(format!(
                        "{from} couldn't be renamed in its file (a quoted name, or JSON): rename it there by hand, then wisp apply. Nothing changed"
                    )));
                }
                let has = c
                    .cmd("resources.export", serde_json::json!({ "kinds": [kind] }))
                    .await
                    .is_ok_and(|l| l.as_array().is_some_and(|a| a.iter().any(|r| r["name"] == stored.as_str())));
                // the rename renames what names it in wisp too (a workflow step's agent, AAC-2): say how many
                let mut refs = 0;
                if has {
                    // wisp refused: the files go back, so the two never disagree
                    let done = match c.cmd("resources.rename", serde_json::json!({ "kind": kind, "from": stored, "to": new_name })).await {
                        Ok(d) => d,
                        Err(e) => {
                            folder::restore(&dir, &before);
                            return Err(e);
                        }
                    };
                    refs = done["references"].as_u64().unwrap_or(0);
                }
                let in_wisp = match (has, refs) {
                    (false, _) => String::new(),
                    (true, 0) => " and in wisp".to_owned(),
                    (true, 1) => " and in wisp (1 resource that named it too)".to_owned(),
                    (true, r) => format!(" and in wisp ({r} resources that named it too)"),
                };
                if o.json {
                    scripted::say(
                        &serde_json::json!({ "from": from, "to": to, "files": n, "inWisp": has, "references": refs }).to_string(),
                    );
                } else {
                    scripted::say(&format!("  ✓ {from} → {to} in {n} file{}{in_wisp}", if n == 1 { "" } else { "s" }));
                }
                0
            }
            _ => return Err(CliError::Usage("wisp mv <kind>.<name> <kind>.<new name>".to_owned())),
        },
    })
}

/// `wisp task spec|export|formula|setup|history`, `wisp share`, `wisp events`, `wisp shares`, `wisp cloud`,
/// `wisp computer`, `wisp grid deploy` and `wisp open`. None: the words aren't one of them.
async fn shared_and_cloud(first: &str, p: &Parsed, o: &code::Opts, port: u16, cwd: &Path) -> Result<Option<i32>> {
    let connect = || Client::connect(port, true);
    let o = o.clone();
    let code = match first {
        "task" if matches!(o.words.first().map(String::as_str), Some("spec" | "export" | "formula" | "setup")) && o.words.len() >= 2 => {
            let c = connect().await?;
            tasks_cli::task(&c, &scripted::with_whole_id(&c, o, 1).await?).await?
        }
        "task" if o.words.first().map(String::as_str) == Some("history") && o.words.len() == 2 => {
            let c = connect().await?;
            history_cli::task_history(&c, &scripted::whole_id(&c, &o.words[1]).await?, o.json).await?
        }
        // `last` and short ids as every task verb (`share last` was refused, a short id "no task"; QA 2026-11-30)
        "share" if o.words.len() == 1 && scripted::names_task(&o.words[0]) => {
            let c = connect().await?;
            share_cli::share(&c, &scripted::with_whole_id(&c, o, 0).await?, cwd).await?
        }
        "share"
            if o.words.len() == 1
                && o.words[0].split_once('.').is_some_and(|(k, n)| !k.is_empty() && !n.is_empty() && !n.contains(' ')) =>
        {
            cloud_cli::share_setup(&connect().await?, &o).await?
        }
        "events" if matches!(o.words.first().map(String::as_str), None | Some("tail" | "why" | "retry" | "parked" | "ls")) => {
            events_cli::run(&connect().await?, &p.argv, o.json).await?
        }
        // `wisp notes <task>`, `--set …` or bare (WISP_TASK); "notes on the refactor" stays a task
        "notes" if o.words.first().is_none_or(|w| scripted::names_task(w) || w.starts_with("--set")) && !words::last_sentence(&p.words) => {
            let c = connect().await?;
            notes_cli::run(&c, &scripted::with_whole_id(&c, o.clone(), 0).await?.words, o.json).await?
        }
        // `wisp pad`, `pad add …`, `pad run 3`; "pad the numbers with zeros" stays a task
        "pad" if pad_cli::is(&o.words) => pad_cli::run(&connect().await?, &o.words, o.json).await?,
        // `wisp fresh <task>` or bare (WISP_TASK); "fresh look at the parser" stays a task. `-d`/`--detach` as launches
        // take it (audit G17 printed the usage): fresh returns once the thread is asked for, so it changes nothing
        "fresh"
            if {
                let w = undetached(&o.words);
                w.first().is_none_or(|w| scripted::names_task(w)) && w.len() <= 1
            } =>
        {
            let c = connect().await?;
            let o = scripted::with_whole_id(&c, code::Opts { words: undetached(&o.words), ..o }, 0).await?;
            fresh_cli::run(&c, &o).await?
        }
        "shares" if o.words.is_empty() => cloud_cli::shares(&connect().await?, &o).await?,
        "cloud"
            if (o.words.len() <= 2
                && matches!(
                    o.words.first().map(String::as_str),
                    None | Some("signin" | "login" | "signout" | "logout" | "status" | "accounts" | "switch" | "remove" | "rm")
                ))
                || (o.words.len() <= 3 && matches!(o.words.first().map(String::as_str), Some("users" | "audit"))) =>
        {
            cloud_cli::cloud(&connect().await?, &o).await?
        }
        "computer" if o.words.len() <= 1 && matches!(o.words.first().map(String::as_str), None | Some("on" | "off" | "status")) => {
            cloud_cli::computer(&connect().await?, &o).await?
        }
        // `wisp grid deploy -f <file> [--on <box>]`: the formula applied on a box (the cloud box by default)
        "grid" if o.words.first().map(String::as_str) == Some("deploy") && !o.files.is_empty() => {
            grid_deploy(port, p.flags.on.is_some(), o, cwd).await?
        }
        // a team's hub as code (ADR-0148): init, plan, deploy, deploys
        "grid" if matches!(o.words.first().map(String::as_str), Some("init" | "plan" | "deploy" | "deploys" | "diff" | "validate")) => {
            grid_cli::run(port, &o, cwd).await?
        }
        // `-d` as everywhere: a run it starts returns with its id (`open x.wisp-task --run -d` printed the usage; QA
        // round 32)
        "open" if undetached(&o.words).len() == 1 => {
            let o = code::Opts { words: undetached(&o.words), ..o };
            let w = &o.words[0];
            if cloud_cli::is_link(w) {
                cloud_cli::open_link(&connect().await?, &o, cwd).await?
            } else if w.ends_with(".wisp-task") || w.starts_with("http") || w.starts_with("gist:") {
                share_cli::open(&connect().await?, &o, cwd).await?
            } else {
                repo_cli::open_task(&connect().await?, &p.argv, &o, cwd).await?
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(code))
}

/// `wisp shell-init`, `wisp trigger …`, `wisp crew wake|graph|pause|resume`, `wisp sandbox …`, `wisp team …` (ADR-0023, 0043, 0041).
async fn areas(first: &str, p: &Parsed, o: &code::Opts, port: u16, cwd: &Path) -> Result<Option<i32>> {
    let connect = || Client::connect(port, true);
    let o = o.clone();
    let code = match first {
        "hook"
            if o.words.len() <= 1
                && matches!(o.words.first().map(String::as_str), None | Some("install" | "uninstall" | "remove" | "status")) =>
        {
            hook_cli::run(&o.words, cwd)?
        }
        // no terminal (a pipe, CI): said before a wisp is reached or started
        "tui" if o.words.is_empty() => {
            tui::needs_terminal()?;
            client::set_surface("tui");
            tui::run(&connect().await?, &cwd.display().to_string()).await?
        }
        // QA round 11 #1: what people type for these (`wisp version`, v1's `wisp usage`)
        "version" if o.words.is_empty() => {
            say(&version_words(o.json));
            0
        }
        "update" if o.words.is_empty() => update_cli::check(&connect().await?, o.json).await?,
        "update" if o.words.len() == 1 && matches!(o.words.first().map(String::as_str), Some("apply")) => {
            update_cli::apply(&connect().await?, o.json).await?
        }
        // every account's limits this period and what each task took of them; `--agent X`: that harness's, named
        "usage" if o.words.is_empty() => {
            let c = connect().await?;
            // a harness wisp has: `--agent cladue` printed "(none)" (QA round 36)
            if let Some(said) = scripted::unknown_agent(&c, o.over.get("agent").and_then(Value::as_str)).await {
                eprintln!("{said}");
                return Ok(Some(cli::USAGE_EXIT));
            }
            let v = match o.over.get("agent").and_then(Value::as_str) {
                Some(a) => c.cmd("budget.view", json!({ "agent": a, "named": true })).await?,
                None => c.cmd("budget.planWindows", json!({})).await?,
            };
            cli::print_result(&v, o.json);
            0
        }
        "shell-init" if o.words.len() == 1 && matches!(o.words[0].as_str(), "zsh" | "bash" | "fish") => {
            match termctx_cli::shell_init(&o.words[0]) {
                Ok(script) => {
                    say(&script);
                    0
                }
                Err(e) => return Err(CliError::said(e)),
            }
        }
        // its verbs are words::VERB_PATHS' (`off`, `on` beside `rm`: audit H13), one list for routing and refusals
        "trigger" | "triggers" if o.words.first().is_none_or(|w| words::own_verb("trigger", w)) => {
            trigger_cli::run(&connect().await?, p, first, &cwd.display().to_string()).await?
        }
        "crew" if matches!(o.words.first().map(String::as_str), Some("wake" | "graph" | "pause" | "resume")) => {
            trigger_cli::run(&connect().await?, p, "crew", &cwd.display().to_string()).await?
        }
        "sandbox" | "sandboxes"
            if matches!(
                o.words.first().map(String::as_str),
                None | Some("new" | "add" | "ls" | "list" | "rm" | "remove" | "delete" | "dest" | "destinations")
            ) =>
        {
            cloud_cli::sandbox(&connect().await?, &o).await?
        }
        "team" | "teams"
            if matches!(
                o.words.first().map(String::as_str),
                None | Some("ls" | "list" | "new" | "create" | "show" | "add" | "rm" | "remove")
            ) =>
        {
            cloud_cli::team(&connect().await?, &o).await?
        }
        // a team's hub (ADR-0148): its address, people, invites, keys, secrets, deploys
        "team" | "teams" if o.words.first().is_some_and(|w| w == "sso" || w == "scim" || w == "audit") => {
            hub_sso_cli::team(&connect().await?, &o).await?
        }
        "team" | "teams" if o.words.first().is_some_and(|w| hub_cli::OPS.contains(&w.as_str())) => {
            hub_cli::team(&connect().await?, &o).await?
        }
        _ => return Ok(None),
    };
    Ok(Some(code))
}

/// `wisp grid deploy -f <file> [--on <box>]`: the formula applied on a box (the cloud box by default).
async fn grid_deploy(port: u16, named: bool, o: code::Opts, cwd: &Path) -> Result<i32> {
    if !named {
        let status = Client::connect(port, true).await?.cmd("grid-client.status", json!({})).await?;
        let machine = status.get("machine").and_then(Value::as_str).unwrap_or_default();
        if machine.is_empty() {
            return Err(CliError::said("not signed in to wisp Cloud: wisp cloud signin (or name the box: --on <machine>)"));
        }
        client::set_on(machine);
    }
    let o = code::Opts { words: Vec::new(), ..o };
    code::apply(&Client::connect(port, true).await?, "apply", &o, cwd).await
}

async fn live(p: &Parsed, home: &Path, port: u16, read: &mut Option<wisp_cli_core::verbs::Catalogue>) -> Result<Option<i32>> {
    let f = &p.flags;
    let words = &p.words;
    let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    // `wisp <group> --help` is `wisp help <group>`: its usage and its verbs, whether the group routes as a command
    // (`plugin`, `mcp`) or not (audit G GS10: some printed the whole usage, `settings` "needs more", others one line);
    // a word that's no group or plugin goes on to the usage. Read without starting wisp (audit M3): nothing answering
    // and no list left here, the usage
    if f.help && p.literal != args::Literal::Task && words.len() == 1 && plugin_word(&words[0]) {
        let Some((cat, _)) = quiet_catalogue(home, port, None).await else { return Ok(None) };
        if words::is_group(&words[0]) || cat.has_plugin(&words[0]) {
            return Ok(Some(cli::help(&cat, &["help".to_owned(), words[0].clone()])));
        }
        return Ok(None);
    }
    let code = match p.command {
        // `last` is the newest task; a task that isn't there is said at once (QA round 14 #7: `attach last` hung)
        // the watch arms come before `commands::run`: its stray-flag refusal is theirs too, said before connecting
        // (and `attach <id> --bgus`, which fell to a launch; QA round 40)
        Some(cmd @ ("show" | "ls" | "list" | "attach")) if (f.watch || cmd == "attach") && commands::refused_flag(p, cmd).is_some() => {
            eprintln!("{}", commands::refused_flag(p, cmd).unwrap_or_default());
            cli::USAGE_EXIT
        }
        Some("attach") => {
            let c = Client::connect(port, true).await?;
            let id = scripted::task_id(&c, scripted::need(words.get(1), "session id")?).await?;
            attach::attach(&c, home, &id, attach::Mode { interactive: tty, until_idle: !tty, fresh: false }).await?
        }
        Some("show") if f.watch => {
            let c = Client::connect(port, true).await?;
            let id = scripted::task_id(&c, scripted::need(words.get(1), "session id")?).await?;
            attach::attach(&c, home, &id, attach::Mode { interactive: false, until_idle: true, fresh: false }).await?
        }
        Some(cmd @ ("ls" | "list")) if f.watch => {
            // the history list's own flags (`--crew`, `--since`, `--project`) as `wisp ls` reads them; `-a` is --all
            let at = p.argv.iter().position(|a| a == cmd).map_or(0, |i| i + 1);
            let rest: Vec<String> = p.argv[at.min(p.argv.len())..].iter().filter(|a| *a != "-a").cloned().collect();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            // the terminal's lines under the watch's header (two lines) and the cursor's
            let room = cli::lines().saturating_sub(3).max(1);
            let o = code::opts(&rest);
            let c = Client::connect(port, true).await?;
            // `--crew` names a member by id, name or handle, found as plain `wisp ls --crew` finds it
            let members = if o.crew.is_some() {
                c.cmd("crew.list", serde_json::json!({})).await.unwrap_or_default()
            } else {
                serde_json::Value::Null
            };
            let keep = scripted::RowFilter::watching(f, &o, &members, room, i64::try_from(now).unwrap_or(0))?;
            attach::ls_watch(&c, f, &keep).await?
        }
        // never a background wisp to say the usage (audit cli-r6): the running one's catalogue, else the one it left here,
        // else the built-in usage alone
        Some("help") => match quiet_catalogue(home, port, words.get(1)).await {
            Some((cat, _)) => cli::help(&cat, words),
            None => cli::help_alone(words),
        },
        Some("completions") => {
            let c = Client::connect(port, false).await.ok();
            let cat = match &c {
                Some(c) => match cli::catalogue(c, home).await {
                    Ok(cat) => Some(cli::shown(c, cat).await),
                    Err(_) => cli::cached(home),
                },
                None => cli::cached(home),
            };
            cli::completions(c.as_ref(), cat.as_ref(), words.get(1)).await
        }
        Some("sdk") => {
            let c = Client::connect(port, true).await?;
            cli::sdk_types(&cli::catalogue(&c, home).await?, words.get(2), words.get(3))
        }
        // `wisp <plugin> <verb> …`: a command of the catalogue, else (it names none) a task. A built-in no plugin adds
        // verbs to (`wisp serve --bogus`) has none to look for: its refusal never starts wisp (audit M3)
        None if p.literal != args::Literal::Task
            && words.first().is_some_and(|w| plugin_word(w) && !words::OWN_HELP.contains(&w.as_str()))
            && words.len() >= 2 =>
        {
            let c = Client::connect(port, true).await?;
            // Auto put away (runtime.auto off): `wisp router …` is no command (audit C6)
            let cat = cli::shown_for(&c, cli::catalogue(&c, home).await?, words.first()).await;
            // …and however many words follow, never a task: a former command word mustn't launch a paid run
            if let Some(said) = words::router_away(words, p.literal, !cat.verbs.iter().any(|v| v.plugin == "router")) {
                eprintln!("{said}");
                return Ok(Some(cli::USAGE_EXIT));
            }
            let mut done = cli::generated(&c, &cat, words, &p.argv).await?;
            // `wisp machine add`: this machine's plugin has no `add`, `machines` does (QA round 11 #1)
            if done.is_none()
                && let Some(alias) = words::machines_alias(words)
            {
                // the command word, not a flag's value named machine (`-C machine machine add`): followed by the verb
                let at = p
                    .argv
                    .windows(2)
                    .position(|w| w[0] == "machine" && w[1] == words[1])
                    .or_else(|| p.argv.iter().position(|a| a == "machine"));
                let argv: Vec<String> =
                    p.argv.iter().enumerate().map(|(i, a)| if Some(i) == at { "machines".to_owned() } else { a.clone() }).collect();
                done = cli::generated(&c, &cat, &alias, &argv).await?;
            }
            // a plugin that's off has no verbs here: its words are refused with its state, never a task (audit F F1)
            if done.is_none()
                && !cat.verbs.iter().any(|v| words.first().is_some_and(|w| v.plugin == *w))
                && let Some(said) = words::plugin_off(words, p.literal, &off_plugins(&c).await)
            {
                eprintln!("{said}");
                return Ok(Some(cli::USAGE_EXIT));
            }
            let Some(code) = done else {
                *read = Some(cat);
                return Ok(None);
            };
            code
        }
        _ => return Ok(None),
    };
    Ok(Some(code))
}

/// The plugins that aren't on (`plugins.list`: off, refused or switched off), each with why. Empty when the list
/// can't be read: the words then go on as they would.
async fn off_plugins(c: &Client) -> Vec<(String, Option<String>)> {
    let rows = c.cmd("plugins.list", json!({})).await.unwrap_or_default();
    rows.as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["enabled"] == Value::Bool(false) || matches!(r["state"].as_str(), Some("off" | "refused")))
        .filter_map(|r| Some((r["id"].as_str()?.to_owned(), r["reason"].as_str().map(str::to_owned))))
        .collect()
}

/// The URL of this home's wisp when one already runs: on `port`, else wherever it serves (it holds the home's lock, so
/// a second server here would be refused). None: nothing to attach to, so `wisp serve` starts one.
async fn already_serving(home: &Path, port: u16) -> Option<String> {
    let c = Client::new(port);
    if c.serves(home).await {
        return Some(c.url);
    }
    if !serve::home_held(home) {
        return None;
    }
    let at = Client::new(client::discover(home)?);
    at.serves(home).await.then_some(at.url)
}

/// Runs wisp here until a signal; `open`: then show it in the browser at `path`.
pub(crate) async fn serve_here(home: &Path, port: u16, host: Option<&str>, open: bool, path: Option<&str>) -> Result<()> {
    // a limit that can't be raised is no reason not to serve
    #[cfg(feature = "proc")]
    if let Err(e) = wisp_proc::raise_open_files() {
        tracing::warn!("the open-file limit stays as it was: {e}");
    }
    let r = serve::boot(home, port, host).await?;
    let url = r.server.url();
    tracing::info!("listening at {url} after {} ms", r.started.elapsed().as_millis());
    eprintln!("\n  ◌ wisp is floating at {url}\n");
    if open {
        serve::open_url(&format!("{url}{}", path.unwrap_or("/")));
    }
    let restart = r.restart.clone();
    serve::until_signal(r).await;
    // a person's box whose `sandbox.byoc` changed: stopped cleanly, it asks the grid to start it again (own_box)
    if restart.load(std::sync::atomic::Ordering::SeqCst) {
        std::process::exit(own_box::RESTART_EXIT);
    }
    Ok(())
}

/// `wisp add [path|repo URL]`: a `project` resource (a URL is cloned here first, through git). `--on <machine>`: a
/// folder there, named by its full path (this shell's folder and `~` are this computer's: `wisp add . --on box` added
/// this computer's path on box, and a URL was cloned into it; QA 2026-11-30); a URL is cloned into `--cwd` there.
async fn add(user_home: &Path, port: u16, what: Option<&String>, cwd: &Path, cwd_given: bool) -> Result<()> {
    let c = Client::connect(port, true).await?;
    let w = what.map_or("", String::as_str);
    let lower = w.to_ascii_lowercase();
    let url = ["https:", "http:", "ssh:", "git:", "git@", "github.com/", "www.github.com/"].iter().any(|p| lower.starts_with(p));
    if let Some(on) = c.on() {
        if url && !cwd_given {
            return Err(CliError::said(format!("where on {on}? wisp add {w} --on {on} --cwd <a folder on {on}> clones it there")));
        }
        if !url && !Path::new(w).is_absolute() {
            return Err(CliError::said(format!("a folder on {on} by its full path: wisp add /path/on/{on} --on {on}")));
        }
    }
    let path = if url {
        eprintln!("  ◌ cloning {w}…");
        let cloned = c.cmd("git.clone", json!({ "url": w, "parent": cwd.display().to_string() })).await?;
        cloned.get("dir").and_then(Value::as_str).unwrap_or_default().to_owned()
    } else if c.on().is_some() {
        // checked and named by the machine it's on
        w.to_owned()
    } else {
        let at = args::expand(if w.is_empty() { "." } else { w }, user_home, cwd);
        // a folder that isn't there is never a project (QA round 13 #1 made "a", "tests", "dark")
        if !at.is_dir() {
            // the command line's (2), as `add README.md` (QA round 37)
            return Err(CliError::Usage(format!(
                "no folder {}: wisp add <folder>   (a task that starts with add: {} -- add {w} …)",
                at.display(),
                words::hint_head()
            )));
        }
        // `wisp add .` is the folder itself, never "/repo/." (and no `\\?\` on Windows): canonical before it's sent
        wisp_runtime_api::paths::canonical_project_path(&at.display().to_string(), None)
    };
    // named on the server, in the store's transaction (ADR-0076, ADR-0077): `/a/wisp` then `/b/wisp` are `wisp` and
    // `wisp-2`, never the second replacing the first; a folder that's a project already stays that one
    let added = c.cmd("runtime.projectAdd", json!({ "path": path })).await?;
    let name = added.get("name").and_then(Value::as_str).unwrap_or_default();
    let path = added.get("path").and_then(Value::as_str).unwrap_or(&path);
    if added.get("created").and_then(Value::as_bool) != Some(true) {
        say(&format!("  ✓ already a project: {name}  ({path})"));
        return Ok(());
    }
    say(&format!("  ✓ project added: {name}  ({path})"));
    Ok(())
}

/// [`words::launch_refused`], and an `--agent` that names no harness here (or on `--on`'s machine) on a command that
/// steers a run: `wisp reply <id> hi --agent nope` said "sent" and moved a running task to a harness that isn't there
/// (QA 2026-11-30). A launch checks its own agent when it connects.
async fn launch_refusal(p: &Parsed, port: u16) -> Option<(String, i32)> {
    if let Some(r) = words::launch_refused(p) {
        return Some(r);
    }
    let steers = words::steering(p).is_some_and(|c| c != "run");
    if !steers || p.flags.agent.is_none() {
        return None;
    }
    let c = Client::connect(port, false).await.ok()?;
    let no = scripted::unknown_agent(&c, p.flags.agent.as_deref()).await?;
    Some((no.trim_start().trim_start_matches('✗').trim().to_owned(), cli::USAGE_EXIT))
}

/// `wisp "task"`: launched on the running wisp (one starts if none answers). In a terminal it stays
/// attached (the run live, then a reply box); `-d`, or no terminal, returns with its id.
async fn launch_and_open(p: &Parsed, home: &Path, port: u16, cwd: &str) -> Result<i32> {
    let c = Client::connect(port, true).await?;
    // under a formula, `--agent` may name one of its agents: resources.overlay checks it with the formula's (ADR-0111)
    if p.flags.formula.is_empty()
        && let Some(no) = scripted::unknown_agent(&c, p.flags.agent.as_deref()).await
    {
        eprintln!("{no}");
        return Ok(cli::USAGE_EXIT);
    }
    // `wisp run "<prompt>"`: one quoted argument after `run` is that prompt (it sent "run <prompt>"; workflows QA rounds
    // 12, 14)
    let prompt = match p.words.as_slice() {
        [run, one] if run == "run" && one.contains(char::is_whitespace) => one.clone(),
        _ => p.words.join(" "),
    };
    // `@Ada …`: Ada's job, as New task gives it (the app's `@` menu)
    if let Some(jobs) = mention_cli::jobs(&c, &p.flags, &prompt).await? {
        let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
        if let [one] = jobs.as_slice()
            && tty
            && !p.flags.detach
        {
            let id = one["id"].as_str().unwrap_or_default();
            return attach::attach(&c, home, id, attach::Mode { interactive: true, until_idle: false, fresh: true }).await;
        }
        for j in &jobs {
            let (id, title, who) =
                (j["id"].as_str().unwrap_or_default(), j["title"].as_str().unwrap_or_default(), j["member"].as_str().unwrap_or_default());
            say(&format!("  ◌ {who}'s job: {title}  ({id})\n    {}", client::attach_cmd(id)));
            attach::remember(home, id, title, c.on_id().as_deref());
        }
        return Ok(0);
    }
    let mut args = scripted::launch_args(&p.flags, &prompt, cwd);
    scripted::in_project(&c, &mut args).await;
    termctx_cli::attach(&c, p, &mut args, &prompt, cwd, home).await;
    // `--formula f.yml`: the task runs under it, nothing applied, and a formula with problems (validate's) starts
    // nothing (audit G8: this path dropped `--formula`, so its agent was "no harness critic" and the task launched)
    let shell_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(cwd));
    if let Err(e) = tasks_cli::with_formula(&c, &mut args, &p.flags.formula, &code::Opts::default(), &shell_dir).await {
        eprintln!("  ✗ {e}");
        return Ok(1);
    }
    let made = c.cmd("runtime.create", args).await?;
    let id = made.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
    let title = c
        .cmd("runtime.get", json!({ "id": id }))
        .await
        .ok()
        .and_then(|t| t.get("title").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default();
    let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if tty && !p.flags.detach && !id.is_empty() {
        let st = cli::style();
        say(&format!(
            "{} {}  {}",
            wisp_cli_core::term::paint(&st, wisp_cli_core::term::BLUE, "◌"),
            wisp_cli_core::term::bold(&st, &title),
            wisp_cli_core::term::dim(&st, &id)
        ));
        return attach::attach(&c, home, &id, attach::Mode { interactive: true, until_idle: false, fresh: true }).await;
    }
    // a task on a machine is followed there (`--on`): the bare `wisp attach <id>` looked for it here
    say(&format!("  ◌ launched: {title}  ({id})\n    {}", client::attach_cmd(&id)));
    attach::remember(home, &id, &title, c.on_id().as_deref());
    Ok(0)
}
