//! wisp.claude: Claude Code as a module of wisp.runtime (`runtime.harness@1`).
//!
//! What it contributes: the CLI's description (models, efforts, flags), `detect` (`WISP_CLAUDE_BIN`,
//! else `claude` on PATH, else the native installer's or the desktop app's copy (`find.rs`), then `--version`), the launch (`launch.rs`, v1 adapters/claude.js `run()`)
//! and a driver over `wisp-claude-core`'s stream-json parser. Everything that touches the system goes
//! through the runtime's `HarnessSys`.

pub mod sessions;

mod default_model;
mod driver;
mod find;
mod launch;

use std::sync::{Arc, Mutex};

use wisp_claude_core::{ClaudeOptions, ClaudeParser};
use wisp_harness_kit::Re;
use wisp_harness_kit::RunPaths;
use wisp_kernel::{BoxFuture, Manifest, Plugin, Result, Setup};
use wisp_runtime_api::harness::browser::Browser;
use wisp_runtime_api::harness::{
    ExecReq, FileChangeOf, FileWrite, HarnessAccounts, HarnessFound, HarnessInfo, HarnessLogin, HarnessModel, HarnessRun, HarnessSys,
    Launch, PermissionAsk, RunDriver, SetupTip, TextEdit,
};
use wisp_runtime_api::{HARNESS, Harness};

pub use launch::{DEFAULT_BIN, launch};

fn model(id: &str, label: &str, hint: &str) -> HarnessModel {
    HarnessModel { id: id.into(), label: label.into(), hint: Some(hint.into()), efforts: None, resolves: None }
}

/// v1 adapters/claude.js's static fields.
pub fn info() -> HarnessInfo {
    HarnessInfo {
        id: "claude".into(),
        name: "Claude Code".into(),
        models: vec![
            model("", "Default", "Whatever Claude Code is set to"),
            // Claude Code 2.1.321 takes `--model fable` (Fable 5.2, claude-fable-5-2)
            model("fable", "Fable", "Newest and most capable"),
            model("opus", "Opus", "Most capable, for hard problems"),
            model("sonnet", "Sonnet", "Fast and smart, everyday work"),
            model("haiku", "Haiku", "Fastest, for quick tasks"),
        ],
        efforts: ["low", "medium", "high", "xhigh", "max"].map(str::to_owned).to_vec(),
        ask_tool: Some("mcp__wisp__ask_user".into()),
        approve_tool: Some(launch::APPROVE_TOOL.into()),
        side_gate: true,
        fork: true,
        reports_cli: true,
        session_ids: true,
        system_prompt_flag: true,
        // Try it two ways: CLAUDE_CODE_SUBAGENT_MODEL and --disable-slash-commands (launch.rs)
        variants: [wisp_runtime_api::commands::SUBAGENT_MODEL, wisp_runtime_api::commands::SKILLS].map(str::to_owned).to_vec(),
        // Claude in Chrome: `--chrome` (launch.rs), the user's own Chrome with their sign-ins
        own_chrome: true,
    }
}

/// Claude in Chrome "enabled by default" (`/chrome` in Claude Code: `claudeInChromeDefaultEnabled` in the account's
/// `.claude.json`), what a run follows when `runtime.browser` is unset (v1 claude.js `chromeEnabled`);
/// `WISP_CLAUDE_CHROME=1/0` overrides it. A small read once per run, as v1's.
fn chrome_default(env: &dyn Fn(&str) -> Option<String>) -> bool {
    if let Some(v) = env("WISP_CLAUDE_CHROME").filter(|v| !v.is_empty()) {
        return v != "0";
    }
    let file = match env("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        Some(d) => std::path::PathBuf::from(d).join(".claude.json"),
        None => match env("HOME").or_else(|| env("USERPROFILE")) {
            Some(h) => std::path::PathBuf::from(h).join(".claude.json"),
            None => return false,
        },
    };
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|j| j["claudeInChromeDefaultEnabled"] == serde_json::Value::Bool(true))
}

