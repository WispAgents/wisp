//! wisp-sandbox-sbx: sandboxes in Docker Sandboxes (`sbx`) on this computer, a `sandbox.provider` for wisp.sandbox
//! (ADR-0192). Each sandbox is one sbx microVM from an agent kit (Docker's `claude` unless the destination says), with
//! no workspace, skills store or MCP server of this computer's in it, its wisp published on 127.0.0.1 only. The argv
//! and what sbx prints back are `wisp-sandbox-sbx-core`'s.
//!
//! A sandbox runs while an `sbx exec` session is open, so its `wisp serve` is one, started detached from this wisp (it
//! outlives a restart of this wisp, as a Docker container does) and ended with `sbx rm`. Nothing runs until the user
//! adds a Docker Sandboxes destination (behind `sandbox.byoc`, off by default).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::json;
use wisp_kernel::{BoxFuture, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_proc::{ExecOpts, ExecResult, Proc, ProcError, SpawnOpts};
use wisp_sandbox_api::provider::{
    BootstrapOut, CreateSpec, CreatedSandbox, DestConfig, DetectedConfig, FieldSpec, PROVIDER, ProviderCaps, ProviderMeta, ProviderStatus,
    RemoteSandbox, RemoteState, SandboxProvider, SetupIo, StepState,
};
use wisp_sandbox_sbx_core as core;
use wisp_sandbox_sbx_core::{BIN, CreateOpts};

/// A first create pulls the kit (hundreds of MB); everything else answers in seconds.
const PULL: Duration = Duration::from_secs(15 * 60);
/// Putting this wisp's release in a new sandbox (a ~60 MB download, once per sandbox).
const INSTALL: Duration = Duration::from_secs(5 * 60);
const QUICK: Duration = Duration::from_secs(30);
/// The release a sandbox runs: this wisp's own.
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Default)]
pub struct SbxPlugin;

/// A Linux wisp on this computer to put in each sandbox in place of the release (`sbx cp`): for trying an unreleased
/// build end to end, whose sandbox-side code (the claim, the bearer) no release has yet. Unset, the release it is.
pub const LOCAL_WISP: &str = "WISP_SANDBOX_LINUX_WISP";

#[derive(Default)]
pub(crate) struct Sbx {
    proc: Arc<OnceLock<Proc>>,
    /// [`LOCAL_WISP`], read once when the plugin is set up
    local: Option<String>,
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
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

fn said(r: &ExecResult) -> String {
    core::said(&r.stderr_text())
}

/// A free port on 127.0.0.1 for a new sandbox's wisp (sbx keeps a port it was given across a restart; one it picks
/// itself changes).
async fn free_port() -> Result<u16> {
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| WireError::unavailable(format!("No free port on 127.0.0.1 for the sandbox: {e}")))?;
    l.local_addr().map(|a| a.port()).map_err(|e| WireError::unavailable(e.to_string()))
}

impl Sbx {
    #[cfg(test)]
    pub(crate) fn with(proc: Proc) -> Self {
        let s = Self::default();
        let _ = s.proc.set(proc);
        s
    }

    #[cfg(test)]
    pub(crate) fn with_local(proc: Proc, local: &str) -> Self {
        let s = Self { local: Some(local.to_owned()), ..Self::default() };
        let _ = s.proc.set(proc);
        s
    }

    /// This wisp's release in the sandbox, or the Linux build [`LOCAL_WISP`] names.
    async fn put_wisp(&self, name: &str) -> Result<()> {
        match &self.local {
            Some(local) => {
                self.ok(core::copy_args(name, local), INSTALL).await?;
                self.ok(core::place_args(name, VERSION), QUICK).await.map(drop)
            }
            None => self.ok(core::install_args(name, VERSION), INSTALL).await.map(drop),
        }
    }

    fn proc(&self) -> Result<Proc> {
        self.proc.get().cloned().ok_or_else(|| WireError::unavailable("Docker Sandboxes aren't ready yet."))
    }

