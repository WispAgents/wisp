//! The catalogue events a tool call stands for (ADR-0021; v1 routes/control.js, internal.js, connectors.js):
//! a task's agent launching tasks (`wisp_launch`), acting on one (`wisp_task`) or asking you (`ask_user`), and the crew and connector
//! tools an agent or the user (`wisp mcp`) called. Only after the call worked; `agent` is the caller's harness, filled in by the host.

use serde_json::{Map, Value, json};

/// `(event, props)` for tool `name` called with `args`; `agent_side`: a task's agent called it (not `wisp mcp`).
pub fn of(name: &str, args: &Map<String, Value>, agent_side: bool) -> Option<(&'static str, Value)> {
    let s = |k: &str| args.get(k).and_then(Value::as_str).filter(|v| !v.is_empty());
    let by = if agent_side { "agent" } else { "user" };
    match name {
        "wisp_launch" if agent_side => Some((
            "agent_launch",
            json!({ "harness": s("agent").unwrap_or("auto"), "machine": s("machine").is_some(), "team": args.get("team").is_some_and(|t| !t.is_null()) || s("preset").is_some() }),
        )),
        "wisp_task" if agent_side => Some(("agent_task", json!({ "action": s("action").unwrap_or("") }))),
        // v1 internal.js /internal/ask: the agent's question (runtime.ask is also asked by others, a goal's judge)
        "ask_user" if agent_side => Some(("ask_user", json!({}))),
        "wisp_crew_add" | "wisp_crew_edit" | "wisp_crew_remove" | "wisp_crew_kit" => {
            Some(("crew_tool", json!({ "by": by, "op": name.trim_start_matches("wisp_crew_") })))
        }
        "wisp_connector_add" | "wisp_connector_signin" => Some((
            "connector_tool",
            json!({ "op": name.trim_start_matches("wisp_connector_"), "transport": s("transport").or_else(|| s("url").map(|_| "http")).unwrap_or("stdio") }),
        )),
        _ => None,
    }
}

/// One tool call, as `mcp_tool` (ADR-0159) counts it.
#[derive(Debug, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)] // each is its own property of the event
pub struct ToolUse<'a> {
    pub name: &'a str,
    /// a tool wisp has (built in or a plugin's): an unknown name is a client's text, so it goes as `unknown`
    pub known: bool,
    /// a plugin's tool, not one of wisp's own
    pub contributed: bool,
    pub ok: bool,
    pub ms: u64,
    /// a task's agent called it (not the user's editor)
    pub agent_side: bool,
    /// where the call came in: `mcp`, unless it came through `mcp.rpc` from elsewhere
    pub surface: Option<&'a str>,
}

/// `mcp_tool`'s props: whatever the tool, never its arguments or answer.
pub fn tool_used(u: &ToolUse<'_>) -> Value {
    json!({
        "tool": if u.known { u.name } else { "unknown" },
        "by": if u.agent_side { "agent" } else { "user" },
        "contributed": u.contributed,
        "ok": u.ok,
        "ms": u.ms,
        "surface": u.surface.unwrap_or("mcp"),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_call_is_one_mcp_tool_with_its_name_never_its_args() {
        let u = ToolUse { name: "wisp_list", known: true, contributed: false, ok: true, ms: 12, agent_side: true, surface: None };
        assert_eq!(
            tool_used(&u),
            json!({ "tool": "wisp_list", "by": "agent", "contributed": false, "ok": true, "ms": 12, "surface": "mcp" })
        );
        let p = tool_used(&ToolUse { name: "my secret prompt", known: false, ok: false, agent_side: false, surface: Some("cli"), ..u });
        assert_eq!((p["tool"].as_str(), p["by"].as_str(), p["surface"].as_str()), (Some("unknown"), Some("user"), Some("cli")));
        assert_eq!(tool_used(&ToolUse { name: "workflows_run", contributed: true, ..u })["contributed"], true);
    }

    #[test]
    fn tool_calls_count_as_their_catalogue_events() {
        let a = |v: Value| v.as_object().cloned().unwrap();
        let (e, p) = of("wisp_launch", &a(json!({ "agent": "codex" })), true).unwrap();
        assert_eq!((e, p["harness"].as_str()), ("agent_launch", Some("codex")));
        assert_eq!(of("wisp_launch", &a(json!({})), false), None, "the user's own editor launching isn't an agent's launch");
        assert_eq!(of("wisp_task", &a(json!({ "action": "reply" })), true).unwrap().1["action"], "reply");
        let (e, p) = of("wisp_crew_kit", &a(json!({})), true).unwrap();
        assert_eq!((e, p["by"].as_str(), p["op"].as_str()), ("crew_tool", Some("agent"), Some("kit")));
        assert_eq!(of("wisp_connector_add", &a(json!({ "url": "https://x" })), true).unwrap().1["transport"], "http");
        assert_eq!(of("wisp_list", &a(json!({})), false), None);
        assert_eq!(of("ask_user", &a(json!({ "question": "which db?" })), true), Some(("ask_user", json!({}))), "never the question");
    }
}
