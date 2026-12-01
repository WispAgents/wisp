//! `wisp create <preset> --hub <team>` (ADR-0148): the same presets, on a team's hub, in one command. It finds the
//! team's hub folder in this repo (the one whose `grid.yml` names the team) or makes one (`wisp-hub/`, as `wisp grid
//! init` would, without its samples), names this repo as one of the hub's projects (by its GitHub name: the hub clones
//! it), asks the preset's questions (the agents the hub has, never "only mine": `me` is the hub's GitHub account
//! there), writes `<folder>/<preset>.wisp.yml` and deploys the folder as `wisp grid deploy` does. Then it says what
//! the hub still needs signed in.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wisp_cli_core::term::{BOLD, CYAN, DIM, GREEN, YELLOW, paint};

use crate::client::{CliError, Client, Result};
use crate::code::Opts;
use crate::create_ask as ask;
use crate::grid_cli::{self, FILE, Target};
use crate::presets::{self, Preset};

/// The folder `wisp create --hub` makes when the repo has none for the team (`wisp grid init`'s default).
const FOLDER: &str = "wisp-hub";

/// `wisp create <preset> --hub <team>`.
pub async fn run(port: u16, o: &Opts, cwd: &Path, preset: &Preset, sets: &BTreeMap<String, String>, team: &str) -> Result<i32> {
    preset.hub_ready().map_err(CliError::said)?;
    let p = preset.for_hub();
    let interactive = ask::can_ask() && !o.yes;
    let root = crate::create_cli::repo_root(cwd)?;
    let repo =
        remote(&root).ok_or_else(|| CliError::said("this repo has no GitHub remote (origin): a hub clones the repo by its GitHub name"))?;
    let (dir, t, new) = place(port, &root, team, o.grid.as_deref()).await?;
    let st = crate::cli::style();
    crate::create_cli::header(&p);
    eprintln!("   {} {}\n", paint(&st, DIM, "on"), paint(&st, BOLD, &format!("{team}'s hub at {}", t.hub)));
    let hub = grid_cli::hub_client(port, &t, &grid_cli::source(&root)).await?;
    let mut values = match crate::create_cli::answers(&hub, &p, sets, interactive).await {
        Ok(v) => v,
        // a deploy key can't list the hub's agents: this computer's stand in for the choice
        Err(_) => crate::create_cli::answers(&Client::connect(port, true).await?, &p, sets, interactive).await?,
    };
    let (project, project_file) = project_on_hub(&dir, &repo);
    values.extend(presets::project_values(&project));
    let text = p.render(&values).map_err(CliError::said)?;
    let file = dir.join(p.file_name());
    if o.dry_run {
        crate::scripted::say(&format!("# {}\n{text}", shown(&root, &file)));
        return Ok(0);
    }
    if new {
        for f in crate::grid_init::write_base(&dir, team, &t.grid)?.made {
            eprintln!("{} {}", paint(&st, GREEN, "+"), shown(&root, &f));
        }
    }
    if let Some((f, body)) = project_file {
        put(&f, &body)?;
        eprintln!("{} {} {}", paint(&st, GREEN, "+"), shown(&root, &f), paint(&st, DIM, &format!("({repo})")));
    }
    if !write(&root, &file, &text, interactive, o.yes)? {
        return Ok(1);
    }
    eprintln!();
    let deploy =
        Opts { files: vec![dir.display().to_string()], team: Some(team.to_owned()), yes: o.yes || !interactive, ..Opts::default() };
    let applied = crate::code::apply(&hub, "apply", &deploy, cwd).await?;
    let folder = shown(&root, &dir);
    if applied != 0 {
        eprintln!("\n  {} the file is in {}: change it, then wisp grid deploy {folder}", paint(&st, YELLOW, "!"), shown(&root, &file));
        return Ok(applied);
    }
    signed_in(&hub, &p, &values, team).await;
    eprintln!("\n{} {} is set up on {team}'s hub.", paint(&st, GREEN, "✔"), paint(&st, BOLD, &p.title));
    for l in p.next_lines(&values) {
        // the task is the hub's, not this wisp's: it shows on the hub (its machine is named after the team's display name)
        eprintln!("  {}", l.replace("`wisp ls` shows the task", &format!("the task shows on the hub (wisp team open {team})")));
    }
    eprintln!("  {}", paint(&st, DIM, &format!("Commit {folder}/ so your team reviews it; its workflow deploys each merge.")));
    Ok(0)
}

