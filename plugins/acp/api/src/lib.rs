//! wisp-acp-api: any agent that speaks the Agent Client Protocol as a harness (ADR-0158), behind `acp.enabled` (off by
//! default). An agent is the `acp` resource kind (wisp.yml `acp:`); each one on is a harness the runtime
//! lists (`runtime.harnesses@1`). Settings → Agents reads the rows on [`TOPIC`] and the registry through
//! [`Registry`]; every write is a command, so an agent, the CLI and the UI add one the same way (ADR-0040).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;

pub const PLUGIN: &str = "wisp.acp";
/// The switch: off, no ACP agent is a harness and Settings → Agents shows only the switch (D-0023).
pub const SETTING: &str = "acp.enabled";
/// The rows Settings → Agents reads: one [`AgentRow`] per declared agent.
pub const TOPIC: &str = "plugin:wisp.acp:agents";
/// The rows' entity kind.
pub const KIND: &str = "acp.agent";
/// The resource kind (`acp:` in wisp.yml, one entry per agent).
pub const RESOURCE: &str = "acp";

/// Where agent `id`'s secrets sit in secrets.json: `acp:<id>:<ENV>`.
pub fn secret_name(id: &str, env: &str) -> String {
    format!("acp:{id}:{env}")
}

/// What the last Test found (the ACP handshake: `initialize` and `session/new`, no prompt).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
#[allow(clippy::struct_excessive_bools)] // what ACP's handshake says it can do, one flag each
pub struct TestResult {
    pub ok: bool,
    /// when it ran (ms)
    #[ts(type = "number")]
    pub at: i64,
    /// the agent's own name and version (`agentInfo`)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub agent: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub version: String,
    /// it can resume a conversation (`loadSession`)
    pub resume: bool,
    /// it takes wisp's own tools (HTTP MCP servers)
    pub mcp: bool,
    pub images: bool,
    /// it needs a sign-in first (a session refused with "auth required"), and how (`authMethods` names)
    pub signed_out: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub auth: Vec<String>,
    /// why it failed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// the ways it signs in (`authMethods`), each with what wisp does for it: added 2026-12-04 (ADR-0164)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<AuthMethod>>", optional)]
    pub methods: Vec<AuthMethod>,
    /// a failed test's one fix, when wisp can tell what's wrong (ADR-0164)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fix: Option<Fix>,
}

/// How wisp signs an agent in with one of its `authMethods` (ADR-0164).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "acp/")]
pub enum AuthKind {
    /// the agent signs in itself when asked (`authenticate`): often a browser page it opens
    #[default]
    Agent,
    /// keys in env vars (`type: env_var`): the pane asks for them and keeps them as secrets
    Key,
    /// a login command (`type: terminal`, or `_meta.terminal-auth`): wisp runs it and shows its link and code box
    Terminal,
}

/// One env var a key method needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct AuthVar {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub label: String,
    pub secret: bool,
    pub optional: bool,
}

/// One way an agent signs in, from its `initialize` answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct AuthMethod {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub description: String,
    pub kind: AuthKind,
    /// a key method's env vars
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<AuthVar>>", optional)]
    pub vars: Vec<AuthVar>,
    /// where to get the key
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub link: String,
    /// a terminal method's program (empty: the agent's own command) and its arguments
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, String>>", optional)]
    pub env: BTreeMap<String, String>,
    /// a key method whose one key goes in `authenticate`'s `_meta["api-key"]`, not in the env (ADR-0166)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub in_authenticate: bool,
    /// a key method whose boxes are each optional but one group of them must be filled (Vertex AI: its API key, or
    /// its project and location; ADR-0167)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Vec<String>>>", optional)]
    pub one_of: Vec<Vec<String>>,
    /// a key method whose values go in the env and which is also chosen with `authenticate {methodId}` before every
    /// session: the agent keeps one chosen method in its own settings (Gemini CLI), not this one (ADR-0167)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub select: bool,
    /// without its API key it reads Google Cloud's sign-in (application default credentials): wisp runs
    /// `gcloud auth application-default login` when this computer has none (ADR-0167)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub gcloud: bool,
}

/// What a failed Test's fix does (ADR-0164).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub enum FixKind {
    /// a program it needs isn't here (Node.js for npx, uv for uvx, the agent itself): `url` and maybe `command`
    Install,
    /// it didn't speak ACP: start it with `args` instead (its ACP mode)
    Args,
    /// it needs a key in an env var: `env` names it
    Key,
    /// the network (a first npx/uvx start downloads it): try again
    #[default]
    Retry,
}

