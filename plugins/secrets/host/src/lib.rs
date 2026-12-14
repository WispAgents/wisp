//! wisp.secrets host (ADR-0190), behind `secrets.enabled` (off by default):
//! resources: data-only (its one table holds agents' requests, a task's own state; a reference is configured as the
//! `${secret:NAME}` wisp.yml already has, set to `op://…`)
//!
//! - **1Password** (`op.rs`) as `secrets.provider@1`, through its CLI `op` (the desktop app, or a service-account token).
//! - **References**: a secret in secrets.json that is `op://…` is read when a process starts (`kernel.secrets.resolve@1`
//!   in `parts.rs`), into memory only.
//! - **Secret requests** (`requests.rs`): the agent's `secret_request` tool, the card's answer, the value as a 0600 file
//!   and in the task's next environment (`runtime.run@1`), and every given or read value hidden in the task's output
//!   before anything reads it (`runtime.redact@1`). Rows in `store.rs` hold names and states, never values.

mod op;
mod parts;
mod requests;
mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use tokio::sync::Notify;
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::events::{SessionDeleted, TurnEnded};
use wisp_secrets_api::{self as api, Entry, NS, PROVIDER, Provider, Status, state};
use wisp_secrets_core as core;
use wisp_store::Store;

pub use api::PLUGIN_ID;

pub(crate) struct State {
    pub ctx: Ctx,
    pub store: Store,
    /// `<wisp home>/secrets/requests`: each task's given values as files, under its id
    pub dir: PathBuf,
    pub op: Arc<op::OnePassword>,
    /// task → (name, value): what each task was given (memory; secrets.json keeps them across a restart)
    given: RwLock<HashMap<String, Vec<(String, String)>>>,
    /// task → (name, reference): given references to read again before the task's next turn
    refs: RwLock<HashMap<String, Vec<(String, String)>>>,
    /// (reference, value): values read from a vault for a launch, hidden in every task's output
    resolved: RwLock<Vec<(String, String)>>,
    waiters: Mutex<HashMap<String, Arc<Notify>>>,
}

impl State {
    fn new(ctx: Ctx, store: Store, dir: PathBuf, op: Arc<op::OnePassword>) -> Self {
        Self {
            ctx,
            store,
            dir,
            op,
            given: RwLock::default(),
            refs: RwLock::default(),
            resolved: RwLock::default(),
            waiters: Mutex::default(),
        }
    }
    pub fn waiter(&self, id: &str) -> Arc<Notify> {
        self.waiters.lock().unwrap_or_else(PoisonError::into_inner).entry(id.to_owned()).or_default().clone()
    }
    pub fn drop_waiter(&self, id: &str) {
        self.waiters.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }
    pub fn wake(&self, id: &str) {
        if let Some(n) = self.waiters.lock().unwrap_or_else(PoisonError::into_inner).get(id) {
            n.notify_waiters();
        }
    }
    pub fn give(&self, task: &str, name: &str, value: String) {
        let mut g = self.given.write().unwrap_or_else(PoisonError::into_inner);
        let list = g.entry(task.to_owned()).or_default();
        list.retain(|(n, _)| n != name);
        list.push((name.to_owned(), value));
    }
    pub fn ungive(&self, task: &str, name: &str) {
        if let Some(l) = self.given.write().unwrap_or_else(PoisonError::into_inner).get_mut(task) {
            l.retain(|(n, _)| n != name);
        }
        if let Some(l) = self.refs.write().unwrap_or_else(PoisonError::into_inner).get_mut(task) {
            l.retain(|(n, _)| n != name);
        }
    }
    pub fn pending_ref(&self, task: &str, name: &str, reference: String) {
        self.refs.write().unwrap_or_else(PoisonError::into_inner).entry(task.to_owned()).or_default().push((name.to_owned(), reference));
    }
    pub fn refs_of(&self, task: &str) -> Vec<(String, String)> {
        self.refs.read().unwrap_or_else(PoisonError::into_inner).get(task).cloned().unwrap_or_default()
    }
    pub fn given_of(&self, task: &str) -> Vec<(String, String)> {
        self.given.read().unwrap_or_else(PoisonError::into_inner).get(task).cloned().unwrap_or_default()
    }
    pub fn take(&self, task: &str) {
        self.given.write().unwrap_or_else(PoisonError::into_inner).remove(task);
        self.refs.write().unwrap_or_else(PoisonError::into_inner).remove(task);
    }
    pub fn note_resolved(&self, reference: &str, value: &str) {
        let mut r = self.resolved.write().unwrap_or_else(PoisonError::into_inner);
        if !r.iter().any(|(_, v)| v == value) {
            r.push((reference.to_owned(), value.to_owned()));
        }
    }
    /// `line` with the task's given values and every vault value read hidden; None when it holds none.
    pub fn hide(&self, task: &str, line: &str) -> Option<String> {
        let given = self.given.read().unwrap_or_else(PoisonError::into_inner);
        let resolved = self.resolved.read().unwrap_or_else(PoisonError::into_inner);
        let mine = given.get(task);
        if mine.is_none_or(Vec::is_empty) && resolved.is_empty() {
            return None;
        }
        let first = mine.and_then(|m| core::hide(line, m));
        let cur = first.as_deref().unwrap_or(line);
        core::hide(cur, &resolved).or(first)
    }
}

