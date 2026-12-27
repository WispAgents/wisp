use super::*;
use crate::args::parse;
use std::path::Path;

fn p(args: &[&str]) -> crate::args::Parsed {
    let v: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    parse(&v, None, Path::new("/home/ada"), Path::new("/work")).unwrap()
}

fn w(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

/// Round 255: `wisp tasks` (no flags) launched an agent with the prompt "tasks". A command word alone,
/// or with a flag the parser doesn't know, is never a task; v1 had the same trap for `wisp ship`,
/// `wisp merge`, `wisp btw` and `wisp run` without their argument.
#[test]
fn a_known_command_word_alone_is_never_a_task() {
    for word in ["tasks", "ship", "merge", "btw", "run", "attach", "plan", "share", "cloud", "grid"] {
        let x = p(&[word]);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Usage(word.to_owned())), "{word}");
    }
    let x = p(&["tasks", "--touchng", "src/a.rs"]);
    assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Usage("tasks".to_owned())), "an unknown flag isn't a prompt");
    assert!(usage("tasks").contains("wisp tasks --touching <path>"), "{}", usage("tasks"));
    assert!(usage("ship").contains("wisp ship <id>"), "{}", usage("ship"));
    assert!(usage("validate").contains("wisp diff|validate -f F"), "{}", usage("validate"));
    // audit H HS2: `wisp help trigger` said "needs more"; it lists its 14 verbs, the alias the same ones
    let all = "add|ls|list|rm|remove|off|on|fire|test|why|log|resume|approve|sources";
    assert!(usage("trigger").contains(&format!("wisp trigger {all}")) && !usage("trigger").contains("needs more"), "{}", usage("trigger"));
    assert!(usage("triggers").contains(&format!("wisp triggers {all}")), "{}", usage("triggers"));
    assert!(own_verb("triggers", "off") && own_verb("triggers", "on"), "the alias takes off and on");
    let verbs = |c: &str| VERB_PATHS.iter().find(|p| p.cmd == c).map(|p| p.verbs.to_vec()).unwrap();
    assert_eq!(verbs("trigger"), verbs("triggers"), "the alias takes the same verbs");
    assert!(usage("tui").contains("wisp -- tui"), "a word without a help line still says how to make it a task");
    assert!(usage("list").contains("wisp ls") && usage("list").contains("wisp -- list"), "{}", usage("list"));
    assert!(usage("plugins").contains("wisp plugin new") && usage("plugins").contains("wisp -- plugins"), "{}", usage("plugins"));
}

#[test]
fn a_word_one_or_two_letters_off_a_command_asks_did_you_mean() {
    for (typo, cmd) in [("tsks", "tasks"), ("taks", "tasks"), ("sl", "ls"), ("shwo", "show"), ("recipies", "recipes"), ("Tasks", "tasks")] {
        let x = p(&[typo]);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Near(cmd.to_owned())), "{typo}");
    }
    // a plugin from the catalogue: its verbs, and a typo of it
    let plugins = w(&["runtime", "settings"]);
    assert_eq!(not_a_task(&w(&["runtime"]), Literal::No, &plugins), Some(NotATask::Plugin("runtime".to_owned())));
    assert_eq!(not_a_task(&w(&["setings"]), Literal::No, &plugins), Some(NotATask::Near("settings".to_owned())));
}

#[test]
fn a_real_prompt_is_still_a_task() {
    for words in [
        &["fix", "the", "add", "bug"][..],
        &["fix the add bug"],
        &["tasks", "are", "slow", "to", "list"],
        &["ship", "the", "docs"],
        &["help me"],
        &["run", "the", "tests"],
        &["enable", "2fa", "on", "login"],
        &["plan", "the", "migration", "-", "postgres", "first"],
        &["tasks", "are", "slow", "--", "fix", "them"],
    ] {
        let x = p(words);
        assert_eq!(not_a_task(&x.words, x.literal, &w(&["runtime"])), None, "{words:?}");
    }
    // `--` first: whatever follows is the task, a command word too (`wisp -- tasks`)
    let x = p(&["--", "tasks"]);
    assert_eq!(not_a_task(&x.words, x.literal, &[]), None);
    assert_eq!(x.words, ["tasks"]);
}

/// TRY-7 audit: `wisp get <id>` launched an agent with the prompt "get 01a1e9…". Another tool's word for one of wisp's
/// says which (`get` is `show`), and an unknown word followed by task ids is never a task.
#[test]
fn another_tools_word_or_an_unknown_one_with_a_task_id_is_never_a_task() {
    let id = "01a1e9e05eb676c799c41712ad5656b7";
    for (theirs, ours) in [("get", "show"), ("view", "show"), ("cat", "show"), ("status", "show"), ("logs", "attach")] {
        let x = p(&[theirs, id]);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Near(ours.to_owned())), "{theirs}");
    }
    let x = p(&["fetch", id]);
    assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Unknown("fetch".to_owned())));
    let x = p(&["fetch", "local:01a1e9e05eb6"]);
    assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Unknown("fetch".to_owned())), "a peer-keyed id too");
    // still tasks: a prompt that only mentions an id among other words, and a word followed by a non-id
    for words in [&["fix", "the", "bug", "in", id][..], &["fetch", "the", "logs"], &["review", "abc123"]] {
        let x = p(words);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), None, "{words:?}");
    }
}

/// The table is main.rs's own: every first word one of its `match first` arms routes on is known.
#[test]
fn every_word_main_routes_on_is_a_known_word() {
    let mut n = 0;
    for line in include_str!("main.rs").lines() {
        // a match arm: `"a" | "b" if …`, `"a" => …`, or the words alone on their line
        let mut rest = line.trim_start();
        let mut arm = Vec::new();
        while let Some(after) = rest.strip_prefix('"') {
            let Some((word, tail)) = after.split_once('"') else { break };
            arm.push(word);
            rest = tail.strip_prefix(" | ").unwrap_or(tail);
        }
        let is_arm = !arm.is_empty()
            && arm.iter().all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'))
            && (rest.is_empty() || rest.starts_with(" if") || rest.starts_with(" =>"));
        for word in arm.iter().filter(|_| is_arm) {
            assert!(known(word), "main.rs routes on {word:?}: add it to words::ROUTED");
            n += 1;
        }
    }
    assert!(n > 30, "read {n} words from main.rs");
    for c in COMMANDS {
        assert!(known(c));
    }
    // and the other way: a word left in ROUTED after its arm went would still print usage
    for r in ROUTED {
        assert!(include_str!("main.rs").contains(&format!("\"{r}\"")), "{r} is in ROUTED but main.rs no longer routes on it");
    }
}

/// QA round 9 #1: `wisp computer on --grid wisp.localhost:4797` (what the Grid's Add a computer prints) launched an
/// agent task titled "computer on", twice. A line that starts with a built-in verb path is that command: a flag it
/// doesn't take is an error with its usage, and nothing on it ever falls through to a task.
#[test]
fn a_built_in_verb_path_refuses_a_flag_it_does_not_take_and_is_never_a_task() {
    let mut n = 0;
    for vp in VERB_PATHS {
        for verb in vp.verbs {
            let x = p(&[vp.cmd, verb, "--definitely-not-a-flag"]);
            let (cmd, v) = verb_path(&x.words).unwrap_or_else(|| panic!("{} {verb}", vp.cmd));
            assert_eq!((cmd, v), (vp.cmd, *verb));
            assert_eq!(bad_flag(&x.words, &x.argv).as_deref(), Some("--definitely-not-a-flag"), "{} {verb}", vp.cmd);
            // its own flags, and the ones every command takes, are fine
            for f in vp.flags.iter().chain(["--json", "--yes", "--port"].iter()) {
                let x = p(&[vp.cmd, verb, f, "1"]);
                assert_eq!(bad_flag(&x.words, &x.argv), None, "{} {verb} {f}", vp.cmd);
            }
            // whatever follows the verb path, the words are that command's, never a prompt
            let x = p(&[vp.cmd, verb, "and", "then", "some"]);
            assert!(verb_path(&x.words).is_some(), "{} {verb} …", vp.cmd);
            n += 1;
        }
    }
    assert!(n > 40, "{n} verb paths");
    // what the Grid prints: --grid goes with `computer on`, and a task never starts from it
    let x = p(&["computer", "on", "--grid", "wisp.localhost:4797"]);
    assert_eq!(x.words, w(&["computer", "on"]));
    assert_eq!((verb_path(&x.words), bad_flag(&x.words, &x.argv)), (Some(("computer", "on")), None));
    let x = p(&["computer", "on", "--grid=http://wisp.localhost:4797"]);
    assert_eq!(bad_flag(&x.words, &x.argv), None);
    // a flag's value is never read as a flag; the word after a switch is
    let x = p(&["trigger", "add", "--prompt", "-v flag broken", "--json"]);
    assert_eq!(bad_flag(&x.words, &x.argv), None);
    for (args, bad) in [
        (&["trigger", "add", "--off", "--bogus"][..], "--bogus"),
        (&["events", "tail", "-f", "--bogus"], "--bogus"),
        (&["computer", "on", "--json", "--bogus"], "--bogus"),
        // hook runs git with -q and -m; it takes neither
        (&["hook", "install", "-q"], "-q"),
    ] {
        let x = p(args);
        assert_eq!(bad_flag(&x.words, &x.argv).as_deref(), Some(bad), "{args:?}");
    }
    // after `--`, words are words: a task on purpose
    let x = p(&["--", "computer", "on", "--definitely-not-a-flag"]);
    assert_eq!(bad_flag(&x.words, &x.argv), None);
    // not a verb path: a prompt that merely starts with a command's name stays a task
    for prompt in [&["computer", "science", "notes"][..], &["cloud", "costs", "report"]] {
        assert_eq!(verb_path(&w(prompt)), None, "{prompt:?}");
    }
}

/// Every verb a built-in arm in main.rs routes is in `VERB_PATHS`, so none of them can fall through to a task.
#[test]
fn every_verb_main_routes_for_a_built_in_is_in_the_table() {
    let lines: Vec<&str> = include_str!("main.rs").lines().collect();
    for vp in VERB_PATHS {
        // its arms: a line whose pattern (before ` if` or `=>`) names it, and the verbs in the guard that follows
        let quoted = format!("\"{}\"", vp.cmd);
        let arms: Vec<usize> = (0..lines.len())
            .filter(|&i| {
                let l = lines[i].trim_start();
                l.starts_with('"') && l.split(" if").next().unwrap_or("").split("=>").next().unwrap_or("").contains(&quoted)
            })
            .collect();
        assert!(!arms.is_empty(), "main.rs routes {}", vp.cmd);
        for at in arms {
            // the arm's pattern and guard, up to its `=>` (six lines read on into the next arm's verbs)
            let end = (at..lines.len()).find(|&j| lines[j].contains("=>")).unwrap_or(at).min(at + 6);
            let arm = lines[at..=end.min(lines.len() - 1)].join(" ");
            for verb in arm.split("Some(").nth(1).unwrap_or("").split(')').next().unwrap_or("").split('|') {
                let verb = verb.trim().trim_matches('"');
                if verb.is_empty() || verb.contains(' ') {
                    continue;
                }
                assert!(vp.verbs.contains(&verb), "main.rs routes `wisp {} {verb}`: add it to words::VERB_PATHS", vp.cmd);
            }
        }
    }
}

/// `wisp mcp` takes `--repo <dir>` and the global flags only; `wisp plugin ls` the global ones: anything else is named,
/// a flag's value is never read as one, and a `--` ends the flags.
#[test]
fn a_command_that_reads_its_own_flags_names_the_first_it_doesnt_take() {
    let a = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(stray_flag("mcp", &["--repo"], &a("mcp --repo /w --port 4800")), None);
    assert_eq!(stray_flag("mcp", &["--repo"], &a("mcp tools --definitely-not-a-flag")).as_deref(), Some("--definitely-not-a-flag"));
    assert_eq!(stray_flag("mcp", &["--repo"], &a("mcp --repo --x")), None, "--repo's value");
    assert_eq!(stray_flag("plugins", &[], &a("plugins list --json")), None);
    assert_eq!(stray_flag("plugins", &[], &a("plugins list --all")).as_deref(), Some("--all"));
    assert_eq!(stray_flag("plugins", &[], &a("plugins list -- --all")), None);
}

