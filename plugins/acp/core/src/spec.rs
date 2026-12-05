//! An ACP agent as declared (`acp:` in wisp.yml, ADR-0158 §3): what it's called, how it starts, its env.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Harness ids an ACP agent may never take: the built-ins', and words the runtime gives a meaning.
pub const RESERVED: &[&str] =
    &["claude", "codex", "cursor", "opencode", "copilot", "grok", "antigravity", "acp", "wisp", "auto", "default", "other", "none"];

/// One ACP agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentSpec {
    /// as shown (the harness's name)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// the registry id it came from (empty: added by hand)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub registry: String,
    /// the program, from PATH or a path
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// its environment; secrets as `${secret:NAME}`
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// where to get it, when its program isn't found
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub website: String,
    /// off: declared, but not offered as a harness
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// a sign-in method that takes its key in `authenticate` (ADR-0166): sent before every session
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<SpecAuth>,
}

/// The method, and its key as `${secret:NAME}` (none when the method is only chosen).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpecAuth {
    pub method: String,
    /// none: the method is only chosen, its values are in the env (ADR-0167)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
}

impl AgentSpec {
    pub fn on(&self) -> bool {
        self.enabled != Some(false)
    }
    /// Its name, or its id when it has none.
    pub fn label<'a>(&'a self, id: &'a str) -> &'a str {
        if self.name.trim().is_empty() { id } else { self.name.trim() }
    }
}

/// Why `id` can't be an ACP agent's harness id, if it can't: `[a-z0-9-]{1,32}`, starting with a letter, not reserved.
pub fn id_problem(id: &str) -> Option<String> {
    if id.is_empty() || id.len() > 32 {
        return Some("an agent's id is 1 to 32 characters".into());
    }
    if !id.starts_with(|c: char| c.is_ascii_lowercase()) || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Some(format!("\"{id}\": an agent's id is lowercase letters, digits and dashes, starting with a letter"));
    }
    if RESERVED.contains(&id) {
        return Some(format!("\"{id}\" is taken by wisp (a built-in harness or a word wisp uses)"));
    }
    None
}

/// An id made from a name ("Gemini CLI" → `gemini-cli`), valid or empty.
pub fn id_from(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let cut: String = out.trim_matches('-').chars().take(32).collect();
    let mut id = cut.trim_end_matches('-').to_owned();
    if id.starts_with(|c: char| c.is_ascii_digit()) {
        id.insert_str(0, "a-");
        id.truncate(32);
    }
    if id_problem(&id).is_some() { String::new() } else { id }
}

/// What a command line runs, as a name for its id: the program's file name (`/opt/bin/kimi` → `kimi`), or for a runner
/// (`npx`, `uvx`, `bunx`, `pnpm dlx`) the package it runs, its scope and version dropped (`npx -y @x/qwen-code@1 --acp`
/// → `qwen-code`).
pub fn program_name(command: &str, args: &[String]) -> String {
    let base = |s: &str| s.rsplit(['/', '\\']).next().unwrap_or(s).trim_end_matches(".exe").to_owned();
    let prog = base(command);
    if !matches!(prog.as_str(), "npx" | "uvx" | "bunx" | "pnpm" | "pipx" | "uv") {
        return prog;
    }
    let pkg = args.iter().find(|a| !a.starts_with('-') && !matches!(a.as_str(), "dlx" | "run" | "tool"));
    pkg.map_or(prog, |p| {
        let no_scope = p.rsplit('/').next().unwrap_or(p);
        no_scope.split('@').find(|x| !x.is_empty()).unwrap_or(no_scope).to_owned()
    })
}

/// The id an agent added by its command line gets: its program's name, or that with `-acp` when wisp takes it
/// (`opencode acp` → `opencode-acp`, beside the built-in `opencode`); empty when neither is a valid id.
pub fn id_from_command(command: &str, args: &[String]) -> String {
    let name = program_name(command, args);
    let id = id_from(&name);
    if id.is_empty() { id_from(&format!("{name}-acp")) } else { id }
}

/// A command line as typed ("goose acp", `npx -y "@a/b c"`): words, double or single quotes keep spaces.
pub fn split_command(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (_, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        words.push(cur);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_names_its_agent_by_its_program_or_the_package_a_runner_runs() {
        let v = |a: &[&str]| a.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(program_name("/opt/bin/kimi", &v(&["acp"])), "kimi");
        assert_eq!(program_name("npx", &v(&["-y", "@google/gemini-cli@0.72.0", "--acp"])), "gemini-cli");
        assert_eq!(program_name("pnpm", &v(&["dlx", "qwen-code", "--acp"])), "qwen-code");
        assert_eq!(program_name("uvx", &v(&["fast-agent-acp@1.2"])), "fast-agent-acp");
        assert_eq!(id_from_command("goose", &v(&["acp"])), "goose");
        // a built-in's name gets -acp, so both can be used side by side
        assert_eq!(id_from_command("opencode", &v(&["acp"])), "opencode-acp");
        assert_eq!(id_from_command("node", &v(&["--version"])), "node");
    }

    #[test]
    fn ids_are_checked() {
        assert_eq!(id_problem("gemini"), None);
        assert_eq!(id_problem("qwen-code"), None);
        assert!(id_problem("claude").is_some());
        assert!(id_problem("Gemini").is_some());
        assert!(id_problem("1x").is_some());
        assert!(id_problem("").is_some());
        assert!(id_problem(&"a".repeat(33)).is_some());
    }

    #[test]
    fn ids_come_from_names() {
        assert_eq!(id_from("Gemini CLI"), "gemini-cli");
        assert_eq!(id_from("  Kiro  CLI!! "), "kiro-cli");
        assert_eq!(id_from("1Code"), "a-1code");
        assert_eq!(id_from("Claude"), "");
        assert_eq!(id_from("???"), "");
    }

    #[test]
    fn command_lines_split_like_a_shell() {
        assert_eq!(split_command("goose acp"), vec!["goose", "acp"]);
        assert_eq!(split_command(r#"npx -y "@a/b c"  --acp"#), vec!["npx", "-y", "@a/b c", "--acp"]);
        assert_eq!(split_command("run ''"), vec!["run", ""]);
        assert_eq!(split_command("   "), Vec::<String>::new());
    }
}
