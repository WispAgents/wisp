//! Lines as tasks: started, sent on, and finished by their pull request.

use wisp_kernel::{Call, Ctx, Result, WireError};
use wisp_pad_api::{By, Done, Line, Ran, RunArgs, SendArgs};
use wisp_pad_core::{ask, outline, words};
use wisp_runtime_api::commands::{Create, FollowUp, FollowUpArgs, StartArgs};
use wisp_runtime_api::model::{Attachment, Mode};
use wisp_ship_api::PrRef;
use wisp_store::{Query, Store};

use crate::{among, db, hear, now, store};

fn files(l: &Line) -> Vec<Attachment> {
    l.files.iter().map(|f| Attachment { id: f.id.clone(), name: f.name.clone(), mime: f.mime.clone(), size: f.size, path: None }).collect()
}

fn runs(l: &Line) -> bool {
    l.task.is_none() && l.done.is_none() && l.from.is_none() && words::kind(l) == words::Kind::Do
}

/// A note that was heard, itself: a thing to do only when you ask for that.
fn whole(l: &Line) -> bool {
    l.heard.is_some() && l.task.is_none() && l.done.is_none()
}

/// Gives these lines this task, if none of them has one yet.
async fn claim(st: &Store, ids: Vec<String>, task: String) -> Result<bool> {
    st.write(move |w| {
        let mut mine = Vec::new();
        for id in &ids {
            match store::get(w, id)? {
                Some(l) if runs(&l) || whole(&l) => mine.push(l),
                _ => return Ok(false),
            }
        }
        for mut l in mine {
            l.task = Some(task.clone());
            store::put(w, &l)?;
        }
        Ok(true)
    })
    .await
    .map_err(|e| db(&e))
}

/// One task for these lines.
async fn one(ctx: &Ctx, call: &Call, st: &Store, lines: &[Line], at: &[usize], a: &RunArgs) -> Result<Vec<Ran>> {
    let prompt = match at {
        [i] if a.whole => format!("{}\n\nDo what is to do from it.", hear::along(st, &lines[*i].id).await?),
        [i] => ask::prompt(lines, *i),
        _ => ask::together(lines, at),
    };
    let task = wisp_kernel::ids::uuid7().replace('-', "");
    let ids: Vec<String> = at.iter().map(|i| lines[*i].id.clone()).collect();
    if !claim(st, ids.clone(), task.clone()).await? {
        return Ok(Vec::new());
    }
    let project = lines[at[0]].project.clone();
    let mode = a.pick.mode.as_deref().and_then(|m| serde_json::from_value::<Mode>(m.into()).ok());
    let args = StartArgs {
        id: Some(task.as_str().into()),
        prompt,
        agent: a.pick.agent.clone(),
        model: a.pick.model.clone(),
        effort: a.pick.effort.clone(),
        mode,
        cwd: Some(project).filter(|p| !p.is_empty()),
        attachments: at.iter().flat_map(|i| files(&lines[*i])).collect(),
        ..StartArgs::default()
    };
    if let Err(e) = ctx.run::<Create>(call, args).await {
        // it didn't start: the lines are as they were
        let_go(st, task).await?;
        return Err(e);
    }
    Ok(ids.into_iter().map(|line| Ran { line, task: task.clone() }).collect())
}

pub async fn start(ctx: &Ctx, call: &Call, st: &Store, a: RunArgs) -> Result<Vec<Ran>> {
    let (lines, at) = among(st, &a.ids).await?;
    // a line that was broken into parts runs as its parts
    let mut todo: Vec<usize> = if a.whole {
        at.into_iter().filter(|i| whole(&lines[*i])).collect()
    } else {
        at.iter().flat_map(|i| outline::leaves(&lines, *i)).filter(|i| runs(&lines[*i])).collect()
    };
    todo.sort_unstable();
    todo.dedup();
    if todo.is_empty() {
        return Err(WireError::invalid("There's nothing to run there: it runs already, it's done, or it's only a note."));
    }
    if a.together && !a.whole {
        return one(ctx, call, st, &lines, &todo, &a).await;
    }
    let mut out = Vec::new();
    for i in todo {
        match one(ctx, call, st, &lines, &[i], &a).await {
            Ok(r) => out.extend(r),
            // the ones before it did start: they're told, and this one still says it's to do
            Err(e) if out.is_empty() => return Err(e),
            Err(e) => {
                tracing::warn!(error = %e.message, line = %lines[i].id, "pad: a line didn't start");
                break;
            }
        }
    }
    Ok(out)
}

pub async fn send(ctx: &Ctx, call: &Call, st: &Store, a: SendArgs) -> Result<Ran> {
    let (lines, at) = among(st, std::slice::from_ref(&a.id)).await?;
    if let Some(l) = at.first().map(|i| &lines[*i]).filter(|l| l.heard.is_some()) {
        // it goes along as something to know: the note stays as it is, and can go to another task too
        let text = hear::along(st, &l.id).await?;
        ctx.run::<FollowUp>(call, FollowUpArgs { id: a.to.as_str().into(), text, queue: Some(true), ..FollowUpArgs::default() }).await?;
        return Ok(Ran { line: a.id, task: a.to });
    }
    let Some(i) = at.first().copied().filter(|i| runs(&lines[*i])) else {
        return Err(WireError::invalid("That line runs already, or it's done."));
    };
    if !claim(st, vec![a.id.clone()], a.to.clone()).await? {
        return Err(WireError::conflict("That line runs already."));
    }
    let args = FollowUpArgs {
        id: a.to.as_str().into(),
        text: ask::prompt(&lines, i),
        attachments: files(&lines[i]),
        // it's a thought beside the work: what the agent is doing goes on
        queue: Some(true),
        ..FollowUpArgs::default()
    };
    if let Err(e) = ctx.run::<FollowUp>(call, args).await {
        let id = a.id.clone();
        change(st, move |w| Ok(store::get(w, &id)?.into_iter().collect()), |l| l.task = None).await?;
        return Err(e);
    }
    Ok(Ran { line: a.id, task: a.to })
}

/// Changes the lines `which` finds, in one write.
async fn change(
    st: &Store,
    which: impl FnOnce(&wisp_store::Writer<'_>) -> wisp_store::Result<Vec<Line>> + Send + 'static,
    does: impl Fn(&mut Line) + Send + 'static,
) -> Result<()> {
    st.write(move |w| {
        for mut l in which(w)? {
            does(&mut l);
            store::put(w, &l)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| db(&e))
}

/// The task is gone: a line that wasn't done by then is to do again.
pub async fn let_go(st: &Store, task: String) -> Result<()> {
    change(st, move |w| store::in_write(w, &Query::new().eq("task_id", task.as_str())), |l| l.task = None).await
}

/// A pull request of the task was merged. One that's still open holds the line where it is.
pub async fn merged(ctx: &Ctx, st: &Store, task: &str, prs: &[PrRef]) -> Result<()> {
    let open = prs.iter().any(|p| p.state == "OPEN");
    let Some(pr) = prs.iter().find(|p| p.state == "MERGED").or(prs.first()).filter(|_| !open) else { return Ok(()) };
    let done = Done { by: By::Task, at: now(ctx), pr: i64::try_from(pr.number).ok() };
    let task = task.to_owned();
    change(
        st,
        move |w| store::in_write(w, &Query::new().eq("task_id", task.as_str())),
        move |l| {
            l.done.get_or_insert_with(|| done.clone());
        },
    )
    .await
}
