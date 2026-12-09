//! The one-time setup in the user's project (ADR-0192 §6.6), idempotent: the token traded, the Cloud Run and IAM APIs
//! on, the role-less runtime account, and the caller's right to run services as it. Teardown deletes this computer's
//! services and, when no other computer's run there, the runtime account (the APIs stay on: other things may use them).

use serde_json::{Value, json};
use wisp_kernel::{Result, WireError};
use wisp_sandbox_api::provider::{BootstrapOut, DestConfig, SetupIo, StepState};
use wisp_sandbox_gcp_core::setup::{self, APIS};

use crate::client::{Fail, Gcp};

/// That setup ran for this project and region (`bootstrap_state` keeps their names and the runtime account's).
pub(crate) struct Made;

impl Made {
    pub fn read(dest: &DestConfig, g: &Gcp) -> Result<Self> {
        let s = &dest.bootstrap_state;
        let str_of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        if str_of("runtime").is_empty() {
            return Err(WireError::invalid(format!(
                "Set up {} first: it turns Cloud Run on and makes the account its sandboxes run as.",
                dest.name
            )));
        }
        if str_of("project") != g.project || str_of("region") != g.region {
            return Err(WireError::invalid(format!(
                "{} was set up for {} in {}, not {} in {}: set it up again.",
                dest.name,
                str_of("project"),
                str_of("region"),
                g.project,
                g.region
            )));
        }
        Ok(Self)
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

/// Turns `api` on when it's off, waiting for its operation (a few minutes at most).
async fn api_on(g: &Gcp, api: &str) -> Result<bool> {
    if setup::api_enabled(&g.send(&format!("read whether {api} is on"), setup::api_state(&g.project, api)).await?) {
        return Ok(false);
    }
    let mut op = setup::parse_op(&g.send(&format!("turn {api} on"), setup::enable_api(&g.project, api)).await?);
    let until = g.env().now_ms() + 300_000;
    while !op.done && !op.name.is_empty() {
        if g.env().now_ms() > until {
            return Err(WireError::unavailable(format!("Turning {api} on is taking long: run setup again in a minute.")));
        }
        g.env().sleep().await;
        op = setup::parse_op(&g.send(&format!("turn {api} on"), setup::operation(&op.name)).await?);
    }
    match op.error {
        Some(e) => Err(WireError::unavailable(format!("Google Cloud couldn't turn {api} on: {e}"))),
        None => Ok(true),
    }
}

async fn runtime(g: &Gcp) -> Result<String> {
    match g.send("read the sandbox account", setup::get_runtime(&g.project)).await {
        Ok(_) => {}
        Err(f) if f.http() == 404 => match g.send("make the sandbox account", setup::create_runtime(&g.project)).await {
            Ok(_) => {}
            Err(f) if f.status() == "ALREADY_EXISTS" => {}
            Err(f) => return Err(f.into()),
        },
        Err(f) => return Err(f.into()),
    }
    Ok(setup::runtime_email(&g.project))
}

/// The caller may run services as it (a new account takes a few seconds to be seen everywhere).
async fn act_as(g: &Gcp, email: &str) -> Result<()> {
    for _ in 0..10 {
        match g.send("check who may use the sandbox account", setup::test_act_as(&g.project)).await {
            Ok(v) if setup::may_act_as(&v) => return Ok(()),
            Ok(_) => {
                let who = g.email.clone().unwrap_or_else(|| "your account".into());
                return Err(WireError::forbidden(format!(
                    "{who} can't run services as {email}: grant it Service Account User (roles/iam.serviceAccountUser) on that account."
                )));
            }
            Err(f) if f.http() == 404 => g.env().sleep().await,
            Err(f) => return Err(f.into()),
        }
    }
    Err(WireError::unavailable(format!("{email} isn't visible yet: run setup again in a minute.")))
}

pub(crate) async fn bootstrap(g: &Gcp, io: &dyn SetupIo) -> Result<BootstrapOut> {
    step(io, "account", "Google Cloud", async { Ok(((), format!("{} in {}", g.project, g.region))) }).await?;
    step(io, "apis", "Cloud Run and IAM", async {
        let mut turned = Vec::new();
        for api in APIS {
            if api_on(g, api).await? {
                turned.push(api);
            }
        }
        Ok(((), if turned.is_empty() { "already on".to_owned() } else { format!("turned on {}", turned.join(", ")) }))
    })
    .await?;
    let email = step(io, "runtime", "Sandbox account", async {
        let e = runtime(g).await?;
        Ok((e.clone(), format!("{e}, with no role")))
    })
    .await?;
    step(io, "actas", "Permission to use it", async {
        act_as(g, &email).await?;
        Ok(((), "yes".to_owned()))
    })
    .await?;
    Ok(BootstrapOut { state: json!({ "project": g.project, "region": g.region, "runtime": email }) })
}

/// When no other computer's sandboxes are left: the runtime account goes (best effort, said in the log).
pub(crate) async fn teardown(g: &Gcp, others_left: bool) {
    if others_left {
        return;
    }
    match g.send("delete the sandbox account", setup::delete_runtime(&g.project)).await {
        Ok(_) => {}
        Err(f) if f.http() == 404 => {}
        Err(f) => tracing::warn!("sandbox-gcp teardown: {}", WireError::from(f).message),
    }
}

impl Fail {
    pub(crate) fn gone(&self) -> bool {
        self.http() == 404
    }
}