/// A failed Test's one fix: what's wrong in a line and the button that fixes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct Fix {
    pub kind: FixKind,
    /// the program to install (`Node.js`, `uv`, the agent's name)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub what: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub url: String,
    /// a command that installs it, to copy
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub command: String,
    /// `args`: the command line to start it with instead
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub line: String,
    /// `key`: the env var it asked for
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub env: String,
}

/// A sign-in under way (ADR-0164): which method, the link it gave, whether it waits for a code pasted back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct Signing {
    pub method: String,
    #[ts(type = "number")]
    pub at: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub link: String,
    /// a one-time code it printed, for the page it links to
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub code: String,
    /// a terminal login: it reads a code typed back
    pub input: bool,
    /// the last sign-in failed: why (the row keeps it until the next one)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// false once it ended (failed or cancelled; a success clears it)
    pub live: bool,
}

/// One env var of an agent: its value when it isn't secret, whether it's set when it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct EnvVar {
    pub key: String,
    pub secret: bool,
    /// the value (empty for a secret: it never leaves secrets.json)
    pub value: String,
    pub set: bool,
}

/// One declared ACP agent, as Settings → Agents shows it (never a secret's value).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct AgentRow {
    /// its harness id
    pub id: String,
    pub name: String,
    /// the registry id it came from (empty: added by its command)
    pub registry: String,
    pub command: String,
    pub args: Vec<String>,
    /// the command line as one string, for showing and copying
    pub line: String,
    pub env: Vec<EnvVar>,
    pub website: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub test: Option<TestResult>,
    pub testing: bool,
    /// a sign-in under way, or the last one that failed (ADR-0164)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub signing: Option<Signing>,
}

/// How a registry agent starts on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "acp/")]
pub enum Via {
    Npx,
    Uvx,
    Binary,
}

/// One agent of ACP's registry, as the Add list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct RegistryEntry {
    pub id: String,
    /// the harness id adding it gives (empty: it needs one, its id is taken)
    pub harness: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub website: String,
    pub via: Via,
    /// what it runs (`npx -y @google/gemini-cli@0.72.0 --acp`)
    pub line: String,
    /// its program is on this computer (always true for npx and uvx when they are)
    pub found: bool,
    /// it's added already (as this harness id)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub added: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct RegistryView {
    pub entries: Vec<RegistryEntry>,
    /// when the copy was fetched (ms); 0: never
    #[ts(type = "number")]
    pub fetched_at: i64,
    /// why the registry couldn't be read now (offline: the last copy, if any, is shown)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct RegistryArgs {
    /// fetch it again now, not the day's copy
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fresh: Option<bool>,
}

/// An env var to set on an agent. `secret`: kept in secrets.json; an empty value removes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct EnvSet {
    pub key: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub secret: bool,
}

/// `acp.add`: from the registry (`registry`), or by its command line (`command`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct AddArgs {
    /// the registry agent to add
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub registry: Option<String>,
    /// its harness id (default: the registry's id, or one made from the name)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// the command line that starts it speaking ACP (`goose acp`), for one not in the registry
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<EnvSet>>", optional)]
    pub env: Vec<EnvSet>,
}

/// `acp.update`: what changes (anything left out stays).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct UpdateArgs {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<EnvSet>>", optional)]
    pub env: Vec<EnvSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "acp/")]
pub struct IdArgs {
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "acp/")]
pub struct ListArgs {}

/// `acp.signIn`: sign agent `id` in with its method `method`; a key method's `values` (by env var name).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct SignInArgs {
    pub id: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<EnvSet>>", optional)]
    pub values: Vec<EnvSet>,
}

/// `acp.signInInput`: a code typed back to a terminal login.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "acp/")]
pub struct SignInInputArgs {
    pub id: String,
    pub text: String,
}

/// The declared agents and the switch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "acp/")]
pub struct AcpView {
    pub on: bool,
    pub agents: Vec<AgentRow>,
}

macro_rules! command {
    ($(#[$doc:meta])* $name:ident = $id:literal: $args:ty => $out:ty $(, $ro:ident)?) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = command!(@ro $ro);)?
            type Args = $args;
            fn args_ts() -> Option<String> {
                Some(format!(
                    "{}{}",
                    <$args as ::ts_rs::TS>::docs().unwrap_or_default(),
                    <$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
                ))
            }
            type Out = $out;
        }
    };
    (@ro read_only) => { true };
}

