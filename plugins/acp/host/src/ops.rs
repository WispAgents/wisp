//! Settings → Agents' commands (ADR-0158 §5): the registry, add, change, remove, test, and the rows it reads.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use serde_json::Value;
use wisp_acp_api::{AcpView, AddArgs, AgentRow, EnvVar, RegistryEntry, RegistryView, TestResult, UpdateArgs, env_plan};
use wisp_acp_core::AgentSpec;
use wisp_acp_core::auth::KeyAuth;
#[cfg(test)]
use wisp_acp_core::registry::Via;
use wisp_acp_core::registry::{self, Entry};
use wisp_acp_core::spec::{id_from, id_from_command, id_problem, split_command};
use wisp_kernel::services::{NetRequest, secrets};
use wisp_kernel::{Ctx, Result, WireError};
use wisp_resources_api::{Op, OpKind};

use crate::{Env, State, may_read, store};

/// The registry copy is read again after a day.
const REGISTRY_TTL_MS: i64 = 24 * 60 * 60 * 1000;
const REGISTRY_MEMO: &str = "registry";
const SECRET_REF: &str = "${secret:";

/// `${secret:NAME}` in `env` read from secrets.json (only names agent `id` may read); a secret that isn't set leaves
/// its variable out, so the agent sees it unset rather than a `${secret:…}` it would send as a key.
pub(crate) async fn reveal(ctx: &Ctx, id: &str, env: &BTreeMap<String, String>) -> Env {
    let s = secrets(ctx).ok();
    let mut out = Env::new();
    for (k, v) in env {
        let Some(name) = v.strip_prefix(SECRET_REF).and_then(|r| r.strip_suffix('}')) else {
            out.insert(k.clone(), v.clone());
            continue;
        };
        if !may_read(id, name) {
            continue;
        }
        // a stored vault reference (op://…) is read now, at launch (ADR-0187); one that can't be read leaves it unset
        if s.is_some()
            && let Ok(Some(val)) = wisp_kernel::services::reveal(ctx, name).await
        {
            out.insert(k.clone(), val);
        }
    }
    out
}

/// The key a method takes in `authenticate`, read from secrets.json (ADR-0166); none when it isn't set.
pub(crate) async fn reveal_auth(ctx: &Ctx, id: &str, spec: &AgentSpec) -> Option<KeyAuth> {
    let a = spec.auth.as_ref()?;
    // only chosen: `authenticate {methodId}`, its values are in the env (ADR-0167)
    if a.key.is_empty() {
        return Some(KeyAuth { method: a.method.clone(), key: String::new() });
    }
    let got = reveal(ctx, id, &BTreeMap::from([(String::new(), a.key.clone())])).await;
    let key = got.into_values().next().filter(|k| !k.is_empty() && !k.starts_with(SECRET_REF))?;
    Some(KeyAuth { method: a.method.clone(), key })
}

fn line_of(spec: &AgentSpec) -> String {
    std::iter::once(spec.command.as_str())
        .chain(spec.args.iter().map(String::as_str))
        .map(|w| if w.is_empty() || w.contains(char::is_whitespace) { format!("\"{w}\"") } else { w.to_owned() })
        .collect::<Vec<_>>()
        .join(" ")
}

async fn row(st: &State, id: &str, spec: &AgentSpec, test: Option<TestResult>) -> AgentRow {
    let s = secrets(&st.ctx).ok();
    let mut env = Vec::new();
    for (k, v) in &spec.env {
        let secret = v.starts_with(SECRET_REF);
        let set = if secret {
            let name = v.trim_start_matches(SECRET_REF).trim_end_matches('}');
            match &s {
                Some(s) => s.get(name).await.ok().flatten().is_some_and(|x| !x.is_empty()),
                None => false,
            }
        } else {
            !v.is_empty()
        };
        env.push(EnvVar { key: k.clone(), secret, value: if secret { String::new() } else { v.clone() }, set });
    }
    AgentRow {
        id: id.to_owned(),
        name: spec.label(id).to_owned(),
        registry: spec.registry.clone(),
        command: spec.command.clone(),
        args: spec.args.clone(),
        line: line_of(spec),
        env,
        website: spec.website.clone(),
        enabled: spec.on(),
        test,
        testing: st.testing.lock().unwrap_or_else(PoisonError::into_inner).contains(id),
        signing: crate::signin::view_of(st, id),
    }
}