/// QA round 10 #1: `wisp computer start|stop|enable`, `wisp recipes list` and `wisp grid start` launched agent tasks.
/// A line whose first word is a command group (built in, or a plugin of the catalogue) is a command line: a next word
/// that's none of its verbs is an error naming them, never a task. One quoted argument, or `--` first, is the task.
#[test]
fn an_unknown_verb_under_a_command_group_is_an_error_naming_its_verbs_and_never_a_task() {
    // a catalogue as the server lists it: built-in groups' plugin verbs (crew, machines, mcp) and plugins of their own
    let cat: Vec<Vec<String>> = [
        &["crew", "create"][..],
        &["crew", "list"],
        &["mcp", "session", "set"],
        &["mcp", "tools"],
        &["machines", "list"],
        &["ship", "status"],
        &["review", "start"],
        &["update", "check"],
        &["git", "github-repos"],
        &["learn", "view"],
    ]
    .map(w)
    .to_vec();
    for (args, group) in [
        (&["computer", "start"][..], "computer"),
        (&["computer", "stop"], "computer"),
        (&["computer", "enable"], "computer"),
        (&["recipes", "list"], "recipes"),
        (&["grid", "start"], "grid"),
        (&["crew", "frobnicate"], "crew"),
        (&["mcp", "session", "bogus"], "mcp"),
        (&["trigger", "make"], "trigger"),
        (&["completions", "powershell"], "completions"),
        (&["machines", "frob"], "machines"),
    ] {
        let x = p(args);
        let u = unknown_verb(&x.words, x.literal, &cat).unwrap_or_else(|| panic!("{args:?}"));
        assert_eq!(u.group, group, "{args:?}");
        let said = u.said(&x.words);
        assert!(said.contains(&format!("wisp {group} has no ")), "{said}");
        assert!(said.contains(&format!("To start a task with these words: wisp -- \"{}\"", args.join(" "))), "{said}");
    }
    let verbs = |args: &[&str]| unknown_verb(&p(args).words, Literal::No, &cat).map(|u| u.verbs).unwrap_or_default();
    assert_eq!(verbs(&["computer", "start"]), w(&["on", "off", "status"]));
    let grid = verbs(&["grid", "start"]);
    assert!(crate::args::GRID_SUB.iter().chain(["deploy"].iter()).all(|v| grid.contains(&(*v).to_owned())), "{grid:?}");
    let crew = verbs(&["crew", "start"]);
    assert!(["ls", "wake", "graph", "create", "list"].iter().all(|v| crew.contains(&(*v).to_owned())), "{crew:?}");
    // `wisp mcp` is the MCP server: its plugin's verbs aren't offered, it takes none (QA round 40)
    assert!(verbs(&["mcp", "x"]).is_empty(), "{:?}", verbs(&["mcp", "x"]));
    assert!(
        unknown_verb(&p(&["recipes", "list"]).words, Literal::No, &cat).unwrap().said(&w(&["recipes", "list"])).contains("takes no verb")
    );
    // its verbs aren't unknown (their own arms decide), nor a flag, nor one word alone
    for args in [
        &["computer", "on"][..],
        &["crew", "create", "--name", "Ada"],
        &["computer", "--bogus"],
        &["computer"],
        &["grid", "deploy", "-f", "x.yml"],
    ] {
        assert!(unknown_verb(&p(args).words, p(args).literal, &cat).is_none(), "{args:?}");
    }
    // a prompt: one quoted argument, `--` first, a first word that's no group, or a word a prompt may start with
    for args in [
        &["computer start fails on boot, fix it"][..],
        &["--", "computer", "start"],
        &["fix", "the", "computer"],
        &["tasks", "are", "slow", "to", "list"],
        &["ship", "the", "docs"],
        &["review", "the auth module"],
    ] {
        let x = p(args);
        assert!(unknown_verb(&x.words, x.literal, &cat).is_none(), "{args:?}");
    }
    // audit I2 refined (owner, 2026-11-20): under a word a prompt may start with, a far word and more after it is a
    // prompt; under a strict group it is a slip however many words follow
    for args in [
        &["review", "the", "auth", "module"][..],
        &["update", "the", "readme"],
        &["git", "is", "slow", "here"],
        &["learn", "rust", "properly"],
    ] {
        let x = p(args);
        assert!(unknown_verb(&x.words, x.literal, &cat).is_none(), "{args:?}");
    }
    for args in [&["computer", "start", "it", "now"][..], &["machines", "frob", "the", "studio"], &["recipes", "list", "them", "all"]] {
        let x = p(args);
        assert!(unknown_verb(&x.words, x.literal, &cat).is_some(), "{args:?}");
    }
}

/// Owner's delegate (QA round 10 #1): the word after the first decides. A prompt whose later words look like a flag
/// is still a prompt (`wisp review the auth module --strict`); a command word followed at once by a flag it doesn't
/// take is still that command (`wisp tasks --touchng x`, round 255).
#[test]
fn only_the_next_word_makes_a_line_command_shaped() {
    let plugins = w(&["review", "runtime"]);
    for args in
        [&["review", "the", "auth", "module", "--strict"][..], &["ship", "the", "docs", "--fast"], &["tasks", "are", "slow", "--fix"]]
    {
        let x = p(args);
        assert_eq!(not_a_task(&x.words, x.literal, &plugins), None, "{args:?}");
    }
    let x = p(&["tasks", "--touchng", "src/a.rs"]);
    assert_eq!(not_a_task(&x.words, x.literal, &plugins), Some(NotATask::Usage("tasks".to_owned())));
    let x = p(&["review", "--strict"]);
    assert_eq!(not_a_task(&x.words, x.literal, &plugins), Some(NotATask::Plugin("review".to_owned())));
}

/// QA round 11 #1: `wisp version`, `wisp update now`, `wisp machine add` and `wisp share list` started tasks. Each
/// word a user may type as a command (v2's, and v1's: usage, spell, version, update, machine) is a strict group, a
/// command that takes an argument, or a word a prompt may start with ([`PROMPT_WORDS`]), never two of these.
#[test]
fn every_command_word_is_strict_takes_an_argument_or_starts_a_prompt() {
    let cat: Vec<Vec<String>> = [
        &["machines", "add"][..],
        &["machines", "list"],
        &["machine", "read"],
        &["share", "send"],
        &["share", "destinations"],
        &["update", "check"],
        &["update", "install"],
    ]
    .map(w)
    .to_vec();
    for (args, group) in [
        (&["version", "now"][..], "version"),
        (&["update", "now"], "update"),
        (&["update", "now", "--yes"], "update"),
        (&["machine", "frob"], "machine"),
        (&["share", "list"], "share"),
        (&["shares", "list"], "shares"),
        (&["usage", "today"], "usage"),
        (&["spell", "cast"], "spell"),
        (&["serve", "now"], "serve"),
        (&["tui", "please"], "tui"),
        (&["shell-init", "powershell"], "shell-init"),
        (&["schema", "dump"], "schema"),
    ] {
        let x = p(args);
        let u = unknown_verb(&x.words, x.literal, &cat).unwrap_or_else(|| panic!("{args:?}"));
        assert_eq!(u.group, group, "{args:?}");
    }
    let verbs = |args: &[&str]| unknown_verb(&p(args).words, Literal::No, &cat).map(|u| u.verbs).unwrap_or_default();
    // `machine` is this machine's plugin, and `machines`' verbs are its too (`wisp machine add` is `wisp machines add`)
    assert!(["read", "add", "list"].iter().all(|v| verbs(&["machine", "frob"]).contains(&(*v).to_owned())));
    assert!(unknown_verb(&p(&["machine", "add"]).words, Literal::No, &cat).is_none());
    assert_eq!(machines_alias(&w(&["machine", "add", "--name", "studio"])), Some(w(&["machines", "add", "--name", "studio"])));
    assert_eq!(machines_alias(&w(&["machine", "read"])), Some(w(&["machines", "read"])), "tried after machine's own verbs");
    assert_eq!(machines_alias(&w(&["machines", "add"])), None);
    // share: its forms and its plugin's verbs, and where your shares are
    let share = unknown_verb(&p(&["share", "list"]).words, Literal::No, &cat).unwrap();
    assert!(share.verbs.contains(&"<task id>".to_owned()) && share.verbs.contains(&"send".to_owned()), "{share:?}");
    assert!(share.said(&w(&["share", "list"])).contains("wisp shares"), "{}", share.said(&w(&["share", "list"])));
    // `update` and a far word, more after it: a prompt (owner, audit I2 refined); a slip of its verb: still a slip
    assert!(unknown_verb(&p(&["update", "the", "readme"]).words, Literal::No, &cat).is_none());
    assert!(unknown_verb(&p(&["update", "aply", "it", "now"]).words, Literal::No, &cat).is_some());
    assert!(unknown_verb(&p(&["--", "update", "the", "readme"]).words, p(&["--", "update", "the", "readme"]).literal, &cat).is_none());
    // update's own `apply`, and its plugin's verbs
    assert!(["apply", "check", "install"].iter().all(|v| verbs(&["update", "now"]).contains(&(*v).to_owned())));
    // alone, each is a known word (its usage, or its command), never a one-word task
    for word in ["version", "update", "usage", "spell", "spells", "machine", "share", "shares", "serve", "tui"] {
        assert!(known(word), "{word}");
        assert!(usage(word).contains(&format!("wisp {word}")) || usage(word).contains(&format!("|{word}")), "{word}: {}", usage(word));
    }
    // the three kinds never overlap: a prompt word is no group
    for word in PROMPT_WORDS {
        assert!(!is_group(word), "{word} is both a prompt word and a strict group");
        assert!(known(word), "{word} isn't a command word at all");
    }
}

/// A built-in group that's also a plugin (`machines`, `machine`), alone: its plugin's verbs, as before it was a group.
#[test]
fn a_group_that_is_a_plugin_alone_lists_its_verbs() {
    let plugins = w(&["machines", "machine", "update"]);
    for word in ["machines", "machine"] {
        assert_eq!(not_a_task(&w(&[word]), Literal::No, &plugins), Some(NotATask::Plugin(word.to_owned())), "{word}");
    }
    // a group that's only wisp's: its usage
    assert_eq!(not_a_task(&w(&["spell"]), Literal::No, &plugins), Some(NotATask::Usage("spell".to_owned())));
}

/// QA round 12 #1: `wisp login`, `wisp doctor`, `wisp rm 123`, `wisp kill 123`… each launched an agent (a paid run).
/// One word that isn't a command, or a word followed only by id-shaped arguments, is never a task: the words other tools
/// use say what to type instead, and the rest say they aren't commands. One quoted argument, or `--`, is the task.
#[test]
fn one_word_or_a_word_and_ids_is_never_a_task_and_says_what_to_type() {
    for (args, instead) in [
        (&["login"][..], "wisp cloud signin"),
        (&["signin"], "wisp cloud signin"),
        (&["logout"], "wisp cloud signout"),
        (&["signout"], "wisp cloud signout"),
        (&["whoami"], "wisp cloud status"),
        (&["config"], "wisp settings list"),
        (&["projects"], "wisp ls"),
        (&["remove"], "wisp runtime delete <id>"),
        (&["rm", "123"], "wisp runtime delete <id>"),
        (&["delete", "01a1ef07823670f68eb62f4ddb8ededc"], "wisp runtime delete <id>"),
        (&["kill", "123"], "wisp stop <id>"),
        (&["archive", "01a1ef07823670f68eb62f4ddb8ededc"], "wisp runtime archive <id>"),
        (&["unarchive", "last"], "wisp runtime archive <id> --archived false"),
        (&["upgrade"], "wisp update"),
        (&["agents"], "wisp accounts harnesses"),
        (&["top"], "wisp ls --watch"),
        (&["ps"], "wisp ls"),
        (&["cancel", "123"], "wisp stop <id>"),
        (&["pause"], "wisp stop <id>"),
        (&["start"], "wisp serve"),
        (&["restart"], "wisp serve"),
        (&["new"], "wisp \"<what to do>\""),
        (&["info"], "wisp version"),
        (&["doctor"], "wisp accounts harnesses"),
    ] {
        let x = p(args);
        match not_a_task(&x.words, x.literal, &[]) {
            Some(NotATask::Instead(t)) => assert!(t.contains(instead), "{args:?}: {t}"),
            other => panic!("{args:?}: {other:?}"),
        }
    }
    // any other word alone, or with ids: not a command, never a task
    for args in [
        &["refactor"][..],
        &["fix"],
        &["test"],
        &["tests"],
        &["lint"],
        &["state"],
        &["trace"],
        &["go"],
        &["frobnicate", "--x"],
        &["README.md"],
        &["fetch", "123"],
    ] {
        let x = p(args);
        assert!(matches!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Unknown(_) | NotATask::Near(_))), "{args:?}");
    }
    // the task, on purpose: `--` first, or one quoted argument; a `file:line` isn't an id
    for args in
        [&["--", "login"][..], &["--", "refactor"], &["log me in with the new SSO"], &["explain", "src/lib.rs:42"], &["fix", "main.rs:120"]]
    {
        let x = p(args);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), None, "{args:?}");
    }
}

