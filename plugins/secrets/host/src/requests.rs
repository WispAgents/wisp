//! An agent's secret requests (ADR-0190 §4): asked (a row and a card), answered (the value in secrets.json, a 0600
//! file and the task's next environment; the row says only provided or declined), waited on by the agent's tool.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use wisp_kernel::{Result, WireError};
use wisp_secrets_api::{AskArgs, Asked, IdArgs, NS, PROVIDER, ProvideArgs, Request, state};
use wisp_secrets_core as core;

use crate::{State, enabled, store};

/// How long the agent's call waits for the answer (as `ask_user`).
pub const WAIT: Duration = Duration::from_secs(30 * 60);

fn db(e: &wisp_store::StoreError) -> WireError {
    WireError::internal(e.to_string())
}

fn secret_key(task: &str, name: &str) -> String {
    format!("{NS}/{}", core::request_key(task, name))
}

/// A task id as a folder name: what isn't a letter, digit, `-` or `_` becomes `_`.
fn folder(task: &str) -> String {
    task.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// Where task `task`'s value for `name` is written.
pub fn file_of(dir: &Path, task: &str, name: &str) -> PathBuf {
    dir.join(folder(task)).join(name)
}

/// Writes `value` where only this user reads it: the folder 0700, the file 0600, replaced whole.
async fn write_private(path: &Path, value: &str) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    tokio::fs::create_dir_all(parent).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700)).await?;
    }
    let tmp = path.with_extension("tmp");
    let mut o = tokio::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    o.mode(0o600);
    let mut f = o.open(&tmp).await?;
    tokio::io::AsyncWriteExt::write_all(&mut f, value.as_bytes()).await?;
    tokio::io::AsyncWriteExt::flush(&mut f).await?;
    drop(f);
    tokio::fs::rename(&tmp, path).await
}

pub async fn ask(st: &Arc<State>, a: AskArgs, now: i64) -> Result<Asked> {
    if !enabled(&st.ctx) {
        return Err(WireError::unavailable("Secret requests are off: the user turns them on in Settings → Secrets"));
    }
    core::name_ok(&a.name).map_err(WireError::invalid)?;
    let reason = a.reason.trim();
    if reason.is_empty() {
        return Err(WireError::invalid("Say why the task needs it: the user reads the reason on the card"));
    }
    let req = Request {
        id: wisp_kernel::ids::uuid7(),
        task_id: a.task_id.clone(),
        name: a.name.clone(),
        reason: reason.chars().take(500).collect(),
        state: state::WAITING.into(),
        at: now,
        ..Request::default()
    };
    st.waiter(&req.id);
    store::put(&st.store, req.clone()).await.map_err(|e| db(&e))?;
    if let Ok(n) = wisp_kernel::services::notify(&st.ctx) {
        let body = format!("The agent asks for {}: {}", req.name, req.reason);
        n.notice(
            "toast",
            json!({ "kind": "secrets.asked", "message": body, "title": "A task asks for a secret", "body": body, "task": req.task_id }),
            None,
        );
    }
    Ok(Asked { id: req.id })
}

/// The request once it's answered (or `gone` when `WAIT` passes or the call is dropped).
pub async fn wait(st: &Arc<State>, id: &str) -> Result<Request> {
    let notify = st.waiter(id);
    let until = tokio::time::Instant::now() + WAIT;
    loop {
        let seen = notify.notified();
        let r = store::get(&st.store, id).await.map_err(|e| db(&e))?.ok_or_else(|| WireError::not_found(format!("no request {id}")))?;
        if r.state != state::WAITING {
            st.drop_waiter(id);
            return Ok(r);
        }
        if tokio::time::timeout_at(until, seen).await.is_err() {
            return settle(st, id, state::GONE, 0).await;
        }
    }
}

/// A waiting request ends as `to` (nothing given); one already answered stays as it is.
pub async fn settle(st: &Arc<State>, id: &str, to: &str, now: i64) -> Result<Request> {
    let mut r = store::get(&st.store, id).await.map_err(|e| db(&e))?.ok_or_else(|| WireError::not_found(format!("no request {id}")))?;
    if r.state == state::WAITING {
        r.state = to.to_owned();
        r.answered_at = now;
        store::put(&st.store, r.clone()).await.map_err(|e| db(&e))?;
    }
    st.wake(id);
    Ok(r)
}

pub async fn decline(st: &Arc<State>, a: &IdArgs, now: i64) -> Result<Request> {
    let r = store::get(&st.store, &a.id).await.map_err(|e| db(&e))?.ok_or_else(|| WireError::not_found(format!("no request {}", a.id)))?;
    if r.state != state::WAITING {
        return Err(WireError::conflict(format!("{} was already answered ({})", r.name, r.state)));
    }
    settle(st, &a.id, state::DECLINED, now).await
}