/// Agent `id`'s row as it is now.
pub(crate) async fn row_now(st: &State, id: &str) -> Result<AgentRow> {
    let spec = st.spec(id).await?;
    let test = match st.store() {
        Ok(s) => store::test_of(&s, id).await,
        Err(_) => None,
    };
    Ok(row(st, id, &spec, test).await)
}

async fn rows(st: &State) -> Vec<AgentRow> {
    let store = st.store().ok();
    let mut out = Vec::new();
    for (id, spec) in st.specs().await {
        let test = match &store {
            Some(s) => store::test_of(s, &id).await,
            None => None,
        };
        out.push(row(st, &id, &spec, test).await);
    }
    out
}

pub(crate) async fn view(st: &State) -> AcpView {
    AcpView { on: st.on(), agents: rows(st).await }
}

/// The rows on the topic, as declared now.
pub(crate) async fn publish(st: &State) {
    let Ok(store) = st.store() else { return };
    if let Err(e) = store::publish(&store, rows(st).await).await {
        tracing::warn!(error = %e, "acp: writing the agents' rows");
    }
}

pub(crate) async fn apply(st: &State, op: OpKind, id: &str, spec: &AgentSpec, before: Option<&AgentSpec>) -> Result<()> {
    let spec = serde_json::to_value(spec).map_err(|e| WireError::internal(e.to_string()))?;
    let before = before.map(|b| serde_json::to_value(b).unwrap_or(Value::Null));
    let op = Op { op, kind: wisp_acp_api::RESOURCE.into(), name: id.to_owned(), spec, id: None, changes: Vec::new(), before };
    // through the kind, so a formula apply and this one take the same path (rebuild, rows, detection)
    let kinds = st.ctx.contributions(&wisp_resources_api::RESOURCE_KIND);
    let kind = kinds.iter().find(|k| k.info().kind == wisp_acp_api::RESOURCE).ok_or_else(|| WireError::internal("no acp kind"))?;
    kind.apply(&st.ctx.root_call(), &op).await
}

pub(crate) async fn write_secrets(ctx: &Ctx, put: &[(String, String)], drop: &[String]) -> Result<()> {
    let s = secrets(ctx)?;
    for (k, v) in put {
        s.set(k, v).await?;
    }
    for k in drop {
        let _ = s.delete(k).await;
    }
    Ok(())
}

fn now(st: &State) -> i64 {
    st.ctx.clock().map_or(0, |c| c.now_ms())
}

/// The registry's last copy (fetched again after a day, or `fresh`), with each entry's state here.
pub(crate) async fn registry(st: &State, fresh: bool) -> RegistryView {
    let at = now(st);
    let mut error = None;
    let cached = st.registry.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let cached = match cached {
        Some(c) => Some(c),
        None => match st.store() {
            Ok(s) => store::memo(&s, REGISTRY_MEMO).await.and_then(|v| Some((v["at"].as_i64()?, v["body"].clone()))),
            Err(_) => None,
        },
    };
    let (fetched_at, body) = match cached {
        Some((t, b)) if !fresh && at - t < REGISTRY_TTL_MS => (t, b),
        old => match fetch(&st.ctx).await {
            Ok(b) => {
                *st.registry.lock().unwrap_or_else(PoisonError::into_inner) = Some((at, b.clone()));
                if let Ok(s) = st.store() {
                    let _ = store::put_memo(&s, REGISTRY_MEMO, serde_json::json!({ "at": at, "body": b })).await;
                }
                (at, b)
            }
            Err(e) => {
                error = Some(e.message);
                old.unwrap_or((0, Value::Null))
            }
        },
    };
    // the copy read from the store after a restart is the one `add` reads too
    if !body.is_null() {
        *st.registry.lock().unwrap_or_else(PoisonError::into_inner) = Some((fetched_at, body.clone()));
    }
    let platform = registry::platform_key(std::env::consts::OS, std::env::consts::ARCH);
    let added: Vec<(String, AgentSpec)> = st.specs().await;
    let proc = st.ctx.service::<wisp_proc::Proc>().ok();
    let mut entries = Vec::new();
    for e in registry::entries(&body, &platform) {
        let found = match &proc {
            Some(p) => p.which(&e.spec.command, None).await.is_some(),
            None => false,
        };
        let added = added.iter().find(|(_, s)| s.registry == e.id).map(|(id, _)| id.clone());
        entries.push(entry_view(e, found, added));
    }
    RegistryView { entries, fetched_at, error }
}