/// QA round 14 (decided rule), changed by audit I2 (owner's delegate, 2026-11-20) and refined by the owner the same day:
/// after a strict group's word, a word it doesn't take is a slip (its verbs and the `wisp -- …` way out, exit 2) however
/// many words follow; after a word a prompt may start with (`share`, `settings`, `update`), one word is a slip and more
/// are a prompt unless the first is a slip of a verb. The words other tools use (`status`) and the commands that take a
/// task (`show foo` isn't an id) keep QA round 14's rule: one word is a slip, two or more a prompt.
#[test]
fn a_word_after_a_group_that_isnt_its_verb_is_a_slip_however_many_follow() {
    let cat: Vec<Vec<String>> = [&["settings", "list"][..], &["settings", "get"], &["settings", "set"], &["share", "send"]].map(w).to_vec();
    // strict groups: one unknown word
    for args in [&["update", "deps"][..], &["settings", "open"], &["computer", "start"], &["share", "list"]] {
        assert!(unknown_verb(&p(args).words, Literal::No, &cat).is_some(), "{args:?}");
    }
    // a word a prompt may start with, more words: a prompt; a slip of a verb first: still a slip
    for args in [
        &["share", "the", "results", "with", "the", "team"][..],
        &["settings", "page", "needs", "a", "dark", "mode"],
        &["update", "the", "readme"],
    ] {
        assert!(unknown_verb(&p(args).words, Literal::No, &cat).is_none(), "{args:?}");
    }
    assert!(unknown_verb(&p(&["settings", "sett", "theme", "dark"]).words, Literal::No, &cat).is_some());
    // a strict group, two or more: still a slip (audit I2); quoted as one, or after `--`, the task
    for args in [&["computer", "start", "it", "now"][..], &["cloud", "sign", "me", "in"], &["sandbox", "make", "one", "now"]] {
        let x = p(args);
        assert!(unknown_verb(&x.words, x.literal, &cat).is_some(), "{args:?}");
        let quoted = p(&[&args.join(" ")]);
        assert!(unknown_verb(&quoted.words, quoted.literal, &cat).is_none(), "{args:?} quoted");
        let after = p(&[&["--"][..], args].concat());
        assert!(unknown_verb(&after.words, after.literal, &cat).is_none(), "-- {args:?}");
    }
    assert!(group_line(&w(&["crew", "ls", "extra"])), "a group's verb then words: its command, refused");
    // another tool's word, one more word: its hint; more: a prompt
    let x = p(&["status", "all"]);
    assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Near("show".to_owned())));
    let x = p(&["status", "badge", "in", "the", "README"]);
    assert_eq!(not_a_task(&x.words, x.literal, &[]), None);
    // a command that takes a task, one word that's no id: its usage
    for args in [&["show", "foo"][..], &["stop", "it"], &["wait", "x"], &["reply", "here"], &["attach", "it"]] {
        let x = p(args);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Usage(args[0].to_owned())), "{args:?}");
    }
    assert!(settings_is_a_group());
}

fn settings_is_a_group() -> bool {
    is_group("settings")
}

/// QA round 15 #2, #6: `wisp export foo` launched a task (one stray word after a command is a slip; more is a prompt),
/// and `wisp fork` pointed nowhere.
#[test]
fn one_stray_word_after_a_prompt_word_is_a_slip_and_fork_points_to_runtime_fork() {
    for args in [&["export", "foo"][..], &["ship", "foo"], &["add", "tests"], &["plan", "x"], &["fresh", "x"]] {
        let x = p(args);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Usage(args[0].to_owned())), "{args:?}");
    }
    for args in [
        &["export", "the", "results", "as", "CSV"][..],
        &["fork", "the", "repo", "and", "set", "up", "CI"],
        &["add", "a", "README"],
        &["ship", "the docs"],
        &["add", "tests for login"],
        &["export", "--", "foo"],
    ] {
        let x = p(args);
        assert_eq!(not_a_task(&x.words, x.literal, &[]), None, "{args:?}");
    }
    match not_a_task(&w(&["fork"]), Literal::No, &[]) {
        Some(NotATask::Instead(t)) => assert!(t.contains("wisp runtime fork --id <id>"), "{t}"),
        other => panic!("{other:?}"),
    }
}

/// Setup audit F30 and B1: `wisp budget stop-at`, then `wisp budget frobnicate`, launched a Full-auto task (from a
/// script, with no terminal, as in one). A plugin's name and one word that's none of its verbs is a slip, whatever the
/// word looks like, as under a built-in group (`group_line`): a slip never launches. Two or more words are a prompt.
#[test]
fn a_plugin_name_and_any_one_other_word_is_a_slip() {
    let cat: Vec<Vec<String>> = [&["budget", "view"][..], &["budget", "set-stop"], &["learn", "view"], &["learn", "run"]].map(w).to_vec();
    for args in [
        &["budget", "stop-at"][..],
        &["budget", "setStop"],
        &["budget", "veiw"],
        &["learn", "viewed"],
        &["budget", "frobnicate"],
        &["learn", "rust"],
        &["budget", "frobnicate", "--json"],
    ] {
        let u = unknown_verb(&p(args).words, Literal::No, &cat).unwrap_or_else(|| panic!("{args:?}"));
        assert!(u.verbs.contains(&"set-stop".to_owned()) || u.verbs.contains(&"view".to_owned()), "{u:?}");
    }
    // a plugin whose name a prompt may start with: more words are a prompt (audit I2 refined), unless the next is a
    // slip of a verb; any other plugin: a slip however many words follow (audit I2)
    for args in [&["learn", "rust", "properly"][..], &["budget", "dashboard", "for", "the", "team"]] {
        assert!(unknown_verb(&p(args).words, Literal::No, &cat).is_none(), "{args:?}");
    }
    assert!(unknown_verb(&p(&["budget", "veiw", "this", "month"]).words, Literal::No, &cat).is_some());
    let ntfy: Vec<Vec<String>> = [&["ntfy", "test"][..], &["ntfy", "topic"]].map(w).to_vec();
    assert!(unknown_verb(&p(&["ntfy", "send", "a", "ping"]).words, Literal::No, &ntfy).is_some());
    assert!(unknown_verb(&p(&["budget", "view"]).words, Literal::No, &cat).is_none());
    // `--` or one quoted argument: the words are a task
    assert!(unknown_verb(&p(&["--", "learn", "rust"]).words, p(&["--", "learn", "rust"]).literal, &cat).is_none());
    // one quoted argument after a plugin's name is the task too (`wisp learn "rust properly"`)
    assert!(unknown_verb(&p(&["learn", "rust properly"]).words, p(&["learn", "rust properly"]).literal, &cat).is_none());
    // a word that's no plugin's name: a prompt, as ever
    assert!(unknown_verb(&p(&["refactor", "it"]).words, Literal::No, &cat).is_none());
}

/// Auto off (`runtime.auto`, audit C6): `wisp router` followed by any words is refused with the `wisp -- "…"` way out,
/// never a prompt that launches a paid run; on, or after `--`, the words are what they'd be anyway.
#[test]
fn with_auto_off_router_and_any_words_is_refused_never_a_prompt() {
    for args in [&["router", "preview"][..], &["router", "pick", "the", "best", "harness", "for", "this"], &["router", "--json"]] {
        let x = p(args);
        let said = router_away(&x.words, x.literal, true).unwrap_or_else(|| panic!("{args:?} was read as a prompt"));
        assert!(said.contains(&format!("wisp -- \"{}\"", x.words.join(" "))), "{said}");
    }
    assert!(router_away(&p(&["router", "preview"]).words, p(&["router", "preview"]).literal, false).is_none(), "Auto on");
    let lit = p(&["--", "router", "preview"]);
    assert!(router_away(&lit.words, lit.literal, true).is_none(), "`wisp -- …` is the task");
    let quoted = p(&["router preview"]);
    assert!(router_away(&quoted.words, quoted.literal, true).is_none(), "one quoted argument is the task");
    assert!(router_away(&p(&["review", "the", "router"]).words, Literal::No, true).is_none(), "router later on is a prompt");
}

/// Audit F setup F1: with `wisp.settings` (or `wisp.learn`) off, `wisp settings get crew.tint` launched a Full-auto
/// task. An off plugin's words are refused with its state and the way to switch it on; `--` or one quoted argument is
/// still the task, and a word that names no off plugin is what it'd be anyway.
#[test]
fn an_off_plugins_words_are_refused_never_a_task_audit_f_setup_f1() {
    let off = vec![("wisp.settings".to_owned(), Some("wisp.settings was switched off".to_owned())), ("user.qa-theme".to_owned(), None)];
    for args in [&["settings", "get", "crew.tint"][..], &["settings", "please", "fix", "the", "login"], &["qa-theme", "view"]] {
        let x = p(args);
        let said = plugin_off(&x.words, x.literal, &off).unwrap_or_else(|| panic!("{args:?} was read as a prompt"));
        assert!(said.contains("is switched off") && said.contains("wisp plugin enable"), "{said}");
        assert!(said.contains(&format!("wisp -- \"{}\"", x.words.join(" "))), "{said}");
    }
    let said = plugin_off(&p(&["settings", "get", "x"]).words, Literal::No, &off).unwrap();
    assert!(said.contains("(wisp.settings was switched off)") && said.contains("wisp plugin enable wisp.settings"), "{said}");
    let lit = p(&["--", "settings", "get", "x"]);
    assert!(plugin_off(&lit.words, lit.literal, &off).is_none(), "`wisp -- …` is the task");
    assert!(plugin_off(&p(&["learn", "view"]).words, Literal::No, &off).is_none(), "wisp.learn is on");
    assert!(plugin_off(&p(&["fix", "the", "settings"]).words, Literal::No, &off).is_none(), "settings later on is a prompt");
}

/// Audit D9: `wisp validate -f nope.yml`, `apply -f` and `wisp import <folder>` printed "No such file or directory (os
/// error 2)". A file that can't be read is said in words, as a missing project folder is.
#[test]
fn a_file_that_cant_be_read_is_said_in_words_audit_d9() {
    use std::io::{Error, ErrorKind};
    let f = Path::new("/tmp/qa/nope.yml");
    assert_eq!(unreadable(f, &Error::from(ErrorKind::NotFound)), "No file at /tmp/qa/nope.yml");
    assert_eq!(unreadable(f, &Error::from(ErrorKind::IsADirectory)), "/tmp/qa/nope.yml is a folder, not a file");
    assert_eq!(unreadable(f, &Error::from(ErrorKind::PermissionDenied)), "Can't read /tmp/qa/nope.yml: permission denied");
    assert!(!unreadable(f, &Error::from(ErrorKind::NotFound)).contains("os error"));
    let gone = Path::new("/wisp-no-such-v1-home");
    assert_eq!(
        no_v1_home(gone, &gone.join("config.json"), &Error::from(ErrorKind::NotFound)),
        "No folder at /wisp-no-such-v1-home (wisp import [home folder])"
    );
    let here = std::env::temp_dir();
    let said = no_v1_home(&here, &here.join("config.json"), &Error::from(ErrorKind::NotFound));
    assert!(said.contains("has no config.json") && !said.contains("os error"), "{said}");
}