/// The value a reference points to, through the provider of its scheme.
pub async fn read_reference(st: &Arc<State>, reference: &str) -> Result<(String, String)> {
    let scheme = core::reference_scheme(reference)
        .ok_or_else(|| WireError::invalid(format!("{reference} isn't a vault reference (op://vault/item/field)")))?;
    let p = st
        .ctx
        .contributions(&PROVIDER)
        .into_iter()
        .find(|p| p.scheme() == scheme)
        .ok_or_else(|| WireError::unavailable(format!("no vault reads {scheme}:// references")))?;
    let value = p.resolve(reference).await?;
    Ok((p.id().to_owned(), value))
}

pub async fn provide(st: &Arc<State>, a: ProvideArgs, now: i64) -> Result<Request> {
    if !enabled(&st.ctx) {
        return Err(WireError::unavailable("Secrets are off (Settings → Secrets)"));
    }
    let mut r =
        store::get(&st.store, &a.id).await.map_err(|e| db(&e))?.ok_or_else(|| WireError::not_found(format!("no request {}", a.id)))?;
    if r.state != state::WAITING {
        return Err(WireError::conflict(format!("{} was already answered ({}): ask the agent to request it again", r.name, r.state)));
    }
    let (stored, value, source) = match (a.value, a.reference) {
        (_, Some(reference)) => {
            let (provider, value) = read_reference(st, reference.trim()).await?;
            (reference.trim().to_owned(), value, provider)
        }
        (Some(v), None) => (v.clone(), v, "typed".to_owned()),
        (None, None) => return Err(WireError::invalid("Type the value or pick it from a vault")),
    };
    core::value_ok(&value).map_err(WireError::invalid)?;
    let secrets = wisp_kernel::services::secrets(&st.ctx)?;
    secrets.set(&secret_key(&r.task_id, &r.name), &stored).await?;
    write_private(&file_of(&st.dir, &r.task_id, &r.name), &value)
        .await
        .map_err(|e| WireError::internal(format!("writing {}'s file: {e}", r.name)))?;
    st.give(&r.task_id, &r.name, value);
    r.state = state::PROVIDED.into();
    r.source = source;
    r.item = a.item.unwrap_or_default().chars().take(120).collect();
    r.answered_at = now;
    store::put(&st.store, r.clone()).await.map_err(|e| db(&e))?;
    st.wake(&r.id);
    Ok(r)
}

/// The values given to tasks, back from secrets.json at start (references are read again before the task's next turn).
pub async fn load(st: &Arc<State>) -> Result<()> {
    let secrets = wisp_kernel::services::secrets(&st.ctx)?;
    for key in secrets.keys(&format!("{NS}/request:")).await? {
        let Some((task, name)) = key.strip_prefix(&format!("{NS}/")).and_then(core::parse_request_key) else { continue };
        let (task, name) = (task.to_owned(), name.to_owned());
        if let Some(v) = secrets.get(&key).await? {
            if core::reference_scheme(&v).is_some() {
                st.pending_ref(&task, &name, v);
            } else {
                st.give(&task, &name, v);
            }
        }
    }
    Ok(())
}

/// Before task `task`'s turn: its given references read again (their values change in the vault), their files rewritten.
pub async fn refresh(st: &Arc<State>, task: &str) {
    for (name, reference) in st.refs_of(task) {
        match read_reference(st, &reference).await {
            Ok((_, value)) => {
                if write_private(&file_of(&st.dir, task, &name), &value).await.is_ok() {
                    st.give(task, &name, value);
                }
            }
            Err(e) => tracing::warn!(task, name, error = %e.message, "secrets: a given reference couldn't be read for this turn"),
        }
    }
}

/// Everything task `task` was given goes (it was deleted).
/// Task `task`'s waiting requests end as `gone`: its turn is over, so no call waits on them.
pub async fn gone_with(st: &Arc<State>, task: &str, now: i64) {
    for r in store::of_task(&st.store, task).await.unwrap_or_default() {
        if r.state == state::WAITING {
            let _ = settle(st, &r.id, state::GONE, now).await;
        }
    }
}

pub async fn forget(st: &Arc<State>, task: &str) {
    st.take(task);
    if let Ok(secrets) = wisp_kernel::services::secrets(&st.ctx)
        && let Ok(keys) = secrets.keys(&format!("{NS}/{}", core::request_key(task, ""))).await
    {
        for k in keys {
            let _ = secrets.delete(&k).await;
        }
    }
    let _ = tokio::fs::remove_dir_all(st.dir.join(folder(task))).await;
    let t = task.to_owned();
    if let Err(e) = st.store.write(move |w| store::forget(w, &t)).await {
        tracing::warn!(task, error = %e, "secrets: a deleted task's requests stayed");
    }
}

/// One given value, by its name, removed (Settings → Secrets).
pub async fn remove_given(st: &Arc<State>, task: &str, name: &str) -> Result<()> {
    wisp_kernel::services::secrets(&st.ctx)?.delete(&secret_key(task, name)).await?;
    let _ = tokio::fs::remove_file(file_of(&st.dir, task, name)).await;
    st.ungive(task, name);
    Ok(())
}

/// The environment a task's run gets: each value it was given, by its name.
pub fn env_of(st: &State, task: &str) -> BTreeMap<String, String> {
    st.given_of(task).into_iter().collect()
}
