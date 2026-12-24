//! wisp.cursor: the Cursor CLI as a module of wisp.runtime (`runtime.harness@1`).
//!
//! What it contributes (v1 adapters/cursor.js): the CLI's description (no ask tool: cursor-agent
//! takes no MCP server by flag), `detect` (`WISP_CURSOR_BIN` or `cursor-agent` on PATH, its version,
//! `--list-models`), the launch, a driver over `wisp-cursor-core`'s parser with the file tracker on,
//! and the resume command.
//!
//! Cursor became Grok Build (2026-11-30): an auto-update can repoint `cursor-agent` at Grok's binary. `detect` reads its
//! banners (`wisp_cursor_core::grok_build`) and never runs Grok as Cursor: it falls back to the newest Cursor CLI the
//! update kept under `~/.local/share/cursor-agent/versions/`, or, with none, says so on the row and refuses the run
//! with a pointer to the Grok harness.

mod driver;
pub mod sessions;

use std::sync::{Arc, Mutex};

use wisp_cursor_core::grok_build::{is_cursor_version, is_grok_help, is_grok_version, kept_candidates, versions_dir};
use wisp_cursor_core::{CursorParser, args, list_models};
use wisp_harness_kit::RunPaths;
use wisp_harness_kit::detect::version_in;
use wisp_harness_kit::protocol::{FileNote, attachment_note};
use wisp_kernel::{BoxFuture, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::harness::{
    ExecReq, HarnessFound, HarnessInfo, HarnessLogin, HarnessModel, HarnessRun, HarnessSys, Launch, ResumeCommand, ResumeOptions,
    RunDriver, SetupTip, Stdin,
};
use wisp_runtime_api::model::Mode;
use wisp_runtime_api::{HARNESS, Harness};

pub const DEFAULT_BIN: &str = "cursor-agent";

/// The row's words, its doctor line and a refused run's, when `cursor-agent` is Grok Build and no Cursor CLI was kept.
pub const GROK_NOW: &str =
    "Cursor CLI is now Grok Build: cursor-agent runs Grok, so wisp won't run it as Cursor. Use the Grok harness instead.";
/// The note beside a kept Cursor CLI's version.
const KEPT_NOTE: &str = "kept Cursor CLI; cursor-agent is Grok Build now";
/// How many kept Cursor CLIs `detect` tries, newest first.
const KEPT_TRIES: usize = 3;

/// What `detect` found when the `cursor-agent` on PATH turned out to be Grok Build.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Swapped {
    /// the program that answers as Grok (never launched as Cursor)
    from: String,
    /// the newest Cursor CLI the update left in `versions/`, which runs instead
    kept: Option<String>,
}

pub fn info() -> HarnessInfo {
    HarnessInfo {
        id: "cursor".into(),
        name: "Cursor".into(),
        models: vec![HarnessModel {
            id: String::new(),
            label: "Default".into(),
            hint: Some("Whatever Cursor is set to".into()),
            efforts: None,
            resolves: None,
        }],
        ..HarnessInfo::default()
    }
}

async fn output(sys: &dyn HarnessSys, bin: &str, args: &[&str]) -> Option<String> {
    output_within(sys, bin, args, 15_000).await
}

/// How long the Grok Build banner check may take: `--help` prints at once, and it runs after the other probes, so a CLI
/// that hangs on everything cost two time limits (30 s; `serve_detect` budgets one).
const HELP_MS: u64 = 3_000;

async fn output_within(sys: &dyn HarnessSys, bin: &str, args: &[&str], timeout_ms: u64) -> Option<String> {
    let req = ExecReq { program: bin.to_owned(), args: args.iter().map(|a| (*a).to_owned()).collect(), timeout_ms, ..ExecReq::default() };
    match sys.exec(req).await {
        Ok(o) if o.code == Some(0) && !o.timed_out => Some(o.stdout),
        _ => None,
    }
}

fn mode(m: Mode) -> &'static str {
    match m {
        Mode::Plan => "plan",
        Mode::Edits => "edits",
        Mode::Auto => "auto",
    }
}

/// The launch (the runtime already put wisp's protocol ahead of a new chat's prompt).
pub fn launch(run: &HarnessRun, bin: &str) -> Launch {
    let notes: Vec<FileNote> =
        run.attachments.iter().filter_map(|a| a.path.clone().map(|path| FileNote { path, mime: a.mime.clone(), size: a.size })).collect();
    let input = format!("{}{}", run.prompt, attachment_note(&notes, None));
    Launch {
        program: bin.to_owned(),
        args: args(mode(run.mode), &run.model, run.resume_id.as_deref()),
        cwd: run.cwd.clone(),
        stdin: Stdin::Bytes(input.into_bytes()),
        ..Launch::default()
    }
}