/// Audit H2: `wisp "H typo2" --mdoe plan` launched in Full auto with `--mdoe plan` in its prompt. A flag-shaped word
/// before `--` is a stray (refused with the close flag); after `--`, or inside the quoted prompt, it's the prompt's.
#[test]
fn a_misspelled_launch_flag_is_a_stray_named_with_its_close_flag_audit_h2() {
    assert_eq!(p(&["H typo2", "--mdoe", "plan"]).strays, ["--mdoe"]);
    assert_eq!(p(&["H", "--agnet=codex"]).strays, ["--agnet"]);
    let none: [String; 0] = [];
    assert_eq!(p(&["H", "--", "--mdoe", "plan"]).strays, none, "after -- it's the prompt");
    assert_eq!(p(&["fix the --mdoe flag parsing"]).strays, none, "inside the prompt's quotes");
    assert_eq!(p(&["H", "--mode", "plan", "-d"]).strays, none);
    let said = launch_stray(&w(&["H typo2", "--mdoe", "plan"]), "--mdoe");
    assert!(said.starts_with("wisp takes no --mdoe: did you mean --mode?") && said.contains("Nothing was launched"), "{said}");
    assert!(said.contains("wisp \"H typo2\" -- --mdoe plan"), "{said}");
    assert!(launch_stray(&w(&["x", "--agnet"]), "--agnet").contains("did you mean --agent?"));
    let bogus = launch_stray(&w(&["x", "--bogus"]), "--bogus");
    assert!(!bogus.contains("did you mean"), "{bogus}");
    assert!(launch_stray(&w(&["x", "--at"]), "--at").contains("can't start later from here"));
    // nothing before the flag: no empty quotes in the way out
    assert!(launch_stray(&w(&["--mdoe", "plan"]), "--mdoe").ends_with("A task that says it: wisp -- --mdoe plan"));
}

/// Audit H HS3: `--modle` was steered to --mode only (it's as close to --model), and `--mode opus` was refused with
/// serde's words. The smaller note: an unknown short flag (`-x`) after a prompt launched with it in the prompt.
#[test]
fn a_slip_names_every_close_flag_and_a_bad_mode_is_said_in_words_audit_h_hs3() {
    let said = launch_stray(&w(&["H typo", "--modle", "opus"]), "--modle");
    assert!(said.starts_with("wisp takes no --modle: did you mean --mode or --model?"), "{said}");
    let m = bad_mode("opus").unwrap();
    assert_eq!(m, "--mode takes plan, edits or auto, not opus (a model goes after --model: --model opus). Nothing was launched");
    assert!(!m.contains('`'));
    assert!(["plan", "edits", "auto"].iter().all(|m| bad_mode(m).is_none()));
    assert_eq!(p(&["H typo", "-x"]).strays, ["-x"]);
    let none: [String; 0] = [];
    assert_eq!(p(&["H", "-d", "-y"]).strays, none, "the short flags a launch takes");
    assert_eq!(p(&["why does rm -rf fail"]).strays, none);
    assert_eq!(p(&["H", "--", "-x"]).strays, none, "after -- it's the prompt");
    assert!(launch_stray(&w(&["H typo", "-x"]), "-x").starts_with("wisp takes no -x\n"));
}

/// Audit H11: `wisp run nosuch` said "no recipe or workflow named nosuch: wisp recipes lists them"; it runs declared
/// tasks too, and the line names each kind with what lists it.
#[test]
fn a_run_that_names_nothing_names_each_kind_and_its_list_audit_h11() {
    let said = run_miss("nosuch");
    assert!(said.starts_with("no declared task, recipe or workflow named nosuch"), "{said}");
    assert!(said.ends_with(": `wisp recipes` lists the declared tasks and recipes, `wisp workflows list` the workflows"), "{said}");
}

/// Audit I2: `wisp crew pasue Zed`, `wisp trigger of tick`, `wisp goal sett abc never`, `wisp later cancle x`, `wisp
/// factory stp x` and `wisp held x strat` each launched a Full-auto task with the typo as its prompt. Each is refused with
/// the close verb and the `wisp -- "…"` way out; quoted as one, or after `--`, the words are the task.
#[test]
fn a_misspelled_verb_after_a_command_word_is_refused_with_the_close_verb() {
    let cat: Vec<Vec<String>> = [
        &["crew", "create"][..],
        &["crew", "update"],
        &["goal", "set"],
        &["goal", "drop"],
        &["later", "cancel"],
        &["later", "plan"],
        &["factory", "stop"],
        &["factory", "ls"],
    ]
    .map(w)
    .to_vec();
    for (args, group, close) in [
        (&["crew", "pasue", "Zed"][..], "crew", "pause"),
        (&["crew", "paus", "Zed"], "crew", "pause"),
        (&["trigger", "of", "tick"], "trigger", "off"),
        (&["goal", "sett", "abc", "never"], "goal", "set"),
        (&["later", "cancle", "x"], "later", "cancel"),
        (&["factory", "stp", "x"], "factory", "stop"),
        (&["held", "x", "strat"], "held", "start"),
    ] {
        let x = p(args);
        let u = unknown_verb(&x.words, x.literal, &cat).unwrap_or_else(|| panic!("{args:?} would launch"));
        assert_eq!(u.group, group, "{args:?}");
        let said = u.said(&x.words);
        assert!(said.contains(&format!("(did you mean {close}?)")), "{said}");
        assert!(said.contains(&format!("To start a task with these words: wisp -- \"{}\"", args.join(" "))), "{said}");
        let quoted = p(&[&args.join(" ")]);
        assert!(unknown_verb(&quoted.words, quoted.literal, &cat).is_none(), "{args:?} quoted is a task");
        let after = p(&[&["--"][..], args].concat());
        assert!(unknown_verb(&after.words, after.literal, &cat).is_none(), "-- {args:?} is a task");
    }
    // a verb that's no slip of any, alone: the verbs, no guess; with more words after it: a prompt (owner, audit I2 refined)
    let x = p(&["crew", "frobnicate"]);
    assert!(!unknown_verb(&x.words, x.literal, &cat).unwrap().said(&x.words).contains("did you mean"));
    assert!(unknown_verb(&p(&["crew", "frobnicate", "Zed"]).words, Literal::No, &cat).is_none());
    // its own verbs still run
    for args in [&["held", "01a1fa925a7d732493adf46a31a0b1e5", "start"][..], &["crew", "pause", "Zed"], &["goal", "set", "abc", "never"]] {
        assert!(unknown_verb(&p(args).words, Literal::No, &cat).is_none(), "{args:?}");
    }
}

/// Audit I2 refined (owner, 2026-11-20): after a word a prompt may naturally start with, a far word and more words are a
/// prompt (`wisp review the auth module`, `wisp plugin for prettier`); the slips audit I2 found stay refused, and the
/// word with one more is a slip as ever.
#[test]
fn under_a_prompt_word_only_a_close_word_or_a_two_word_line_is_a_slip() {
    let cat: Vec<Vec<String>> =
        [&["review", "start"][..], &["crew", "create"], &["goal", "set"], &["later", "cancel"], &["factory", "stop"]].map(w).to_vec();
    for args in [
        &["review", "the", "auth", "module"][..],
        &["plugin", "for", "prettier"],
        &["plugin", "to", "lint", "markdown"],
        &["crew", "a", "reviewer", "for", "the", "PR"],
        &["goal", "is", "to", "ship", "friday"],
        &["later", "in", "the", "day", "rerun", "it"],
        &["trigger", "fix", "the", "cron"],
        &["held", "back", "changes"],
        &["trigger", "show", "the", "logs"],
        &["review", "show", "nightly"],
    ] {
        assert!(unknown_verb(&p(args).words, Literal::No, &cat).is_none(), "{args:?} is a prompt");
    }
    for args in [
        &["crew", "pasue", "Zed"][..],
        &["trigger", "of", "tick"],
        &["goal", "sett", "abc", "never"],
        &["later", "cancle", "x"],
        &["factory", "stp", "x"],
        &["held", "x", "strat"],
        &["review", "strat", "the", "PR"],
        &["plugin", "instal", "prettier", "now"],
        &["plugin", "foo"],
        &["review", "it"],
        // workflows QA round 24: another CLI's verb and a name launched a Full-auto task
        &["trigger", "show", "nightly"],
        &["trigger", "status", "nightly"],
        &["factory", "show", "bld"],
        &["later", "info", "x1"],
    ] {
        assert!(unknown_verb(&p(args).words, Literal::No, &cat).is_some(), "{args:?} is a slip");
    }
}

/// Audit I IS4: `wisp git push origin main` launched a Full-auto task with that line as its prompt (`git` is a word a
/// prompt may start with, and `push` is no slip of wisp git's verbs). One of git's own commands after `wisp git` is a
/// command line for git: refused, pointing at plain git and at quoting for a task.
#[test]
fn gits_own_commands_after_wisp_git_are_refused_never_a_task_audit_i_is4() {
    // wisp.git's verbs, as the server's catalogue names them
    let cat: Vec<Vec<String>> = ["changes", "checkout", "clone", "commit", "status"].iter().map(|v| w(&["git", v])).collect();
    for line in [
        "git push origin main",
        "git pull --rebase origin main",
        "git fetch origin",
        "git log --oneline -5",
        "git diff HEAD~1",
        "git merge feature/x",
        "git rebase -i main",
        "git push",
        "git stash pop",
    ] {
        let args: Vec<&str> = line.split(' ').collect();
        let x = p(&args);
        let u = unknown_verb(&x.words, x.literal, &cat).unwrap_or_else(|| panic!("{line}: read as a task"));
        let said = u.said(&x.words);
        let rest = &line["git ".len()..];
        assert!(said.contains(&format!("wisp git has no {}: that's git's own command", args[1])), "{said}");
        assert!(said.contains(&format!("git {}", x.words[1..].join(" "))) || said.contains(rest), "{said}");
        assert!(said.contains("To start a task with these words: wisp -- \""), "{said}");
        assert!(unknown_verb(&x.words, x.literal, &[]).is_some(), "{line}: refused before the catalogue is read too");
    }
    // wisp git's own verbs, a quoted prompt and `--` stay as they were
    for args in [&["git", "status"][..], &["git", "commit", "-m", "x"], &["git push origin main"], &["--", "git", "push", "origin", "main"]]
    {
        let x = p(args);
        assert!(unknown_verb(&x.words, x.literal, &cat).is_none(), "{args:?}");
    }
}

/// Audit I IS10: `wisp help reply` (and 29 more commands `wisp help` lists) said "no command or plugin named reply", and
/// `wisp import --help` read `--help` as its folder. Each built-in command HELP documents has its usage lines for both.
#[test]
fn every_documented_command_has_its_usage_for_help_audit_i_is10() {
    for cmd in [
        "reply",
        "ls",
        "import",
        "run",
        "show",
        "stop",
        "wait",
        "held",
        "diff",
        "apply",
        "export",
        "add",
        "attach",
        "blame",
        "btw",
        "fmt",
        "fresh",
        "init",
        "log",
        "merge",
        "notes",
        "open",
        "output",
        "pad",
        "plan",
        "rerun",
        "resume",
        "secret",
        "tasks",
        "track",
        "untrack",
        "workspace",
        "adopt",
    ] {
        let u = crate::words::documented(cmd).unwrap_or_else(|| panic!("{cmd}: no usage"));
        assert!(u.contains(&format!("wisp {cmd}")) || u.contains(&format!("|{cmd}")) || u.contains(&format!("{cmd}|")), "{cmd}: {u}");
    }
    assert!(crate::words::documented("frobnicate").is_none());
    assert!(crate::words::documented("--help").is_none());
}

/// `wisp merge last` and `wisp held <bad id> start` launched a paid task with the line as its prompt: `merge`/`ship`
/// with a task's ref are the command, and a held action or a lone word after them that names no task is refused
/// (`no task <word>`), never launched. Longer lines stay prompts.
#[test]
fn a_tasks_command_naming_no_task_is_refused_never_launched() {
    for args in
        [&["merge", "last"][..], &["merge", "0123abcd0123"], &["ship", "last", "--draft"], &["merge", "0123abcd0123abcd"], &["ship", "7"]]
    {
        assert_eq!(p(args).command, Some(args[0]), "{args:?}");
    }
    for (args, word) in
        [(&["held", "x", "start"][..], "x"), (&["held", "nope", "skip"], "nope"), (&["merge", "x"], "x"), (&["ship", "foo"], "foo")]
    {
        let x = p(args);
        assert_eq!(x.command, None, "{args:?}");
        assert_eq!(no_task(&x.words, x.literal).as_deref(), Some(word), "{args:?}");
    }
    for args in [
        &["held", "up", "the", "release"][..],
        &["ship", "the", "docs", "to", "prod"],
        &["merge", "the", "docs", "branch", "into", "main"],
        &["ship", "the docs"],
        &["held", "x", "strat"],
        &["--", "merge", "x"],
    ] {
        let x = p(args);
        assert_eq!(no_task(&x.words, x.literal), None, "{args:?} is no refusal here");
    }
    assert_eq!(p(&["merge", "the", "docs", "branch", "into", "main"]).command, None);
    assert_eq!(p(&["held", "01a1fa925a7d732493adf46a31a0b1e5", "start"]).command, Some("held"));
    assert_eq!(no_task(&p(&["held", "last", "start"]).words, Literal::No), None);
}

