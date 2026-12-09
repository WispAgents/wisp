//! wisp-sandbox-azure: sandboxes on Azure Container Instances in the user's own subscription, a `sandbox.provider`
//! for wisp.sandbox (ADR-0192 §6.5, its Container Instances fallback). wisp calls Azure Resource Manager itself with the
//! user's service principal: no SDK, no az CLI run, no wisp server in between. Each sandbox is one container group with a
//! public IP, no managed identity and nothing secret; its wisp serves TLS with a certificate it makes, and the host
//! trusts exactly that certificate, whose pin it reads from the group's log through ARM.
//!
//! Nothing runs until the user adds an Azure destination (behind `sandbox.byoc`, off by default).

mod client;
mod setup;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock};

use serde_json::json;
use wisp_kernel::{BoxFuture, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_sandbox_api::provider::{
    BootstrapOut, CreateSpec, CreatedSandbox, DestConfig, DetectedConfig, FieldSpec, PROVIDER, ProviderCaps, ProviderMeta, ProviderStatus,
    RemoteSandbox, RemoteState, SandboxProvider, SetupIo,
};
use wisp_sandbox_azure_core::{IMAGE, LOCATION, PORT, RESOURCE_GROUP, aci, default_subscription};

use client::{Azure, Env, Tokens};
use setup::Made;

/// How long a new group has to pull its image, start, and print its pin.
const BOOT_MS: u64 = 300_000;

/// Said beside an Azure destination.
const BILLING: &str = "Each sandbox is a container group billed per second while it runs. Past its deadline it stops and its billing with it; wisp deletes it.";

#[derive(Debug, Default)]
pub struct AzurePlugin;

#[derive(Default)]
pub(crate) struct Aci {
    env: Arc<OnceLock<Env>>,
    tokens: Tokens,
}

fn field(key: &str, label: &str, default: Option<&str>, help: &str) -> FieldSpec {
    FieldSpec { key: key.into(), label: label.into(), default: default.map(str::to_owned), help: Some(help.into()), ..FieldSpec::default() }
}

impl Aci {
    fn env(&self) -> Result<&Env> {
        self.env.get().ok_or_else(|| WireError::unavailable("Azure sandboxes aren't ready yet."))
    }

    async fn azure(&self, dest: &DestConfig) -> Result<Azure> {
        self.env()?.client(dest, &self.tokens).await
    }

    async fn groups(az: &Azure) -> Result<Vec<aci::Group>> {
        let mut out = Vec::new();
        let mut req = aci::list(&az.subscription, &az.group);
        loop {
            let v = match az.send("list the sandboxes", req).await {
                Ok(v) => v,
                // no group, no sandboxes
                Err(f) if f.gone() => return Ok(out),
                Err(f) => return Err(f.into()),
            };
            let (g, next) = aci::parse_list(&v);
            out.extend(g);
            match next.as_deref().and_then(aci::next) {
                Some(n) if out.len() < 2000 => req = n,
                _ => return Ok(out),
            }
        }
    }

    async fn delete(az: &Azure, id: &str) -> Result<()> {
        if !aci::ours(&az.subscription, &az.group, id) {
            return Err(WireError::invalid(format!("{id} isn't a wisp sandbox in resource group {}.", az.group)));
        }
        match az.send("delete the sandbox", aci::delete(id)).await {
            Ok(_) => Ok(()),
            Err(f) if f.gone() => Ok(()),
            Err(f) => Err(f.into()),
        }
    }

    async fn log_tail(az: &Azure, id: &str) -> String {
        az.send("read the sandbox's log", aci::logs(id)).await.map(|v| aci::tail(&v, 8)).unwrap_or_default()
    }

    /// Until the group runs with an address and its wisp has printed its pin, or it stops, or `until_ms` passes.
    async fn wait(az: &Azure, id: &str, until_ms: i64) -> Result<CreatedSandbox> {
        let mut ip: Option<String> = None;
        loop {
            match az.send("read the sandbox", aci::get(id)).await {
                Ok(v) => {
                    if let Some(g) = aci::parse_group(&v) {
                        match g.state {
                            RemoteState::Gone => {
                                let why = g.failure.unwrap_or_else(|| "it stopped".to_owned());
                                let tail = Self::log_tail(az, id).await;
                                return Err(WireError::unavailable(if tail.is_empty() {
                                    format!("The sandbox's container group stopped: {why}")
                                } else {
                                    format!("The sandbox's container group stopped: {why}\n{tail}")
                                }));
                            }
                            RemoteState::Running => ip = g.ip,
                            _ => {}
                        }
                    }
                }
                // a moment after the create it may not be readable yet
                Err(f) if f.gone() => {}
                Err(f) => return Err(f.into()),
            }
            if let Some(addr) = &ip {
                match az.send("read the sandbox's log", aci::logs(id)).await {
                    Ok(v) => {
                        if let Some(pin) = aci::parse_pin(&v) {
                            return Ok(CreatedSandbox {
                                id: id.to_owned(),
                                endpoint: format!("https://{addr}:{PORT}"),
                                tls_pin: Some(pin),
                            });
                        }
                    }
                    // its log isn't there until the container writes
                    Err(f) if f.gone() || f.http() == 400 => {}
                    Err(f) => return Err(f.into()),
                }
            }
            if az.env().now_ms() >= until_ms {
                let what = if ip.is_none() { "a public address" } else { "its certificate's pin in its log" };
                return Err(WireError::unavailable(format!(
                    "The sandbox's container group didn't come up in time (it never showed {what})."
                )));
            }
            az.env().sleep().await;
        }
    }
}

impl SandboxProvider for Aci {
    fn meta(&self) -> ProviderMeta {
        let required = |f: FieldSpec| FieldSpec { optional: false, ..f };
        let optional = |f: FieldSpec| FieldSpec { optional: true, ..f };
        ProviderMeta {
            id: "azure".into(),
            label: "Azure (Container Instances)".into(),
            boot_timeout_ms: BOOT_MS,
            self_tls: true,
            token_url: Some("https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade".into()),
            scopes: [
                "Contributor on resource group wisp-sandboxes",
                "or Contributor on the subscription, for setup to register Container Instances and make that group",
            ]
            .map(str::to_owned)
            .to_vec(),
            fields: vec![
                required(field("subscription", "Subscription id", None, "The subscription the sandboxes run (and bill) in.")),
                required(field("tenant", "Tenant", None, "The Entra tenant the service principal is in (its id or domain).")),
                required(field("client_id", "Application (client) id", None, "The service principal's app id.")),
                FieldSpec {
                    secret: true,
                    ..required(field("client_secret", "Client secret", None, "One of its client secrets (its value, not its id)."))
                },
                optional(field("location", "Region", Some(LOCATION), "Where they run, like westeurope.")),
                optional(field(
                    "resource_group",
                    "Resource group",
                    Some(RESOURCE_GROUP),
                    "Where they live; setup makes it if it isn't there.",
                )),
                optional(field(
                    "image",
                    "Image",
                    Some(IMAGE),
                    "The image each sandbox runs (a public registry; it must run `wisp serve`).",
                )),
            ],
            caps: ProviderCaps { custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        Box::pin(async move {
            let Some(profile) = self.env()?.profile().await else { return Ok(None) };
            let Some((sub, name, tenant)) = default_subscription(&profile) else { return Ok(None) };
            let config = [("subscription".to_owned(), json!(sub)), ("tenant".to_owned(), json!(tenant))];
            Ok(Some(DetectedConfig {
                config: config.into_iter().collect(),
                found: Some(format!("Azure CLI, subscription {}", if name.is_empty() { &sub } else { &name })),
            }))
        })
    }

    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let note = Some(BILLING.to_owned());
            Ok(match self.azure(dest).await {
                Ok(az) => match Made::read(dest, &az) {
                    Ok(_) => ProviderStatus { ready: true, message: format!("Resource group {} in {}.", az.group, az.location), note },
                    Err(e) => ProviderStatus { ready: false, message: e.message, note },
                },
                Err(e) => ProviderStatus { ready: false, message: e.message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move { setup::bootstrap(&self.azure(dest).await?, io).await })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let az = self.azure(dest).await?;
            let mut others = false;
            for g in Self::groups(&az).await? {
                match g.remote() {
                    Some(r) if r.host == dest.host => Self::delete(&az, &g.id).await?,
                    Some(_) => others = true,
                    None => {}
                }
            }
            setup::teardown(&az, others).await;
            Ok(())
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move {
            let az = self.azure(dest).await?;
            Made::read(dest, &az)?;
            let image = dest.str("image").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(IMAGE);
            let started = az.env().now_ms();
            let id = aci::group_id(&az.subscription, &az.group, &spec.sandbox_id);
            az.send("make the sandbox", aci::create_group(&az.subscription, &az.group, &az.location, &spec, image, &dest.host)).await?;
            let until = started.saturating_add(i64::try_from(BOOT_MS).unwrap_or(i64::MAX));
            match Self::wait(&az, &id, until).await {
                Ok(c) => Ok(c),
                Err(e) => {
                    if let Err(d) = Self::delete(&az, &id).await {
                        tracing::warn!("sandbox-azure: couldn't delete a group that didn't come up: {}", d.message);
                    }
                    Err(e)
                }
            }
        })
    }

    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move {
            let az = self.azure(dest).await?;
            Ok(Self::groups(&az).await?.iter().filter_map(aci::Group::remote).collect())
        })
    }

    fn remove<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { Self::delete(&self.azure(dest).await?, id).await })
    }

    fn probe<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            let az = self.azure(dest).await?;
            if !aci::ours(&az.subscription, &az.group, id) {
                return Ok(RemoteState::Gone);
            }
            match az.send("read the sandbox", aci::get(id)).await {
                Ok(v) => Ok(aci::parse_group(&v).map_or(RemoteState::Gone, |g| g.state)),
                Err(f) if f.gone() => Ok(RemoteState::Gone),
                Err(f) => Err(f.into()),
            }
        })
    }
}

/// The Azure CLI's folder: `AZURE_CONFIG_DIR`, else `~/.azure` (`%USERPROFILE%\.azure` on Windows).
fn azure_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(d) = wisp_proc::var("AZURE_CONFIG_DIR") {
        return Some(PathBuf::from(d));
    }
    let home = if cfg!(windows) { std::env::var_os("USERPROFILE") } else { std::env::var_os("HOME") };
    home.map(|h| PathBuf::from(h).join(".azure"))
}

impl Plugin for AzurePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let p = Aci::default();
        let slot = p.env.clone();
        s.contribute(&PROVIDER, Arc::new(p) as Arc<dyn SandboxProvider>);
        s.on_start(move |ctx: Ctx| async move {
            let env = Env { net: wisp_kernel::services::net(&ctx)?, clock: ctx.clock()?, azure: azure_dir(), tick_ms: 3_000 };
            let _ = slot.set(env);
            Ok(())
        });
        Ok(())
    }
}