/// Whether Claude Code can sandbox a Plan run's shell here (ADR-0135): Seatbelt is built into macOS; on Linux it needs
/// bubblewrap and socat on PATH; elsewhere (Windows) there's none, and Plan stays Claude Code's own plan mode.
fn sandbox_available(os: &str, on_path: &dyn Fn(&str) -> bool) -> bool {
    match os {
        "macos" => true,
        "linux" => on_path("bwrap") && on_path("socat"),
        _ => false,
    }
}

/// [`sandbox_available`] on this machine, on the PATH `spawn` starts programs from (the desktop app's, ADR-0057), at
/// each Plan launch: installing bubblewrap takes effect without a restart.
fn sandbox_here() -> bool {
    let path = wisp_proc::search_path().unwrap_or_default();
    let on_path = |p: &str| std::env::split_paths(&path).any(|d| d.join(p).is_file());
    sandbox_available(std::env::consts::OS, &on_path)
}

/// What a run says when it is signed out (v1 agent-login.js LOGINS.claude.authFailed).
static AUTH_FAILED: Re = Re::new(
    r"(?im)^(?:Not logged in|Login expired|OAuth token revoked|Login reached its time limit|Authentication required|Failed to authenticate)\b|please run /login|run /login to (?:sign in|re-?authenticate)|oauth (?:access )?token has (?:expired|been revoked)|authentication_error|authentication_failed",
);
static LOGGED_IN: Re = Re::new(r#""loggedIn":\s*(true|false)"#);

/// Signing in from wisp (v1 agent-login.js LOGINS.claude).
pub fn login() -> HarnessLogin {
    let v = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    HarnessLogin {
        bin: DEFAULT_BIN.into(),
        bin_env: "WISP_CLAUDE_BIN".into(),
        args: v(&["auth", "login", "--claudeai"]),
        logout: v(&["auth", "logout"]),
        status: v(&["auth", "status"]),
        keys: v(&[
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
        ]),
        ..HarnessLogin::default()
    }
}

/// Several accounts: each is a `CLAUDE_CONFIG_DIR` (v1 accounts.js `HOMES.claude`).
pub fn accounts() -> HarnessAccounts {
    HarnessAccounts {
        env: "CLAUDE_CONFIG_DIR".into(),
        home_dir: ".claude".into(),
        own: [".credentials.json", ".claude.json", ".claude.json.lock", "backups", "statsig", "session-env", "shell-snapshots"]
            .map(str::to_owned)
            .to_vec(),
        resumes: true,
        extra: "https://support.claude.com/en/articles/11145838".into(),
        label: "Claude".into(),
    }
}

/// The harness. `bin`: what the last detect found, used when a run names none.
#[derive(Debug)]
pub struct ClaudeHarness {
    info: HarnessInfo,
    bin: Mutex<Option<String>>,
    login: HarnessLogin,
    accounts: HarnessAccounts,
    /// what Default runs on this computer's plan, when no config names it (QA r6 desktop #4)
    plan: default_model::Plan,
}

impl Default for ClaudeHarness {
    fn default() -> Self {
        Self { info: info(), bin: Mutex::new(None), login: login(), accounts: accounts(), plan: default_model::Plan::default() }
    }
}

impl ClaudeHarness {
    fn found_bin(&self) -> Option<String> {
        self.bin.lock().ok().and_then(|b| b.clone())
    }
}

impl Harness for ClaudeHarness {
    fn info(&self) -> &HarnessInfo {
        &self.info
    }
    /// v1 harness-disk.js: `~/.claude` (or `CLAUDE_CONFIG_DIR`), Cowork's VM, the temp folder per user; Claude's
    /// desktop Crashpad; its `claude-<hex>-cwd` files in the temp folders.
    fn folders(&self, q: &wisp_runtime_api::harness::FolderQuery) -> Option<wisp_runtime_api::harness::HarnessFolders> {
        let mut parts = vec![wisp_runtime_api::harness::FolderPart::new(
            "Claude Code",
            q.var("CLAUDE_CONFIG_DIR").map_or_else(|| q.home(&[".claude"]), str::to_owned),
        )];
        parts.extend(q.app_support(&["Claude", "vm_bundles"]).map(|p| wisp_runtime_api::harness::FolderPart::new("Cowork’s VM", p)));
        if let Some(uid) = q.uid {
            parts.extend(
                q.tmps.iter().map(|d| wisp_runtime_api::harness::FolderPart::new("Temp files", q.join(d, &[&format!("claude-{uid}")]))),
            );
        }
        Some(wisp_runtime_api::harness::HarnessFolders {
            parts,
            crash: q.app_support(&["Claude", "Crashpad"]).into_iter().collect(),
            cwd: q.tmps.clone(),
            how: "Claude Code deletes chats older than cleanupPeriodDays (30 by default) in ~/.claude/settings.json: set it lower to keep less. Cowork’s VM comes back when Cowork next runs.".into(),
        })
    }
    fn vendor(&self) -> Option<&str> {
        Some("anthropic")
    }
    /// Its latest version is the npm package's; it updates itself (`claude update`), native install or npm (TRY-17).
    fn update(&self) -> Option<wisp_runtime_api::harness::HarnessUpdate> {
        Some(wisp_runtime_api::harness::HarnessUpdate {
            package: "@anthropic-ai/claude-code".into(),
            self_update: Some(vec!["update".into()]),
        })
    }
    /// Claude Code runs a project's hooks and plugins from its settings files, and its MCP servers from `.mcp.json`.
    fn project_hooks(&self) -> Option<wisp_runtime_api::harness::ProjectHooks> {
        Some(wisp_runtime_api::harness::ProjectHooks {
            settings: vec![".claude/settings.json".into(), ".claude/settings.local.json".into()],
            mcp: Some(".mcp.json".into()),
        })
    }
    /// Claude Code loads `~/.claude/skills` (or `$CLAUDE_CONFIG_DIR/skills`) and the project's `.claude/skills`.
    fn skill_dirs(&self, cwd: &str) -> Vec<(std::path::PathBuf, String)> {
        let mut dirs = vec![(sessions::store().join("skills"), "~/.claude/skills".into())];
        // a run with no folder has no project skills: `Path::new("")` would list the server's own
        if let Ok(dir) = wisp_runtime_api::paths::Folder::of(cwd) {
            dirs.push((dir.path().join(".claude/skills"), ".claude/skills".into()));
        }
        dirs
    }

    fn detect<'a>(&'a self, sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async move {
            let version_of = async |bin: &str| {
                let req = ExecReq { program: bin.to_owned(), args: vec!["--version".into()], timeout_ms: 10_000, ..ExecReq::default() };
                match sys.exec(req).await {
                    Ok(o) if o.code == Some(0) => Some(o.stdout.split_whitespace().next().map(str::to_owned)),
                    _ => None,
                }
            };
            let named = match sys.env("WISP_CLAUDE_BIN") {
                Some(b) if !b.is_empty() => Some(b),
                _ => sys.which(DEFAULT_BIN).await,
            };
            // on PATH (or named): it's the one, even when --version says nothing; else the first fallback that runs
            let found = if let Some(b) = named {
                let v = version_of(&b).await.flatten();
                Some((b, v))
            } else {
                let mut hit = None;
                for b in find::fallback_bins(sys).await {
                    if let Some(v) = version_of(&b).await {
                        hit = Some((b, v));
                        break;
                    }
                }
                hit
            };
            let Some((bin, version)) = found else {
                return HarnessFound { available: false, error: Some("Claude Code isn't installed".into()), ..HarnessFound::default() };
            };
            if let Ok(mut b) = self.bin.lock() {
                *b = Some(bin.clone());
            }
            // Default with the model its own config names (UX 2026-11-18 #9). The plan's model needs `claude auth status`,
            // a process: never at detect (every start, and a fake CLI recorded it as a run), only when the chip asks
            // (`default_model`, cached)
            self.plan.forget();
            let resolves = default_model::resolved(sys, None).await;
            let models = resolves.map(|r| {
                let mut all = self.info().models.clone();
                if let Some(d) = all.iter_mut().find(|m| m.id.is_empty()) {
                    d.resolves = Some(r);
                }
                all
            });
            HarnessFound { available: true, version, bin: Some(bin), models, ..HarnessFound::default() }
        })
    }

    /// What Default runs in `cwd`: the project's Claude Code settings, else this computer's, else its plan's
    /// (`default_model.rs`).
    fn default_model<'a>(&'a self, sys: &'a dyn HarnessSys, cwd: Option<&'a str>) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            let bin = self.program().unwrap_or_else(|| DEFAULT_BIN.to_owned());
            self.plan.or_config(sys, &bin, cwd).await
        })
    }

    /// v1 claude.js `resumeCommand`: the conversation resumed (`--resume`), or a new one named by wisp
    /// (`--session-id`), in the task's mode, told it's in wisp, on the prompt (after `--`, so it's never a flag).
    fn resume_command(&self, o: &wisp_runtime_api::harness::ResumeOptions) -> Option<wisp_runtime_api::harness::ResumeCommand> {
        let mut argv = vec![self.program().unwrap_or_else(|| DEFAULT_BIN.to_owned())];
        let pair = |argv: &mut Vec<String>, k: &str, v: &str| argv.extend([k.to_owned(), v.to_owned()]);
        match (o.resume_id.as_deref().filter(|r| !r.is_empty()), o.session_id.as_deref().filter(|s| !s.is_empty())) {
            (Some(r), _) => pair(&mut argv, "--resume", r),
            (None, Some(s)) => pair(&mut argv, "--session-id", s),
            (None, None) => {}
        }
        if !o.model.is_empty() {
            pair(&mut argv, "--model", &o.model);
        }
        if !o.effort.is_empty() {
            pair(&mut argv, "--effort", &o.effort);
        }
        if let Some(m) = o.mode {
            pair(&mut argv, "--permission-mode", launch::permission_mode(m));
        }
        if let Some(p) = o.system_prompt.as_deref().filter(|p| !p.is_empty()) {
            pair(&mut argv, "--append-system-prompt", p);
        }
        for d in &o.dirs {
            pair(&mut argv, "--add-dir", d);
        }
        if let Some(p) = o.prompt.as_deref().filter(|p| !p.is_empty()) {
            pair(&mut argv, "--", p);
        }
        Some(wisp_runtime_api::harness::ResumeCommand { argv, types_prompt: false })
    }

    fn program(&self) -> Option<String> {
        Some(
            self.found_bin()
                .or_else(|| std::env::var("WISP_CLAUDE_BIN").ok().filter(|b| !b.is_empty()))
                .unwrap_or_else(|| DEFAULT_BIN.to_owned()),
        )
    }

    fn launch(&self, run: &HarnessRun) -> Result<Launch> {
        let bin = run
            .bin
            .clone()
            .or_else(|| self.found_bin())
            .or_else(|| std::env::var("WISP_CLAUDE_BIN").ok().filter(|b| !b.is_empty()))
            .unwrap_or_else(|| DEFAULT_BIN.to_owned());
        let mut run = HarnessRun {
            plan_sandbox: run.plan_commands && run.mode == wisp_runtime_api::model::Mode::Plan && sandbox_here(),
            ..run.clone()
        };
        // `runtime.browser` unset: the user's own `/chrome` choice, as in v1 (ADR-0128)
        if run.browser == Browser::Default && chrome_default(&|k| run.account_env.get(k).cloned().or_else(|| std::env::var(k).ok())) {
            run.browser = Browser::Chrome;
        }
        Ok(launch(&run, &bin))
    }

    /// ADR-0208: `claude -p /context` with the run's own flags (its MCP config, settings, mode, model, folders), so it
    /// counts what this run's first request carries. The CLI answers it itself: no model call, nothing spent. Nothing
    /// is kept (`--no-session-persistence`), and nothing is resumed. With skills off or a lean run the CLI has no
    /// `/context` (`--disable-slash-commands`): none.
    fn context_probe(&self, run: &HarnessRun) -> Option<Launch> {
        if run.lean || run.skills == "off" {
            return None;
        }
        let probe = HarnessRun {
            prompt: "/context".into(),
            attachments: Vec::new(),
            resume_id: None,
            resume_at: None,
            fork: false,
            fork_keep: false,
            keep_running: false,
            ..run.clone()
        };
        let mut l = self.launch(&probe).ok()?;
        if !l.args.iter().any(|a| a == "--no-session-persistence") {
            l.args.push("--no-session-persistence".into());
        }
        Some(l)
    }

    fn context_of(&self, stdout: &str) -> Option<serde_json::Value> {
        wisp_claude_core::context::from_probe(stdout)
    }

    fn instruction_files(&self) -> &'static [&'static str] {
        &["CLAUDE.md", "CLAUDE.local.md"]
    }

    fn driver(&self, run: &HarnessRun) -> Box<dyn RunDriver> {
        let paths = RunPaths::same(run.cwd.clone());
        let parser = ClaudeParser::new(ClaudeOptions { paths: paths.clone(), prior: run.prior.clone(), unknown_prior: run.unknown_prior });
        driver::KitDriver::boxed(parser, paths, false)
    }

    fn next_turn(&self, live: &HarnessRun, next: &HarnessRun) -> Option<Vec<u8>> {
        launch::next_turn(live, next)
    }

    fn interrupt(&self, live: &HarnessRun) -> Option<Vec<u8>> {
        live.keep_running.then(launch::interrupt_line)
    }

    fn joins(&self, live: &HarnessRun) -> bool {
        live.join
    }

    /// A live approval in words (v1 claude.js `permission`): `detail` is the exact command or file,
    /// so "Always allow in this task" covers only the same action (v1 runner.js `sameAction`).
    fn permission(&self, tool: &str, input: &serde_json::Value, cwd: &str) -> Option<PermissionAsk> {
        let paths = RunPaths::same(cwd);
        let why = (tool == "Bash").then(|| input["description"].as_str().unwrap_or("").to_owned()).filter(|w| !w.is_empty());
        Some(PermissionAsk {
            tool: tool.to_owned(),
            action: wisp_claude_core::describe::action_of(tool, input, &paths),
            detail: wisp_claude_core::describe::detail_of(tool, input, &paths),
            why,
        })
    }

    /// Claude Code's file-writing tools (`launch::EDIT_TOOLS`), as the file and the change they make: what a side
    /// discussion's gate turns into a proposal on its main task when that task changed the file.
    fn file_write(&self, tool: &str, input: &serde_json::Value) -> Option<FileWrite> {
        file_write(tool, input)
    }

    fn login(&self) -> Option<&HarnessLogin> {
        Some(&self.login)
    }

    fn signed_in(&self, out: &str, _code: Option<i32>) -> Option<bool> {
        LOGGED_IN.group(out, 1).map(|v| v == "true")
    }

    fn auth_failed(&self, text: &str) -> bool {
        text.len() <= 1200 && AUTH_FAILED.is_match(text)
    }

    /// `claude auth status` is JSON: its email and plan.
    fn who_is(&self, out: &str) -> Option<(Option<String>, Option<String>)> {
        let j: serde_json::Value = serde_json::from_str(&out[out.find('{')?..]).ok()?;
        let plan = j["subscriptionType"].as_str().filter(|p| !p.is_empty()).map(|p| {
            let mut c = p.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        });
        Some((j["email"].as_str().map(str::to_owned), plan))
    }

    fn accounts(&self) -> Option<&HarnessAccounts> {
        Some(&self.accounts)
    }

    fn setup(&self, platform: &str) -> Option<SetupTip> {
        Some(SetupTip {
            tip: if platform == "linux" { "Install Claude Code, then run claude once to sign in" } else { "Install Claude Code and run claude once to sign in. Or open the Claude app’s Code tab once: wisp uses the copy it downloads" }.into(),
            command: Some(if platform == "win32" { "irm https://claude.ai/install.ps1 | iex" } else { "curl -fsSL https://claude.ai/install.sh | bash" }.into()),
            url: Some("https://claude.com/claude-code".into()),
        })
    }
}

