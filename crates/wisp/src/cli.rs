//! The generated half of the command line (ADR-0022): `wisp <plugin> <verb>` for every command the
//! caller may run, `wisp help [plugin]` and `wisp completions zsh|bash|fish`, all from `cli.catalogue`
//! (wisp.cli). The parsing, help and rendering are wisp-cli-core's; this is the IO around them.
use std::io::IsTerminal;
use std::path::Path;

use serde_json::{Value, json};
use wisp_cli_core::verbs::{self, Catalogue};
use wisp_cli_core::{Images, Style, completions, human};

use crate::client::{CliError, Client, Result};
use crate::scripted::say;

// What `wisp` exits with, one meaning each, so a script can branch on it (`wisp --help` and the wisp skill list them):
// 0 it worked, 1 wisp refused or the task failed, then the three below, and 124 a wait that timed out (as `timeout(1)`).

/// The command line didn't fit (a missing id, a flag or value no command takes): nothing ran.
pub const USAGE_EXIT: i32 = 2;
/// `wisp wait` and `--wait`: the task waits on you (a question, a permission, a turn held before it started). It was 2,
/// a usage error's code, so a script couldn't tell "answer it" from "you typed it wrong".
pub const WAIT_ASKS: i32 = 3;
/// The task a command names isn't there (`wisp show <typo>`): its own code, never a refusal's 1.
pub const NOT_FOUND: i32 = 4;

/// The terminal's width: `COLUMNS`, else `stty size` on the terminal, else 80.
pub fn columns() -> usize {
    if let Some(n) = std::env::var("COLUMNS").ok().and_then(|c| c.parse::<usize>().ok()).filter(|n| *n >= 20) {
        return n;
    }
    #[cfg(unix)]
    if let Ok(tty) = std::fs::File::open("/dev/tty")
        && let Ok(o) = std::process::Command::new("stty").arg("size").stdin(tty).stderr(std::process::Stdio::null()).output()
        && let Some(n) = String::from_utf8_lossy(&o.stdout).split_whitespace().nth(1).and_then(|c| c.parse::<usize>().ok())
        && n >= 20
    {
        return n;
    }
    80
}

/// The terminal's height: `LINES`, else `stty size` on the terminal, else 24.
pub fn lines() -> usize {
    if let Some(n) = std::env::var("LINES").ok().and_then(|c| c.parse::<usize>().ok()).filter(|n| *n >= 5) {
        return n;
    }
    #[cfg(unix)]
    if let Ok(tty) = std::fs::File::open("/dev/tty")
        && let Ok(o) = std::process::Command::new("stty").arg("size").stdin(tty).stderr(std::process::Stdio::null()).output()
        && let Some(n) = String::from_utf8_lossy(&o.stdout).split_whitespace().next().and_then(|c| c.parse::<usize>().ok())
        && n >= 5
    {
        return n;
    }
    24
}

/// How stdout draws: colour on a terminal unless `NO_COLOR` (or `TERM=dumb`); OSC 8 links with colour;
/// inline images in `iTerm2`, `WezTerm` and kitty.
pub fn style() -> Style {
    let tty = std::io::stdout().is_terminal();
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) || std::env::var("TERM").is_ok_and(|t| t == "dumb");
    let width = if tty { columns() } else { std::env::var("COLUMNS").ok().and_then(|c| c.parse().ok()).unwrap_or(80) };
    if !tty || no_color {
        return Style::plain(width);
    }
    let program = std::env::var("TERM_PROGRAM").unwrap_or_default();
    let images = if program == "iTerm.app" || program == "WezTerm" {
        Images::Iterm
    } else if std::env::var_os("KITTY_WINDOW_ID").is_some() || std::env::var("TERM").is_ok_and(|t| t.contains("kitty")) {
        Images::Kitty
    } else {
        Images::None
    };
    Style { images, ..Style::color(width) }
}

/// The catalogue this caller sees, from the running wisp (kept in `<home>/cli-catalogue.json` too).
pub async fn catalogue(c: &Client, home: &Path) -> Result<Catalogue> {
    let list = c.cmd("cli.catalogue", json!({})).await?;
    if let Ok(text) = serde_json::to_vec(&list) {
        let _ = std::fs::write(home.join("cli-catalogue.json"), text);
    }
    let list: Vec<wisp_kernel::CommandInfo> = serde_json::from_value(list).map_err(|e| CliError::said(format!("cli.catalogue: {e}")))?;
    Ok(Catalogue::new(list))
}

/// The catalogue as this wisp offers it, for help, completion and running alike (setup audit B6, C6): Auto's verbs
/// (`wisp router …`) only while its one switch is on (`runtime.auto`, off until the owner reworks it: 2026-11-17).
/// Off, `wisp router …` is a word that's no command, as `wisp help router` says; the code stays.
pub fn offered(mut cat: Catalogue, auto: bool) -> Catalogue {
    if !auto {
        cat.verbs.retain(|v| v.plugin != "router");
    }
    cat
}

/// [`offered`] with the switch read from the running wisp.
pub async fn shown(c: &Client, cat: Catalogue) -> Catalogue {
    let auto = c.cmd("settings.get", json!({ "key": "runtime.auto" })).await.ok() == Some(Value::Bool(true));
    offered(cat, auto)
}

