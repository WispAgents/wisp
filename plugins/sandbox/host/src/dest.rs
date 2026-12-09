//! The user's own sandbox destinations (ADR-0192 §2): a row each (`sandbox.destination`, no secret in it), their
//! secret fields in `~/.wisp/secrets.json` (`sandbox/dest:<name>:<field>`, an `op://` reference read when used), the
//! providers they run on (`sandbox.provider@1`), and the switch everything here sits behind (`sandbox.byoc`, off).
//! Sandboxes' own sign-ins and env vars are kept here too (`sandbox/login:<agent>`, `sandbox/env:<KEY>`): a BYOC
//! sandbox gets them in its claim, never from a grid.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Map, Value, json};
use wisp_kernel::services::{self, SecretsService};
use wisp_kernel::{Call, Ctx, Result, WireError};
use wisp_sandbox_api::provider::{DestConfig, PROVIDER, ProviderMeta, SandboxProvider, SetupIo, StepState};
use wisp_sandbox_api::{self as api, AgentPolicy};
use wisp_sandbox_core::dest as cd;
use wisp_store::{Col, EntityDef, Query, Row, Store};

/// Where the destinations' rows are (`sandbox.destination` entities).
pub const DESTINATIONS_TOPIC: &str = "plugin:wisp.sandbox:destinations";

fn topics(_: &Row) -> Vec<String> {
    vec![DESTINATIONS_TOPIC.into()]
}

/// The meta row's: no client watches it, but a kind on no topic has every write refused.
fn meta_topics(_: &Row) -> Vec<String> {
    vec!["plugin:wisp.sandbox:meta".into()]
}

pub const DESTINATION: EntityDef = EntityDef {
    kind: "sandbox.destination",
    table: "sandbox_v_destination",
    key: "name",
    columns: &[
        ("name", Col::Text),
        ("provider", Col::Text),
        // non-secret fields only: region, project, image, cpu, memory, maxSandboxes, maxLifetimeHours, agents
        ("config", Col::Text),
        ("bootstrappedAt", Col::Int),
        // what its setup made (an app's id, an image's digest): never a secret
        ("bootstrapState", Col::Text),
        ("at", Col::Int),
    ],
    json_columns: &["config", "bootstrapState"],
    parent: None,
    seq: None,
    topics,
};

/// This computer's own id for the sandboxes it makes (`wisp-host`): one row, made once.
pub const META: EntityDef = EntityDef {
    kind: "sandbox.meta",
    table: "sandbox_v_meta",
    key: "k",
    columns: &[("k", Col::Text), ("v", Col::Text)],
    json_columns: &[],
    parent: None,
    seq: None,
    topics: meta_topics,
};

pub fn install(store: &Store) -> std::result::Result<(), wisp_store::StoreError> {
    store.define_entity(DESTINATION)?;
    store.define_entity(META)
}

/// `sandbox.byoc` is on.
pub fn on(ctx: &Ctx) -> bool {
    ctx.setting(api::BYOC_SETTING).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Refused while `sandbox.byoc` is off: the grid's sandboxes are all there is, as before.
pub fn must_be_on(ctx: &Ctx) -> Result<()> {
    if on(ctx) {
        Ok(())
    } else {
        Err(WireError::invalid("Sandboxes on your own accounts are off: turn on sandbox.byoc in Settings → Computers → Sandboxes first."))
    }
}

fn store(ctx: &Ctx) -> Result<Store> {
    Ok(ctx.service::<Store>()?.as_ref().clone())
}

fn secrets(ctx: &Ctx) -> Result<SecretsService> {
    services::secrets(ctx)
}

pub fn secret_key(dest: &str, field: &str) -> String {
    format!("sandbox/dest:{dest}:{field}")
}
pub fn login_key(agent: &str) -> String {
    format!("sandbox/login:{agent}")
}
pub const ENV_PREFIX: &str = "sandbox/env:";

/// Every destination's row, by name.
pub async fn rows(ctx: &Ctx) -> Result<Vec<Row>> {
    let st = store(ctx)?;
    st.read_async(|r| r.query(DESTINATION.kind, &Query::default())).await.map_err(WireError::from)
}

async fn row(ctx: &Ctx, name: &str) -> Result<Row> {
    let st = store(ctx)?;
    let key = name.to_owned();
    st.read_async(move |r| r.get(DESTINATION.kind, key))
        .await
        .map_err(WireError::from)?
        .ok_or_else(|| WireError::not_found(format!("There's no sandbox destination called {name}.")))
}

fn str_of<'a>(r: &'a Row, k: &str) -> &'a str {
    r.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn config_of(r: &Row) -> BTreeMap<String, Value> {
    r.get("config").and_then(Value::as_object).map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
}

