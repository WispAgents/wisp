//! `runtime.harness@1`: what each CLI plugin (wisp.claude, wisp.codex, …) contributes. The port of v1's
//! adapter shape (server/adapters/index.js), with one change: **a harness does no I/O for a run.**
//!
//! A run is a [`Launch`] (argv, env, stdin: plain data the harness builds from a [`HarnessRun`]) plus a
//! [`RunDriver`] that turns the process's output into [`HarnessEvent`]s. wisp.runtime spawns the launch
//! through wisp-proc's service, frames stdout into lines, feeds the driver, and owns stop, timeouts and
//! the process tree. Switching a harness off frees nothing it could leak.
//!
//! The parser itself is sans-IO ([`HarnessParser`]: lines in, events and stdin writes out; time comes in
//! as `now_ms`), so it is tested with recorded transcripts and no CLI installed. A harness whose parser
//! needs the disk mid-stream (the file as it was before a write: wisp-harness-kit's `IoStep`) wraps it in
//! a [`RunDriver`], which runs those steps in order through [`HarnessSys`]; a pure parser is wrapped by
//! [`pure`]. Anything else that needs I/O (detect, trust, has-session, live limits) also goes through
//! [`HarnessSys`], which the runtime implements over the proc service and tests replace with a fake.
//!
//! Wire compatibility: the JSON of wisp-harness-kit's `HarnessEvent` (v1's `onEvent` shapes) deserializes
//! into this crate's [`HarnessEvent`] unchanged (`HarnessEvent::from_v1`).

pub mod browser;
mod event;
mod info;
mod run;

use std::collections::BTreeMap;

use serde_json::Value;
use wisp_kernel::{BoxFuture, Point, Result};

pub mod sessions;

pub use event::*;
pub use info::*;
pub use run::*;

use crate::model::Mode;

/// The point every harness plugin contributes one `Arc<dyn Harness>` to.
pub const HARNESS: Point<dyn Harness> = Point::new("runtime.harness", 1);

/// Harnesses a plugin has *now*, which may change while wisp runs (ADR-0158): the ACP agents a user added
/// (wisp.acp). A source whose list changed asks `runtime.agents` with `fresh` for the new ones, so the picker and
/// Settings → Agents show them at once.
pub trait HarnessSource: Send + Sync + 'static {
    fn harnesses(&self) -> Vec<std::sync::Arc<dyn Harness>>;
}

/// The point a plugin with a changing set of harnesses contributes its `HarnessSource` to.
pub const HARNESS_SOURCE: Point<dyn HarnessSource> = Point::new("runtime.harnesses", 1);

/// Every harness: the built-in contributions to `runtime.harness@1` first, then each source's in order, an id already
/// taken dropped (a built-in always wins). The one way to list harnesses (ADR-0158).
pub fn harnesses(ctx: &wisp_kernel::Ctx) -> Vec<std::sync::Arc<dyn Harness>> {
    merged(ctx.contributions(&HARNESS), ctx.contributions(&HARNESS_SOURCE).iter().map(|s| s.harnesses()))
}

/// The harness with id `id`, if any (`harnesses`' rule).
pub fn harness(ctx: &wisp_kernel::Ctx, id: &str) -> Option<std::sync::Arc<dyn Harness>> {
    harnesses(ctx).into_iter().find(|h| h.info().id == id)
}

/// `harnesses`' merge, without a `Ctx` (tests, a host seam).
pub fn merged(
    fixed: Vec<std::sync::Arc<dyn Harness>>,
    sources: impl IntoIterator<Item = Vec<std::sync::Arc<dyn Harness>>>,
) -> Vec<std::sync::Arc<dyn Harness>> {
    let mut all = fixed;
    for list in sources {
        for h in list {
            if !all.iter().any(|x| x.info().id == h.info().id) {
                all.push(h);
            }
        }
    }
    all
}

/// [`Harness::project_hooks`]: paths relative to the project's folder (and its checkout's top).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectHooks {
    /// settings files that hold hooks and plugins (`.claude/settings.json`)
    pub settings: Vec<String>,
    /// the file that declares MCP servers (`.mcp.json`)
    pub mcp: Option<String>,
}