/// [`shown`] only when the words could reach what it puts away (`router`): every other call skips the switch's read.
pub async fn shown_for(c: &Client, cat: Catalogue, first: Option<&String>) -> Catalogue {
    if first.is_some_and(|w| cat.verbs.iter().any(|v| v.plugin == *w && v.plugin == "router")) { shown(c, cat).await } else { cat }
}

/// The command line from `first` on, as typed, each word that needs it in quotes: a refusal's `wisp -- …` way out
/// (audit F orchestration F6: it kept only the words, dropping `--agent codex --on done`, and `--cron "every minute"`
/// lost its quotes).
#[cfg(test)]
pub fn as_typed(argv: &[String], first: &str) -> String {
    let start = argv.iter().position(|a| a == first).unwrap_or(0);
    argv[start..].iter().map(|a| shell_word(a)).collect::<Vec<_>>().join(" ")
}

/// One word as a shell reads it back: bare when it's plain, else in double quotes with `\`, `"`, `$` and `` ` ``
/// escaped.
pub fn shell_word(a: &str) -> String {
    if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+%".contains(c)) {
        a.to_owned()
    } else {
        format!("\"{}\"", a.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`"))
    }
}

/// A verb's folder (`path`, `dir`, `cwd`, `repo`, `folder`) typed relative is this shell's: `wisp git status --path .` said "no
/// such folder: ." (the plugin takes absolute paths; QA round 36). On another machine it's left as typed.
fn here_paths(c: &Client, args: &mut Value) {
    let Some(here) = std::env::current_dir().ok().filter(|_| c.on().is_none()) else { return };
    let Some(map) = args.as_object_mut() else { return };
    for k in ["path", "dir", "cwd", "repo", "folder"] {
        if let Some(Value::String(p)) = map.get_mut(k)
            && !p.is_empty()
            && std::path::Path::new(p.as_str()).is_relative()
            && !p.contains("://")
        {
            *p = here.join(p.as_str()).display().to_string();
        }
    }
}

/// The verbs that start work and run where you are when no folder is given, as `wisp "…"` and `wisp run <name>` do:
/// `workflows run` (its steps ran in empty scratch folders; workflows QA round 3), a task planned with `later plan` and a
/// new crew member, as the app's editor starts them in the open project (each ran in a scratch folder under no project;
/// QA 2026-12-02). On another machine nothing is assumed.
fn here_by_default(c: &Client, verb: &str, args: &mut Value) {
    let Some(here) = std::env::current_dir().ok().filter(|_| c.on().is_none()) else { return };
    let unset = |args: &Value, k: &str| args.get(k).is_none_or(Value::is_null);
    let key = match verb {
        "workflows.run" if unset(args, "project") && unset(args, "cwd") => "cwd",
        "crew.create" if unset(args, "cwd") && unset(args, "machine") && unset(args, "sandbox") => "cwd",
        "later.plan" if args.get("kind").and_then(Value::as_str) == Some("task") && unset(args, "body") && unset(args, "folder") => {
            "folder"
        }
        _ => return,
    };
    if let Some(map) = args.as_object_mut() {
        map.insert(key.into(), json!(here.display().to_string()));
    }
}

/// `wisp machines get|connect|remove … <name>`: a machine's name, as `--on` takes it, is its id (an id first, then a
/// name in any case; one two machines have is refused with their ids). The name said "No such machine." (QA
/// 2026-11-30).
async fn machine_by_name(c: &Client, cmd: &str, args: &mut Value) -> Result<()> {
    if !cmd.starts_with("machines.") || matches!(cmd, "machines.add" | "machines.list" | "machines.route") {
        return Ok(());
    }
    let Some(word) = args.get("id").and_then(Value::as_str).map(str::to_owned) else { return Ok(()) };
    let list = c.cmd("machines.list", json!({})).await?;
    if list.as_array().is_some_and(|l| l.iter().any(|p| p.get("id").and_then(Value::as_str) == Some(&word))) {
        return Ok(());
    }
    match crate::client::find_peer(&list, &word) {
        Ok((id, _)) => args["id"] = json!(id),
        // no machine by that name either: the command says so itself
        // these verbs take the id as their word, not `--on` (which would send the command to that machine)
        Err(e) if e.contains("are named") => {
            let verb = cmd.trim_start_matches("machines.");
            let ids: Vec<&str> = list
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(&word)))
                .filter_map(|p| p.get("id").and_then(Value::as_str))
                .collect();
            let by = ids.iter().map(|i| format!("wisp machines {verb} {i}")).collect::<Vec<_>>().join(" or ");
            return Err(CliError::said(format!("{} machines are named {word}: {by}", ids.len())));
        }
        Err(_) => {}
    }
    Ok(())
}

/// The words after the verb, as typed: from the raw argv (the global parser has eaten flags such as
/// `--mode` that a command may declare too).
/// The flags typed between the verb's own words (`machines --json get`): the parser took them as wisp's.
fn between(argv: &[String], words: &[String], taken: usize) -> Vec<String> {
    let mut want = words.iter().take(taken).peekable();
    let mut out = Vec::new();
    let mut it = argv.iter();
    // and before the group (`wisp --draft machines get bee` dropped `--draft`; QA round 43)
    while let Some(a) = it.next() {
        if want.peek().is_none() {
            break;
        }
        if want.peek().is_some_and(|w| *w == a) {
            want.next();
        } else if a.starts_with('-') {
            out.push(a.clone());
            // its value, for a flag that takes one
            if !a.contains('=') && crate::args::takes_value(a) == Some(true) {
                it.next();
            }
        }
    }
    out
}

/// After the verb's own words wherever they sit: a flag between the group and its verb (`wisp machines --json get bee`)
/// made the verb's argument "get bee" (QA round 38).
fn rest_after(argv: &[String], words: &[String], taken: usize) -> Vec<String> {
    let mut want = words.iter().take(taken).peekable();
    let mut at = 0;
    for (i, a) in argv.iter().enumerate() {
        if want.peek().is_some_and(|w| *w == a) {
            want.next();
            at = i + 1;
            if want.peek().is_none() {
                break;
            }
        }
    }
    argv.get(at..).map(<[String]>::to_vec).unwrap_or_default()
}

/// `wisp <plugin> <verb> …` when the words name one; None: they don't (a task, then).
pub async fn generated(c: &Client, cat: &Catalogue, words: &[String], argv: &[String]) -> Result<Option<i32>> {
    let Some((v, taken)) = cat.resolve(words) else { return Ok(None) };
    // a verb whose plugin waits for its first call is listed without its argument type: ask again with it woken, so
    // its flags are checked (a flag it doesn't take refused, not sent as a field) and `--help` lists them
    let woken;
    let (v, taken) = if v.info.args.is_none() {
        let list = c.cmd("cli.catalogue", json!({ "wake": v.info.id })).await?;
        let list: Vec<wisp_kernel::CommandInfo> =
            serde_json::from_value(list).map_err(|e| CliError::said(format!("cli.catalogue: {e}")))?;
        woken = Catalogue::new(list);
        woken.resolve(words).filter(|(w, _)| w.info.args.is_some()).unwrap_or((v, taken))
    } else {
        (v, taken)
    };
    // a flag between the group and its verb is wisp's or nothing: `crew --agent codex list` dropped it (QA round 39)
    if let Some(bad) = between(argv, words, taken).into_iter().find(|a| {
        !matches!(a.split_once('=').map_or(a.as_str(), |(k, _)| k), "--json" | "--on" | "--port" | "-p" | "--cwd" | "-C" | "--no-open")
    }) {
        eprintln!("  ✗ wisp {} doesn't take {bad} (wisp {} --help)", words[..taken].join(" "), words[..taken].join(" "));
        return Ok(Some(USAGE_EXIT));
    }
    let (own, rest) = verbs::own(&rest_after(argv, words, taken), &v.spec);
    // a `--on`/`--port`/`--cwd` the parser kept as a word (after a plugin's name it can't tell): taken off here it was
    // dropped, and the verb ran on this machine (QA round 54)
    if let Some(g) = own.globals.iter().find(|g| g.split(' ').next().is_some_and(|f| words.iter().any(|w| w == f))) {
        let flag = g.split(' ').next().unwrap_or_default();
        eprintln!("  ✗ {flag} after the verb isn't read: put it first, wisp {g} {} …", words[..taken].join(" "));
        return Ok(Some(USAGE_EXIT));
    }
    if own.help {
        say(&verbs::help_verb(v));
        return Ok(Some(0));
    }
    // a JSON flag given as `@file` reads the file (`wisp workflows test --spec @flow.json`: it was refused as the text
    // "@flow.json"; ADR-0202, a real run)
    let Ok(rest) = json_files(&v.spec, rest).map_err(|e| eprintln!("  ✗ {e}")) else { return Ok(Some(USAGE_EXIT)) };
    let mut args = match verbs::build(v, &rest) {
        Ok(a) => a,
        Err(u) => {
            // every refusal says the way out (QA round 14)
            // the verb's words and what it reads (its own `--on done`, `--cron "every minute"`: audit F6) as the prompt,
            // after this run's machine and launch flags (`--mode plan` went into the prompt; QA round 34)
            // (the launch flags are in the head only: after `--` they became the prompt's words; QA round 37)
            let verb: Vec<String> = words[..taken].iter().map(|w| shell_word(w)).collect();
            // a field the verb needs: its help, never a prompt (`wisp history list` offered a paid "history list"; QA
            // round 41)
            if u.to_string().contains("needs --") {
                eprintln!("  ✗ {u}\n  wisp {} --help lists what it takes", verb.join(" "));
                return Ok(Some(USAGE_EXIT));
            }
            // the verb's line as typed after `--` (its own `--port`, `--agent`, `--on done` are its fields, not wisp's:
            // they moved before `--` and ran the task elsewhere; QA round 46); before it, what was typed before the group
            let at = argv.iter().position(|a| *a == words[0]).unwrap_or(0);
            let head = format!("{} {}", crate::client::wisp_here(), crate::words::launch_flags_of(&argv[..at], &[]));
            let tail: Vec<String> = rest.iter().map(|w| shell_word(w)).collect();
            eprintln!("  ✗ {u}\n  a task that says this: {} -- {} {}", head.trim_end(), verb.join(" "), tail.join(" "));
            return Ok(Some(USAGE_EXIT));
        }
    };
    machine_by_name(c, &v.info.id, &mut args).await?;
    here_paths(c, &mut args);
    here_by_default(c, &v.info.id, &mut args);
    // a task as every task verb takes it: `last`, a short id (`goal set last …` said "no task last"; QA round 40)
    // the verbs whose `id` (ship's `session`) is a task (QA rounds 40, 41, 46)
    let tasks = ["goal.", "runtime.", "review.", "threads.", "terminal.", "worktrees.", "risk.", "history.", "lsp."];
    let task_key = if v.info.id.starts_with("ship.") {
        "session"
    } else if tasks.iter().any(|t| v.info.id.starts_with(t)) {
        "id"
    } else {
        "sessionId"
    };
    // (a task that isn't there is "no task", exit 4: `goal check nonexistent` said "No finished turn", exit 1)
    // and the other fields that name a task (`sandbox drop --task LAST` dropped nothing, `runtime agent sessions last`
    // said "no task last"; QA round 47)
    for k in [task_key, "sessionId", "session", "taskId", "task", "parentId", "of"] {
        if let Some(Value::String(s)) = args.get(k).cloned().filter(|s| s.as_str().is_some_and(|s| !s.is_empty())) {
            // `LAST` in any case is `last`, as the task verbs take it (QA round 41)
            let s = if s.eq_ignore_ascii_case("last") { "last".to_owned() } else { s };
            // one task: the field took every word after it (`runtime stop last now please` said "no task last now
            // please", exit 4; QA round 45)
            if s.contains(char::is_whitespace) {
                return Err(CliError::Usage(format!("wisp {} takes one task, not \"{s}\"", words[..taken].join(" "))));
            }
            // `later cancel <x>` takes a plan's id too: a word that's neither `last` nor a short id goes as typed, and
            // later says what's there (it said "no task <plan>"; CI on #1170, audit H7)
            if v.info.id.starts_with("later.") && s != "last" && !crate::args::short_id(&s) {
                continue;
            }
            // a sandbox's task is keyed `<peer>:<id>` (it lives on the sandbox's own wisp, so `runtime.get` here never
            // finds it): `sandbox of-task --task <peer>:<id>` said "no task", exit 4
            if v.info.id.starts_with("sandbox.") && sandbox_task_key(&s) {
                continue;
            }
            args[k] = Value::String(crate::scripted::task_id(c, &s).await?);
        }
    }
    let named = goal_by_name(&v.info.id, &rest, &mut args);
    let sent = args.clone();
    // what `crew update` changes, said against the member as it was (audit I7)
    let before = if v.info.id == "crew.update" { c.cmd("crew.get", json!({ "id": args.get("id") })).await.ok() } else { None };
    let out = match c.cmd(&v.info.id, args).await {
        Err(CliError::Http { status, message, body }) if named && message.contains("no goal named") => {
            return Err(CliError::Http { status, message: format!("{message}; use --text \"…\" for words"), body });
        }
        // a field the verb needs, not given: the command line's (2), named as its flag (`git status` said serde's
        // "missing field `path`", exit 1; QA round 36)
        Err(CliError::Http { message, .. }) if message.contains("missing field `") => {
            let field = message.split('`').nth(1).unwrap_or_default();
            return Err(CliError::Usage(format!(
                "wisp {} needs --{field} (wisp {} --help)",
                words[..taken].join(" "),
                words[..taken].join(" ")
            )));
        }
        r => r?,
    };
    // a verb that answers `{"error": …}` failed (`runtime agent stats last` printed it, exit 0; QA round 47)
    if let Some(e) = out.as_object().filter(|o| o.len() == 1).and_then(|o| o.get("error")).and_then(Value::as_str) {
        return Err(CliError::said(e.to_owned()));
    }
    let json = own.json || argv.iter().any(|a| a == "--json");
    match crate::said::said(&v.info.id, &sent, &out, before.as_ref()).filter(|_| !json) {
        Some(line) => say(&line),
        None => print_result(&out, json),
    }
    Ok(Some(0))
}

