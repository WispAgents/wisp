//! wisp-sandbox-gcp: sandboxes on Cloud Run in the user's own Google Cloud project, a `sandbox.provider` for
//! wisp.sandbox (ADR-0192 §6.6). wisp calls Google's REST APIs itself with the user's service account key (or their
//! gcloud sign-in): no SDK, no gcloud run, no wisp server in between. Each sandbox is one always-on Cloud Run service
//! (gVisor), reached at its `*.run.app` HTTPS address, running as an account with no role, made with nothing secret.
//!
//! Nothing runs until the user adds a Google Cloud destination (behind `sandbox.byoc`, off by default).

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
use wisp_sandbox_gcp_core::{IMAGE, REGION, creds, run};

use client::{Env, Gcp, Tokens};
use setup::Made;

/// How long a new service has to deploy and answer (Cloud Run pulls the image first).
const BOOT_MS: u64 = 240_000;

/// Said beside a Google Cloud destination.
const BILLING: &str = "Each sandbox keeps one Cloud Run instance on, billed while it runs, until it's deleted. Past its deadline it stops working, but only wisp deletes it.";

#[derive(Debug, Default)]
pub struct GcpPlugin;

#[derive(Default)]
pub(crate) struct CloudRun {
    env: Arc<OnceLock<Env>>,
    tokens: Tokens,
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

impl CloudRun {
    fn env(&self) -> Result<&Env> {
        self.env.get().ok_or_else(|| WireError::unavailable("Google Cloud sandboxes aren't ready yet."))
    }

    async fn gcp(&self, dest: &DestConfig) -> Result<Gcp> {
        self.env()?.client(dest, &self.tokens).await
    }

    async fn services(&self, g: &Gcp) -> Result<Vec<run::Service>> {
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let v = g.send("list the sandboxes", run::list(&g.project, &g.region, page.as_deref())).await?;
            let (s, next) = run::parse_list(&v);
            out.extend(s);
            match next {
                Some(n) if out.len() < 2000 => page = Some(n),
                _ => return Ok(out),
            }
        }
    }

    async fn delete(g: &Gcp, name: &str) -> Result<()> {
        if !run::ours(&g.project, &g.region, name) {
            return Err(WireError::invalid(format!("{name} isn't a wisp sandbox in {} / {}.", g.project, g.region)));
        }
        match g.send("delete the sandbox", run::delete(name)).await {
            Ok(_) => Ok(()),
            Err(f) if f.gone() => Ok(()),
            Err(f) => Err(f.into()),
        }
    }

    /// Until the service is up at its address, or failed, or `until_ms` passes.
    async fn wait(g: &Gcp, name: &str, until_ms: i64) -> Result<String> {
        loop {
            match g.send("read the sandbox", run::get(name)).await {
                Ok(v) => {
                    if let Some(s) = run::parse_service(&v) {
                        match (s.state, s.failure) {
                            (RemoteState::Running, _) => return Ok(s.uri),
                            (_, Some(why)) => return Err(WireError::unavailable(format!("The sandbox's service didn't deploy: {why}"))),
                            _ => {}
                        }
                    }
                }
                // a moment after the create it may not be readable yet
                Err(f) if f.gone() => {}
                Err(f) => return Err(f.into()),
            }
            if g.env().now_ms() >= until_ms {
                return Err(WireError::unavailable("The sandbox's service didn't come up in time."));
            }
            g.env().sleep().await;
        }
    }
}

