//! What wisp.secrets gives other plugins through their points (ADR-0190): 1Password as `secrets.provider@1`, the
//! reader of vault references (`kernel.secrets.resolve@1`), the agent's `secret_request` tool (`mcp.tool@1`), a task's
//! given values in its run's environment (`runtime.run@1`), and those values hidden in its output (`runtime.redact@1`).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;
use wisp_kernel::services::{SECRET_RESOLVER, SecretResolver};
use wisp_kernel::{BoxFuture, Ctx, Result, Setup, WireError};
use wisp_mcp_api::{Audience, TOOL_POINT, ToolContribution, ToolText};
use wisp_runtime_api::TurnId;
use wisp_runtime_api::model::Session;
use wisp_runtime_api::points::{REDACT, RUN, Redact, RunPart};
use wisp_secrets_api::{self as api, AskArgs, Field, Item, PROVIDER, Provider, ProviderStatus, Vault};
use wisp_secrets_core as core;

use crate::op::{OnePassword, OpProvider};
use crate::{Slot, enabled, requests, state};

pub fn op_of(ctx: &Ctx) -> Arc<OnePassword> {
    Arc::new(OnePassword::new(ctx.clone()))
}

/// 1Password, once the plugin has started (its `op` runs through the kernel's proc service).
struct Op(Slot);

impl Op {
    fn get(&self) -> Result<OpProvider> {
        Ok(OpProvider(state(&self.0)?.op.clone()))
    }
}

fn gone<T: Send + 'static>(e: WireError) -> BoxFuture<'static, Result<T>> {
    Box::pin(async move { Err(e) })
}

impl Provider for Op {
    fn id(&self) -> &'static str {
        crate::op::ID
    }
    fn label(&self) -> &'static str {
        "1Password"
    }
    fn scheme(&self) -> &'static str {
        "op"
    }
    fn status(&self) -> BoxFuture<'static, ProviderStatus> {
        match self.get() {
            Ok(p) => p.status(),
            Err(e) => Box::pin(async move {
                ProviderStatus { id: crate::op::ID.into(), state: "failing".into(), message: e.message, ..Default::default() }
            }),
        }
    }
    fn resolve(&self, reference: &str) -> BoxFuture<'static, Result<String>> {
        self.get().map_or_else(gone, |p| p.resolve(reference))
    }
    fn vaults(&self) -> BoxFuture<'static, Result<Vec<Vault>>> {
        self.get().map_or_else(gone, |p| p.vaults())
    }
    fn items(&self, vault: &str) -> BoxFuture<'static, Result<Vec<Item>>> {
        self.get().map_or_else(gone, |p| p.items(vault))
    }
    fn fields(&self, vault: &str, item: &str) -> BoxFuture<'static, Result<Vec<Field>>> {
        self.get().map_or_else(gone, |p| p.fields(vault, item))
    }
}

/// `kernel.secrets.resolve@1`: a stored `op://…` read through its provider when a process starts. Off, nothing is read
/// (the reference goes as written, which no server takes as a key).
struct Resolver(Slot);

impl SecretResolver for Resolver {
    fn claims(&self, raw: &str) -> bool {
        core::reference_scheme(raw).is_some()
    }
    fn resolve(&self, raw: &str) -> Option<BoxFuture<'static, Result<String>>> {
        core::reference_scheme(raw)?;
        let st = state(&self.0).ok()?;
        if !enabled(&st.ctx) {
            return None;
        }
        let raw = raw.to_owned();
        Some(Box::pin(async move {
            let (_, value) = requests::read_reference(&st, &raw).await?;
            // hidden in every task's output from now on: a launch put it in some process's environment
            st.note_resolved(&raw, &value);
            Ok(value)
        }))
    }
}

/// `runtime.run@1`: a task's given values in its run's environment; its given references read again before a turn.
struct Run(Slot);

impl RunPart for Run {
    fn id(&self) -> &'static str {
        api::PLUGIN_ID
    }
    fn env(&self, session: &Session) -> BTreeMap<String, String> {
        match state(&self.0) {
            Ok(st) if enabled(&st.ctx) => requests::env_of(&st, session.id.as_str()),
            _ => BTreeMap::new(),
        }
    }
    fn ready(&self, session: &Session, _turn: Option<&TurnId>) -> BoxFuture<'static, std::result::Result<(), String>> {
        let (slot, task) = (self.0.clone(), session.id.as_str().to_owned());
        Box::pin(async move {
            if let Ok(st) = state(&slot)
                && enabled(&st.ctx)
            {
                requests::refresh(&st, &task).await;
            }
            Ok(())
        })
    }
}

/// `runtime.redact@1`: whatever a task was given, and every value read from a vault, never leaves its process.
struct Hide(Slot);

impl Redact for Hide {
    fn redact(&self, session_id: &str, line: &str) -> Option<String> {
        // hidden whether the switch is on or not: a value given before it went off must still never be kept
        state(&self.0).ok()?.hide(session_id, line)
    }
}

/// The request ends as `gone` when the agent's call is dropped before the answer (the harness gave up, the task
/// stopped): the card then says so instead of waiting forever.
struct GoneOnDrop(Option<(Arc<crate::State>, String)>);

impl Drop for GoneOnDrop {
    fn drop(&mut self) {
        if let Some((st, id)) = self.0.take()
            && let Ok(rt) = tokio::runtime::Handle::try_current()
        {
            rt.spawn(async move {
                let _ = requests::settle(&st, &id, api::state::GONE, 0).await;
            });
        }
    }
}

fn arg(args: &Value, k: &str) -> String {
    args.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

fn tool(slot: &Slot) -> ToolContribution {
    let shown = slot.clone();
    let slot = slot.clone();
    ToolContribution {
        tool: core::tool_def(),
        audience: Audience::Agent,
        read_only: false,
        capped_off: false,
        shown: Some(Arc::new(move |ctx: &Ctx| enabled(ctx) && shown.get().is_some())),
        run: Arc::new(move |ctx, call, tc| {
            let slot = slot.clone();
            Box::pin(async move {
                let err = |e: String| Ok(ToolText { text: None, error: Some(e) });
                let Some(task) = tc.session.clone() else { return err(format!("{} is a task's tool: no task here", api::TOOL)) };
                let st = state(&slot)?;
                let (name, reason) = (arg(&tc.args, "name"), arg(&tc.args, "reason"));
                let asked = match ctx.run::<api::AskCmd>(&call, AskArgs { task_id: task.clone(), name, reason }).await {
                    Ok(a) => a,
                    Err(e) => return err(e.message),
                };
                let mut guard = GoneOnDrop(Some((st.clone(), asked.id.clone())));
                let r = requests::wait(&st, &asked.id).await;
                guard.0 = None;
                let r = r?;
                let file = requests::file_of(&st.dir, &task, &r.name);
                Ok(ToolText { text: Some(core::tool_answer(&r.state, &r.name, &file.display().to_string())), error: None })
            })
        }),
    }
}

pub fn register(s: &mut Setup, slot: &Slot) {
    s.contribute(&PROVIDER, Arc::new(Op(slot.clone())) as Arc<dyn Provider>);
    s.contribute(&SECRET_RESOLVER, Arc::new(Resolver(slot.clone())) as Arc<dyn SecretResolver>);
    s.contribute(&TOOL_POINT, Arc::new(tool(slot)));
    s.contribute(&RUN, Arc::new(Run(slot.clone())) as Arc<dyn RunPart>);
    s.contribute(&REDACT, Arc::new(Hide(slot.clone())) as Arc<dyn Redact>);
}
