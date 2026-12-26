//! What the extension calls once paired (ADR-0191 §4): the composer's one read, Start, and the card that follows the
//! task. Each runs as the plugin (`ctx.root_call()`), so a browser's own set never needs `runtime:*`.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use wisp_browser_api::{Compose, DefaultPick, HarnessChoice, ModelChoice, ProjectChoice, StartArgs, Started, TaskCard};
use wisp_browser_core::{self as core, ProjectRepos};
use wisp_kernel::{Ctx, Result, WireError};
use wisp_resources_api::RESOURCE_KIND;
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::model::{Mode, SessionState};

use crate::{State, lock, store};

/// A card's wait for a change answers after this at most.
const WAIT: Duration = Duration::from_secs(25);

/// A project with what the page match and the card read: its GitHub remotes and its real path (a worktree's root is
/// the resolved folder: `/private/tmp/…` for `/tmp/…` on macOS).
struct Known {
    project: ProjectChoice,
    repos: Vec<String>,
    real: String,
}

/// The projects, in your order (`runtime.projectOrder`, then by name).
async fn projects(ctx: &Ctx) -> Vec<Known> {
    let kinds = ctx.contributions(&RESOURCE_KIND);
    let Some(kind) = kinds.iter().find(|k| k.info().kind == "project") else {
        return Vec::new();
    };
    let mut list: Vec<ProjectChoice> = kind
        .read(&ctx.root_call())
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let path = r.spec.get("path").and_then(Value::as_str)?.to_owned();
            let color = r.spec.get("color").and_then(Value::as_str).unwrap_or_default().to_owned();
            Some(ProjectChoice { name: r.name, path, color })
        })
        .collect();
    let order: Vec<String> = ctx.setting("runtime.projectOrder").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    list.sort_by_key(|p| (order.iter().position(|n| n == &p.name).unwrap_or(usize::MAX), p.name.to_lowercase()));
    let mut out = Vec::with_capacity(list.len());
    for p in list {
        // a checkout's own config; a worktree's `.git` is a file, and its main checkout is a project of its own
        let cfg = tokio::fs::read_to_string(std::path::Path::new(&p.path).join(".git").join("config")).await.unwrap_or_default();
        let repos = core::remote_repos(&cfg);
        let real = wisp_proc::canonical(&p.path).await.map_or_else(|_| p.path.clone(), |r| r.display().to_string());
        out.push(Known { project: p, repos, real });
    }
    out
}

fn harness_of(a: rt::AgentStatus) -> HarnessChoice {
    HarnessChoice {
        id: a.id,
        name: a.name,
        models: a.models.into_iter().map(|m| ModelChoice { id: m.id, label: m.label }).collect(),
        efforts: a.efforts,
        signed_in: a.signed_in != Some(false),
    }
}

/// New task's own pick (`runtime.launch`): its harness, that harness's model, thinking level and mode.
fn default_pick(launch: Option<&Value>, harnesses: &[HarnessChoice]) -> DefaultPick {
    let s = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or_default().to_owned();
    let kept = s(launch.and_then(|l| l.get("agent")));
    let agent = if harnesses.iter().any(|h| h.id == kept) {
        kept
    } else {
        harnesses.iter().find(|h| h.signed_in).or(harnesses.first()).map(|h| h.id.clone()).unwrap_or_default()
    };
    let of = |field: &str| s(launch.and_then(|l| l.get(field)).and_then(|m| m.get(&agent)));
    let mode = of("modes");
    DefaultPick {
        model: of("models"),
        effort: of("efforts"),
        mode: if ["plan", "edits", "auto"].contains(&mode.as_str()) { mode } else { "auto".into() },
        agent,
    }
}