/// `wisp goal set <task> <name>`: one word after the task is a declared goal's name, refused when no goal has it, as
/// `--goal` is at launch; `--text "…"` (or several words, which no name is) sets words. True: the word was sent as a
/// name. Audit G16: `wisp goal set <task> nevr`, a typo of `never`, silently became the goal "nevr".
/// A task as the app keys one on another wisp, `<peer>:<id>` (both parts plain words), which only that wisp knows.
fn sandbox_task_key(s: &str) -> bool {
    let plain = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    s.split_once(':').is_some_and(|(peer, id)| plain(peer) && plain(id))
}

fn goal_by_name(id: &str, rest: &[String], args: &mut Value) -> bool {
    let flag = |f: &str| rest.iter().any(|a| a == f || a.starts_with(&format!("{f}=")));
    if id != "goal.set" || flag("--text") || flag("--name") {
        return false;
    }
    let Some(word) = args.get("text").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty() && !t.contains(char::is_whitespace))
    else {
        return false;
    };
    args["name"] = json!(word);
    args["text"] = json!("");
    true
}

pub fn print_result(v: &Value, json: bool) {
    if json {
        say(&serde_json::to_string_pretty(v).unwrap_or_default());
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_millis()).ok());
    say(&human::render(v, &style(), now).join("\n"));
}

