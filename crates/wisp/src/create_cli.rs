//! `wisp create [preset] [key=value…]`: a well-known setup, step by step, as `npm create vite` makes a project. It
//! picks a preset, asks its questions, signs in to what it needs (the agents, GitHub's CLI, a channel's tokens), writes
//! `.wisp/<preset>.wisp.yml` and applies it. When it ends, the setup runs: nothing is left to configure.
//!
//! Without a terminal (an agent, a script) nothing is asked: `key=value` words answer, the rest take their defaults,
//! and a sign-in or secret it lacks is an error that says what to run. `--dry-run` prints the file and stops.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wisp_cli_core::term::{BOLD, CYAN, DIM, GREEN, YELLOW, paint};

use crate::client::{CliError, Client, Result};
use crate::code::Opts;
use crate::create_ask as ask;
use crate::presets::{self, Kind, Preset};

/// GitHub's CLI as wisp.accounts signs in to it (`accounts::gh::ID`): the issue and PR triggers read GitHub with it.
pub const GH: &str = "gh";

/// `wisp create …`.
pub async fn run(port: u16, o: &Opts, cwd: &Path) -> Result<i32> {
    let (sets, rest) = presets::split_sets(&o.words);
    let interactive = ask::can_ask() && !o.yes;
    let preset = match rest.as_slice() {
        [] if interactive => choose(o.hub.is_some())?,
        [] => return Err(CliError::Usage(format!("wisp create <preset> [key=value…], one of:\n{}", listing()))),
        [name] => presets::find(name).ok_or_else(|| CliError::Usage(format!("no preset {name}; there's:\n{}", listing())))?,
        _ => return Err(CliError::Usage("wisp create [preset] [key=value…]".into())),
    };
    if let Some(k) = sets.keys().find(|k| preset.question(k).is_none()) {
        let ids: Vec<&str> = preset.questions.iter().map(|q| q.id.as_str()).collect();
        return Err(CliError::Usage(format!("{} asks no {k}: it takes {}", preset.name, ids.join(", "))));
    }
    if let Some(team) = o.hub.as_deref() {
        return crate::create_hub::run(port, o, cwd, &preset, &sets, team).await;
    }
    let root = repo_root(cwd)?;
    let c = Client::connect(port, true).await?;
    header(&preset);
    let st = crate::cli::style();
    let mut values = answers(&c, &preset, &sets, interactive).await?;
    let project = project_of(&c, &root, o.dry_run).await?;
    values.extend(presets::project_values(&project));
    // the repo's own folder: its triggers take the repo they're in, on every teammate's wisp (not this wisp's name)
    let text = preset.for_repo().render(&values).map_err(CliError::said)?;
    if o.dry_run {
        crate::scripted::say(&format!("# .wisp/{}\n{text}", preset.file_name()));
        return Ok(0);
    }
    sign_ins(&c, &preset, &values, interactive).await?;
    before(&c, &preset, &values, interactive).await?;
    settings(&c, &preset).await?;
    let Some(file) = write(&root, &preset, &text, interactive, o.yes)? else { return Ok(1) };
    eprintln!("{} {}", paint(&st, GREEN, "+"), file.display());
    let applied = apply(&c, &preset, &root, o, interactive).await?;
    if applied != 0 {
        eprintln!("\n  {} the file is in {}: change it, then wisp apply", paint(&st, YELLOW, "!"), file.display());
        return Ok(applied);
    }
    after(&c, &preset).await;
    done(&preset, &values, &file);
    Ok(0)
}

fn listing() -> String {
    presets::all().iter().map(|p| format!("  {:<20} {}", p.name, p.description)).collect::<Vec<_>>().join("\n")
}

/// The preset's name and what it does, as the wizard starts.
pub(crate) fn header(p: &Preset) {
    let st = crate::cli::style();
    eprintln!("\n{}  {}\n   {}\n", paint(&st, CYAN, "◆"), paint(&st, BOLD, &p.title), paint(&st, DIM, &p.description));
}

