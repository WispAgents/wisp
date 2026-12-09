//! wisp-sandbox-vercel: sandboxes on Vercel Sandbox in the user's own Vercel team, a `sandbox.provider` for
//! wisp.sandbox (ADR-0192 §6.3). wisp calls Vercel's REST API itself with the user's access token: no SDK, no CLI, no
//! wisp server in between. Each sandbox is a Firecracker microVM that installs and runs this wisp's exact version,
//! reached at its `*.vercel.run` HTTPS address, started with nothing secret, ended by Vercel at its deadline.
//!
//! Nothing runs until the user adds a Vercel destination (behind `sandbox.byoc`, off by default).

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
use wisp_sandbox_vercel_core::{IMAGE, PROJECT, sandbox};

use client::{Env, Vercel};
use setup::Made;

/// How long a new sandbox has to start, install wisp and answer.
const BOOT_MS: u64 = 240_000;
/// The wisp the sandbox installs: this one's version, so host and box speak the same protocol.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Said beside a Vercel destination.
const BILLING: &str = "Each sandbox is billed by Vercel for its active CPU and memory while it runs. Vercel ends it at its deadline (45 minutes at most on Hobby, 5 hours otherwise).";

#[derive(Debug, Default)]
pub struct VercelPlugin;

#[derive(Default)]
pub(crate) struct VercelSandbox {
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

impl VercelSandbox {
    fn env(&self) -> Result<&Env> {
        self.env.get().ok_or_else(|| WireError::unavailable("Vercel sandboxes aren't ready yet."))
    }

    fn vercel(&self, dest: &DestConfig) -> Result<Vercel> {
        self.env()?.client(dest)
    }

    async fn all(v: &Vercel, m: &Made) -> Result<Vec<sandbox::Sandbox>> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let page = v.send("list the sandboxes", sandbox::list(&v.scope, &m.project_id, cursor.as_deref())).await?;
            let (found, next) = sandbox::parse_list(&page);
            out.extend(found);
            match next {
                Some(next) if out.len() < 2000 && Some(&next) != cursor.as_ref() => cursor = Some(next),
                _ => return Ok(out),
            }
        }
    }

    async fn delete(v: &Vercel, m: &Made, name: &str) -> Result<()> {
        if !sandbox::ours(name) {
            return Err(WireError::invalid(format!("{name} isn't a wisp sandbox.")));
        }
        match v.send("delete the sandbox", sandbox::delete(&v.scope, &m.project_id, name)).await {
            Ok(_) => Ok(()),
            Err(f) if f.gone() => Ok(()),
            Err(f) => Err(f.into()),
        }
    }

    /// Until its session runs (its address known), or it ends, or `until_ms` passes.
    async fn wait(v: &Vercel, m: &Made, mut s: sandbox::Sandbox, until_ms: i64) -> Result<(String, String)> {
        loop {
            match s.state {
                RemoteState::Gone => return Err(WireError::unavailable(format!("The Vercel sandbox ended as it started ({}).", s.status))),
                RemoteState::Running if !s.session.is_empty() => {
                    let url = s.url.ok_or_else(|| WireError::unavailable("Vercel gave no address for wisp's port."))?;
                    return Ok((s.session, url));
                }
                _ => {}
            }
            if v.env().now_ms() >= until_ms {
                return Err(WireError::unavailable("The Vercel sandbox didn't start in time."));
            }
            v.env().sleep().await;
            let got = v.send("read the sandbox", sandbox::get(&v.scope, &m.project_id, &s.name)).await?;
            let url = s.url.take();
            s = sandbox::parse(&got).ok_or_else(|| WireError::unavailable("Vercel answered no sandbox."))?;
            // a read may leave the routes out: keep what the create said
            s.url = s.url.or(url);
        }
    }

    async fn up(v: &Vercel, m: &Made, spec: &CreateSpec, s: sandbox::Sandbox) -> Result<String> {
        let until = v.env().now_ms().saturating_add(i64::try_from(BOOT_MS).unwrap_or(i64::MAX));
        let (session, url) = Self::wait(v, m, s, until).await?;
        v.send("start wisp in the sandbox", sandbox::start(&v.scope, &session, spec, VERSION)).await?;
        Ok(url)
    }
}