fn entry_view(e: Entry, found: bool, added: Option<String>) -> RegistryEntry {
    RegistryEntry {
        line: line_of(&e.spec),
        id: e.id,
        harness: e.harness,
        name: e.name,
        description: e.description,
        version: e.version,
        website: e.website,
        via: e.via,
        found,
        added,
    }
}

async fn fetch(ctx: &Ctx) -> Result<Value> {
    let net = wisp_kernel::services::net(ctx)?;
    let r = net.fetch(NetRequest { method: "GET".into(), url: registry::URL.into(), timeout_ms: 15_000, ..NetRequest::default() }).await?;
    if r.status != 200 {
        return Err(WireError::unavailable(format!("ACP's registry answered HTTP {}", r.status)));
    }
    serde_json::from_slice(&r.body).map_err(|e| WireError::unavailable(format!("ACP's registry isn't JSON: {e}")))
}

/// `acp.add`: a registry agent (its spec from the registry) or one by its command line; tested once it's in.
pub(crate) async fn add(st: &State, a: AddArgs) -> Result<AgentRow> {
    let mut spec = match (&a.registry, &a.command) {
        (Some(rid), _) => {
            let view_body = registry_body(st).await;
            let platform = registry::platform_key(std::env::consts::OS, std::env::consts::ARCH);
            let e = registry::entries(&view_body, &platform)
                .into_iter()
                .find(|e| &e.id == rid)
                .ok_or_else(|| WireError::not_found(format!("{rid} isn't in ACP's registry for this computer")))?;
            let mut s = e.spec;
            if s.registry.is_empty() {
                s.registry.clone_from(rid);
            }
            s
        }
        (None, Some(line)) => {
            let mut words = split_command(line).into_iter();
            let command = words
                .next()
                .filter(|c| !c.is_empty())
                .ok_or_else(|| WireError::invalid("The command that starts it (like \"goose acp\")"))?;
            AgentSpec { command, args: words.collect(), ..AgentSpec::default() }
        }
        (None, None) => return Err(WireError::invalid("A registry agent or a command line")),
    };
    if let Some(n) = a.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        spec.name = n.to_owned();
    }
    let id = if let Some(i) = a.id.as_deref().map(str::trim).filter(|i| !i.is_empty()) {
        i.to_owned()
    } else {
        let base = match a.registry.as_deref() {
            Some(r) => registry::harness_id(r),
            // by its command line: its name when it has one, else its program's
            None if !spec.name.trim().is_empty() => id_from(&spec.name),
            None => id_from_command(&spec.command, &spec.args),
        };
        if base.is_empty() {
            return Err(WireError::invalid("Give it an id: lowercase letters, digits and dashes"));
        }
        base
    };
    if let Some(p) = id_problem(&id) {
        return Err(WireError::invalid(p));
    }
    // the ACP way to run a CLI wisp also drives itself (`opencode-acp`) reads apart from the built-in
    if a.name.is_none() && id.ends_with("-acp") && !spec.name.contains("ACP") {
        spec.name = format!("{} (ACP)", spec.label(&id));
    }
    if wisp_runtime_api::harnesses(&st.ctx).iter().any(|h| h.info().id == id) || st.specs().await.iter().any(|(i, _)| *i == id) {
        return Err(WireError::conflict(format!("There's a harness called {id} already: give this one another id")));
    }
    let (env, put, drop) = env_plan(&id, &a.env, &spec.env);
    spec.env = env;
    write_secrets(&st.ctx, &put, &drop).await?;
    // the kind's apply Tests it, as it does every agent with no Test yet
    apply(st, OpKind::Create, &id, &spec, None).await?;
    Ok(row(st, &id, &spec, None).await)
}

async fn registry_body(st: &State) -> Value {
    if let Some((_, b)) = st.registry.lock().unwrap_or_else(PoisonError::into_inner).clone() {
        return b;
    }
    let _ = registry(st, false).await;
    st.registry.lock().unwrap_or_else(PoisonError::into_inner).clone().map_or(Value::Null, |(_, b)| b)
}