/// `wisp help` and `wisp help <plugin>` (`wisp help <plugin> <verb>` is that verb's `--help`).
pub fn help(cat: &Catalogue, words: &[String]) -> i32 {
    // `wisp help runtime "queue order"`: a quoted verb as its list prints it is its words (audit B #15)
    let words: Vec<String> = words.iter().flat_map(|w| w.split_whitespace()).map(str::to_owned).collect();
    match words.get(1..).unwrap_or_default() {
        [] => say(&verbs::help_all(cat, crate::args::HELP)),
        [p] => {
            let Some(h) = help_one(cat, p) else {
                // `wisp help me` (QA round 15 #6): how to get help, and the way to a task
                let h = crate::words::hint_head();
                eprintln!(
                    "  ✗ wisp help {p}: no command or plugin named {p}\n  wisp help lists every command and plugin; wisp help <plugin> its verbs; wisp --help the usage\n  a task that says this: {h} -- help {p}"
                );
                return USAGE_EXIT;
            };
            say(&h);
        }
        more => {
            let Some((v, _)) = cat.resolve(more) else {
                if cat.has_plugin(&more[0]) || crate::words::is_group(&more[0]) {
                    eprintln!("  ✗ no command wisp {}: wisp help {} lists its verbs", more.join(" "), more[0]);
                } else {
                    // `wisp help me fix the login page`: never a task (audit B #15), the way to one is said
                    let h = crate::words::hint_head();
                    eprintln!(
                        "  ✗ wisp help {}: no command or plugin named {}\n  wisp help lists every command and plugin\n  a task that says this: {h} -- help {}",
                        more.join(" "),
                        more[0],
                        more.join(" ")
                    );
                }
                return USAGE_EXIT;
            };
            say(&verbs::help_verb(v));
        }
    }
    0
}