/// The provider with this id, when one is on.
pub fn provider(ctx: &Ctx, id: &str) -> Option<Arc<dyn SandboxProvider>> {
    ctx.contributions(&PROVIDER).into_iter().find(|p| p.meta().id == id)
}

/// This computer's own id for the sandboxes it makes (`wisp-host`), made the first time it's asked.
pub async fn host_id(ctx: &Ctx) -> Result<String> {
    let st = store(ctx)?;
    let kept = st.read_async(|r| r.get(META.kind, "host".to_owned())).await.map_err(WireError::from)?;
    if let Some(v) = kept.as_ref().and_then(|r| r.get("v")).and_then(Value::as_str).filter(|v| !v.is_empty()) {
        return Ok(v.to_owned());
    }
    let id = format!("h{}", hex(&rand::random::<[u8; 6]>()));
    let mut row = Map::new();
    row.insert("k".into(), json!("host"));
    row.insert("v".into(), json!(id));
    st.write(move |w| w.upsert(META.kind, row).map(|_| ())).await.map_err(WireError::from)?;
    Ok(id)
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// One destination, ready for a provider call: its row, its provider (on now), its secret fields read now.
pub struct Resolved {
    pub row: Row,
    pub provider: Arc<dyn SandboxProvider>,
    pub meta: ProviderMeta,
    pub cfg: DestConfig,
}

impl std::fmt::Debug for Resolved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resolved").field("meta", &self.meta.id).field("cfg", &self.cfg).finish_non_exhaustive()
    }
}

impl Resolved {
    pub fn max_sandboxes(&self) -> u32 {
        cd::bounded(self.cfg.config.get("maxSandboxes"), cd::DEFAULT_MAX_SANDBOXES, cd::MAX_SANDBOXES_CAP)
    }
    pub fn lifetime_hours(&self) -> u32 {
        cd::bounded(self.cfg.config.get("maxLifetimeHours"), cd::DEFAULT_LIFETIME_HOURS, cd::LIFETIME_HOURS_CAP)
    }
    pub fn agents(&self) -> AgentPolicy {
        policy_of(&self.cfg.config)
    }
}

