//! The Pad's one table (ADR-0004, ADR-0278), forward-only: a row per line, its content in `body`. Every line is
//! published on the `pad` topic: a client has them all and changes them by `pad.put`.

use serde_json::{Value, json};
use wisp_pad_api::{KIND, Line, TOPIC};
use wisp_store::{Col, EntityDef, Migration, Query, Row, Store, Writer};

pub const OWNER: &str = "pad";

pub const MIGRATIONS: &[Migration] = &[Migration::sql(
    1,
    "CREATE TABLE pad_line (id TEXT PRIMARY KEY, project TEXT NOT NULL, task_id TEXT, body TEXT NOT NULL) STRICT;
     CREATE INDEX pad_line_project ON pad_line(project);
     CREATE INDEX pad_line_task ON pad_line(task_id);",
)];

pub const LINES: EntityDef = EntityDef {
    kind: KIND,
    table: "pad_line",
    key: "id",
    columns: &[("id", Col::Text), ("project", Col::Text), ("task_id", Col::Text), ("body", Col::Text)],
    json_columns: &["body"],
    parent: None,
    seq: None,
    topics: |_| vec![TOPIC.to_owned()],
};

pub fn install(store: &Store) -> wisp_store::Result<()> {
    store.migrate(OWNER, MIGRATIONS)?;
    store.define_entity(LINES)
}

fn line_of(r: &Row) -> Option<Line> {
    serde_json::from_value(r.get("body")?.clone()).ok()
}

pub fn put(w: &mut Writer<'_>, l: &Line) -> wisp_store::Result<()> {
    let row = json!({ "id": l.id, "project": l.project, "task_id": l.task, "body": l });
    let Value::Object(row) = row else { return Ok(()) };
    w.upsert(KIND, row).map(drop)
}

pub fn get(w: &Writer<'_>, id: &str) -> wisp_store::Result<Option<Line>> {
    Ok(w.get(KIND, id.to_owned())?.as_ref().and_then(line_of))
}

pub fn in_write(w: &Writer<'_>, q: &Query) -> wisp_store::Result<Vec<Line>> {
    Ok(w.query(KIND, q)?.iter().filter_map(line_of).collect())
}

/// Lines in their order, one project's or all.
pub async fn all(st: &Store, project: Option<String>) -> wisp_store::Result<Vec<Line>> {
    let q = project.map_or_else(Query::new, |p| Query::new().eq("project", p.as_str()));
    let mut lines: Vec<Line> = st.read_async(move |r| r.query(KIND, &q)).await?.iter().filter_map(line_of).collect();
    wisp_pad_core::outline::sort(&mut lines);
    lines.sort_by(|a, b| a.project.cmp(&b.project));
    Ok(lines)
}