impl SandboxProvider for VercelSandbox {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "vercel".into(),
            label: "Vercel Sandbox".into(),
            boot_timeout_ms: BOOT_MS,
            token_url: Some("https://vercel.com/account/settings/tokens".into()),
            scopes: vec!["An access token scoped to the team the sandboxes run in".into()],
            fields: vec![
                FieldSpec { secret: true, optional: false, ..field("token", "Access token", None, "A Vercel access token.") },
                field("team", "Team", None, "The team's id (team_…) or slug; the token's own account if empty."),
                field("project", "Project", Some(PROJECT), "The project sandboxes belong to; setup makes it if it isn't there."),
                field("image", "Image", Some(IMAGE), "A Vercel Container Registry image; wisp is installed in it unless it has `wisp`."),
            ],
            caps: ProviderCaps { custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        // the Vercel CLI's sign-in is a secret: the token is always pasted
        Box::pin(async { Ok(None) })
    }

    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let note = Some(BILLING.to_owned());
            Ok(match self.vercel(dest).and_then(|v| Made::read(dest, &v).map(|m| (v, m))) {
                Ok((v, m)) => ProviderStatus {
                    ready: true,
                    message: format!("Project {}; sandboxes run at most {} min.", v.project, m.max_ms / 60_000),
                    note,
                },
                Err(e) => ProviderStatus { ready: false, message: e.message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move { setup::bootstrap(&self.vercel(dest)?, io).await })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let v = self.vercel(dest)?;
            let Ok(m) = Made::read(dest, &v) else { return Ok(()) };
            for s in Self::all(&v, &m).await? {
                if s.remote().is_some_and(|r| r.host == dest.host) {
                    Self::delete(&v, &m, &s.name).await?;
                }
            }
            Ok(())
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move {
            let v = self.vercel(dest)?;
            let m = Made::read(dest, &v)?;
            let image = dest.str("image").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(IMAGE);
            let timeout = sandbox::timeout_ms(spec.deadline_ms, v.env().now_ms(), m.max_ms);
            let made = v.send("make the sandbox", sandbox::create(&v.scope, &m.project_id, &spec, image, &dest.host, timeout)).await?;
            let s = sandbox::parse(&made).ok_or_else(|| WireError::unavailable("Vercel answered no sandbox."))?;
            let name = s.name.clone();
            match Self::up(&v, &m, &spec, s).await {
                Ok(url) => Ok(CreatedSandbox { id: name, endpoint: url, tls_pin: None }),
                Err(e) => {
                    if let Err(d) = Self::delete(&v, &m, &name).await {
                        tracing::warn!("sandbox-vercel: couldn't delete a sandbox that didn't come up: {}", d.message);
                    }
                    Err(e)
                }
            }
        })
    }

    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move {
            let v = self.vercel(dest)?;
            let m = Made::read(dest, &v)?;
            Ok(Self::all(&v, &m).await?.iter().filter_map(sandbox::Sandbox::remote).collect())
        })
    }

    fn remove<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let v = self.vercel(dest)?;
            let m = Made::read(dest, &v)?;
            Self::delete(&v, &m, id).await
        })
    }

    fn probe<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            let v = self.vercel(dest)?;
            let m = Made::read(dest, &v)?;
            if !sandbox::ours(id) {
                return Ok(RemoteState::Gone);
            }
            match v.send("read the sandbox", sandbox::get(&v.scope, &m.project_id, id)).await {
                Ok(a) => Ok(sandbox::parse(&a).map_or(RemoteState::Gone, |s| s.state)),
                Err(f) if f.gone() => Ok(RemoteState::Gone),
                Err(f) => Err(f.into()),
            }
        })
    }
}

impl Plugin for VercelPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let p = VercelSandbox::default();
        let slot = p.env.clone();
        s.contribute(&PROVIDER, Arc::new(p) as Arc<dyn SandboxProvider>);
        s.on_start(move |ctx: Ctx| async move {
            let _ = slot.set(Env { net: wisp_kernel::services::net(&ctx)?, clock: ctx.clock()?, tick_ms: 3_000 });
            Ok(())
        });
        Ok(())
    }
}