pub(crate) async fn compose(ctx: Ctx, st: Arc<State>, url: String) -> Result<Compose> {
    let all = projects(&ctx).await;
    let sites = store::sites(&st.store()?).await.unwrap_or_default();
    let repos: Vec<ProjectRepos> = all.iter().map(|k| ProjectRepos { path: k.project.path.clone(), repos: k.repos.clone() }).collect();
    let matched = core::match_project(&url, &repos, &sites);
    let agents = ctx.run::<rt::Agents>(&ctx.root_call(), rt::AgentsArgs::default()).await.unwrap_or_default();
    let harnesses: Vec<HarnessChoice> = agents.into_iter().filter(|a| a.available).map(harness_of).collect();
    let pick = default_pick(ctx.setting("runtime.launch").as_ref(), &harnesses);
    let theme = ctx.setting("settings.theme").and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    Ok(Compose { projects: all.into_iter().map(|k| k.project).collect(), matched, harnesses, pick, theme })
}

/// `call`: who asked. A paired browser's set has no `runtime:create`, so its task is made as wisp's own (its project,
/// checked above); anyone else (an agent's MCP, wisp's UI) makes it as themselves, so runtime's own limits hold: an
/// agent's task at its mode or lower (ADR-0115), never Full auto from a Plan task.
pub(crate) async fn start(ctx: Ctx, st: Arc<State>, call: &wisp_kernel::Call, pair: Option<String>, a: StartArgs) -> Result<Started> {
    if !core::can_start(&a) {
        return Err(WireError::invalid("Say what to do, or pick something on the page."));
    }
    // only one of your projects (or no folder): a browser never names an arbitrary folder
    let cwd = a.cwd.clone().filter(|c| !c.trim().is_empty());
    if let Some(c) = &cwd
        && !projects(&ctx).await.iter().any(|k| &k.project.path == c)
    {
        return Err(WireError::invalid("That folder isn't one of your projects in wisp."));
    }
    let mode = match a.mode.as_deref().filter(|m| !m.is_empty()) {
        Some(m) => {
            Some(serde_json::from_value::<Mode>(json!(m)).map_err(|_| WireError::invalid(format!("No mode {m}: plan, edits or auto.")))?)
        }
        None => None,
    };
    let opt = |s: &Option<String>| s.clone().filter(|v| !v.trim().is_empty());
    let set = ctx.setting(rt::WORKTREE_SETTING);
    let worktree = cwd.as_ref().map(|_| rt::worktree_by_default(set.as_ref(), mode == Some(Mode::Plan)));
    let args = rt::StartArgs {
        prompt: core::prompt(&a),
        title: Some(core::title(&a)),
        cwd: cwd.clone(),
        agent: opt(&a.agent),
        model: opt(&a.model),
        effort: opt(&a.effort),
        mode,
        worktree,
        attachments: a
            .attachments
            .iter()
            .take(core::MAX_PICKS)
            .map(|x| wisp_runtime_api::model::Attachment {
                id: x.id.clone(),
                name: x.name.clone(),
                mime: x.mime.clone(),
                size: x.size,
                path: None,
            })
            .collect(),
        // which page and browser it came from: a browser's own task only (runtime refuses an agent's task an ext)
        ext: pair
            .as_ref()
            .map(|p| (wisp_browser_api::PLUGIN_ID.to_owned(), json!({ "url": core::clean_url(&a.url), "pair": p })))
            .into_iter()
            .collect(),
        ..rt::StartArgs::default()
    };
    let made =
        if pair.is_some() { ctx.run::<rt::Create>(&ctx.root_call(), args).await? } else { ctx.run::<rt::Create>(call, args).await? };
    let id = made.id.as_str().to_owned();
    lock(&st.started).insert(id.clone());
    if let (Some(site), Some(c)) = (core::site_of(&a.url), &cwd) {
        let _ = store::remember(&st.store()?, &site, c, st.now()).await;
    }
    Ok(Started { path: format!("/task/{id}"), id })
}

/// A path the card shows: inside the task's folder, from there (`index.html`, not the worktree's whole path).
fn from_folder(words: &str, cwd: &str) -> String {
    if cwd.is_empty() {
        return words.to_owned();
    }
    let mut out = words.to_owned();
    for base in [format!("/private{cwd}/"), format!("{cwd}/")] {
        out = out.replace(&base, "");
    }
    out
}