    /// `sbx args`, its result whatever the exit; sbx missing is an error saying how to get it.
    async fn exec(&self, args: Vec<String>, timeout: Duration) -> Result<ExecResult> {
        let opts = ExecOpts { timeout: Some(timeout), ..ExecOpts::default() };
        let r = self.proc()?.exec(BIN, &args, opts).await.map_err(|e| match e {
            ProcError::NotFound(_) => {
                WireError::unavailable("Docker Sandboxes (sbx) isn't installed: https://docs.docker.com/ai/sandboxes/get-started/")
            }
            e => WireError::unavailable(format!("sbx can't be run here: {e}")),
        })?;
        if r.timed_out {
            return Err(WireError::unavailable(format!("sbx didn't answer in {}s.", timeout.as_secs())));
        }
        Ok(r)
    }

    /// `sbx args` that must succeed: its stdout.
    async fn ok(&self, args: Vec<String>, timeout: Duration) -> Result<String> {
        let what = args.first().cloned().unwrap_or_default();
        let r = self.exec(args, timeout).await?;
        if r.exit.success() { Ok(r.stdout_text()) } else { Err(WireError::unavailable(format!("sbx {what} failed: {}", said(&r)))) }
    }

    async fn version(&self) -> Result<String> {
        let out = self.ok(args(&["version"]), QUICK).await?;
        Ok(core::parse_version(&out).unwrap_or("").to_owned())
    }

    /// Signed in, its daemon up, its network policy chosen: what every sandbox needs first.
    async fn ready(&self) -> Result<()> {
        self.ok(args(&["ls", "--json"]), QUICK).await?;
        let r = self.exec(args(&["policy", "ls", "--json"]), QUICK).await?;
        if r.exit.success() {
            Ok(())
        } else if core::no_policy(&r.stderr_text()) {
            Err(WireError::invalid(
                "Choose Docker Sandboxes' network policy first: sbx policy init balanced (Docker's suggestion: AI services and package registries).",
            ))
        } else {
            Err(WireError::unavailable(format!("sbx policy ls failed: {}", said(&r))))
        }
    }

    async fn remove_name(&self, name: &str) -> Result<()> {
        if !core::ours(name) {
            return Err(WireError::invalid(format!("{name} isn't a wisp sandbox.")));
        }
        let r = self.exec(args(&["rm", "--force", name]), QUICK).await?;
        if r.exit.success() || core::not_found(&r.stderr_text()) {
            Ok(())
        } else {
            Err(WireError::unavailable(format!("sbx couldn't remove {name}: {}", said(&r))))
        }
    }

    /// Ends a sandbox that didn't come up, saying so when that fails too.
    async fn undo(&self, name: &str) {
        if let Err(e) = self.remove_name(name).await {
            tracing::warn!("sandbox-sbx: couldn't remove {name}, which didn't start: {}", e.message);
        }
    }

    async fn make(&self, dest: &DestConfig, spec: &CreateSpec) -> Result<CreatedSandbox> {
        let name = core::name(&dest.host, &spec.sandbox_id)
            .ok_or_else(|| WireError::invalid(format!("{} isn't a sandbox id this provider can name.", spec.sandbox_id)))?;
        let agent = core::agent_ok(dest.str("agent").unwrap_or(core::AGENT)).map_err(WireError::invalid)?.to_owned();
        if !core::version_ok(VERSION) {
            return Err(WireError::internal(format!("{VERSION} isn't a release a sandbox can fetch.")));
        }
        let port = free_port().await?;
        let o = CreateOpts { agent, image: dest.str("image").map(str::to_owned), port };
        self.ok(core::create_args(&name, spec, &o), PULL).await?;
        let started = async {
            self.put_wisp(&name)
                .await
                .map_err(|e| WireError::unavailable(format!("Couldn't put wisp {VERSION} in the sandbox: {}", e.message)))?;
            // the session the sandbox lives while: detached, so it outlives this wisp; `sbx rm` ends it
            let opts = SpawnOpts { no_stdin: true, ..SpawnOpts::default() };
            self.proc()?
                .spawn_detached(BIN, &core::serve_args(&name, spec, VERSION), opts)
                .map_err(|e| WireError::unavailable(format!("Couldn't start wisp in the sandbox: {e}")))?;
            Ok::<_, WireError>(())
        };
        match started.await {
            Ok(()) => Ok(CreatedSandbox { id: name, endpoint: core::endpoint(port), tls_pin: None }),
            Err(e) => {
                self.undo(&name).await;
                Err(e)
            }
        }
    }
}

