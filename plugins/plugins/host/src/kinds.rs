//! wisp.plugins' resource kind (ADR-0028): which plugins are on, their config, and users' plugins (a path,
//! gist or URL, a version pin). `enabled` is acted on: applying it switches the plugin on or off through
//! the kernel, and the stored state is put back at start (removing the resource switches it back on).
//! `source`, `version` and `config` are kept as declared until installing users' plugins lands.

use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisp_kernel::{BoxFuture, Call, Ctx, Result, Setup};
use wisp_resources_api::{KindInfo, Op, OpKind, RESOURCE_KIND, Resource, ResourceKind, StoredKind, schema_of};

/// A plugin by its id (`wisp.telegram`, `user.mine`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PluginSpec {
    /// on or off
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// where a user's plugin comes from: a path, `gist:<id>` or a URL
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// the version it stays on
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// its own configuration
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<Value>,
}

fn enabled(spec: &Value) -> Option<bool> {
    spec.get("enabled").and_then(Value::as_bool)
}

/// What the kernel should do for this op: `Some(on)`, or nothing when it doesn't say.
fn wanted(op: &Op) -> Option<bool> {
    if op.op == OpKind::Delete { Some(true) } else { enabled(&op.spec) }
}

struct PluginKind(Arc<StoredKind>);

impl ResourceKind for PluginKind {
    fn info(&self) -> KindInfo {
        self.0.info()
    }
    /// The kept switches of the plugins there are: one taken out (or never installed here) isn't exported (setup
    /// audit F20: a removed plugin stayed in `wisp export`, enabled).
    fn read<'a>(&'a self, call: &'a Call) -> BoxFuture<'a, Result<Vec<Resource>>> {
        Box::pin(async move {
            let there: Vec<String> = self.0.ctx.plugins().map(|ps| ps.into_iter().map(|p| p.id).collect()).unwrap_or_default();
            Ok(self.0.read(call).await?.into_iter().filter(|r| there.contains(&r.name)).collect())
        })
    }
    fn describe(&self, op: &Op) -> Option<String> {
        wanted(op).map(|on| format!("switches {} {}", op.name, if on { "on" } else { "off" }))
    }
    fn apply<'a>(&'a self, call: &'a Call, op: &'a Op) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if let Some(on) = wanted(op) {
                // the kernel refuses an unknown plugin or wisp.plugins itself: nothing is stored then.
                crate::find(&self.0.ctx, &op.name)?;
                let was = self.0.ctx.plugins()?.iter().any(|p| p.id == op.name && crate::swap::is_on(&p.state));
                if on && !was && self.0.ctx.service::<wisp_kernel::services::Paths>().is_ok() {
                    // kept as its own switch keeps it: what its folder asks for later isn't given
                    crate::install::load_from_its_folder(&self.0.ctx, &op.name, true, None).await?;
                }
                self.0.ctx.set_plugin_enabled(&op.name, on).await?;
                if on
                    && !was
                    && op.name.starts_with("user.")
                    && let Ok(p) = self.0.ctx.service::<wisp_kernel::services::Paths>()
                {
                    crate::kept::turned_on(&p.join("plugins"), &op.name).await;
                }
                crate::styles::changed(&self.0.ctx, &op.name);
            }
            self.0.apply(call, op).await
        })
    }
}

async fn put_back(ctx: &Ctx, inner: &StoredKind) {
    for (name, spec) in inner.specs().await.unwrap_or_default() {
        // a user's plugin starts off (ADR-0046): the ones you switched on come back on
        let on = enabled(&spec);
        let want = if name.starts_with("user.") { on.filter(|x| *x) } else { on.filter(|x| !*x) };
        // one that was on before wisp kept anything is kept from now on
        if want == Some(true)
            && let Ok(root) = ctx.service::<wisp_kernel::services::Paths>().map(|p| p.join("plugins"))
            && !crate::kept::has_copy(&root, &name)
            && !crate::kept::runs_its_folder(&root, &name)
            && let Err(e) = crate::install::load_from_its_folder(ctx, &name, true, None).await
        {
            tracing::warn!(plugin = %name, "it stays off: {}", e.message);
            continue;
        }
        if let Some(on) = want
            && let Err(e) = ctx.set_plugin_enabled(&name, on).await
        {
            tracing::warn!(plugin = %name, "not switched {}: {}", if on { "on" } else { "off" }, e.message);
        }
    }
}

/// A user's plugin switched on or off (ADR-0046) is kept as its `plugin` resource, so it comes back that way.
pub async fn remember(inner: &StoredKind, call: &Call, id: &str, on: bool) -> Result<()> {
    if !id.starts_with("user.") {
        return Ok(());
    }
    let had = inner.specs().await?.into_iter().any(|(n, _)| n == id);
    let op = Op {
        op: if had { OpKind::Update } else { OpKind::Create },
        kind: "plugin".into(),
        name: id.to_owned(),
        spec: serde_json::json!({ "enabled": on }),
        id: None,
        changes: Vec::new(),
        before: None,
    };
    inner.apply(call, &op).await
}

/// A user's plugin taken out: its kept switch goes with it.
pub async fn forget(inner: &StoredKind, call: &Call, id: &str) -> Result<()> {
    if !inner.specs().await?.into_iter().any(|(n, _)| n == id) {
        return Ok(());
    }
    let op = Op {
        op: OpKind::Delete,
        kind: "plugin".into(),
        name: id.to_owned(),
        spec: serde_json::json!({}),
        id: None,
        changes: Vec::new(),
        before: None,
    };
    inner.apply(call, &op).await
}

pub fn register(s: &mut Setup) -> Arc<StoredKind> {
    let inner = Arc::new(StoredKind::new(
        KindInfo::new("plugin", "plugins", "wisp.plugins", schema_of::<PluginSpec>()).order(2).sensitive(),
        s.ctx(),
    ));
    let k: Arc<dyn ResourceKind> = Arc::new(PluginKind(inner.clone()));
    s.contribute(&RESOURCE_KIND, k);
    let back = inner.clone();
    s.on_start(move |ctx| async move {
        put_back(&ctx, &back).await;
        Ok(())
    });
    inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn delete_switches_back_on_and_a_silent_spec_does_nothing() {
        let op = |op, spec| Op { op, kind: "plugin".into(), name: "wisp.x".into(), spec, id: None, changes: vec![], before: None };
        assert_eq!(wanted(&op(OpKind::Create, json!({ "enabled": false }))), Some(false));
        assert_eq!(wanted(&op(OpKind::Create, json!({ "version": "1" }))), None);
        assert_eq!(wanted(&op(OpKind::Delete, json!({}))), Some(true));
    }
}