/// `wisp help <word>`, and `wisp <word> --help` alike: a built-in group's usage (QA round 11 #2) or the lines HELP
/// documents a command with (audit I IS10: 30 commands `wisp help` lists were "no command or plugin named …"), then
/// its plugin's verbs (audit M5: `wisp ship --help` listed the ship plugin's and lost `wisp ship <id>`); a plugin's
/// verbs alone. None: no command or plugin of that name.
pub fn help_one(cat: &Catalogue, p: &str) -> Option<String> {
    let verbs = verbs::help_plugin(cat, p);
    let usage = if crate::words::is_group(p) { Some(crate::words::usage(p)) } else { crate::words::documented(p) };
    // a group the usage doesn't document (`settings`): its verbs, not "needs more" (audit G GS10)
    match (usage.filter(|u| !u.contains(" needs more: ") || verbs.is_none()), verbs) {
        (Some(u), Some(v)) => Some(crate::words::with_verbs(&u, &v)),
        (u, v) => v.or(u),
    }
}

/// The catalogue the last [`catalogue`] read left in `home`, for help and refusals when nothing answers: they never
/// start wisp (audit M3). Auto's verbs are left out, as [`offered`] does with its switch off.
pub fn cached(home: &Path) -> Option<Catalogue> {
    let list: Vec<wisp_kernel::CommandInfo> = serde_json::from_slice(&std::fs::read(home.join("cli-catalogue.json")).ok()?).ok()?;
    Some(offered(Catalogue::new(list), false))
}

/// `wisp sdk types ts|py [FILE]`: the SDKs' typed commands, printed or written to FILE.
pub fn sdk_types(cat: &Catalogue, lang: Option<&String>, out: Option<&String>) -> i32 {
    let Some(text) = lang.and_then(|l| wisp_cli_core::sdk::types(cat, l)) else {
        eprintln!("  ✗ wisp sdk types ts|py [FILE]");
        return USAGE_EXIT;
    };
    match out {
        None => {
            // the text ends with its own newline
            say(text.strip_suffix('\n').unwrap_or(&text));
            0
        }
        Some(f) => match std::fs::write(f, text) {
            Ok(()) => {
                say(&format!("  ✓ wrote {f}"));
                0
            }
            Err(e) => {
                eprintln!("  ✗ couldn't write {f}: {e}");
                1
            }
        },
    }
}

/// `wisp completions zsh|bash|fish`: from the running wisp when one answers (`c`), else from the catalogue it last left
/// here or the built-in words alone, never starting one (audit cli-r6: it spawned a background wisp to print a script).
pub async fn completions(c: Option<&Client>, cat: Option<&Catalogue>, shell: Option<&String>) -> i32 {
    let extra = match c {
        Some(c) => live_extra(c).await,
        None => builtin_extra(),
    };
    let none = Catalogue::new(Vec::new());
    let Some(s) = completions_script(cat.unwrap_or(&none), shell, &extra) else {
        eprintln!("  ✗ wisp completions zsh|bash|fish");
        return USAGE_EXIT;
    };
    say(&s);
    0
}

/// The script for `shell` (None: no such shell), from the catalogue and what it doesn't say.
pub fn completions_script(cat: &Catalogue, shell: Option<&String>, extra: &completions::Extra) -> Option<String> {
    shell.and_then(|sh| completions::script_with(sh, cat, &crate::args::COMMANDS, extra))
}

