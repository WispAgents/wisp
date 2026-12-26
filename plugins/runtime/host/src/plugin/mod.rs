//! `impl Plugin`: wisp.runtime's commands, its v1 routes and its start (migrations, the list cache, turns
//! a crash left running). The runtime itself is built in `on_start`, once the store and proc services are
//! there; a command that arrives before answers `unavailable` (retry). One module per group of commands;
//! this one holds the slot, the `cmd!` macro and the order they register in.

use std::sync::{Arc, OnceLock};

use wisp_kernel::{CancellationToken, Manifest, Plugin, Result as WireResult, Setup, WireError};
use wisp_proc::Proc;
use wisp_store::Store;

use crate::repo::Repo;
use crate::runtime::Runtime;

/// When the harnesses not found at start are asked once more.
const SECOND_LOOK_MS: u64 = 60_000;
/// How long a sandbox works on what it was made for before it looks for its harnesses: every CLI started at once takes
/// over 9 s of a grid sandbox's 1.5 CPUs, just as the project is cloned and its first turn starts.
const SANDBOX_LOOK_MS: u64 = 20_000;

/// The plugin.
#[derive(Debug, Default)]
pub struct RuntimePlugin;

pub(crate) type Slot = Arc<OnceLock<Arc<Runtime>>>;

pub(crate) fn rt(slot: &Slot) -> WireResult<Arc<Runtime>> {
    slot.get().cloned().ok_or_else(|| WireError::unavailable("wisp.runtime is starting"))
}

/// Registers command `$cmd` with a handler over the started runtime.
macro_rules! cmd {
    ($s:expr, $slot:expr, $cmd:ty, |$rt:ident, $call:ident, $a:ident| $body:expr) => {{
        let slot = $slot.clone();
        $s.command::<$cmd, _, _>(move |_ctx, $call, $a| {
            let slot = slot.clone();
            async move {
                let $rt = $crate::plugin::rt(&slot)?;
                let _ = &$call;
                let out: crate::error::Result<_> = $body;
                out.map_err(wisp_kernel::WireError::from)
            }
        });
    }};
}

mod agent_message;
mod agent_task;
mod agent_tools;
mod create;
mod ctx_host;
mod edits;
mod folders;
mod more;
mod projects;
mod reads;
mod retention;
mod sessions;
mod specs;
mod task_files;
mod trial;

use ctx_host::{CtxHost, Runs, Tree};

/// A catalogue event for the fact this plugin owns (ADR-0021); never fails the command that caused it.
pub(crate) async fn track(ctx: &wisp_kernel::Ctx, event: &str, props: serde_json::Value) {
    let props = match props {
        serde_json::Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };
    if let Err(err) =
        ctx.run::<wisp_telemetry_api::Track>(&ctx.root_call(), wisp_telemetry_api::TrackArgs { event: event.into(), props }).await
    {
        tracing::warn!(error = %err.message, event, "runtime: telemetry.track");
    }
}

/// Registers every command; the `harnesses:` kind, for the start's detection.
fn commands(s: &mut Setup, slot: &Slot, look: &CancellationToken) -> Arc<wisp_resources_api::StoredKind> {
    let made_kinds = crate::kinds::register(s);
    let harness_kind = made_kinds.harness.clone();
    let project_kind = made_kinds.project.clone();
    let issue_projects: Arc<dyn wisp_issues_api::Projects> = Arc::new(crate::kinds::IssueProjects(project_kind.clone()));
    s.contribute(&wisp_issues_api::PROJECTS, issue_projects);
    let brief: Arc<dyn wisp_runtime_api::points::PromptPart> = Arc::new(crate::kinds::Brief);
    s.contribute(&wisp_runtime_api::points::PROMPT, brief);
    agent_task::setup(s, slot, made_kinds.project.clone(), made_kinds.team.clone());
    agent_message::setup(s, slot);
    create::create_and_follow_up(s, slot, made_kinds);
    trial::trial(s, slot);
    specs::specs(s, slot);
    edits::edits(s, slot);
    reads::reads(s, slot);
    reads::for_agents(s, slot);
    agent_tools::setup(s, slot);
    more::more(s, slot, harness_kind.clone(), project_kind, look.clone());
    crate::term::setup(s, slot);
    crate::group::setup(s);
    crate::watch::setup(s, slot);
    harness_kind
}