/// The picker: on a hub, only the presets that can go there.
fn choose(hub: bool) -> Result<Preset> {
    let all: Vec<Preset> = presets::all().into_iter().filter(|p| !hub || p.hub_ready().is_ok()).collect();
    let items: Vec<(String, String)> = all.iter().map(|p| (p.title.clone(), p.name.clone())).collect();
    let i = ask::pick("Which setup?", &items, 0)?;
    Ok(all[i].clone())
}

/// The git repo `cwd` is in: presets watch its GitHub and write its `.wisp/`.
pub(crate) fn repo_root(cwd: &Path) -> Result<PathBuf> {
    let out = std::process::Command::new("git").args(["rev-parse", "--show-toplevel"]).current_dir(cwd).output();
    match out {
        Ok(o) if o.status.success() => Ok(PathBuf::from(String::from_utf8_lossy(&o.stdout).trim())),
        _ => Err(CliError::said("not in a git repo: run wisp create in the repo the setup is for")),
    }
}

/// The repo as a wisp project (added if it isn't one), by its name: the triggers watch it. `--dry-run` adds nothing.
async fn project_of(c: &Client, root: &Path, dry: bool) -> Result<String> {
    let path = wisp_runtime_api::paths::canonical_project_path(&root.display().to_string(), None);
    let folder_name = || root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if dry {
        return Ok(folder_name());
    }
    let added = c.cmd("runtime.projectAdd", json!({ "path": path })).await?;
    Ok(added.get("name").and_then(Value::as_str).map_or_else(folder_name, str::to_owned))
}

/// Each question answered: by `key=value`, at the terminal, or at its default.
pub(crate) async fn answers(
    c: &Client,
    p: &Preset,
    sets: &BTreeMap<String, String>,
    interactive: bool,
) -> Result<BTreeMap<String, String>> {
    let agents = if p.questions.iter().any(|q| q.kind == Kind::Agent) { installed(c).await? } else { Vec::new() };
    let mut values = BTreeMap::new();
    for q in &p.questions {
        let given = sets.get(&q.id).cloned();
        let answer = match (&q.kind, given) {
            (_, Some(a)) => a,
            (Kind::Agent, None) => agent(q, &agents, interactive)?,
            // one choice left (a hub's: `me` is the hub's account there): nothing to ask
            (Kind::Choice, None) if interactive && q.choices.len() > 1 => {
                let items: Vec<(String, String)> = q.choices.iter().map(|c| (c.label.clone(), String::new())).collect();
                (ask::pick(&q.ask, &items, 0)? + 1).to_string()
            }
            (Kind::Text, None) if interactive => ask::text(&q.ask, q.default.as_deref())?,
            (_, None) => Preset::default_answer(q).ok_or_else(|| CliError::Usage(format!("{}: say it with {}=…", q.ask, q.id)))?,
        };
        if q.kind == Kind::Agent && !agents.iter().any(|(id, ..)| *id == answer) {
            return Err(CliError::said(format!("{answer} isn't installed here: {}", ids(&agents))));
        }
        values.extend(Preset::take(q, &answer).map_err(CliError::Usage)?);
    }
    Ok(values)
}

fn ids(agents: &[(String, String, Option<bool>)]) -> String {
    if agents.is_empty() {
        return "no coding agent is installed (Settings → Agents installs one)".into();
    }
    format!("installed: {}", agents.iter().map(|(id, ..)| id.as_str()).collect::<Vec<_>>().join(", "))
}

/// The coding agents installed here: id, name, signed in.
async fn installed(c: &Client) -> Result<Vec<(String, String, Option<bool>)>> {
    let list = c.cmd("runtime.agents", json!({})).await?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a.get("available").and_then(Value::as_bool) == Some(true))
        .filter_map(|a| {
            let id = a.get("id")?.as_str()?.to_owned();
            let name = a.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned();
            Some((id, name, a.get("signedIn").and_then(Value::as_bool)))
        })
        .collect())
}

