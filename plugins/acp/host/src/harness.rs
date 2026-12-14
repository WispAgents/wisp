//! One declared ACP agent as a `Harness` (ADR-0158 §6–7): its launch writes `initialize` first and keeps stdin open
//! (`Stdin::Stream`), and `wisp-acp-core`'s client drives the rest.

use std::collections::BTreeMap;

use wisp_acp_api::TestResult;
use wisp_acp_core::auth::KeyAuth;
use wisp_acp_core::client::File;
use wisp_acp_core::{AcpClient, AgentSpec, Plan};
use wisp_kernel::{BoxFuture, Result};
use wisp_runtime_api::Harness;
use wisp_runtime_api::harness::{
    HarnessFound, HarnessInfo, HarnessModel, HarnessRun, HarnessSys, Launch, RunDriver, SetupTip, Stdin, pure,
};

/// How long Stop waits after `session/cancel` before the agent's tree is ended.
const STOP_GRACE_MS: u64 = 3_000;

#[derive(Debug)]
pub struct AcpHarness {
    info: HarnessInfo,
    spec: AgentSpec,
    /// the env with its `${secret:…}` read (never on argv: ADR-0116)
    env: BTreeMap<String, String>,
    test: Option<TestResult>,
    /// a key it takes in `authenticate`, sent before each run's session (ADR-0166)
    auth: Option<KeyAuth>,
}

impl AcpHarness {
    pub fn new(id: &str, spec: AgentSpec, env: BTreeMap<String, String>, test: Option<TestResult>) -> Self {
        let info = HarnessInfo {
            id: id.to_owned(),
            name: spec.label(id).to_owned(),
            models: vec![HarnessModel {
                id: String::new(),
                label: "Default".into(),
                hint: Some(format!("Whatever {} is set to", spec.label(id))),
                efforts: None,
                resolves: None,
            }],
            // ACP has no system prompt field yet: the runtime puts wisp's ahead of the first prompt
            system_prompt_flag: false,
            ..HarnessInfo::default()
        };
        Self { info, spec, env, test, auth: None }
    }

    #[must_use]
    pub fn with_auth(mut self, auth: Option<KeyAuth>) -> Self {
        self.auth = auth;
        self
    }

    pub fn spec(&self) -> &AgentSpec {
        &self.spec
    }
}

/// The run as the ACP client takes it.
pub fn plan_of(run: &HarnessRun) -> Plan {
    Plan {
        cwd: run.cwd.clone(),
        dirs: run.dirs.clone(),
        prompt: run.prompt.clone(),
        files: run
            .attachments
            .iter()
            .filter_map(|a| a.path.clone().map(|path| File { path, name: a.name.clone(), mime: a.mime.clone(), size: a.size }))
            .collect(),
        resume_id: run.resume_id.clone().filter(|_| !run.fork),
        mode: run.mode,
        mcp_servers: run.mcp_servers.clone(),
        grants: run.grants.clone(),
        auth: None,
    }
}

impl Harness for AcpHarness {
    fn info(&self) -> &HarnessInfo {
        &self.info
    }

    fn detect<'a>(&'a self, sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async move {
            let Some(bin) = sys.which(&self.spec.command).await else {
                return HarnessFound {
                    available: false,
                    error: Some(format!("{} isn't on this computer's PATH", self.spec.command)),
                    ..HarnessFound::default()
                };
            };
            let t = self.test.as_ref();
            HarnessFound {
                available: true,
                version: t.map(|t| t.version.clone()).filter(|v| !v.is_empty()),
                error: t.filter(|t| !t.ok).and_then(|t| t.error.clone()),
                signed_in: t.filter(|t| t.signed_out).map(|_| false),
                bin: Some(bin),
                // not Tested yet: Checking, not Ready, until its first Test lands (it asks for detection then)
                checking: t.is_none(),
                ..HarnessFound::default()
            }
        })
    }

    fn launch(&self, run: &HarnessRun) -> Result<Launch> {
        Ok(Launch {
            program: self.spec.command.clone(),
            args: self.spec.args.clone(),
            env: self.env.clone(),
            cwd: run.cwd.clone(),
            stdin: Stdin::Stream(AcpClient::first()),
            stop_grace_ms: Some(STOP_GRACE_MS),
            ..Launch::default()
        })
    }

    fn driver(&self, run: &HarnessRun) -> Box<dyn RunDriver> {
        pure(AcpClient::new(Plan { auth: self.auth.clone(), ..plan_of(run) }))
    }

    /// ADR-0217: a follow-up is one more `session/prompt` on the open session (its client's `Join`)
    fn joins(&self, live: &HarnessRun) -> bool {
        live.join
    }

    fn program(&self) -> Option<String> {
        Some(self.spec.command.clone())
    }

    fn setup(&self, _platform: &str) -> Option<SetupTip> {
        Some(SetupTip {
            tip: format!("Install {} so `{}` is on your PATH, then Re-check.", self.info.name, self.spec.command),
            command: None,
            url: Some(self.spec.website.clone()).filter(|u| !u.is_empty()),
        })
    }
}

