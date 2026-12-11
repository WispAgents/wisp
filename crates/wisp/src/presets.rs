//! `wisp create`'s presets: well-known setups (issues to PRs, PR review, red CI, a nightly audit, Slack …) as a few
//! questions and a `.wisp/<name>.wisp.yml` template. Pure: what a preset asks, which answers fill it, the file it
//! writes. The wizard (asking, signing in, applying) is `create_cli.rs`.
//!
//! A preset is one YAML file in `crates/wisp/presets/`. Its template's `<<id>>` is a question's answer: a text answer
//! goes in as a quoted YAML string (so it stands as a whole value), an agent as its id, a choice as its `value` (a YAML
//! fragment), and a choice's `sets` fill other placeholders. `<<project>>` is the repo's project name in wisp,
//! `<<slug>>` the prefix of the resources' names (a wisp has one namespace for every repo's).

use std::collections::BTreeMap;

use serde::Deserialize;
use wisp_resources_core::formula;

const FILES: [&str; 9] = [
    include_str!("../presets/issue-to-pr.yml"),
    include_str!("../presets/pr-review.yml"),
    include_str!("../presets/ci-fixer.yml"),
    include_str!("../presets/software-factory.yml"),
    include_str!("../presets/nightly-audit.yml"),
    include_str!("../presets/dependency-updates.yml"),
    include_str!("../presets/linear-issues.yml"),
    include_str!("../presets/sentry-alerts.yml"),
    include_str!("../presets/slack-bot.yml"),
];

/// The placeholders every preset may use besides its questions: the repo's project name (quoted), and its slug, the
/// prefix of every resource a preset names, so the same preset in two repos never takes over the other's trigger.
pub const PROJECT: &str = "project";
pub const SLUG: &str = "slug";
/// The prefix of a crew member's name: a member's name is at most 24 characters (v1's `NAME`), so a long slug is cut
/// (see [`crew_prefix`]) and the presets' crew names end in at most 9 more (`-reviewer`).
pub const CREW: &str = "crew";

/// A slug as a crew name's prefix: at most 15 characters. A longer one keeps its first 10 and 4 hex characters of its
/// whole (FNV-1a), so two repos whose names start alike never share a member: `hello-world` → `hello-world`,
/// `my-very-long-service` → `my-very-lo-3f2a`.
pub fn crew_prefix(slug: &str) -> String {
    if slug.chars().count() <= 15 {
        return slug.to_owned();
    }
    let hash = slug.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let head: String = slug.chars().take(10).collect();
    format!("{}-{:04x}", head.trim_end_matches('-'), hash & 0xffff)
}

/// The placeholders every preset's names take, from the project's name in wisp.
pub fn project_values(project: &str) -> [(String, String); 3] {
    let slug = slug(project);
    [(PROJECT.to_owned(), quoted(project)), (CREW.to_owned(), crew_prefix(&slug)), (SLUG.to_owned(), slug)]
}

/// A project name as a resource name's prefix: lowercase letters, digits and single `-`.
pub fn slug(project: &str) -> String {
    let mut out = String::new();
    for c in project.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() { "repo".to_owned() } else { out.to_owned() }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    pub title: String,
    pub description: String,
    /// sign-ins it can't work without: `gh`, or `agent:<question>` (the harness that question picks)
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub questions: Vec<Question>,
    /// before the file is applied: what to show (a command's answer, to copy)
    #[serde(default)]
    pub before: Vec<Step>,
    /// the secrets its template references, each with where to find it
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    /// this computer's settings it needs (`automations.webhookTriggers: true`): set here, never in the file, since every
    /// teammate's computer says for itself (two presets may need the same one)
    #[serde(default)]
    pub settings: BTreeMap<String, serde_json::Value>,
    pub template: String,
    /// after it's applied (`link: <transport>`: the channel's link code)
    #[serde(default)]
    pub after: Vec<Step>,
    /// what to try once it's set up
    #[serde(default)]
    pub next: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Text,
    Agent,
    Choice,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub id: String,
    pub ask: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub label: String,
    pub value: String,
    #[serde(default)]
    pub sets: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(default)]
    pub say: String,
    #[serde(default)]
    pub cmd: String,
    #[serde(default)]
    pub args: serde_json::Value,
    #[serde(default)]
    pub link: String,
    /// a webhook trigger's name: its grid URL is made (ADR-0147) and `say` shows it as `{url}`
    #[serde(default)]
    pub hook: String,
}