fn card_of(s: &wisp_runtime_api::model::Session, doing: Option<&String>, projects: &[Known]) -> TaskCard {
    let state = match s.state {
        SessionState::Running if s.updated_at == s.created_at => "starting",
        SessionState::Running => "working",
        SessionState::Waiting => "asks",
        SessionState::Review | SessionState::Done => "done",
        SessionState::Error => "failed",
    };
    let doing = match state {
        "asks" => "Waiting for your answer in wisp".to_owned(),
        "done" => "Done: open it in wisp to see what changed".to_owned(),
        "failed" => "It stopped with an error".to_owned(),
        _ => doing.map_or_else(|| "Starting…".to_owned(), |d| from_folder(d, &s.cwd)),
    };
    let root = s.ext_of("wisp.worktrees").get("root").and_then(Value::as_str).unwrap_or_default();
    let project = projects
        .iter()
        .find(|k| [k.project.path.as_str(), k.real.as_str()].iter().any(|p| *p == s.cwd || *p == root))
        .map(|k| k.project.name.clone())
        .unwrap_or_default();
    let key = format!("{state}|{}|{doing}", s.title);
    TaskCard { id: s.id.as_str().to_owned(), title: s.title.clone(), state: state.into(), doing, agent: s.agent.clone(), project, key }
}

pub(crate) async fn task(ctx: Ctx, st: Arc<State>, id: String, after: Option<String>) -> Result<TaskCard> {
    if !lock(&st.started).contains(&id) {
        return Err(WireError::not_found("No task started from this browser by that id."));
    }
    let all = projects(&ctx).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let notified = st.task_changed.notified();
        let s = ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: id.as_str().into() }).await?;
        let doing = lock(&st.doing).get(&id).cloned();
        let card = card_of(&s, doing.as_ref(), &all);
        if after.as_deref() != Some(card.key.as_str()) || tokio::time::Instant::now() >= deadline {
            return Ok(card);
        }
        let _ = tokio::time::timeout_at(deadline, notified).await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn h(id: &str, signed_in: bool) -> HarnessChoice {
        HarnessChoice { id: id.into(), name: id.into(), signed_in, ..HarnessChoice::default() }
    }

    #[test]
    fn a_card_names_files_from_the_tasks_folder() {
        let cwd = "/tmp/w/home/worktrees/acme-1";
        assert_eq!(from_folder("Editing /private/tmp/w/home/worktrees/acme-1/src/index.html", cwd), "Editing src/index.html");
        assert_eq!(from_folder("Read /tmp/w/home/worktrees/acme-1/a.ts", cwd), "Read a.ts");
        assert_eq!(from_folder("Read /etc/hosts", cwd), "Read /etc/hosts");
        assert_eq!(from_folder("Read /x/a.ts", ""), "Read /x/a.ts");
    }

    #[test]
    fn the_composer_starts_on_new_tasks_own_pick() {
        let hs = vec![h("claude", true), h("codex", true)];
        let launch =
            json!({ "agent": "codex", "models": { "codex": "gpt-5" }, "efforts": { "codex": "high" }, "modes": { "codex": "edits" } });
        assert_eq!(
            default_pick(Some(&launch), &hs),
            DefaultPick { agent: "codex".into(), model: "gpt-5".into(), effort: "high".into(), mode: "edits".into() }
        );
        // a kept harness that's gone: the first signed-in one, on Full auto
        let gone = json!({ "agent": "cursor", "modes": { "claude": "nonsense" } });
        assert_eq!(default_pick(Some(&gone), &[h("codex", false), h("claude", true)]).agent, "claude");
        assert_eq!(default_pick(Some(&gone), &[h("claude", true)]).mode, "auto");
        assert_eq!(default_pick(None, &[]), DefaultPick { mode: "auto".into(), ..DefaultPick::default() });
    }
}