#[cfg(test)]
mod tests {
    use wisp_runtime_api::model::Mode;

    use super::*;

    fn spec() -> AgentSpec {
        AgentSpec {
            name: "Gemini CLI".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "@google/gemini-cli@0.72.0".into(), "--acp".into()],
            ..AgentSpec::default()
        }
    }

    #[test]
    fn the_launch_writes_initialize_and_keeps_stdin_open_with_secrets_in_the_env() {
        let env = BTreeMap::from([("GEMINI_API_KEY".to_owned(), "k".to_owned())]);
        let h = AcpHarness::new("gemini", spec(), env, None);
        assert_eq!(h.info().name, "Gemini CLI");
        let run = HarnessRun { cwd: "/r/app".into(), prompt: "hi".into(), mode: Mode::Edits, ..HarnessRun::default() };
        let l = h.launch(&run).unwrap_or_default();
        assert_eq!(l.program, "npx");
        assert!(!l.args.iter().any(|a| a.contains('k') && a.len() == 1), "the key is never on argv");
        assert_eq!(l.env.get("GEMINI_API_KEY").map(String::as_str), Some("k"));
        assert_eq!(l.cwd, "/r/app");
        let Stdin::Stream(first) = l.stdin else { panic!("a stream") };
        assert!(String::from_utf8_lossy(&first).contains("\"initialize\""));
    }

    /// Only `which` answers: on PATH or not.
    struct Path(bool);

    impl HarnessSys for Path {
        fn exec(&self, _: wisp_runtime_api::harness::ExecReq) -> BoxFuture<'_, Result<wisp_runtime_api::harness::ExecOut>> {
            Box::pin(async { Ok(wisp_runtime_api::harness::ExecOut::default()) })
        }
        fn which(&self, p: &str) -> BoxFuture<'_, Option<String>> {
            let b = self.0.then(|| format!("/bin/{p}"));
            Box::pin(async move { b })
        }
        fn read_file(&self, _: &str) -> BoxFuture<'_, Option<String>> {
            Box::pin(async { None })
        }
        fn write_file(&self, _: &str, _: String) -> BoxFuture<'_, Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn list_dir(&self, _: &str) -> BoxFuture<'_, Vec<String>> {
            Box::pin(async { Vec::new() })
        }
        fn env(&self, _: &str) -> Option<String> {
            None
        }
        fn home(&self) -> String {
            "/home/t".into()
        }
        fn platform(&self) -> String {
            "darwin".into()
        }
    }

    /// QA 2026-12-04: Settings → Agents said Ready before an agent's first Test answered. Untested, it's found but
    /// still checking; tested, it's what the Test said; not on PATH, it's missing whatever was tested.
    #[tokio::test]
    async fn an_agent_is_checking_until_its_first_test_answers() {
        let found = AcpHarness::new("gemini", spec(), BTreeMap::new(), None).detect(&Path(true)).await;
        assert!(found.available && found.checking && found.signed_in.is_none(), "{found:?}");
        let out = TestResult { ok: true, signed_out: true, ..TestResult::default() };
        let found = AcpHarness::new("gemini", spec(), BTreeMap::new(), Some(out)).detect(&Path(true)).await;
        assert!(found.available && !found.checking && found.signed_in == Some(false), "{found:?}");
        let found = AcpHarness::new("gemini", spec(), BTreeMap::new(), None).detect(&Path(false)).await;
        assert!(!found.available && !found.checking && found.error.is_some(), "{found:?}");
    }

    #[test]
    fn a_fork_never_resumes_the_original() {
        let run = HarnessRun { resume_id: Some("s1".into()), fork: true, ..HarnessRun::default() };
        assert_eq!(plan_of(&run).resume_id, None);
        let run = HarnessRun { resume_id: Some("s1".into()), ..HarnessRun::default() };
        assert_eq!(plan_of(&run).resume_id.as_deref(), Some("s1"));
    }
}
