//! wisp.sandbox-sbx's pure half: the `sbx` argv a sandbox is made, started and ended with, the script that puts this
//! wisp's own release in it, and what `sbx ls --json` and `sbx inspect --json` print read back (as sbx 0.55 prints
//! them). Sans-IO: the host runs the argv through `Proc` and hands the output here.
//!
//! A Docker Sandbox is a microVM on this computer, and it runs only while an `sbx exec` session is open: about 25 s
//! after the last one ends, sbx stops it. So the sandbox's `wisp serve` is that session, started detached from this
//! wisp (it outlives a restart, as a Docker container does) and ended by `sbx rm`. When it ends (its deadline, a
//! crash) the sandbox stops with it, and its claim, held only in that wisp's memory, is gone: a stopped sandbox is a
//! gone one.
//!
//! Nothing secret is in any argv (a process list shows them): the box gets its sign-ins and env in its claim.

use serde_json::Value;
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, RemoteState};

/// The program.
pub const BIN: &str = "sbx";
/// The port wisp serves on inside the sandbox; published on 127.0.0.1 only.
pub const PORT: u16 = 4477;
/// The agent kit a sandbox starts from unless the destination names another: Docker's `claude` kit (Debian, git, curl,
/// Claude Code).
pub const AGENT: &str = "claude";
/// sbx's built-in agent kits.
pub const AGENTS: [&str; 10] = ["claude", "codex", "copilot", "cursor", "devin", "docker-agent", "droid", "kiro", "opencode", "shell"];
/// Where wisp's npm releases are (each platform's binary is the `wisp-agents@<version>-linux-<arch>` tarball).
pub const REGISTRY: &str = "https://registry.npmjs.org/wisp-agents/-/wisp-agents";

/// Said beside a Docker Sandboxes destination.
pub const NOTE: &str = "Each sandbox is a microVM on this computer with its own kernel, and its traffic goes through Docker Sandboxes' network policy (sbx policy ls).";

/// The destination's `agent`, when it's one of sbx's kits.
pub fn agent_ok(s: &str) -> Result<&str, String> {
    if AGENTS.contains(&s) { Ok(s) } else { Err(format!("{s:?} isn't a Docker Sandboxes agent ({}).", AGENTS.join(", "))) }
}

/// A release version as it may go into a script: `1.0.0-alpha.31`.
pub fn version_ok(v: &str) -> bool {
    !v.is_empty() && v.len() <= 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

fn plain(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// `wisp-<host>-<sandbox id>`: sbx has no labels, so its name says whose it is (`wisp-host`) and which (`wisp-sandbox`).
/// One name per sandbox, so a retried create can't make two.
pub fn name(host: &str, sandbox_id: &str) -> Option<String> {
    let id = sandbox_id.to_ascii_lowercase();
    (plain(host) && plain(&id) && host.len() <= 24 && id.len() <= 24).then(|| format!("wisp-{host}-{id}"))
}

/// A name [`name`] made: its host and sandbox id.
pub fn parse_name(n: &str) -> Option<(&str, &str)> {
    let (host, id) = n.strip_prefix("wisp-")?.split_once('-')?;
    (plain(host) && plain(id)).then_some((host, id))
}

pub fn ours(n: &str) -> bool {
    parse_name(n).is_some()
}

/// How one sandbox is made, beside its spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateOpts {
    pub agent: String,
    /// `-t`: an image in place of the kit's own
    pub image: Option<String>,
    /// the loopback port its wisp is published on (fixed: sbx keeps it across a restart)
    pub port: u16,
}

/// `sbx create`: no workspace, nothing of this computer's in it (no skills store, no MCP server), its port on loopback.
pub fn create_args(name: &str, spec: &CreateSpec, o: &CreateOpts) -> Vec<String> {
    let mut a: Vec<String> = vec!["create".into(), o.agent.clone(), "--name".into(), name.into()];
    a.extend(["--publish".into(), format!("127.0.0.1:{}:{PORT}", o.port)]);
    a.extend(["--skills", "off", "--static-mcp", "none", "--no-input"].map(str::to_owned));
    if let Some(t) = o.image.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        a.extend(["-t".into(), t.to_owned()]);
    }
    if let Some(m) = spec.cpu_millis.filter(|m| *m > 0) {
        a.extend(["--cpus".into(), m.div_ceil(1000).to_string()]);
    }
    if let Some(mb) = spec.memory_mb.filter(|m| *m > 0) {
        a.extend(["--memory".into(), format!("{}m", mb.max(512))]);
    }
    a
}

/// Where the script puts this wisp's release in the sandbox.
fn wisp_path(version: &str) -> String {
    format!("$HOME/.wisp-agents/{version}/bin/wisp")
}

/// Puts this wisp's release (`version`) in the sandbox once: the image's own `wisp` when it's that version, else the
/// release's Linux binary from npm (what `npm install wisp-agents` would fetch). Idempotent.
pub fn install_script(version: &str) -> String {
    format!(
        r#"set -eu
v='{version}'
d="$HOME/.wisp-agents/$v"
[ -x "$d/bin/wisp" ] && exit 0
if command -v wisp >/dev/null 2>&1 && wisp --version 2>/dev/null | grep -qF "$v"; then
  mkdir -p "$d/bin" && ln -sf "$(command -v wisp)" "$d/bin/wisp" && exit 0
fi
case "$(uname -m)" in aarch64|arm64) a=arm64 ;; x86_64|amd64) a=x64 ;; *) echo "no wisp release for $(uname -m)" >&2; exit 3 ;; esac
t="$d.part"
rm -rf "$t" && mkdir -p "$t"
curl -fsSL "{REGISTRY}-$v-linux-$a.tgz" | tar xz -C "$t" --strip-components=1
"$t/bin/wisp" --version >/dev/null
mv "$t" "$d"
"#
    )
}