/// Signing in from wisp (v1 agent-login.js LOGINS.cursor): its own login, with no browser opened by the CLI (the page
/// shows the link), its logout and status.
pub fn login() -> HarnessLogin {
    HarnessLogin {
        bin: DEFAULT_BIN.into(),
        bin_env: "WISP_CURSOR_BIN".into(),
        args: vec!["login".into()],
        logout: vec!["logout".into()],
        status: vec!["status".into()],
        keys: vec!["CURSOR_API_KEY".into()],
        extra_env: [("NO_OPEN_BROWSER".to_owned(), "1".to_owned())].into_iter().collect(),
        ..HarnessLogin::default()
    }
}

/// What a CLI's status said (v1 agent-login.js `said`): "not logged / signed in" is out, "logged / signed in" is in, the
/// rest isn't an answer.
fn said(out: &str) -> Option<bool> {
    let o = out.to_lowercase();
    if o.contains("not logged in") || o.contains("not signed in") {
        Some(false)
    } else if o.contains("logged in") || o.contains("signed in") {
        Some(true)
    } else {
        None
    }
}

#[derive(Debug)]
pub struct CursorHarness {
    info: HarnessInfo,
    bin: Mutex<Option<String>>,
    login: HarnessLogin,
    /// set by each `detect`: `cursor-agent` is Grok Build (cached with the probes' memo; a re-check reads it again)
    swapped: Mutex<Option<Swapped>>,
}

impl Default for CursorHarness {
    fn default() -> Self {
        Self { info: info(), bin: Mutex::new(None), login: login(), swapped: Mutex::new(None) }
    }
}

impl CursorHarness {
    fn bin(&self) -> String {
        self.bin
            .lock()
            .ok()
            .and_then(|b| b.clone())
            .or_else(|| std::env::var("WISP_CURSOR_BIN").ok().filter(|b| !b.is_empty()))
            .unwrap_or_else(|| DEFAULT_BIN.to_owned())
    }

    fn swapped(&self) -> Option<Swapped> {
        self.swapped.lock().ok().and_then(|s| s.clone())
    }

    /// `cursor-agent` is Grok Build and no Cursor CLI was kept: nothing to run as Cursor.
    fn grok_only(&self) -> bool {
        self.swapped().is_some_and(|s| s.kept.is_none())
    }

    fn set_swapped(&self, s: Option<Swapped>) {
        if let Ok(mut g) = self.swapped.lock() {
            *g = s;
        }
    }

    /// The newest Cursor CLI an update kept that still answers as Cursor, with its `--version` line.
    async fn kept(sys: &dyn HarnessSys) -> Option<(String, String)> {
        if sys.platform() == "win32" {
            return None;
        }
        let home = sys.home();
        let names = sys.list_dir(&versions_dir(&home)).await;
        for c in kept_candidates(&home, &names, KEPT_TRIES) {
            if let Some(line) = output(sys, &c, &["--version"]).await.filter(|l| is_cursor_version(l)) {
                return Some((c, line));
            }
        }
        None
    }
}

/// Whether `bin` is Grok Build: its `--version` (when it answered) names grok, or, when that isn't Cursor's date-and-hash
/// version, its `--help` opens with Grok Build's banner. The Cursor CLI costs no second probe.
async fn is_grok_build(sys: &dyn HarnessSys, bin: &str, line: Option<&str>) -> bool {
    match line {
        Some(l) if is_grok_version(l) => true,
        Some(l) if is_cursor_version(l) => false,
        _ => output_within(sys, bin, &["--help"], HELP_MS).await.is_some_and(|h| is_grok_help(&h)),
    }
}

