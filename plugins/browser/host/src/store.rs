//! wisp.browser's tables (ADR-0004): the browsers paired or asking (`browser_pair`, on the topic Settings → Chrome and
//! the pairing card read; never a key) and which project you used on each site (`browser_site`).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_browser_api::{KIND, PairRow, TOPIC};
use wisp_store::{Col, EntityDef, Migration, Query, Row, Store};

pub const OWNER: &str = "browser";

pub const MIGRATIONS: &[Migration] = &[Migration::sql(
    1,
    "CREATE TABLE browser_pair (id TEXT PRIMARY KEY, name TEXT NOT NULL, origin TEXT NOT NULL, state TEXT NOT NULL,
       code TEXT NOT NULL, created_at INTEGER NOT NULL, last_used INTEGER NOT NULL) STRICT;
     CREATE TABLE browser_site (site TEXT PRIMARY KEY, path TEXT NOT NULL, at INTEGER NOT NULL) STRICT;",
)];

/// No screen reads it, but the store keeps only rows on a topic.
pub const SITE_TOPIC: &str = "plugin:wisp.browser:sites";

pub const PAIR: EntityDef = EntityDef {
    kind: KIND,
    table: "browser_pair",
    key: "id",
    columns: &[
        ("id", Col::Text),
        ("name", Col::Text),
        ("origin", Col::Text),
        ("state", Col::Text),
        ("code", Col::Text),
        ("created_at", Col::Int),
        ("last_used", Col::Int),
    ],
    json_columns: &[],
    parent: None,
    seq: None,
    topics: |_| vec![TOPIC.into()],
};

pub const SITE: EntityDef = EntityDef {
    kind: "browser.site",
    table: "browser_site",
    key: "site",
    columns: &[("site", Col::Text), ("path", Col::Text), ("at", Col::Int)],
    json_columns: &[],
    parent: None,
    seq: None,
    topics: |_| vec![SITE_TOPIC.into()],
};

pub fn install(store: &Store) -> wisp_store::Result<()> {
    store.migrate(OWNER, MIGRATIONS)?;
    store.define_entity(PAIR)?;
    store.define_entity(SITE)
}

fn row_of(p: &PairRow) -> Row {
    let mut r = Row::new();
    r.insert("id".into(), json!(p.id));
    r.insert("name".into(), json!(p.name));
    r.insert("origin".into(), json!(p.origin));
    r.insert("state".into(), serde_json::to_value(p.state).unwrap_or(Value::Null));
    r.insert("code".into(), json!(p.code));
    r.insert("created_at".into(), json!(p.created_at));
    r.insert("last_used".into(), json!(p.last_used));
    r
}

fn pair_of(r: &Row) -> Option<PairRow> {
    let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let n = |k: &str| r.get(k).and_then(Value::as_i64).unwrap_or_default();
    Some(PairRow {
        id: r.get("id")?.as_str()?.to_owned(),
        name: s("name"),
        origin: s("origin"),
        state: serde_json::from_value(r.get("state")?.clone()).ok()?,
        code: s("code"),
        created_at: n("created_at"),
        last_used: n("last_used"),
    })
}

pub async fn pairs(store: &Store) -> wisp_store::Result<Vec<PairRow>> {
    store.read_async(|r| Ok(r.query(PAIR.kind, &Query::new())?.iter().filter_map(pair_of).collect())).await
}

pub async fn put(store: &Store, p: &PairRow) -> wisp_store::Result<()> {
    let r = row_of(p);
    store.write(move |w| w.upsert(PAIR.kind, r).map(|_| ())).await
}

pub async fn del(store: &Store, id: &str) -> wisp_store::Result<()> {
    let id = id.to_owned();
    store.write(move |w| w.del(PAIR.kind, &id).map(|_| ())).await
}

pub async fn sites(store: &Store) -> wisp_store::Result<BTreeMap<String, String>> {
    store
        .read_async(|r| {
            Ok(r.query(SITE.kind, &Query::new())?
                .iter()
                .filter_map(|row| Some((row.get("site")?.as_str()?.to_owned(), row.get("path")?.as_str()?.to_owned())))
                .collect())
        })
        .await
}

pub async fn remember(store: &Store, site: &str, path: &str, at: i64) -> wisp_store::Result<()> {
    let mut r = Row::new();
    r.insert("site".into(), json!(site));
    r.insert("path".into(), json!(path));
    r.insert("at".into(), json!(at));
    store.write(move |w| w.upsert(SITE.kind, r).map(|_| ())).await
}