impl SandboxProvider for Sbx {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "sbx".into(),
            label: "Docker Sandboxes".into(),
            local: true,
            // the kit is pulled and wisp fetched in `create`: after it, only `wisp serve` starting
            boot_timeout_ms: 120_000,
            token_url: Some("https://docs.docker.com/ai/sandboxes/get-started/".into()),
            fields: vec![
                field(
                    "agent",
                    "Agent kit",
                    Some(core::AGENT),
                    "Docker's kit each sandbox starts from: claude, codex, copilot, opencode, shell…",
                ),
                field("image", "Image", None, "An image in place of the kit's own (sbx create -t)."),
            ],
            caps: ProviderCaps { persistent_disk: true, custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        Box::pin(async move {
            Ok(match self.version().await {
                Ok(v) if !v.is_empty() => {
                    Some(DetectedConfig { config: std::collections::BTreeMap::new(), found: Some(format!("Docker Sandboxes {v}")) })
                }
                _ => None,
            })
        })
    }

    fn status<'a>(&'a self, _dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let note = Some(core::NOTE.to_owned());
            Ok(match self.ready().await {
                Ok(()) => ProviderStatus { ready: true, message: "Docker Sandboxes is ready.".into(), note },
                Err(e) => ProviderStatus { ready: false, message: e.message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move {
            let step = |r: Result<String>, id: &str, label: &str| match r {
                Ok(d) => {
                    io.step(id, label, StepState::Done, Some(&d));
                    Ok(())
                }
                Err(e) => {
                    io.step(id, label, StepState::Failed, Some(&e.message));
                    Err(e)
                }
            };
            io.step("sbx", "Docker Sandboxes", StepState::Run, None);
            step(self.version().await.map(|v| format!("sbx {v}")), "sbx", "Docker Sandboxes")?;
            io.step("ready", "Signed in, network policy", StepState::Run, None);
            step(self.ready().await.map(|()| "ready".to_owned()), "ready", "Signed in, network policy")?;
            let agent = core::agent_ok(dest.str("agent").unwrap_or(core::AGENT)).map_err(WireError::invalid)?;
            Ok(BootstrapOut { state: json!({ "agent": agent }) })
        })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            for s in self.list(dest).await? {
                if s.host == dest.host {
                    self.remove_name(&s.id).await?;
                }
            }
            Ok(())
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move { self.make(dest, &spec).await })
    }

    fn list<'a>(&'a self, _dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move { Ok(core::parse_ls(&self.ok(args(&["ls", "--json"]), QUICK).await?)) })
    }

    fn remove<'a>(&'a self, _dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { self.remove_name(id).await })
    }

    fn probe<'a>(&'a self, _dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            if !core::ours(id) {
                return Ok(RemoteState::Gone);
            }
            let r = self.exec(args(&["inspect", id, "--json"]), QUICK).await?;
            if r.exit.success() {
                Ok(core::parse_inspect(&r.stdout_text()))
            } else if core::not_found(&r.stderr_text()) {
                Ok(RemoteState::Gone)
            } else {
                Err(WireError::unavailable(format!("sbx couldn't say how {id} is: {}", said(&r))))
            }
        })
    }
}

impl Plugin for SbxPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let local = std::env::var(LOCAL_WISP).ok().filter(|p| !p.trim().is_empty());
        if let Some(p) = &local {
            tracing::warn!(path = %p, "sandbox-sbx: each sandbox gets the Linux wisp {LOCAL_WISP} names, not the release");
        }
        let p = Sbx { local, ..Sbx::default() };
        let slot = p.proc.clone();
        s.contribute(&PROVIDER, Arc::new(p) as Arc<dyn SandboxProvider>);
        s.on_start(move |ctx: Ctx| async move {
            let _ = slot.set(ctx.service::<Proc>()?.as_ref().clone());
            Ok(())
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests;
