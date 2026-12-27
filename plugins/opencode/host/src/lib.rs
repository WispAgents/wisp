//! wisp.opencode: opencode as a module of wisp.runtime (`runtime.harness@1`).
//!
//! What it contributes (v1 adapters/opencode.js): the CLI's description, `detect` (`WISP_OPENCODE_BIN`,
//! else `opencode` on PATH, else wisp's tools folder (npm's copy or its own binary), else the install script's
//! `~/.opencode/bin`; 1.x or 2.x; the models with
//! their variants from `opencode models --verbose`; whether a provider is signed in), the launch
//! (argv plus `OPENCODE_CONFIG_CONTENT` with wisp's MCP server and the user's grants), a driver over
//! `wisp-opencode-core`'s parser with the file tracker on, and the resume command.

mod driver;
pub mod sessions;
mod tools;
mod websearch;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use wisp_harness_kit::protocol::{FileNote, attachment_note};
use wisp_harness_kit::{Re, RunPaths};
use wisp_kernel::{BoxFuture, Manifest, Plugin, Result, Setup};
use wisp_opencode_core::{
    OpencodeArgs, OpencodeOptions, OpencodeParser, RATE_LIMIT_GRACE_MS, args, config, has_key, major_version, with_web_search,
};
use wisp_runtime_api::harness::{
    BinaryPackage, ExecReq, HarnessFound, HarnessInfo, HarnessKeys, HarnessModel, HarnessRun, HarnessSys, KeyProvider, Launch,
    ResumeCommand, ResumeOptions, RunDriver, SetupTip, Stdin,
};
use wisp_runtime_api::model::Mode;
use wisp_runtime_api::{HARNESS, Harness};

use crate::tools::{binary_dest, platform_package, tools_bins};

pub const DEFAULT_BIN: &str = "opencode";

/// opencode 1's code mode: every MCP tool behind one `execute` tool that searches and calls them (ADR-0249).
const CODE_MODE: &str = "OPENCODE_EXPERIMENTAL_CODE_MODE";

/// opencode's inline config: it wins over every config file.
const CONFIG: &str = "OPENCODE_CONFIG_CONTENT";

static VERBOSE_MODEL: Re = Re::new(r"(?m)^([\w.-]+/\S+)\n(\{[\s\S]*?\n\})$");
static PLAIN_MODEL: Re = Re::new(r"^[\w.-]+/\S+$");

pub fn info() -> HarnessInfo {
    HarnessInfo {
        id: "opencode".into(),
        name: "opencode".into(),
        models: vec![HarnessModel {
            id: String::new(),
            label: "Default".into(),
            hint: Some("Whatever opencode is set to".into()),
            efforts: None,
            resolves: None,
        }],
        ask_tool: Some("wisp_ask_user".into()),
        fork: true,
        ..HarnessInfo::default()
    }
}

#[derive(Debug, Clone, Default)]
struct Found {
    bin: Option<String>,
    v2: bool,
}

/// Signing in with an API key pasted into wisp (v1 agent-login.js KEYS.opencode): its own `auth login`
/// only asks on a terminal, so wisp keeps the key where opencode does (`auth.json`, `{ type: 'api', key }`
/// per provider). Zen and Go are two providers with keys from the same page.
pub fn keys(data_home: &str) -> HarnessKeys {
    HarnessKeys {
        env: "OPENCODE_API_KEY".into(),
        url: "https://opencode.ai/auth".into(),
        providers: vec![
            KeyProvider { id: "opencode".into(), name: "Zen".into() },
            KeyProvider { id: "opencode-go".into(), name: "Go".into() },
        ],
        file: format!("{data_home}/opencode/auth.json"),
    }
}

/// opencode's data folder (xdg-basedir: the same rule on every OS).
fn data_home() -> String {
    std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| format!("{}/.local/share", std::env::var("HOME").unwrap_or_default()))
}

#[derive(Debug)]
pub struct OpencodeHarness {
    info: HarnessInfo,
    found: Mutex<Found>,
    /// where nobody chose who searches the web yet: a run there carries a default. One never looked at isn't in it,
    /// so a choice is never overridden unseen.
    unchosen: Mutex<BTreeSet<websearch::Place>>,
    keys: HarnessKeys,
}

