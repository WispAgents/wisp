//! The one-time setup in the user's subscription (ADR-0192 §6.5), idempotent: the token traded, the subscription read,
//! Container Instances registered, and the resource group made. Teardown deletes this computer's groups and, when no
//! other computer's run there, the resource group, only if wisp made it and it holds nothing else.

use serde_json::{Value, json};
use wisp_kernel::{Result, WireError};
use wisp_sandbox_api::provider::{BootstrapOut, DestConfig, SetupIo, StepState};
use wisp_sandbox_azure_core::arm;

use crate::client::Azure;

/// That setup ran for this subscription and resource group (`bootstrap_state` keeps their names).
pub(crate) struct Made;

impl Made {
    pub fn read(dest: &DestConfig, az: &Azure) -> Result<Self> {
        let s = &dest.bootstrap_state;
        let str_of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        if str_of("resourceGroup").is_empty() {
            return Err(WireError::invalid(format!(
                "Set up {} first: it registers Container Instances and makes the resource group its sandboxes live in.",
                dest.name
            )));
        }
        if str_of("subscription") != az.subscription || str_of("resourceGroup") != az.group {
            return Err(WireError::invalid(format!(
                "{} was set up for resource group {} in subscription {}, not {} in {}: set it up again.",
                dest.name,
                str_of("resourceGroup"),
                str_of("subscription"),
                az.group,
                az.subscription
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

/// Registers `Microsoft.ContainerInstance` when it isn't, waiting for it (a few minutes at most).
async fn registered(az: &Azure) -> Result<bool> {
    let sub = &az.subscription;
    if arm::registration(&az.send("read whether Container Instances is registered", arm::provider(sub)).await?) == "Registered" {
        return Ok(false);
    }
    az.send("register Container Instances", arm::register(sub)).await?;
    let until = az.env().now_ms() + 300_000;
    loop {
        az.env().sleep().await;
        if arm::registration(&az.send("read whether Container Instances is registered", arm::provider(sub)).await?) == "Registered" {
            return Ok(true);
        }
        if az.env().now_ms() > until {
            return Err(WireError::unavailable("Registering Container Instances is taking long: run setup again in a minute."));
        }
    }
}

async fn group(az: &Azure) -> Result<bool> {
    match az.send("read the resource group", arm::get_group(&az.subscription, &az.group)).await {
        Ok(_) => Ok(false),
        Err(f) if f.gone() => {
            az.send("make the resource group", arm::make_group(&az.subscription, &az.group, &az.location)).await?;
            Ok(true)
        }
        Err(f) => Err(f.into()),
    }
}

pub(crate) async fn bootstrap(az: &Azure, io: &dyn SetupIo) -> Result<BootstrapOut> {
    step(io, "account", "Azure subscription", async {
        let (name, on) = arm::parse_subscription(&az.send("read the subscription", arm::subscription(&az.subscription)).await?);
        if !on {
            return Err(WireError::invalid(format!("Subscription {name} ({}) isn't active.", az.subscription)));
        }
        Ok(((), format!("{name} ({}) in {}", az.subscription, az.location)))
    })
    .await?;
    step(io, "provider", "Container Instances", async {
        let did = registered(az).await?;
        Ok(((), if did { "registered".to_owned() } else { "already registered".to_owned() }))
    })
    .await?;
    step(io, "group", "Resource group", async {
        let made = group(az).await?;
        Ok(((), if made { format!("made {}", az.group) } else { format!("{} is there", az.group) }))
    })
    .await?;
    Ok(BootstrapOut { state: json!({ "subscription": az.subscription, "resourceGroup": az.group, "location": az.location }) })
}

/// When no other computer's sandboxes are left: the resource group goes, if wisp made it and it holds nothing else
/// (best effort, said in the log).
pub(crate) async fn teardown(az: &Azure, others_left: bool) {
    if others_left {
        return;
    }
    let (sub, g) = (&az.subscription, &az.group);
    let ours = match az.send("read the resource group", arm::get_group(sub, g)).await {
        Ok(v) => arm::group_is_ours(&v),
        Err(_) => false,
    };
    if !ours {
        return;
    }
    match az.send("read what's in the resource group", arm::resources(sub, g)).await {
        Ok(v) if !arm::holds_others(&v) => {}
        Ok(_) => return,
        Err(f) => {
            tracing::warn!("sandbox-azure teardown: {}", WireError::from(f).message);
            return;
        }
    }
    match az.send("delete the resource group", arm::delete_group(sub, g)).await {
        Ok(_) => {}
        Err(f) if f.gone() => {}
        Err(f) => tracing::warn!("sandbox-azure teardown: {}", WireError::from(f).message),
    }
}