#[derive(Debug, Default)]
pub struct ClaudePlugin;

impl Plugin for ClaudePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let h: Arc<dyn Harness> = Arc::new(ClaudeHarness::default());
        s.contribute(&HARNESS, h);
        let sessions: Arc<dyn wisp_runtime_api::harness::sessions::HarnessSessions> = Arc::new(crate::sessions::ClaudeSessions);
        s.contribute(&wisp_runtime_api::harness::sessions::SESSIONS, sessions);
        Ok(())
    }
}

/// `Harness::file_write` for Claude Code's tool inputs (`file_path`, `old_string`/`new_string`, `edits`, `content`).
fn file_write(tool: &str, input: &serde_json::Value) -> Option<FileWrite> {
    let s = |v: &serde_json::Value, k: &str| v.get(k).and_then(serde_json::Value::as_str).map(str::to_owned);
    let edit = |v: &serde_json::Value| {
        Some(TextEdit {
            old: s(v, "old_string")?,
            new: s(v, "new_string")?,
            all: v.get("replace_all").and_then(serde_json::Value::as_bool).unwrap_or(false),
        })
    };
    let (path, change) = match tool {
        "Write" => (s(input, "file_path")?, FileChangeOf::Whole { text: s(input, "content")? }),
        "Edit" => (s(input, "file_path")?, FileChangeOf::Edits { edits: vec![edit(input)?] }),
        "MultiEdit" => {
            let edits: Option<Vec<TextEdit>> = input.get("edits")?.as_array()?.iter().map(edit).collect();
            (s(input, "file_path")?, FileChangeOf::Edits { edits: edits? })
        }
        "NotebookEdit" => (s(input, "notebook_path")?, FileChangeOf::Opaque),
        _ => return None,
    };
    Some(FileWrite { path, change })
}

