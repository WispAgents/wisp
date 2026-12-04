//! ACP's public registry (`cdn.agentclientprotocol.com/registry/v1/latest/registry.json`) read into the agents this
//! computer can run, each with the spec adding it declares (ADR-0158 §5).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::spec::{AgentSpec, id_from, id_problem};

pub const URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

pub use wisp_acp_api::Via;

/// One registry agent, as the Add dialog lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// the registry's id
    pub id: String,
    /// the harness id it gets when added (the registry's, made valid; empty when it can't be one)
    pub harness: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub website: String,
    pub icon: String,
    pub via: Via,
    /// what adding it declares
    pub spec: AgentSpec,
}

/// The platform key the registry uses (`darwin-aarch64`, `linux-x86_64`, `windows-x86_64`).
pub fn platform_key(os: &str, arch: &str) -> String {
    let os = match os {
        "macos" | "darwin" => "darwin",
        "windows" | "win32" => "windows",
        o => o,
    };
    let arch = match arch {
        "arm64" => "aarch64",
        "x64" => "x86_64",
        a => a,
    };
    format!("{os}-{arch}")
}

/// The registry's agents this platform can run, in its order. An entry with nothing to run here is left out.
pub fn entries(registry: &Value, platform: &str) -> Vec<Entry> {
    let Some(agents) = registry["agents"].as_array() else { return Vec::new() };
    agents.iter().filter_map(|a| entry(a, platform)).collect()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

fn env_of(v: &Value) -> std::collections::BTreeMap<String, String> {
    v.as_object().map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned()))).collect()).unwrap_or_default()
}

/// The harness id a registry agent gets: its own, made valid; a built-in's name gets `-acp` (`opencode-acp`), so the
/// ACP way to run a CLI wisp also drives itself sits beside it.
pub fn harness_id(registry_id: &str) -> String {
    if id_problem(registry_id).is_none() {
        return registry_id.to_owned();
    }
    let base = id_from(registry_id);
    if !base.is_empty() {
        return base;
    }
    let lower = registry_id.to_lowercase();
    let suffixed = id_from(&format!("{lower}-acp"));
    if suffixed.is_empty() { String::new() } else { suffixed }
}

fn entry(a: &Value, platform: &str) -> Option<Entry> {
    let id = a["id"].as_str()?.to_owned();
    let name = a["name"].as_str().unwrap_or(&id).to_owned();
    let d = &a["distribution"];
    let (via, command, args, env) = if let Some(n) = d.get("npx").filter(|n| n["package"].is_string()) {
        let mut args = vec!["-y".to_owned(), n["package"].as_str()?.to_owned()];
        args.extend(strs(&n["args"]));
        (Via::Npx, "npx".to_owned(), args, env_of(&n["env"]))
    } else if let Some(u) = d.get("uvx").filter(|u| u["package"].is_string()) {
        let mut args = vec![u["package"].as_str()?.to_owned()];
        args.extend(strs(&u["args"]));
        (Via::Uvx, "uvx".to_owned(), args, env_of(&u["env"]))
    } else {
        let b = d["binary"].get(platform)?;
        let cmd = b["cmd"].as_str()?;
        // the archive's `./kirocli/bin/kiro-cli` is the program `kiro-cli` on PATH
        let program = cmd.rsplit(['/', '\\']).next().unwrap_or(cmd).trim_end_matches(".exe").to_owned();
        if program.is_empty() {
            return None;
        }
        (Via::Binary, program, strs(&b["args"]), env_of(&b["env"]))
    };
    let harness = harness_id(&id);
    let website = a["website"].as_str().or_else(|| a["repository"].as_str()).unwrap_or_default().to_owned();
    Some(Entry {
        harness,
        description: a["description"].as_str().unwrap_or_default().to_owned(),
        version: a["version"].as_str().unwrap_or_default().to_owned(),
        icon: a["icon"].as_str().unwrap_or_default().to_owned(),
        via,
        spec: AgentSpec {
            name: name.clone(),
            registry: id.clone(),
            command,
            args,
            env,
            website: website.clone(),
            enabled: None,
            auth: None,
        },
        id,
        name,
        website,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn reg() -> Value {
        json!({ "version": "1.0.0", "agents": [
            { "id": "gemini", "name": "Gemini CLI", "version": "0.72.0", "description": "Google's CLI", "website": "https://geminicli.com",
              "distribution": { "npx": { "package": "@google/gemini-cli@0.72.0", "args": ["--acp"] } } },
            { "id": "goose", "name": "goose", "version": "1.61.1", "description": "Block's agent",
              "distribution": { "binary": { "darwin-aarch64": { "archive": "https://x/goose.tar.bz2", "cmd": "./goose", "args": ["acp"] } } } },
            { "id": "kiro", "name": "Kiro CLI", "distribution": { "binary": {
              "linux-x86_64": { "archive": "https://x/k.tgz", "cmd": "./kirocli/bin/kiro-cli", "args": ["acp"] } } } },
            { "id": "fast-agent", "name": "fast-agent", "distribution": { "uvx": { "package": "fast-agent-acp", "args": ["-x"] } } },
            { "id": "claude", "name": "Claude Agent", "distribution": { "npx": { "package": "@zed/claude-agent-acp" } } },
            { "name": "no id", "distribution": { "npx": { "package": "x" } } },
        ] })
    }

    #[test]
    fn each_agent_starts_the_way_the_registry_says_on_this_platform() {
        let e = entries(&reg(), "darwin-aarch64");
        let ids: Vec<&str> = e.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["gemini", "goose", "fast-agent", "claude"], "kiro has no darwin build; one without an id is skipped");
        assert_eq!(e[0].spec.command, "npx");
        assert_eq!(e[0].spec.args, vec!["-y", "@google/gemini-cli@0.72.0", "--acp"]);
        assert_eq!(e[0].via, Via::Npx);
        assert_eq!((e[1].spec.command.as_str(), e[1].spec.args.clone(), &e[1].via), ("goose", vec!["acp".to_owned()], &Via::Binary));
        assert_eq!(e[2].spec.args, vec!["fast-agent-acp", "-x"]);
        // a registry id that is a built-in's gets `-acp`
        assert_eq!(e[3].harness, "claude-acp");
        let linux = entries(&reg(), "linux-x86_64");
        assert_eq!(linux.iter().find(|e| e.id == "kiro").map(|e| e.spec.command.as_str()), Some("kiro-cli"));
    }

    #[test]
    fn platform_keys_are_the_registrys() {
        assert_eq!(platform_key("macos", "aarch64"), "darwin-aarch64");
        assert_eq!(platform_key("win32", "x64"), "windows-x86_64");
        assert_eq!(platform_key("linux", "x86_64"), "linux-x86_64");
    }

    #[test]
    fn a_registry_that_isnt_one_lists_nothing() {
        assert_eq!(entries(&json!({ "agents": 3 }), "linux-x86_64").len(), 0);
        assert_eq!(entries(&json!(null), "linux-x86_64").len(), 0);
    }
}