impl Harness for CursorHarness {
    fn info(&self) -> &HarnessInfo {
        &self.info
    }
    /// v1 harness-disk.js: `~/.cursor` and the Cursor app's folder, with its Crashpad.
    fn folders(&self, q: &wisp_runtime_api::harness::FolderQuery) -> Option<wisp_runtime_api::harness::HarnessFolders> {
        let mut parts = vec![wisp_runtime_api::harness::FolderPart::new("Cursor agent", q.home(&[".cursor"]))];
        parts.extend(q.app_support(&["Cursor"]).map(|p| wisp_runtime_api::harness::FolderPart::new("Cursor app", p)));
        Some(wisp_runtime_api::harness::HarnessFolders {
            parts,
            crash: q.app_support(&["Cursor", "Crashpad"]).into_iter().collect(),
            cwd: Vec::new(),
            how: "Cursor keeps chats and extensions here: delete old chats in Cursor, and remove extensions you don’t use from its Extensions view.".into(),
        })
    }
    fn login(&self) -> Option<&HarnessLogin> {
        Some(&self.login)
    }
    fn signed_in(&self, out: &str, _code: Option<i32>) -> Option<bool> {
        said(out)
    }
    /// A signed-out run: "Error: Authentication required. Please run 'agent login' first, or set `CURSOR_API_KEY` …".
    fn auth_failed(&self, text: &str) -> bool {
        let t = text.to_lowercase();
        text.len() <= 1200 && t.contains("authentication required") && (t.contains("agent login") || t.contains("cursor_api_key"))
    }

    fn detect<'a>(&'a self, sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async move {
            let bin = match sys.env("WISP_CURSOR_BIN").filter(|b| !b.is_empty()) {
                Some(b) => Some(b),
                None => sys.which(DEFAULT_BIN).await,
            };
            let Some(bin) = bin else {
                return HarnessFound { available: false, error: Some("Cursor isn't installed".into()), ..HarnessFound::default() };
            };
            // `--list-models` runs alongside `--version` and the `--help` it may lead to: a CLI that hangs costs one
            // time limit, not two (`serve_detect` `with_every_cli_hung_runtime_agents_waits_one_time_limit`)
            let version = async {
                let line = output(sys, &bin, &["--version"]).await?;
                let grok = is_grok_build(sys, &bin, Some(&line)).await;
                Some((line, grok))
            };
            let found = wisp_harness_kit::probe::gated(version, output(sys, &bin, &["--list-models"])).await;
            let grok = match &found {
                Some(((_, grok), _)) => *grok,
                None => is_grok_build(sys, &bin, None).await,
            };
            let found = found.map(|((line, _), listed)| (line, listed));
            let line_of = found.as_ref().map(|(l, _)| l.as_str());
            let (bin, line, listed, kept) = if grok {
                let Some((kept, kline)) = Self::kept(sys).await else {
                    tracing::warn!(bin = %bin, "cursor-agent is Grok Build and no Cursor CLI was kept: Cursor is off");
                    self.set_swapped(Some(Swapped { from: bin.clone(), kept: None }));
                    let v = line_of.map(version_in).filter(|v| !v.is_empty());
                    return HarnessFound {
                        available: false,
                        error: Some(GROK_NOW.into()),
                        version: v,
                        bin: Some(bin),
                        ..HarnessFound::default()
                    };
                };
                tracing::warn!(bin = %bin, kept = %kept, "cursor-agent is Grok Build: running the kept Cursor CLI");
                self.set_swapped(Some(Swapped { from: bin, kept: Some(kept.clone()) }));
                let listed = output(sys, &kept, &["--list-models"]).await;
                (kept, kline, listed, true)
            } else {
                self.set_swapped(None);
                let Some((line, listed)) = found else {
                    return HarnessFound {
                        available: false,
                        error: Some("cursor-agent --version failed".into()),
                        ..HarnessFound::default()
                    };
                };
                (bin, line, listed, false)
            };
            if let Ok(mut b) = self.bin.lock() {
                *b = Some(bin.clone());
            }
            let mut models = vec![self.info.models[0].clone()];
            models.extend(list_models(&listed.unwrap_or_default()).into_iter().map(|(id, label)| HarnessModel {
                hint: Some(id.clone()),
                id,
                label,
                efforts: None,
                resolves: None,
            }));
            let v = version_in(&line);
            let v = if v.is_empty() { line.trim().to_owned() } else { v };
            HarnessFound {
                available: true,
                version: Some(if kept { format!("{v} ({KEPT_NOTE})") } else { v }),
                error: kept.then(|| format!("Cursor CLI is now Grok Build; wisp runs the Cursor CLI kept at {bin}")),
                bin: Some(bin),
                models: Some(models),
                ..HarnessFound::default()
            }
        })
    }

    fn program(&self) -> Option<String> {
        Some(self.bin())
    }

    /// A read that spends nothing: `cursor-agent about --format json` names the plan tier. Cursor reports no usage
    /// window, so `windows` is empty and Usage says its limits aren't reported (ADR-0124).
    fn live_limits<'a>(
        &'a self,
        sys: &'a dyn HarnessSys,
        env: &'a std::collections::BTreeMap<String, String>,
    ) -> BoxFuture<'a, Option<serde_json::Value>> {
        Box::pin(async move {
            // Grok Build's `about` isn't Cursor's plan
            if self.grok_only() {
                return None;
            }
            let req = ExecReq {
                program: self.bin(),
                args: ["about", "--format", "json"].map(str::to_owned).to_vec(),
                env: env.clone(),
                timeout_ms: 15_000,
                ..ExecReq::default()
            };
            let out = sys.exec(req).await.ok().filter(|o| o.code == Some(0) && !o.timed_out)?;
            let a = wisp_cursor_core::about(&out.stdout)?;
            Some(serde_json::json!({ "windows": [], "plan": a.tier }))
        })
    }

    fn launch(&self, run: &HarnessRun) -> Result<Launch> {
        let swapped = self.swapped();
        if swapped.as_ref().is_some_and(|s| s.kept.is_none()) {
            return Err(WireError::unavailable(GROK_NOW));
        }
        // a run pinned to the program that turned into Grok Build runs the kept Cursor CLI
        let pinned = run.bin.clone().filter(|b| swapped.as_ref().is_none_or(|s| *b != s.from));
        Ok(launch(run, &pinned.unwrap_or_else(|| self.bin())))
    }

    fn driver(&self, run: &HarnessRun) -> Box<dyn RunDriver> {
        let paths = RunPaths::same(run.cwd.clone());
        driver::KitDriver::boxed(CursorParser::new(paths.clone()), paths, true)
    }

    fn setup(&self, platform: &str) -> Option<SetupTip> {
        if self.grok_only() {
            return Some(SetupTip { tip: GROK_NOW.into(), command: None, url: Some("https://x.ai/cli".into()) });
        }
        Some(SetupTip {
            tip: "Install the Cursor CLI, then run cursor-agent login. The Cursor editor doesn’t include it".into(),
            command: (platform != "win32").then(|| "curl https://cursor.com/install -fsS | bash".into()),
            url: Some("https://cursor.com/cli".into()),
        })
    }

    fn resume_command(&self, o: &ResumeOptions) -> Option<ResumeCommand> {
        if self.grok_only() {
            return None;
        }
        let mut argv = vec![self.bin()];
        if let Some(r) = o.resume_id.as_ref().filter(|r| !r.is_empty()) {
            argv.extend(["--resume".to_owned(), r.clone()]);
        }
        if !o.model.is_empty() {
            argv.extend(["--model".to_owned(), o.model.clone()]);
        }
        // a folder wisp made, which it would otherwise stop to ask about
        if o.trusted {
            argv.push("--trust".into());
        }
        if let Some(p) = o.prompt.as_ref().filter(|p| !p.is_empty()) {
            argv.push(p.clone());
        }
        Some(ResumeCommand { argv, types_prompt: false })
    }
}

