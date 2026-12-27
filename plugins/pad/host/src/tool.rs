//! The agents' side of the Pad: `wisp_pad` reads the project's lines and suggests new ones. It never changes yours.

use std::fmt::Write as _;
use std::sync::Arc;

use serde_json::{Value, json};
use wisp_kernel::{Call, Ctx, Result, Setup, WireError};
use wisp_mcp_api::{Audience, TOOL_POINT, ToolContribution, ToolText};
use wisp_pad_api::{self as api, Line, Source, SuggestArgs};
use wisp_pad_core::{heard, outline, stand, words};
use wisp_runtime_api::commands::{Get, IdArgs, List, ListArgs};
use wisp_store::{Query, Store};

use crate::{db, now, store};

pub const TOOL: &str = "wisp_pad";

/// Suggestions that wait for you in one project, at most: past that they'd be noise.
const WAITING: usize = 20;
const SUGGESTION_MAX: usize = 500;

/// The project folder a task is of: the repo its worktree came from, else where it works.
pub fn folder(t: &Value) -> String {
    let root = t.pointer("/ext/wisp.worktrees/root").and_then(Value::as_str).filter(|r| !r.is_empty());
    root.or_else(|| t.get("cwd").and_then(Value::as_str)).unwrap_or_default().trim_end_matches('/').to_owned()
}

/// The Pad a folder's lines are on: the nearest folder above it that has any, else its own.
fn project_of(at: &str, lines: &[Line]) -> String {
    let holds = |p: &&str| !p.is_empty() && (at == *p || at.strip_prefix(*p).is_some_and(|r| r.starts_with('/')));
    lines.iter().map(|l| l.project.as_str()).filter(holds).max_by_key(|p| p.len()).unwrap_or(at).to_owned()
}

async fn pad_of(ctx: &Ctx, call: &Call, task: &str) -> Result<(String, String)> {
    let s = ctx.run::<Get>(call, IdArgs { id: task.into() }).await?;
    let title = s.title.clone();
    let row = serde_json::to_value(&s).unwrap_or_default();
    Ok((folder(&row), title))
}

pub async fn suggest(ctx: &Ctx, call: &Call, st: &Store, mut a: SuggestArgs) -> Result<Vec<Line>> {
    // an agent speaks for its own task, whatever it says
    if let Some(own) = &call.caller().session {
        a.task.clone_from(own);
    }
    let (at, title) = pad_of(ctx, call, &a.task).await?;
    let texts: Vec<String> = a.texts.iter().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect();
    if texts.is_empty() {
        return Err(WireError::invalid("Say what to suggest: one line each."));
    }
    if texts.iter().any(|t| t.chars().count() > SUGGESTION_MAX) {
        return Err(WireError::invalid(format!("A suggestion is one line of at most {SUGGESTION_MAX} characters.")));
    }
    let (now, from) = (now(ctx), Source { task: a.task, title });
    let added = st
        .write(move |w| {
            let project = project_of(&at, &store::in_write(w, &Query::new())?);
            let mut lines = store::in_write(w, &Query::new().eq("project", project.as_str()))?;
            outline::sort(&mut lines);
            let mut out = Vec::new();
            for text in texts {
                let name = words::title(&text);
                if lines.iter().any(|l| words::title(&l.text).eq_ignore_ascii_case(&name)) {
                    continue;
                }
                if lines.iter().filter(|l| l.from.is_some()).count() >= WAITING {
                    return Ok(Err(out));
                }
                let l = Line {
                    id: wisp_kernel::ids::uuid7().replace('-', ""),
                    project: project.clone(),
                    ord: lines.last().map_or(0.0, |l| l.ord) + 1024.0,
                    text,
                    from: Some(from.clone()),
                    at: now,
                    ..Line::default()
                };
                store::put(w, &l)?;
                lines.push(l.clone());
                out.push(l);
            }
            Ok(Ok(out))
        })
        .await
        .map_err(|e| db(&e))?;
    match added {
        Ok(out) => Ok(out),
        Err(out) if !out.is_empty() => Ok(out),
        Err(_) => Err(WireError::invalid(format!("{WAITING} suggestions already wait for the user here: they decide on those first."))),
    }
}

