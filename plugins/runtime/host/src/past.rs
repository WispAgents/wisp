//! `runtime.pastSessions` (ADR-0255): what other agents did on this computer, each session with the project it's in.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use wisp_runtime_api::commands::PastSession;
use wisp_runtime_api::harness::sessions::{HarnessSessions, OutsideSession};
use wisp_runtime_api::model::Session;

/// How a prompt wisp wrote starts: a run whose task is gone, or another wisp's.
const BRIEF: &str = "# You are running inside wisp";

/// Every session a harness keeps; one that can't say them all at once is asked folder by folder.
pub async fn all_of(h: &dyn HarnessSessions) -> Vec<OutsideSession> {
    if let Some(all) = h.all().await {
        return all;
    }
    let mut out = Vec::new();
    for f in h.folders().await.unwrap_or_default() {
        out.extend(h.list(&f).await);
    }
    out
}

/// The sessions to show, newest first: each once, with the task it already is, without the ones wisp ran.
pub async fn listed(found: Vec<OutsideSession>, known: &[Session], home: &Path) -> Vec<PastSession> {
    let mut brought: HashMap<&str, &str> = HashMap::new();
    let mut own: HashSet<&str> = HashSet::new();
    for s in known {
        match s.ext.get("wisp.adopted").and_then(|v| v.get("session")).and_then(serde_json::Value::as_str) {
            Some(id) => drop(brought.insert(id, s.id.as_str())),
            None => own.extend(s.resume_id.as_deref()),
        }
    }
    let mut roots: HashMap<String, Option<String>> = HashMap::new();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for s in found {
        if own.contains(s.id.as_str())
            || s.cwd.is_empty()
            || s.title.starts_with(BRIEF)
            || Path::new(&s.cwd).starts_with(home)
            || !seen.insert((s.harness.clone(), s.id.clone()))
        {
            continue;
        }
        if !roots.contains_key(&s.cwd) {
            let root = root_of(Path::new(&s.cwd)).await;
            roots.insert(s.cwd.clone(), root);
        }
        let root = roots.get(&s.cwd).cloned().flatten();
        out.push(PastSession {
            gone: root.is_none(),
            root: root.unwrap_or_else(|| s.cwd.clone()),
            task: brought.get(s.id.as_str()).map(|t| (*t).to_owned()),
            session: s,
        });
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.session.updated_at));
    out
}

/// The main folder of the repo `cwd` is in (a worktree's is its repo's), else `cwd`; None when it isn't there.
async fn root_of(cwd: &Path) -> Option<String> {
    if !tokio::fs::metadata(cwd).await.is_ok_and(|m| m.is_dir()) {
        return None;
    }
    for dir in cwd.ancestors() {
        let git = dir.join(".git");
        let Ok(m) = tokio::fs::metadata(&git).await else { continue };
        let main = if m.is_dir() { None } else { main_of(&tokio::fs::read_to_string(&git).await.unwrap_or_default()) };
        return Some(main.unwrap_or_else(|| dir.to_owned()).display().to_string());
    }
    Some(cwd.display().to_string())
}

/// The repo a worktree's `.git` file points into (`gitdir: /repo/.git/worktrees/x`). None for a submodule's.
fn main_of(git: &str) -> Option<PathBuf> {
    let at = Path::new(git.trim().strip_prefix("gitdir:")?.trim());
    let dot = at.parent().filter(|p| p.ends_with("worktrees"))?.parent()?;
    dot.ends_with(".git").then(|| dot.parent().map(Path::to_owned))?
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn one(id: &str, cwd: &Path, at: i64) -> OutsideSession {
        OutsideSession {
            harness: "claude".into(),
            id: id.into(),
            cwd: cwd.display().to_string(),
            updated_at: at,
            ..OutsideSession::default()
        }
    }

    #[tokio::test]
    async fn each_session_is_listed_once_in_its_project_without_wisps_own() {
        let t = std::env::temp_dir().join(format!("wisp-past-{}", wisp_kernel::ids::uuid7()));
        let (repo, tree, home) = (t.join("app"), t.join("app-fix"), t.join("wisp"));
        for d in [repo.join(".git/worktrees/fix"), repo.join("web"), tree.clone(), home.join("scratch")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", repo.join(".git/worktrees/fix").display())).unwrap();
        let adopted = serde_json::json!({ "session": "in" });
        let known = [
            Session { id: "t1".into(), resume_id: Some("ran".into()), ..Session::default() },
            Session {
                id: "t2".into(),
                resume_id: Some("in".into()),
                ext: [("wisp.adopted".to_owned(), adopted)].into_iter().collect(),
                ..Session::default()
            },
        ];
        let found = vec![
            one("sub", &repo.join("web"), 1),
            one("tree", &tree, 3),
            one("in", &repo, 2),
            one("in", &repo, 2),
            one("ran", &repo, 9),
            one("scratch", &home.join("scratch"), 9),
            OutsideSession { title: BRIEF.into(), ..one("brief", &repo, 9) },
            one("lost", &t.join("deleted"), 0),
        ];
        let got = listed(found, &known, &home).await;
        let ids: Vec<&str> = got.iter().map(|p| p.session.id.as_str()).collect();
        assert_eq!(ids, ["tree", "in", "sub", "lost"], "newest first");
        assert!(got[..3].iter().all(|p| Path::new(&p.root) == repo && !p.gone), "{got:?}");
        assert_eq!((got[1].task.as_deref(), got[3].gone), (Some("t2"), true));
        let _ = std::fs::remove_dir_all(&t);
    }
}