pub(crate) async fn update(st: &State, a: UpdateArgs) -> Result<AgentRow> {
    let prev = st.spec(&a.id).await?;
    let mut spec = prev.clone();
    if let Some(n) = a.name {
        n.trim().clone_into(&mut spec.name);
    }
    if let Some(line) = a.command.as_deref() {
        let mut words = split_command(line).into_iter();
        spec.command = words.next().filter(|c| !c.is_empty()).ok_or_else(|| WireError::invalid("The command that starts it"))?;
        spec.args = words.collect();
    }
    if let Some(on) = a.enabled {
        spec.enabled = if on { None } else { Some(false) };
    }
    let (env, put, drop) = env_plan(&a.id, &a.env, &prev.env);
    spec.env = env;
    write_secrets(&st.ctx, &put, &drop).await?;
    // a new launch drops the last Test first, so the apply shows it Checking and Tests it again
    if (spec.command != prev.command || spec.args != prev.args || spec.env != prev.env)
        && let Ok(s) = st.store()
    {
        let _ = store::del_memo(&s, &store::test_key(&a.id)).await;
    }
    apply(st, OpKind::Update, &a.id, &spec, Some(&prev)).await?;
    let test = match st.store() {
        Ok(s) => store::test_of(&s, &a.id).await,
        Err(_) => None,
    };
    Ok(row(st, &a.id, &spec, test).await)
}

pub(crate) async fn remove(st: &State, id: &str) -> Result<AcpView> {
    let prev = st.spec(id).await?;
    crate::signin::drop_flow(st, id).await;
    apply(st, OpKind::Delete, id, &prev, None).await?;
    if let Ok(s) = secrets(&st.ctx) {
        for k in s.keys(&format!("acp:{id}:")).await.unwrap_or_default() {
            let _ = s.delete(&k).await;
        }
    }
    if let Ok(s) = st.store() {
        let _ = store::del_memo(&s, &store::test_key(id)).await;
    }
    Ok(view(st).await)
}

/// Every agent that's on and has no Test yet (just added, its launch changed, wisp stopped mid-Test, the switch turned
/// on) is Tested: its row says Checking until then, never Ready.
pub(crate) async fn test_untested(st: &Arc<State>) {
    if !st.on() {
        return;
    }
    let Ok(store) = st.store() else { return };
    for (id, spec) in st.specs().await {
        if !spec.on() || store::test_of(&store, &id).await.is_some() {
            continue;
        }
        // marked at once, so a second apply in the meantime doesn't start another
        if !st.testing.lock().unwrap_or_else(PoisonError::into_inner).insert(id.clone()) {
            continue;
        }
        let st2 = st.clone();
        st.ctx.spawn(async move {
            if let Err(e) = test(&st2, &id).await {
                // it never started (removed meanwhile): don't leave it marked
                st2.testing.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
                tracing::warn!(agent = %id, error = %e.message, "acp: the first test");
            }
        });
    }
}

/// `acp.test`: the handshake; its outcome kept, the harness rebuilt with it (version, signed out), detection asked.
pub(crate) async fn test(st: &State, id: &str) -> Result<TestResult> {
    let spec = st.spec(id).await?;
    st.testing.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_owned());
    publish(st).await;
    let env = reveal(&st.ctx, id, &spec.env).await;
    let auth = reveal_auth(&st.ctx, id, &spec).await;
    let r = crate::test::run(&st.ctx, &spec, &env, auth, now(st)).await;
    st.testing.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    if let Ok(s) = st.store() {
        let _ = store::put_memo(&s, &store::test_key(id), serde_json::to_value(&r).unwrap_or(Value::Null)).await;
    }
    st.rebuild().await;
    publish(st).await;
    st.redetect(Some(id));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_quotes_words_with_spaces() {
        let s = AgentSpec { command: "npx".into(), args: vec!["-y".into(), "@a/b c".into(), String::new()], ..AgentSpec::default() };
        assert_eq!(line_of(&s), "npx -y \"@a/b c\" \"\"");
    }

    #[test]
    fn registry_entries_show_how_they_run() {
        let e = registry::entries(
            &serde_json::json!({ "agents": [{ "id": "gemini", "name": "Gemini CLI", "distribution": { "npx": { "package": "@google/gemini-cli@1", "args": ["--acp"] } } }] }),
            "darwin-aarch64",
        );
        let v = entry_view(e[0].clone(), true, Some("gemini".into()));
        assert_eq!(v.line, "npx -y @google/gemini-cli@1 --acp");
        assert_eq!(v.via, Via::Npx);
        assert_eq!(v.added.as_deref(), Some("gemini"));
    }
}
