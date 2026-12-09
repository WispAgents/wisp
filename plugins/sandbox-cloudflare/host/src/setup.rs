//! The one-time setup in the user's Cloudflare account (ADR-0192 §6.2), idempotent and in order: the account, its
//! `workers.dev` subdomain, the router Worker uploaded (its classes migrated the first time only) with its control
//! secret and route on, its `WispBox` namespace, and the container application holding the sandboxes' containers.
//! Teardown, when no other computer's sandboxes are left, deletes the application and the router.

use serde_json::{Value, json};
use wisp_kernel::{Result, WireError};
use wisp_sandbox_api::provider::{BootstrapOut, DestConfig, SetupIo, StepState};
use wisp_sandbox_cloudflare_core::{IMAGE, INSTANCE, api, instance_ok, script};

use crate::client::Cf;

/// The most containers the application runs at once.
const MAX_INSTANCES: u32 = 20;

/// That setup ran: the account, the router's address and the application's id.
pub(crate) struct Made {
    pub account: String,
    pub router: String,
    pub app: String,
}

impl Made {
    pub fn read(dest: &DestConfig, cf: &Cf) -> Result<Self> {
        let s = &dest.bootstrap_state;
        let str_of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let (account, router, app) = (str_of("account"), str_of("router"), str_of("app"));
        if account.is_empty() || router.is_empty() {
            return Err(WireError::invalid(format!(
                "Set up {} first: it uploads the router Worker and makes the container application.",
                dest.name
            )));
        }
        if cf.named_account.as_ref().is_some_and(|a| *a != account) {
            return Err(WireError::invalid(format!("{} was set up for account {account}: set it up again.", dest.name)));
        }
        // only the address setup made from the account's own subdomain is ever called
        if !(router.starts_with("https://wisp-sandbox-router.") && router.ends_with(".workers.dev")) {
            return Err(WireError::invalid(format!("{} has a router address wisp didn't make: set it up again.", dest.name)));
        }
        Ok(Self { account, router, app })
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

async fn account(cf: &Cf) -> Result<(String, String)> {
    if let Some(a) = &cf.named_account {
        return Ok((a.clone(), a.clone()));
    }
    match api::only_account(&cf.send("list the accounts", api::accounts()).await?) {
        Ok(found) => Ok(found),
        Err(0) => Err(WireError::invalid("The token reaches no account: give it Account Settings: Read, or name the account id.")),
        Err(n) => Err(WireError::invalid(format!("The token reaches {n} accounts: name the account id."))),
    }
}

async fn app(cf: &Cf, account: &str, namespace: &str, image: &str, instance: &str) -> Result<(String, String)> {
    match api::find_app(&cf.send("list the container applications", api::list_apps(account)).await?) {
        Some((id, have)) if have == image => Ok((id, format!("{image} (there)"))),
        Some((id, _)) => {
            cf.send("change the container application", api::update_app(account, &id, image, instance, MAX_INSTANCES)).await?;
            Ok((id, format!("{image} (changed)")))
        }
        None => {
            let made = cf.send("make the container application", api::make_app(account, namespace, image, instance, MAX_INSTANCES)).await?;
            let id = api::app_id(&made).ok_or_else(|| WireError::unavailable("Cloudflare gave the application no id."))?;
            Ok((id, format!("{image} (made)")))
        }
    }
}

pub(crate) async fn bootstrap(cf: &Cf, dest: &DestConfig, io: &dyn SetupIo) -> Result<BootstrapOut> {
    let image = dest.str("image").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(IMAGE).to_owned();
    let instance = instance_ok(dest.str("instance_type").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(INSTANCE))
        .map_err(WireError::invalid)?
        .to_owned();
    let account = step(io, "account", "Cloudflare account", async {
        let (id, name) = account(cf).await?;
        Ok((id, name))
    })
    .await?;
    let router = step(io, "subdomain", "workers.dev", async {
        let sub = match cf.send("read the workers.dev subdomain", api::subdomain(&account)).await {
            Ok(v) => api::parse_subdomain(&v),
            Err(f) if f.code() == 10007 || f.http() == 404 => None,
            Err(f) => return Err(f.into()),
        };
        let sub = sub.ok_or_else(|| {
            WireError::invalid("This account has no workers.dev subdomain yet: pick one under Workers & Pages in Cloudflare's dashboard.")
        })?;
        Ok((api::router_url(&sub), format!("{sub}.workers.dev")))
    })
    .await?;
    step(io, "router", "Router Worker", async {
        let tag = script::migration_tag(&cf.send("list the Workers", script::list(&account)).await?);
        cf.send("upload the router Worker", script::upload(&account, &cf.secret(&account), tag.as_deref())).await?;
        cf.send("turn the router's workers.dev route on", script::enable_subdomain(&account)).await?;
        Ok(((), if tag.is_some() { "updated".to_owned() } else { "uploaded".to_owned() }))
    })
    .await?;
    let namespace = step(io, "namespace", "Durable Objects", async {
        let ns = api::box_namespace(&cf.send("list the Durable Object namespaces", api::namespaces(&account)).await?)
            .ok_or_else(|| WireError::unavailable("Cloudflare made no namespace for the router's sandboxes."))?;
        Ok((ns.clone(), ns))
    })
    .await?;
    let app_id = step(io, "app", "Container application", app(cf, &account, &namespace, &image, &instance)).await?;
    Ok(BootstrapOut { state: json!({ "account": account, "router": router, "namespace": namespace, "app": app_id, "image": image }) })
}

/// When no other computer's sandboxes are left: the application and the router go (best effort, said in the log).
pub(crate) async fn teardown(cf: &Cf, m: &Made, others_left: bool) {
    if others_left {
        return;
    }
    if !m.app.is_empty()
        && let Err(f) = cf.send("delete the container application", api::delete_app(&m.account, &m.app)).await
        && f.http() != 404
    {
        tracing::warn!("sandbox-cloudflare teardown: {}", WireError::from(f).message);
    }
    if let Err(f) = cf.send("delete the router Worker", script::delete(&m.account)).await
        && f.http() != 404
    {
        tracing::warn!("sandbox-cloudflare teardown: {}", WireError::from(f).message);
    }
}