fn policy_of(config: &BTreeMap<String, Value>) -> AgentPolicy {
    config.get("agents").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub async fn resolve(ctx: &Ctx, name: &str) -> Result<Resolved> {
    let row = row(ctx, name).await?;
    let pid = str_of(&row, "provider").to_owned();
    let provider = provider(ctx, &pid).ok_or_else(|| {
        WireError::unavailable(format!("{name} runs on {pid}, which isn't on: turn its plugin on in Settings → Plugins."))
    })?;
    let meta = provider.meta();
    let mut secrets_of = BTreeMap::new();
    for f in meta.fields.iter().filter(|f| f.secret) {
        // an `op://` reference is read now (ADR-0190); a reference nothing reads counts as unset
        if let Some(v) = services::reveal(ctx, &secret_key(name, &f.key)).await? {
            secrets_of.insert(f.key.clone(), v);
        }
    }
    let cfg = DestConfig {
        name: name.to_owned(),
        provider: pid,
        config: config_of(&row),
        secrets: secrets_of,
        bootstrap_state: row.get("bootstrapState").cloned().unwrap_or(Value::Null),
        host: host_id(ctx).await?,
    };
    Ok(Resolved { row, provider, meta, cfg })
}

/// Which secret fields of a destination are set (never their values).
async fn secrets_set(ctx: &Ctx, name: &str) -> Vec<String> {
    let Ok(sec) = secrets(ctx) else { return Vec::new() };
    let prefix = format!("sandbox/dest:{name}:");
    sec.keys(&prefix).await.unwrap_or_default().into_iter().filter_map(|k| k.strip_prefix(&prefix).map(str::to_owned)).collect()
}

/// A destination as Settings shows it; `active`: its sandboxes held here now.
pub async fn view(ctx: &Ctx, r: &Row, active: u32, default: Option<&str>) -> api::DestView {
    let name = str_of(r, "name").to_owned();
    let pid = str_of(r, "provider").to_owned();
    let prov = provider(ctx, &pid);
    let config = config_of(r);
    api::DestView {
        label: prov.as_ref().map_or_else(|| pid.clone(), |p| p.meta().label),
        missing: prov.is_none(),
        secrets: secrets_set(ctx, &name).await,
        bootstrapped_at: r.get("bootstrappedAt").and_then(Value::as_i64),
        agents: policy_of(&config),
        max_sandboxes: cd::bounded(config.get("maxSandboxes"), cd::DEFAULT_MAX_SANDBOXES, cd::MAX_SANDBOXES_CAP),
        max_lifetime_hours: cd::bounded(config.get("maxLifetimeHours"), cd::DEFAULT_LIFETIME_HOURS, cd::LIFETIME_HOURS_CAP),
        default: default == Some(name.as_str()),
        active,
        provider: pid,
        config,
        name,
    }
}

/// `sandbox.defaultDestination`, when set.
pub fn default_name(ctx: &Ctx) -> Option<String> {
    ctx.setting(api::DEFAULT_SETTING).and_then(|v| v.as_str().map(str::to_owned)).filter(|s| !s.is_empty())
}

/// `sandbox.dest.list`: the switch, the default, every destination with its sandboxes here now.
pub async fn list(ctx: &Ctx, call: &Call) -> Result<api::DestList> {
    let on = on(ctx);
    let default = default_name(ctx);
    if !on {
        return Ok(api::DestList { on, default, destinations: Vec::new() });
    }
    let held = crate::make::held(ctx, call).await;
    let mut destinations = Vec::new();
    for r in rows(ctx).await? {
        let name = str_of(&r, "name");
        let active = u32::try_from(held.iter().filter(|h| h.destination == name).count()).unwrap_or(u32::MAX);
        destinations.push(view(ctx, &r, active, default.as_deref()).await);
    }
    Ok(api::DestList { on, default, destinations })
}

/// `sandbox.providers`: every provider on now, and what each found here already.
pub async fn providers(ctx: &Ctx) -> Result<api::Providers> {
    must_be_on(ctx)?;
    let mut out = Vec::new();
    for p in ctx.contributions(&PROVIDER) {
        let detected = p.detect().await.unwrap_or_else(|e| {
            tracing::info!(provider = %p.meta().id, "sandbox: detect: {}", e.message);
            None
        });
        out.push(api::ProviderView { meta: p.meta(), detected });
    }
    Ok(api::Providers { providers: out })
}

/// Keys a destination's config may not carry: anything that looks like a secret goes in `secrets`.
fn looks_secret(k: &str) -> bool {
    let k = k.to_ascii_lowercase();
    ["token", "secret", "password", "key", "credential"].iter().any(|w| k.contains(w)) && !k.ends_with("id") && k != "keyname"
}

/// `sandbox.dest.add`: a destination saved (or updated) by name; its secret fields to secrets.json, the rest to its row.
pub async fn add(ctx: &Ctx, call: &Call, a: api::DestAddArgs) -> Result<api::DestView> {
    must_be_on(ctx)?;
    cd::name_ok(&a.name).map_err(WireError::invalid)?;
    let prov = provider(ctx, &a.provider).ok_or_else(|| {
        let ids: Vec<String> = ctx.contributions(&PROVIDER).iter().map(|p| p.meta().id).collect();
        WireError::invalid(format!("{} isn't a sandbox provider here. Pick one of: {}.", a.provider, ids.join(", ")))
    })?;
    let meta = prov.meta();
    let secret_fields: Vec<&str> = meta.fields.iter().filter(|f| f.secret).map(|f| f.key.as_str()).collect();
    if let Some(k) = a.config.keys().find(|k| secret_fields.contains(&k.as_str()) || looks_secret(k)) {
        return Err(WireError::invalid(format!("{k} is a secret: send it in secrets, never in config (it would be kept in plain sight).")));
    }
    if let Some(k) = a.secrets.keys().find(|k| !secret_fields.contains(&k.as_str())) {
        return Err(WireError::invalid(format!("{} takes no secret called {k}.", meta.label)));
    }
    if let Some(v) = a.config.get("agents")
        && serde_json::from_value::<AgentPolicy>(v.clone()).is_err()
    {
        return Err(WireError::invalid("agents is allow, default-only or deny."));
    }
    let prev = row(ctx, &a.name).await.ok();
    if let Some(p) = &prev
        && str_of(p, "provider") != a.provider
    {
        return Err(WireError::conflict(format!("{} runs on {} already: remove it first to move it.", a.name, str_of(p, "provider"))));
    }
    let sec = secrets(ctx)?;
    for (k, v) in &a.secrets {
        let key = secret_key(&a.name, k);
        if v.is_empty() { sec.delete(&key).await? } else { sec.set(&key, v).await? }
    }
    let now = crate::make::now(ctx);
    let mut config: Map<String, Value> =
        prev.as_ref().and_then(|p| p.get("config")).and_then(Value::as_object).cloned().unwrap_or_default();
    // a paid cloud destination is default-only for agents unless the user says (ADR-0192 §2)
    if prev.is_none() && !a.config.contains_key("agents") {
        config.insert("agents".into(), json!(if meta.local { "allow" } else { "default-only" }));
    }
    for (k, v) in a.config {
        if v.is_null() {
            config.remove(&k);
        } else {
            config.insert(k, v);
        }
    }
    let mut r = prev.unwrap_or_default();
    r.insert("name".into(), json!(a.name));
    r.insert("provider".into(), json!(a.provider));
    r.insert("config".into(), Value::Object(config));
    r.insert("at".into(), json!(now));
    let st = store(ctx)?;
    let w = r.clone();
    st.write(move |tx| tx.upsert(DESTINATION.kind, w).map(|_| ())).await.map_err(WireError::from)?;
    let held = crate::make::held(ctx, call).await;
    let active = u32::try_from(held.iter().filter(|h| h.destination == a.name).count()).unwrap_or(u32::MAX);
    Ok(view(ctx, &r, active, default_name(ctx).as_deref()).await)
}

/// A setup's steps, kept as they go (the answer lists them; ADR-0017's live progress comes with Settings' wave).
#[derive(Default)]
struct Steps(Mutex<Vec<api::SetupStep>>);

impl SetupIo for Steps {
    fn step(&self, id: &str, label: &str, state: StepState, detail: Option<&str>) {
        let state = serde_json::to_value(state).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let s = api::SetupStep { id: id.to_owned(), label: label.to_owned(), state, detail: detail.map(str::to_owned) };
        match g.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = s,
            None => g.push(s),
        }
    }
}

