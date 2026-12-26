//! A sandbox on one of the user's own destinations (ADR-0192): the provider makes it with nothing secret, its wisp
//! answers its open health, this computer claims it (the nonce behind its hash, its bearer, its runs' sign-ins and env:
//! §3.2), and only then is it a machine here (`sandbox-http`, the bearer as the machine's secret). From there it is a
//! sandbox like the grid's: waited for, seeded, worked in, dropped with its owner.
use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::Digest as _;
use wisp_kernel::{Call, Ctx, Result, WireError};
use wisp_machines_api::commands as m;
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, SANDBOX_HTTP};
use wisp_sandbox_api::{self as api, SandboxView};
use wisp_sandbox_core::{Held, dest as cd};

use crate::dest::{self, hex};
use crate::http;

/// The destination may sit on a private network (its config says so, and its provider can).
fn private(r: &dest::Resolved) -> bool {
    r.meta.caps.private_network && r.cfg.config.get("privateNetwork").and_then(Value::as_bool).unwrap_or(false)
}

fn num(r: &dest::Resolved, k: &str) -> Option<u32> {
    r.cfg.config.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

/// What a box is made with: its id, its claim's hash, its deadline, whose it is. Never a secret.
pub fn spec(r: &dest::Resolved, sandbox: &str, name: &str, nonce: &[u8; 32], now_ms: i64) -> CreateSpec {
    CreateSpec {
        sandbox_id: sandbox.to_owned(),
        name: name.chars().take(60).collect(),
        claim_hash: format!("sha256:{}", hex(&sha2::Sha256::digest(nonce))),
        deadline_ms: Some(cd::deadline(now_ms, r.lifetime_hours())),
        cpu_millis: num(r, "cpuMillis"),
        memory_mb: num(r, "memoryMb"),
        labels: BTreeMap::from([
            ("wisp-managed".to_owned(), "true".to_owned()),
            ("wisp-host".to_owned(), r.cfg.host.clone()),
            ("wisp-sandbox".to_owned(), sandbox.to_owned()),
        ]),
        self_tls: r.meta.self_tls,
    }
}

/// The sandboxes held here on `dest`, against its cap: a full one fails at once (a crew job waits and tries again).
fn full(dest: &str, have: usize, max: u32) -> WireError {
    WireError::invalid(format!(
        "{dest} has {have} sandboxes, the most it keeps ({max}). Delete one in Settings → Computers → Sandboxes, or raise its maxSandboxes."
    ))
    .with_details(json!({ "code": api::CAP_CODE, "have": have, "max": max }))
}

/// A new sandbox on `dest`, claimed and kept as a machine here: `(machine, sandbox id)`. Whatever fails after the
/// provider made it deletes it there: left behind, it would bill the user and hold one of the destination's slots.
pub async fn make(ctx: &Ctx, call: &Call, dest_name: &str, name: &str) -> Result<(String, String)> {
    let r = dest::resolve(ctx, dest_name).await?;
    let have = crate::make::held(ctx, call).await.iter().filter(|h| h.destination == dest_name).count();
    let max = r.max_sandboxes();
    if have >= usize::try_from(max).unwrap_or(usize::MAX) {
        return Err(full(dest_name, have, max));
    }
    let sandbox = hex(&rand::random::<[u8; 4]>());
    let nonce: [u8; 32] = rand::random();
    let bearer = format!("wsb_{sandbox}_{}", hex(&rand::random::<[u8; 32]>()));
    let created = r.provider.create(&r.cfg, spec(&r, &sandbox, name, &nonce, crate::make::now(ctx))).await?;
    let up = async {
        if r.meta.self_tls && created.tls_pin.is_none() {
            // never trusted on first use: without the pin from its control plane, nothing proves who answers
            return Err(WireError::unavailable(format!("{} made a sandbox but gave no certificate pin for it.", r.meta.label)));
        }
        let mut t = http::target(&created.endpoint, r.meta.local, private(&r), http::host_port(ctx), created.tls_pin.as_deref())
            .await
            .map_err(WireError::invalid)?;
        t.door = http::Door::new(ctx, dest_name, &created.id);
        http::wait_health(&t, Duration::from_millis(r.meta.boot_timeout_ms.max(5_000))).await?;
        let (logins, env) = dest::local_secrets(ctx).await?;
        http::claim(&t, &hex(&nonce), &bearer, &cd::claim_env(&logins, &env)).await?;
        let data = BTreeMap::from([
            ("sandbox".to_owned(), json!(sandbox)),
            ("destination".to_owned(), json!(dest_name)),
            ("provider".to_owned(), json!(r.cfg.provider)),
            ("remote".to_owned(), json!(created.id)),
            ("url".to_owned(), json!(created.endpoint)),
            ("local".to_owned(), json!(r.meta.local)),
            ("private".to_owned(), json!(private(&r))),
        ]);
        let mut data = data;
        if let Some(p) = &created.tls_pin {
            // not a secret: what the box's certificate hashes to, as its provider's authenticated logs said
            data.insert("tlsPin".to_owned(), json!(p));
        }
        let add = m::AddArgs {
            name: Some(name.chars().take(60).collect()),
            transport: Some(SANDBOX_HTTP.to_owned()),
            data,
            // the bearer goes to secrets.json under the machine, never its row
            token: Some(bearer.clone()),
            connect: Some(true),
            auto_connect: Some(true),
            ..m::AddArgs::default()
        };
        ctx.run::<m::Add>(call, add).await.map(|p| p.id)
    };
    match up.await {
        Ok(machine) => Ok((machine, sandbox)),
        Err(e) => {
            if let Err(rm) = r.provider.remove(&r.cfg, &created.id).await {
                tracing::warn!(dest = dest_name, "sandbox: a failed sandbox couldn't be deleted there: {}", rm.message);
            }
            Err(e)
        }
    }
}

/// Deletes one on its destination, then its machine here. `false`: it couldn't be (the sweep tries again).
pub async fn drop_one(ctx: &Ctx, call: &Call, h: &Held) -> bool {
    let removed = async {
        let r = dest::resolve(ctx, &h.destination).await?;
        if !h.remote.is_empty() {
            r.provider.remove(&r.cfg, &h.remote).await?;
        }
        ctx.run::<m::Remove>(call, m::IdArgs { id: h.machine.clone() }).await.map(|_| ())
    };
    match removed.await {
        Ok(()) => {
            crate::kept::dropped(ctx, call, h).await;
            true
        }
        Err(e) => {
            tracing::warn!(sandbox = %h.sandbox, dest = %h.destination, "a sandbox's drop failed, the sweep tries again: {}", e.message);
            false
        }
    }
}

/// One sandbox a destination holds that no machine here keeps, by its sandbox id: deleted there. Only this computer's
/// own (its `wisp-host`): another computer's running work on a shared account is never deleted from here by default.
pub async fn drop_elsewhere(ctx: &Ctx, dest_name: &str, sandbox: &str) -> Result<()> {
    let r = dest::resolve(ctx, dest_name).await?;
    let remote = r.provider.list(&r.cfg).await?.into_iter().find(|s| s.sandbox == sandbox);
    let Some(s) = remote else {
        return Err(WireError::not_found(format!("{dest_name} holds no sandbox {sandbox}.")));
    };
    if !cd::offered(&s.host, &r.cfg.host, false) {
        return Err(WireError::forbidden(format!("{sandbox} on {dest_name} was made by another computer: delete it from there.")));
    }
    r.provider.remove(&r.cfg, &s.id).await
}

fn state_word(s: &RemoteSandbox) -> String {
    serde_json::to_value(s.state).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// The sandboxes each destination holds that no machine here keeps and this computer made: Settings lists them so
/// none bills on unseen. A destination that can't be asked is skipped (its own row says why in Test).
pub async fn elsewhere(ctx: &Ctx, held: &[Held]) -> Vec<SandboxView> {
    let mut out = Vec::new();
    let Ok(rows) = dest::rows(ctx).await else { return out };
    for row in rows {
        let Some(name) = row.get("name").and_then(Value::as_str) else { continue };
        let Ok(r) = dest::resolve(ctx, name).await else { continue };
        let Ok(list) = r.provider.list(&r.cfg).await else { continue };
        for s in list {
            let kept = held.iter().any(|h| h.destination == name && (h.sandbox == s.sandbox || h.remote == s.id));
            if kept || !cd::offered(&s.host, &r.cfg.host, false) {
                continue;
            }
            out.push(SandboxView {
                state: state_word(&s),
                name: if s.name.is_empty() { s.sandbox.clone() } else { s.name },
                sandbox: s.sandbox,
                owner: Value::Null,
                elsewhere: true,
                destination: Some(name.to_owned()),
                provider: Some(r.cfg.provider.clone()),
                ..SandboxView::default()
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use wisp_sandbox_api::provider::{DestConfig, ProviderMeta};

    /// ADR-0192 edge case (the host's half; each provider's request builder has its own golden): what a provider is
    /// handed to make a box holds the claim's hash, never the nonce, a bearer, a sign-in or a user env var.
    #[test]
    fn secrets_never_appear_in_provider_create_request() {
        let r = dest::Resolved {
            row: serde_json::Map::new(),
            provider: std::sync::Arc::new(Never),
            meta: ProviderMeta::default(),
            cfg: DestConfig {
                name: "docker".into(),
                provider: "docker".into(),
                secrets: BTreeMap::from([("token".into(), "dest-api-token".into())]),
                host: "h0011".into(),
                ..DestConfig::default()
            },
        };
        let nonce = [42u8; 32];
        let s = spec(&r, "0123abcd", "fix the login", &nonce, 1_000);
        let all = serde_json::to_string(&(&s, s.env())).unwrap();
        assert!(!all.contains(&hex(&nonce)), "the nonce never leaves this computer but in the claim");
        assert!(!all.contains("dest-api-token") && !all.contains("wsb_"), "{all}");
        assert!(s.claim_hash.starts_with("sha256:") && s.claim_hash.len() == 71);
        assert_eq!(s.labels.get("wisp-host").map(String::as_str), Some("h0011"));
        assert_eq!(s.deadline_ms, Some(1_000 + 8 * 3_600_000), "8 hours unless the destination says");
    }

    struct Never;
    impl wisp_sandbox_api::provider::SandboxProvider for Never {
        fn meta(&self) -> ProviderMeta {
            ProviderMeta::default()
        }
        fn detect(&self) -> wisp_kernel::BoxFuture<'_, Result<Option<wisp_sandbox_api::provider::DetectedConfig>>> {
            Box::pin(async { Ok(None) })
        }
        fn status<'a>(&'a self, _: &'a DestConfig) -> wisp_kernel::BoxFuture<'a, Result<wisp_sandbox_api::provider::ProviderStatus>> {
            Box::pin(async { Err(WireError::internal("never")) })
        }
        fn bootstrap<'a>(
            &'a self,
            _: &'a DestConfig,
            _: &'a dyn wisp_sandbox_api::provider::SetupIo,
        ) -> wisp_kernel::BoxFuture<'a, Result<wisp_sandbox_api::provider::BootstrapOut>> {
            Box::pin(async { Err(WireError::internal("never")) })
        }
        fn teardown<'a>(&'a self, _: &'a DestConfig) -> wisp_kernel::BoxFuture<'a, Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn create<'a>(
            &'a self,
            _: &'a DestConfig,
            _: CreateSpec,
        ) -> wisp_kernel::BoxFuture<'a, Result<wisp_sandbox_api::provider::CreatedSandbox>> {
            Box::pin(async { Err(WireError::internal("never")) })
        }
        fn list<'a>(&'a self, _: &'a DestConfig) -> wisp_kernel::BoxFuture<'a, Result<Vec<RemoteSandbox>>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn remove<'a>(&'a self, _: &'a DestConfig, _: &'a str) -> wisp_kernel::BoxFuture<'a, Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn probe<'a>(
            &'a self,
            _: &'a DestConfig,
            _: &'a str,
        ) -> wisp_kernel::BoxFuture<'a, Result<wisp_sandbox_api::provider::RemoteState>> {
            Box::pin(async { Ok(wisp_sandbox_api::provider::RemoteState::Gone) })
        }
    }
}
