//! What went into a Claude Code run's first request (ADR-0208), in the shape `wisp_runtime_core::context` merges:
//! the lists system init names (tools, each MCP server with its status, skills, agents) and what `claude -p /context`
//! prints (tokens by category, the memory files, skills, MCP tools and agents with theirs). `/context` is the CLI's own
//! command: it calls no model and costs nothing.

use serde_json::{Map, Value, json};

use crate::line::Line;
use crate::msg;

/// An MCP server as both lists name it: init's `claude.ai Claude Docs` is the tools' `claude_ai_Claude_Docs`.
fn norm(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect()
}

fn names(v: &Value) -> Vec<Value> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|n| json!({ "name": n })).collect()
}

/// System init's part: the model, the CLI's version, the mode, the built-in tools, each MCP server with its status
/// and how many tools it gave, the skills and the agents.
pub fn from_init(msg: &Line, tools: &Value) -> Value {
    let all: Vec<&str> = tools.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut mcp: Vec<Map<String, Value>> = Vec::new();
    for s in msg::value(msg.mcp_servers).as_array().into_iter().flatten() {
        let Some(name) = s.get("name").and_then(Value::as_str) else { continue };
        let mut m = Map::new();
        m.insert("name".into(), name.into());
        if let Some(st) = s.get("status").and_then(Value::as_str) {
            m.insert("status".into(), st.into());
        }
        mcp.push(m);
    }
    // `mcp__<server>__<tool>`: the server's tool count (a server init doesn't list still shows)
    for t in &all {
        let Some((server, _)) = t.strip_prefix("mcp__").and_then(|r| r.split_once("__")) else { continue };
        let id = norm(server);
        let at = mcp.iter().position(|m| m.get("name").and_then(Value::as_str).is_some_and(|n| norm(n) == id));
        let i = at.unwrap_or_else(|| {
            mcp.push(Map::from_iter([("name".to_owned(), Value::from(server))]));
            mcp.len() - 1
        });
        if let Some(m) = mcp.get_mut(i) {
            let n = m.get("tools").and_then(Value::as_u64).unwrap_or(0) + 1;
            m.insert("tools".into(), n.into());
        }
    }
    let builtin: Vec<&str> = all.iter().copied().filter(|t| !t.starts_with("mcp__")).collect();
    let mut out = json!({
        "tools": builtin,
        "mcp": mcp,
        "skills": names(&msg::value(msg.skills)),
        "agents": names(&msg::value(msg.agents)),
    });
    // not its permission mode: wisp runs Plan that runs commands as `bypassPermissions` in a sandbox, so the task's own
    // mode (wisp's view) says it better
    for (k, raw) in [("model", msg.model), ("version", msg.claude_code_version)] {
        if let Some(s) = msg::value(raw).as_str().filter(|s| !s.is_empty()) {
            out[k] = s.into();
        }
    }
    out
}

/// `3.5k`, `~110`, `85k`, `1.2M`, `823`: tokens as a number.
fn tokens(s: &str) -> Option<u64> {
    let s = s.trim().trim_start_matches('~').replace(',', "");
    let (num, mul) = match s.chars().last()? {
        'k' | 'K' => (&s[..s.len() - 1], 1_000.0),
        'm' | 'M' => (&s[..s.len() - 1], 1_000_000.0),
        _ => (s.as_str(), 1.0),
    };
    let v = num.trim().parse::<f64>().ok()? * mul;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (v.is_finite() && v >= 0.0).then(|| v.round() as u64)
}

/// A markdown table's rows under a `### ` heading, its header and rule skipped.
fn tables(md: &str) -> Vec<(String, Vec<Vec<String>>)> {
    let mut out: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    for line in md.lines() {
        let l = line.trim();
        if let Some(h) = l.strip_prefix("### ") {
            out.push((h.trim().to_owned(), Vec::new()));
        } else if l.starts_with('|')
            && let Some((_, rows)) = out.last_mut()
        {
            let cells: Vec<String> = l.trim_matches('|').split('|').map(|c| c.trim().to_owned()).collect();
            if cells.iter().all(|c| c.chars().all(|ch| ch == '-' || ch == ':')) {
                continue;
            }
            rows.push(cells);
        }
    }
    // the first row of each is its header
    for (_, rows) in &mut out {
        if !rows.is_empty() {
            rows.remove(0);
        }
    }
    out
}