/// Every preset, in the order the picker shows them.
pub fn all() -> Vec<Preset> {
    FILES.iter().filter_map(|t| parse(t).ok()).collect()
}

pub fn find(name: &str) -> Option<Preset> {
    all().into_iter().find(|p| p.name == name)
}

fn parse(text: &str) -> Result<Preset, String> {
    let v = formula::documents(text, formula::Format::Yaml)?.into_iter().next().unwrap_or_default();
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// An agent id as a template takes it bare: letters, digits, `-`, `_`, `.`.
pub fn agent_id_ok(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

impl Preset {
    pub fn question(&self, id: &str) -> Option<&Question> {
        self.questions.iter().find(|q| q.id == id)
    }

    /// The questions whose harness must be signed in (`agent:<id>` in `needs`).
    pub fn agent_needs(&self) -> impl Iterator<Item = &str> {
        self.needs.iter().filter_map(|n| n.strip_prefix("agent:"))
    }

    pub fn needs_gh(&self) -> bool {
        self.needs.iter().any(|n| n == "gh")
    }

    /// `.wisp/<name>.wisp.yml`
    pub fn file_name(&self) -> String {
        format!("{}.wisp.yml", self.name)
    }

    /// One answer, checked: a choice by its number (1-based) or its value; an agent id; any text. Its placeholder
    /// values (the question's and a choice's `sets`), as they go into the template.
    pub fn take(q: &Question, answer: &str) -> Result<Vec<(String, String)>, String> {
        let a = answer.trim();
        match q.kind {
            Kind::Text if a.is_empty() => Err(format!("{}: an answer is needed", q.id)),
            Kind::Text => Ok(vec![(q.id.clone(), quoted(a))]),
            Kind::Agent if agent_id_ok(a) => Ok(vec![(q.id.clone(), a.to_owned())]),
            Kind::Agent => Err(format!("{}: {a:?} isn't an agent id (claude, codex, opencode …)", q.id)),
            Kind::Choice => {
                let by_number = a.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|i| q.choices.get(i));
                let c = by_number.or_else(|| q.choices.iter().find(|c| c.value == a)).ok_or_else(|| {
                    format!(
                        "{}: pick 1 to {}, or one of: {}",
                        q.id,
                        q.choices.len(),
                        q.choices.iter().map(|c| c.value.as_str()).collect::<Vec<_>>().join(", ")
                    )
                })?;
                let mut out = vec![(q.id.clone(), c.value.clone())];
                out.extend(c.sets.iter().map(|(k, v)| (k.clone(), v.clone())));
                Ok(out)
            }
        }
    }

    /// The default answer to a question: its `default`, else a choice's first.
    pub fn default_answer(q: &Question) -> Option<String> {
        q.default.clone().or_else(|| (q.kind == Kind::Choice).then(|| "1".to_owned()))
    }

    /// The file, every placeholder filled. A placeholder nobody filled is an error, never left in.
    pub fn render(&self, values: &BTreeMap<String, String>) -> Result<String, String> {
        let mut out = String::with_capacity(self.template.len());
        let mut rest = self.template.as_str();
        while let Some(i) = rest.find("<<") {
            out.push_str(&rest[..i]);
            let after = &rest[i + 2..];
            let Some(j) = after.find(">>") else { return Err("a << with no >>".into()) };
            let key = &after[..j];
            let v = values.get(key).ok_or_else(|| format!("{}: nothing fills <<{key}>>", self.name))?;
            out.push_str(v);
            rest = &after[j + 2..];
        }
        out.push_str(rest);
        Ok(out)
    }

    /// `next` lines with their placeholders filled, quotes taken off text answers.
    pub fn next_lines(&self, values: &BTreeMap<String, String>) -> Vec<String> {
        self.next.iter().map(|l| self.fill(l, values)).collect()
    }

    /// Words shown to the user (`next`, a step's `say` and `hook`) with their placeholders filled, quotes taken off
    /// text answers.
    pub fn fill(&self, text: &str, values: &BTreeMap<String, String>) -> String {
        let plain: BTreeMap<String, String> =
            values.iter().map(|(k, v)| (k.clone(), serde_json::from_str::<String>(v).unwrap_or_else(|_| v.clone()))).collect();
        Self { template: text.to_owned(), ..self.clone() }.render(&plain).unwrap_or_else(|_| text.to_owned())
    }
}

/// Whether a choice narrows to you (`{ assignees: me }`, `{ reviewer: me }`): on a team's hub, `me` is the hub's GitHub
/// account, so such a choice would take nobody's issues there.
pub fn mine(c: &Choice) -> bool {
    std::iter::once(&c.value).chain(c.sets.values()).any(|v| v.contains(": me"))
}

impl Preset {
    /// Whether the preset can go on a team's hub (`wisp create <preset> --hub <team>`): one that needs this computer
    /// (a webhook URL through its tunnel, its settings, secrets kept here, a channel linked here) can't, yet.
    pub fn hub_ready(&self) -> Result<(), String> {
        if self.before.is_empty() && self.settings.is_empty() && self.secrets.is_empty() && self.after.is_empty() {
            return Ok(());
        }
        Err(format!(
            "{} needs this computer (its webhook URL, settings or secrets), so it can't go on a hub yet: wisp create {} sets it up here; \
             a hub's webhooks and Slack are in the team hubs guide",
            self.name, self.name
        ))
    }

    /// The preset as it goes in a repo's own `.wisp/`: no `project: <<project>>` line, so `wisp apply` gives each
    /// trigger the repo the folder is in (`code::anchor_paths`). A project's name is this wisp's: committed, it named
    /// nothing in a teammate's wisp, and their `wisp apply` refused the file (docs QA 2026-12-11).
    pub fn for_repo(&self) -> Self {
        let mut p = self.clone();
        let line = format!("project: <<{PROJECT}>>");
        p.template = p.template.split_inclusive('\n').filter(|l| l.trim() != line).collect();
        p
    }

    /// The preset as it goes on a hub: a choice that narrows to `me` left out (the team's issues, every PR).
    pub fn for_hub(&self) -> Self {
        let mut p = self.clone();
        for q in p.questions.iter_mut().filter(|q| q.kind == Kind::Choice) {
            let kept: Vec<Choice> = q.choices.iter().filter(|c| !mine(c)).cloned().collect();
            if !kept.is_empty() {
                q.choices = kept;
            }
        }
        p
    }
}

/// A GitHub repo as `owner/name`, from how a project or a git remote says it (`acme/app`,
/// `https://github.com/acme/app.git`, `git@github.com:acme/app.git`). None when it isn't one.
pub fn repo_name(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('/').trim_end_matches(".git");
    let s = s.rsplit_once("github.com").map_or(s, |(_, rest)| rest.trim_start_matches([':', '/']));
    let mut parts = s.split('/').filter(|p| !p.is_empty());
    let (owner, name) = (parts.next()?, parts.next()?);
    let ok = |p: &str| p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    (parts.next().is_none() && ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
}

/// A text answer as a YAML value: a JSON string is a YAML string, whatever it holds (`a: b`, `#`, quotes).
pub fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// `key=value` words (`wisp create issue-to-pr label=bug`), the rest returned as they were.
pub fn split_sets(words: &[String]) -> (BTreeMap<String, String>, Vec<String>) {
    let mut sets = BTreeMap::new();
    let mut rest = Vec::new();
    for w in words {
        match w.split_once('=') {
            Some((k, v)) if !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') => {
                sets.insert(k.to_owned(), v.to_owned());
            }
            _ => rest.push(w.clone()),
        }
    }
    (sets, rest)
}

#[cfg(test)]
#[path = "presets_tests.rs"]
mod tests;