/// The team's hub folder in the repo (a `grid.yml` that names it, a few folders deep at most), or where a new one goes.
async fn place(port: u16, root: &Path, team: &str, grid: Option<&str>) -> Result<(PathBuf, Target, bool)> {
    let mut found = Vec::new();
    grid_files(root, 0, &mut found);
    for f in found {
        let t = grid_cli::read_target(&std::fs::read_to_string(&f).unwrap_or_default());
        if t.team == team && !t.hub.is_empty() {
            return Ok((f.parent().unwrap_or(root).to_path_buf(), t, false));
        }
    }
    let grid = match grid {
        Some(g) => g.to_owned(),
        None => grid_cli::signed_in_grid(port).await,
    };
    // `wisp-hub/` may be another team's: this one's goes beside it
    let dir = if root.join(FOLDER).join(FILE).exists() { root.join(format!("{FOLDER}-{team}")) } else { root.join(FOLDER) };
    Ok((dir, Target { hub: grid_cli::hub_url(&grid, team), grid, team: team.to_owned() }, true))
}

fn grid_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if path.is_dir() && depth < 3 && !name.starts_with('.') && !matches!(name.as_str(), "node_modules" | "target" | "vendor") {
            grid_files(&path, depth + 1, out);
        } else if name == FILE {
            out.push(path);
        }
    }
}

/// This repo as `owner/name`, from its `origin` remote.
fn remote(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git").args(["remote", "get-url", "origin"]).current_dir(root).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned()).and_then(|u| presets::repo_name(&u))
}

/// The hub's project for `repo`: the one the folder already names for it, else a new one (and its file).
fn project_on_hub(dir: &Path, repo: &str) -> (String, Option<(PathBuf, String)>) {
    let known = projects_in(dir);
    if let Some((name, _)) = known.iter().find(|(_, r)| presets::repo_name(r).as_deref() == Some(repo)) {
        return (name.clone(), None);
    }
    let base = presets::slug(repo.rsplit('/').next().unwrap_or(repo));
    // one more name than there are projects: one of them is free
    let name = (1..=known.len() + 1)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|n| !known.iter().any(|(k, _)| k == n))
        .unwrap_or(base);
    let body = format!(
        "wisp: 1\n# A repo the hub's agents work in: the hub clones it with the grid's GitHub App or its GH_TOKEN.\nprojects:\n  {name}:\n    repo: {repo}\n"
    );
    (name.clone(), Some((dir.join("projects").join(format!("{name}.wisp.yml")), body)))
}

/// Every project the folder's formulas declare, with its `repo`.
fn projects_in(dir: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    yml_files(dir, 0, &mut files);
    let mut out = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let docs = wisp_resources_core::formula::documents(&text, wisp_resources_core::formula::Format::Yaml).unwrap_or_default();
        for d in docs {
            for (name, v) in d.get("projects").and_then(Value::as_object).into_iter().flatten() {
                out.push((name.clone(), v.get("repo").and_then(Value::as_str).unwrap_or_default().to_owned()));
            }
        }
    }
    out
}

fn yml_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() && depth < 3 {
            yml_files(&path, depth + 1, out);
        } else if path.extension().is_some_and(|x| x == "yml" || x == "yaml") && path.file_name().is_some_and(|n| n != FILE) {
            out.push(path);
        }
    }
}

/// The preset's file in the hub folder. One that's there and different is replaced when asked (a terminal) or with
/// `--yes`; without either, kept (false).
fn write(root: &Path, file: &Path, text: &str, interactive: bool, yes: bool) -> Result<bool> {
    let had = std::fs::read_to_string(file).ok();
    if had.as_deref().is_some_and(|h| h != text) {
        let replace = yes || (interactive && ask::yes(&format!("{} is there already. Replace it?", shown(root, file)), false)?);
        if !replace {
            eprintln!("  nothing changed: {} is as it was (--dry-run prints the new one, --yes replaces it)", shown(root, file));
            return Ok(false);
        }
    }
    put(file, text)?;
    eprintln!("{} {}", paint(&crate::cli::style(), GREEN, "+"), shown(root, file));
    Ok(true)
}