/// An agent question: the preset's default when it's installed, else the first installed one.
fn agent(q: &presets::Question, agents: &[(String, String, Option<bool>)], interactive: bool) -> Result<String> {
    if agents.is_empty() {
        return Err(CliError::said(ids(agents)));
    }
    let at = agents.iter().position(|(id, ..)| Some(id.as_str()) == q.default.as_deref()).unwrap_or(0);
    if !interactive {
        return Ok(agents[at].0.clone());
    }
    let items: Vec<(String, String)> = agents
        .iter()
        .map(|(id, name, signed)| (name.clone(), if *signed == Some(false) { format!("{id} · signed out") } else { id.clone() }))
        .collect();
    Ok(agents[ask::pick(&q.ask, &items, at)?].0.clone())
}

/// GitHub's CLI and each agent the preset runs, signed in (here, now, when there's a terminal).
async fn sign_ins(c: &Client, p: &Preset, values: &BTreeMap<String, String>, interactive: bool) -> Result<()> {
    let names = installed(c).await.unwrap_or_default();
    let mut who: Vec<(String, String)> = p
        .agent_needs()
        .filter_map(|q| values.get(q))
        .map(|id| (id.clone(), names.iter().find(|(i, ..)| i == id).map_or_else(|| id.clone(), |(_, n, _)| n.clone())))
        .collect();
    if p.needs_gh() {
        who.insert(0, (GH.into(), "GitHub CLI".into()));
    }
    who.dedup();
    for (agent, name) in who {
        crate::create_signin::ensure(c, &agent, &name, interactive).await?;
    }
    Ok(())
}

/// The preset's `before` steps: what to read, copy or set up outside wisp before its secrets are asked (Slack's app
/// manifest; a webhook's URL, made here, to paste into Linear or Sentry).
async fn before(c: &Client, p: &Preset, values: &BTreeMap<String, String>, interactive: bool) -> Result<()> {
    let st = crate::cli::style();
    for s in &p.before {
        if !s.hook.is_empty() {
            crate::create_hook::step(c, &p.fill(&s.hook, values), &p.fill(&s.say, values), interactive).await?;
            continue;
        }
        if !s.say.is_empty() {
            eprintln!("\n{} {}", paint(&st, CYAN, "◆"), p.fill(&s.say, values));
        }
        if !s.cmd.is_empty() {
            let v = c.cmd(&s.cmd, s.args.clone()).await?;
            let shown = v.as_str().map_or_else(|| serde_json::to_string_pretty(&v).unwrap_or_default(), str::to_owned);
            crate::scripted::say(&shown);
        }
    }
    Ok(())
}

/// This computer's settings the preset needs (webhook triggers on), each said as it's switched.
async fn settings(c: &Client, p: &Preset) -> Result<()> {
    let st = crate::cli::style();
    for (key, value) in &p.settings {
        c.cmd("settings.set", json!({ "key": key, "value": value })).await?;
        eprintln!("{} {key} {}", paint(&st, GREEN, "✔"), paint(&st, DIM, &format!("set to {value} on this computer")));
    }
    Ok(())
}

/// `.wisp/<preset>.wisp.yml` written (`.wisp/` made first, as `wisp init` makes it). One that's there and different is
/// replaced when asked (a terminal) or with `--yes`; without a terminal and without it, kept. None: kept.
fn write(root: &Path, p: &Preset, text: &str, interactive: bool, yes: bool) -> Result<Option<PathBuf>> {
    let dir = root.join(".wisp");
    if !dir.is_dir() {
        crate::folder::init(root, &Opts { here: true, ..Opts::default() })?;
    }
    let file = dir.join(p.file_name());
    let had = std::fs::read_to_string(&file).ok();
    if had.as_deref().is_some_and(|h| h != text) {
        let replace = yes || (interactive && ask::yes(&format!(".wisp/{} is there already. Replace it?", p.file_name()), false)?);
        if !replace {
            eprintln!("  nothing changed: {} is as it was (--dry-run prints the new one, --yes replaces it)", file.display());
            return Ok(None);
        }
    }
    std::fs::write(&file, text).map_err(|e| CliError::said(e.to_string()))?;
    Ok(Some(file))
}