impl SandboxProvider for CloudRun {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "gcp".into(),
            label: "Google Cloud (Cloud Run)".into(),
            boot_timeout_ms: BOOT_MS,
            token_url: Some("https://console.cloud.google.com/iam-admin/serviceaccounts".into()),
            scopes: [
                "roles/run.admin",
                "roles/iam.serviceAccountAdmin (setup only: makes wisp-sandbox-runtime)",
                "roles/iam.serviceAccountUser on wisp-sandbox-runtime only",
                "roles/serviceusage.serviceUsageAdmin (setup only, if Cloud Run or IAM is off)",
            ]
            .map(str::to_owned)
            .to_vec(),
            fields: vec![
                field("project", "Project", None, "The project the sandboxes run in (the key's own unless named)."),
                FieldSpec { optional: false, ..field("region", "Region", Some(REGION), "Where they run, like europe-west1.") },
                FieldSpec {
                    secret: true,
                    ..field(
                        "service_account_json",
                        "Service account key",
                        None,
                        "Its JSON key file. Or use this computer's gcloud sign-in.",
                    )
                },
                field(
                    "adc",
                    "Use gcloud's sign-in",
                    None,
                    "true: sign in as `gcloud auth application-default login` did, instead of a key.",
                ),
                field(
                    "image",
                    "Image",
                    Some(IMAGE),
                    "The image each sandbox runs (Docker Hub or Artifact Registry; it must run `wisp serve`).",
                ),
            ],
            caps: ProviderCaps { custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        Box::pin(async move {
            let env = self.env()?;
            let Some(path) = env.adc_path() else { return Ok(None) };
            let Ok(text) = tokio::fs::read_to_string(&path).await else { return Ok(None) };
            let Ok(c) = creds::parse(&text) else { return Ok(None) };
            let (project, region) = env.gcloud_defaults().await;
            let Some(project) = project.or_else(|| c.project().map(str::to_owned)) else { return Ok(None) };
            let region = region.unwrap_or_else(|| REGION.into());
            let config = [("adc".to_owned(), json!(true)), ("project".to_owned(), json!(project)), ("region".to_owned(), json!(region))];
            Ok(Some(DetectedConfig {
                config: config.into_iter().collect(),
                found: Some(format!("gcloud sign-in, project {project} ({region})")),
            }))
        })
    }

    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let note = Some(BILLING.to_owned());
            Ok(match self.gcp(dest).await {
                Ok(g) => match Made::read(dest, &g) {
                    Ok(_) => ProviderStatus { ready: true, message: format!("Project {} in {}.", g.project, g.region), note },
                    Err(e) => ProviderStatus { ready: false, message: e.message, note },
                },
                Err(e) => ProviderStatus { ready: false, message: e.message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move { setup::bootstrap(&self.gcp(dest).await?, io).await })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let g = self.gcp(dest).await?;
            let mut others = false;
            for s in self.services(&g).await? {
                match s.remote() {
                    Some(r) if r.host == dest.host => Self::delete(&g, &s.name).await?,
                    Some(_) => others = true,
                    None => {}
                }
            }
            setup::teardown(&g, others).await;
            Ok(())
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move {
            let g = self.gcp(dest).await?;
            Made::read(dest, &g)?;
            let image = dest.str("image").map_or(IMAGE, str::trim);
            let started = g.env().now_ms();
            g.send("make the sandbox", run::create_service(&g.project, &g.region, &spec, image, &dest.host)).await?;
            let name = format!("{}/services/{}", run::parent(&g.project, &g.region), run::service_id(&spec.sandbox_id));
            let until = started.saturating_add(i64::try_from(BOOT_MS).unwrap_or(i64::MAX));
            match Self::wait(&g, &name, until).await {
                Ok(uri) => Ok(CreatedSandbox { id: name, endpoint: uri, tls_pin: None }),
                Err(e) => {
                    if let Err(d) = Self::delete(&g, &name).await {
                        tracing::warn!("sandbox-gcp: couldn't delete a service that didn't come up: {}", d.message);
                    }
                    Err(e)
                }
            }
        })
    }

    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move {
            let g = self.gcp(dest).await?;
            Ok(self.services(&g).await?.iter().filter_map(run::Service::remote).collect())
        })
    }

    fn remove<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { Self::delete(&self.gcp(dest).await?, id).await })
    }

    fn probe<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            let g = self.gcp(dest).await?;
            if !run::ours(&g.project, &g.region, id) {
                return Ok(RemoteState::Gone);
            }
            match g.send("read the sandbox", run::get(id)).await {
                Ok(v) => Ok(run::parse_service(&v).map_or(RemoteState::Gone, |s| s.state)),
                Err(f) if f.gone() => Ok(RemoteState::Gone),
                Err(f) => Err(f.into()),
            }
        })
    }
}

/// gcloud's config folder: `CLOUDSDK_CONFIG`, else `%APPDATA%\gcloud` on Windows, else `~/.config/gcloud`.
fn gcloud_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(d) = wisp_proc::var("CLOUDSDK_CONFIG") {
        return Some(PathBuf::from(d));
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("gcloud"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/gcloud"))
}

impl Plugin for GcpPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let p = CloudRun::default();
        let slot = p.env.clone();
        s.contribute(&PROVIDER, Arc::new(p) as Arc<dyn SandboxProvider>);
        s.on_start(move |ctx: Ctx| async move {
            let env = Env { net: wisp_kernel::services::net(&ctx)?, clock: ctx.clock()?, gcloud: gcloud_dir(), tick_ms: 3_000 };
            let _ = slot.set(env);
            Ok(())
        });
        Ok(())
    }
}