/// Where a wisp from this computer lands in the sandbox before it's put in place (`sbx cp` takes no `$HOME`).
pub const STAGED: &str = "/tmp/wisp-from-this-computer";

/// `sbx cp <local> <name>:STAGED`: a Linux wisp built on this computer (`WISP_SANDBOX_LINUX_WISP`, for trying an
/// unreleased build end to end; a release fetches its own, [`install_script`]).
pub fn copy_args(name: &str, local: &str) -> Vec<String> {
    vec!["cp".into(), local.into(), format!("{name}:{STAGED}")]
}

/// Puts the wisp [`copy_args`] brought in where [`serve_args`] runs it, checked to run there. `sbx cp` leaves the
/// file root's in sticky `/tmp`, so the box's user copies it (a `mv` is refused) and drops the 300 MB if it may.
pub fn place_script(version: &str) -> String {
    format!(
        r#"set -eu
d="$HOME/.wisp-agents/{version}"
mkdir -p "$d/bin"
cp -f '{STAGED}' "$d/bin/wisp"
rm -f '{STAGED}' 2>/dev/null || true
chmod +x "$d/bin/wisp"
"$d/bin/wisp" --version >/dev/null
"#
    )
}

/// `sbx exec <name> sh -c <place>`.
pub fn place_args(name: &str, version: &str) -> Vec<String> {
    vec!["exec".into(), name.into(), "sh".into(), "-c".into(), place_script(version)]
}

/// `sbx exec <name> sh -c <install>`.
pub fn install_args(name: &str, version: &str) -> Vec<String> {
    vec!["exec".into(), name.into(), "sh".into(), "-c".into(), install_script(version)]
}

/// `sbx exec -e … <name> sh -c 'exec wisp serve'`: the session the sandbox runs while, with only `spec.env()`'s
/// variables (never a secret).
pub fn serve_args(name: &str, spec: &CreateSpec, version: &str) -> Vec<String> {
    let mut a: Vec<String> = vec!["exec".into()];
    let mut env = spec.env();
    env.insert("WISP_PORT".into(), PORT.to_string());
    for (k, v) in &env {
        a.extend(["-e".into(), format!("{k}={v}")]);
    }
    a.extend([name.into(), "sh".into(), "-c".into(), format!("exec \"{}\" serve --port {PORT}", wisp_path(version))]);
    a
}

/// The endpoint a published loopback port is reached at.
pub fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// sbx's state word as a sandbox's: stopped is gone (its wisp, and the claim it held, ended with its session).
pub fn state_of(s: &str) -> RemoteState {
    match s.trim().to_ascii_lowercase().as_str() {
        "running" => RemoteState::Running,
        "creating" | "starting" | "pending" => RemoteState::Starting,
        _ => RemoteState::Gone,
    }
}

/// `sbx ls --json`: wisp's sandboxes (by name), any computer's.
pub fn parse_ls(out: &str) -> Vec<RemoteSandbox> {
    let v: Value = serde_json::from_str(out.trim()).unwrap_or(Value::Null);
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let n = s.get("name")?.as_str()?;
            let (host, id) = parse_name(n)?;
            Some(RemoteSandbox {
                id: n.to_owned(),
                sandbox: id.to_owned(),
                name: String::new(),
                host: host.to_owned(),
                state: state_of(s.get("status").and_then(Value::as_str).unwrap_or_default()),
            })
        })
        .collect()
}

/// `sbx inspect --json`'s state.
pub fn parse_inspect(out: &str) -> RemoteState {
    let v: Value = serde_json::from_str(out.trim()).unwrap_or(Value::Null);
    state_of(v.get("state").and_then(Value::as_str).unwrap_or_default())
}

/// `sbx version`'s version (`sbx version v0.55.0 <commit> (build …)`).
pub fn parse_version(out: &str) -> Option<&str> {
    out.split_whitespace().find(|w| w.strip_prefix('v').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))
}

/// What sbx said went wrong: its `error:` line and its `try:` hint (it prints both on stderr).
pub fn said(stderr: &str) -> String {
    let mut err = None;
    let mut hint = None;
    for l in stderr.lines().map(str::trim) {
        if let Some(e) = l.strip_prefix("error:").or_else(|| l.strip_prefix("Error:")) {
            err.get_or_insert(e.trim());
        } else if let Some(h) = l.strip_prefix("try:") {
            hint.get_or_insert(h.trim());
        }
    }
    let err = err.or_else(|| stderr.lines().map(str::trim).rfind(|l| !l.is_empty())).unwrap_or("no reason given");
    let s = match hint {
        Some(h) => format!("{err} (try: {h})"),
        None => err.to_owned(),
    };
    s.chars().take(300).collect()
}

/// sbx doesn't know the sandbox.
pub fn not_found(stderr: &str) -> bool {
    stderr.contains("not found")
}

/// The global network policy was never chosen: nothing starts until it is.
pub fn no_policy(stderr: &str) -> bool {
    stderr.contains("network policy has not been initialized")
}

#[cfg(test)]
mod tests;
