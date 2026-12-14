//! A harness's static description, what detect found, and signing in (read by wisp.accounts).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::Mode;

// ---------- static description ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct HarnessModel {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hint: Option<String>,
    /// this model's own reasoning levels, winning over the harness's: `None` takes the harness's, `Some([])` has none
    /// (no selector, no `--effort`; v1 `efforts: []`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub efforts: Option<Vec<String>>,
    /// the default's (`id` ""): the model it runs, as the harness's own config names it ("Opus"), when the harness
    /// can tell without a run (UX 2026-11-18 #9: the chip names the real model). Additive (2026-11-18).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resolves: Option<String>,
}

/// What v1 adapters declared as fields. Plain data, read without running anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // v1's adapter flags, one for one
pub struct HarnessInfo {
    pub id: String,
    pub name: String,
    pub models: Vec<HarnessModel>,
    /// reasoning levels for every model; empty if the CLI has none
    #[serde(default)]
    pub efforts: Vec<String>,
    /// how the agent sees wisp's ask tool; None: it can't take MCP, ask with a question block
    #[serde(default)]
    pub ask_tool: Option<String>,
    /// its permission prompts go to wisp's `approve` MCP tool (live approval); needs `permission()`
    #[serde(default)]
    pub approve_tool: Option<String>,
    /// `gate: true` really stops every write until wisp answers (a side discussion may edit)
    #[serde(default)]
    pub side_gate: bool,
    /// `resume_id` + `fork: true` works on a copy of that conversation (/btw)
    #[serde(default)]
    pub fork: bool,
    /// it reports its own version per run (`cli` events): the runtime never takes detect's for it
    #[serde(default)]
    pub reports_cli: bool,
    /// `resume_command` with `session_id` names the new conversation (terminal sessions resume it)
    #[serde(default)]
    pub session_ids: bool,
    /// it takes a system prompt by flag; false: the runtime's prompt is put ahead of the first prompt
    #[serde(default)]
    pub system_prompt_flag: bool,
    /// the run settings Try it two ways may change on it (`subagentModel`, `skills`; ADR-0056): a task asking for
    /// one it lacks is refused, never run without it. Additive (2026-11-14).
    #[serde(default)]
    pub variants: Vec<String>,
    /// its CLI drives the user's own Chrome itself (Claude in Chrome, `--chrome`): `runtime.browser`'s Chrome needs no
    /// MCP server on it (ADR-0128). Additive (2026-11-26).
    #[serde(default)]
    pub own_chrome: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessFound {
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// overrides the static model list
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<HarnessModel>>,
    /// thinking levels this install reports: wins over `HarnessInfo::efforts`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub efforts: Option<Vec<String>>,
    /// opencode: a provider is signed in
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_key: Option<bool>,
    /// Some(false): installed but signed out, and no key in the env signs it in
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed_in: Option<bool>,
    /// the program it found (harness watch pins it; the launch uses it)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bin: Option<String>,
    /// found, but its own check hasn't answered yet (an ACP agent before its first Test): its row on the `harnesses`
    /// topic stays `checking`, never Ready, and the harness asks for a detection again once it knows. Additive
    /// (2026-12-05).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "runtime/")]
pub struct SetupTip {
    pub tip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelOverride {
    pub label: String,
    pub note: String,
}

/// What a live approval is about (v1 `permission(tool, input, cwd)`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionAsk {
    pub tool: String,
    pub action: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// A tool call that writes a file (`Harness::file_write`): where, and what it does to the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileWrite {
    /// as the call names it (absolute, or under the run's folder)
    pub path: String,
    pub change: FileChangeOf,
}

/// What a file write does to the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileChangeOf {
    /// the whole file, written as this
    Whole { text: String },
    /// these replacements, in order (`all`: every occurrence, else the first)
    Edits { edits: Vec<TextEdit> },
    /// a change wisp can't work out from the call (a notebook cell)
    Opaque,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    pub old: String,
    pub new: String,
    #[serde(default)]
    pub all: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeOptions {
    pub resume_id: Option<String>,
    pub model: String,
    pub effort: String,
    pub cwd: String,
    /// cwd is a folder wisp made (scratch, worktree): start without asking to trust it
    pub trusted: bool,
    pub prompt: Option<String>,
    pub session_id: Option<String>,
    pub mode: Option<Mode>,
    pub system_prompt: Option<String>,
    pub dirs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeCommand {
    pub argv: Vec<String>,
    /// it can't take the prompt as an argument: wisp types it in
    #[serde(default)]
    pub types_prompt: bool,
}

// ---------- signing in (read by wisp.accounts) ----------

/// Signing in from wisp (v1 agent-login.js LOGINS). Plain data; the matchers are trait methods.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessLogin {
    pub bin: String,
    /// `WISP_<ID>_BIN` overrides `bin`
    pub bin_env: String,
    pub args: Vec<String>,
    /// the sign-out arguments; empty: the CLI has none (wisp.accounts removes its login folder)
    pub logout: Vec<String>,
    pub status: Vec<String>,
    /// env vars that sign the CLI in without a login
    pub keys: Vec<String>,
    /// the login only asks on a terminal
    #[serde(default)]
    pub tty: bool,
    #[serde(default)]
    pub extra_env: BTreeMap<String, String>,
    /// not a harness (gh): a tool wisp signs in to for another feature
    #[serde(default)]
    pub tool: bool,
}

/// Several accounts: the folder the CLI keeps its login in (v1 accounts.js HOMES).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessAccounts {
    /// `CLAUDE_CONFIG_DIR`, `CODEX_HOME`
    pub env: String,
    /// the CLI's own folder under the user's home (`.claude`): the default account
    pub home_dir: String,
    /// names in its folder that belong to the login, never linked into another account's folder
    pub own: Vec<String>,
    /// a conversation started on one account resumes on another
    pub resumes: bool,
    /// the provider's own way past a limit
    pub extra: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyProvider {
    pub id: String,
    pub name: String,
}

/// Signing in with an API key pasted into wisp (v1 agent-login.js KEYS).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessKeys {
    pub env: String,
    pub url: String,
    pub providers: Vec<KeyProvider>,
    /// where the CLI keeps keys, relative to the home
    pub file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderPart {
    pub label: String,
    pub path: String,
}

/// The folders it keeps on disk (This Mac → harness disk, v1 harness-disk.js). `parts`: what's measured, each folder
/// that's there. `crash`: where its crash dumps go (a `Crashpad` folder's `completed/`, `pending/` and `new/`, or a
/// folder of dumps); dumps over an hour old may go. `cwd`: folders it drops `<harness id>-<hex>-cwd` temp files in;
/// those over a day old that no running process names may go. `how`: the CLI's own way to keep less.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessFolders {
    pub parts: Vec<FolderPart>,
    pub crash: Vec<String>,
    #[serde(default)]
    pub cwd: Vec<String>,
    pub how: String,
}

/// What a harness's folders depend on, read once by the host that measures them (wisp.accounts' harness disk).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderQuery {
    pub home: String,
    /// `darwin`, `win32` or `linux`: paths come out as that OS writes them
    pub platform: String,
    pub env: BTreeMap<String, String>,
    /// the temp folders (`/tmp` and the OS's own), none on Windows
    pub tmps: Vec<String>,
    /// the user's id where the OS has one (Claude Code's `/tmp/claude-<uid>`)
    pub uid: Option<u32>,
}