/// The folder planned: each secret it lacks asked (hidden) and kept, then applied as `wisp apply` does.
async fn apply(c: &Client, p: &Preset, root: &Path, o: &Opts, interactive: bool) -> Result<i32> {
    let st = crate::cli::style();
    let opts = Opts { yes: true, ..Opts::default() };
    let missing = crate::code::planned(c, "apply", &opts, root).await?.plan.missing_secrets;
    for name in &missing {
        if !interactive {
            return Err(CliError::said(format!("{name} isn't set here: wisp secret set {name}, then wisp create {} --yes", p.name)));
        }
        if let Some(h) = p.secrets.get(name) {
            eprintln!("{} {}", paint(&st, CYAN, "◆"), paint(&st, DIM, h));
        }
        let v = crate::secret_cli::value(name)?;
        c.cmd("resources.secretSet", json!({ "name": name, "value": v })).await?;
        eprintln!("{} {name} {}", paint(&st, GREEN, "✔"), paint(&st, DIM, "kept in ~/.wisp/secrets.json"));
    }
    eprintln!();
    crate::code::apply(c, "apply", &Opts { yes: o.yes || !interactive, ..Opts::default() }, root).await
}

/// The preset's `after` steps: a channel's link code, to send its bot. `channels.setup` with nothing to change issues
/// one, as Settings → Phone does when the pane opens on a channel nobody is linked to yet.
async fn after(c: &Client, p: &Preset) {
    let st = crate::cli::style();
    for s in p.after.iter().filter(|s| !s.link.is_empty()) {
        let row = c.cmd("channels.setup", json!({ "transport": s.link })).await.unwrap_or(Value::Null);
        if let Some(code) = row.get("linkCode").and_then(Value::as_str).filter(|c| !c.is_empty()) {
            eprintln!("\n{} Link yourself: send the bot {} in a DM", paint(&st, CYAN, "◆"), paint(&st, BOLD, &format!("link {code}")));
        } else {
            let why = row.get("error").and_then(Value::as_str).map(|e| format!(" ({e})")).unwrap_or_default();
            eprintln!("\n{} {} isn't connected yet{why}: wisp channels status says where it stands", paint(&st, YELLOW, "!"), s.link);
        }
    }
}

fn done(p: &Preset, values: &BTreeMap<String, String>, file: &Path) {
    let st = crate::cli::style();
    eprintln!("\n{} {} is set up.", paint(&st, GREEN, "✔"), paint(&st, BOLD, &p.title));
    for l in p.next_lines(values) {
        eprintln!("  {l}");
    }
    eprintln!("  {}", paint(&st, DIM, &format!("Commit {} so your team gets it; change it and wisp apply.", file.display())));
}

/// Whether the words after `create` are the command's: none, one word (a preset, or a slip it lists them for), or
/// `key=value` answers after it. Anything else (`wisp create a landing page`) is a prompt.
pub fn shaped(words: &[String]) -> bool {
    let (_, rest) = presets::split_sets(words);
    match rest.as_slice() {
        [] => true,
        [one] => !one.contains(char::is_whitespace),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::shaped;

    fn w(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    /// `wisp create` is the wizard; `wisp create a landing page` is still a task, as `wisp init the schema` is.
    #[test]
    fn create_is_the_wizard_only_in_its_own_shape_and_otherwise_a_prompt() {
        for words in [&[][..], &["issue-to-pr"], &["issue-to-pr", "label=bug", "agent=codex"], &["label=bug"], &["nope"]] {
            assert!(shaped(&w(words)), "{words:?}");
        }
        for words in [&["a", "landing", "page"][..], &["a landing page"], &["tests", "for", "x=1"]] {
            assert!(!shaped(&w(words)), "{words:?}");
        }
    }
}