/// `sandbox.dest.setup` / `sandbox.dest.refresh`: the provider's one-time setup (or its image's refresh), its state kept.
pub async fn setup(ctx: &Ctx, call: &Call, name: &str, refresh: bool) -> Result<api::DestSetup> {
    must_be_on(ctx)?;
    let r = resolve(ctx, name).await?;
    let steps = Steps::default();
    let out = if refresh { r.provider.refresh_image(&r.cfg, &steps).await? } else { r.provider.bootstrap(&r.cfg, &steps).await? };
    let mut row = r.row.clone();
    row.insert("bootstrapState".into(), out.state);
    row.insert("bootstrappedAt".into(), json!(crate::make::now(ctx)));
    let st = store(ctx)?;
    let w = row.clone();
    st.write(move |tx| tx.upsert(DESTINATION.kind, w).map(|_| ())).await.map_err(WireError::from)?;
    let held = crate::make::held(ctx, call).await;
    let active = u32::try_from(held.iter().filter(|h| h.destination == name).count()).unwrap_or(u32::MAX);
    let steps = steps.0.into_inner().unwrap_or_else(PoisonError::into_inner);
    Ok(api::DestSetup { destination: view(ctx, &row, active, default_name(ctx).as_deref()).await, steps })
}

/// `sandbox.dest.test`: whether it can make sandboxes now.
pub async fn test(ctx: &Ctx, call: &Call, name: &str) -> Result<api::DestTest> {
    must_be_on(ctx)?;
    let r = resolve(ctx, name).await?;
    let status = r.provider.status(&r.cfg).await?;
    let held = crate::make::held(ctx, call).await;
    let active = u32::try_from(held.iter().filter(|h| h.destination == name).count()).unwrap_or(u32::MAX);
    Ok(api::DestTest { destination: view(ctx, &r.row, active, default_name(ctx).as_deref()).await, status })
}

