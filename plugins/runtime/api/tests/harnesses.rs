//! The one harness list (ADR-0158): built-ins first, then each source's, an id already taken dropped, so an added
//! ACP agent can never shadow a built-in harness or an earlier source's.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use wisp_kernel::{BoxFuture, Result};
use wisp_runtime_api::harness::{Harness, HarnessFound, HarnessInfo, HarnessRun, HarnessSys, Launch, RunDriver, merged};

struct H(HarnessInfo);

fn h(id: &str, name: &str) -> Arc<dyn Harness> {
    Arc::new(H(HarnessInfo { id: id.into(), name: name.into(), ..HarnessInfo::default() }))
}

impl Harness for H {
    fn info(&self) -> &HarnessInfo {
        &self.0
    }
    fn detect<'a>(&'a self, _sys: &'a dyn HarnessSys) -> BoxFuture<'a, HarnessFound> {
        Box::pin(async { HarnessFound::default() })
    }
    fn launch(&self, _run: &HarnessRun) -> Result<Launch> {
        Ok(Launch::default())
    }
    fn driver(&self, _run: &HarnessRun) -> Box<dyn RunDriver> {
        panic!("not run here")
    }
}

fn names(all: &[Arc<dyn Harness>]) -> Vec<String> {
    all.iter().map(|h| format!("{}={}", h.info().id, h.info().name)).collect()
}

#[test]
fn built_ins_come_first_and_an_id_already_taken_is_dropped() {
    let fixed = vec![h("claude", "Claude Code"), h("opencode", "opencode")];
    let acp = vec![h("opencode", "OpenCode via ACP"), h("opencode-acp", "OpenCode (ACP)"), h("goose", "goose")];
    let other = vec![h("goose", "goose again"), h("kimi", "Kimi")];
    let all = merged(fixed, [acp, other]);
    assert_eq!(names(&all), ["claude=Claude Code", "opencode=opencode", "opencode-acp=OpenCode (ACP)", "goose=goose", "kimi=Kimi"]);
}

#[test]
fn no_sources_is_the_built_ins_alone() {
    let all = merged(vec![h("codex", "Codex")], Vec::<Vec<Arc<dyn Harness>>>::new());
    assert_eq!(names(&all), ["codex=Codex"]);
}
