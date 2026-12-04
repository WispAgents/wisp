//! A failed Test's one fix (ADR-0164), sans IO: from how the agent failed to start (its program missing, its output,
//! its exit), the line that says what's wrong and the button that fixes it.

use wisp_acp_api::{Fix, FixKind};

use crate::AgentSpec;

/// How a Test went wrong, as the host saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure<'a> {
    /// `spec.command` isn't on PATH
    Missing,
    /// it ended or ran out of time before the handshake: what it wrote on stderr and the first non-ACP stdout line
    NoHandshake { stderr: &'a str, stdout: &'a str, timed_out: bool },
    /// the handshake ran, and failed: its error
    Refused(&'a str),
}

/// Where to get the runners a registry agent uses.
const NODE_URL: &str = "https://nodejs.org/en/download";
const UV_URL: &str = "https://docs.astral.sh/uv/getting-started/installation/";

/// The fix for `failure`, on `os` (`macos`, `linux`, `windows`); None when wisp can't tell (the error says it all).
pub fn diagnose(spec: &AgentSpec, failure: Failure<'_>, os: &str) -> Option<Fix> {
    match failure {
        Failure::Missing => Some(missing(spec, os)),
        Failure::NoHandshake { stderr, stdout, timed_out } => {
            let text = format!("{stderr}\n{stdout}");
            let lower = text.to_lowercase();
            if let Some(env) = key_named(&text) {
                return Some(Fix { kind: FixKind::Key, env, ..Fix::default() });
            }
            if ["enotfound", "eai_again", "econnrefused", "etimedout", "network", "getaddrinfo", "could not resolve"]
                .iter()
                .any(|w| lower.contains(w))
            {
                return Some(Fix { kind: FixKind::Retry, ..Fix::default() });
            }
            let not_acp = ["unknown option", "unknown argument", "unknown flag", "unrecognized option", "unexpected argument", "usage:"]
                .iter()
                .any(|w| lower.contains(w));
            if (not_acp || timed_out || !stdout.trim().is_empty()) && !spec.args.iter().any(|a| a.contains("acp")) {
                let mut line = command_line(spec);
                line.push_str(" --acp");
                return Some(Fix { kind: FixKind::Args, line, ..Fix::default() });
            }
            None
        }
        Failure::Refused(e) => key_named(e).map(|env| Fix { kind: FixKind::Key, env, ..Fix::default() }),
    }
}

fn missing(spec: &AgentSpec, os: &str) -> Fix {
    let (what, url, command) = match spec.command.as_str() {
        "npx" | "node" | "npm" => ("Node.js", NODE_URL, if os == "macos" { "brew install node" } else { "" }),
        "uvx" | "uv" => (
            "uv",
            UV_URL,
            if os == "windows" {
                "powershell -c \"irm https://astral.sh/uv/install.ps1 | iex\""
            } else {
                "curl -LsSf https://astral.sh/uv/install.sh | sh"
            },
        ),
        _ => (spec.label(&spec.command), spec.website.as_str(), ""),
    };
    Fix { kind: FixKind::Install, what: what.to_owned(), url: url.to_owned(), command: command.to_owned(), ..Fix::default() }
}

fn command_line(spec: &AgentSpec) -> String {
    std::iter::once(spec.command.as_str()).chain(spec.args.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")
}

/// An env var the agent says it needs: an upper-case name with KEY or TOKEN in it, next to words that say it's missing.
fn key_named(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    if !["not set", "missing", "required", "must be set", "no api key", "please set", "is unset", "not found"]
        .iter()
        .any(|w| lower.contains(w))
    {
        return None;
    }
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .find(|w| {
            w.len() >= 5
                && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                && w.contains('_')
                && (w.contains("KEY") || w.contains("TOKEN"))
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(command: &str, args: &[&str]) -> AgentSpec {
        AgentSpec { command: command.into(), args: args.iter().map(|a| (*a).to_owned()).collect(), ..AgentSpec::default() }
    }

    #[test]
    fn a_missing_runner_says_what_to_install() {
        let f = diagnose(&spec("npx", &["-y", "a"]), Failure::Missing, "macos").unwrap_or_default();
        assert_eq!((f.kind, f.what.as_str(), f.command.as_str()), (FixKind::Install, "Node.js", "brew install node"));
        assert_eq!(f.url, NODE_URL);
        let f = diagnose(&spec("npx", &[]), Failure::Missing, "linux").unwrap_or_default();
        assert_eq!(f.command, "", "no package manager guessed on Linux: the page says");
        let f = diagnose(&spec("uvx", &["fast-agent-acp"]), Failure::Missing, "linux").unwrap_or_default();
        assert_eq!((f.what.as_str(), f.url.as_str()), ("uv", UV_URL));
        assert!(f.command.contains("astral.sh/uv/install.sh"));
        let mut s = spec("goose", &["acp"]);
        s.name = "Goose".into();
        s.website = "https://block.github.io/goose".into();
        let f = diagnose(&s, Failure::Missing, "macos").unwrap_or_default();
        assert_eq!((f.what.as_str(), f.url.as_str()), ("Goose", "https://block.github.io/goose"));
    }

    #[test]
    fn an_agent_not_started_in_its_acp_mode_gets_try_acp() {
        let s = spec("myagent", &["run"]);
        let f = diagnose(&s, Failure::NoHandshake { stderr: "error: unknown option '--foo'", stdout: "", timed_out: false }, "macos");
        assert_eq!(f.map(|f| (f.kind, f.line)), Some((FixKind::Args, "myagent run --acp".into())));
        // a chat UI printed on stdout and never answered
        let f = diagnose(&s, Failure::NoHandshake { stderr: "", stdout: "Welcome! >", timed_out: true }, "macos");
        assert_eq!(f.map(|f| f.kind), Some(FixKind::Args));
        // already in an ACP mode: nothing to suggest
        let f = diagnose(&spec("x", &["--acp"]), Failure::NoHandshake { stderr: "usage: x", stdout: "", timed_out: false }, "macos");
        assert_eq!(f, None);
        // it crashed quietly: wisp can't tell
        assert_eq!(diagnose(&s, Failure::NoHandshake { stderr: "segfault", stdout: "", timed_out: false }, "macos"), None);
    }

    #[test]
    fn a_missing_key_or_the_network_is_named() {
        let s = spec("npx", &["-y", "a", "--acp"]);
        let f = diagnose(&s, Failure::NoHandshake { stderr: "Error: OPENAI_API_KEY is not set", stdout: "", timed_out: false }, "linux");
        assert_eq!(f.map(|f| (f.kind, f.env)), Some((FixKind::Key, "OPENAI_API_KEY".into())));
        let f = diagnose(&s, Failure::Refused("Missing ANTHROPIC_API_KEY environment variable"), "linux");
        assert_eq!(f.map(|f| f.env), Some("ANTHROPIC_API_KEY".into()));
        let f = diagnose(
            &s,
            Failure::NoHandshake { stderr: "npm ERR! code ENOTFOUND registry.npmjs.org", stdout: "", timed_out: false },
            "linux",
        );
        assert_eq!(f.map(|f| f.kind), Some(FixKind::Retry));
        assert_eq!(diagnose(&s, Failure::Refused("Internal error"), "linux"), None);
    }
}