impl Default for OpencodeHarness {
    fn default() -> Self {
        Self { info: info(), found: Mutex::new(Found::default()), unchosen: Mutex::default(), keys: keys(&data_home()) }
    }
}

async fn output(sys: &dyn HarnessSys, bin: &str, args: &[&str]) -> Option<String> {
    let req =
        ExecReq { program: bin.to_owned(), args: args.iter().map(|a| (*a).to_owned()).collect(), timeout_ms: 15_000, ..ExecReq::default() };
    match sys.exec(req).await {
        Ok(o) if o.code == Some(0) && !o.timed_out => Some(o.stdout),
        _ => None,
    }
}

fn model(id: &str, efforts: Vec<String>) -> HarnessModel {
    let (provider, name) = id.split_once('/').unwrap_or(("", id));
    HarnessModel {
        id: id.to_owned(),
        label: name.to_owned(),
        hint: Some(provider.to_owned()),
        efforts: (!efforts.is_empty()).then_some(efforts),
        resolves: None,
    }
}

/// `opencode models --verbose`: each id then its JSON, whose `variants` are the efforts it takes.
fn verbose_models(out: &str) -> Vec<HarnessModel> {
    let Some(re) = VERBOSE_MODEL.get() else { return Vec::new() };
    re.captures_iter(out)
        .filter_map(|c| {
            let id = c.get(1)?.as_str();
            let efforts = c
                .get(2)
                .and_then(|j| serde_json::from_str::<Value>(j.as_str()).ok())
                .and_then(|v| v["variants"].as_object().map(|o| o.keys().cloned().collect()))
                .unwrap_or_default();
            Some(model(id, efforts))
        })
        .collect()
}

fn plain_models(out: &str) -> Vec<HarnessModel> {
    out.lines().map(str::trim).filter(|l| PLAIN_MODEL.is_match(l)).map(|l| model(l, Vec::new())).collect()
}

fn mode(m: Mode) -> &'static str {
    match m {
        Mode::Plan => "plan",
        Mode::Edits => "edits",
        Mode::Auto => "auto",
    }
}

/// The launch for `run` (the runtime already put wisp's protocol ahead of a new session's prompt).
pub fn launch(run: &HarnessRun, bin: &str, v2: bool, user_config: Option<&str>) -> Launch {
    let files: Vec<String> = run.attachments.iter().filter_map(|a| a.path.clone()).collect();
    let a = OpencodeArgs {
        mode: mode(run.mode),
        model: &run.model,
        effort: &run.effort,
        resume_id: run.resume_id.as_deref(),
        fork: run.fork,
        attachments: &files,
        v2,
    };
    let mut env = BTreeMap::new();
    if let Some(c) = config(user_config, &run.mcp_servers, &run.grants, mode(run.mode), run.delegating, run.capped, run.plan_commands) {
        env.insert(CONFIG.to_owned(), c);
    }
    // opencode 1 puts every MCP tool's whole schema in each request: Linear, wisp and the computer are 235,000 tokens, more
    // than most windows. opencode 2 has code mode on by itself; a value the user set stays.
    if !v2 && !run.env.contains_key(CODE_MODE) && std::env::var_os(CODE_MODE).is_none() {
        env.insert(CODE_MODE.to_owned(), "1".to_owned());
    }
    let notes: Vec<FileNote> =
        run.attachments.iter().filter_map(|a| a.path.clone().map(|path| FileNote { path, mime: a.mime.clone(), size: a.size })).collect();
    let input = format!("{}{}", run.prompt, attachment_note(&notes, Some("They are also attached to this message")));
    Launch {
        program: bin.to_owned(),
        args: args(&a),
        env,
        cwd: run.cwd.clone(),
        stdin: Stdin::Bytes(input.into_bytes()),
        ..Launch::default()
    }
}

impl OpencodeHarness {
    fn found(&self) -> Found {
        self.found.lock().map(|f| f.clone()).unwrap_or_default()
    }

