//! The one-time setup in the user's Vercel team (ADR-0192 §6.3), idempotent: the token read (who, which plan), and the
//! project sandboxes belong to, made when it isn't there. Teardown deletes this computer's sandboxes; the project
//! stays (it costs nothing and may hold more than wisp's).

use serde_json::{Value, json};
use wisp_kernel::{Result, WireError};
use wisp_sandbox_api::provider::{BootstrapOut, DestConfig, SetupIo, StepState};
use wisp_sandbox_vercel_core::setup;

use crate::client::Vercel;

/// That setup ran for this team and project: the project's id and the plan's cap.
pub(crate) struct Made {
    pub project_id: String,
    pub max_ms: i64,
}

impl Made {
    pub fn read(dest: &DestConfig, v: &Vercel) -> Result<Self> {
        let s = &dest.bootstrap_state;
        let str_of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let project_id = str_of("projectId");
        if project_id.is_empty() {
            return Err(WireError::invalid(format!("Set up {} first: it finds or makes the project its sandboxes run in.", dest.name)));
        }
        if str_of("project") != v.project || str_of("team") != v.scope.0.clone().unwrap_or_default() {
            return Err(WireError::invalid(format!("{} was set up for another team or project: set it up again.", dest.name)));
        }
        let plan = str_of("plan");
        Ok(Self { project_id, max_ms: setup::max_ms(Some(plan.as_str()).filter(|p| !p.is_empty())) })
    }
}

async fn step<T>(io: &dyn SetupIo, id: &str, label: &str, f: impl Future<Output = Result<(T, String)>>) -> Result<T> {
    io.step(id, label, StepState::Run, None);
    match f.await {
        Ok((v, detail)) => {
            io.step(id, label, StepState::Done, Some(&detail));
            Ok(v)
        }
        Err(e) => {
            io.step(id, label, StepState::Failed, Some(&e.message));
            Err(e)
        }
    }
}

pub(crate) async fn bootstrap(v: &Vercel, io: &dyn SetupIo) -> Result<BootstrapOut> {
    let plan = step(io, "account", "Vercel", async {
        let user = v.send("read who the token is", setup::user()).await?;
        let who = setup::parse_user(&user);
        let plan = match setup::team(&v.scope) {
            Some(r) => setup::parse_plan(&v.send("read the team", r).await?),
            None => setup::parse_plan(&user),
        };
        let on = v.scope.0.as_deref().map_or_else(|| "your account".to_owned(), |t| format!("team {t}"));
        let detail = match &plan {
            Some(p) => format!("{who}, {on} ({p}: sandboxes run at most {} min)", setup::max_ms(Some(p)) / 60_000),
            None => format!("{who}, {on}"),
        };
        Ok((plan, detail))
    })
    .await?;
    let project_id = step(io, "project", "Project", async {
        match v.send("read the project", setup::get_project(&v.scope, &v.project)).await {
            Ok(p) => {
                let id = setup::project_id(&p).ok_or_else(|| WireError::unavailable("Vercel gave the project no id."))?;
                Ok((id, format!("{} is there", v.project)))
            }
            Err(f) if f.gone() => {
                let p = v.send("make the project", setup::make_project(&v.scope, &v.project)).await?;
                let id = setup::project_id(&p).ok_or_else(|| WireError::unavailable("Vercel gave the new project no id."))?;
                Ok((id, format!("made {}", v.project)))
            }
            Err(f) => Err(f.into()),
        }
    })
    .await?;
    Ok(BootstrapOut {
        state: json!({
            "team": v.scope.0.clone().unwrap_or_default(),
            "project": v.project,
            "projectId": project_id,
            "plan": plan.unwrap_or_default(),
        }),
    })
}
