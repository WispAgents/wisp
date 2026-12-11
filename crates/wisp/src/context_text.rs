//! What went into a task's first request (ADR-0208) in the terminal, for `wisp show <id> --context` and the TUI's `c`
//! overlay: the GUI dialog's panel as text, in its words (`packages/shell/src/frame/context-view.ts`), and the one
//! line the TUI draws under the first prompt, as the GUI's chip. `runtime.contextPeek` writes it. Pure, for tests.

use serde_json::Value;

/// The title, as the GUI's dialog says it.
pub const TITLE: &str = "What went into this request";

/// Nothing yet: the switch is off, or the run hasn't started.
pub const EMPTY: &str = "Nothing yet: wisp fills this in as the agent starts (Settings → General → What went in).";

/// The context a turn row carries (`ext["wisp.runtime"].context`), if any.
pub fn of_turn(turn: &Value) -> Option<&Value> {
    turn.pointer("/ext/wisp.runtime/context").or_else(|| turn.pointer("/body/ext/wisp.runtime/context")).filter(|c| c.is_object())
}

/// Tokens in the CLI's shorthand: 823, 3.5k, 25.9k, 1.2M.
pub fn tokens(n: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let f = n as f64;
    let short = |v: f64, unit: &str| format!("{}{unit}", format!("{v:.1}").trim_end_matches(".0"));
    if n >= 1_000_000 {
        short(f / 1_000_000.0, "M")
    } else if n >= 1000 {
        short(f / 1000.0, "k")
    } else {
        n.to_string()
    }
}

fn list<'a>(c: &'a Value, k: &str) -> &'a [Value] {
    c.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// An MCP server that is up (or that wisp passed and the CLI hasn't said more of).
fn fine(status: &str) -> bool {
    matches!(status, "" | "connected" | "configured")
}