    /// Which `opencode` this computer has and its version, noted for `launch`.
    async fn find(&self, sys: &dyn HarnessSys) -> Option<(String, String)> {
        let mut tries: Vec<String> = match sys.env("WISP_OPENCODE_BIN").filter(|b| !b.is_empty()) {
            Some(b) => vec![b],
            None => sys
                .which(DEFAULT_BIN)
                .await
                .into_iter()
                .chain(tools_bins(sys.env("WISP_HOME"), &sys.home(), &sys.platform()))
                .chain([format!("{}/.opencode/bin/opencode", sys.home())])
                .collect(),
        };
        let mut hit = None;
        for b in tries.drain(..) {
            if let Some(v) = output(sys, &b, &["--version"]).await {
                hit = Some((b, v.trim().to_owned()));
                break;
            }
        }
        let (bin, version) = hit?;
        if let Ok(mut f) = self.found.lock() {
            *f = Found { bin: Some(bin.clone()), v2: major_version(&version) >= 2 };
        }
        Some((bin, version))
    }
}

impl Harness for OpencodeHarness {
    fn info(&self) -> &HarnessInfo {
        &self.info
    }
    /// v1 harness-disk.js: opencode's data and cache folders (XDG).
    fn folders(&self, q: &wisp_runtime_api::harness::FolderQuery) -> Option<wisp_runtime_api::harness::HarnessFolders> {
        Some(wisp_runtime_api::harness::HarnessFolders {
            parts: vec![
                wisp_runtime_api::harness::FolderPart::new("opencode", q.join(&q.xdg_data(), &["opencode"])),
                wisp_runtime_api::harness::FolderPart::new("Cache", q.join(&q.xdg_cache(), &["opencode"])),
            ],
            crash: Vec::new(),
            cwd: Vec::new(),
            how: "opencode keeps every session in storage/ with no limit of its own: delete old sessions from opencode’s session list."
                .into(),
        })
    }

