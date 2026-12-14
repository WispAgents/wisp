//! `history.blame`: which task made a line, a file, a folder, a commit or range, a PR; or a task's
//! commits, PR, files and how much of what it wrote is still there.

use std::path::Path;

use serde_json::{Value, json};
use wisp_history_api::{BlameArgs, BlameSource};
use wisp_history_core::repo::{is_pr, pr_number, remote_slug};
use wisp_history_core::{Doc, find, shares, still_there, tasks_of_commit};
use wisp_kernel::{Call, Ctx, Result};
use wisp_runtime_api::commands as r;

/// A task this computer ran that isn't saved in the repo's `.wisp/`: known from its local session, not a file.
fn is_local(d: &Doc) -> bool {
    d.doc.get("local").and_then(Value::as_bool).unwrap_or(false)
}

#[allow(clippy::needless_pass_by_value)] // built in place at each call
fn card(all: &[Doc], id: &str, what: Value) -> Value {
    let t = find(all, id);
    let file = t.filter(|t| !is_local(t)).map(|t| t.path.clone());
    json!({ "task": t.map_or(id, Doc::id), "title": t.map(Doc::title), "prompt": t.and_then(|t| t.doc.pointer("/spec/prompt")).and_then(Value::as_str), "agent": t.and_then(|t| t.doc.pointer("/spec/agent")).and_then(Value::as_str), "pr": t.and_then(Doc::pr), "file": file, "tracked": t.is_some_and(|t| !is_local(t)), "local": t.is_some_and(is_local), "what": what })
}

/// The tasks this computer's wisp ran (`runtime.list`, archived ones too) that `.wisp/` doesn't hold, as untracked
/// docs: blame names them with no file saved and no trailer written. A task's PR is kept only when it's of `origin`
/// (the repo blamed), so a squash's `(#7)` never names the task behind #7 of another repo. Refused: none.
async fn local_docs(ctx: &Ctx, call: &Call, origin: Option<&str>, saved: &[Doc]) -> Vec<Doc> {
    let list = match ctx.run::<r::List>(call, r::ListArgs::default()).await {
        Ok(l) => l,
        Err(err) => {
            tracing::debug!(error = %err.message, "history: blame without local tasks (runtime.list)");
            return Vec::new();
        }
    };
    list.into_iter()
        .filter(|s| !saved.iter().any(|d| d.id() == s.id.as_str()))
        .map(|s| {
            let pr = std::iter::once(s.fields.get("pr"))
                .chain(s.fields.get("prs").and_then(Value::as_array).into_iter().flatten().map(Some))
                .flatten()
                .filter_map(|p| p.get("url").and_then(Value::as_str))
                .find(|u| origin.is_some_and(|o| remote_slug(u).as_deref() == Some(o)));
            Doc {
                path: String::new(),
                doc: json!({ "id": s.id.as_str(), "title": s.title, "spec": { "agent": s.agent }, "pr": pr, "local": true }),
            }
        })
        .collect()
}

/// The repo's `origin`, as [`remote_slug`] writes it.
async fn origin_of(ctx: &Ctx, root: &Path) -> Option<String> {
    let p = super::proc(ctx).ok()?;
    let url = super::git::run(&p, "git", root, &["remote", "get-url", "origin"]).await?;
    remote_slug(&url)
}

