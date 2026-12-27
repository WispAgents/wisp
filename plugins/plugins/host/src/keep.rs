//! What a plugin keeps for itself (ADR-0287): words, numbers, lists, by a name of its own, in this wisp's store. It
//! reads and writes only its own, and it goes when the plugin is taken out.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisp_kernel::{Call, Ctx, Result, Setup, WireError};
use wisp_plugins_core::run_piece::KEEPS_NEED;
use wisp_store::{Col, EntityDef, Migration, Query, Row, Store};

/// The largest thing it keeps under one name, and how many names it has.
pub const LARGEST: usize = 100 * 1024;
pub const NAMES: u64 = 200;

const MIGRATIONS: &[Migration] = &[Migration::sql(
    1,
    "CREATE TABLE plugins_kept (id TEXT PRIMARY KEY, plugin TEXT NOT NULL, name TEXT NOT NULL, body TEXT NOT NULL) STRICT;
     CREATE INDEX plugins_kept_plugin ON plugins_kept (plugin);",
)];

/// Its own business: a topic no screen asks for.
fn topics(_: &Row) -> Vec<String> {
    vec!["plugin:wisp.plugins:kept".into()]
}

const KEPT: EntityDef = EntityDef {
    kind: "plugins.kept",
    table: "plugins_kept",
    key: "id",
    columns: &[("id", Col::Text), ("plugin", Col::Text), ("name", Col::Text), ("body", Col::Text)],
    json_columns: &["body"],
    parent: None,
    seq: None,
    topics,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KeepArgs {
    pub name: String,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptArgs {
    pub name: String,
}

/// `plugins.keep`: null under a name takes it away.
#[derive(Debug)]
pub struct Keep;
impl wisp_kernel::Command for Keep {
    const ID: &'static str = "plugins.keep";
    const PERMISSION: Option<&'static str> = Some(KEEPS_NEED);
    type Args = KeepArgs;
    type Out = Value;
    fn args_ts() -> Option<String> {
        Some("{ \n/**\n * the name it's kept under\n */\nname: string, \n/**\n * anything JSON holds; null takes it away\n */\nvalue: unknown, }".to_owned())
    }
}

/// `plugins.kept`: what's under a name, or null.
#[derive(Debug)]
pub struct Kept;
impl wisp_kernel::Command for Kept {
    const ID: &'static str = "plugins.kept";
    const PERMISSION: Option<&'static str> = Some(KEEPS_NEED);
    const READ_ONLY: bool = true;
    type Args = KeptArgs;
    type Out = Value;
    fn args_ts() -> Option<String> {
        Some("{ \n/**\n * the name it's kept under\n */\nname: string, }".to_owned())
    }
}

fn internal(e: impl std::fmt::Display) -> WireError {
    WireError::internal(e.to_string())
}

/// The plugin that asks: what's kept is a plugin's, never yours or an agent's.
fn whose(call: &Call) -> Option<String> {
    call.caller().set.strip_prefix("plugin:").map(str::to_owned)
}

fn key(plugin: &str, name: &str) -> Result<String> {
    if name.is_empty() || name.len() > 100 || name.chars().any(char::is_control) {
        return Err(WireError::invalid("name: 1 to 100 letters"));
    }
    Ok(format!("{plugin}/{name}"))
}

async fn keep(ctx: &Ctx, call: &Call, a: KeepArgs) -> Result<Value> {
    let Some(plugin) = whose(call) else {
        return Err(WireError::invalid("only a plugin keeps data of its own"));
    };
    let id = key(&plugin, &a.name)?;
    let size = a.value.to_string().len();
    if size > LARGEST {
        return Err(WireError::invalid(format!("value: {} KB, and {} KB is the most under one name", size.div_ceil(1024), LARGEST / 1024)));
    }
    let full = ctx
        .service::<Store>()?
        .write(move |w| {
            if a.value.is_null() {
                return w.del(KEPT.kind, id).map(|_| false);
            }
            if w.get(KEPT.kind, id.clone())?.is_none() && w.count(KEPT.kind, &Query::new().eq("plugin", plugin.clone()))? >= NAMES {
                return Ok(true);
            }
            let row = Row::from_iter([
                ("id".into(), json!(id)),
                ("plugin".into(), json!(plugin)),
                ("name".into(), json!(a.name)),
                ("body".into(), a.value),
            ]);
            w.upsert(KEPT.kind, row).map(|_| false)
        })
        .await
        .map_err(internal)?;
    if full {
        return Err(WireError::invalid(format!("it keeps {NAMES} things already: take one away first (null)")));
    }
    Ok(Value::Null)
}

async fn kept(ctx: &Ctx, call: &Call, a: KeptArgs) -> Result<Value> {
    // someone trying it: it has kept nothing yet
    let Some(plugin) = whose(call) else { return Ok(Value::Null) };
    let id = key(&plugin, &a.name)?;
    let row = ctx.service::<Store>()?.read_async(move |r| r.get(KEPT.kind, id)).await.map_err(internal)?;
    Ok(row.and_then(|r| r.get("body").cloned()).unwrap_or_default())
}

/// A plugin taken out takes what it kept with it.
pub(crate) async fn clear(ctx: &Ctx, plugin: &str) {
    let Ok(store) = ctx.service::<Store>() else { return };
    let plugin = plugin.to_owned();
    let done = store
        .write(move |w| {
            for row in w.query(KEPT.kind, &Query::new().eq("plugin", plugin))? {
                if let Some(id) = row.get("id").and_then(Value::as_str) {
                    w.del(KEPT.kind, id.to_owned())?;
                }
            }
            Ok(())
        })
        .await;
    if let Err(e) = done {
        tracing::warn!("what it kept stays: {e}");
    }
}

pub(crate) fn register(s: &mut Setup) {
    s.on_start(|ctx| async move {
        // a wisp without a store (a test's) keeps nothing
        let Ok(store) = ctx.service::<Store>() else { return Ok(()) };
        store.migrate("plugins", MIGRATIONS).map_err(internal)?;
        store.define_entity(KEPT).map_err(internal)
    });
    s.command::<Keep, _, _>(|ctx, call, a| async move { keep(&ctx, &call, a).await });
    s.command::<Kept, _, _>(|ctx, call, a| async move { kept(&ctx, &call, a).await });
}