/// The project's lines as an agent reads them.
fn told(lines: &[Line], rows: &[Value]) -> String {
    let row = |id: &str| rows.iter().find(|r| r.get("id").and_then(Value::as_str) == Some(id));
    let mut out = String::new();
    for l in lines.iter().filter(|l| l.from.is_none()) {
        let pad = "  ".repeat(l.depth.into());
        let text = words::bare(&l.text).replace('\n', &format!("\n{pad}  "));
        if let Some(h) = &l.heard {
            let _ = writeln!(out, "{pad}- {text} ({}; note \"{}\" reads what was said)", heard::says(h), l.id);
            for more in
                std::iter::once(&h.about).filter(|a| !a.is_empty()).cloned().chain(heard::open(h).map(|t| format!("To do: {}", t.1.text)))
            {
                let _ = writeln!(out, "{pad}  {}", more.replace('\n', " "));
            }
            continue;
        }
        let _ = match words::kind(l) {
            words::Kind::Blank | words::Kind::Heard => Ok(()),
            words::Kind::Heading => writeln!(out, "\n## {text}"),
            words::Kind::Note => writeln!(out, "{pad}- {text}"),
            words::Kind::Do => {
                let w = stand::of(l, l.task.as_deref().and_then(row));
                let mark = if w.stand == stand::Stand::Done { 'x' } else { ' ' };
                let says = if w.words.is_empty() { String::new() } else { format!(" ({})", w.words) };
                writeln!(out, "{pad}- [{mark}] {text}{says}")
            }
        };
    }
    out.trim().to_owned()
}

fn tool() -> ToolContribution {
    ToolContribution {
        tool: json!({
            "name": TOOL,
            "description": "The user's Pad for this project: the lines they write down, what is to do, where each stands, and notes of what they said or of a call. Call with no arguments to read it. When you notice something worth doing that is outside your task (a bug you walked past, a missing test, a follow-up), suggest it here instead of doing it or only mentioning it: the user keeps or drops each. One sentence each that stands without your conversation, naming the file or screen. Never suggest your own task's work.",
            "inputSchema": { "type": "object", "properties": {
                "suggest": { "type": "array", "items": { "type": "string" }, "maxItems": 5, "description": "Lines to suggest, one thing to do each" },
                "note": { "type": "string", "description": "A voice or meeting note's id, as the Pad gives it: reads all that was said in it" }
            } }
        }),
        audience: Audience::Agent,
        read_only: false,
        capped_off: false,
        shown: None,
        run: Arc::new(move |ctx, call, tc| {
            Box::pin(async move {
                let Some(task) = tc.session.clone() else {
                    return Ok(ToolText { text: None, error: Some("wisp_pad is a task's tool: no task here".into()) });
                };
                let texts: Vec<String> = tc
                    .args
                    .get("suggest")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                if !texts.is_empty() {
                    let asked = texts.len();
                    let added = ctx.run::<api::SuggestCmd>(&call, SuggestArgs { task, texts }).await?.len();
                    let more = if added < asked { " The rest are on the Pad already, or too many wait." } else { "" };
                    return Ok(ToolText {
                        text: Some(format!("Suggested {added} to the user, who keeps or drops each.{more}")),
                        error: None,
                    });
                }
                let (at, _) = pad_of(&ctx, &call, &task).await?;
                let all = ctx.run::<api::ListCmd>(&call, api::ListArgs::default()).await?;
                let project = project_of(&at, &all);
                let mine: Vec<Line> = all.into_iter().filter(|l| l.project == project).collect();
                if let Some(id) = tc.args.get("note").and_then(Value::as_str) {
                    let Some(l) = mine.iter().find(|l| l.id == id) else {
                        return Ok(ToolText { text: None, error: Some("There's no such note on this project's Pad.".into()) });
                    };
                    let said = ctx.run::<api::SaidCmd>(&call, api::SaidArgs { id: id.into() }).await?;
                    return Ok(ToolText { text: Some(heard::along(&l.text, &l.heard.clone().unwrap_or_default(), &said)), error: None });
                }
                let rows = ctx.run::<List>(&call, ListArgs { archived: None, limit: None }).await.unwrap_or_default();
                let rows: Vec<Value> = rows.iter().filter_map(|r| serde_json::to_value(r).ok()).collect();
                let text = told(&mine, &rows);
                Ok(ToolText { text: Some(if text.is_empty() { "The Pad is empty for this project.".into() } else { text }), error: None })
            })
        }),
    }
}

pub fn register(s: &mut Setup) {
    s.contribute(&TOOL_POINT, Arc::new(tool()));
}