/// What was asked of each local task the answer names (its file carries it for a saved one): `runtime.spec`, once
/// per task, into its cards and its lines' `why`.
async fn fill_prompts(ctx: &Ctx, call: &Call, out: &mut Value) {
    let mut ids: Vec<String> = out["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["local"] == true && c["prompt"].is_null())
        .filter_map(|c| c["task"].as_str().map(str::to_owned))
        .collect();
    ids.dedup();
    let mut asked = std::collections::HashMap::new();
    for id in ids {
        if let Ok(spec) = super::calls::spec(ctx, call, &id).await
            && !spec.prompt.is_empty()
        {
            asked.insert(id, spec.prompt);
        }
    }
    for c in out["tasks"].as_array_mut().into_iter().flatten() {
        if let Some(p) = c["task"].as_str().and_then(|t| asked.get(t)) {
            c["prompt"] = json!(p);
        }
    }
    for l in out.get_mut("byLine").and_then(Value::as_array_mut).into_iter().flatten() {
        if l["why"].is_null()
            && let Some(p) = l["task"].as_str().and_then(|t| asked.get(t))
        {
            l["why"] = json!(p);
        }
    }
}

async fn of_commit(b: &dyn BlameSource, root: &Path, all: &[Doc], sha: &str) -> Vec<String> {
    let msg = b.message(root.to_owned(), sha.to_owned()).await;
    tasks_of_commit(all, sha, &msg)
}

/// The tasks of each of `shas`, every message read in one go (perf audit r2 #2: a `git show` per commit took 1.2 s for
/// a file's blame, 2.7 s for a folder's): commit → its tasks.
async fn of_commits(b: &dyn BlameSource, root: &Path, all: &[Doc], shas: &[String]) -> std::collections::HashMap<String, Vec<String>> {
    let mut want: Vec<String> = shas.to_vec();
    want.sort_unstable();
    want.dedup();
    let msgs: std::collections::HashMap<String, String> = b.messages(root.to_owned(), want.clone()).await.into_iter().collect();
    want.into_iter()
        .map(|sha| {
            let ids = tasks_of_commit(all, &sha, msgs.get(&sha).map_or("", String::as_str));
            (sha, ids)
        })
        .collect()
}

/// A task's commits (its trailer's, and the ones its file lists), and how much of what they added the
/// current tree still has from them.
async fn task_answer(b: &dyn BlameSource, root: &Path, all: &[Doc], d: &Doc) -> Value {
    let mut commits =
        b.grep(root.to_owned(), format!("{} {}", wisp_history_core::repo::TRAILER, wisp_history_core::repo::short(d.id()))).await;
    for c in d.commits() {
        if !commits.iter().any(|x| x == c) {
            commits.push(c.to_owned());
        }
    }
    // the commits its PR landed as (a squash's `(#N)`, a merge's `#N from`): no trailer survives a squash
    if let Some(n) = d.pr().and_then(|p| p.trim_end_matches('/').rsplit_once("/pull/")).and_then(|(_, n)| n.parse::<u64>().ok()) {
        let mut found = b.grep(root.to_owned(), format!("(#{n})")).await;
        found.extend(b.grep(root.to_owned(), format!("Merge pull request #{n} ")).await);
        found.sort_unstable();
        found.dedup();
        for (sha, msg) in b.messages(root.to_owned(), found).await {
            if pr_number(&msg) == Some(n) && !commits.contains(&sha) {
                commits.push(sha);
            }
        }
    }
    let (mut added, mut files) = (0u32, Vec::<String>::new());
    for c in &commits {
        for (f, n) in b.added(root.to_owned(), c.clone()).await {
            added += n;
            if !files.contains(&f) {
                files.push(f);
            }
        }
    }
    let mut surviving = 0u32;
    for f in &files {
        if tokio::fs::metadata(root.join(f)).await.is_ok() {
            surviving +=
                b.blame(root.to_owned(), f.clone(), None).await.iter().filter(|(s, _)| commits.contains(s)).map(|(_, n)| n).sum::<u32>();
        }
    }
    let listed: Vec<&str> = d.files();
    let files: Vec<String> = if files.is_empty() { listed.iter().map(|f| (*f).to_owned()).collect() } else { files };
    json!({ "target": d.id(), "kind": "task", "tasks": [card(all, d.id(), json!({ "commits": commits, "files": files, "added": added, "surviving": surviving, "stillThere": still_there(surviving, added) }))] })
}

/// Every line of a file (or of `range`) with the task that wrote it, for a why-gutter: `{n, text, task, title,
/// why}`, `task` null for a line written by hand. A source that can't list lines answers none.
async fn by_line(
    b: &dyn BlameSource,
    root: &Path,
    all: &[Doc],
    path: &str,
    range: Option<(u32, u32)>,
    of: &mut std::collections::HashMap<String, Vec<String>>,
) -> Vec<Value> {
    let lines = b.lines(root.to_owned(), path.to_owned()).await;
    let (from, to) = range.unwrap_or((1, u32::MAX));
    let mut out = Vec::new();
    for (i, (sha, text)) in lines.into_iter().enumerate() {
        let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
        if n < from || n > to {
            continue;
        }
        if !of.contains_key(&sha) {
            let ids = of_commit(b, root, all, &sha).await;
            of.insert(sha.clone(), ids);
        }
        let task = of.get(&sha).and_then(|ids| ids.first()).cloned();
        let doc = task.as_deref().and_then(|t| find(all, t));
        out.push(json!({
            "n": n,
            "text": text,
            "task": task,
            "title": doc.map(Doc::title),
            "why": doc.and_then(|t| t.doc.pointer("/spec/prompt")).and_then(Value::as_str),
            "commit": sha.get(..12).unwrap_or(&sha),
        }));
    }
    out
}

pub async fn answer(ctx: &Ctx, call: &Call, a: &BlameArgs) -> Result<Value> {
    let root = super::named_repo(&a.repo)?;
    let mut all = super::docs(&root).await;
    let origin = origin_of(ctx, &root).await;
    let local = local_docs(ctx, call, origin.as_deref(), &all).await;
    all.extend(local);
    let mut out = answer_with(ctx, root, a, &all).await?;
    fill_prompts(ctx, call, &mut out).await;
    Ok(out)
}

#[allow(clippy::many_single_char_names, clippy::too_many_lines)] // one answer per kind of target
async fn answer_with(ctx: &Ctx, root: std::path::PathBuf, a: &BlameArgs, all: &[Doc]) -> Result<Value> {
    let b = super::blame_for(ctx, &super::setting(&root, "blame", "git").await)?;
    let target = a.target.as_str();
    // a local task by its short id at least (12 digits): a shorter hex word is as likely a commit
    if let Some(d) = find(all, target).filter(|d| !is_local(d) || target.len() >= 12) {
        return Ok(task_answer(b.as_ref(), &root, all, d).await);
    }
    if target.starts_with('#') || target.contains("/pull/") {
        let n = target.trim_start_matches('#').trim_end_matches('/').rsplit('/').next().unwrap_or_default().parse::<u64>().ok();
        let hits: Vec<Value> = all
            .iter()
            .filter(|t| t.pr().is_some_and(|p| p == target || n.is_some_and(|n| is_pr(p, n))))
            .map(|t| card(all, t.id(), json!({})))
            .collect();
        return Ok(json!({ "target": target, "kind": "pr", "tasks": hits }));
    }
    if !b.knows(root.clone()).await {
        return Ok(
            json!({ "target": target, "kind": "unknown", "tasks": [], "note": format!("{} isn't under {}: blame needs it", a.repo, b.id()) }),
        );
    }
    let (path, range) = match target.rsplit_once(':') {
        Some((p, r)) if !r.is_empty() && r.chars().all(|c| c.is_ascii_digit() || c == '-') => {
            let (x, y) = r.split_once('-').unwrap_or((r, r));
            (p.to_owned(), Some((x.parse().unwrap_or(1), y.parse().unwrap_or(1))))
        }
        _ => (target.to_owned(), None),
    };
    let full = root.join(&path);
    if tokio::fs::metadata(&full).await.is_ok_and(|m| m.is_file()) {
        let lines = b.blame(root.clone(), path.clone(), range).await;
        let mut of = of_commits(b.as_ref(), &root, all, &lines.iter().map(|(sha, _)| sha.clone()).collect::<Vec<_>>()).await;
        let (total, hand, by) = shares(&lines, &|s| of.get(s).cloned().unwrap_or_default());
        let tasks: Vec<Value> = by
            .iter()
            .map(|(id, n)| card(all, id, json!({ "lines": n, "share": if total > 0 { f64::from(*n) / f64::from(total) } else { 0.0 } })))
            .collect();
        let mut out = json!({ "target": target, "kind": if range.is_some() { "lines" } else { "file" }, "lines": total, "byHand": hand, "tasks": tasks });
        if a.by_line {
            out["byLine"] = Value::Array(by_line(b.as_ref(), &root, all, &path, range, &mut of).await);
        }
        return Ok(out);
    }
    let is_dir = tokio::fs::metadata(&full).await.is_ok_and(|m| m.is_dir());
    let shas = if is_dir {
        b.commits(root.clone(), String::new(), path.clone()).await
    } else {
        b.commits(root.clone(), target.to_owned(), String::new()).await
    };
    let (mut tasks, mut seen, mut hand) = (Vec::new(), Vec::<String>::new(), 0);
    let mut of = of_commits(b.as_ref(), &root, all, &shas).await;
    for sha in &shas {
        let ids = of.remove(sha).unwrap_or_default();
        if ids.is_empty() {
            hand += 1;
        }
        for id in ids {
            if !seen.contains(&id) {
                seen.push(id.clone());
                tasks.push(card(all, &id, if is_dir { json!({}) } else { json!({ "commit": sha }) }));
            }
        }
    }
    Ok(
        json!({ "target": target, "kind": if is_dir { "folder" } else if shas.is_empty() { "unknown" } else { "commits" }, "commits": shas.len(), "byHand": hand, "tasks": tasks }),
    )
}
