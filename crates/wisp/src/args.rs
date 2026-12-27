//! The `wisp` command line (v1 bin/wisp.js): its usage text, flags and which word is a command. Pure:
//! main reads it before deciding whether anything else has to start.
use std::path::{Path, PathBuf};

pub const HELP: &str = "usage:
  wisp                          open wisp
  wisp \"task\"                   launch a task in this folder
  wisp serve                    run wisp here, in this terminal, without opening anything   (--port N  --host ADDR)
  wisp add [folder]             add a project: a folder here, a path or a git link (wisp add a README is a task)
  wisp \"task\" -d                launch it and return with its id (the default outside a terminal; --wait blocks)
  wisp attach <id>              follow a task live: its steps, its answer, its questions; a reply box after
                                (Ctrl-C detaches, a second Ctrl-C stops it)
  wisp ls                       list sessions        (the newest 50; --state running,waiting,review,done|needs  --limit N  --all, -a: all, archived too
                                --watch: follow the list)
  wisp show <id>                state + latest presentation as markdown   (--watch: follow its turn live
                                --context: what went into its first request, as the task page's chip shows it)
  wisp wait <id>                block until it finishes or asks you something   (--timeout 30s|10m|2h, default 30m)
                                exit 0 done or review, 1 failed/stopped/blocked, 3 asks you something, 124 timed out
  wisp reply <id> \"text\"        follow up (answers a pending question)   (--queue  --mode plan|edits|auto
                                --agent ID  --model ID  --effort LEVEL: switch harness / model from here on
                                --wait [--timeout D]: then wait, and exit as wisp wait does)
  wisp btw <id> \"question\"      ask on the side without interrupting the run; prints the answer
  wisp stop <id>                stop a run
  wisp held <id> start|without|skip   a turn held before it started: start it (Trust and start), run it without the
                                repo's own programs, or skip this run
  wisp ship <id>                commit, push and open a PR for a worktree session   (--draft, --steward fix|review|off:
                                keep the PR green: its failing checks and review comments go back to the task)
  wisp merge <id>               squash-merge its PR and sync your local base branch   (--admin: bypass the base branch's
                                rules, required checks and reviews, with your admin rights)
  wisp run <recipe> [values…]   run a saved recipe; values fill its {params} in order, or key=value
                                (--parent <task>: as a subtask of that task, in its folder)
  wisp recipes                  list recipes
  wisp plugin                   list plugins
  wisp plugin new <name>        start a plugin of your own in ~/.wisp/plugins/<name>
  wisp plugin init              load your own ~/.wisp/init.js: keys, commands, words on your tasks
  wisp plugin enable|disable|trust|untrust <id>   switch a plugin on or off; trust one you installed (its theme applies)
  wisp plugin install <folder|git URL>  install one, off, and see what it asks for; remove <id> takes it out
  wisp crew                     list your crew
  wisp crew pause|resume <member>   stop a member's check-ins and jobs, or start them again (by name or id)
  wisp init                     a .wisp/ folder here: wisp.yml, the AGENTS.md note, its modules fetched and locked
                                (asks first outside a git repo or project; --here: make it anyway)
  wisp create [preset]          a well-known setup, step by step: issues to PRs, PR review, red CI, a nightly audit,
                                Slack … asks, signs in, writes .wisp/<preset>.wisp.yml and applies it
                                (key=value answers  --yes: no questions  --dry-run: print the file
                                --hub <team>: on that team's hub instead, its folder written and deployed)
  wisp plan|destroy             what applying .wisp/ would change; take out everything it declares   (--yes)
  wisp fmt                      format the .wisp/ folder   (--check)
  wisp workspace [list|show|select|new NAME]   the folder's workspaces: one set of variables each
  wisp output [name]            the folder's outputs
  wisp graph                    the folder's references, as Graphviz
  wisp mv FROM TO               rename an address in the folder (and in wisp)
  wisp track <id>               keep a task in this repo's .wisp/tasks, for you to commit   (--level spec|report|full)
  wisp untrack <id>             take a tracked task out again
  wisp log [path]               the tracked tasks, newest first; with a path, the ones that touched it
  wisp blame <file>:<line>      which task wrote that line, and what it was asked
  wisp resume <id>              a new task that carries on from where that one stopped, on today's code
  wisp adopt [<id>|--all]       bring in sessions you ran in a harness outside wisp   (--since 7d  --track)
  wisp notes [<task>] [--set section=text]   a task's Notes (goal, decisions, what failed, state …); --set rewrites one
  wisp pad                      this project's Pad: its lines, numbered, and where each stands
  wisp pad add \"text\"         write a line down   (wisp pad run|done|open <number>: start it, tick it, its task; said <number>: a spoken note, whole)
  wisp fresh [<task>] [--print] [-f brief.md]   a new conversation on the same task, from a brief (--print shows it)
  wisp hook install|uninstall|status   a git hook that adds Wisp-Task: <id> to commits a task's agent makes
  wisp secret set|rm NAME       a secret your formulas reference as ${secret:NAME}: piped in or typed hidden, never an argument
  wisp secret ls|status         secrets here and 1Password's state; set NAME op://… reads a vault when a process starts
  wisp secret provide REQUEST   answer an agent's secret request (typed hidden or piped; or an op:// reference)
  wisp import [home]            bring another wisp home (~/.wisp) in: its plan first, then on yes   (--dry-run  --yes)
  wisp apply -f wisp.yml        your setup as code: plan, diff, confirm   (--dry-run  --yes  --prune[-all]  --trust  --profile P)
  wisp diff|validate -f F       what apply would change; schema and checks
  wisp schema                   the JSON schema of a formula, for your editor
  wisp export [kinds…]          what's set up here, as a formula   (--include ui,account  --format yaml|json|toml)
  wisp task spec|export|formula|history <id>   what was asked, to share, the setup it ran with, its family
  wisp run -f x.task.yml        a shared task spec, on your code; its formula: ./wisp.yml, module.x or inline
                                (wisp run <workflow|task> [k=v]: by name, --wait)
  wisp run <task> --formula F   a task a formula declares, by its name, nothing applied (--formula F \"…\": a prompt)
  wisp rerun <id>               the same ask from the same commit   (--from latest  --formula f.yml[,g.yml]
                                --fill-from-snapshot  --steps N  --agent …  --last N --project P  --wait)
  wisp ls --agent|--crew|--workflow|--formula f.yml|--since 7d   tasks by what made them
  wisp history export --since 30d   every task as JSONL, scrubbed
  wisp share <id>               a signed .wisp-task, previewed with its redactions   (--level spec|report|full  --to cloud|file|gist
                                --access anyone|people:a,b|teams:t|password  --expires 7d  --publish)
  wisp share <kind>.<name>      a setup (with what it references) to wisp Cloud   (--to cloud  --access …  --publish)
  wisp shares                   what you've shared: access, views, imports, versions   (--revoke ID  --updates)
  wisp open <file|url|link>     a shared task or setup: its plan, then run, import or apply it   (--run  --their-setup  --compare  --import  --yes)
  wisp cloud signin|status|signout   wisp Cloud (or another grid: wisp cloud signin <url>)
  wisp cloud accounts|switch|remove  each grid account signed in to; switch or sign out of one
  wisp team new|open|invite|join|key|secret|deploys …   a team's hub on the grid: people, keys, secrets   (wisp team help)
  wisp grid init <team> [dir]   a folder for a team's hub: projects, agents, triggers, and its GitHub workflow
  wisp grid plan|deploy [dir]   what deploying the folder would change on the hub; deploy it   (WISP_HUB_KEY in CI)
  wisp version                  print this wisp's version (also --version, -v)
  wisp update [apply]           is there a newer wisp? apply installs it   (wisp help update: check, view)
  wisp usage                    your limits this period and what each task took   (--agent ID: that harness's, by task)
  wisp machines|machine <verb>  your machines and this one: list, add, remove…   (wisp help machines)
  wisp spell|spells             spells are plugins: wisp plugin new|install
  wisp computer on|off|status   this computer on the grid, reachable from your other wisps   (on --grid <url>: signs in there first)
  wisp sandbox dest ls|add|setup|test|default|rm   where sandboxes run on your own accounts (Docker, your cloud): keys typed hidden or piped, never arguments
  wisp --on <machine> …         run any command on that machine (wisp ls --on studio, wisp \"task\" --on cloud)
  wisp desktop                  open the wisp app window
  wisp tui                      the terminal app: your tasks, a run live, the composer   (? lists its keys)
  wisp mcp                      run the MCP server (stdio) for other agents and editors
  wisp skill [install]          print / install the wisp agent skill   (--agent claude|codex|opencode|all  --project)
  wisp grid dev|init|serve|doctor  wisp Grid: wisp for many people on your server   (wisp grid help)
  wisp <plugin> <verb> …        any command of any plugin, flags from its arguments (wisp crew create --name Ada)
  wisp help [plugin [verb]]     every plugin's commands, a plugin's verbs, a verb's flags
  wisp completions zsh|bash|fish  shell completions from the same catalogue
  wisp shell-init zsh|bash|fish  a hook for your shell's rc file: wisp then knows each command you ran, its folder and
                                its exit code (kept 7 days on this machine; eval \"$(wisp shell-init zsh)\" in ~/.zshrc)
  wisp tasks --touching <path>|--tracked   the tracked tasks (.wisp/tasks) behind a path, or all of them   (--json)
  wisp sdk types ts|py [FILE]   typed commands for the SDKs (a .d.ts or a .pyi), from the same catalogue
  wisp -- ls the repo           a task that starts with a command's word; or quote it as one: wisp \"computer start fails\"
                                (after review, plugin, crew, goal, later, update, share, settings, git…, one word it
                                doesn't have is an error naming its verbs and two or more are a task: wisp share the
                                results with the team; computer, cloud, grid, task, hook, mcp… always name their verbs.
                                show, stop, wait, reply, attach and btw take a task's id or last; other words after them
                                are a task: wisp show me where the bug is)

launch options: --mode plan|edits|auto  --agent claude|codex|opencode|cursor|antigravity|grok|copilot  --model ID  --effort LEVEL
                --cwd DIR  --also DIR (repeatable)  --wait  --json  --no-worktree  --compare agent[:model],…: one task per harness
                --wait exits as wisp wait does (0, 1, 3, 124)   --timeout 30s|10m|2h  how long it waits (30m)
                --try subagents=haiku|sonnet|task  --try skills=off  run it twice on --agent, the second with
                that changed (repeatable or comma separated); Compare says what differed
                --goal NAME  keep going until a goal declared by name (goals: in a formula) is met
                --goal-text \"…\"  the same with what done means in words
                --formula f.yml[,g.yml]  run under these formulas, nothing applied (its agents, skills, connectors…)
                --factory [NAME]  run it through a software factory (spec, build, checks, review, ship); alone: default
                --yes  go ahead although it takes a usage window past your Ask near the limit line
terminal context: wisp \"check the error above\" attaches what just happened in this terminal: its last commands, their
                exit codes, the failing one's output (tmux, WezTerm, kitty, iTerm2, Terminal), the folder and git status,
                secrets masked; never runs a command again   (--context  --no-context  --show-context  --lines N)
options:        --port N  --browser  --no-open  --json  --version
exit codes:     0 it worked  1 refused or the task failed  2 the command line didn't fit (nothing ran)
                3 the task waits on you (wait, --wait)  4 no task of that id  124 a wait timed out";

pub const COMMANDS: [&str; 26] = [
    "attach",
    "help",
    "completions",
    "sdk",
    "add",
    "ls",
    "list",
    "show",
    "wait",
    "reply",
    "btw",
    "held",
    "stop",
    "mcp",
    "skill",
    "ship",
    "merge",
    "run",
    "recipes",
    "plugin",
    "plugins",
    "crew",
    "grid",
    "serve",
    "import",
    "desktop",
];
/// What `wisp held <id> <action>` takes: runtime.held's actions.
pub const HELD_ACTIONS: [&str; 3] = ["start", "without", "skip"];
pub const LS_STATES: [&str; 5] = ["running", "waiting", "review", "done", "error"];
/// wisp-grid's commands (apps/grid's CLI). A test keeps `wisp grid <word>` routing in step.
pub const GRID_SUB: [&str; 9] = ["dev", "init", "serve", "doctor", "rotate-key", "backup", "users", "waitlist", "help"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareRun {
    pub agent: String,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Flags {
    pub open: bool,
    pub browser: bool,
    pub port: u16,
    /// --port was on the command line (not just `WISP_PORT)`: scripted commands then skip discovery
    pub port_given: bool,
    pub host: Option<String>,
    pub mode: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub cwd: Option<PathBuf>,
    pub also: Vec<PathBuf>,
    pub json: bool,
    pub wait: bool,
    /// `--timeout <duration>`: how long `wait` and `--wait` wait, as typed (`scripted::wait_timeout` reads it)
    pub timeout: Option<String>,
    pub yes: bool,
    pub queue: Option<bool>,
    pub state: Option<String>,
    pub limit: Option<u32>,
    pub project: bool,
    pub worktree: Option<bool>,
    pub compare: Option<Vec<CompareRun>>,
    pub tries: Vec<String>,
    /// `--goal <name>`: a goal declared by name (`goals:` in a formula, ADR-0110)
    pub goal: Option<String>,
    /// `--goal-text "…"`: what done means, in words (as `/goal …` in the prompt)
    pub goal_text: Option<String>,
    /// `--formula f.yml[,g.yml]`: the launch runs under these formulas, nothing applied (ADR-0111)
    pub formula: Vec<String>,
    /// `--factory [name]`: the task runs through a software factory ('' : the built-in `default`, ADR-0114)
    pub factory: Option<String>,
    pub draft: bool,
    /// `wisp merge <id> --admin`: bypass the base branch's rules (`gh pr merge --admin`)
    pub admin: bool,
    /// `wisp ship <id> --steward fix|review|off`: keep its PR green (the Steward, ADR-0132)
    pub steward: Option<String>,
    pub days: Option<u32>,
    /// `--on <machine>`: the command runs on that peer (ADR-0041)
    pub on: Option<String>,
    /// `--on` came after the command's words: a generated verb with an `on` field of its own reads it instead
    /// (`wisp automations trigger switch --name n --on false`), decided against the catalogue (`main::machine_on`)
    pub on_after_words: bool,
    pub all: bool,
    pub grid: Option<String>,
    pub notebook: bool,
    pub team: bool,
    pub kit: bool,
    pub gist: bool,
    pub dry_run: bool,
    /// `-d`: return at once with the id (the default outside a terminal)
    pub detach: bool,
    /// `--watch`: `ls` and `show` follow their topic
    pub watch: bool,
    /// terminal context (ADR-0023): `--context` / `--no-context`; None: when the prompt asks about what's above
    pub context: Option<bool>,
    pub show_context: bool,
    /// `--lines N`: how much of the terminal's output
    pub lines: Option<usize>,
    /// `--help` after words (`wisp crew create --help`)
    pub help: bool,
}

impl Flags {
    pub fn defaults(env_port: Option<&str>) -> Self {
        Self {
            open: true,
            browser: false,
            port: env_port.and_then(|p| p.parse().ok()).unwrap_or(wisp_api::DEFAULT_PORT),
            port_given: false,
            host: None,
            mode: None,
            agent: None,
            model: None,
            effort: None,
            cwd: None,
            also: Vec::new(),
            json: false,
            wait: false,
            timeout: None,
            yes: false,
            queue: None,
            state: None,
            limit: None,
            project: false,
            worktree: None,
            compare: None,
            tries: Vec::new(),
            goal: None,
            goal_text: None,
            formula: Vec::new(),
            factory: None,
            draft: false,
            admin: false,
            steward: None,
            days: None,
            on: None,
            on_after_words: false,
            all: false,
            grid: None,
            notebook: false,
            team: false,
            kit: true,
            gist: false,
            dry_run: false,
            detach: false,
            watch: false,
            context: None,
            show_context: false,
            lines: None,
            help: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Run,
    Version,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Literal {
    No,
    /// `--` came first: the words are a task even if the first is a command name
    Task,
    Yes,
}

#[derive(Debug, Clone)]
pub struct Parsed {
    pub action: Action,
    pub flags: Flags,
    pub words: Vec<String>,
    /// read by the tests and kept for callers that need to know a task was forced with `--`
    #[allow(dead_code)]
    pub literal: Literal,
    pub command: Option<&'static str>,
    /// the arguments with every `--flag=value` split in two (the grid parses its own from these)
    pub argv: Vec<String>,
    /// `--words` no flag took, before any `--`: a verb reads its own from argv, a prompt refuses them (audit H2)
    pub strays: Vec<String>,
}

pub fn expand(p: &str, home: &Path, cwd: &Path) -> PathBuf {
    let p = if p == "~" {
        home.to_path_buf()
    } else if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        PathBuf::from(p)
    };
    tidy(&if p.is_absolute() { p } else { cwd.join(p) })
}

/// A path with its `.` and `..` steps walked, by its words (no disk read): `-C .` was `/repo/.`, which matched no task
/// (`wisp ls -C .` said "No tasks.") and was stored as a launch's folder (QA 2026-11-30).
fn tidy(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(c);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn compare_list(v: &str) -> Vec<CompareRun> {
    v.split(',')
        .filter(|s| !s.is_empty())
        .map(|x| {
            let mut it = x.splitn(2, ':');
            CompareRun { agent: it.next().unwrap_or("").to_owned(), model: it.next().filter(|m| !m.is_empty()).map(str::to_owned) }
        })
        .collect()
}

/// Generated verbs with a field named like an option every command takes: after their words, it is theirs. `crew
/// create|update --on done` (a member's wakes, v1's trigger kinds), not the machine to run on (audit B #9); `machines
/// add|update --port 22`, the machine's port, not this CLI's server (QA 2026-11-30: it was dropped, saved as 4477).
const VERBS_OWN: [([&str; 2], &str); 4] =
    [(["crew", "create"], "--on"), (["crew", "update"], "--on"), (["machines", "add"], "--port"), (["machines", "update"], "--port")];

fn verb_owns(words: &[String], flag: &str) -> bool {
    VERBS_OWN.iter().any(|(v, f)| *f == flag && words.len() >= 2 && words[0] == v[0] && words[1] == v[1])
}

/// The runs a `--compare` launch makes: `--agent` (with `--model`) first, then each `--compare` run (v1 launch.js
/// `[body, ...compare]`; audit B #14: `--agent claude --compare codex` launched only codex). Without `--agent` the
/// list is the runs; one already in the list isn't made twice.
pub fn compare_runs(f: &Flags) -> Vec<CompareRun> {
    let list = f.compare.clone().unwrap_or_default();
    let Some(agent) = f.agent.as_deref().filter(|a| !a.is_empty()) else { return list };
    let lead = CompareRun { agent: agent.to_owned(), model: f.model.clone() };
    if list.iter().any(|r| r.agent == lead.agent && (r.model == lead.model || lead.model.is_none())) {
        return list;
    }
    std::iter::once(lead).chain(list).collect()
}

/// v1 session ids are 12 hex characters; v2 ones are UUIDs (with or without dashes).
pub fn session_id(s: &str) -> bool {
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
    (s.len() == 12 && hex(s))
        || (s.len() == 32 && hex(s))
        || (s.len() == 36 && s.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && hex(&s.replace('-', "")))
}

/// `wisp add <x>`: a folder (there, or here), something that reads as a path (`./web`, `~/code/site`, `code/site`), or
/// a link to clone. `wisp add a README` is a prompt (QA round 13 #1 registered a project "a").
fn addable(w: &str, home: &Path, cwd: &Path) -> bool {
    let link = ["https:", "http:", "ssh:", "git:", "git@"].iter().any(|p| w.to_ascii_lowercase().starts_with(p));
    link || w == "." || w == ".." || w.starts_with("~/") || w.contains('/') || w.contains('\\') || expand(w, home, cwd).is_dir()
}

/// A task's short id: 12 to 31 hex digits, the start of its id (a `Wisp-Task:` trailer, a `.wisp/tasks/` file name).
pub fn short_id(w: &str) -> bool {
    (12..32).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What names a task on the command line: its id (12 to 32 hex digits, or a UUID), a number, or `last` (the newest).
pub fn task_ref(w: &str) -> bool {
    plain_ref(w) || (!w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()))
}

/// [`task_ref`] without a number: a number names a task only alone (`wisp stop 7` is said "no task 7", never
/// launched), never with words after it (`wisp stop 2 servers that hang` was `stop`; QA 2026-11-30).
pub fn plain_ref(w: &str) -> bool {
    let hex = (12..=32).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_hexdigit());
    // `last` in any case: `wisp shwo LAST` launched where `shwo last` was refused (QA round 46)
    w.eq_ignore_ascii_case("last") || session_id(w) || hex
}

/// `LAST`, `Last` as `last`, after a word that takes a task (`reply LAST hello` launched; QA 2026-11-30): the parsed
/// words and argv say `last`, so everything after reads one spelling.
fn last_spelled(words: &mut [String], argv: &mut [String]) {
    const TASK_VERBS: [&str; 17] = [
        "show", "wait", "stop", "attach", "reply", "btw", "held", "track", "untrack", "resume", "rerun", "notes", "fresh", "open", "share",
        "ship", "merge",
    ];
    // only after a word that takes a task: a prompt's own `LAST` stays as typed
    // the verb in any case too (`Show LAST` launched; round 24): its own slip is said then
    if !words.first().is_some_and(|v| TASK_VERBS.contains(&v.to_lowercase().as_str())) {
        return;
    }
    // the task word, past the command's own options (`rerun --steps 1 LAST`, `fresh --print LAST`; QA round 46)
    let mut at = 1;
    while words.get(at).is_some_and(|w| w.starts_with('-')) {
        at += if words[at].starts_with("--")
            && !words[at].contains('=')
            && words.get(at + 1).is_some_and(|v| !v.starts_with('-') && !v.eq_ignore_ascii_case("last"))
        {
            2
        } else {
            1
        };
    }
    let Some(w) = words.get(at).filter(|w| *w != "last" && w.eq_ignore_ascii_case("last")).cloned() else { return };
    "last".clone_into(&mut words[at]);
    if let Some(a) = argv.iter_mut().find(|a| **a == w) {
        "last".clone_into(a);
    }
}

/// Newer commands are also common first words of a task ("ship the docs", "usage of X"), so they only
/// count when the rest fits; `wisp run` falls back to a task when no recipe has that name. A command that takes a task
/// counts only when its argument names one (QA round 14: `wisp show me where the bug is` is a prompt).
fn fits(cmd: &str, w: &[String], home: &Path, cwd: &Path) -> bool {
    let n = w.len();
    let w1 = w.get(1).map_or("", String::as_str);
    match cmd {
        "grid" => n == 1 || GRID_SUB.contains(&w1),
        // a full id with anything after it, as before; `last`, a number or a short id only alone (`wisp merge last`
        // squash-merged nothing: it launched a task), so `wisp merge 2 branches into main` stays a prompt
        "ship" | "merge" => session_id(w1) || (n == 2 && task_ref(w1)),
        "attach" => n == 2 && task_ref(w1),
        // `stop` takes tasks only, each named: a sentence after a task word is a prompt (`wisp stop the server, then
        // restart the last one` stopped the newest task through its `last`; QA 2026-11-30)
        "stop" => (n == 2 && task_ref(w1)) || (n > 2 && w[1..].iter().all(|x| plain_ref(x))),
        // `show last weeks errors` is a sentence (`crate::words::last_sentence`); `reply`/`btw` take words after it
        "show" | "wait" => (plain_ref(w1) || (n == 2 && task_ref(w1))) && !crate::words::last_sentence(w),
        "reply" | "btw" => plain_ref(w1) || (n == 2 && task_ref(w1)),
        // `wisp held <id> start` (audit D4): only with a task and one of its three words; `wisp held up the release` is a task
        // a task named plainly (its id, a short id, `last`) is `held` whatever follows, which refuses a missing or wrong
        // action: `wisp held last` launched a task titled "held last" (QA 2026-11-30)
        "held" => {
            (n <= 3 && (session_id(w1) || short_id(w1) || w1 == "last"))
                || (n == 3 && task_ref(w1) && HELD_ACTIONS.contains(&w.get(2).map_or("", String::as_str)))
        }
        // groups that route as commands (QA round 15 #1): bare, a flag, one word (a slip, said in main.rs) or their own
        // verb; two or more other words are a prompt (`wisp plugin for prettier`)
        "plugin" | "plugins" | "mcp" | "skill" => n <= 2 || w1.starts_with('-') || crate::words::own_verb(cmd, w1),
        "add" => n == 1 || (n == 2 && addable(w1, home, cwd)),
        // `wisp help`, `wisp help crew create`, `wisp help runtime "queue order"` (the spelling its list prints): help
        // never starts a task, whatever follows (audit B #15 launched one); a task saying it is `wisp -- help …`. Its own
        // arm though the default is the same: a change to the default must not make help a prompt
        #[allow(clippy::match_same_arms)]
        "help" => true,
        "completions" => n == 2 && ["zsh", "bash", "fish"].contains(&w1),
        "sdk" => (n == 3 || n == 4) && w1 == "types" && ["ts", "py", "typescript", "python"].contains(&w.get(2).map_or("", String::as_str)),
        "recipes" | "serve" | "desktop" | "import" => n == 1,
        "run" => n > 1,
        "crew" => n == 1 || (w1 == "ls" && n == 2),
        _ => true,
    }
}

pub fn command_of(words: &[String], literal: Literal, home: &Path, cwd: &Path) -> Option<&'static str> {
    if literal == Literal::Task {
        return None;
    }
    let first = words.first()?;
    let cmd = COMMANDS.iter().find(|c| **c == first.as_str())?;
    fits(cmd, words, home, cwd).then_some(*cmd)
}

/// Whether a word can be a factory's name (letters, digits, - _ .), so `--factory` takes it rather than leaving it a word.
pub fn factory_name(v: &str) -> bool {
    !v.is_empty() && v.len() <= 64 && !v.starts_with('-') && v.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
}

/// A word typed as a flag (`--mdoe`, `--at`): two dashes, then a letter, letters, digits and dashes.
pub fn flag_shaped(a: &str) -> bool {
    a.strip_prefix("--").is_some_and(|w| {
        w.bytes().next().is_some_and(|b| b.is_ascii_alphabetic()) && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// A word typed as a short flag: one dash and one letter (`-x`). `-rf` or `-3` stay words of a prompt.
pub fn short_flag_shaped(a: &str) -> bool {
    // `-x` or `-x=value` (`wisp -z=4 ls` launched "-z=4 ls"; QA 2026-11-30)
    let b = a.as_bytes();
    a.starts_with('-') && b.len() >= 2 && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'=')
}

/// The flags a launch (`wisp "…"`) takes, for "did you mean" (`set` below, and `--factory`).
pub const LAUNCH_FLAGS: [&str; 31] = [
    "--mode",
    "--agent",
    "--model",
    "--effort",
    "--cwd",
    "--also",
    "--json",
    "--wait",
    "--timeout",
    "--yes",
    "--queue",
    "--project",
    "--worktree",
    "--no-worktree",
    "--compare",
    "--try",
    "--goal",
    "--goal-text",
    "--formula",
    "--factory",
    "--detach",
    "--context",
    "--no-context",
    "--show-context",
    "--lines",
    "--port",
    "--no-open",
    "--browser",
    "--on",
    "--help",
    "--draft",
];

/// A flag that needs a value and got none, or got one it can't take: the words said (`--limit abc: a whole number above 0`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct UsageError(pub String);

impl UsageError {
    fn needs_value(flag: &str) -> Self {
        Self(format!("{flag} needs a value — see wisp --help"))
    }
}

/// `--limit`, `--days`: a count above 0, or the usage error naming the flag and what was typed (`--limit abc` and
/// `--limit 0` were dropped without a word, and `wisp ls` showed its default 50).
fn count(flag: &str, v: &str) -> Result<u32, UsageError> {
    v.parse().ok().filter(|n| *n > 0).ok_or_else(|| UsageError(format!("{flag} {v}: a whole number above 0")))
}

/// Sets a flag; Ok(false): not a flag (a word).
fn set(f: &mut Flags, a: &str, value: &mut dyn FnMut() -> Result<String, UsageError>, home: &Path, cwd: &Path) -> Result<bool, UsageError> {
    // a value that says nothing (`--agent=`, `--compare ,`) is a missing one: it was dropped and the launch went ahead
    // (QA round 27)
    let mut filled = || {
        let v = value()?;
        if v.split(',').all(|p| p.trim().is_empty()) { Err(UsageError::needs_value(a)) } else { Ok(v) }
    };
    match a {
        "--no-open" => f.open = false,
        "--browser" | "-b" => f.browser = true,
        "--port" | "-p" => {
            let v = value()?;
            f.port = v.parse().map_err(|_| UsageError(format!("{a} {v}: not a port")))?;
            f.port_given = true;
        }
        "--host" => f.host = Some(value()?),
        "--mode" | "-m" => f.mode = Some(value()?),
        "--agent" | "-a" => f.agent = Some(filled()?),
        "--model" => f.model = Some(filled()?),
        "--effort" => f.effort = Some(filled()?),
        "--cwd" | "-C" => f.cwd = Some(expand(&filled()?, home, cwd)),
        "--also" => f.also.push(expand(&filled()?, home, cwd)),
        "--state" => f.state = Some(filled()?),
        "--limit" => f.limit = Some(count(a, &value()?)?),
        "--json" => f.json = true,
        "--wait" | "-w" => f.wait = true,
        "--timeout" => f.timeout = Some(value()?),
        "--yes" | "-y" => f.yes = true,
        "--queue" => f.queue = Some(true),
        "--project" => f.project = true,
        "--no-worktree" => f.worktree = Some(false),
        "--worktree" => f.worktree = Some(true),
        "--compare" => f.compare = Some(compare_list(&filled()?)),
        "--try" => f.tries.push(filled()?),
        "--goal" => f.goal = Some(filled()?),
        "--goal-text" => f.goal_text = Some(filled()?),
        "--formula" => f.formula.extend(filled()?.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)),
        "--draft" => f.draft = true,
        "--admin" => f.admin = true,
        // checked here: `ship last --steward fxi` shipped, then dropped the mode with a log line (QA round 28)
        "--steward" => {
            let v = filled()?.trim().to_ascii_lowercase();
            if !matches!(v.as_str(), "fix" | "review" | "off") {
                return Err(UsageError(format!("--steward {v}: fix, review or off")));
            }
            f.steward = Some(v);
        }
        // `--on ''` said "there's no machine ;" (QA 2026-11-30)
        "--on" => f.on = Some(value()?.trim().to_owned()).filter(|m| !m.is_empty()).ok_or_else(|| UsageError::needs_value(a)).map(Some)?,
        "--all" => f.all = true,
        "--days" => f.days = Some(count(a, &value()?)?),
        "--grid" => f.grid = Some(value()?),
        "--notebook" => f.notebook = true,
        "--team" => f.team = true,
        "--no-kit" => f.kit = false,
        "--gist" => f.gist = true,
        "--dry-run" => f.dry_run = true,
        "--detach" | "-d" => f.detach = true,
        "--watch" => f.watch = true,
        "--context" => f.context = Some(true),
        "--no-context" => f.context = Some(false),
        "--show-context" => {
            f.show_context = true;
            f.context = Some(true);
        }
        "--lines" => {
            let v = value()?;
            f.lines = Some(v.parse().map_err(|_| UsageError(format!("--lines {v}: a number of lines")))?);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Whether wisp's own flag `k` takes a value (None: not one of wisp's, a command reads it), asked of [`set`] on scratch
/// flags.
pub fn takes_value(k: &str) -> Option<bool> {
    let mut asked = false;
    let mut value = || {
        asked = true;
        Ok("1".to_owned())
    };
    let known = set(&mut Flags::defaults(None), k, &mut value, Path::new("/"), Path::new("/"));
    match known {
        Ok(false) => None,
        Ok(true) => Some(asked),
        Err(_) => Some(true),
    }
}

/// One word as the parser reads it (QA 2026-11-30):
/// - `--value-flag=v` (`--state=review`, `-p=4800`, `-C=/x`) is the flag and its value;
/// - one of wisp's switches given true or false (`--worktree=false`, `--json=true`) is the switch, its other form
///   (`--no-worktree`), or nothing (`--json=false`): `--worktree=false "fix it"` launched "false fix it";
/// - anything else stays one word for the command that reads it: `--project=repo` is `ls`'s, `--notebook=x` a crew
///   verb's (a switch to wisp, a value to them: refusing it as "a switch" broke them), an unknown `--x=y` a verb's.
fn spelled(a: &str) -> Vec<String> {
    let Some((k, v)) = a.split_once('=') else { return vec![a.to_owned()] };
    let long = k.starts_with("--") && k.len() > 2 && k[2..].bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    let short = k.len() == 2 && k.starts_with('-') && k.as_bytes()[1].is_ascii_alphabetic();
    if !long && !short {
        return vec![a.to_owned()];
    }
    if takes_value(k).is_none() && COMMAND_SWITCHES.contains(&k) {
        return match v.to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" | "on" => vec![k.to_owned()],
            "false" | "no" | "0" | "off" => Vec::new(),
            _ => vec![a.to_owned()],
        };
    }
    match takes_value(k) {
        Some(true) => vec![k.to_owned(), v.to_owned()],
        Some(false) => {
            let other = k.strip_prefix("--no-").map_or_else(|| format!("--no-{}", &k[2..]), |rest| format!("--{rest}"));
            match v.to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" | "on" => vec![k.to_owned()],
                "false" | "no" | "0" | "off" if takes_value(&other) == Some(false) => vec![other],
                "false" | "no" | "0" | "off" => Vec::new(),
                _ => vec![a.to_owned()],
            }
        }
        // not wisp's: a long one split as before (`--steps=3` for a command's own parser), a short one left whole
        None if long => vec![k.to_owned(), v.to_owned()],
        None => vec![a.to_owned()],
    }
}

/// One of wisp's switches given a value that is neither true nor false (`--json=maybe`): `spelled` keeps it whole, and
/// a launch put it in the prompt (QA round 26).
pub fn switch_valued(a: &str) -> bool {
    // `--project` is skill's switch and the folder `ls`, `rerun`, `track`, `history` filter by (`--project=repo`, refused
    // as a switch's value; QA round 33): theirs to read
    a.split_once('=')
        .is_some_and(|(k, _)| k != "--project" && flag_shaped(k) && (takes_value(k) == Some(false) || COMMAND_SWITCHES.contains(&k)))
}

/// Switches a command reads itself (`code::Opts`, `adopt`): `rerun last --fill-from-snapshot=true` was split into
/// `--fill-from-snapshot true`, read as a sentence and launched (QA round 28).
const COMMAND_SWITCHES: [&str; 19] = [
    "--tracked",
    "--fill-from-snapshot",
    "--print",
    "--publish",
    "--updates",
    "--run",
    "--their-setup",
    "--import",
    "--track",
    "--here",
    "--no-adopt",
    "--single-file",
    "--with-deps",
    "--upgrade",
    "--check",
    "--refresh-only",
    "--prune",
    "--prune-all",
    "--trust",
];

/// Which words of the line (before `--`) are one of wisp's flags between a prompt's words: the prompt's (`grep -w`,
/// `ssh -p 22 in deploy.sh`, `explain the --wait option`, `explain --agent codex here`), never wisp's, which go before
/// the first word or after the last. They waited, switched harness or mode and left the prompt (QA rounds 36, 37). A
/// command's line (`ls -a --state x`) keeps its flags.
fn prompt_flags(input: &[String], home: &Path, cwd: &Path) -> Vec<bool> {
    let end = input.iter().position(|a| a == "--").unwrap_or(input.len());
    let mut mid = vec![false; input.len()];
    let key = |a: &str| a.split_once('=').map_or(a, |(k, _)| k).to_owned();
    let flaglike = |a: &str| short_flag_shaped(a) || (a.starts_with("--") && a.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic));
    // (`--factory` is read by the parser itself: `review the --factory default flow` launched a factory run; round 50)
    let ours = |a: &str| flaglike(a) && (takes_value(&key(a)).is_some() || key(a) == "--factory");
    let valued = |a: &str| !a.contains('=') && takes_value(&key(a)) == Some(true);
    // the prompt's own words: neither a flag nor a flag's value
    let mut plain = vec![false; end];
    let mut j = 0;
    while j < end {
        let a = input[j].as_str();
        if ours(a) && valued(a) {
            j += 2;
            continue;
        }
        // `--factory NAME` after the prompt: its name is no prompt word (`"fix it" --factory itr` folded both into the
        // prompt; workflows QA 2026-12-01)
        if a == "--factory" && input.get(j + 1).is_some_and(|v| j + 1 < end && factory_name(v)) {
            j += 2;
            continue;
        }
        plain[j] = !flaglike(a);
        // a flag wisp doesn't take (`--mdoe plan`): its value isn't the prompt's word, so a flag before it stays wisp's
        // (`fix it --on bee --mdoe plan` folded `--on bee` into the prompt; QA round 39)
        if flaglike(a) && a.starts_with("--") && !a.contains('=') && !ours(a) && input.get(j + 1).is_some_and(|v| !flaglike(v)) {
            j += 1;
        }
        j += 1;
    }
    let Some(mut first) = plain.iter().position(|p| *p) else { return mid };
    // a line refused without its flags is a command typed wrong, and its flags stay wisp's (`wisp shwo --on bee last`,
    // `wisp stop --on bee lst` launched with `--on bee` as prompt words; QA round 48)
    let said: Vec<String> = (0..end).filter(|j| plain[*j]).map(|j| input[j].to_lowercase()).collect();
    let typed: Vec<String> = (0..end).filter(|j| plain[*j]).map(|j| input[j].clone()).collect();
    if crate::words::not_a_task(&typed, Literal::No, &[]).is_some() || crate::words::no_task(&said, Literal::No).is_some() {
        return mid;
    }
    // a command's line keeps its flags (`ls -a --state x`); a prompt that starts with a command word is a prompt
    // (`wisp add a test for the --wait flag` dropped `--wait` and waited; QA round 38), and `reply`/`btw`'s text starts
    // after the task (`reply last explain the --wait option` sent "explain the option")
    let said: Vec<String> = (0..end).filter(|j| plain[*j]).map(|j| input[j].clone()).collect();
    match command_of(&said, Literal::No, home, cwd) {
        Some("reply" | "btw") => match (0..end).filter(|j| plain[*j]).nth(2) {
            Some(text) => first = text,
            None => return mid,
        },
        Some(_) => return mid,
        // a group or a strict command's word keeps its flags (`wisp machines --json get bee` launched "machines --json
        // get bee"); only the words a prompt may start with (`add`, `ship`, `track` …) begin one
        // …unless it's a group whose next word is none of its verbs: its line is a prompt (`wisp share docs about
        // --agent codex usage` ran on codex; QA round 39)
        None if crate::words::known(&input[first]) && !crate::words::PROMPT_WORDS.contains(&input[first].as_str()) => {
            let next = (first + 1..end).find(|j| plain[*j]).map(|j| input[j].as_str());
            // (a plugin's group lists its verbs only at run time: `crew`, `machines`, `settings` keep their flags)
            let listed = !matches!(input[first].as_str(), "crew" | "machines" | "machine" | "settings");
            // a task verb's word that names no task here is a prompt too (`wisp reply to the --agent codex issue` ran on
            // codex; QA round 41)
            let group = crate::words::is_group(&input[first]);
            // (only the groups a prompt may start with: a strict one keeps its flags and refuses the slip, `wisp task
            // --on bee spek last` launched; QA round 49)
            let prompt = listed
                && (!group
                    || crate::words::PROMPT_GROUPS.contains(&input[first].as_str())
                        && next.is_some_and(|w| !crate::words::own_verb(&input[first], w)));
            if !prompt {
                return mid;
            }
        }
        None => {}
    }
    for i in first + 1..end {
        if ours(&input[i]) && plain[i + 1..].iter().any(|p| *p) {
            mid[i] = true;
        }
    }
    mid
}

/// The words without the flags no one takes and a long one's value (`--to file`, `--timout 5`).
fn without_strays(words: &[String], strays: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = words.iter().peekable();
    while let Some(w) = it.next() {
        if strays.contains(w) {
            if w.starts_with("--") && !w.contains('=') {
                it.next_if(|v| !v.starts_with('-'));
            }
            continue;
        }
        out.push(w.clone());
    }
    out
}

pub fn parse(input: &[String], env_port: Option<&str>, home: &Path, cwd: &Path) -> Result<Parsed, UsageError> {
    let mut argv: Vec<String> = Vec::with_capacity(input.len());
    let mut flags = Flags::defaults(env_port);
    let mut words = Vec::new();
    let mut strays = Vec::new();
    let mut literal = Literal::No;
    // --state=review is --state review (it used to become a word, and the filter was dropped); see `spelled`
    let mut literal_from = None;
    // (with `LAST` read as `last`: `reply LAST --queue hi` was taken for a prompt and `--queue` went into the text, cutting
    // into the running turn; QA round 44)
    let spelled_last: Vec<String> =
        input.iter().map(|a| if a.eq_ignore_ascii_case("last") { "last".to_owned() } else { a.clone() }).collect();
    let mid = prompt_flags(&spelled_last, home, cwd);
    let mut kept = std::collections::HashSet::new();
    for (n, a) in input.iter().enumerate() {
        if a == "--" {
            literal_from = Some(n);
            break;
        }
        if mid[n] {
            // as typed: `--worktree=false` between words was rewritten to nothing and lost
            kept.insert(argv.len());
            argv.push(a.clone());
        } else {
            argv.extend(spelled(a));
        }
    }
    // after `--`, the words as typed (`wisp -- "--wait=forever is the bug"` was refused; QA 2026-11-30)
    if let Some(n) = literal_from {
        argv.extend(input[n..].iter().cloned());
    }
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].clone();
        if literal != Literal::No {
            words.push(a);
        } else if a == "--" {
            literal = if words.is_empty() { Literal::Task } else { Literal::Yes };
        } else if (a == "--version" || a == "-v") && words.is_empty() {
            // only before any word: `wisp stop last -v` printed the version and stopped nothing (QA round 26)
            return Ok(Parsed { action: Action::Version, flags, words, literal, command: None, argv, strays: Vec::new() });
        } else if (a == "--help" || a == "-h") && words.is_empty() {
            return Ok(Parsed { action: Action::Help, flags, words, literal, command: None, argv, strays: Vec::new() });
        } else if a == "--help" || a == "-h" {
            // after words: a generated verb's own help (`wisp crew create --help`), else the usage
            flags.help = true;
        } else if kept.contains(&i) {
            // `wisp Why does grep -w fail here`: the prompt's word, not --wait ([`prompt_flags`])
            words.push(a);
        } else {
            let mut next = || {
                i += 1;
                argv.get(i).cloned().ok_or_else(|| UsageError::needs_value(&a))
            };
            // `wisp ls -a` is --all (QA round 15 #6 said "-a needs a value"); `-a` is --agent everywhere else
            if a == "-a" && matches!(words.first().map(String::as_str), Some("ls" | "list")) {
                flags.all = true;
            } else if a == "--factory" {
                // `--factory` alone is `default`: the next word is its name only when it can be one (no spaces, no flag)
                let name = argv.get(i + 1).filter(|v| factory_name(v)).cloned();
                if name.is_some() {
                    i += 1;
                }
                flags.factory = Some(name.unwrap_or_default());
            } else if a == "--compare" && words.first().is_some_and(|w| w == "open") {
                // `open x.wisp-task --compare`: open's action (mine and theirs side by side), no harness list after it;
                // it said "--compare needs a value" (QA round 31). `open` reads it from argv.
            } else if verb_owns(&words, &a) {
                // `wisp crew create --on done`, `wisp machines add --port 22`: the verb's own, read from argv by the
                // verb; the machine to run on or the server's port go first (`wisp --on laptop crew create …`)
                next()?;
            } else if (a == "--on" || a.starts_with("--on=")) && !words.is_empty() && set(&mut flags, &a, &mut next, home, cwd)? {
                flags.on_after_words = true;
            } else if !set(&mut flags, &a, &mut next, home, cwd)? {
                // a short flag no launch takes (`wisp "fix it" -x`) is refused like a long one (audit H)
                if flag_shaped(&a)
                    || short_flag_shaped(&a)
                    || switch_valued(&a)
                    || a.starts_with("--project=")
                    || a == "--version"
                    || a == "-v"
                {
                    strays.push(a.clone());
                }
                words.push(a);
            }
        }
        i += 1;
    }
    // `-C dir` is where `wisp add <folder>` looks
    let at = flags.cwd.clone().unwrap_or_else(|| cwd.to_owned());
    // `LAST` is `last` only for a command's line: a prompt keeps its words (`wisp stop Last the server` launched "stop
    // last the server"; QA round 44)
    if literal == Literal::No {
        let (mut w, mut a) = (words.clone(), argv.clone());
        last_spelled(&mut w, &mut a);
        let counted: Vec<String> = w.iter().filter(|x| !strays.contains(x)).cloned().collect();
        // a command's line, or `<verb> LAST` with no sentence after it (`Show LAST` launched, `notes LAST` printed the
        // usage; QA round 45): a stray's value (`--to file`) is no sentence
        let said = without_strays(&w, &strays);
        if w != words && (command_of(&counted, literal, home, &at).is_some() || !crate::words::last_sentence(&said)) {
            (words, argv) = (w, a);
        }
    }
    // a flag no one takes is counted out: `stop last --bgus` was no longer "stop and task ids", fell to a launch and
    // its hint launched "stop last --bgus" (QA round 40); the command refuses the flag itself
    // Only for the commands that do (`commands::own_flags`): `wisp serve --port 4977 --bogus` started a server that never
    // returned (the CI hang); the others keep the stray in their words and refuse the line as before. A stray's value
    // too: `wait last --timout 5` read as `wait last 5`, a sentence, and launched a hint (QA round 47)
    let checks = words.first().is_some_and(|w| crate::commands::own_flags(w).is_some());
    let counted = if checks { without_strays(&words, &strays) } else { words.clone() };
    // …but one before the command word is no command's: `wisp --verbsoe stop last` ran `stop` with "stop" as its first
    // task and stopped the running one (QA round 42); the launch refuses it ("wisp takes no --verbsoe")
    let before = words.first().is_some_and(|w| strays.contains(w));
    let command = if before { None } else { command_of(&counted, literal, home, &at) };
    Ok(Parsed { action: Action::Run, flags, words, literal, command, argv, strays })
}

#[cfg(test)]
#[path = "args_tests.rs"]
mod tests;
