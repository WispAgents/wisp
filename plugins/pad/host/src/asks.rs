//! What an agent is asked about lines: one short run that reads the project and changes nothing.

use serde_json::Value;
use wisp_kernel::{Call, Ctx, Result, WireError};
use wisp_pad_api::{Answer, AskArgs, Goes, Line, Pick, Question, SortArgs, Sorted};
use wisp_pad_core::ask::{self, Known};
use wisp_pad_core::{stand, words};
use wisp_runtime_api::commands::{List, ListArgs, Quick, QuickArgs, QuickResult, RunPick};
use wisp_store::Store;

use crate::{among, hear, tool};

/// An agent that reads a big project before it answers.
const TIMEOUT_MS: u64 = 240_000;
/// The tasks and lines a pasted one is held against: the newest.
const TASKS: usize = 40;
const LINES: usize = 100;

pub async fn quick(
    ctx: &Ctx,
    call: &Call,
    cwd: String,
    prompt: String,
    json: bool,
    pick: Pick,
    run_id: Option<String>,
) -> Result<QuickResult> {
    let pick = pick.agent.is_some().then_some(RunPick { agent: pick.agent, model: pick.model, effort: pick.effort });
    // no project: nowhere in particular, so there's nothing there to read
    let cwd = if cwd.is_empty() { std::env::temp_dir().to_string_lossy().into_owned() } else { cwd };
    ctx.run::<Quick>(call, QuickArgs { prompt, cwd, pick, timeout_ms: Some(TIMEOUT_MS), json, run_id }).await
}

pub async fn ask(ctx: &Ctx, call: &Call, st: &Store, mut a: AskArgs) -> Result<Answer> {
    if let Some(id) = &a.note {
        a.text = hear::along(st, id).await?;
    }
    if a.text.trim().is_empty() {
        return Err(WireError::invalid("There are no words there to ask about."));
    }
    let prompt = ask::question(a.what, &a.text, a.q.as_deref().unwrap_or_default());
    let json = matches!(a.what, Question::Split | Question::Clear);
    let r = quick(ctx, call, a.project, prompt, json, a.pick, a.run_id).await?;
    match a.what {
        Question::Split => match ask::parts(r.json.as_ref()) {
            parts if parts.is_empty() => {
                Err(WireError::conflict("The agent didn't answer with parts. Try again, or say more in the line."))
            }
            parts => Ok(Answer { parts, ..Answer::default() }),
        },
        Question::Clear => ask::clearer(r.json.as_ref())
            .map(|text| Answer { text, ..Answer::default() })
            .ok_or_else(|| WireError::conflict("The agent didn't answer with new words. Try again.")),
        _ => Ok(Answer { text: r.text.trim().to_owned(), ..Answer::default() }),
    }
}

/// The project's tasks, the newest first.
async fn known(ctx: &Ctx, call: &Call, project: &str) -> Result<Vec<Known>> {
    let mut all: Vec<Value> = ctx
        .run::<List>(call, ListArgs { archived: None, limit: None })
        .await?
        .iter()
        .filter_map(|t| serde_json::to_value(t).ok())
        .filter(|t| tool::folder(t) == project && t.get("parentId").is_none_or(Value::is_null))
        .collect();
    all.sort_by_key(|t| -t.get("updatedAt").and_then(Value::as_i64).unwrap_or(0));
    let word = |t: &Value, k: &str| t.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    Ok(all.iter().take(TASKS).map(|t| Known { id: word(t, "id"), title: word(t, "title"), merged: stand::merged(t) }).collect())
}

pub async fn sort(ctx: &Ctx, call: &Call, st: &Store, a: SortArgs) -> Result<Vec<Sorted>> {
    let (lines, at) = among(st, &a.ids).await?;
    let project = lines.first().map(|l| l.project.clone()).unwrap_or_default();
    let new: Vec<&Line> = at.iter().map(|i| &lines[*i]).filter(|l| l.done.is_none() && l.task.is_none()).collect();
    let new: Vec<&Line> = new.into_iter().filter(|l| matches!(words::kind(l), words::Kind::Do | words::Kind::Note)).collect();
    if new.is_empty() {
        return Ok(Vec::new());
    }
    let old: Vec<&Line> = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| !at.contains(i) && l.from.is_none() && words::kind(l) == words::Kind::Do)
        .map(|x| x.1)
        .rev()
        .take(LINES)
        .collect();
    // the very same words need no agent to be told apart
    let same = |l: &Line| old.iter().find(|o| words::title(&o.text).eq_ignore_ascii_case(&words::title(&l.text)));
    let tasks = known(ctx, call, &project).await?;
    let r = quick(ctx, call, project, ask::sorting(&new, &old, &tasks), true, a.pick, a.run_id).await?;
    if r.json.is_none() {
        return Err(WireError::conflict("The agent didn't say where they go. They're on your Pad as you pasted them."));
    }
    let mut out = ask::sorted(r.json.as_ref(), &new, &old, &tasks);
    for (s, l) in out.iter_mut().zip(&new) {
        if let Some(o) = same(l) {
            *s = Sorted { id: s.id.clone(), goes: Goes::Same, line: Some(o.id.clone()), name: words::title(&o.text), ..Sorted::default() };
        }
    }
    Ok(out)
}