/// A `/context` category as the turn's: an id the UI names, and the CLI's label for one it doesn't know.
fn category(label: &str) -> Option<&'static str> {
    Some(match label {
        "System prompt" => "system",
        "System tools" => "tools",
        "MCP tools" => "mcp",
        "MCP server instructions" => "mcpInstructions",
        "Custom agents" => "agents",
        "Memory files" => "files",
        "Skills" => "skills",
        "Messages" => "message",
        _ => return None,
    })
}

/// What `claude -p /context --output-format json` printed, as the turn's context: the window, tokens by category (the
/// free space and the autocompact buffer are no part of the request; a deferred category is counted apart, as what
/// stays out until searched), and the memory files, skills, MCP servers and agents with their tokens. None: it isn't
/// `/context`'s answer (an older CLI, a sign-in error).
pub fn from_probe(stdout: &str) -> Option<Value> {
    let v: Value = stdout.lines().rev().find_map(|l| serde_json::from_str::<Value>(l.trim()).ok().filter(|v| v.get("result").is_some()))?;
    if v.get("is_error").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let md = v.get("result")?.as_str()?;
    if !md.contains("Context Usage") {
        return None;
    }
    let mut out = json!({});
    // **Tokens:** 25.9k / 400k (6%)
    if let Some(l) = md.lines().find(|l| l.contains("**Tokens:**")) {
        let rest = l.split("**Tokens:**").nth(1).unwrap_or("");
        let mut parts = rest.split('/');
        if let Some(n) = parts.next().and_then(tokens) {
            out["estimate"] = n.into();
        }
        if let Some(w) = parts.next().and_then(|w| w.split_whitespace().next()).and_then(tokens) {
            out["window"] = w.into();
        }
    }
    let (mut cats, mut deferred) = (Vec::new(), 0u64);
    for (head, rows) in tables(md) {
        let cell = |r: &[String], i: usize| r.get(i).cloned().unwrap_or_default();
        match head.as_str() {
            "Estimated usage by category" => {
                for r in &rows {
                    let (label, n) = (cell(r, 0), tokens(&cell(r, 1)).unwrap_or(0));
                    if label.contains("(deferred)") {
                        deferred += n;
                    } else if label != "Free space" && label != "Autocompact buffer" && n > 0 {
                        let id = category(&label).map_or_else(|| label.to_lowercase().replace(' ', "-"), str::to_owned);
                        cats.push(json!({ "id": id, "label": label, "tokens": n }));
                    }
                }
            }
            "Memory Files" => {
                out["files"] = rows
                    .iter()
                    .map(|r| {
                        let kind = match cell(r, 0).as_str() {
                            "AutoMem" => "memory".to_owned(),
                            k => k.to_lowercase(),
                        };
                        json!({ "path": cell(r, 1), "kind": kind, "tokens": tokens(&cell(r, 2)) })
                    })
                    .collect();
            }
            "Skills" => {
                out["skills"] = rows
                    .iter()
                    .map(|r| json!({ "name": cell(r, 0), "source": cell(r, 1).to_lowercase(), "tokens": tokens(&cell(r, 2)) }))
                    .collect();
            }
            "Custom Agents" => {
                out["agents"] = rows
                    .iter()
                    .map(|r| json!({ "name": cell(r, 0), "source": cell(r, 1).to_lowercase(), "tokens": tokens(&cell(r, 2)) }))
                    .collect();
            }
            "MCP Tools" => {
                let mut servers: Vec<(String, u64)> = Vec::new();
                for r in &rows {
                    let s = cell(r, 1);
                    match servers.iter_mut().find(|(n, _)| *n == s) {
                        Some(x) => x.1 += 1,
                        None => servers.push((s, 1)),
                    }
                }
                out["mcp"] = servers.into_iter().map(|(name, n)| json!({ "name": name, "tools": n })).collect();
            }
            _ => {}
        }
    }
    if !cats.is_empty() {
        out["categories"] = cats.into();
    }
    if deferred > 0 {
        out["deferred"] = deferred.into();
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A real `/context` (claude 2.1.345), cut to a few rows of each table.
    const PROBE: &str = "## Context Usage\n\n**Model:** claude-haiku-5-5  \n**Tokens:** 25.9k / 400k (6%)\n\n### Estimated usage by category\n\n| Category | Tokens | Percentage |\n|----------|--------|------------|\n| System prompt | 3.5k | 0.9% |\n| System tools | 1.3k | 0.3% |\n| MCP tools | 723 | 0.2% |\n| MCP tools (deferred) | 85k | 21.2% |\n| System tools (deferred) | 15.2k | 3.8% |\n| Memory files | 8.8k | 2.2% |\n| Skills | 9.9k | 2.5% |\n| Messages | 823 | 0.2% |\n| Free space | 341.1k | 85.3% |\n| Autocompact buffer | 33k | 8.3% |\n\n### MCP Tools\n\n| Tool | Server | Tokens |\n|------|--------|--------|\n| mcp__claude_ai_Claude_Docs__batch | claude_ai_Claude_Docs | 158 |\n| mcp__claude_ai_Claude_Docs__create | claude_ai_Claude_Docs | 244 |\n| mcp__wisp-cloud__wisp_get | wisp-cloud | 111 |\n\n### Custom Agents\n\n| Agent Type | Source | Tokens |\n|------------|--------|--------|\n| posthog:error-analyzer | Plugin | 60 |\n\n### Memory Files\n\n| Type | Path | Tokens |\n|------|------|--------|\n| Project | /r/CLAUDE.md | 182 |\n| Project | /r/AGENTS.md | 5.5k |\n| AutoMem | /h/.claude/projects/r/memory/MEMORY.md | 3.1k |\n\n### Skills\n\n| Skill | Source | Tokens |\n|-------|--------|--------|\n| deploy-wisp-grid | User | ~110 |\n| add-command | Project | ~30 |\n";

    #[test]
    fn context_reads_the_window_categories_and_tables() {
        let stdout = json!({ "type": "result", "is_error": false, "result": PROBE }).to_string();
        let c = from_probe(&stdout).unwrap();
        assert_eq!(c["estimate"], 25_900);
        assert_eq!(c["window"], 400_000);
        assert_eq!(c["deferred"], 100_200, "MCP and system tools kept out until searched");
        let ids: Vec<&str> = c["categories"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["system", "tools", "mcp", "files", "skills", "message"], "no free space, buffer or deferred rows");
        assert_eq!(c["files"][1], json!({ "path": "/r/AGENTS.md", "kind": "project", "tokens": 5500 }));
        assert_eq!(c["files"][2]["kind"], "memory");
        assert_eq!(c["skills"][0], json!({ "name": "deploy-wisp-grid", "source": "user", "tokens": 110 }));
        assert_eq!(c["mcp"], json!([{ "name": "claude_ai_Claude_Docs", "tools": 2 }, { "name": "wisp-cloud", "tools": 1 }]));
        assert_eq!(c["agents"][0]["tokens"], 60);
    }

    #[test]
    fn an_error_or_another_answer_is_no_context() {
        assert!(from_probe(&json!({ "is_error": true, "result": PROBE }).to_string()).is_none());
        assert!(from_probe(&json!({ "result": "Not logged in" }).to_string()).is_none());
        assert!(from_probe("").is_none());
    }

    #[test]
    fn init_names_servers_with_their_status_and_tool_counts() {
        let line = r#"{"type":"system","subtype":"init","model":"claude-haiku-5-5","claude_code_version":"2.1.345","permissionMode":"default","tools":["Bash","Read","mcp__wisp__ask_user","mcp__wisp__delegate","mcp__claude_ai_Claude_Docs__batch"],"mcp_servers":[{"name":"wisp","status":"connected"},{"name":"claude.ai Claude Docs","status":"connected"},{"name":"posthog","status":"failed"}],"skills":["wisp","deploy"],"agents":["Explore"]}"#;
        let msg: Line = serde_json::from_str(line).unwrap();
        let c = from_init(&msg, &msg::value(msg.tools));
        assert_eq!(c["tools"], json!(["Bash", "Read"]));
        assert_eq!(
            c["mcp"],
            json!([{ "name": "wisp", "status": "connected", "tools": 2 }, { "name": "claude.ai Claude Docs", "status": "connected", "tools": 1 }, { "name": "posthog", "status": "failed" }])
        );
        assert_eq!(c["skills"], json!([{ "name": "wisp" }, { "name": "deploy" }]));
        assert_eq!((c["model"].as_str(), c["version"].as_str()), (Some("claude-haiku-5-5"), Some("2.1.345")));
        assert!(c.get("mode").is_none(), "the task's mode is wisp's to say");
    }

    #[test]
    fn tokens_read_the_clis_shorthand() {
        assert_eq!(tokens("3.5k"), Some(3500));
        assert_eq!(tokens("~110"), Some(110));
        assert_eq!(tokens("1.2M"), Some(1_200_000));
        assert_eq!(tokens("n/a"), None);
    }
}