/// Audit H1: `wisp destroy --help` planned a destroy, `wisp graph --help` printed the digraph, `wisp workspace new
/// --help` made `.wisp/workspaces/--help.vars.yml`, and `wisp run -f x.task.yml --help` ran it. `--help` after any
/// built-in command and whatever words follow is its usage (exit 0), decided before any command runs; a group's or
/// a plugin's verb keeps its own (`wisp crew create --help`), and after `--` it's the task's words.
#[test]
fn help_after_any_built_in_and_its_words_is_its_usage_audit_h1() {
    let asked = |args: &[&str]| {
        let x = p(args);
        asked_help(&x.words, x.literal, x.flags.help)
    };
    for (args, line) in [
        (&["destroy", "--help"][..], "wisp plan|destroy"),
        (&["validate", "--help"], "wisp diff|validate"),
        (&["validate", "-f", "x.yml", "--help"], "wisp diff|validate"),
        (&["graph", "--help"], "wisp graph"),
        (&["mv", "--help"], "wisp mv FROM TO"),
        (&["mv", "a.b", "a.c", "--help"], "wisp mv FROM TO"),
        (&["workspace", "new", "--help"], "wisp workspace"),
        (&["run", "-f", "x.task.yml", "--help"], "wisp run -f x.task.yml"),
        (&["apply", "-f", "x.yml", "--help"], "wisp apply -f wisp.yml"),
        (&["adopt", "--all", "--help"], "wisp adopt"),
        (&["secret", "set", "FOO", "--help"], "wisp secret set|rm NAME"),
        (&["schema", "--help"], "wisp schema"),
        (&["tui", "--help"], "wisp tui"),
        (&["list", "--help"], "wisp ls"),
        (&["attach", "0123abcd0123", "-h"], "wisp attach <id>"),
        (&["computer", "on", "--help"], "wisp computer on|off|status"),
    ] {
        match asked(args) {
            Some(AskedHelp::Usage(u)) => assert!(u.contains(line) && !u.contains(" needs more: "), "{args:?}: {u}"),
            other => panic!("{args:?}: {other:?}"),
        }
    }
    // every word a prompt may start with, every command and every routed word, given an argument: its usage, never run
    for word in PROMPT_WORDS.iter().chain(ROUTED.iter()).chain(COMMANDS.iter()).filter(|w| !matches!(**w, "help" | "grid")) {
        let x = asked(&[word, "x.yml", "--help"]);
        assert!(x.is_some(), "{word} x.yml --help: {x:?}");
        if let Some(AskedHelp::Usage(u)) = x {
            assert!(!u.contains(" needs more: "), "{word}: {u}");
        }
    }
    // a word that may be its plugin's verb, or a group or plugin-backed command alone: the catalogue's to say
    for args in [&["ship", "--help"][..], &["ship", "merge", "--help"], &["crew", "create", "--help"], &["settings", "--help"]] {
        assert_eq!(asked(args), Some(AskedHelp::Catalogue), "{args:?}");
    }
    // a task, help itself, wisp Grid's own help, a plugin that's no built-in, and no --help
    for args in
        [&["--", "explain", "--help"][..], &["help", "crew", "--help"], &["grid", "dev", "--help"], &["review", "--help"], &["destroy"]]
    {
        assert_eq!(asked(args), None, "{args:?}");
    }
    // the parser's flag is never a word a command reads (`--help.vars.yml`)
    let o = crate::code::opts(&w(&["new", "--help", "-h"]));
    assert_eq!(o.words, w(&["new"]));
}

/// Audit M1: `wisp tui` was in no line of `wisp --help`, `wisp tui --help` and `wisp schema --help` said "needs more",
/// and `wisp list --help` printed the whole usage. Every word the CLI routes on has lines of its own.
#[test]
fn every_routed_word_has_usage_lines_of_its_own_audit_m1() {
    for word in ROUTED.iter().chain(COMMANDS.iter()).chain(OWN_HELP.iter()) {
        assert!(!usage(word).contains(" needs more: "), "{word}: {}", usage(word));
    }
    assert!(HELP.contains("\n  wisp tui ") && HELP.contains("\n  wisp schema "), "wisp --help names tui and schema");
    assert!(usage("tui").contains("the terminal app") && usage("schema").contains("wisp schema "), "{}{}", usage("tui"), usage("schema"));
    let lines = |w: &str| usage(w).lines().filter(|l| !l.contains("a task that starts with")).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(lines("list"), lines("ls"));
    // OWN_HELP's words have no plugin of their name: their `--help` reads no catalogue
    let plugins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for word in OWN_HELP {
        assert!(!plugins.join(word).join("host").exists(), "{word} is a plugin's name too: take it out of OWN_HELP");
        assert!(documented(word).is_some(), "{word}");
    }
}

/// cli-r6 L1: a launch typed wrong (`wisp "fix it" --mdoe plan`, `--mode opus`) is the command line, exit 2: it exited
/// 1, a refusal's code. A command, or a launch that's fine, isn't refused here.
#[test]
fn a_launch_typed_wrong_exits_as_a_usage_error() {
    for a in [
        &["fix", "it", "--mdoe", "plan"][..],
        &["fix", "it", "--mode", "opus"],
        &["fix", "it", "--effort", "banana"],
        &["fix", "--model", "plan"],
    ] {
        let (said, code) = launch_refused(&p(a)).unwrap_or_else(|| panic!("{a:?} launched"));
        assert_eq!(code, crate::cli::USAGE_EXIT, "{a:?}: {said}");
    }
    assert!(launch_refused(&p(&["fix", "it", "--mdoe", "plan"])).unwrap().0.starts_with("wisp takes no --mdoe"));
    assert_eq!(launch_refused(&p(&["fix", "it", "--mode", "plan"])), None);
    assert_eq!(launch_refused(&p(&["ls", "--state", "done"])), None, "a command's flags are its own");
}

/// QA 2026-11-30: `reply`, `rerun` and `resume` took what a launch refuses (`--effort bogus` stored, `--mode bogus` said
/// serde's words); a prompt that starts with one of their words after `--` is a prompt.
#[test]
fn a_command_that_steers_a_run_refuses_what_a_launch_does() {
    let id = "01a22eef026273988aee33b1490bba85";
    for a in [&["reply", id, "hi", "--effort", "bogus"][..], &["rerun", id, "--mode", "bogus"], &["resume", id, "--model", "plan"]] {
        let (_, code) = launch_refused(&p(a)).unwrap_or_else(|| panic!("{a:?} went ahead"));
        assert_eq!(code, crate::cli::USAGE_EXIT, "{a:?}");
    }
    assert_eq!(launch_refused(&p(&["rerun", id, "--effort", "high"])), None);
    assert_eq!(steering(&p(&["--", "rerun", "the", "suite"])), None, "after --, a prompt");
}

/// cli-r6: `--host` was read by `wisp serve` alone and silently dropped anywhere else (`wisp --host 0.0.0.0` opened wisp
/// on 127.0.0.1). Refused everywhere but serve (and `wisp grid`, whose own binary takes its flags), before anything runs.
#[test]
fn host_is_refused_on_anything_but_serve() {
    for a in [&["--host", "0.0.0.0"][..], &["--host", "x", "fix it"], &["ls", "--host", "x"], &["desktop", "--host", "x"]] {
        let said = host_refused(&p(a)).unwrap_or_else(|| panic!("{a:?} ran"));
        assert_eq!(said, "--host is wisp serve's alone (wisp serve --host ADDR)");
    }
    assert_eq!(p(&["--host", "0.0.0.0"]).command, None);
    assert_eq!(p(&["desktop", "--host", "x"]).command, Some("desktop"));
    assert_eq!(host_refused(&p(&["serve", "--host", "127.0.0.1"])), None);
    assert_eq!(host_refused(&p(&["ls"])), None);
    assert_eq!(host_refused(&p(&["--", "--host", "x"])), None, "after --: words");
}

/// QA 2026-11-30 (round 16): `wisp shwo last`, `wisp kill last` and `wisp ship last now` launched paid runs; the same
/// words with an id were refused.
#[test]
fn a_slip_or_a_stray_word_with_last_is_refused_never_launched() {
    for a in [
        &["shwo", "last"][..],
        &["kill", "last"],
        &["cancel", "last"],
        &["ship", "last", "now"],
        &["open", "last", "now"],
        &["share", "last", "now"],
    ] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &[]).is_some(), "{a:?} would launch");
    }
}

/// QA 2026-11-30 (round 17): a task verb typed wrong before a task and more words launched (`wisp shwo last now`,
/// `wisp Show <id> please`); a sentence that names no task stays a prompt.
#[test]
fn a_misspelled_task_verb_before_a_task_is_refused() {
    let id = "01a22f57c5cc7079a87d8cd37357eb3d";
    for a in [&["shwo", "last", "now"][..], &["Show", id, "please"], &["stpo", id, "now"], &["wiat", "01a22f57c5cc", "now"]] {
        let x = p(a);
        assert!(matches!(not_a_task(&x.words, x.literal, &[]), Some(NotATask::Near(_))), "{a:?}");
    }
    let x = p(&["show", "me", "the", "bug"]);
    assert!(not_a_task(&x.words, x.literal, &[]).is_none(), "a prompt");
}

/// QA 2026-11-30 (round 20): a command typed wrong plus one of its verbs launched a run (`wisp workspce list`, `wisp
/// crwe pause Zed`, `wisp exprot agents`); two letters off with words after it is a prompt (`wisp report bugs`).
#[test]
fn a_misspelled_command_before_its_verb_is_refused() {
    let plugins = vec!["crew".to_owned(), "machines".to_owned()];
    // (a plugin's own verbs aren't known here: `machnes list` stays a prompt, as `goals for Q3` must)
    let slips: [&[&str]; 14] = [
        &["workspce", "list"],
        &["crwe", "pause", "Zed"],
        &["plugn", "list"],
        &["pluign", "enable", "foo"],
        &["secrte", "rm", "X"],
        &["hok", "install"],
        &["clodu", "status"],
        &["updaet", "apply"],
        &["computr", "off"],
        &["histroy", "export"],
        &["taks", "spec", "abc"],
        &["imprt", "/tmp/x"],
        &["worksapce", "new", "dev"],
        &["grdi", "plan"],
    ];
    let missed: Vec<&&[&str]> =
        slips.iter().filter(|a| !matches!(not_a_task(&p(a).words, Literal::No, &plugins), Some(NotATask::Near(_)))).collect();
    assert!(missed.is_empty(), "launched: {missed:?}");
    // round 21: ordinary sentences one letter off a plugin or command name, refused by round 20's first take
    let prompts: [&[&str]; 17] = [
        &["issue", "with", "login"],
        &["goals", "for", "Q3"],
        &["clip", "the", "video"],
        &["alter", "the", "table"],
        &["reviews", "needed"],
        &["risks", "of", "migration"],
        &["event", "handling", "broken"],
        &["budgets", "overrun"],
        &["ask", "about", "pricing"],
        &["updated", "deps"],
        &["updates", "the", "readme"],
        &["imports", "are", "broken"],
        &["exports", "fail"],
        &["workspaces", "are", "slow"],
        &["secrets", "leak"],
        &["recipe", "for", "pancakes"],
        &["report", "bugs"],
    ];
    let plugins_all: Vec<String> =
        ["issues", "goal", "cli", "later", "review", "risk", "events", "budget", "crew", "machines"].map(String::from).to_vec();
    let refused: Vec<&&[&str]> = prompts.iter().filter(|a| not_a_task(&p(a).words, Literal::No, &plugins_all).is_some()).collect();
    assert!(refused.is_empty(), "refused: {refused:?}");
    for a in [&["report", "bugs"][..], &["shop", "for", "milk"], &["fix", "the", "login"]] {
        let x = p(a);
        assert!(not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} is a prompt");
    }
}

