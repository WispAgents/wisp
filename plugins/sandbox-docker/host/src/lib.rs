//! wisp-sandbox-docker: sandboxes in Docker (or Podman) on this computer, a `sandbox.provider` for wisp.sandbox
//! (ADR-0192 §6.1). Each box is one container on the `wisp-sandboxes` bridge, its wisp published on 127.0.0.1 only;
//! the argv and what the engine prints back are `wisp-sandbox-docker-core`'s. Nothing runs until the user adds a
//! Docker destination (behind `sandbox.byoc`, off by default).
//!
//! On macOS and Windows the engine runs in a VM whose gateway reaches this computer: such a destination is "a clean
//! environment, not isolation" (§3.5), said in its status, and its boxes start with the best-effort host firewall.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};
use wisp_kernel::{BoxFuture, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_proc::{ExecOpts, ExecResult, Proc};
use wisp_sandbox_api::provider::{
    BootstrapOut, CreateSpec, CreatedSandbox, DestConfig, DetectedConfig, FieldSpec, LastWords, PROVIDER, ProviderCaps, ProviderMeta,
    ProviderStatus, RemoteSandbox, RemoteState, SandboxProvider, SetupIo, StepState,
};
use wisp_sandbox_docker_core as core;
use wisp_sandbox_docker_core::{Engine, RunOpts, Runtime};

/// A pull can be slow on a first setup; everything else answers in seconds.
const PULL: Duration = Duration::from_secs(15 * 60);
const QUICK: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct DockerPlugin;

#[derive(Default)]
struct Docker {
    ctx: Arc<OnceLock<Ctx>>,
}

fn engine(dest: &DestConfig) -> Engine {
    Engine::from_config(dest.str("engine"))
}

/// The engine's own words, short: the last line of what it said on stderr.
fn said(r: &ExecResult) -> String {
    let e = r.stderr_text();
    let line = e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    line.chars().take(300).collect()
}

impl Docker {
    fn proc(&self) -> Result<Proc> {
        let ctx = self.ctx.get().ok_or_else(|| WireError::unavailable("Docker isn't ready yet."))?;
        Ok(ctx.service::<Proc>()?.as_ref().clone())
    }

    /// `bin args`, its result whatever the exit; a missing engine is an error naming it.
    async fn exec(&self, e: Engine, args: Vec<String>, timeout: Duration) -> Result<ExecResult> {
        let proc = self.proc()?;
        let opts = ExecOpts { timeout: Some(timeout), ..ExecOpts::default() };
        let r = proc
            .exec(e.bin(), &args, opts)
            .await
            .map_err(|err| WireError::unavailable(format!("{} isn't installed or can't be run here: {err}", e.label())))?;
        if r.timed_out {
            return Err(WireError::unavailable(format!("{} didn't answer in {}s.", e.label(), timeout.as_secs())));
        }
        Ok(r)
    }

    /// `bin args` that must succeed: its stdout.
    async fn ok(&self, e: Engine, args: Vec<String>, timeout: Duration) -> Result<String> {
        let what = args.first().cloned().unwrap_or_default();
        let r = self.exec(e, args, timeout).await?;
        if r.exit.success() { Ok(r.stdout_text()) } else { Err(WireError::unavailable(format!("{} {what} failed: {}", e.bin(), said(&r)))) }
    }

    async fn version(&self, e: Engine) -> Result<String> {
        let out = self.ok(e, args(&["version", "--format", "{{.Server.Version}}"]), QUICK).await?;
        Ok(out.trim().to_owned())
    }

    async fn runsc(&self, e: Engine) -> bool {
        self.ok(e, args(&["info", "--format", "{{json .Runtimes}}"]), QUICK).await.is_ok_and(|o| core::has_runsc(&o))
    }

    async fn remove_id(&self, e: Engine, id: &str) -> Result<()> {
        let r = self.exec(e, args(&["rm", "-f", "-v", id]), QUICK).await?;
        if r.exit.success() || core::no_such(&r.stderr_text()) {
            Ok(())
        } else {
            Err(WireError::unavailable(format!("{} couldn't delete {id}: {}", e.label(), said(&r))))
        }
    }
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

impl SandboxProvider for Docker {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "docker".into(),
            label: "Docker".into(),
            local: true,
            boot_timeout_ms: 90_000,
            fields: vec![
                field("engine", "Engine", Some("docker"), "docker or podman"),
                field("image", "Image", Some(core::IMAGE), "The image each sandbox runs (it must run `wisp serve`)."),
                field("runtime", "Runtime", None, "runsc (gVisor) or runc; runsc when the engine has it."),
            ],
            caps: ProviderCaps { persistent_disk: true, custom_image: true, ..ProviderCaps::default() },
            ..ProviderMeta::default()
        }
    }

    fn detect(&self) -> BoxFuture<'_, Result<Option<DetectedConfig>>> {
        Box::pin(async move {
            for e in [Engine::Docker, Engine::Podman] {
                if let Ok(v) = self.version(e).await
                    && !v.is_empty()
                {
                    let config = [("engine".to_owned(), json!(e.bin()))].into_iter().collect();
                    return Ok(Some(DetectedConfig { config, found: Some(format!("{} {v}", e.label())) }));
                }
            }
            Ok(None)
        })
    }

    fn status<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<ProviderStatus>> {
        Box::pin(async move {
            let e = engine(dest);
            let note = core::note_for(std::env::consts::OS).map(str::to_owned);
            Ok(match self.version(e).await {
                Ok(v) => ProviderStatus { ready: true, message: format!("{} {v} is running.", e.label()), note },
                Err(err) => ProviderStatus { ready: false, message: err.message, note },
            })
        })
    }

    fn bootstrap<'a>(&'a self, dest: &'a DestConfig, io: &'a dyn SetupIo) -> BoxFuture<'a, Result<BootstrapOut>> {
        Box::pin(async move {
            let e = engine(dest);
            io.step("engine", "Engine", StepState::Run, None);
            match self.version(e).await {
                Ok(v) => io.step("engine", "Engine", StepState::Done, Some(&format!("{} {v}", e.label()))),
                Err(err) => {
                    io.step("engine", "Engine", StepState::Failed, Some(&err.message));
                    return Err(err);
                }
            }
            let image = dest.str("image").filter(|s| !s.trim().is_empty()).unwrap_or(core::IMAGE).to_owned();
            io.step("image", "Image", StepState::Run, Some(&image));
            if let Err(err) = self.ok(e, vec!["pull".into(), image.clone()], PULL).await {
                io.step("image", "Image", StepState::Failed, Some(&err.message));
                return Err(err);
            }
            io.step("image", "Image", StepState::Done, Some(&image));
            io.step("network", "Network", StepState::Run, Some(core::NETWORK));
            let r = self.exec(e, core::network_args(e), QUICK).await?;
            if !r.exit.success() && !core::already_exists(&r.stderr_text()) {
                let why = said(&r);
                io.step("network", "Network", StepState::Failed, Some(&why));
                return Err(WireError::unavailable(format!("{} couldn't make the {} network: {why}", e.label(), core::NETWORK)));
            }
            io.step("network", "Network", StepState::Done, Some(core::NETWORK));
            let runsc = self.runsc(e).await;
            Ok(BootstrapOut { state: json!({ "image": image, "network": core::NETWORK, "runsc": runsc }) })
        })
    }

    fn teardown<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let e = engine(dest);
            for s in self.list(dest).await? {
                if s.host == dest.host {
                    self.remove_id(e, &s.id).await?;
                }
            }
            // another destination (or another computer's boxes) may still use the network: then it stays
            let _ = self.exec(e, args(&["network", "rm", core::NETWORK]), QUICK).await;
            Ok(())
        })
    }

    fn create<'a>(&'a self, dest: &'a DestConfig, spec: CreateSpec) -> BoxFuture<'a, Result<CreatedSandbox>> {
        Box::pin(async move {
            let e = engine(dest);
            let has_runsc = dest.bootstrap_state.get("runsc").and_then(Value::as_bool).unwrap_or(false);
            let image = dest
                .bootstrap_state
                .get("image")
                .and_then(Value::as_str)
                .or_else(|| dest.str("image"))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(core::IMAGE)
                .to_owned();
            let o = RunOpts {
                image,
                runtime: Runtime::pick(dest.str("runtime"), has_runsc),
                block_host: core::desktop_engine(std::env::consts::OS),
                engine: e,
            };
            let out = self.ok(e, core::run_args(&spec, &o), PULL).await?;
            let id = out.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_owned();
            if id.is_empty() {
                return Err(WireError::unavailable(format!("{} made no container.", e.label())));
            }
            let port =
                self.ok(e, vec!["port".into(), id.clone(), format!("{}/tcp", core::PORT)], QUICK).await.map(|o| core::parse_port(&o));
            match port {
                Ok(Some(p)) => Ok(CreatedSandbox { id, endpoint: core::endpoint(p), tls_pin: None }),
                other => {
                    let _ = self.remove_id(e, &id).await;
                    Err(match other {
                        Err(err) => err,
                        _ => WireError::unavailable(format!("{} published no loopback port for the sandbox.", e.label())),
                    })
                }
            }
        })
    }

    fn list<'a>(&'a self, dest: &'a DestConfig) -> BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
        Box::pin(async move {
            let filter = format!("label={}", core::MANAGED);
            let out = self.ok(engine(dest), args(&["ps", "-a", "--filter", &filter, "--format", "{{json .}}"]), QUICK).await?;
            Ok(core::parse_ps(&out))
        })
    }

    fn remove<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { self.remove_id(engine(dest), id).await })
    }

    fn probe<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, Result<RemoteState>> {
        Box::pin(async move {
            let e = engine(dest);
            let r = self.exec(e, args(&["inspect", "-f", "{{.State.Status}}", id]), QUICK).await?;
            if r.exit.success() {
                Ok(core::state_of(&r.stdout_text()))
            } else if core::no_such(&r.stderr_text()) {
                Ok(RemoteState::Gone)
            } else {
                Err(WireError::unavailable(format!("{} couldn't say how {id} is: {}", e.label(), said(&r))))
            }
        })
    }

    fn last_words<'a>(&'a self, dest: &'a DestConfig, id: &'a str) -> BoxFuture<'a, LastWords> {
        Box::pin(async move {
            let e = engine(dest);
            let how = self.ok(e, args(&["inspect", "-f", "{{.State.OOMKilled}} {{.State.ExitCode}}", id]), QUICK).await.unwrap_or_default();
            let log = self.exec(e, args(&["logs", "--tail", "1000", id]), QUICK).await;
            // wisp's own log is on stderr, its greeting on stdout
            let log = log.ok().filter(|r| r.exit.success()).map(|r| r.stdout_text() + &r.stderr_text()).unwrap_or_default();
            LastWords { why: core::ended(&how), log }
        })
    }
}

impl Plugin for DockerPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let d = Docker::default();
        let slot = d.ctx.clone();
        s.contribute(&PROVIDER, Arc::new(d) as Arc<dyn SandboxProvider>);
        s.on_start(move |ctx| async move {
            let _ = slot.set(ctx);
            Ok(())
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        let m = DockerPlugin.manifest();
        assert_eq!(m.id, "wisp.sandbox-docker");
    }

    #[test]
    fn docker_is_a_local_provider_with_no_secret_field() {
        let m = Docker::default().meta();
        assert_eq!((m.id.as_str(), m.local), ("docker", true));
        assert!(m.fields.iter().all(|f| !f.secret && f.optional));
        assert!(!m.caps.browser, "a browser needs gVisor's isolation, decided per box, not promised");
    }
}