#[derive(Debug, Default)]
pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let h: Arc<dyn Harness> = Arc::new(CursorHarness::default());
        s.contribute(&HARNESS, h);
        let sessions: Arc<dyn wisp_runtime_api::harness::sessions::HarnessSessions> = Arc::new(crate::sessions::CursorSessions::from_env());
        s.contribute(&wisp_runtime_api::harness::sessions::SESSIONS, sessions);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's Agents audit (2026-11-18): v1 signed in to and out of Cursor from Settings → Agents (agent-login.js
    /// LOGINS.cursor); v2 had no login for it, so its row said Ready and nothing else.
    #[test]
    fn cursor_signs_in_and_out_from_wisp_as_v1() {
        let h = CursorHarness::default();
        let l = h.login().unwrap();
        assert_eq!((l.bin.as_str(), l.bin_env.as_str()), ("cursor-agent", "WISP_CURSOR_BIN"));
        assert_eq!(
            (l.args.clone(), l.logout.clone(), l.status.clone()),
            (vec!["login".to_owned()], vec!["logout".to_owned()], vec!["status".to_owned()])
        );
        assert_eq!(l.keys, vec!["CURSOR_API_KEY".to_owned()]);
        assert_eq!(l.extra_env.get("NO_OPEN_BROWSER").map(String::as_str), Some("1"));
        assert_eq!(h.signed_in("✓ Logged in as me@example.com", Some(0)), Some(true));
        assert_eq!(h.signed_in("Not logged in", Some(1)), Some(false));
        assert_eq!(h.signed_in("something else", Some(0)), None);
    }

    #[test]
    fn manifest_is_valid() {
        assert_eq!(CursorPlugin.manifest().id, "wisp.cursor");
        assert!(info().ask_tool.is_none(), "no MCP by flag: a question block instead");
    }

    #[test]
    fn launch_and_resume() {
        let run = HarnessRun { prompt: "p".into(), cwd: "/w".into(), mode: Mode::Auto, model: "m-1".into(), ..HarnessRun::default() };
        assert_eq!(launch(&run, "cursor-agent").args, ["-p", "--output-format", "stream-json", "--trust", "--force", "--model", "m-1"]);
        let h = CursorHarness::default();
        let o = ResumeOptions { resume_id: Some("c1".into()), trusted: true, prompt: Some("go".into()), ..ResumeOptions::default() };
        assert_eq!(h.resume_command(&o).map(|c| c.argv[1..].to_vec()).unwrap_or_default(), ["--resume", "c1", "--trust", "go"]);
    }

    /// A computer with only the CLI's answers (`exec` by its arguments), its folders and its files: no real process.
    #[derive(Default)]
    struct FakeSys {
        out: std::collections::BTreeMap<String, (i32, String)>,
        dirs: std::collections::BTreeMap<String, Vec<String>>,
        files: std::collections::BTreeMap<String, String>,
        seen: Mutex<Vec<Vec<String>>>,
        /// what `which` finds
        on_path: Option<String>,
    }

    impl HarnessSys for FakeSys {
        fn exec(&self, req: ExecReq) -> BoxFuture<'_, Result<wisp_runtime_api::harness::ExecOut>> {
            // "<program> <args>" for one program's answer, else "<args>" for any program's
            let args = req.args.join(" ");
            let got = self.out.get(&format!("{} {args}", req.program)).or_else(|| self.out.get(&args)).cloned();
            if let Ok(mut s) = self.seen.lock() {
                s.push(req.args);
            }
            Box::pin(async move {
                let (code, stdout) = got.unwrap_or((1, String::new()));
                Ok(wisp_runtime_api::harness::ExecOut { code: Some(code), stdout, ..Default::default() })
            })
        }
        fn which(&self, _: &str) -> BoxFuture<'_, Option<String>> {
            let b = self.on_path.clone();
            Box::pin(async move { b })
        }
        fn read_file(&self, p: &str) -> BoxFuture<'_, Option<String>> {
            let f = self.files.get(p).cloned();
            Box::pin(async move { f })
        }
        fn write_file(&self, _: &str, _: String) -> BoxFuture<'_, Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn list_dir(&self, p: &str) -> BoxFuture<'_, Vec<String>> {
            let d = self.dirs.get(p).cloned().unwrap_or_default();
            Box::pin(async move { d })
        }
        fn env(&self, _: &str) -> Option<String> {
            None
        }
        fn home(&self) -> String {
            "/home/test".into()
        }
        fn platform(&self) -> String {
            "darwin".into()
        }
    }

    /// ADR-0124: `cursor-agent about --format json`, as captured (`core/tests/cli/about.json`), gives the tier and no
    /// windows; budget carries it to the Usage page. A failed `about` is no reading.
    #[tokio::test]
    async fn live_limits_reads_the_tier_from_cursor_agent_about() {
        let mut sys = FakeSys::default();
        sys.out.insert("about --format json".into(), (0, include_str!("../../core/tests/cli/about.json").into()));
        let h = CursorHarness::default();
        let got = h.live_limits(&sys, &std::collections::BTreeMap::new()).await;
        assert_eq!(got, Some(serde_json::json!({ "windows": [], "plan": "Free" })));
        assert_eq!(sys.seen.lock().map(|s| s.clone()).unwrap_or_default(), [["about", "--format", "json"]]);
        let none = FakeSys::default();
        assert_eq!(h.live_limits(&none, &std::collections::BTreeMap::new()).await, None, "about failed: nothing made up");
    }

    const CURSOR_V: &str = include_str!("../../core/tests/cli/cursor-version.txt");
    const GROK_V: &str = include_str!("../../core/tests/cli/grok-build-version.txt");
    const GROK_H: &str = include_str!("../../core/tests/cli/grok-build-help.txt");
    const BIN: &str = "/home/test/.local/bin/cursor-agent";
    const VERSIONS: &str = "/home/test/.local/share/cursor-agent/versions";

    fn on_path(version: (i32, &str)) -> FakeSys {
        let mut sys = FakeSys { on_path: Some(BIN.into()), ..FakeSys::default() };
        sys.out.insert(format!("{BIN} --version"), (version.0, version.1.into()));
        sys
    }

    /// The Cursor CLI as it was: found, its version, no Grok probe (`--help` never runs), nothing swapped.
    #[tokio::test]
    async fn the_cursor_cli_is_found_as_before() {
        let sys = on_path((0, CURSOR_V));
        let h = CursorHarness::default();
        let f = h.detect(&sys).await;
        assert!(f.available && f.error.is_none());
        assert_eq!((f.version.as_deref(), f.bin.as_deref()), (Some("2026.11.13-eacade1"), Some(BIN)));
        assert!(sys.seen.lock().is_ok_and(|s| !s.iter().any(|a| a == &["--help"])), "no second probe");
        assert!(h.launch(&HarnessRun::default()).is_ok());
        assert!(h.setup("darwin").is_some_and(|t| t.tip.contains("Install the Cursor CLI")));
    }

    /// `cursor-agent` answers as Grok Build (captured banner) and an update kept the Cursor CLIs: the newest that still
    /// answers as Cursor runs, by its own path, and the row says so. A run pinned to the swapped program runs it too.
    #[tokio::test]
    async fn grok_build_on_path_runs_the_newest_kept_cursor_cli() {
        let mut sys = on_path((0, GROK_V));
        sys.dirs.insert(VERSIONS.into(), ["2026.10.22-27dcf5f", "2026.11.13-eacade1", "2026.10.01-e373342"].map(str::to_owned).to_vec());
        let newest = format!("{VERSIONS}/2026.11.13-eacade1/cursor-agent");
        let older = format!("{VERSIONS}/2026.10.22-27dcf5f/cursor-agent");
        // the newest one's gone bad (it answers as Grok too): the next one runs
        sys.out.insert(format!("{newest} --version"), (0, GROK_V.into()));
        sys.out.insert(format!("{older} --version"), (0, "2026.10.22-27dcf5f\n".into()));
        let h = CursorHarness::default();
        let f = h.detect(&sys).await;
        assert!(f.available);
        assert_eq!(f.bin.as_deref(), Some(older.as_str()));
        assert_eq!(f.version.as_deref(), Some("2026.10.22-27dcf5f (kept Cursor CLI; cursor-agent is Grok Build now)"));
        assert!(f.error.is_some_and(|e| e.contains("Grok Build") && e.contains(&older)));
        let pinned = HarnessRun { bin: Some(BIN.into()), ..HarnessRun::default() };
        assert_eq!(h.launch(&pinned).map(|l| l.program).ok().as_deref(), Some(older.as_str()), "never the Grok binary");
        let o = ResumeOptions { resume_id: Some("c1".into()), ..ResumeOptions::default() };
        assert_eq!(h.resume_command(&o).map(|c| c.argv[0].clone()).as_deref(), Some(older.as_str()));
    }

    /// `cursor-agent` is Grok Build (by `--help` when `--version` says neither) and nothing was kept: the row is off
    /// with the reason and a pointer to Grok, a run is refused in those words, and Usage reads no Grok plan as Cursor's.
    #[tokio::test]
    async fn grok_build_with_nothing_kept_turns_cursor_off_and_says_why() {
        let mut sys = on_path((0, "agent-host\n"));
        sys.out.insert(format!("{BIN} --help"), (0, GROK_H.into()));
        sys.out.insert("about --format json".into(), (0, include_str!("../../core/tests/cli/about.json").into()));
        let h = CursorHarness::default();
        let f = h.detect(&sys).await;
        assert!(!f.available);
        assert_eq!(f.error.as_deref(), Some(GROK_NOW));
        assert_eq!(f.bin.as_deref(), Some(BIN));
        let tip = h.setup("darwin");
        assert!(tip.as_ref().is_some_and(|t| t.tip == GROK_NOW && t.command.is_none()), "{tip:?}");
        let err = h.launch(&HarnessRun::default()).err().map(|e| e.message);
        assert_eq!(err.as_deref(), Some(GROK_NOW));
        assert_eq!(h.live_limits(&sys, &std::collections::BTreeMap::new()).await, None);
        assert!(h.resume_command(&ResumeOptions::default()).is_none());

        // the update rolled back (or Cursor came back on PATH): a re-check clears it
        let back = on_path((0, CURSOR_V));
        assert!(h.detect(&back).await.available);
        assert!(h.launch(&HarnessRun::default()).is_ok());
    }
}