/// QA 2026-11-30 (round 22): `<verb> last <a plain word>` is a sentence (`merge last two commits` was refused with
/// merge's usage); with a joining word it is the verb with words too many (`resume last and add tests`).
#[test]
fn a_verb_then_last_then_a_word_is_a_prompt() {
    for a in [
        &["merge", "last", "two", "commits"][..],
        &["rerun", "last", "migration"],
        &["show", "last", "weeks", "errors"],
        &["track", "last", "login", "time"],
        &["notes", "last", "meeting", "summary"],
    ] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &[]).is_none(), "{a:?} should launch");
    }
    for a in [&["resume", "last", "and", "add", "tests"][..], &["ship", "last", "now"]] {
        let x = p(a);
        assert!(not_a_task(&x.words, x.literal, &[]).is_some(), "{a:?} should be refused");
    }
}

/// QA 2026-11-30 (round 23): `reply`/`btw` take text after the task, so a slip of `<it> last <text>` launched a run
/// (`replly last hello`, `Reply last hello`, `reply lsat hello`); for the others, `<verb> las …` stays a sentence.
#[test]
fn a_slip_of_reply_last_is_refused() {
    for a in [
        &["replly", "last", "hello"][..],
        &["btww", "last", "what", "is", "up"],
        &["Reply", "last", "hello"],
        &["REPLY", "LAST", "hello"],
        &["reply", "lsat", "hello"],
        &["btw", "las", "why"],
    ] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &[]).is_some(), "{a:?} would launch");
    }
    let x = p(&["reply", "LAST", "hello"]);
    assert_eq!((x.command, x.words[1].as_str()), (Some("reply"), "last"), "LAST is last");
    for a in [&["wait", "las", "vegas", "trip"][..], &["merge", "last", "two", "commits"], &["explain", "LAST", "commit"]] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &[]).is_none(), "{a:?} should launch");
    }
    assert_eq!(p(&["explain", "LAST", "commit"]).words[1], "LAST", "a prompt's own word as typed");
}

/// QA 2026-11-30 (round 25): a command or plugin name with a capital, before its own verb, launched (`Machines list`,
/// `Update apply`, `History export`, `Held last start`); a capitalised sentence launches (`Machines page crashes`).
#[test]
fn a_capitalised_command_before_its_verb_is_refused() {
    let plugins = vec!["machines".to_owned(), "crew".to_owned()];
    for a in [
        &["Machines", "list"][..],
        &["MACHINES", "ls"],
        &["Update", "apply"],
        &["History", "export"],
        &["Workspace", "list"],
        &["Held", "last", "start"],
        &["HELD", "last", "skip"],
    ] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    for a in [
        &["Machines", "page", "crashes"][..],
        &["Update", "the", "readme"],
        &["Plan", "the", "migration"],
        &["Crew", "list", "of", "chores"],
    ] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} should launch");
    }
}

/// QA 2026-12-01 (round 26): `-v` after words printed the version and dropped the command (`stop last -v`), a switch
/// with a value that isn't true/false went into the prompt (`Fix it --json=maybe`), and `hlep ls` launched.
#[test]
fn a_late_version_flag_a_bad_switch_value_and_a_help_slip_are_refused() {
    use crate::args::Action;
    assert!(matches!(p(&["-v"]).action, Action::Version));
    assert!(matches!(p(&["--version"]).action, Action::Version));
    for a in [&["stop", "last", "-v"][..], &["Fix", "the", "-v", "flag"], &["ls", "--json", "--version"]] {
        let x = p(a);
        assert!(matches!(x.action, Action::Run), "{a:?} is the version");
    }
    assert_eq!(p(&["Fix", "the", "-v", "flag"]).strays, ["-v"]);
    for a in [&["Fix", "it", "--json=maybe"][..], &["--wait=maybe", "Fix", "it"], &["Fix", "it", "--worktree=2"]] {
        assert_eq!(p(a).strays.len(), 1, "{a:?} would launch");
    }
    assert_eq!(p(&["Fix", "it", "--json=true"]).strays, Vec::<String>::new());
    for a in [&["rerun", "last", "-v"][..], &["resume", "last", "--json=maybe"]] {
        assert!(crate::words::launch_refused(&p(a)).is_some_and(|(_, code)| code == 2), "{a:?} would launch");
    }
    let plugins = vec!["machines".to_owned()];
    for a in [&["hlep", "ls"][..], &["hepl", "show"], &["hepl", "machines"]] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    for a in [&["heap", "of", "trouble"][..], &["hlep", "me"], &["yelp", "reviews"]] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} should launch");
    }
}

/// QA 2026-12-01 (round 27): round 26's stray check refused `rerun`'s own flags (`rerun last --from latest`); a value
/// that says nothing (`--agent=`, `--compare ,`) was dropped and the launch went ahead.
#[test]
fn rerun_keeps_its_flags_and_a_blank_value_is_refused() {
    for a in [
        &["rerun", "last", "--from", "latest"][..],
        &["rerun", "last", "--steps", "2"],
        &["rerun", "--last", "2"],
        &["rerun", "last", "--fill-from-snapshot"],
    ] {
        assert!(crate::words::launch_refused(&p(a)).is_none(), "{a:?} refused");
    }
    let parse = |a: &[&str]| {
        let v: Vec<String> = a.iter().map(|s| (*s).to_owned()).collect();
        crate::args::parse(&v, None, std::path::Path::new("/h"), std::path::Path::new("/w"))
    };
    for a in [
        &["Fix", "it", "--agent="][..],
        &["Fix", "it", "--compare", ","],
        &["--compare=", "Fix"],
        &["Fix", "--model", " "],
        &["-C=", "Fix"],
        &["--formula=", "x"],
    ] {
        assert!(parse(a).is_err(), "{a:?} launched");
    }
    assert!(parse(&["Fix", "it", "--agent=codex"]).is_ok());
}

/// QA 2026-12-01 (round 28): a command's own switch as `--k=v` (`rerun last --fill-from-snapshot=true`) was split, read as
/// a sentence and launched; `ship --steward fxi` shipped and dropped the mode; `opne ./x.wisp-task` launched.
#[test]
fn command_switches_steward_and_open_slips() {
    let x = p(&["rerun", "last", "--fill-from-snapshot=true"]);
    assert_eq!(x.argv, ["rerun", "last", "--fill-from-snapshot"], "its own switch, no stray `true`");
    assert_eq!(p(&["rerun", "last", "--fill-from-snapshot=false"]).argv, ["rerun", "last"]);
    assert!(crate::words::launch_refused(&p(&["rerun", "last", "--fill-from-snapshot=maybe"])).is_some());
    assert_eq!(p(&["fresh", "last", "--print=true"]).argv, ["fresh", "last", "--print"]);
    let parse = |a: &[&str]| {
        let v: Vec<String> = a.iter().map(|s| (*s).to_owned()).collect();
        crate::args::parse(&v, None, std::path::Path::new("/h"), std::path::Path::new("/w"))
    };
    assert!(parse(&["ship", "last", "--steward", "fxi"]).is_err());
    assert_eq!(parse(&["ship", "last", "--steward", "Fix"]).map(|x| x.flags.steward).ok().flatten().as_deref(), Some("fix"));
    let plugins: Vec<String> = Vec::new();
    for a in [&["opne", "./team.wisp-task"][..], &["Open", "./team.wisp-task"], &["opne", "https://trywisp.dev/s/abc123"]] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    for a in [&["open", "src/app.ts", "and", "add", "logging"][..], &["Open", "the", "settings", "page"], &["opne", "the", "door"]] {
        let x = p(a);
        assert!(not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} should launch");
    }
}