command!(
    /// `acp.list`: the ACP agents declared here, and whether the switch is on.
    List = "acp.list": ListArgs => AcpView, read_only
);
command!(
    /// `acp.registry`: ACP's public registry, the agents this computer can run (kept a day; offline, the last copy).
    Registry = "acp.registry": RegistryArgs => RegistryView, read_only
);
command!(
    /// `acp.add`: add an ACP agent as a harness (from the registry or by its command line), then test it.
    Add = "acp.add": AddArgs => AgentRow
);
command!(
    /// `acp.update`: change an ACP agent's name, command or env, or switch it on or off.
    Update = "acp.update": UpdateArgs => AgentRow
);
command!(
    /// `acp.remove`: remove an ACP agent and its secrets (its tasks keep their history).
    Remove = "acp.remove": IdArgs => AcpView
);
command!(
    /// `acp.test`: start the agent, open an ACP session in a temporary folder (no prompt, nothing spent) and say what it
    /// can do.
    Test = "acp.test": IdArgs => TestResult
);
command!(
    /// `acp.signIn`: sign an ACP agent in without leaving wisp (ADR-0164): an `agent` method is asked to (`authenticate`,
    /// often a browser page), a `key` method's keys are kept as secrets, a `terminal` method's login is run here with
    /// its link and code shown. Answers once the sign-in has started (a key: once tested); the row follows it.
    SignIn = "acp.signIn": SignInArgs => AgentRow
);
command!(
    /// `acp.signInInput`: type a code back to the terminal login under way.
    SignInInput = "acp.signInInput": SignInInputArgs => AgentRow
);
command!(
    /// `acp.signInCancel`: stop the sign-in under way.
    SignInCancel = "acp.signInCancel": IdArgs => AgentRow
);

/// What [`env_plan`] answers: (the spec's env, secrets to set, secrets to delete).
pub type EnvPlan = (BTreeMap<String, String>, Vec<(String, String)>, Vec<String>);

/// The env as the spec keeps it, from what a form sends: a secret as `${secret:acp:<id>:<KEY>}`, a plain value as it
/// is. Returns (spec env, secrets to set, secrets to delete).
pub fn env_plan(id: &str, sets: &[EnvSet], prev: &BTreeMap<String, String>) -> EnvPlan {
    let mut env = prev.clone();
    let (mut put, mut drop) = (Vec::new(), Vec::new());
    for s in sets {
        let key = s.key.trim().to_owned();
        if key.is_empty() {
            continue;
        }
        let name = secret_name(id, &key);
        if s.value.is_empty() {
            // a secret kept as it was (the form sends no value back) unless asked to clear a plain one
            if s.secret && env.get(&key).is_some_and(|v| v.contains("${secret:")) {
                continue;
            }
            env.remove(&key);
            drop.push(name);
        } else if s.secret {
            env.insert(key, format!("${{secret:{name}}}"));
            put.push((name, s.value.clone()));
        } else {
            env.insert(key, s.value.clone());
            drop.push(name);
        }
    }
    (env, put, drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_go_to_secrets_and_are_referenced() {
        let (env, put, drop) = env_plan(
            "gemini",
            &[
                EnvSet { key: "GEMINI_API_KEY".into(), value: "k".into(), secret: true },
                EnvSet { key: "REGION".into(), value: "eu".into(), secret: false },
            ],
            &BTreeMap::new(),
        );
        assert_eq!(env["GEMINI_API_KEY"], "${secret:acp:gemini:GEMINI_API_KEY}");
        assert_eq!(env["REGION"], "eu");
        assert_eq!(put, vec![("acp:gemini:GEMINI_API_KEY".to_owned(), "k".to_owned())]);
        assert_eq!(drop, vec!["acp:gemini:REGION".to_owned()]);
        // an edit that sends no value keeps the secret; clearing a plain one removes it
        let (env2, put2, _) = env_plan(
            "gemini",
            &[
                EnvSet { key: "GEMINI_API_KEY".into(), value: String::new(), secret: true },
                EnvSet { key: "REGION".into(), ..EnvSet::default() },
            ],
            &env,
        );
        assert_eq!(env2.get("GEMINI_API_KEY").map(String::as_str), Some("${secret:acp:gemini:GEMINI_API_KEY}"));
        assert!(!env2.contains_key("REGION"));
        assert_eq!(put2, Vec::<(String, String)>::new());
    }
}