    fn detect<'a>(&'a self, sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async move {
            let Some((bin, version)) = self.find(sys).await else {
                return HarnessFound { available: false, error: Some("opencode isn't installed".into()), ..HarnessFound::default() };
            };
            // the three at once (the plain list only read, and waited for, when the verbose one lists nothing): a CLI
            // that hangs costs one time limit, not three
            let verbose = async { Some(verbose_models(&output(sys, &bin, &["models", "--verbose"]).await?)).filter(|m| !m.is_empty()) };
            let plain = async { Some(plain_models(&output(sys, &bin, &["models"]).await.unwrap_or_default())) };
            let (models, auth) =
                wisp_harness_kit::probe::both(wisp_harness_kit::probe::or_else(verbose, plain), output(sys, &bin, &["auth", "list"])).await;
            let models = models.unwrap_or_default();
            let mut all = vec![self.info.models[0].clone()];
            all.extend(models);
            let key = has_key(&auth.unwrap_or_default());
            HarnessFound {
                available: true,
                version: Some(version).filter(|v| !v.is_empty()),
                bin: Some(bin),
                models: Some(all),
                has_key: key,
                ..HarnessFound::default()
            }
        })
    }

    fn program(&self) -> Option<String> {
        Some(
            self.found()
                .bin
                .or_else(|| std::env::var("WISP_OPENCODE_BIN").ok().filter(|b| !b.is_empty()))
                .unwrap_or_else(|| DEFAULT_BIN.to_owned()),
        )
    }

    /// A read that spends nothing: `opencode stats --days 7` says what opencode itself counted (cost and tokens).
    /// opencode has no plan window, so `windows` is empty and Usage says its limits aren't reported (ADR-0124).
    fn live_limits<'a>(&'a self, sys: &'a dyn HarnessSys, env: &'a BTreeMap<String, String>) -> BoxFuture<'a, Option<Value>> {
        Box::pin(async move {
            let req = ExecReq {
                program: self.program().unwrap_or_else(|| DEFAULT_BIN.to_owned()),
                args: ["stats", "--days", "7"].map(str::to_owned).to_vec(),
                env: env.clone(),
                timeout_ms: 20_000,
                ..ExecReq::default()
            };
            let out = sys.exec(req).await.ok().filter(|o| o.code == Some(0) && !o.timed_out)?;
            let s = wisp_opencode_core::stats(&out.stdout)?;
            Some(serde_json::json!({
                "windows": [],
                "cost": s.cost_usd,
                "costDays": 7,
                "tokens": { "input": s.input, "output": s.output, "cacheRead": s.cache_read, "cacheWrite": s.cache_write },
            }))
        })
    }

    /// A task can start before the first detect is in (a sandbox puts it off until its task runs): opencode 2 refuses
    /// 1.x's flags, so its version has to be known first. And whether the user chose who searches the web, asked again before each run.
    fn before_launch<'a>(&'a self, sys: &'a dyn HarnessSys, run: &'a HarnessRun) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if self.found().bin.is_none() {
                self.find(sys).await;
            }
            if !self.found().v2 {
                return;
            }
            let place = websearch::Place::of(run);
            let chosen = place.chosen(sys).await;
            if let Ok(mut u) = self.unchosen.lock() {
                if chosen {
                    u.remove(&place);
                } else {
                    u.insert(place);
                }
            }
        })
    }

    fn launch(&self, run: &HarnessRun) -> Result<Launch> {
        let f = self.found();
        let bin = run
            .bin
            .clone()
            .or(f.bin)
            .or_else(|| std::env::var("WISP_OPENCODE_BIN").ok().filter(|b| !b.is_empty()))
            .unwrap_or_else(|| DEFAULT_BIN.to_owned());
        let user = run.env.get(CONFIG).cloned().or_else(|| std::env::var(CONFIG).ok());
        let mut l = launch(run, &bin, f.v2, user.as_deref());
        if f.v2 && self.unchosen.lock().is_ok_and(|u| u.contains(&websearch::Place::of(run))) {
            let config = l.env.get(CONFIG).map(String::as_str).or(user.as_deref());
            if let Some(c) = with_web_search(config, run.capped && run.mode != Mode::Auto) {
                l.env.insert(CONFIG.to_owned(), c);
            }
        }
        Ok(l)
    }

    fn driver(&self, run: &HarnessRun) -> Box<dyn RunDriver> {
        let paths = RunPaths::same(run.cwd.clone());
        let grace =
            std::env::var("WISP_RATE_LIMIT_GRACE_MS").ok().and_then(|v| v.parse().ok()).filter(|g| *g > 0).unwrap_or(RATE_LIMIT_GRACE_MS);
        let parser = OpencodeParser::new(OpencodeOptions { paths: paths.clone(), model: run.model.clone(), rate_limit_grace_ms: grace });
        driver::KitDriver::boxed(parser, paths, true)
    }

    fn keys(&self) -> Option<&HarnessKeys> {
        Some(&self.keys)
    }

    fn npm_package(&self) -> Option<String> {
        Some("opencode-ai".into())
    }

    fn binary_package(&self, os: &str, arch: &str) -> Option<BinaryPackage> {
        let package = platform_package(os, arch)?;
        let exe = if os == "win32" { ".exe" } else { "" };
        Some(BinaryPackage { package, entry: format!("package/bin/opencode{exe}"), dest: binary_dest(os) })
    }

    /// Its latest version is the npm package's (TRY-17); its own `opencode upgrade` knows its install script's copy
    /// (~/.opencode/bin) as well as an npm one. A copy in wisp's tools folder updates through npm there.
    fn update(&self) -> Option<wisp_runtime_api::harness::HarnessUpdate> {
        Some(wisp_runtime_api::harness::HarnessUpdate { package: "opencode-ai".into(), self_update: Some(vec!["upgrade".into()]) })
    }

    fn setup(&self, _platform: &str) -> Option<SetupTip> {
        Some(SetupTip {
            tip: "wisp can install it here: free models, no account needed".into(),
            command: Some("npm i -g opencode-ai".into()),
            url: Some("https://opencode.ai".into()),
        })
    }

    fn resume_command(&self, o: &ResumeOptions) -> Option<ResumeCommand> {
        // the TUI has no --variant: the effort only applies to `run`
        let mut argv = vec![self.found().bin.unwrap_or_else(|| DEFAULT_BIN.to_owned())];
        if let Some(r) = o.resume_id.as_ref().filter(|r| !r.is_empty()) {
            argv.extend(["--session".to_owned(), r.clone()]);
        }
        if !o.model.is_empty() {
            argv.extend(["--model".to_owned(), o.model.clone()]);
        }
        if let Some(p) = o.prompt.as_ref().filter(|p| !p.is_empty()) {
            argv.extend(["--prompt".to_owned(), p.clone()]);
        }
        Some(ResumeCommand { argv, types_prompt: false })
    }
}