/// The line under the first prompt: `37.1k tokens in · 3 instruction files · 4 MCP servers (2 not connected) · 168
/// skills`. None: the turn has no context.
pub fn context_line(turn: &Value) -> Option<String> {
    let c = of_turn(turn)?;
    let mut parts = Vec::new();
    if let Some(n) = c.get("total").and_then(Value::as_u64) {
        parts.push(format!("{} tokens in", tokens(n)));
    } else if let Some(n) = c.get("estimate").and_then(Value::as_u64) {
        parts.push(format!("~{} tokens in", tokens(n)));
    }
    let files = list(c, "files").len();
    if files > 0 {
        parts.push(plural(files, "instruction file"));
    }
    let mcp = list(c, "mcp");
    if !mcp.is_empty() {
        let bad = mcp.iter().filter(|x| !fine(s(x, "status"))).count();
        let more = if bad > 0 { format!(" ({bad} not connected)") } else { String::new() };
        parts.push(format!("{}{more}", plural(mcp.len(), "MCP server")));
    }
    let skills = list(c, "skills").len();
    if skills > 0 {
        parts.push(plural(skills, "skill"));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn cat(id: &str) -> Option<&'static str> {
    Some(match id {
        "system" => "System prompt",
        "tools" => "Built-in tools",
        "mcp" => "MCP tools",
        "mcpInstructions" => "MCP instructions",
        "files" => "Instructions",
        "skills" => "Skills",
        "agents" => "Agents",
        "message" => "Your message",
        _ => return None,
    })
}

fn kind(k: &str) -> &str {
    if k == "memory" { "auto memory" } else { k }
}

fn status(st: &str) -> &str {
    match st {
        "configured" => "from wisp",
        "needs-auth" => "needs sign-in",
        "pending" => "connecting",
        x => x,
    }
}

fn mode(m: &str) -> &str {
    match m {
        "plan" => "Plan",
        "edits" => "Edits",
        "auto" => "Full auto",
        x => x,
    }
}

/// A path as the dialog shows it: inside the task's folder, from there; inside home, from `~`.
pub fn short_path(p: &str, cwd: &str, home: &str) -> String {
    let dirs = if cwd.is_empty() {
        Vec::new()
    } else {
        // the CLI names files by their real path (macOS's /tmp is /private/tmp)
        vec![cwd.to_owned(), format!("/private{cwd}"), cwd.strip_prefix("/private").unwrap_or(cwd).to_owned()]
    };
    for d in dirs {
        if let Some(rest) = p.strip_prefix(&format!("{d}/")) {
            return rest.to_owned();
        }
    }
    match p.strip_prefix(&format!("{home}/")) {
        Some(rest) if !home.is_empty() => format!("~/{rest}"),
        _ => p.to_owned(),
    }
}

fn sized(i: &Value) -> Option<String> {
    let n = i.get("tokens").and_then(Value::as_u64)?;
    let approx = i.get("approx").and_then(Value::as_bool) == Some(true);
    Some(format!("{}{}", if approx { "~" } else { "" }, tokens(n)))
}

fn sum(items: &[Value]) -> u64 {
    items.iter().filter_map(|i| i.get("tokens").and_then(Value::as_u64)).sum()
}

fn row(cells: &[&str]) -> String {
    format!("  {}", cells.iter().filter(|c| !c.is_empty()).copied().collect::<Vec<_>>().join(" · "))
}

/// The dialog as text, top to bottom: the total, the categories, then instructions, MCP servers, skills, agents and
/// built-in tools, the deferred note and the foot (harness, version, model, mode). `harness`: its name ("Claude
/// Code"); `cwd`, `home` shorten the paths.
pub fn context_lines(c: &Value, cwd: &str, home: &str, harness: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (total, estimate) = (c.get("total").and_then(Value::as_u64), c.get("estimate").and_then(Value::as_u64));
    if let Some(size) = total.or(estimate) {
        let label = if total.is_some() { "input tokens" } else { "input tokens, estimated before the first answer" };
        let of = c.get("window").and_then(Value::as_u64).filter(|w| *w > 0).map_or(String::new(), |w| {
            let pct = ((size * 100 + w / 2) / w).max(1);
            format!(" of {} ({pct}%)", tokens(w))
        });
        out.push(format!("{}{} {label}{of}", if total.is_some() { "" } else { "~" }, tokens(size)));
    }
    for x in list(c, "categories") {
        let n = x.get("tokens").and_then(Value::as_u64).unwrap_or(0);
        if n > 0 {
            let id = s(x, "id");
            let label = cat(id).unwrap_or_else(|| Some(s(x, "label")).filter(|l| !l.is_empty()).unwrap_or(id));
            out.push(format!("  {label}: {}", tokens(n)));
        }
    }
    let files = list(c, "files");
    if !files.is_empty() {
        let n = sum(files);
        let approx = if files.iter().any(|f| f.get("approx").and_then(Value::as_bool) == Some(true)) { "~" } else { "" };
        let size = if n > 0 { format!(" · {approx}{}", tokens(n)) } else { String::new() };
        out.extend([String::new(), format!("Instructions ({}{size})", plural(files.len(), "file"))]);
        for f in files {
            let p = Some(s(f, "path")).filter(|p| !p.is_empty()).unwrap_or_else(|| s(f, "name"));
            out.push(row(&[&short_path(p, cwd, home), kind(s(f, "kind")), &sized(f).unwrap_or_default()]));
        }
    }
    let mcp = list(c, "mcp");
    if !mcp.is_empty() {
        let bad = mcp.iter().filter(|x| !fine(s(x, "status"))).count();
        let more = if bad > 0 { format!(" · {bad} not connected") } else { String::new() };
        out.extend([String::new(), format!("MCP servers ({}{more})", mcp.len())]);
        for x in mcp {
            let n = x.get("tools").and_then(Value::as_u64).map_or(String::new(), |n| plural(usize::try_from(n).unwrap_or(0), "tool"));
            let warn = if fine(s(x, "status")) { "" } else { "! " };
            out.push(row(&[&format!("{warn}{}", s(x, "name")), status(s(x, "status")), &n]));
        }
    }
    for (k, title) in [("skills", "Skills"), ("agents", "Agents")] {
        let items = list(c, k);
        if items.is_empty() {
            continue;
        }
        let n = sum(items);
        let size = if n > 0 { format!(" · {}", tokens(n)) } else { String::new() };
        out.extend([String::new(), format!("{title} ({}{size})", items.len())]);
        out.extend(items.iter().map(|i| row(&[s(i, "name"), s(i, "source"), &sized(i).unwrap_or_default()])));
    }
    let tools = list(c, "tools");
    if !tools.is_empty() {
        out.extend([String::new(), format!("Built-in tools ({})", tools.len())]);
        out.push(format!("  {}", tools.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
    }
    if out.first().is_some_and(String::is_empty) {
        out.remove(0);
    }
    if out.is_empty() {
        return vec![EMPTY.to_owned()];
    }
    if let Some(n) = c.get("deferred").and_then(Value::as_u64).filter(|n| *n > 0) {
        out.extend([
            String::new(),
            format!("Not in the request: {} of tool schemas the agent loads only when it searches for them.", tokens(n)),
        ]);
    }
    let who = [harness, s(c, "version")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ");
    let foot = [who.as_str(), s(c, "model"), mode(s(c, "mode"))].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · ");
    if !foot.is_empty() {
        out.extend([String::new(), foot]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn claude() -> Value {
        json!({
            "total": 37_134, "window": 400_000, "deferred": 81_900,
            "categories": [{ "id": "system", "tokens": 3500 }, { "id": "message", "tokens": 823 }, { "id": "free", "label": "Odd", "tokens": 5 }, { "id": "tools", "tokens": 0 }],
            "files": [{ "path": "/r/CLAUDE.md", "kind": "project", "tokens": 182 }, { "path": "/Users/me/.claude/MEMORY.md", "kind": "memory", "tokens": 3100 }],
            "mcp": [{ "name": "wisp", "status": "connected", "tools": 41 }, { "name": "drive", "status": "needs-auth" }],
            "skills": [{ "name": "review", "source": "user", "tokens": 60 }],
            "tools": ["Bash", "Read"],
            "version": "2.1.0", "model": "opus", "mode": "plan",
        })
    }

    #[test]
    fn the_first_prompt_says_what_went_in() {
        let turn = json!({ "ext": { "wisp.runtime": { "context": {
            "total": 37_134,
            "files": [{ "path": "/r/CLAUDE.md" }, { "path": "/r/AGENTS.md" }, { "path": "/h/MEMORY.md" }],
            "mcp": [{ "name": "wisp", "status": "connected" }, { "name": "drive", "status": "needs-auth" }, { "name": "posthog", "status": "failed" }],
            "skills": [{ "name": "a" }],
        } } } });
        assert_eq!(
            context_line(&turn).as_deref(),
            Some("37.1k tokens in · 3 instruction files · 3 MCP servers (2 not connected) · 1 skill")
        );
        let codex = json!({ "ext": { "wisp.runtime": { "context": { "files": [{ "path": "/r/AGENTS.md" }], "mcp": [{ "name": "wisp", "status": "configured" }] } } } });
        assert_eq!(context_line(&codex).as_deref(), Some("1 instruction file · 1 MCP server"));
        assert_eq!(context_line(&json!({ "ext": {} })), None);
        assert_eq!(tokens(400_000), "400k");
    }

    #[test]
    fn the_whole_dialog_reads_as_text_in_its_words() {
        let lines = context_lines(&claude(), "/r", "/Users/me", "Claude Code");
        assert_eq!(
            lines,
            [
                "37.1k input tokens of 400k (9%)",
                "  System prompt: 3.5k",
                "  Your message: 823",
                "  Odd: 5",
                "",
                "Instructions (2 files · 3.3k)",
                "  CLAUDE.md · project · 182",
                "  ~/.claude/MEMORY.md · auto memory · 3.1k",
                "",
                "MCP servers (2 · 1 not connected)",
                "  wisp · connected · 41 tools",
                "  ! drive · needs sign-in",
                "",
                "Skills (1 · 60)",
                "  review · user · 60",
                "",
                "Built-in tools (2)",
                "  Bash, Read",
                "",
                "Not in the request: 81.9k of tool schemas the agent loads only when it searches for them.",
                "",
                "Claude Code 2.1.0 · opus · Plan",
            ]
        );
    }

    #[test]
    fn another_harness_gets_wisps_own_view_and_an_empty_one_says_so() {
        let codex = json!({ "files": [{ "path": "/private/tmp/r/AGENTS.md", "kind": "project", "tokens": 120, "approx": true }], "mcp": [{ "name": "wisp", "status": "configured" }], "mode": "auto" });
        assert_eq!(
            context_lines(&codex, "/tmp/r", "/Users/me", "Codex"),
            [
                "Instructions (1 file · ~120)",
                "  AGENTS.md · project · ~120",
                "",
                "MCP servers (1)",
                "  wisp · from wisp",
                "",
                "Codex · Full auto"
            ]
        );
        assert_eq!(context_lines(&json!({}), "", "", ""), [EMPTY]);
        assert_eq!(of_turn(&json!({ "body": { "ext": { "wisp.runtime": { "context": { "total": 1 } } } } })), Some(&json!({ "total": 1 })));
    }
}