impl FolderQuery {
    /// `parts` joined under `base` with the platform's separator.
    pub fn join(&self, base: &str, parts: &[&str]) -> String {
        let sep = if self.platform == "win32" { '\\' } else { '/' };
        let mut out = base.trim_end_matches(sep).to_owned();
        for p in parts {
            out.push(sep);
            out.push_str(p);
        }
        out
    }
    /// `parts` under the home folder.
    pub fn home(&self, parts: &[&str]) -> String {
        self.join(&self.home, parts)
    }
    /// An env override that is set and not empty.
    pub fn var(&self, key: &str) -> Option<&str> {
        self.env.get(key).map(String::as_str).filter(|v| !v.is_empty())
    }
    /// `parts` under `~/Library/Application Support` on macOS (a desktop app's own folder); nothing elsewhere.
    pub fn app_support(&self, parts: &[&str]) -> Option<String> {
        (self.platform == "darwin").then(|| {
            let mut all = vec!["Library", "Application Support"];
            all.extend_from_slice(parts);
            self.home(&all)
        })
    }
    /// `$XDG_DATA_HOME`, else `~/.local/share`.
    pub fn xdg_data(&self) -> String {
        self.var("XDG_DATA_HOME").map_or_else(|| self.home(&[".local", "share"]), str::to_owned)
    }
    /// `$XDG_CACHE_HOME`, else `~/.cache`.
    pub fn xdg_cache(&self) -> String {
        self.var("XDG_CACHE_HOME").map_or_else(|| self.home(&[".cache"]), str::to_owned)
    }
}

impl FolderPart {
    pub fn new(label: &str, path: String) -> Self {
        Self { label: label.to_owned(), path }
    }
}