pub(crate) type Slot = Arc<OnceLock<Arc<State>>>;

pub(crate) fn state(slot: &Slot) -> Result<Arc<State>> {
    slot.get().cloned().ok_or_else(|| WireError::unavailable("wisp.secrets is starting"))
}

pub(crate) fn enabled(ctx: &Ctx) -> bool {
    ctx.setting(api::ENABLED).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn now(ctx: &Ctx) -> i64 {
    ctx.clock().map(|c| c.now_ms()).unwrap_or_default()
}

fn provider(ctx: &Ctx, id: Option<&str>) -> Result<Arc<dyn Provider>> {
    let all = ctx.contributions(&PROVIDER);
    match id {
        Some(id) => all.into_iter().find(|p| p.id() == id),
        None => all.into_iter().next(),
    }
    .ok_or_else(|| WireError::not_found("no such vault provider"))
}

fn on(ctx: &Ctx) -> Result<()> {
    if enabled(ctx) { Ok(()) } else { Err(WireError::unavailable("Secrets are off: turn them on in Settings → Secrets")) }
}

async fn status(ctx: &Ctx) -> Status {
    let enabled = enabled(ctx);
    let mut providers = Vec::new();
    for p in ctx.contributions(&PROVIDER) {
        providers.push(if enabled {
            p.status().await
        } else {
            api::ProviderStatus { id: p.id().into(), label: p.label().into(), state: "off".into(), ..api::ProviderStatus::default() }
        });
    }
    Status { enabled, providers }
}

/// Every secret by name: `${secret:NAME}` ones (a value or a reference) and the values given to tasks. Never a value.
async fn list(st: &Arc<State>) -> Result<Vec<Entry>> {
    let secrets = wisp_kernel::services::secrets(&st.ctx)?;
    let mut out = Vec::new();
    for key in secrets.keys("").await? {
        if key.contains('/') {
            let Some((task, name)) = key.strip_prefix(&format!("{NS}/")).and_then(core::parse_request_key) else { continue };
            let raw = secrets.get(&key).await?.unwrap_or_default();
            let reference = if core::reference_scheme(&raw).is_some() { raw } else { String::new() };
            out.push(Entry { name: name.into(), kind: "task".into(), reference, task_id: task.into(), ..Entry::default() });
            continue;
        }
        // wisp's own (a connector's sign-in, a machine's key): its name only, read-only
        if !core::user_name(&key) {
            out.push(Entry { name: key, kind: "wisp".into(), ..Entry::default() });
            continue;
        }
        let raw = secrets.get(&key).await?.unwrap_or_default();
        out.push(match core::reference_scheme(&raw) {
            Some(scheme) => {
                let provider = st
                    .ctx
                    .contributions(&PROVIDER)
                    .into_iter()
                    .find(|p| p.scheme() == scheme)
                    .map(|p| p.id().to_owned())
                    .unwrap_or_default();
                Entry { name: key, kind: "reference".into(), reference: raw, provider, ..Entry::default() }
            }
            None => Entry { name: key, kind: "value".into(), ..Entry::default() },
        });
    }
    Ok(out)
}

/// A name a person gives a secret, checked ([`core::user_name`]): wisp's own keys can't be written or removed here.
fn user_name(name: &str) -> Result<String> {
    let n = name.trim();
    if core::user_name(n) {
        Ok(n.to_owned())
    } else {
        Err(WireError::invalid(format!("name: {n:?} isn't a secret name: letters, digits, _ and - only")))
    }
}

#[derive(Debug, Default)]
pub struct SecretsPlugin;

fn commands(s: &mut Setup, slot: &Slot) {
    s.command::<api::StatusCmd, _, _>(|ctx, _call, _a| async move { Ok(status(&ctx).await) });
    let sl = slot.clone();
    s.command::<api::ListCmd, _, _>(move |_ctx, _call, _a| {
        let sl = sl.clone();
        async move { list(&state(&sl)?).await }
    });
    s.command::<api::VaultsCmd, _, _>(|ctx, _call, a| async move {
        on(&ctx)?;
        provider(&ctx, a.provider.as_deref())?.vaults().await
    });
    s.command::<api::ItemsCmd, _, _>(|ctx, _call, a| async move {
        on(&ctx)?;
        let vault = a.vault.ok_or_else(|| WireError::invalid("vault: which vault"))?;
        provider(&ctx, a.provider.as_deref())?.items(&vault).await
    });
    s.command::<api::FieldsCmd, _, _>(|ctx, _call, a| async move {
        on(&ctx)?;
        let (vault, item) = (a.vault.ok_or_else(|| WireError::invalid("vault"))?, a.item.ok_or_else(|| WireError::invalid("item"))?);
        provider(&ctx, a.provider.as_deref())?.fields(&vault, &item).await
    });
    let sl = slot.clone();
    s.command::<api::RequestsCmd, _, _>(move |_ctx, _call, a| {
        let sl = sl.clone();
        async move { store::of_task(&state(&sl)?.store, &a.task_id).await.map_err(|e| WireError::internal(e.to_string())) }
    });
    let sl = slot.clone();
    s.command::<api::SetRefCmd, _, _>(move |ctx, _call, a| {
        let sl = sl.clone();
        async move {
            let st = state(&sl)?;
            let name = user_name(&a.name)?;
            let reference = a.reference.trim().to_owned();
            let scheme = core::reference_scheme(&reference).ok_or_else(|| WireError::invalid("reference: op://vault/item/field"))?;
            wisp_kernel::services::secrets(&ctx)?.set(&name, &reference).await?;
            let provider =
                st.ctx.contributions(&PROVIDER).into_iter().find(|p| p.scheme() == scheme).map(|p| p.id().to_owned()).unwrap_or_default();
            Ok(Entry { name, kind: "reference".into(), reference, provider, ..Entry::default() })
        }
    });
    s.command::<api::SetCmd, _, _>(|ctx, _call, a| async move {
        let name = user_name(&a.name)?;
        if a.value.is_empty() {
            return Err(WireError::invalid("value: type the secret"));
        }
        if a.value.len() > core::MAX_LEN {
            return Err(WireError::invalid("value: over 64 KB"));
        }
        wisp_kernel::services::secrets(&ctx)?.set(&name, &a.value).await?;
        Ok(Entry { name, kind: "value".into(), ..Entry::default() })
    });
    let sl = slot.clone();
    s.command::<api::RemoveCmd, _, _>(move |ctx, _call, a| {
        let sl = sl.clone();
        async move {
            match a.task_id {
                Some(task) => requests::remove_given(&state(&sl)?, &task, &a.name).await?,
                // a connector's sign-in or 1Password's token isn't removed from here: its own pane does that
                None => wisp_kernel::services::secrets(&ctx)?.delete(&user_name(&a.name)?).await?,
            }
            Ok(api::Empty {})
        }
    });
    let sl = slot.clone();
    s.command::<api::TokenCmd, _, _>(move |ctx, _call, a| {
        let sl = sl.clone();
        async move {
            let st = state(&sl)?;
            let p = provider(&ctx, a.provider.as_deref())?;
            let key = format!("{NS}/{}", core::token_key(p.id()));
            let secrets = wisp_kernel::services::secrets(&ctx)?;
            match a.token.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                Some(t) => secrets.set(&key, t).await?,
                None => secrets.delete(&key).await?,
            }
            st.op.forget();
            Ok(if enabled(&ctx) {
                p.status().await
            } else {
                api::ProviderStatus { id: p.id().into(), state: "off".into(), ..Default::default() }
            })
        }
    });
    let sl = slot.clone();
    s.command::<api::AskCmd, _, _>(move |ctx, _call, a| {
        let sl = sl.clone();
        async move { requests::ask(&state(&sl)?, a, now(&ctx)).await }
    });
    let sl = slot.clone();
    s.command::<api::ProvideCmd, _, _>(move |ctx, _call, a| {
        let sl = sl.clone();
        async move { requests::provide(&state(&sl)?, a, now(&ctx)).await }
    });
    let sl = slot.clone();
    s.command::<api::DeclineCmd, _, _>(move |ctx, _call, a| {
        let sl = sl.clone();
        async move { requests::decline(&state(&sl)?, &a, now(&ctx)).await }
    });
}