// ---------- the I/O a harness may ask for outside a run ----------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExecOut {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExecReq {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: Option<String>,
    pub stdin: Option<Vec<u8>>,
    pub timeout_ms: u64,
}

/// The runtime's I/O for harness plugins (detect, trust, has-session): implemented over wisp-proc, faked
/// in tests. Every call is async, never blocking the runtime.
/// A harness's update route (`Harness::update`): where its latest version is published, and its own updater.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarnessUpdate {
    /// the npm package (`@anthropic-ai/claude-code`): `npm view <it> version` is the latest
    pub package: String,
    /// its own updater's arguments (`["update"]`), run on the binary wisp found
    pub self_update: Option<Vec<String>>,
}

/// A harness's self-contained binary on the npm registry (`Harness::binary_package`): one package per platform
/// whose tarball holds the executable, so wisp can install it without npm.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BinaryPackage {
    /// the platform package (`opencode-darwin-arm64`): `https://registry.npmjs.org/<it>/latest` says its tarball
    pub package: String,
    /// the executable's path inside the tarball (`package/bin/opencode`)
    pub entry: String,
    /// where it goes under wisp's tools folder (`opencode/bin/opencode`, `.exe` on Windows): detect looks there
    pub dest: String,
}

pub trait HarnessSys: Send + Sync {
    fn exec(&self, req: ExecReq) -> BoxFuture<'_, Result<ExecOut>>;
    /// the first `program` on PATH (or the `WISP_<ID>_BIN` override), if any
    fn which(&self, program: &str) -> BoxFuture<'_, Option<String>>;
    fn read_file(&self, path: &str) -> BoxFuture<'_, Option<String>>;
    /// the CLI's own config (trusting a folder): written atomically
    fn write_file(&self, path: &str, contents: String) -> BoxFuture<'_, Result<()>>;
    fn list_dir(&self, path: &str) -> BoxFuture<'_, Vec<String>>;
    /// removes a file the run made (a temporary git index); a missing one is fine. Additive (2026-11-13):
    /// the default leaves it, so a real implementation should override it.
    fn remove_file(&self, path: &str) -> BoxFuture<'_, ()> {
        let _ = path;
        Box::pin(async {})
    }
    /// copies a file (the user's git index, to seed a temporary one) byte for byte from one open file,
    /// keeping its mtime: true when it did. Additive (2026-11-13): the default copies nothing (callers
    /// fall back to a slower way), so a real implementation should override it.
    fn copy_file(&self, from: &str, to: &str) -> BoxFuture<'_, bool> {
        let _ = (from, to);
        Box::pin(async { false })
    }
    fn env(&self, name: &str) -> Option<String>;
    fn home(&self) -> String;
    /// 'darwin' | 'linux' | 'win32' (v1 names)
    fn platform(&self) -> String;
}

// ---------- the trait ----------

