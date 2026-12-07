//! wisp.secrets' table (ADR-0004, ADR-0190), forward-only: `secrets_request`, one row per request an agent made, on its
//! task's topic. A row holds the name, the reason and how it was answered, never a value (values are in secrets.json).

use serde_json::{Value, json};
use wisp_secrets_api::{REQUEST_KIND, Request};
use wisp_store::{Col, EntityDef, Migration, Query, Row, Store, Writer};

pub const OWNER: &str = "secrets";

pub const MIGRATIONS: &[Migration] = &[Migration::sql(
    1,
    "CREATE TABLE secrets_request (id TEXT PRIMARY KEY, task_id TEXT NOT NULL, name TEXT NOT NULL, reason TEXT NOT NULL, state TEXT NOT NULL, source TEXT NOT NULL, item TEXT NOT NULL, at INTEGER NOT NULL, answered_at INTEGER NOT NULL) STRICT;
     CREATE INDEX secrets_request_task ON secrets_request(task_id, at);",
)];

fn topics(r: &Row) -> Vec<wisp_store::Topic> {
    let task = r.get("task_id").and_then(Value::as_str).unwrap_or_default();
    vec![wisp_secrets_api::topic(task)]
}

pub const REQUESTS: EntityDef = EntityDef {
    kind: REQUEST_KIND,
    table: "secrets_request",
    key: "id",
    columns: &[
        ("id", Col::Text),
        ("task_id", Col::Text),
        ("name", Col::Text),
        ("reason", Col::Text),
        ("state", Col::Text),
        ("source", Col::Text),
        ("item", Col::Text),
        ("at", Col::Int),
        ("answered_at", Col::Int),
    ],
    json_columns: &[],
    parent: None,
    seq: None,
    topics,
};

pub fn install(store: &Store) -> wisp_store::Result<()> {
    store.migrate(OWNER, MIGRATIONS)?;
    store.define_entity(REQUESTS)
}

pub fn row(r: &Request) -> Row {
    match json!({
        "id": r.id, "task_id": r.task_id, "name": r.name, "reason": r.reason, "state": r.state,
        "source": r.source, "item": r.item, "at": r.at, "answered_at": r.answered_at,
    }) {
        Value::Object(m) => m,
        _ => Row::new(),
    }
}

pub fn request(r: &Row) -> Request {
    let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let n = |k: &str| r.get(k).and_then(Value::as_i64).unwrap_or_default();
    Request {
        id: s("id"),
        task_id: s("task_id"),
        name: s("name"),
        reason: s("reason"),
        state: s("state"),
        source: s("source"),
        item: s("item"),
        at: n("at"),
        answered_at: n("answered_at"),
    }
}

pub async fn get(store: &Store, id: &str) -> wisp_store::Result<Option<Request>> {
    let id = id.to_owned();
    store.read_async(move |r| Ok(r.get(REQUEST_KIND, id)?.as_ref().map(request))).await
}

pub async fn of_task(store: &Store, task: &str) -> wisp_store::Result<Vec<Request>> {
    let q = Query::new().eq("task_id", task).asc("at");
    store.read_async(move |r| Ok(r.query(REQUEST_KIND, &q)?.iter().map(request).collect())).await
}

pub async fn put(store: &Store, r: Request) -> wisp_store::Result<()> {
    store.write(move |w| w.upsert(REQUEST_KIND, row(&r)).map(|_| ())).await
}

/// Every waiting request becomes `state` (wisp restarted: `gone`; secrets turned off: `declined`). The ones changed.
pub async fn settle_waiting(store: &Store, state: &'static str, now: i64) -> wisp_store::Result<Vec<Request>> {
    store
        .write(move |w| {
            let q = Query::new().eq("state", wisp_secrets_api::state::WAITING);
            let mut out = Vec::new();
            for r in w.query(REQUEST_KIND, &q)? {
                let mut req = request(&r);
                state.clone_into(&mut req.state);
                req.answered_at = now;
                w.upsert(REQUEST_KIND, row(&req))?;
                out.push(req);
            }
            Ok(out)
        })
        .await
}

/// Everything a deleted task had here goes.
pub fn forget(w: &mut Writer<'_>, task: &str) -> wisp_store::Result<()> {
    for r in w.query(REQUEST_KIND, &Query::new().eq("task_id", task))? {
        if let Some(id) = r.get("id").and_then(Value::as_str) {
            w.del(REQUEST_KIND, id.to_owned())?;
        }
    }
    Ok(())
}