#[derive(Debug, Default)]
pub struct OpencodePlugin;

impl Plugin for OpencodePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let h: Arc<dyn Harness> = Arc::new(OpencodeHarness::default());
        s.contribute(&HARNESS, h);
        let sessions: Arc<dyn wisp_runtime_api::harness::sessions::HarnessSessions> =
            Arc::new(crate::sessions::OpencodeSessions::from_env());
        s.contribute(&wisp_runtime_api::harness::sessions::SESSIONS, sessions);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn manifest_is_valid() {
        assert_eq!(OpencodePlugin.manifest().id, "wisp.opencode");
        assert!(VERBOSE_MODEL.compiles() && PLAIN_MODEL.compiles());
    }

    #[test]
    fn models_with_their_variants() {
        // v1 adapters.test.js "opencode: detect reads each model's variants"
        let out = "fake/model-a\n{\n  \"id\": \"model-a\",\n  \"variants\": { \"low\": {}, \"high\": {} }\n}\nfake/model-b\n{\n  \"id\": \"model-b\"\n}\n";
        let m = verbose_models(out);
        assert_eq!(
            m.iter().map(|x| (x.id.as_str(), x.label.as_str(), x.efforts.as_ref().map_or(0, Vec::len))).collect::<Vec<_>>(),
            [("fake/model-a", "model-a", 2), ("fake/model-b", "model-b", 0)]
        );
        assert_eq!(plain_models("fake/a\nnot a model\nx/y-1\n").len(), 2);
    }

    /// No npm: the platform's own package from the registry, unpacked where detect looks.
    #[test]
    fn its_binary_package_is_opencode_ai_s_platform_package() {
        let h = OpencodeHarness::default();
        let w = h.binary_package("win32", "x64").unwrap();
        assert_eq!(
            (w.package.as_str(), w.entry.as_str(), w.dest.as_str()),
            ("opencode-windows-x64", "package/bin/opencode.exe", "opencode/bin/opencode.exe")
        );
        let m = h.binary_package("darwin", "arm64").unwrap();
        assert_eq!(
            (m.package.as_str(), m.entry.as_str(), m.dest.as_str()),
            ("opencode-darwin-arm64", "package/bin/opencode", "opencode/bin/opencode")
        );
        assert!(h.binary_package("freebsd", "x64").is_none() && h.binary_package("linux", "ia32").is_none());
        assert!(tools_bins(None, "/h", "win32").iter().any(|p| p.ends_with(&w.dest)), "detect looks where it's unpacked");
    }

    #[test]
    fn the_launch_carries_wisps_server_and_the_prompt_on_stdin() {
        let mut run = HarnessRun { prompt: "fix it".into(), cwd: "/w".into(), mode: Mode::Plan, ..HarnessRun::default() };
        run.mcp_servers.insert("wisp".into(), json!({ "type": "http", "url": "http://x/api/mcp", "headers": {} }));
        let l = launch(&run, "opencode", false, None);
        assert!(l.args.windows(2).any(|w| w == ["--agent", "plan"]));
        let cfg: Value = serde_json::from_str(&l.env["OPENCODE_CONFIG_CONTENT"]).unwrap_or_default();
        assert_eq!(cfg["mcp"]["wisp"]["url"], "http://x/api/mcp");
        assert_eq!(l.stdin, Stdin::Bytes(b"fix it".to_vec()));
    }

    /// ADR-0135: the run's `plan_commands` reaches opencode's config: a Plan task you started reads with its shell, one
    /// from outside has none, both with edits off, even with nothing else in the config.
    #[test]
    fn a_plan_run_carries_its_read_only_rules() {
        let cfg = |plan_commands: bool| {
            let run = HarnessRun { cwd: "/w".into(), mode: Mode::Plan, plan_commands, ..HarnessRun::default() };
            let l = launch(&run, "opencode", false, Some(r#"{"permission":{"edit":"allow","bash":"allow"}}"#));
            serde_json::from_str::<Value>(&l.env["OPENCODE_CONFIG_CONTENT"]).unwrap_or_default()
        };
        let mine = cfg(true);
        assert_eq!(mine["permission"]["edit"], "deny");
        assert_eq!(mine["permission"]["bash"]["*"], "deny");
        assert_eq!(mine["permission"]["bash"]["git diff *"], "allow");
        assert_eq!(cfg(false)["permission"]["bash"], "deny");
        let edits = HarnessRun { cwd: "/w".into(), mode: Mode::Edits, plan_commands: true, ..HarnessRun::default() };
        assert!(!launch(&edits, "opencode", false, None).env.contains_key("OPENCODE_CONFIG_CONTENT"), "Edits as it was");
    }

    /// ADR-0249: a big connector's schemas filled the window before the first word, and the run never ended.
    #[test]
    fn opencode_1_reaches_mcp_tools_through_code_mode() {
        let mut run = HarnessRun { cwd: "/w".into(), prompt: "x".into(), ..HarnessRun::default() };
        assert_eq!(launch(&run, "opencode", false, None).env.get(CODE_MODE).map(String::as_str), Some("1"));
        assert!(!launch(&run, "opencode", true, None).env.contains_key(CODE_MODE), "opencode 2 has it on by itself");
        run.env.insert(CODE_MODE.into(), "0".into());
        assert!(!launch(&run, "opencode", false, None).env.contains_key(CODE_MODE), "the user's own value stays");
    }

    /// A computer with only the CLI's answers (`exec` by its arguments), its folders and its files: no real process.
    #[derive(Default)]
    struct FakeSys {
        out: std::collections::BTreeMap<String, (i32, String)>,
        dirs: std::collections::BTreeMap<String, Vec<String>>,
        files: std::collections::BTreeMap<String, String>,
        seen: Mutex<Vec<Vec<String>>>,
    }

    impl HarnessSys for FakeSys {
        fn exec(&self, req: ExecReq) -> BoxFuture<'_, Result<wisp_runtime_api::harness::ExecOut>> {
            let got = self.out.get(&req.args.join(" ")).cloned();
            if let Ok(mut s) = self.seen.lock() {
                s.push(req.args);
            }
            Box::pin(async move {
                let (code, stdout) = got.unwrap_or((1, String::new()));
                Ok(wisp_runtime_api::harness::ExecOut { code: Some(code), stdout, ..Default::default() })
            })
        }
        fn which(&self, _: &str) -> BoxFuture<'_, Option<String>> {
            Box::pin(async { None })
        }
        fn read_file(&self, p: &str) -> BoxFuture<'_, Option<String>> {
            // Windows joins a path with `\`
            let f = self.files.get(&p.replace('\\', "/")).cloned();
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

    /// ADR-0124: `opencode stats --days 7`, as captured (`core/tests/cli/stats.txt`), gives what opencode totals as
    /// spent and its tokens over 7 days, and no windows. A failed `stats` is no reading.
    #[tokio::test]
    async fn live_limits_reads_cost_and_tokens_from_opencode_stats() {
        let mut sys = FakeSys::default();
        sys.out.insert("stats --days 7".into(), (0, include_str!("../../core/tests/cli/stats.txt").into()));
        let h = OpencodeHarness::default();
        let got = h.live_limits(&sys, &BTreeMap::new()).await.unwrap_or_default();
        assert_eq!(got["windows"], json!([]));
        assert_eq!((got["cost"].as_f64(), got["costDays"].as_u64()), (Some(0.0), Some(7)));
        assert_eq!(got["tokens"]["input"].as_u64(), Some(30_300_000));
        assert_eq!(got["tokens"]["cacheRead"].as_u64(), Some(253_500_000));
        assert_eq!(sys.seen.lock().map(|s| s.clone()).unwrap_or_default(), [["stats", "--days", "7"]]);
        assert_eq!(h.live_limits(&FakeSys::default(), &BTreeMap::new()).await, None, "stats failed: nothing made up");
    }

    /// A task that starts before any detect still gets the flags of the opencode it runs, which is asked once.
    #[tokio::test]
    async fn a_run_before_the_first_detect_knows_the_version() {
        let mut sys = FakeSys::default();
        sys.out.insert("--version".into(), (0, "2.4.1\n".into()));
        let h = OpencodeHarness::default();
        let run = HarnessRun { prompt: "hi".into(), ..HarnessRun::default() };
        h.before_launch(&sys, &run).await;
        h.before_launch(&sys, &run).await;
        let args = h.launch(&run).map(|l| l.args).unwrap_or_default();
        assert!(args.windows(2).any(|w| w == ["--log-level", "error"]), "{args:?}");
        assert_eq!(sys.seen.lock().map(|s| s.len()).unwrap_or_default(), 1);
    }

    /// opencode 2 asks who may search the web the first time; `opencode run` can't, and failed the turn ("Cancelled a
    /// request for input this run cannot answer: Web Search"). A run gets a provider unless the user chose one.
    #[tokio::test]
    async fn an_opencode_2_run_can_search_the_web_unless_the_user_chose_who_does() {
        let dir = std::env::temp_dir().join(format!("wisp-oc-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("opencode")).unwrap();
        let mut run = HarnessRun { cwd: "/w/app".into(), mode: Mode::Edits, ..HarnessRun::default() };
        run.env.insert("XDG_DATA_HOME".into(), dir.to_string_lossy().into_owned());
        let sys = |version: &str, file: Option<(&str, &str)>| FakeSys {
            out: [("--version".to_owned(), (0, version.to_owned()))].into(),
            files: file.map(|(p, t)| (p.to_owned(), t.to_owned())).into_iter().collect(),
            ..FakeSys::default()
        };
        let search = async |sys: FakeSys, run: &HarnessRun| {
            let h = OpencodeHarness::default();
            h.before_launch(&sys, run).await;
            let l = h.launch(run).unwrap();
            let c = l.env.get(CONFIG).map(|c| serde_json::from_str::<Value>(c).unwrap()).unwrap_or_default();
            (c["websearch"].clone(), c["permission"]["websearch"].clone())
        };
        let default = json!({ "provider": "random" });
        let v2 = "opencode v2.6.7";
        assert_eq!(search(sys(v2, None), &run).await, (default.clone(), Value::Null));
        assert_eq!(search(sys("1.19.6", None), &run).await.0, Value::Null, "opencode 1 doesn't ask");
        for f in ["/home/test/.config/opencode/opencode.json", "/w/app/.opencode/opencode.jsonc", "/w/opencode.json"] {
            let off = "{ // mine\n \"websearch\": false,\n}";
            assert_eq!(search(sys(v2, Some((f, off))), &run).await.0, Value::Null, "{f}");
            assert_eq!(search(sys(v2, Some((f, r#"{"theme":"x"}"#))), &run).await.0, default, "{f}");
        }

        let capped = HarnessRun { capped: true, ..run.clone() };
        assert_eq!(search(sys(v2, None), &capped).await, (default.clone(), json!("ask")), "a capped run's searches wait");

        // chosen in opencode's own window, between two runs of one wisp
        let h = OpencodeHarness::default();
        let s = sys(v2, None);
        h.before_launch(&s, &run).await;
        assert!(h.launch(&run).unwrap().env.contains_key(CONFIG));
        let db = rusqlite::Connection::open(dir.join("opencode").join("opencode.db")).unwrap();
        db.execute_batch(
            r#"CREATE TABLE kv (key text PRIMARY KEY, value text NOT NULL); INSERT INTO kv VALUES ('websearch:provider', '"exa"');"#,
        )
        .unwrap();
        h.before_launch(&s, &run).await;
        assert!(!h.launch(&run).unwrap().env.contains_key(CONFIG), "their provider stays");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
