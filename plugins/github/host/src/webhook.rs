//! A team hub's GitHub App webhook for pull requests (`pull_request`: `pr.review_requested`, and `pr.created` for ADR-0160) (ADR-0148 §8e): the grid checked GitHub's signature and passes it here
//! as `grid:github`, which reaches this route only. Its events are the poll's own (same payload, same key: the engine
//! fires a trigger once whichever comes first), each placed in the projects that name its repo, and pushed to the
//! triggers after the answer (202, at once: GitHub gives a delivery 10 s). A repo no project names starts nothing.
use std::sync::Arc;

use serde_json::{Value, json};
use wisp_automations_api::commands::TriggerPush;
use wisp_kernel::http::{Response, Route};
use wisp_kernel::{Ctx, Result, WireError};

/// `POST /api/github/webhook`.
pub fn route() -> Route {
    Route {
        method: "POST",
        pattern: "/github/webhook",
        permission: "github:webhook",
        doc: false,
        summary: "A GitHub App webhook the grid checked, to this hub's triggers",
        raw: false,
        max_body: Some(25 << 20),
        handler: Arc::new(|ctx, _call, req| {
            Box::pin(async move {
                let body: Value = serde_json::from_slice(&req.body).map_err(|e| WireError::invalid(format!("not JSON: {e}")))?;
                let at = ctx.clock()?.now_ms();
                let events = wisp_github_core::pr::webhook_events(&body, at);
                let n = events.len();
                // answered at once, the triggers decided after: GitHub waits 10 s for an answer, and a trigger starting
                // its job (a sandbox made for it) took 30 s on grid.trywisp.dev, so every delivery read as failed
                if n > 0 {
                    let c = ctx.clone();
                    ctx.spawn(async move {
                        if let Err(e) = push(&c, events).await {
                            tracing::warn!("a GitHub webhook's events reached no trigger: {}", e.message);
                        }
                    });
                }
                Ok(Response::Json { status: 202, body: json!({ "events": n }) })
            })
        }),
    }
}

/// The events, in each project naming their repo, to the triggers: how many triggers took one.
async fn push(ctx: &Ctx, events: Vec<wisp_automations_api::TriggerEvent>) -> Result<u32> {
    if events.is_empty() {
        return Ok(0);
    }
    let call = ctx.root_call();
    let kinds = vec!["project".to_owned()];
    let all = ctx.run::<wisp_resources_api::Export>(&call, wisp_resources_api::ExportArgs { kinds, include: Vec::new() }).await?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let projects: Vec<(String, String, String)> =
        all.iter().filter(|r| r.kind == "project").map(|r| (r.name.clone(), s(&r.spec, "path"), s(&r.spec, "repo"))).collect();
    let mut n = 0;
    for e in wisp_automations_api::placed(events, &projects) {
        n += ctx.run::<TriggerPush>(&call, e).await?.n;
    }
    Ok(n)
}