fn put(file: &Path, text: &str) -> Result<()> {
    if let Some(p) = file.parent() {
        std::fs::create_dir_all(p).map_err(|e| CliError::said(format!("{}: {e}", p.display())))?;
    }
    std::fs::write(file, text).map_err(|e| CliError::said(format!("{}: {e}", file.display())))
}

/// What the hub still needs to run the preset: its agents signed in there (`wisp team login`), and GitHub.
async fn signed_in(hub: &Client, p: &Preset, values: &BTreeMap<String, String>, team: &str) {
    let st = crate::cli::style();
    let agents = hub.cmd("runtime.agents", json!({})).await.unwrap_or(Value::Null);
    let out = |id: &str| {
        agents
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| a.get("id").and_then(Value::as_str) == Some(id))
            .and_then(|a| a.get("signedIn")?.as_bool())
    };
    let mut ids: Vec<&String> = p.agent_needs().filter_map(|q| values.get(q)).collect();
    ids.dedup();
    for id in ids {
        if out(id) == Some(false) {
            eprintln!(
                "\n{} the hub isn't signed in to {id}: {}",
                paint(&st, YELLOW, "!"),
                paint(&st, BOLD, &format!("wisp team login {team} {id}"))
            );
        }
    }
    if p.needs_gh() {
        eprintln!(
            "\n{} {}",
            paint(&st, CYAN, "◆"),
            paint(
                &st,
                DIM,
                &format!("The hub reads GitHub with the grid's App (wisp team github {team} connect, once) or a GH_TOKEN secret.")
            )
        );
    }
}

/// A path as the repo says it (`wisp-hub/issue-to-pr.wisp.yml`).
fn shown(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wisp-create-hub-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The repo the folder already names (by any spelling of it) is the project; another repo gets a project of its own,
    /// named so it takes no other's name.
    #[test]
    fn the_hub_project_is_the_one_naming_this_repo_else_a_new_one() {
        let d = scratch("projects");
        put(&d.join("projects/app.wisp.yml"), "wisp: 1\nprojects:\n  app:\n    repo: https://github.com/acme/app.git\n").unwrap();
        assert_eq!(project_on_hub(&d, "acme/app"), ("app".to_owned(), None));
        let (name, file) = project_on_hub(&d, "acme/web");
        assert_eq!(name, "web");
        let (path, body) = file.unwrap();
        assert!(path.ends_with("projects/web.wisp.yml") && body.contains("  web:\n    repo: acme/web\n"), "{body}");
        put(&d.join("projects/other.wisp.yml"), "wisp: 1\nprojects:\n  web:\n    repo: someone/web\n").unwrap();
        assert_eq!(project_on_hub(&d, "acme/web").0, "web-2", "a name another repo has is never taken");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The team's folder is found by its `grid.yml`, wherever in the repo it is; none: `wisp-hub/`, or beside another
    /// team's.
    #[tokio::test]
    async fn the_hub_folder_is_the_teams_else_a_new_one() {
        let d = scratch("place");
        put(&d.join("ops/hub/grid.yml"), "grid: https://grid.example.com\nteam: acme\nhub: https://acme.grid.example.com\n").unwrap();
        let (dir, t, new) = place(0, &d, "acme", Some("https://grid.example.com")).await.unwrap();
        assert_eq!((dir, t.hub.as_str(), new), (d.join("ops/hub"), "https://acme.grid.example.com", false));
        let (dir, t, new) = place(0, &d, "beta", Some("https://grid.example.com")).await.unwrap();
        assert_eq!((dir, t.hub.as_str(), new), (d.join("wisp-hub"), "https://beta.grid.example.com", true));
        put(&d.join("wisp-hub/grid.yml"), "team: beta\n").unwrap();
        assert_eq!(place(0, &d, "gamma", Some("https://grid.example.com")).await.unwrap().0, d.join("wisp-hub-gamma"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