/// QA 2026-12-01 (round 29): an option `rerun`/`resume` don't read (a typo, another case, another command's) launched
/// the line or was dropped; a command's switch with a junk value acted as on; blank filters were ignored.
#[test]
fn rerun_resume_refuse_options_they_dont_read() {
    let check = |a: &[&str]| {
        let x = p(a);
        let start = x.argv.iter().position(|w| w == a[0]).map_or(0, |i| i + 1);
        crate::steer_option_slip(a[0], &crate::code::opts(&x.argv[start..]), &x.argv)
    };
    for a in [
        &["rerun", "last", "--form", "latest"][..],
        &["rerun", "last", "--From", "latest"],
        &["rerun", "last", "-fromlatest"],
        &["rerun", "last", "--print"],
        &["rerun", "last", "--level", "full"],
        &["resume", "last", "--mdoe", "plan"],
        &["resume", "last", "--MODE=plan"],
        &["resume", "last", "--print"],
    ] {
        assert!(check(a).is_some(), "{a:?} would launch");
    }
    for a in [
        &["rerun", "last", "--from", "latest"][..],
        &["rerun", "last", "--steps", "2", "-d"],
        &["rerun", "last", "--fill-from-snapshot", "--json"],
        &["resume", "last", "--mode", "plan", "--wait"],
        &["rerun", "the", "--flaky", "tests"],
    ] {
        assert!(check(a).is_none(), "{a:?} refused");
    }
    let o = |a: &[&str]| crate::code::opts(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(o(&["--yes=maybe", "/tmp/x"]).bad.len(), 1);
    assert_eq!(o(&["--prune=2"]).bad.len(), 1);
    assert_eq!(o(&["--crew="]).bad.len(), 1);
    assert_eq!(o(&["--include", ","]).bad.len(), 1);
    assert_eq!(o(&["--include", "secrets", "--crew", "x", "--yes"]).bad, Vec::<String>::new());
}

/// QA 2026-12-01 (round 30): commands on their target took options they don't read (`fresh last --mode plan` ran in
/// auto, `track last --print`, `open x.wisp-task --run --print`); `open x.wisp-task --run=maybe` launched.
#[test]
fn commands_refuse_options_they_dont_read() {
    let check = |a: &[&str]| {
        let x = p(a);
        let start = x.argv.iter().position(|w| w == a[0]).map_or(0, |i| i + 1);
        crate::steer_option_slip(a[0], &crate::code::opts(&x.argv[start..]), &x.argv)
    };
    for a in [
        &["fresh", "last", "--mode", "plan"][..],
        &["fresh", "last", "--agent", "codex"],
        &["fresh", "last", "--timeout", "3"],
        &["track", "last", "--print"],
        &["notes", "last", "--mode", "plan"],
        &["blame", "--print", "README.md"],
        &["log", "--print"],
        &["adopt", "--all", "--print"],
        &["open", "t.wisp-task", "--run", "--print"],
        &["open", "last", "--run"],
        &["history", "export", "--format", "bogus"],
    ] {
        assert!(check(a).is_some(), "{a:?} taken");
    }
    for a in [
        &["fresh", "last", "--print"][..],
        &["fresh", "last", "--wait", "--timeout", "3"],
        &["track", "last", "--level", "full"],
        &["log", "--touching", "src"],
        &["adopt", "--all", "--since", "7d"],
        &["open", "t.wisp-task", "--run", "--yes"],
        &["open", "last", "--in", "codex"],
        &["history", "export", "--since", "7d", "--json"],
        &["fresh", "ideas", "for", "--mode", "handling"],
    ] {
        assert!(check(a).is_none(), "{a:?} refused");
    }
    let o = |a: &[&str]| crate::code::opts(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(o(&["x.wisp-task", "--run=maybe"]).bad.len(), 1);
    assert_eq!(o(&["-f="]).bad.len(), 1);
}

/// QA 2026-12-01 (round 31): round 30's own-option lists refused real options (`notes last --set goal=x`, `open <link>
/// --trust`), `open x.wisp-task --compare` said "needs a value", and adopt let an unread `--agent` through.
#[test]
fn real_options_are_kept() {
    let check = |a: &[&str]| {
        let x = p(a);
        let start = x.argv.iter().position(|w| w == a[0]).map_or(0, |i| i + 1);
        crate::steer_option_slip(a[0], &crate::code::opts(&x.argv[start..]), &x.argv)
    };
    for a in [
        &["notes", "last", "--set", "goal=ship it"][..],
        &["open", "https://grid.example.invalid/s/abc", "--trust"],
        &["open", "x.wisp-task", "--compare"],
    ] {
        assert!(check(a).is_none(), "{a:?} refused");
    }
    assert!(check(&["adopt", "--all", "--agent", "codex"]).is_some(), "adopt reads no --agent");
    let parse = |a: &[&str]| {
        let v: Vec<String> = a.iter().map(|s| (*s).to_owned()).collect();
        crate::args::parse(&v, None, std::path::Path::new("/h"), std::path::Path::new("/w"))
    };
    assert!(parse(&["open", "x.wisp-task", "--compare"]).is_ok_and(|x| x.flags.compare.is_none()));
    assert!(parse(&["Fix", "it", "--compare"]).is_err(), "a launch's --compare still takes its list");
}

/// QA 2026-12-01 (round 33): the stray-flag hint dropped the launch flags typed with the prompt (`--mode plan` ran in
/// auto); `rerun --last 1 --project=repo` was refused as a switch's value; a bare `--project` filtered by nothing.
#[test]
fn hints_keep_launch_flags_and_project_takes_a_value() {
    // (`--mode plan` before the words: between them it is the prompt's, round 37)
    let x = p(&["--mode", "plan", "fix", "the", "parser", "--verbose", "output", "-d"]);
    let (said, _) = crate::words::launch_refused(&x).expect("refused");
    assert!(said.contains("wisp --mode plan -d \"fix the parser\" -- --verbose output"), "{said}");
    assert!(crate::words::launch_refused(&p(&["rerun", "--last", "1", "--project=repo"])).is_none());
    assert!(crate::words::launch_refused(&p(&["Fix", "it", "--project=repo"])).is_some(), "a launch has no --project");
    let o = |a: &[&str]| crate::code::opts(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(o(&["--project"]).bad.len(), 1);
    assert_eq!(o(&["--last", "1", "--project", "--wait"]).bad.len(), 1);
    assert_eq!(o(&["--project", "repo"]).bad, Vec::<String>::new());
}

/// QA 2026-12-01 (round 34): `--wait` taken by commands that wait for nothing (`open x.wisp-task --run --wait` returned
/// at once); the hints dropped `--port`/`--cwd`/launch flags.
#[test]
fn wait_only_where_waited_and_hints_keep_flags() {
    let check = |a: &[&str]| {
        let x = p(a);
        let start = x.argv.iter().position(|w| w == a[0]).map_or(0, |i| i + 1);
        crate::steer_option_slip(a[0], &crate::code::opts(&x.argv[start..]), &x.argv)
    };
    for a in [&["open", "x.wisp-task", "--run", "--wait"][..], &["track", "last", "--wait"], &["notes", "last", "--timeout", "5"]] {
        assert!(check(a).is_some(), "{a:?} taken");
    }
    for a in [&["rerun", "last", "--wait", "--timeout", "5"][..], &["resume", "last", "-w"], &["fresh", "last", "--wait"]] {
        assert!(check(a).is_none(), "{a:?} refused");
    }
    let x = p(&["--port", "4985", "--cwd", "/tmp/p", "--mode", "plan", "Fix", "--foo", "bar"]);
    let start = crate::words::hint_start(&x.argv, &x.words);
    assert!(start.starts_with("wisp --port 4985 --cwd /tmp/p --mode plan"), "{start}");
}

/// CI flake 2026-12-02: an option's value starting with `-` (a share id is base64url: `-x…` one time in ~80) was refused
/// as an unknown option, so `wisp shares --revoke -x…` exited 2.
#[test]
fn an_options_value_starting_with_a_dash_is_its_value() {
    let check = |a: &[&str]| {
        let x = p(a);
        let start = x.argv.iter().position(|w| w == a[0]).map_or(0, |i| i + 1);
        crate::steer_option_slip(a[0], &crate::code::opts(&x.argv[start..]), &x.argv)
    };
    assert_eq!(check(&["shares", "--revoke", "-Kq3xYz_09abcdEf"]), None);
    assert_eq!(check(&["shares", "--revoke", "--abcdefgh_123456"]), None);
    assert!(check(&["shares", "--revoke", "x", "--bogus"]).is_some(), "an unknown option after the value is still one");
    assert!(check(&["shares", "--bogus", "-x"]).is_some(), "--bogus takes nothing");
}

/// QA 2026-12-01 (round 35): a prompt with a compiler or shell flag second (`use -O2 in the Makefile`) was refused; a
/// typo's hint put another command's flags before `--`, where a launch refuses them.
#[test]
fn shell_flags_in_prompts_and_hint_tails() {
    let plugins: Vec<String> = Vec::new();
    for a in [&["use", "-O2", "in", "the", "Makefile"][..], &["build", "-j4"], &["Use", "-la", "here"]] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} should launch");
    }
    let x = p(&["Ls", "--state", "running", "--mode", "plan"]);
    assert_eq!(crate::words::launch_flags_of(&x.argv, &x.words), "--mode plan ");
    assert_eq!(crate::words::hint_tail(&x.argv, &x.words), "Ls --state running");
}

/// QA 2026-12-01 (round 36): a short flag between a prompt's words was taken as wisp's (`grep -w` waited, `ssh -p 22`
/// switched port); a hint put `--draft`/`--help` before `--`; a launch dropped `--browser`; `--also` took a missing
/// folder.
#[test]
fn short_flags_inside_prompts_stay_words() {
    let x = p(&["Why", "does", "grep", "-w", "fail", "here", "-d"]);
    assert!(!x.flags.wait && x.flags.detach, "{:?}", x.words);
    assert_eq!(x.words, ["Why", "does", "grep", "-w", "fail", "here"]);
    let y = p(&["Fix", "ssh", "-p", "4926", "in", "deploy.sh"]);
    assert!(!y.flags.port_given && y.words.contains(&"-p".to_owned()));
    let after = p(&["fix", "it", "-d", "--mode", "plan"]);
    assert!(after.flags.detach && after.flags.mode.as_deref() == Some("plan"), "flags after the last word stay wisp's");
    assert!(p(&["ls", "-a", "--state", "running"]).flags.all, "a command's short flags are its own");
    let hint = p(&["show", "last", "--draft", "--help"]);
    assert_eq!(crate::words::launch_flags_of(&hint.argv, &hint.words), "");
    assert!(crate::words::launch_refused(&p(&["Make", "--browser", "work"])).is_some());
    let parse = |a: &[&str]| {
        let v: Vec<String> = a.iter().map(|s| (*s).to_owned()).collect();
        crate::args::parse(&v, None, std::path::Path::new("/h"), std::path::Path::new("/w"))
    };
    let also = parse(&["fix", "it", "--also", "/nonexistent-wisp-dir"]).expect("parsed");
    assert!(crate::words::launch_refused(&also).is_some(), "a missing --also folder is refused before launching");
}

/// QA 2026-12-01 (round 37): a long launch flag between a prompt's words was taken as wisp's (`explain the --wait
/// option` waited, `explain --agent codex here` ran on codex, `--worktree=false` vanished); a short flag second made the
/// line a "command" (`wisp grep -w foo in src`).
#[test]
fn long_flags_inside_prompts_stay_words() {
    let x = p(&["explain", "the", "--wait", "option"]);
    assert!(!x.flags.wait && x.words == ["explain", "the", "--wait", "option"], "{:?}", x.words);
    let y = p(&["explain", "--agent", "codex", "here"]);
    assert!(y.flags.agent.is_none() && y.words.len() == 4);
    let w = p(&["explain", "why", "--worktree=false", "breaks", "parsing", "-d"]);
    assert!(w.flags.worktree.is_none() && w.words.contains(&"--worktree=false".to_owned()) && w.flags.detach);
    let plugins: Vec<String> = Vec::new();
    for a in [
        &["grep", "-w", "foo", "in", "src"][..],
        &["explain", "-a", "in", "the", "ls", "docs"],
        &["Show", "--json", "output", "in", "the", "README"],
    ] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} should launch");
    }
    let tail = p(&["Wait", "last", "--timeout", "5s"]);
    assert_eq!(crate::words::launch_flags_of(&tail.argv, &tail.words), "", "--timeout goes with --wait");
}

/// QA 2026-12-01 (round 38): a prompt that starts with a command word kept dropping wisp-flag words (`add a test for
/// the --wait flag` waited), and `reply`/`btw` dropped them from the text.
#[test]
fn flags_inside_command_word_prompts_and_replies_stay_words() {
    let x = p(&["add", "a", "test", "for", "the", "--wait", "flag"]);
    assert!(!x.flags.wait && x.words.contains(&"--wait".to_owned()), "{:?}", x.words);
    let r = p(&["reply", "last", "explain", "the", "--wait", "option"]);
    assert!(!r.flags.wait && r.words.contains(&"--wait".to_owned()), "{:?}", r.words);
    let q = p(&["reply", "last", "--queue", "hi"]);
    assert_eq!(q.flags.queue, Some(true), "before the text: reply's own flag");
    assert!(p(&["ls", "-a", "--state", "running"]).flags.all);
    let m = p(&["machines", "--json", "get", "bee"]);
    assert!(m.flags.json && !m.words.contains(&"--json".to_owned()), "a group's line keeps its flags: {:?}", m.words);
}

/// QA 2026-12-01 (round 39): a group's prompt dropped wisp-flag words (`share docs about --agent codex usage` ran on
/// codex); a typo's value folded `--on bee` into the prompt; a plugin's name, a wisp flag and its verb launched.
#[test]
fn group_prompts_keep_words_and_plugin_lines_refuse_flags() {
    let x = p(&["share", "docs", "about", "--agent", "codex", "usage"]);
    assert!(x.flags.agent.is_none() && x.words.contains(&"--agent".to_owned()), "{:?}", x.words);
    let y = p(&["fix", "it", "--on", "bee", "--mdoe", "plan"]);
    assert_eq!(y.flags.on.as_deref(), Some("bee"), "{:?}", y.words);
    let plugins = vec!["git".to_owned()];
    let g = p(&["git", "--json", "status"]);
    assert!(matches!(not_a_task(&g.words, g.literal, &plugins), Some(crate::words::NotATask::Plugin(_))), "{:?}", g.words);
    assert!(p(&["crew", "--json", "list"]).flags.json, "a group's verb line keeps its flags");
}

/// QA 2026-12-01 (round 40): a flag no one takes after a task verb's task (`stop last --bgus`, `ship last --drfat`) made
/// the line a launch, whose hint launched "stop last --bgus"; the command now refuses the flag itself.
#[test]
fn a_task_verb_with_a_stray_flag_stays_the_command() {
    for (a, cmd) in [
        (&["stop", "last", "--bgus"][..], "stop"),
        (&["ship", "last", "--drfat"], "ship"),
        (&["merge", "last", "--admn"], "merge"),
        (&["attach", "01a2303a2ce6", "--bgus"], "attach"),
    ] {
        assert_eq!(p(a).command, Some(cmd), "{a:?}");
    }
    assert_eq!(p(&["fix", "it", "--verbose"]).command, None, "a prompt with a stray stays a launch (refused there)");
}

/// QA 2026-12-01 (round 41): a prompt starting with a task verb's word that names no task (`reply to the --agent codex
/// issue`, `show the --agent codex logs`) took the flag as wisp's.
#[test]
fn task_verb_prompts_keep_wisp_flag_words() {
    for a in [
        &["reply", "to", "the", "--agent", "codex", "issue", "now"][..],
        &["show", "the", "--agent", "codex", "logs", "now"],
        &["stop", "the", "--mode", "plan", "server", "now"],
    ] {
        let x = p(a);
        assert!(x.flags.agent.is_none() && x.flags.mode.is_none() && x.words.len() == a.len(), "{a:?}: {:?}", x.words);
    }
    assert!(crate::words::launch_refused(&p(&["reply", "to", "the", "issue", "--queue", "now"])).is_some());
    for (a, cmd) in [
        (&["show", "last", "--watch"][..], "show"),
        (&["wait", "last", "--timeout", "5s"], "wait"),
        (&["ls", "-a", "--state", "running"], "ls"),
    ] {
        assert_eq!(p(a).command, Some(cmd), "{a:?}");
    }
    assert!(p(&["wait", "last", "--timeout", "5s"]).flags.timeout.is_some());
}