/// What completion knows with nothing running: wisp's own groups' verbs and export's flags (no harnesses, settings or
/// goals: those are the running wisp's).
pub fn builtin_extra() -> completions::Extra {
    completions::Extra {
        groups: crate::words::group_verbs(),
        after: vec![("export".to_owned(), EXPORT_FLAGS.map(str::to_owned).to_vec())],
        ..completions::Extra::default()
    }
}

const EXPORT_FLAGS: [&str; 5] = ["--format", "--out", "--include", "--with-deps", "--single-file"];

async fn live_extra(c: &Client) -> completions::Extra {
    // what the catalogue doesn't say (setup audit F27): wisp's own groups' verbs, the harnesses, the setting keys
    // every harness here, as `--agent` takes it (setup audit B10: accounts' rows named only claude and codex)
    let agents = c.cmd("runtime.agents", json!({})).await.ok();
    let settings = c.cmd("settings.list", json!({})).await.ok();
    let strings = |v: Option<&Value>, k: &str| -> Vec<String> {
        v.and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.get(k).and_then(Value::as_str).map(str::to_owned)).collect()
    };
    // an enum setting's values, after its key (B10: `wisp settings set worktrees.max <TAB>` offered flags)
    let values = settings
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let vs: Vec<String> = x.pointer("/decl/values")?.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            Some((x.get("key")?.as_str()?.to_owned(), vs)).filter(|(_, vs)| !vs.is_empty())
        })
        .collect();
    // `wisp export <TAB>`: the kinds this wisp has (by section, as a formula names them), then export's flags
    let kinds = c.cmd("resources.kinds", json!({})).await.ok();
    let mut export = strings(kinds.as_ref(), "section");
    export.extend(EXPORT_FLAGS.map(str::to_owned));
    // `--goal <TAB>`: the goals declared by name (`goals:` in a formula, ADR-0110; none from a wisp without wisp.goal)
    let goals = c.cmd("goal.declared", json!({})).await.ok();
    completions::Extra {
        groups: crate::words::group_verbs(),
        agents: strings(agents.as_ref(), "id"),
        settings: strings(settings.as_ref(), "key"),
        values,
        after: vec![("export".to_owned(), export)],
        goals: strings(goals.as_ref(), "name"),
    }
}

/// `wisp help [word]` with nothing running and no catalogue left here (audit cli-r6: it started a background wisp to
/// print the usage): the usage, a built-in word's lines, or the refusal `help` says for a word that's none (exit 2).
pub fn help_alone(words: &[String]) -> i32 {
    let words: Vec<String> = words.iter().flat_map(|w| w.split_whitespace()).map(str::to_owned).collect();
    match words.get(1) {
        None => say(crate::args::HELP),
        Some(p) => {
            let usage = if crate::words::is_group(p) { Some(crate::words::usage(p)) } else { crate::words::documented(p) };
            let Some(u) = usage else {
                let h = crate::words::hint_head();
                eprintln!(
                    "  ✗ wisp help {}: no command named {p} (wisp isn't running, so plugins' commands aren't listed)\n  wisp help lists every command; wisp --help the usage\n  a task that says this: {h} -- help {}",
                    words[1..].join(" "),
                    words[1..].join(" ")
                );
                return USAGE_EXIT;
            };
            say(&u);
        }
    }
    0
}

