//! wisp-sandbox-cloudflare: sandboxes on Cloudflare Containers in the user's own account, a `sandbox.provider` for
//! wisp.sandbox (ADR-0192 §6.2). wisp calls Cloudflare's API itself with the user's API token: no wrangler, no wisp
//! server in between. Setup uploads a small router Worker; each sandbox is one of its Durable Objects holding one
//! container, reached through the router at `…workers.dev/sb/<id>` (Cloudflare's TLS: no pin), started with nothing
//! secret, ended by the router at its deadline even when this computer is off.
//!
//! Nothing runs until the user adds a Cloudflare destination (behind `sandbox.byoc`, off by default).

mod client;
mod setup;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock};

use wisp_kernel::{BoxFuture, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_sandbox_api::provider::{
    BootstrapOut, CreateSpec, CreatedSandbox, DestConfig, DetectedConfig, FieldSpec, PROVIDER, ProviderCaps, ProviderMeta, ProviderStatus,
    RemoteSandbox, RemoteState, SandboxProvider, SetupIo,
};
use wisp_sandbox_cloudflare_core::{IMAGE, INSTANCE, router};

use client::{Cf, Env, Fail};
use setup::Made;

/// How long a new container has to pull its image and answer.
const BOOT_MS: u64 = 240_000;
/// How long the router may take to say a new container started.
const START_MS: i64 = 60_000;

/// Said beside a Cloudflare destination.
const BILLING: &str = "Needs the Workers Paid plan. Each sandbox's container is billed by Cloudflare while it runs; the router ends it at its deadline. Its disk is gone when it stops.";

#[derive(Debug, Default)]
pub struct CloudflarePlugin;

#[derive(Default)]
pub(crate) struct Containers {
    env: Arc<OnceLock<Env>>,
}

fn field(key: &str, label: &str, default: Option<&str>, help: &str) -> FieldSpec {
    FieldSpec {
        key: key.into(),
        label: label.into(),
        optional: true,
        default: default.map(str::to_owned),
        help: Some(help.into()),
        ..FieldSpec::default()
    }
}

/// The router no longer takes this token's secret: the token changed since setup.
fn router_fail(f: Fail) -> WireError {
    if f.http() == 401 {
        WireError::invalid("The router doesn't take this token's secret (the token changed?): set the destination up again.")
    } else {
        f.into()
    }
}

impl Containers {
    fn env(&self) -> Result<&Env> {
        self.env.get().ok_or_else(|| WireError::unavailable("Cloudflare sandboxes aren't ready yet."))
    }

    fn cf(&self, dest: &DestConfig) -> Result<(Cf, Made)> {
        let cf = self.env()?.client(dest)?;
        let m = Made::read(dest, &cf)?;
        Ok((cf, m))
    }

    async fn all(cf: &Cf, m: &Made) -> Result<Vec<RemoteSandbox>> {
        let v = cf.router(&m.account, "list the sandboxes", router::list(&m.router)).await.map_err(router_fail)?;
        Ok(router::parse_list(&v))
    }

    async fn remove(cf: &Cf, m: &Made, id: &str) -> Result<()> {
        if !router::ours(id) {
            return Err(WireError::invalid(format!("{id} isn't a wisp sandbox.")));
        }
        cf.router(&m.account, "delete the sandbox", router::remove(&m.router, id)).await.map_err(router_fail)?;
        Ok(())
    }

    /// Until the router says its container runs (its wisp's health is wisp.sandbox's own wait), or it ends.
    async fn wait(cf: &Cf, m: &Made, id: &str) -> Result<()> {
        let until = cf.env().now_ms().saturating_add(START_MS);
        loop {
            let v = cf.router(&m.account, "read the sandbox", router::state(&m.router, id)).await.map_err(router_fail)?;
            match router::parse_state(&v) {
                RemoteState::Running => return Ok(()),
                RemoteState::Gone => {
                    return Err(WireError::unavailable(
                        "The sandbox's container stopped as it started (is the image public on Docker Hub?).",
                    ));
                }
                _ => {}
            }
            if cf.env().now_ms() >= until {
                return Err(WireError::unavailable("Cloudflare didn't start the sandbox's container in time."));
            }
            cf.env().sleep().await;
        }
    }
}

impl SandboxProvider for Containers {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "cloudflare".into(),
            label: "Cloudflare Containers".into(),
            boot_timeout_ms: BOOT_MS,
            token_url: Some("https://dash.cloudflare.com/profile/api-tokens".into()),
            scopes: ["Workers Scripts: Edit", "Containers: Edit", "Account Settings: Read (to find the account)"]
                .map(str::to_owned)
                .to_vec(),
            fields: vec![
                FieldSpec { secret: true, optional: false, ..field("api_token", "API token", None, "A Cloudflare API token.") },
                field("account_id", "Account id", None, "Needed only when the token reaches more than one account."),
                field("image", "Image", Some(IMAGE), "A public Docker Hub image that runs `wisp serve`."),
                field("instance_type", "Size", Some(INSTANCE), "lite, basic, or standard-1 to standard-4."),
            ],
            caps: ProviderCaps { custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        // wrangler's sign-in is a secret: the token is always pasted
        Box::pin(async { Ok(None) })
    }

    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let note = Some(BILLING.to_owned());
            Ok(match self.cf(dest) {
                Ok((_, m)) => ProviderStatus { ready: true, message: format!("Router at {}.", m.router), note },
                Err(e) => ProviderStatus { ready: false, message: e.message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move { setup::bootstrap(&self.env()?.client(dest)?, dest, io).await })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let Ok((cf, m)) = self.cf(dest) else { return Ok(()) };
            let mut others = false;
            for s in Self::all(&cf, &m).await? {
                if s.host == dest.host {
                    Self::remove(&cf, &m, &s.id).await?;
                } else {
                    others = true;
                }
            }
            setup::teardown(&cf, &m, others).await;
            Ok(())
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move {
            let (cf, m) = self.cf(dest)?;
            let id = router::id_of(&spec.sandbox_id);
            cf.router(&m.account, "start the sandbox", router::create(&m.router, &spec, &dest.host)).await.map_err(router_fail)?;
            match Self::wait(&cf, &m, &id).await {
                Ok(()) => Ok(CreatedSandbox { endpoint: router::endpoint(&m.router, &id), id, tls_pin: None }),
                Err(e) => {
                    if let Err(d) = Self::remove(&cf, &m, &id).await {
                        tracing::warn!("sandbox-cloudflare: couldn't end a sandbox that didn't start: {}", d.message);
                    }
                    Err(e)
                }
            }
        })
    }

    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move {
            let (cf, m) = self.cf(dest)?;
            Self::all(&cf, &m).await
        })
    }

    fn remove<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let (cf, m) = self.cf(dest)?;
            Self::remove(&cf, &m, id).await
        })
    }

    fn probe<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            let (cf, m) = self.cf(dest)?;
            if !router::ours(id) {
                return Ok(RemoteState::Gone);
            }
            let v = cf.router(&m.account, "read the sandbox", router::state(&m.router, id)).await.map_err(router_fail)?;
            Ok(router::parse_state(&v))
        })
    }
}

impl Plugin for CloudflarePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let p = Containers::default();
        let slot = p.env.clone();
        s.contribute(&PROVIDER, Arc::new(p) as Arc<dyn SandboxProvider>);
        s.on_start(move |ctx: Ctx| async move {
            let _ = slot.set(Env { net: wisp_kernel::services::net(&ctx)?, clock: ctx.clock()?, tick_ms: 3_000 });
            Ok(())
        });
        Ok(())
    }
}