#[cfg(test)]
mod tests {
    use wisp_runtime_api::Harness;
    use wisp_runtime_api::harness::{HarnessRun, Stdin};

    /// ADR-0208: the probe is the run's own launch with `/context` for a prompt, resuming nothing and keeping nothing;
    /// with skills off the CLI has no `/context`, so there is none.
    #[test]
    fn the_context_probe_is_the_runs_launch_asking_context() {
        let h = super::ClaudeHarness::default();
        let run = HarnessRun {
            prompt: "fix it".into(),
            cwd: "/r".into(),
            resume_id: Some("c1".into()),
            keep_running: true,
            bin: Some("claude".into()),
            ..HarnessRun::default()
        };
        let Some(l) = h.context_probe(&run) else { panic!("a probe") };
        assert_eq!(l.stdin, Stdin::Bytes(b"/context".to_vec()));
        assert!(!l.args.iter().any(|a| a == "--resume" || a == "--input-format"), "{:?}", l.args);
        assert!(l.args.iter().any(|a| a == "--no-session-persistence"));
        assert!(h.context_probe(&HarnessRun { skills: "off".into(), ..run.clone() }).is_none());
        assert!(h.context_probe(&HarnessRun { lean: true, ..run }).is_none());
    }

    /// ADR-0135: a Plan run's shell is sandboxed on macOS, on Linux only with bubblewrap and socat, never on Windows.
    #[test]
    fn the_plan_sandbox_follows_the_platform() {
        assert!(super::sandbox_available("macos", &|_| false));
        assert!(super::sandbox_available("linux", &|_| true));
        assert!(!super::sandbox_available("linux", &|p| p == "bwrap"), "socat too");
        assert!(!super::sandbox_available("linux", &|_| false));
        assert!(!super::sandbox_available("windows", &|_| true));
    }