/// Every JSON-typed flag whose value is `@<file>`: the file's text instead (`@@x` is the text `@x`).
fn json_files(spec: &wisp_cli_core::decl::ArgSpec, rest: Vec<String>) -> std::result::Result<Vec<String>, String> {
    let json_flag = |flag: &str| spec.field(flag).is_some_and(|f| f.kind == wisp_cli_core::decl::Kind::Json);
    let read = |flag: &str, v: &str| -> std::result::Result<String, String> {
        if let Some(t) = v.strip_prefix("@@") {
            return Ok(format!("@{t}"));
        }
        let path = &v[1..];
        std::fs::read_to_string(path).map(|t| t.trim().to_owned()).map_err(|e| format!("--{flag} @{path}: {e}"))
    };
    let mut out = Vec::with_capacity(rest.len());
    let mut it = rest.into_iter().peekable();
    while let Some(w) = it.next() {
        let Some(flag) = w.strip_prefix("--") else {
            out.push(w);
            continue;
        };
        if let Some((name, v)) = flag.split_once('=') {
            if v.starts_with('@') && json_flag(name) {
                out.push(format!("--{name}={}", read(name, v)?));
                continue;
            }
            out.push(w);
            continue;
        }
        let takes = json_flag(flag) && it.peek().is_some_and(|n| n.starts_with('@'));
        let name = flag.to_owned();
        out.push(w);
        if takes && let Some(v) = it.next() {
            out.push(read(&name, &v)?);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::*;

    /// ADR-0162: a sandbox's task, keyed `<peer>:<id>`, goes as typed (`runtime.get` here never finds it); `last`, a
    /// short id, a bare id or something else isn't one.
    #[test]
    fn a_sandbox_task_key_is_a_peer_and_an_id() {
        assert!(sandbox_task_key("26a7be:01a239627f4671938bfb0c67651c0471"));
        assert!(!sandbox_task_key("01a239627f4671938bfb0c67651c0471"));
        assert!(!sandbox_task_key("last"));
        assert!(!sandbox_task_key(":01a2"));
        assert!(!sandbox_task_key("26a7be:"));
        assert!(!sandbox_task_key("a b:c"));
    }

    /// Audit G16: the word after the task is a goal's name; `--text`, or several words, are words.
    #[test]
    fn goal_set_sends_one_word_as_a_name_audit_g16() {
        let w = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let mut a = json!({ "id": "t1", "text": "nevr" });
        assert!(goal_by_name("goal.set", &w("t1 nevr"), &mut a));
        assert_eq!(a, json!({ "id": "t1", "text": "", "name": "nevr" }));
        for (rest, text) in [("t1 --text nevr", "nevr"), ("t1 --text=nevr", "nevr"), ("t1 the tests pass", "the tests pass"), ("t1", "")] {
            let mut a = json!({ "id": "t1", "text": text });
            assert!(!goal_by_name("goal.set", &w(rest), &mut a), "{rest}");
            assert_eq!(a["text"], text, "{rest}");
        }
        assert!(!goal_by_name("crew.update", &w("t1 x"), &mut json!({ "id": "t1", "text": "x" })), "only goal.set");
    }

    /// cli-r6: `wisp completions` with nothing running started a background wisp; with no client and no catalogue it
    /// still writes a script with the built-in commands and groups.
    #[test]
    fn completions_without_a_running_wisp_still_name_the_built_in_commands() {
        let none = Catalogue::new(Vec::new());
        for sh in ["zsh", "bash", "fish"] {
            let s = completions_script(&none, Some(&sh.to_owned()), &builtin_extra()).unwrap_or_else(|| panic!("{sh}: no script"));
            for word in ["attach", "ls", "wait", "export"] {
                assert!(s.contains(word), "{sh}: no {word}");
            }
        }
        assert!(completions_script(&none, Some(&"tcsh".to_owned()), &builtin_extra()).is_none());
        assert!(completions_script(&none, None, &builtin_extra()).is_none());
    }

    /// cli-r6: `wisp help` with nothing running and no catalogue: the usage, a built-in's lines, exit 2 for no command.
    #[test]
    fn help_with_nothing_running_says_the_usage() {
        let w = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(help_alone(&w("help")), 0);
        assert_eq!(help_alone(&w("help ls")), 0);
        assert_eq!(help_alone(&w("help crew")), 0);
        assert_eq!(help_alone(&w("help nosuchword")), USAGE_EXIT);
    }

    /// Audit M5: `wisp ship --help` (and `wisp help ship`) listed only the ship plugin's verbs: `wisp ship <id>` and its
    /// `--draft` were nowhere. A built-in command that's also a plugin's name says its own form first, then the verbs.
    #[test]
    fn a_built_in_that_is_a_plugin_too_says_its_own_form_then_the_verbs_audit_m5() {
        let cmd = |id: &str, title: &str| wisp_kernel::CommandInfo {
            id: id.into(),
            plugin: "wisp.x".into(),
            title: Some(title.into()),
            read_only: false,
            permission: id.replace('.', ":"),
            args: Some("{ id: string, }".into()),
            ui_only: None,
        };
        let cat =
            Catalogue::new(vec![cmd("ship.merge", "Merge its PR"), cmd("settings.get", "Read a setting"), cmd("review.maybe", "Maybe")]);
        let ship = help_one(&cat, "ship").unwrap();
        assert!(ship.contains("wisp ship <id>") && ship.contains("--draft") && ship.contains("\nmore:\n"), "{ship}");
        assert!(ship.find("wisp ship <id>") < ship.find("merge"), "its own form first: {ship}");
        // nothing of the plugin's: the usage alone; a group HELP doesn't document: the verbs alone; a plugin's: its verbs
        assert!(help_one(&Catalogue::new(Vec::new()), "ship").is_some_and(|h| h.contains("--draft") && !h.contains("more:")));
        let settings = help_one(&cat, "settings").unwrap();
        assert!(settings.contains("get") && !settings.contains("needs more"), "{settings}");
        assert!(help_one(&cat, "review").is_some_and(|h| h.contains("maybe")));
        assert_eq!(help_one(&cat, "frobnicate"), None);
    }

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && !p.ends_with("node_modules") && !p.ends_with("dist") {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "ts" || x == "tsx") {
                out.push(p);
            }
        }
    }

    /// Every command the plugin manifests declare.
    fn declared() -> Vec<wisp_kernel::CommandInfo> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(root().join("plugins")).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(e.path().join("host/wisp-plugin.json")) else { continue };
            let m: Value = serde_json::from_str(&text).unwrap();
            for c in m["contributes"]["commands"].as_array().into_iter().flatten() {
                out.push(wisp_kernel::CommandInfo {
                    id: c["id"].as_str().unwrap().to_owned(),
                    plugin: m["id"].as_str().unwrap().to_owned(),
                    title: c["title"].as_str().map(str::to_owned),
                    read_only: false,
                    permission: String::new(),
                    args: None,
                    ui_only: c["uiOnly"].as_str().map(str::to_owned),
                });
            }
        }
        out
    }

    /// The command ids the UI calls (`defineCommand({ id: '…' })`).
    fn ui_calls() -> BTreeSet<String> {
        let mut paths = Vec::new();
        for d in ["packages/shell/src", "packages/client/src", "apps/web/src"] {
            files(&root().join(d), &mut paths);
        }
        for e in std::fs::read_dir(root().join("plugins")).unwrap().flatten() {
            files(&e.path().join("ui/src"), &mut paths);
        }
        let mut out = BTreeSet::new();
        for p in paths {
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            for (at, _) in text.match_indices("defineCommand") {
                let near = &text[at..text.len().min(at + 400)];
                if let Some(i) = near.find("id: '") {
                    let id: String = near[i + 5..].chars().take_while(|c| *c != '\'').collect();
                    if id.contains('.') {
                        out.insert(id);
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_command_the_ui_calls_has_a_cli_path() {
        let cat = Catalogue::new(declared());
        // every declared command resolves from its own path
        for v in &cat.verbs {
            let mut words = vec![v.plugin.clone()];
            words.extend(v.words.iter().cloned());
            assert_eq!(
                cat.resolve(&words).map(|(x, _)| x.info.id.clone()),
                Some(v.info.id.clone()),
                "wisp {} doesn't reach {}",
                words.join(" "),
                v.info.id
            );
        }
        let calls = ui_calls();
        assert!(calls.len() > 20, "the UI's commands were found: {calls:?}");
        let missing: BTreeSet<String> = calls.iter().filter(|id| cat.by_id(id).is_none()).cloned().collect();
        // the known gaps (UI written ahead of its host): the list only shrinks
        let known: BTreeSet<String> = std::fs::read_to_string(root().join("plugins/cli/parity-gaps.txt"))
            .unwrap()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_owned)
            .collect();
        let new: Vec<&String> = missing.difference(&known).collect();
        assert!(new.is_empty(), "the UI calls commands no manifest declares, so the CLI can't reach them: {new:?}");
        let closed: Vec<&String> = known.difference(&missing).collect();
        assert!(closed.is_empty(), "these have a host command now: take them off plugins/cli/parity-gaps.txt: {closed:?}");
    }

    /// Audit B #15: `wisp help runtime` lists "queue order"; asking help for that spelling shows the verb's help.
    #[test]
    fn help_for_a_verb_spelled_as_its_list_prints_it_shows_its_help() {
        let cat = Catalogue::new(declared());
        let w = |x: &[&str]| x.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(help(&cat, &w(&["help", "runtime", "queue order"])), 0);
        assert_eq!(help(&cat, &w(&["help", "runtime", "queue", "send-now"])), 0);
        assert_eq!(help(&cat, &w(&["help", "runtime", "no such verb"])), USAGE_EXIT);
    }

    /// Audit F orchestration F6: the hint kept the words only (`wisp -- crew create --name Bob proj`) and lost the
    /// quotes of `--cron "every minute"`.
    #[test]
    fn a_refusals_way_out_keeps_every_flag_and_its_quotes_audit_f_orchestration_f6() {
        let argv: Vec<String> = [
            "--port",
            "9",
            "crew",
            "create",
            "--name",
            "Bob",
            "--agent",
            "codex",
            "--on",
            "done",
            "--cron",
            "every minute",
            "--x",
            "it's \"q\" $HOME",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(
            as_typed(&argv, "crew"),
            r#"crew create --name Bob --agent codex --on done --cron "every minute" --x "it's \"q\" \$HOME""#
        );
    }

    #[test]
    fn rest_after_reads_the_raw_words() {
        let argv: Vec<String> = ["--port", "9", "crew", "create", "--mode", "auto"].map(str::to_owned).to_vec();
        let words: Vec<String> = ["crew", "create"].map(str::to_owned).to_vec();
        assert_eq!(rest_after(&argv, &words, 2), ["--mode", "auto"]);
        // a flag between the group and the verb (QA round 38)
        let argv: Vec<String> = ["machines", "--json", "get", "bee"].map(str::to_owned).to_vec();
        let words: Vec<String> = ["machines", "get", "bee"].map(str::to_owned).to_vec();
        assert_eq!(rest_after(&argv, &words, 2), ["bee"]);
    }

    /// Audit C6: `wisp help router` said there's no such command while `wisp router` ran and talked about Auto. While
    /// `runtime.auto` is off the router plugin is put away: its verbs neither resolve nor list, so `wisp router …`
    /// answers like any word that's no command, as help does. On, it's back.
    #[test]
    fn auto_off_puts_the_router_away_for_running_too_audit_c6() {
        let w = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let off = offered(Catalogue::new(declared()), false);
        assert!(off.resolve(&w(&["router", "preview"])).is_none());
        assert!(!off.plugins().iter().any(|(p, _)| *p == "router"));
        assert!(off.resolve(&w(&["settings", "get"])).is_some(), "the rest stays");
        let on = offered(Catalogue::new(declared()), true);
        assert!(on.resolve(&w(&["router", "preview"])).is_some());
        assert_eq!(
            crate::words::not_a_task(&w(&["router"]), crate::args::Literal::No, &[]),
            Some(crate::words::NotATask::Unknown("router".into())),
            "with the plugin away, `wisp router` is a word that's no command"
        );
    }
}