/// `sandbox.dest.remove`: refused while sandboxes run there unless `force` (then they're deleted first); `teardown`
/// takes away what its setup made too. Its secrets go with it.
pub async fn remove(ctx: &Ctx, call: &Call, a: &api::DestRemoveArgs) -> Result<api::DestList> {
    must_be_on(ctx)?;
    let row = row(ctx, &a.name).await?;
    let held = crate::make::held(ctx, call).await;
    let here: Vec<&wisp_sandbox_core::Held> = held.iter().filter(|h| h.destination == a.name).collect();
    if !here.is_empty() && !a.force {
        return Err(WireError::conflict(format!(
            "{} sandbox{} still run on {}: delete them first, or remove it with force.",
            here.len(),
            if here.len() == 1 { "" } else { "es" },
            a.name
        )));
    }
    if !here.is_empty() {
        crate::make::drop_all(ctx, call, &here).await;
    }
    if a.teardown {
        let r = resolve(ctx, &a.name).await?;
        r.provider.teardown(&r.cfg).await?;
    }
    let sec = secrets(ctx)?;
    for k in sec.keys(&format!("sandbox/dest:{}:", a.name)).await? {
        sec.delete(&k).await?;
    }
    let st = store(ctx)?;
    let name = str_of(&row, "name").to_owned();
    st.write(move |tx| tx.del(DESTINATION.kind, name).map(|_| ())).await.map_err(WireError::from)?;
    if default_name(ctx).as_deref() == Some(a.name.as_str()) {
        ctx.set_setting(api::DEFAULT_SETTING, None)?;
    }
    list(ctx, call).await
}

/// `sandbox.default`: where a sandbox goes when none is named (empty: none; `grid`: the grid's).
pub async fn set_default(ctx: &Ctx, call: &Call, name: &str) -> Result<api::DestList> {
    must_be_on(ctx)?;
    let name = name.trim();
    if name.is_empty() {
        ctx.set_setting(api::DEFAULT_SETTING, None)?;
    } else {
        if name != cd::GRID {
            row(ctx, name).await?;
        }
        ctx.set_setting(api::DEFAULT_SETTING, Some(json!(name)))?;
    }
    list(ctx, call).await
}

/// The sign-ins and env vars kept here for BYOC sandboxes: `(agent → token, KEY → value)`, read now (`op://` too).
pub async fn local_secrets(ctx: &Ctx) -> Result<(BTreeMap<String, String>, BTreeMap<String, String>)> {
    let mut logins = BTreeMap::new();
    for (agent, _) in cd::LOGINS {
        if let Some(t) = services::reveal(ctx, &login_key(agent)).await? {
            logins.insert(agent.to_owned(), t);
        }
    }
    let mut env = BTreeMap::new();
    for k in secrets(ctx)?.keys(ENV_PREFIX).await? {
        let Some(name) = k.strip_prefix(ENV_PREFIX) else { continue };
        if let Some(v) = services::reveal(ctx, &k).await? {
            env.insert(name.to_owned(), v);
        }
    }
    Ok((logins, env))
}

/// The sign-ins kept here (names only).
pub async fn local_logins(ctx: &Ctx) -> Vec<String> {
    let Ok(sec) = secrets(ctx) else { return Vec::new() };
    let mut out = Vec::new();
    for (agent, _) in cd::LOGINS {
        if sec.get(&login_key(agent)).await.ok().flatten().is_some_and(|t| !t.is_empty()) {
            out.push(agent.to_owned());
        }
    }
    out
}

/// The env var names kept here.
pub async fn local_env_names(ctx: &Ctx) -> Vec<String> {
    let Ok(sec) = secrets(ctx) else { return Vec::new() };
    sec.keys(ENV_PREFIX).await.unwrap_or_default().into_iter().filter_map(|k| k.strip_prefix(ENV_PREFIX).map(str::to_owned)).collect()
}

/// A sign-in kept here for BYOC sandboxes (empty: taken out).
pub async fn set_login(ctx: &Ctx, agent: &str, token: &str) -> Result<()> {
    let sec = secrets(ctx)?;
    if token.is_empty() { sec.delete(&login_key(agent)).await } else { sec.set(&login_key(agent), token).await }
}

/// An env var kept here for BYOC sandboxes (empty: taken out).
pub async fn set_env(ctx: &Ctx, key: &str, value: &str) -> Result<()> {
    cd::env_key_ok(key).map_err(WireError::invalid)?;
    let sec = secrets(ctx)?;
    let k = format!("{ENV_PREFIX}{key}");
    if value.is_empty() { sec.delete(&k).await } else { sec.set(&k, value).await }
}