/// One per CLI. Only `info`, `detect`, `launch` and `parser` are required; the rest default to "not
/// supported", as v1's optional adapter fields did.
pub trait Harness: Send + Sync + 'static {
    fn info(&self) -> &HarnessInfo;

    fn detect<'a>(&'a self, sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound>;

    /// The model its Default runs in `cwd` (a project that pins one, else this computer's), as its own config names it,
    /// read without a run: "Opus". None: it can't tell, and the chip says Default. Additive (2026-11-18, owner's
    /// delegate: Default names the model it will run).
    fn default_model<'a>(&'a self, _sys: &'a dyn HarnessSys, _cwd: Option<&'a str>) -> BoxFuture<'a, Option<String>> {
        Box::pin(async { None })
    }

    /// Just before a run's [`Harness::launch`]: looks again at what the launch depends on, for a CLI that another program
    /// can swap after the last detect. Its probes are the detect's (kept while the program's file is the same one), so
    /// it costs nothing on most runs. Additive (2026-12-24).
    fn before_launch<'a>(&'a self, _sys: &'a dyn HarnessSys, _run: &'a HarnessRun) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    /// What to spawn for this run. Refuse (`invalid`) a run it can't do (a fork without `info().fork`).
    fn launch(&self, run: &HarnessRun) -> Result<Launch>;

    /// A fresh driver for this run (`pure(parser)` for a parser with no disk steps).
    fn driver(&self, run: &HarnessRun) -> Box<dyn RunDriver>;

    /// ADR-0183: the bytes that start `next` on the process `live` launched (with `keep_running`) and that is still up
    /// after its last turn, or None when it can't run it there (a new process spawns, as without). Start from
    /// [`same_process`]. Default None: the harness's process ends with its turn. Additive (2026-12-06).
    fn next_turn(&self, _live: &HarnessRun, _next: &HarnessRun) -> Option<Vec<u8>> {
        None
    }

    /// ADR-0183: the bytes that interrupt the running turn of a process launched with `keep_running` in place (it ends
    /// the turn with a result and stays for the next one), or None: an interrupt stops the process, as without.
    /// Additive (2026-12-06).
    fn interrupt(&self, _live: &HarnessRun) -> Option<Vec<u8>> {
        None
    }

    /// ADR-0217: the turn running on the process `live` launched (with `join`) can take a follow-up while it works:
    /// its driver answers [`ParserInput::Join`] with what hands it over, and the CLI echoes what it took as
    /// [`HarnessEvent::UserMessage`] (the runtime waits for that echo before it ends the turn). Default false: a
    /// follow-up interrupts or queues, as without. Additive (2026-12-13).
    fn joins(&self, _live: &HarnessRun) -> bool {
        false
    }

    /// ADR-0208: a run that says what this run's first request carries and spends nothing (Claude's `/context`), started
    /// beside the task's first turn when `runtime.contextPeek` is on. None: the harness has none, and the turn's context is
    /// what wisp and the run's own events say. Additive (2026-12-11).
    fn context_probe(&self, _run: &HarnessRun) -> Option<Launch> {
        None
    }
    /// ADR-0208: the context (`wisp_runtime_core::context`'s shape) from what `context_probe` printed.
    fn context_of(&self, _stdout: &str) -> Option<Value> {
        None
    }
    /// ADR-0208: the instruction files the CLI reads from its folder up to the repo's root (`AGENTS.md`), which the
    /// turn's context lists with their size. Additive (2026-12-11).
    fn instruction_files(&self) -> &'static [&'static str] {
        &["AGENTS.md"]
    }
    /// The program a run starts (what detect found, else the CLI's name): what wisp.accounts' harness
    /// watch pins. None: the harness has no program of its own. Additive (2026-11-08).
    fn program(&self) -> Option<String> {
        None
    }
    /// Whose model it runs when given none (`anthropic`, `openai`); None when it runs anything (the refusal card
    /// only offers another vendor's model). Additive (2026-11-11).
    fn vendor(&self) -> Option<&str> {
        None
    }
    /// The files in a project from which the CLI runs commands of its own (hooks, plugins, MCP servers), so a
    /// repo's must be trusted before a run there (wisp.worktrees' project trust). None: it reads none. Additive
    /// (2026-11-10).
    fn project_hooks(&self) -> Option<ProjectHooks> {
        None
    }
    /// Folders of skills the CLI loads by itself for a run in `cwd`: `(path, label)`, label as shown
    /// (`~/.claude/skills`). The setup record lists them by name and hash (ADR-0029). Additive (2026-11-10).
    fn skill_dirs(&self, _cwd: &str) -> Vec<(std::path::PathBuf, String)> {
        Vec::new()
    }
    /// How to get it on that OS, sent while it isn't found.
    fn setup(&self, _platform: &str) -> Option<SetupTip> {
        None
    }
    /// What the CLI really runs instead of that model in that mode, where it's known to.
    fn model_override(&self, _model: &str, _mode: Mode) -> Option<ModelOverride> {
        None
    }
    /// What a live approval is about (with `info().approve_tool`).
    fn permission(&self, _tool: &str, _input: &Value, _cwd: &str) -> Option<PermissionAsk> {
        None
    }
    /// The file a live approval's tool call writes and how, when it is one of the harness's file-writing tools (a side
    /// discussion's write to a file its main task changed becomes a proposal there). None: it writes no file. Additive
    /// (2026-11-25).
    fn file_write(&self, _tool: &str, _input: &Value) -> Option<FileWrite> {
        None
    }
    /// argv to continue the conversation interactively (Take over, terminal sessions).
    fn resume_command(&self, _o: &ResumeOptions) -> Option<ResumeCommand> {
        None
    }
    /// Record `dir` as trusted in the CLI's own config, for one whose trust question no flag skips.
    fn trust<'a>(&'a self, _sys: &'a dyn HarnessSys, _dir: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    /// Whether the CLI kept conversation `id`; None: it can't tell.
    fn has_session<'a>(&'a self, _sys: &'a dyn HarnessSys, _id: &'a str, _cwd: &'a str) -> BoxFuture<'a, Option<bool>> {
        Box::pin(async { None })
    }
    /// The newest conversation the CLI kept for this folder (bring-in).
    fn latest_session<'a>(&'a self, _sys: &'a dyn HarnessSys, _cwd: &'a str) -> BoxFuture<'a, Option<String>> {
        Box::pin(async { None })
    }
    /// A read of the account's usage windows that spends nothing.
    fn live_limits<'a>(&'a self, _sys: &'a dyn HarnessSys, _env: &'a BTreeMap<String, String>) -> BoxFuture<'a, Option<Value>> {
        Box::pin(async { None })
    }
    fn login(&self) -> Option<&HarnessLogin> {
        None
    }
    /// From what `login().status` printed: Some(true|false), or None when the answer isn't one we know.
    fn signed_in(&self, _out: &str, _code: Option<i32>) -> Option<bool> {
        None
    }
    /// Runs work without this CLI's own login, as its settings say (codex on another provider): it is never shown signed
    /// out. Additive (2026-12-24).
    fn login_optional<'a>(&'a self, _sys: &'a dyn HarnessSys) -> BoxFuture<'a, bool> {
        Box::pin(async { false })
    }
    /// What a run says when it is signed out (from real runs on an empty HOME).
    fn auth_failed(&self, _text: &str) -> bool {
        false
    }
    /// Who a login is, from what `status` printed: (email, plan).
    fn who_is(&self, _status_out: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
    fn accounts(&self) -> Option<&HarnessAccounts> {
        None
    }
    fn keys(&self) -> Option<&HarnessKeys> {
        None
    }
    /// The npm package wisp can install it from into its own tools folder (opencode). Additive
    /// (2026-11-08).
    fn npm_package(&self) -> Option<String> {
        None
    }
    /// Its self-contained binary for `os`/`arch` (Node's names: darwin | win32 | linux, arm64 | x64), which wisp
    /// downloads from the npm registry and unpacks into its tools folder when npm isn't there, so a computer without
    /// Node still gets a first task (opencode). Additive (2026-11-25).
    fn binary_package(&self, _os: &str, _arch: &str) -> Option<BinaryPackage> {
        None
    }
    /// How to keep it up to date (TRY-17): the npm package its latest version is read from, and its own updater's
    /// arguments when it has one (`claude update`). Default: the package wisp installs it from. Additive (2026-11-17).
    fn update(&self) -> Option<HarnessUpdate> {
        self.npm_package().map(|package| HarnessUpdate { package, self_update: None })
    }
    /// Signs out where the CLI has no sign-out command (agy keeps its login in the keychain or a
    /// file). None: use `login().logout`. Additive (2026-11-08).
    fn sign_out<'a>(&'a self, _sys: &'a dyn HarnessSys) -> Option<BoxFuture<'a, Result<()>>> {
        None
    }
    fn folders(&self, _q: &FolderQuery) -> Option<HarnessFolders> {
        None
    }
}

impl std::fmt::Debug for dyn Harness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Harness").field("id", &self.info().id).finish_non_exhaustive()
    }
}

/// Feeds a whole recorded transcript through a pure parser (line `i` at `now_ms = i`): what parser
/// goldens and parity tests call.
pub fn replay(parser: &mut dyn HarnessParser, stdout: &str, exit: &Exit) -> ParserOutput {
    let mut out = ParserOutput::default();
    let mut n = 0;
    for line in stdout.lines() {
        parser.on(ParserInput::Stdout(line), n, &mut out);
        n += 1;
    }
    parser.on(ParserInput::Exit(exit), n, &mut out);
    out
}