/// QA 2026-12-01 (round 42): a stray before the command word (`wisp --verbsoe stop last`) ran the command with its own
/// name as the first task and stopped the running one; `rerun --last 1 --project repo` was refused.
#[test]
fn a_stray_before_the_command_word_is_refused_and_rerun_takes_project() {
    for a in [&["--verbsoe", "stop", "last"][..], &["--bogus", "ls"], &["-z", "ls"]] {
        let x = p(a);
        assert_eq!(x.command, None, "{a:?}");
        assert!(crate::words::launch_refused(&x).is_some(), "{a:?} is refused as a stray");
    }
    assert!(crate::words::launch_refused(&p(&["rerun", "--last", "1", "--project", "repo"])).is_none());
    assert!(crate::words::launch_refused(&p(&["reply", "to", "the", "issue", "--queue", "now"])).is_some(), "a prompt's still");
}

/// QA 2026-12-01 (round 43): another command's flag before the command word was dropped and the command ran (`wisp
/// --dry-run stop last` stopped the task); `btw` refused a question with a wisp flag in it.
#[test]
fn flags_before_the_command_word_are_checked_and_btw_text_is_words() {
    let x = p(&["--dry-run", "stop", "last"]);
    assert!(crate::commands::refused_flag(&x, "stop").is_some(), "{:?}", x.argv);
    assert!(crate::commands::refused_flag(&p(&["--json", "stop", "last"]), "stop").is_none(), "a global flag");
    assert!(crate::commands::refused_flag(&p(&["--wait", "reply", "last", "hi"]), "reply").is_none(), "reply's own");
    let b = p(&["btw", "last", "does", "--model", "x", "matter", "here"]);
    assert!(crate::commands::refused_flag(&b, "btw").is_none(), "{:?}", b.words);
}

/// QA 2026-12-01 (round 44): `reply LAST --queue hi` was taken for a prompt (`--queue` went into the text and the reply
/// cut into the running turn); a prompt's own `Last` was rewritten to `last`.
#[test]
fn last_in_any_case_is_a_commands_and_a_prompt_keeps_its_own() {
    let r = p(&["reply", "LAST", "--queue", "hello", "world"]);
    assert_eq!(r.flags.queue, Some(true), "{:?}", r.words);
    assert_eq!(r.words, ["reply", "last", "hello", "world"]);
    let s = p(&["stop", "Last", "the", "server"]);
    assert_eq!(s.command, None);
    assert_eq!(s.words, ["stop", "Last", "the", "server"]);
    assert_eq!(p(&["show", "LAST"]).words, ["show", "last"]);
}

/// QA 2026-12-01 (round 45): round 44 spelled `LAST` as `last` only for a line `command_of` took, so `Show LAST`
/// launched and `notes LAST` printed the usage.
#[test]
fn last_after_a_task_verb_is_spelled_unless_a_sentence_follows() {
    assert_eq!(p(&["Show", "LAST"]).words, ["Show", "last"]);
    assert_eq!(p(&["notes", "LAST"]).words, ["notes", "last"]);
    assert_eq!(p(&["rerun", "LAST", "-d"]).words, ["rerun", "last"]);
    assert_eq!(p(&["stop", "Last", "the", "server"]).words, ["stop", "Last", "the", "server"]);
    let plugins: Vec<String> = Vec::new();
    let x = p(&["Show", "LAST"]);
    assert!(not_a_task(&x.words, x.literal, &plugins).is_some(), "refused as a slip, never launched");
}

/// QA 2026-12-01 (round 46): a misspelled task verb with `LAST` launched (`shwo LAST`); `LAST` after a command's own
/// option wasn't read as `last` (`rerun --steps 1 LAST`).
#[test]
fn last_in_any_case_counts_for_slips_and_after_options() {
    let plugins: Vec<String> = Vec::new();
    for a in [&["shwo", "LAST"][..], &["stpo", "Last"], &["trakc", "LAST"]] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    assert!(p(&["rerun", "--steps", "1", "LAST", "-d"]).words.contains(&"last".to_owned()));
    assert!(p(&["fresh", "--print", "LAST"]).words.contains(&"last".to_owned()));
    assert_eq!(p(&["stop", "Last", "the", "server"]).words, ["stop", "Last", "the", "server"]);
}

/// QA 2026-12-01 (round 47): a misspelled valued option after `last` (`wait last --timout 5`) made a sentence of its
/// value and the line a launch hint; `-d --wait` dropped `-d`.
#[test]
fn a_strays_value_is_no_sentence_and_detach_with_wait_is_refused() {
    assert_eq!(p(&["wait", "last", "--timout", "5"]).command, Some("wait"));
    assert_eq!(p(&["show", "last", "--x", "v"]).command, Some("show"));
    assert!(crate::words::launch_refused(&p(&["fix the bug", "-d", "--wait"])).is_some());
}

/// QA 2026-12-01 (round 48): a wisp flag between a command word and its task word made the line a prompt, so a typo of
/// the verb or of the task launched a paid run with `--on bee` as prompt words.
#[test]
fn flags_in_a_refused_line_stay_wisps() {
    let plugins: Vec<String> = Vec::new();
    for a in [
        &["shwo", "--on", "bee", "last"][..],
        &["Stop", "--on", "bee", "last"],
        &["wiat", "--timeout", "1", "last"],
        &["stop", "--on", "bee", "lst"],
        &["wait", "--timeout", "1", "lst"],
        &["rerun", "--agent", "codex", "lst"],
    ] {
        let x = p(a);
        let refused = x.command.is_some()
            || not_a_task(&x.words, x.literal, &plugins).is_some()
            || crate::words::no_task(&x.words, x.literal).is_some();
        assert!(refused, "{a:?} would launch: {:?}", x.words);
    }
    for a in [
        &["reply", "to", "the", "--agent", "codex", "issue", "now"][..],
        &["explain", "the", "--wait", "option"],
        &["show", "the", "--agent", "codex", "logs"],
    ] {
        let x = p(a);
        assert!(x.words.len() == a.len() && x.flags.agent.is_none() && !x.flags.wait, "{a:?}: {:?}", x.words);
    }
}

/// QA 2026-12-01 (round 49): a strict group, one of wisp's flags and a misspelled verb launched (`wisp task --on bee spek
/// last`); a task verb, a slip and a task id launched (`wisp show lsat 01a230a9d000`).
#[test]
fn strict_groups_keep_flags_and_a_slip_before_an_id_is_refused() {
    let plugins: Vec<String> = Vec::new();
    let x = p(&["task", "--on", "bee", "spek", "last"]);
    assert_eq!(x.flags.on.as_deref(), Some("bee"), "{:?}", x.words);
    for a in [&["show", "lsat", "01a230a9d000"][..], &["stop", "lsat", "01a230a9d000"]] {
        let y = p(a);
        assert!(y.command.is_some() || not_a_task(&y.words, y.literal, &plugins).is_some(), "{a:?} would launch");
    }
    let z = p(&["show", "last", "week's", "logs"]);
    assert!(z.command.is_none() && not_a_task(&z.words, z.literal, &plugins).is_none(), "a sentence with last launches");
}

/// QA 2026-12-01 (round 50): round 49's "slip before an id" rule took `reply <id> <text>` for a slip, so the text lost
/// wisp's flags (`reply <id> explain the --mode plan option` switched to plan); `--factory` mid-prompt was wisp's.
#[test]
fn reply_text_to_an_id_keeps_its_words_and_factory_mid_prompt_is_a_word() {
    let r = p(&["reply", "01a230b04939", "please", "explain", "the", "--mode", "plan", "option", "now"]);
    assert!(r.flags.mode.is_none() && r.words.contains(&"--mode".to_owned()), "{:?}", r.words);
    let f = p(&["Please", "review", "the", "--factory", "default", "flow", "today"]);
    assert!(f.flags.factory.is_none() && f.words.contains(&"--factory".to_owned()), "{:?}", f.words);
    // after the prompt it's wisp's, its name too (workflows QA 2026-12-01: it became prompt words)
    let g = p(&["make", "add", "correct", "--factory", "itr"]);
    assert_eq!((g.flags.factory.as_deref(), g.words.join(" ").as_str()), (Some("itr"), "make add correct"));
}

/// QA 2026-12-01 (round 51): round 50 let every `reply`/`btw` line past the "slip before an id" rule, so a stray before
/// the task launched (`reply plz <id> hello`).
#[test]
fn a_stray_before_the_task_of_reply_is_refused() {
    let plugins: Vec<String> = Vec::new();
    for a in [&["reply", "plz", "01a230bd01af", "hello"][..], &["btw", "qestion", "01a230bd01af", "what", "is", "it"]] {
        let x = p(a);
        assert!(x.command.is_some() || not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    let r = p(&["reply", "01a230bd01af", "explain", "the", "--mode", "plan", "option"]);
    assert!(r.flags.mode.is_none(), "{:?}", r.words);
}

/// QA 2026-12-01 (round 53): `reply`/`btw` with an id pasted with a comma, a digit too many or a typo in it launched
/// the line as a paid task.
#[test]
fn reply_with_a_mistyped_id_is_refused() {
    let plugins: Vec<String> = Vec::new();
    for a in [
        &["reply", "01a230d1788270cfa80435be1d0b8419,", "continue"][..],
        &["reply", "01a230d1788270cfa80435be1d0b84199", "continue"],
        &["reply", "01a230d1788270cfa80435be1d0b841g", "continue"],
        &["reply", "01a230d1788", "continue"],
        &["btw", "01a230d1788270cfa80435be1d0b8419,", "why"],
    ] {
        let x = p(a);
        assert!(x.command.is_some() || not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    for a in [&["reply", "to", "the", "reviewer", "about", "it"][..], &["reply", "2024", "budget", "thread"]] {
        let x = p(a);
        assert!(not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} should launch");
    }
}

/// QA 2026-12-01 (round 56): a command name and its verb both capitalised (`Cloud Status`, `Plugin Ls`, `Update
/// Apply`) launched; the verb is read in any case.
#[test]
fn a_capitalised_command_and_verb_are_refused() {
    let plugins: Vec<String> = Vec::new();
    for a in [&["Cloud", "Status"][..], &["Plugin", "Ls"], &["Update", "Apply"], &["Grid", "Plan"], &["Secret", "Set", "A"]] {
        let x = p(a);
        assert!(x.command.is_none() && not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    for a in [&["Update", "the", "readme"][..], &["Plan", "the", "migration"]] {
        let x = p(a);
        assert!(not_a_task(&x.words, x.literal, &plugins).is_none(), "{a:?} should launch");
    }
}

/// QA 2026-12-01 (round 57): `reply <mistyped id> … -- …` launched (the `--` made the line literal and skipped the id
/// check); an 8-hex short id typed short after reply too.
#[test]
fn reply_with_a_mistyped_id_and_a_dashdash_is_refused() {
    let plugins: Vec<String> = Vec::new();
    for a in [&["reply", "01a23105cd", "keep", "going", "--", "the", "--force", "flag"][..], &["reply", "01a2310d", "keep", "going"]] {
        let x = p(a);
        assert!(x.command.is_some() || not_a_task(&x.words, x.literal, &plugins).is_some(), "{a:?} would launch");
    }
    let x = p(&["reply", "to", "the", "thread", "about", "2024"]);
    assert!(not_a_task(&x.words, x.literal, &plugins).is_none());
}

/// Docs QA 2026-12-11: the triggers guide's `wisp trigger add … --from trusted --no-drafts --no-forks` was refused
/// ("doesn't take --no-drafts") though `trigger_cli::read` takes each. Every flag it reads passes wisp's own check, and
/// `wisp trigger add --help` (the usage a refused flag prints too) lists them.
#[test]
fn every_flag_trigger_add_reads_is_one_wisp_lets_through_and_its_help_lists() {
    let read = crate::trigger_cli::VALUED.iter().map(|(f, _)| *f).chain(crate::trigger_cli::OTHER);
    for f in read {
        assert!(TRIGGER.contains(&f) || GLOBAL_FLAGS.contains(&f), "{f}: trigger_cli reads it, wisp refuses it");
        assert!(f == "--json" || usage("trigger").contains(f), "{f}: not in wisp trigger's usage\n{}", usage("trigger"));
    }
    let argv: Vec<String> =
        ["trigger", "add", "small", "pr.created", "--from", "trusted", "--no-drafts", "--no-forks"].map(String::from).to_vec();
    assert_eq!(stray_flag("trigger", TRIGGER, &argv), None);
}