impl Plugin for SecretsPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let slot: Slot = Arc::new(OnceLock::new());
        commands(s, &slot);
        parts::register(s, &slot);
        let sl = slot.clone();
        s.on::<SessionDeleted, _, _>(move |_ctx, e| {
            let sl = sl.clone();
            async move {
                if let Ok(st) = state(&sl) {
                    requests::forget(&st, e.id.as_str()).await;
                }
            }
        });
        let sl = slot.clone();
        s.on::<TurnEnded, _, _>(move |ctx, e| {
            let sl = sl.clone();
            async move {
                // the turn ended (stopped, failed) while its agent waited on a card: nobody reads that answer now
                if let Ok(st) = state(&sl) {
                    requests::gone_with(&st, e.session_id.as_str(), now(&ctx)).await;
                }
            }
        });
        s.on_start(move |ctx| async move {
            let store = ctx.service::<Store>()?.as_ref().clone();
            store::install(&store).map_err(|e| WireError::internal(e.to_string()))?;
            let home = wisp_kernel::services::paths(&ctx).map_or_else(|_| std::env::temp_dir().join("wisp"), |p| p.home().to_path_buf());
            let op = parts::op_of(&ctx);
            let st = Arc::new(State::new(ctx.clone(), store.clone(), home.join("secrets").join("requests"), op));
            let _ = slot.set(st.clone());
            // a request waiting when wisp stopped has nobody waiting on its answer now
            let _ = store::settle_waiting(&store, state::GONE, now(&ctx)).await;
            if let Err(e) = requests::load(&st).await {
                tracing::warn!(error = %e.message, "secrets: the values given to tasks weren't read back");
            }
            let st2 = st.clone();
            ctx.watch_setting(api::ENABLED, move |v| {
                if v.and_then(|v| v.as_bool()) != Some(true) {
                    // off: nothing read stays in memory, and nobody waits on a card that can't be answered
                    st2.op.forget();
                    st2.resolved.write().unwrap_or_else(PoisonError::into_inner).clear();
                    let st3 = st2.clone();
                    tokio::spawn(async move {
                        let at = now(&st3.ctx);
                        if let Ok(list) = store::settle_waiting(&st3.store, state::DECLINED, at).await {
                            for r in list {
                                st3.wake(&r.id);
                            }
                        }
                    });
                }
            });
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
        assert_eq!(SecretsPlugin.manifest().id, PLUGIN_ID);
    }
}