    /// v1 test/adapters.test.js "passes --chrome when Claude in Chrome is enabled by default": unset, a run follows the
    /// account's `/chrome` choice, and `WISP_CLAUDE_CHROME` wins over it.
    #[test]
    fn an_unset_browser_follows_the_accounts_chrome_choice() {
        let dir = std::env::temp_dir().join(format!("wisp-claude-chrome-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap_or_default();
        let at = dir.display().to_string();
        let env = |over: Option<&'static str>| {
            let at = at.clone();
            move |k: &str| match k {
                "CLAUDE_CONFIG_DIR" => Some(at.clone()),
                "WISP_CLAUDE_CHROME" => over.map(str::to_owned),
                _ => None,
            }
        };
        assert!(!super::chrome_default(&env(None)), "no config: off");
        std::fs::write(dir.join(".claude.json"), r#"{"claudeInChromeDefaultEnabled":true}"#).unwrap_or_default();
        assert!(super::chrome_default(&env(None)), "follows the /chrome default");
        assert!(!super::chrome_default(&env(Some("0"))), "the env override wins");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resume_command_is_v1s() {
        use wisp_runtime_api::harness::ResumeOptions;
        let h = ClaudeHarness::default();
        let o = ResumeOptions {
            session_id: Some("u-1".into()),
            model: "opus".into(),
            mode: Some(wisp_runtime_api::model::Mode::Edits),
            system_prompt: Some("SYS".into()),
            dirs: vec!["/d".into()],
            prompt: Some("-x fix".into()),
            ..ResumeOptions::default()
        };
        let argv = h.resume_command(&o).map(|c| c.argv).unwrap_or_default();
        assert_eq!(
            argv[1..],
            [
                "--session-id",
                "u-1",
                "--model",
                "opus",
                "--permission-mode",
                "acceptEdits",
                "--append-system-prompt",
                "SYS",
                "--add-dir",
                "/d",
                "--",
                "-x fix"
            ]
        );
        let r = h
            .resume_command(&ResumeOptions { resume_id: Some("u-1".into()), session_id: Some("u-2".into()), ..ResumeOptions::default() })
            .map(|c| c.argv)
            .unwrap_or_default();
        assert_eq!(r[1..], ["--resume", "u-1"], "resumed, never named again");
    }

    use super::*;

    #[test]
    fn manifest_is_valid() {
        let m = ClaudePlugin.manifest();
        assert_eq!(m.id, "wisp.claude");
    }

    #[test]
    fn claude_catalogue_lists_fable() {
        let ids: Vec<String> = info().models.iter().map(|m| m.id.clone()).collect();
        assert_eq!(ids[..2], [String::new(), "fable".to_owned()], "Fable first after Default");
        let f = &info().models[1];
        assert_eq!((f.label.as_str(), f.hint.as_deref()), ("Fable", Some("Newest and most capable")));
    }

    #[test]
    fn info_is_v1s() {
        let i = info();
        assert_eq!((i.id.as_str(), i.models.len(), i.efforts.len()), ("claude", 5, 5));
        assert!(i.fork && i.reports_cli && i.system_prompt_flag);
    }

    #[test]
    fn a_permission_names_the_exact_command() {
        // verify round 4: Always on `npm publish` must not cover `rm -rf build`
        let h = ClaudeHarness::default();
        let p = h.permission("Bash", &serde_json::json!({ "command": "npm publish", "description": "Publish" }), "/w").expect("an ask");
        let q = h.permission("Bash", &serde_json::json!({ "command": "rm -rf build" }), "/w").expect("an ask");
        assert_eq!((p.detail.as_str(), p.action.as_str(), p.why.as_deref()), ("npm publish", "run `npm publish`", Some("Publish")));
        assert_ne!((p.tool.as_str(), p.detail.as_str()), (q.tool.as_str(), q.detail.as_str()));
        assert_eq!(h.permission("Write", &serde_json::json!({ "file_path": "/w/a.js" }), "/w").map(|x| x.detail).as_deref(), Some("a.js"));
    }

    /// Audit user-side-edits-for-approval: each of Claude Code's file-writing tools reads as its file and its change;
    /// anything else writes no file.
    #[test]
    fn its_file_writing_tools_name_the_file_and_the_change() {
        let h = ClaudeHarness::default();
        let w = h.file_write("Write", &serde_json::json!({ "file_path": "/w/a.js", "content": "x" })).expect("a write");
        assert_eq!((w.path.as_str(), w.change), ("/w/a.js", FileChangeOf::Whole { text: "x".into() }));
        let e =
            h.file_write("Edit", &serde_json::json!({ "file_path": "/w/a.js", "old_string": "a", "new_string": "b", "replace_all": true }));
        assert_eq!(
            e.expect("an edit").change,
            FileChangeOf::Edits { edits: vec![TextEdit { old: "a".into(), new: "b".into(), all: true }] }
        );
        let edits = serde_json::json!({ "file_path": "/w/a.js", "edits": [{ "old_string": "a", "new_string": "b" }, { "old_string": "c", "new_string": "d" }] });
        assert!(matches!(h.file_write("MultiEdit", &edits).expect("edits").change, FileChangeOf::Edits { edits } if edits.len() == 2));
        let nb = h.file_write("NotebookEdit", &serde_json::json!({ "notebook_path": "/w/n.ipynb" }));
        assert_eq!(nb.map(|w| w.change), Some(FileChangeOf::Opaque));
        assert_eq!(h.file_write("Bash", &serde_json::json!({ "command": "ls" })), None);
        assert_eq!(h.file_write("Read", &serde_json::json!({ "file_path": "/w/a.js" })), None);
    }

    /// v1 harness-disk.js: `~/.claude` or `CLAUDE_CONFIG_DIR`, Cowork's VM and Crashpad on macOS only, the per-user
    /// temp folder in each temp folder when the uid is known, its cwd files in the temp folders.
    #[test]
    fn its_folders_are_v1s_for_each_platform() {
        use wisp_runtime_api::harness::FolderQuery;
        let h = ClaudeHarness::default();
        let mac = FolderQuery {
            home: "/Users/a".into(),
            platform: "darwin".into(),
            tmps: vec!["/tmp".into(), "/var/t".into()],
            uid: Some(501),
            ..FolderQuery::default()
        };
        let f = h.folders(&mac).expect("folders");
        let paths: Vec<&str> = f.parts.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(
            paths,
            ["/Users/a/.claude", "/Users/a/Library/Application Support/Claude/vm_bundles", "/tmp/claude-501", "/var/t/claude-501"]
        );
        assert_eq!(f.crash, ["/Users/a/Library/Application Support/Claude/Crashpad"]);
        assert_eq!(f.cwd, ["/tmp", "/var/t"]);
        let mut linux = FolderQuery { home: "/home/a".into(), platform: "linux".into(), ..FolderQuery::default() };
        linux.env.insert("CLAUDE_CONFIG_DIR".into(), "/cfg".into());
        let f = h.folders(&linux).expect("folders");
        assert_eq!(f.parts.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["/cfg"], "no uid: no temp folder; no app folders");
        assert_eq!(f.crash, Vec::<String>::new());
        let win = FolderQuery { home: r"C:\Users\a".into(), platform: "win32".into(), ..FolderQuery::default() };
        assert_eq!(h.folders(&win).expect("folders").parts[0].path, r"C:\Users\a\.claude");
    }

    #[test]
    fn signing_in_in_its_own_words() {
        let h = ClaudeHarness::default();
        assert!(AUTH_FAILED.compiles() && LOGGED_IN.compiles());
        assert_eq!(h.signed_in("{\"loggedIn\": false}", Some(1)), Some(false));
        assert!(h.auth_failed("Not logged in · Please run /login"));
        assert_eq!(h.who_is("{\"email\":\"a@b.c\",\"subscriptionType\":\"max\"}"), Some((Some("a@b.c".into()), Some("Max".into()))));
    }

    #[test]
    fn a_run_launches_what_detect_found() {
        let h = ClaudeHarness::default();
        let run = HarnessRun { bin: Some("/opt/claude".into()), prompt: "hi".into(), ..HarnessRun::default() };
        assert_eq!(h.launch(&run).map(|l| l.program).ok().as_deref(), Some("/opt/claude"));
    }

    /// The setup record names no harness: Claude's own skill folders come from it (was a
    /// `harness == "claude"` branch in wisp.runtime's setup.rs).
    #[test]
    fn claude_names_the_skill_folders_it_loads_by_itself() {
        let dirs = ClaudeHarness::default().skill_dirs("/work/app");
        let labels: Vec<&str> = dirs.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["~/.claude/skills", ".claude/skills"]);
        assert_eq!(dirs[1].0, std::path::Path::new("/work/app/.claude/skills"));
        assert!(dirs[0].0.ends_with("skills"));
    }
}
