//! What wisp.mcp lists to a run's agent: its `approve` tool where the harness passes it as its permission prompt
//! (v1 set `WISP_APPROVE` on the `mcp-ask.js` child). Unlisted, Claude Code stops before its first turn with "MCP tool
//! `mcp__wisp__approve` (passed via --permission-prompt-tool) not found" in Edits and a gated side discussion.

use wisp_mcp_api::{SessionInfo, SessionSet, SessionSetArgs};
use wisp_runtime_api::harness::{HarnessInfo, HarnessRun};
use wisp_runtime_api::model::Session;

use crate::runtime::Runtime;

impl Runtime {
    /// Tells wisp.mcp whether this run's agent gets `approve`, on every run with wisp's server (a mode change turns it
    /// off again). Best-effort: wisp.mcp switched off has no server to list it on, and the run says so itself.
    pub(crate) async fn say_approve(&self, s: &Session, run: &HarnessRun, info: &HarnessInfo) {
        if !run.mcp_servers.contains_key("wisp") {
            return;
        }
        let approve = info.approve_tool.is_some() && run.approves();
        let args = SessionSetArgs { session: s.id.0.clone(), info: Some(SessionInfo { approve, ..SessionInfo::default() }) };
        if let Err(e) = crate::calls::run::<SessionSet>(&*self.host, args).await {
            tracing::warn!(task = %s.id.0, "couldn't tell wisp.mcp the run's tools: {}", e.message);
        }
    }
}