impl Plugin for RuntimePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> WireResult<()> {
        let slot: Slot = Arc::default();
        let look = CancellationToken::new();
        let harness_kind = commands(s, &slot, &look);
        s.route(crate::media::route(&slot));
        // My Stuff asks a task its title, its Full auto and the file Save to My Stuff copies
        task_files::provide(s, &slot);
        folders::provide(s, &slot);
        // who is under whom, for the kernel's agent-token scope (v1 edge case HTTP #3)
        s.contribute(&wisp_kernel::scope::TASKS, Arc::new(Tree(slot.clone())) as Arc<dyn wisp_kernel::scope::TaskTree>);
        // This computer's runs: each by the pid wisp spawned (audit I IS12)
        s.contribute(&wisp_machine_api::this_mac::RUNS, Arc::new(Runs(slot.clone())) as Arc<dyn wisp_machine_api::this_mac::LiveRuns>);
        // the turns running here keep a cloud box up (`GET /api/status`'s `live`, which the grid reads)
        s.contribute(&wisp_kernel::http::STATUS, Arc::new(ctx_host::Busy(slot.clone())) as Arc<dyn wisp_kernel::http::StatusPart>);
        // ADR-0183 §4: a wake-up scheduled on a task (the agent's `resume_later`, Send later) lets its process go
        let sl = slot.clone();
        s.on::<wisp_later_api::events::Added, _, _>(move |_ctx, e| {
            if let Some(rt) = sl.get() {
                rt.scheduled(&e.session_id);
            }
            async {}
        });
        s.on_start(move |ctx| async move {
            let store = ctx.service::<Store>()?;
            let proc = ctx.service::<Proc>()?;
            let clock = ctx.clock()?;
            crate::schema::install(&store).map_err(WireError::from)?;
            let host = Arc::new(CtxHost { ctx: ctx.clone() });
            let runtime = Runtime::new(Repo::new((*store).clone()), host, (*proc).clone(), clock);
            runtime.start().await.map_err(WireError::from)?;
            let _ = slot.set(runtime.clone());
            ctx.default_setting(crate::warm::KEEP_RUNNING_MAX, crate::warm::max_for(wisp_proc::total_memory()).into());
            let rt = runtime.clone();
            ctx.watch_setting(crate::warm::KEEP_RUNNING_MAX, move |_| rt.warm.trim(rt.keep_running_max()));
            // ADR-0183: switched off, every process parked for its task's next turn goes
            let rt = runtime.clone();
            ctx.watch_setting(crate::warm::KEEP_RUNNING, move |v| {
                if v.and_then(|v| v.as_bool()) == Some(false) {
                    rt.warm.cool_all();
                }
            });
            retention::retention(&ctx, &slot);
            let (c, open) = (ctx.clone(), look.clone());
            ctx.spawn(async move {
                c.up().await;
                if std::env::var("WISP_SANDBOX").is_ok_and(|v| v == "1")
                    && let Ok(clock) = c.clock()
                {
                    clock.sleep(SANDBOX_LOOK_MS).await;
                }
                open.cancel();
            });
            // the `harnesses` topic filled before anyone asks (ADR-0066): every harness `checking` at once, each as
            // its detect lands; off the start's way (a hung CLI takes 15 s)
            let rt = runtime.clone();
            runtime.host.spawn(Box::pin(async move {
                let first = more::detect(&rt, &harness_kind, &look, &wisp_runtime_api::commands::AgentsArgs::default()).await;
                // a CLI that didn't answer while wisp and everything else started (a busy machine: its `--version` past
                // its time limit) isn't left "Not found" until Re-check: each one not found is asked once more, a minute
                // on, past the probes' memo. One that isn't installed costs a PATH lookup.
                let missed: Vec<String> = first.into_iter().filter(|s| !s.available).map(|s| s.id).collect();
                if missed.is_empty() {
                    return;
                }
                rt.clock.sleep(SECOND_LOOK_MS).await;
                for id in missed {
                    more::detect(
                        &rt,
                        &harness_kind,
                        &look,
                        &wisp_runtime_api::commands::AgentsArgs { fresh: Some(id), ..wisp_runtime_api::commands::AgentsArgs::default() },
                    )
                    .await;
                }
            }));
            Ok(())
        });
        Ok(())
    }
}
